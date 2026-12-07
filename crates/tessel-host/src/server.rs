use crate::app::AppState;
use axum::{
    body::Bytes,
    extract::{
        ws::WebSocketUpgrade,
        ConnectInfo, Query, Request, State,
    },
    http::{header, StatusCode},
    middleware::{self, Next},
    response::{Html, IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use std::net::SocketAddr;
use std::path::Path;
use std::sync::Arc;
use tokio::net::TcpListener;
use tower_http::services::ServeDir;

type Shared = Arc<AppState>;

const NO_CLIENT_HTML: &str =
    "<!doctype html><meta charset=utf-8><title>Tessel</title><body style=\"font-family:sans-serif;background:#111;color:#eee;padding:2em\"><h1>Tessel host running</h1><p>client not built</p>";

#[derive(Deserialize)]
struct PairReq {
    code: String,
    name: String,
}

#[derive(Serialize)]
struct PairResp {
    token: String,
}

async fn pair(State(st): State<Shared>, Json(req): Json<PairReq>) -> Response {
    use crate::pairing::PairError;
    match st.pairing.try_pair(req.code.trim()) {
        Err(PairError::Locked) => (StatusCode::TOO_MANY_REQUESTS, "too many attempts, try again later").into_response(),
        Err(PairError::Wrong) => (StatusCode::FORBIDDEN, "wrong or expired code").into_response(),
        Ok(()) => {
            let name: String = req.name.trim().chars().take(64).collect();
            let name = if name.is_empty() { "Device".to_string() } else { name };
            match st.devices.add(&name) {
                Ok((_, token)) => {
                    tracing::info!("paired device {name:?}");
                    Json(PairResp { token }).into_response()
                }
                Err(e) => {
                    tracing::error!("could not store device: {e}");
                    StatusCode::INTERNAL_SERVER_ERROR.into_response()
                }
            }
        }
    }
}

#[derive(Deserialize)]
struct WsQuery {
    token: Option<String>,
}

async fn ws_handler(
    State(st): State<Shared>,
    Query(q): Query<WsQuery>,
    ws: Result<WebSocketUpgrade, axum::extract::ws::rejection::WebSocketUpgradeRejection>,
) -> Response {
    let Some(id) = q.token.as_deref().and_then(|t| st.devices.verify(t)) else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    match ws {
        Ok(ws) => ws.on_upgrade(move |sock| crate::ws::run_session(st, id, sock)),
        Err(rej) => rej.into_response(),
    }
}

/// Token check for the client: a browser cannot read the status of a failed WebSocket handshake,
/// so after one it asks here whether its token was revoked. 204 = valid, 401 = unknown.
async fn whoami(State(st): State<Shared>, Query(q): Query<WsQuery>) -> StatusCode {
    match q.token.as_deref().and_then(|t| st.devices.verify(t)) {
        Some(_) => StatusCode::NO_CONTENT,
        None => StatusCode::UNAUTHORIZED,
    }
}

#[derive(Serialize)]
struct PairCodeResp {
    code: String,
    expires_in_s: u64,
}

async fn pair_code(State(st): State<Shared>) -> Json<PairCodeResp> {
    let (code, expires_in_s) = st.pairing.current();
    Json(PairCodeResp { code, expires_in_s })
}

/// Peer must be loopback, and (against DNS rebinding) Host must name loopback with our port and any
/// Origin must be our own loopback origin.
async fn loopback_only(
    State(port): State<u16>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    req: Request,
    next: Next,
) -> Response {
    let host_ok = req
        .headers()
        .get(header::HOST)
        .and_then(|h| h.to_str().ok())
        .is_some_and(|h| h == format!("127.0.0.1:{port}") || h == format!("localhost:{port}"));
    let origin_ok = req.headers().get(header::ORIGIN).is_none_or(|o| {
        o.to_str()
            .is_ok_and(|o| o == format!("http://127.0.0.1:{port}") || o == format!("http://localhost:{port}"))
    });
    if peer.ip().is_loopback() && host_ok && origin_ok {
        next.run(req).await
    } else {
        StatusCode::FORBIDDEN.into_response()
    }
}

fn with_client(router: Router, client_dir: &Path) -> Router {
    if client_dir.is_dir() {
        router.fallback_service(ServeDir::new(client_dir))
    } else {
        router.route("/", get(|| async { Html(NO_CLIENT_HTML) }))
    }
}

pub fn lan_router(st: Shared) -> Router {
    let r = Router::new()
        .route("/api/pair", post(pair))
        .route("/api/whoami", get(whoami))
        .route("/ws", get(ws_handler))
        .with_state(st.clone());
    with_client(r, &st.client_dir)
}

/// Status hook: update the session store. Fire-and-forget for the hook.
async fn hook_status(State(st): State<Shared>, body: Bytes) -> StatusCode {
    match serde_json::from_slice::<serde_json::Value>(&body) {
        Ok(v) => {
            st.agents.status(&v);
            StatusCode::NO_CONTENT
        }
        Err(_) => StatusCode::BAD_REQUEST,
    }
}

#[derive(Serialize)]
struct DecisionResp {
    decision: crate::agents::Decision,
}

/// Permission hook: long-poll until a device answers or the timeout passes.
async fn hook_permission(State(st): State<Shared>, body: Bytes) -> Response {
    let Ok(v) = serde_json::from_slice::<serde_json::Value>(&body) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let decision = st.agents.request(v, crate::agents::PERMISSION_TIMEOUT, st.live_session_count()).await;
    Json(DecisionResp { decision }).into_response()
}

pub fn loopback_router(st: Shared, port: u16) -> Router {
    Router::new()
        .route("/api/pair-code", get(pair_code))
        .route("/hooks/status", post(hook_status))
        .route("/hooks/permission", post(hook_permission))
        .with_state(st)
        .layer(middleware::from_fn_with_state(port, loopback_only))
}

async fn serve(st: Shared, lan: TcpListener, lo: TcpListener) -> anyhow::Result<()> {
    let lan_app = lan_router(st.clone()).into_make_service_with_connect_info::<SocketAddr>();
    let lo_app = loopback_router(st, lo.local_addr()?.port()).into_make_service_with_connect_info::<SocketAddr>();
    tokio::try_join!(axum::serve(lan, lan_app), axum::serve(lo, lo_app))?;
    Ok(())
}

pub async fn run(st: Shared, lan_addr: SocketAddr, loop_addr: SocketAddr) -> anyhow::Result<()> {
    let lan = TcpListener::bind(lan_addr).await?;
    let lo = TcpListener::bind(loop_addr).await?;
    tracing::info!("LAN listener on {}, loopback listener on {}", lan.local_addr()?, lo.local_addr()?);
    serve(st, lan, lo).await
}

pub struct TestHost {
    pub lan: SocketAddr,
    pub lo: SocketAddr,
    pub pair_code: String,
    pub state: Shared,
    _watch: Option<crate::reload::Watch>,
}

/// Start a host on ephemeral loopback ports. Writes the default config if `config_dir` has none,
/// loads it (empty config if invalid) and hot-reloads it. The server runs until the runtime ends.
pub async fn spawn_test(config_dir: &Path) -> TestHost {
    crate::defaults::ensure(config_dir).expect("default config");
    let (config, err) = crate::reload::load_initial(config_dir);
    let state = AppState::new(config_dir.to_path_buf(), config, config_dir.join("no-client")).expect("state");
    *state.last_error.lock().unwrap() = err;
    let watch = crate::reload::watch(config_dir, state.clone()).expect("watch");
    let lan = TcpListener::bind("127.0.0.1:0").await.expect("bind lan");
    let lo = TcpListener::bind("127.0.0.1:0").await.expect("bind lo");
    let (lan_a, lo_a) = (lan.local_addr().unwrap(), lo.local_addr().unwrap());
    let pair_code = state.pairing.current().0;
    tokio::spawn(serve(state.clone(), lan, lo));
    TestHost { lan: lan_a, lo: lo_a, pair_code, state, _watch: Some(watch) }
}
