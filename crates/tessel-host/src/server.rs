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
    routing::{any, get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tokio::net::TcpListener;
use tokio::sync::watch;

type Shared = Arc<AppState>;

/// After shutdown is requested, open connections (e.g. a hook's long-poll) get this long to finish.
const SHUTDOWN_GRACE: Duration = Duration::from_secs(2);

#[derive(Deserialize)]
struct PairReq {
    code: String,
    name: String,
}

#[derive(Serialize)]
struct PairResp {
    token: String,
    /// TLS key fingerprint, instance id and TLS port (M2c), when the TLS listener is up. The app
    /// pins `fp` for every later connection; browsers ignore these.
    #[serde(skip_serializing_if = "Option::is_none")]
    fp: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tls_port: Option<u16>,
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
                    st.refresh_pc_editors(); // their device picker
                    let sec = st.secure.get();
                    Json(PairResp {
                        token,
                        fp: sec.map(|s| s.fp.clone()),
                        id: sec.map(|s| s.id.clone()),
                        tls_port: sec.map(|s| s.tls_port),
                    })
                    .into_response()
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

#[derive(Deserialize)]
struct WsConnectQuery {
    token: Option<String>,
    /// `notify`: the Android app's background service (permission requests only). Absent = deck.
    role: Option<String>,
    /// Notify role: `1` = the device can show request notifications now (default: cannot).
    can_show: Option<String>,
}

/// `/ws?token=<device token>[&role=notify]`. The deck role (default) is the full deck; the
/// notify role only receives permission requests and may only answer them.
async fn ws_handler(
    State(st): State<Shared>,
    Query(q): Query<WsConnectQuery>,
    ws: Result<WebSocketUpgrade, axum::extract::ws::rejection::WebSocketUpgradeRejection>,
) -> Response {
    let Some(id) = q.token.as_deref().and_then(|t| st.devices.verify(t)) else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    let notify = match q.role.as_deref() {
        None | Some("deck") => false,
        Some("notify") => true,
        Some(_) => return (StatusCode::BAD_REQUEST, "unknown role").into_response(),
    };
    let can_show = matches!(q.can_show.as_deref(), Some("1" | "true"));
    match ws {
        Ok(ws) if notify => ws.on_upgrade(move |sock| crate::ws::run_notify_session(st, id, can_show, sock)),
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

/// Unpair this device: revoke its token and close its live sessions. 204, or 401 for an unknown
/// token. The device's config sections are left alone.
async fn unpair(State(st): State<Shared>, Query(q): Query<WsQuery>) -> StatusCode {
    let Some(id) = q.token.as_deref().and_then(|t| st.devices.verify(t)) else {
        return StatusCode::UNAUTHORIZED;
    };
    match st.unpair(&id) {
        Ok(_) => {
            tracing::info!("device {} unpaired", id.0);
            StatusCode::NO_CONTENT
        }
        Err(e) => {
            tracing::error!("could not unpair: {e}");
            StatusCode::INTERNAL_SERVER_ERROR
        }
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
/// Origin must be our own loopback origin. Every answer forbids framing: a frame's navigation
/// carries no Origin, so without this another page could load `/settings` or `/pair` in a frame
/// and trick clicks into it (clickjacking).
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
    let mut res = if peer.ip().is_loopback() && host_ok && origin_ok {
        next.run(req).await
    } else {
        StatusCode::FORBIDDEN.into_response()
    };
    let h = res.headers_mut();
    h.insert(header::X_FRAME_OPTIONS, header::HeaderValue::from_static("DENY"));
    h.insert(header::CONTENT_SECURITY_POLICY, header::HeaderValue::from_static("frame-ancestors 'none'"));
    res
}

/// The pair page (QR + code) for a phone on the LAN listener at `lan_port`.
async fn pair_page(st: Shared, lan_port: u16) -> Response {
    let (code, expires_in_s) = st.pairing.current();
    let ips = crate::mdns::lan_ips();
    let html = crate::pair_page::render(&crate::pair_page::PairInfo {
        code: &code,
        expires_in_s,
        ips: &ips,
        lan_port,
        secure: st.secure.get(),
    });
    ([(header::CACHE_CONTROL, "no-store")], Html(html)).into_response()
}

/// Client assets on loopback (the pair page's font, the settings window's scripts and styles).
async fn loopback_asset(State(st): State<Shared>, axum::extract::Path(path): axum::extract::Path<String>) -> Response {
    crate::embed::client_file(st.client_dir.as_ref(), &format!("assets/{path}"))
        .await
        .unwrap_or_else(|| StatusCode::NOT_FOUND.into_response())
}

/// The PC settings window: the client's `index.html` (it routes `/settings` to the desktop editor).
async fn settings_page(State(st): State<Shared>) -> Response {
    crate::embed::client_file(st.client_dir.as_ref(), "index.html")
        .await
        .unwrap_or_else(|| StatusCode::NOT_FOUND.into_response())
}

/// The PC editor's WebSocket. No token: the loopback guard (peer, Host, Origin) is the gate.
async fn ws_local(
    State(st): State<Shared>,
    ws: Result<WebSocketUpgrade, axum::extract::ws::rejection::WebSocketUpgradeRejection>,
) -> Response {
    match ws {
        Ok(ws) => ws.on_upgrade(move |sock| crate::ws::run_pc_editor_session(st, sock)),
        Err(rej) => rej.into_response(),
    }
}

/// Origins of the Tessel Android app's webview (Tauri v2: `http://tauri.localhost` with
/// `useHttpsScheme` off, `https://` with it on, `tauri://localhost` on other platforms).
pub const APP_ORIGINS: [&str; 3] = ["http://tauri.localhost", "https://tauri.localhost", "tauri://localhost"];

/// CORS for the app, which loads the client from its own origin and calls the LAN host by absolute
/// URL. Not a security boundary: every API still needs the device token (or the pairing code).
fn app_cors() -> tower_http::cors::CorsLayer {
    use axum::http::{HeaderValue, Method};
    tower_http::cors::CorsLayer::new()
        .allow_origin(APP_ORIGINS.map(HeaderValue::from_static))
        .allow_methods([Method::GET, Method::POST, Method::OPTIONS])
        .allow_headers([header::CONTENT_TYPE])
}

/// `GET /art/<hash>?token=`: the current album art (JPEG). `Cross-Origin-Resource-Policy:
/// cross-origin` plus the app's CORS headers (from [`app_cors`]) let the app's webview read its
/// pixels on a canvas for the palette.
async fn art(State(st): State<Shared>, axum::extract::Path(hash): axum::extract::Path<String>, Query(q): Query<WsQuery>) -> Response {
    if q.token.as_deref().and_then(|t| st.devices.verify(t)).is_none() {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    art_response(&st, &hash)
}

/// `GET /art/<hash>` on the loopback listener (PC editor): as [`art`], no token.
async fn art_local(State(st): State<Shared>, axum::extract::Path(hash): axum::extract::Path<String>) -> Response {
    art_response(&st, &hash)
}

fn art_response(st: &AppState, hash: &str) -> Response {
    match st.art.get(hash) {
        Some(jpeg) => Response::builder()
            .header(header::CONTENT_TYPE, "image/jpeg")
            .header(header::CACHE_CONTROL, "private, max-age=31536000, immutable")
            .header("Cross-Origin-Resource-Policy", "cross-origin")
            .body(axum::body::Body::from(jpeg.as_ref().clone()))
            .unwrap(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

pub fn lan_router(st: Shared) -> Router {
    let r = Router::new()
        .route("/api/pair", post(pair))
        .route("/api/whoami", get(whoami))
        .route("/api/unpair", post(unpair))
        .route("/ws", get(ws_handler))
        // The 15 MB upload limit is enforced inside the handler, so no other route is affected.
        .route("/api/media", post(crate::media::upload))
        .route("/media/{name}", get(crate::media::serve))
        .route("/art/{hash}", get(art))
        // Unknown API paths are 404, not the client's SPA fallback.
        .route("/api/{*rest}", any(|| async { StatusCode::NOT_FOUND }))
        .route("/hooks/{*rest}", any(|| async { StatusCode::NOT_FOUND }))
        // The settings window and its socket exist on loopback only.
        .route("/settings", any(|| async { StatusCode::NOT_FOUND }))
        .route("/settings/{*rest}", any(|| async { StatusCode::NOT_FOUND }))
        .route("/ws-local", any(|| async { StatusCode::NOT_FOUND }))
        .with_state(st.clone());
    crate::embed::with_client(r, st.client_dir.as_ref()).layer(app_cors())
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

/// Loopback-only routes on `port`; `lan_port` is the LAN listener's port (for the pair URL). Every
/// route sits behind [`loopback_only`].
pub fn loopback_router(st: Shared, port: u16, lan_port: u16) -> Router {
    Router::new()
        .route("/pair", get(move |State(st): State<Shared>| pair_page(st, lan_port)))
        .route("/assets/{*path}", get(loopback_asset))
        .route("/api/pair-code", get(pair_code))
        .route("/hooks/status", post(hook_status))
        .route("/hooks/permission", post(hook_permission))
        .route("/settings", get(settings_page))
        .route("/ws-local", get(ws_local))
        .route("/api/media", post(crate::media::upload_local))
        .route("/media/{name}", get(crate::media::serve_local))
        .route("/art/{hash}", get(art_local))
        .with_state(st)
        .layer(middleware::from_fn_with_state(port, loopback_only))
}

/// The TLS listener (M2c): bound socket + server config. Serves the same router as the LAN port.
pub type TlsBind = (std::net::TcpListener, Arc<tokio_rustls::rustls::ServerConfig>);

/// Serve the listeners until `stop` turns true, then allow [`SHUTDOWN_GRACE`] for open requests.
async fn serve(
    st: Shared,
    lan: TcpListener,
    lo: TcpListener,
    tls: Option<(TcpListener, Arc<tokio_rustls::rustls::ServerConfig>)>,
    stop: watch::Receiver<bool>,
) -> anyhow::Result<()> {
    use axum::serve::ListenerExt;
    use std::future::{Future, IntoFuture};
    let lan_port = lan.local_addr()?.port();
    let lan_app = lan_router(st.clone()).into_make_service_with_connect_info::<SocketAddr>();
    let tls_app = lan_router(st.clone()).into_make_service_with_connect_info::<SocketAddr>();
    let lo_app = loopback_router(st, lo.local_addr()?.port(), lan_port).into_make_service_with_connect_info::<SocketAddr>();
    let stopped = |mut rx: watch::Receiver<bool>| async move {
        let _ = rx.wait_for(|v| *v).await;
    };
    let tls_server: std::pin::Pin<Box<dyn Future<Output = std::io::Result<()>> + Send>> = match tls {
        Some((l, cfg)) => {
            // `tap_io` only so axum supplies the peer address (ConnectInfo) as on the LAN port.
            let l = crate::tls::TlsListener::new(l, cfg)?.tap_io(|_| {});
            Box::pin(axum::serve(l, tls_app).with_graceful_shutdown(stopped(stop.clone())).into_future())
        }
        None => Box::pin(async { Ok(()) }),
    };
    let servers = async {
        tokio::try_join!(
            axum::serve(lan, lan_app).with_graceful_shutdown(stopped(stop.clone())),
            axum::serve(lo, lo_app).with_graceful_shutdown(stopped(stop.clone())),
            tls_server
        )
    };
    tokio::select! {
        r = servers => { r?; }
        _ = async { stopped(stop.clone()).await; tokio::time::sleep(SHUTDOWN_GRACE).await } => {
            tracing::info!("open connections did not close in {SHUTDOWN_GRACE:?}; dropping them");
        }
    }
    Ok(())
}

/// Serve on already-bound listeners (bound by the caller so it can detect a second instance)
/// until `stop` turns true.
pub async fn run(
    st: Shared,
    lan: std::net::TcpListener,
    lo: std::net::TcpListener,
    tls: Option<TlsBind>,
    stop: watch::Receiver<bool>,
) -> anyhow::Result<()> {
    lan.set_nonblocking(true)?;
    lo.set_nonblocking(true)?;
    let (lan, lo) = (TcpListener::from_std(lan)?, TcpListener::from_std(lo)?);
    tracing::info!("LAN listener on {}, loopback listener on {}", lan.local_addr()?, lo.local_addr()?);
    let tls = match tls {
        Some((l, cfg)) => {
            l.set_nonblocking(true)?;
            let l = TcpListener::from_std(l)?;
            tracing::info!("TLS listener (app) on {}", l.local_addr()?);
            Some((l, cfg))
        }
        None => None,
    };
    serve(st, lan, lo, tls, stop).await
}

pub struct TestHost {
    pub lan: SocketAddr,
    pub lo: SocketAddr,
    /// The TLS listener (same router as `lan`), with the certificate made in the config dir.
    pub tls: SocketAddr,
    pub fp: tessel_relay::Fingerprint,
    pub pair_code: String,
    pub state: Shared,
    _watch: Option<crate::reload::Watch>,
}

/// Start a host on ephemeral loopback ports. Writes the default config if `config_dir` has none,
/// loads it (empty config if invalid) and hot-reloads it. The server runs until the runtime ends.
pub async fn spawn_test(config_dir: &Path) -> TestHost {
    spawn_test_with_client(config_dir, None).await
}

/// [`spawn_test`] serving the client from `client_dir` instead of the embedded copy.
pub async fn spawn_test_with_client(config_dir: &Path, client_dir: Option<PathBuf>) -> TestHost {
    crate::defaults::ensure(config_dir).expect("default config");
    let (config, err) = crate::reload::load_initial(config_dir);
    let state = AppState::new(config_dir.to_path_buf(), config, client_dir).expect("state");
    *state.last_error.lock().unwrap() = err;
    let watch = crate::reload::watch(config_dir, state.clone()).expect("watch");
    let lan = TcpListener::bind("127.0.0.1:0").await.expect("bind lan");
    let lo = TcpListener::bind("127.0.0.1:0").await.expect("bind lo");
    let tls = TcpListener::bind("127.0.0.1:0").await.expect("bind tls");
    let (lan_a, lo_a, tls_a) = (lan.local_addr().unwrap(), lo.local_addr().unwrap(), tls.local_addr().unwrap());
    let identity = crate::tls::load_or_create(config_dir).expect("tls identity");
    let tls_cfg = crate::tls::server_config(&identity).expect("tls config");
    let _ = state.secure.set(identity.secure(tls_a.port()));
    let pair_code = state.pairing.current().0;
    let (stop_tx, stop) = watch::channel(false);
    let st = state.clone();
    tokio::spawn(async move {
        let _keep = stop_tx; // never signalled: runs until the runtime ends
        serve(st, lan, lo, Some((tls, tls_cfg)), stop).await
    });
    TestHost { lan: lan_a, lo: lo_a, tls: tls_a, fp: identity.fp, pair_code, state, _watch: Some(watch) }
}
