//! One task per WebSocket connection: reads client messages, pushes snapshots and host frames.
use crate::app::{AppState, Session};
use crate::devices::DeviceId;
use crate::protocol::{ClientMsg, NavMsg, Out, PressKind, ServerMsg};
use crate::widgets::WidgetPress;
use axum::extract::ws::{Message, WebSocket};
use std::sync::Arc;
use std::time::Duration;
use tessel_core::config::Action;
use tessel_core::{build_snapshot, tile_by_id, Banner, DeviceView, NavCmd, NavState, Screen, Snapshot, Viewport};

/// Snapshot pushes are coalesced over this window.
const SNAPSHOT_DEBOUNCE: Duration = Duration::from_millis(16);

/// A paired device's session (LAN `/ws`, token checked).
pub async fn run_session(st: Arc<AppState>, device: DeviceId, sock: WebSocket) {
    let (sess, rx) = st.add_session(device);
    run(st, sess, rx, sock).await
}

/// A paired device's notify-role session (`/ws?role=notify`, token checked): the Android app's
/// background service. It gets only `permissions` messages (the cards still waiting) and may only
/// send `agent_decision`. Allow is refused for a card that needs the deck's confirm (a hold or a
/// cut summary): the notification opens the app for those instead.
pub async fn run_notify_session(st: Arc<AppState>, device: DeviceId, can_show: bool, mut sock: WebSocket) {
    let (sess, mut rx) = st.add_notify_session(device, can_show);
    tracing::info!("device {} notify connected (session {})", sess.device.0, sess.id);
    let liveness = st.liveness.read().unwrap().for_notify();
    let mut heartbeat = tokio::time::interval(liveness.ping_every);
    heartbeat.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    // Registered before this read, so every later change is also queued on `rx` (each message is
    // the full list, so the newest one always wins).
    let greeting = Out::from(ServerMsg::Permissions { pending: st.agents.waiting() });
    if send(&mut sock, greeting).await.is_ok() {
        loop {
            tokio::select! {
                _ = sess.closed() => {
                    let _ = sock.send(Message::Close(None)).await;
                    break;
                }
                msg = sock.recv() => match msg {
                    Some(Ok(Message::Close(_))) | Some(Err(_)) | None => break,
                    Some(Ok(m)) => {
                        sess.seen();
                        if let Message::Text(t) = m {
                            handle_notify_text(&st, &sess, t.as_str());
                        }
                    }
                },
                _ = heartbeat.tick() => {
                    if !sess.is_live(liveness.stale_after) {
                        tracing::info!("device {} notify silent for {:?}, closing (session {})", sess.device.0, liveness.stale_after, sess.id);
                        break;
                    }
                    if sock.send(Message::Ping(Vec::new().into())).await.is_err() { break; }
                }
                Some(out) = rx.recv() => {
                    if send(&mut sock, out).await.is_err() { break; }
                }
            }
        }
    }
    st.remove_session(sess.id);
    tracing::info!("device {} notify disconnected (session {})", sess.device.0, sess.id);
}

fn handle_notify_text(st: &AppState, sess: &Session, text: &str) {
    match serde_json::from_str::<ClientMsg>(text) {
        Ok(ClientMsg::AgentDecision { req_id, allow }) => {
            if allow && st.agents.needs_confirm(&req_id) == Some(true) {
                tracing::warn!("device {} notify: allow on {req_id} refused (needs the deck's confirm)", sess.device.0);
                return;
            }
            if st.agents.decide(&req_id, allow, &sess.device.0).is_err() {
                tracing::debug!("device {} notify: {req_id} already answered", sess.device.0);
            }
        }
        Ok(ClientMsg::NotifyState { can_show }) => st.set_notify_can_show(sess, can_show),
        Ok(ClientMsg::Ping) => sess.send_notify(ServerMsg::Pong),
        Ok(other) => tracing::warn!("device {} notify: {other:?} refused (permission answers only)", sess.device.0),
        Err(e) => tracing::warn!("device {} notify: bad message: {e}", sess.device.0),
    }
}

/// The PC settings window's session (loopback `/ws-local`).
pub async fn run_pc_editor_session(st: Arc<AppState>, sock: WebSocket) {
    let (sess, rx) = st.add_pc_editor_session();
    run(st, sess, rx, sock).await
}

async fn run(st: Arc<AppState>, sess: Arc<Session>, mut rx: tokio::sync::mpsc::UnboundedReceiver<Out>, mut sock: WebSocket) {
    tracing::info!("device {} connected (session {})", sess.device.0, sess.id);
    let mut last: Option<Snapshot> = None;
    let liveness = *st.liveness.read().unwrap();
    let mut heartbeat = tokio::time::interval(liveness.ping_every);
    heartbeat.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    // Current agents state first, written directly so it always precedes the first snapshot. Not to
    // the PC editor: permission cards (and their request ids) are for paired devices only.
    let greeted = sess.pc_editor || send(&mut sock, Out::from(st.agents.message())).await.is_ok();
    sess.mark_dirty(); // initial snapshot
    loop {
        if !greeted {
            break;
        }
        tokio::select! {
            _ = sess.closed() => {
                tracing::info!("device {} unpaired, closing (session {})", sess.device.0, sess.id);
                let _ = sock.send(Message::Close(None)).await;
                break;
            }
            msg = sock.recv() => match msg {
                Some(Ok(Message::Close(_))) | Some(Err(_)) | None => break,
                Some(Ok(m)) => {
                    sess.seen();
                    if let Message::Text(t) = m {
                        handle_text(&st, &sess, t.as_str());
                    } // pings answered by axum; pongs only count as liveness; binary ignored
                }
            },
            _ = heartbeat.tick() => {
                if !sess.is_live(liveness.stale_after) {
                    tracing::info!("device {} silent for {:?}, closing (session {})", sess.device.0, liveness.stale_after, sess.id);
                    break;
                }
                if sock.send(Message::Ping(Vec::new().into())).await.is_err() { break; }
            }
            Some(out) = rx.recv() => {
                if send(&mut sock, out).await.is_err() { break; }
            }
            _ = sess.frame_ready() => {
                if let Some(f) = sess.take_frame() {
                    if send(&mut sock, Out::Binary(f)).await.is_err() { break; }
                }
            }
            _ = sess.dirty() => {
                tokio::time::sleep(SNAPSHOT_DEBOUNCE).await;
                let snap = snapshot_for(&st, &sess);
                if last.as_ref() != Some(&snap) {
                    let out = Out::from(ServerMsg::Snapshot(Box::new(snap.clone())));
                    last = Some(snap);
                    if send(&mut sock, out).await.is_err() { break; }
                }
            }
        }
    }
    st.handler().session_ended(&sess);
    st.widgets.session_ended(&sess);
    st.procs.session_ended(sess.id);
    crate::lyrics::session_ended(&st, &sess);
    st.remove_session(sess.id);
    tracing::info!("device {} disconnected (session {})", sess.device.0, sess.id);
}

async fn send(sock: &mut WebSocket, out: Out) -> Result<(), axum::Error> {
    sock.send(match out {
        Out::Text(t) => Message::Text(t.into()),
        Out::Binary(b) => Message::Binary(b.into()),
    })
    .await
}

/// Current snapshot for a session, first repairing its nav state against the live config.
fn snapshot_for(st: &AppState, sess: &Session) -> Snapshot {
    let cfg = st.config.load();
    let device = st.session_device_name(sess);
    let fallback = st.start_profile_for(&device);
    let mut nav = sess.nav.lock().unwrap();
    nav.repair(&cfg, &device, &fallback);
    let banners: Vec<Banner> = st.last_error.lock().unwrap().iter().cloned().collect();
    // `cfg.rev` comes from the same load as `cfg`, so the pair is always consistent.
    let mut snap = build_snapshot(&cfg, &nav, &device, cfg.rev, &banners, st.agents.badge());
    snap.can_undo = crate::edit::can_undo(st, &sess.device);
    if sess.pc_editor {
        snap.devices = Some(device_views(st));
    }
    snap
}

/// Paired devices by name (each name once, in pairing order) with their last viewport.
fn device_views(st: &AppState) -> Vec<DeviceView> {
    let mut out: Vec<DeviceView> = vec![];
    for name in st.devices.names() {
        if !out.iter().any(|d| d.name == name) {
            out.push(DeviceView { viewport: st.devices.viewport_of(&name), name });
        }
    }
    out
}

/// PC editor: view and edit as paired device `name` (`None` = shared), starting on its start page.
fn view_as(st: &AppState, sess: &Session, name: Option<String>) {
    if let Some(n) = &name {
        if !st.devices.names().contains(n) {
            sess.send(ServerMsg::banner("error", format!("No paired device is called \"{n}\"")));
            return;
        }
    }
    let start = st.start_profile_for(name.as_deref().unwrap_or(""));
    *sess.view_as.lock().unwrap() = name;
    *sess.nav.lock().unwrap() = NavState::new(start);
    sess.mark_dirty();
}

fn handle_text(st: &Arc<AppState>, sess: &Arc<Session>, text: &str) {
    let msg: ClientMsg = match serde_json::from_str(text) {
        Ok(m) => m,
        Err(e) => {
            tracing::warn!("device {}: bad message: {e}", sess.device.0);
            return;
        }
    };
    match msg {
        ClientMsg::Nav { cmd: NavMsg::Home } => {
            let start = st.start_profile_for(&st.session_device_name(sess));
            navigate(st, sess, NavCmd::OpenScreen(Screen::Deck));
            navigate(st, sess, NavCmd::Profile(start));
        }
        ClientMsg::Nav { cmd } => match nav_cmd(cmd) {
            Ok(c) => navigate(st, sess, c),
            Err(e) => sess.send(ServerMsg::banner("error", e)),
        },
        // The PC editor shows the deck to edit it: nothing on it ever runs from there.
        ClientMsg::Press { .. } | ClientMsg::Slider { .. } if sess.pc_editor => {
            tracing::debug!("PC editor: press/slider ignored (session {})", sess.id);
        }
        ClientMsg::Press { tile, kind } => press(st, sess, &tile, kind),
        ClientMsg::Visible { widgets } => {
            *sess.visible.lock().unwrap() = widgets.clone();
            st.widgets.visible(sess, &widgets);
        }
        // Only a paired device may answer a permission card (the PC editor needs no token).
        ClientMsg::AgentDecision { .. } if sess.pc_editor => {
            tracing::warn!("PC editor: agent_decision ignored (session {})", sess.id);
        }
        ClientMsg::AgentDecision { req_id, allow } => {
            if st.agents.decide(&req_id, allow, &sess.device.0).is_err() {
                tracing::debug!("device {}: {req_id} already answered", sess.device.0);
            }
        }
        ClientMsg::Slider { tile, value } => st.widgets.slider(sess, &tile, value),
        ClientMsg::Edit { rev, op } => {
            let res = crate::edit::apply_as(st, &sess.device, &st.session_device_name(sess), rev, op);
            edit_reply(st, sess, res);
        }
        ClientMsg::Undo => {
            let res = crate::edit::undo(st, &sess.device);
            edit_reply(st, sess, res);
        }
        ClientMsg::Processes { open: true, sort } => st.procs.open(sess, sort),
        ClientMsg::Processes { open: false, .. } => st.procs.close(sess.id),
        // Every WebSocket session belongs to a paired device (the token was checked on upgrade)
        // or is the PC editor (loopback only); both may end a task from the Processes sheet.
        ClientMsg::Kill { pid, name } => {
            let who = if sess.pc_editor { crate::app::PC_EDITOR.to_string() } else { st.device_name(&sess.device) };
            crate::procs::request_kill(sess.clone(), who, pid, name)
        }
        ClientMsg::AsDevice { name } if sess.pc_editor => view_as(st, sess, name),
        ClientMsg::AsDevice { .. } => tracing::warn!("device {}: as_device ignored", sess.device.0),
        ClientMsg::LyricsSub { on } => crate::lyrics::subscribe(st, sess, on),
        ClientMsg::ThemeImport { url } => {
            crate::omarchy::start(st, sess, &url);
        }
        ClientMsg::ThemeDelete { name } => crate::omarchy::delete(st, sess, &name),
        ClientMsg::Ping => {}
        ClientMsg::NotifyState { .. } => tracing::debug!("device {}: notify_state ignored on a deck session", sess.device.0),
        ClientMsg::Viewport { .. } if sess.pc_editor => {}
        ClientMsg::Viewport { w, h, dpr } => {
            let name = st.device_name(&sess.device);
            let vp = Viewport { w: w.min(16_384), h: h.min(16_384), dpr: if dpr.is_finite() { dpr.clamp(0.25, 8.0) } else { 1.0 } };
            match st.devices.set_viewport(&name, vp) {
                Ok(true) => st.refresh_pc_editors(),
                Ok(false) => {}
                Err(e) => tracing::warn!("could not store the viewport of {name:?}: {e}"),
            }
        }
    }
}

fn edit_reply(st: &AppState, sess: &Session, res: Result<u64, String>) {
    let can_undo = crate::edit::can_undo(st, &sess.device);
    sess.send(match res {
        Ok(rev) => ServerMsg::EditResult { ok: true, msg: None, rev: Some(rev), can_undo },
        Err(e) => {
            tracing::info!("device {}: edit refused: {e}", sess.device.0);
            ServerMsg::EditResult { ok: false, msg: Some(e), rev: None, can_undo }
        }
    });
}

fn nav_cmd(m: NavMsg) -> Result<NavCmd, String> {
    Ok(match m {
        NavMsg::Folder(id) => NavCmd::Folder(id),
        NavMsg::Back => NavCmd::Back,
        NavMsg::Profile(p) => NavCmd::Profile(p),
        NavMsg::OpenScreen(s) => NavCmd::OpenScreen(screen(&s)?),
        NavMsg::ToggleLock => NavCmd::ToggleLock,
        NavMsg::Home => return Err("home is handled by the session".into()),
    })
}

fn screen(name: &str) -> Result<Screen, String> {
    match name {
        "agents" => Ok(Screen::Agents),
        "deck" => Ok(Screen::Deck),
        "lyrics" => Ok(Screen::Lyrics),
        // The task list is a sheet the device opens over its deck by itself; if the press
        // reaches the host anyway (an older client), it just shows the deck.
        "processes" => Ok(Screen::Deck),
        other => Err(format!("unknown screen \"{other}\"")),
    }
}

/// Navigation actions from config; `None` for everything else.
pub(crate) fn action_nav(a: &Action) -> Option<Result<NavCmd, String>> {
    Some(Ok(match a {
        Action::Folder(id) => NavCmd::Folder(id.clone()),
        Action::Back => NavCmd::Back,
        Action::Profile(p) => NavCmd::Profile(p.clone()),
        Action::OpenScreen(s) => match screen(s) {
            Ok(s) => NavCmd::OpenScreen(s),
            Err(e) => return Some(Err(e)),
        },
        _ => return None,
    }))
}

pub(crate) fn navigate(st: &AppState, sess: &Session, cmd: NavCmd) {
    let cfg = st.config.load();
    let res = sess.nav.lock().unwrap().apply(cmd, &cfg, &st.session_device_name(sess));
    match res {
        Ok(()) => sess.mark_dirty(),
        Err(e) => sess.send(ServerMsg::banner("error", e)),
    }
}

/// `tile_id` may name a widget sub-target: `"<tile>#next"`, `"<tile>#mute"`, ...
fn press(st: &AppState, sess: &Session, tile_id: &str, kind: PressKind) {
    let (tile_id, sub) = match tile_id.rsplit_once('#') {
        Some((t, s)) if crate::widgets::SUB_TARGETS.contains(&s) => (t, Some(s)),
        _ => (tile_id, None),
    };
    match st.widgets.press(sess, tile_id, sub, kind) {
        WidgetPress::NotWidget => {}
        WidgetPress::Handled => return,
        WidgetPress::Run(action) => return st.handler().action(sess, tile_id, action),
        WidgetPress::Ignored => {
            tracing::debug!("device {}: no widget target {tile_id}#{}", sess.device.0, sub.unwrap_or(""));
            return;
        }
    }
    let action = {
        let cfg = st.config.load();
        let device = st.session_device_name(sess);
        let nav = sess.nav.lock().unwrap();
        let Some(tile) = tile_by_id(&cfg, &device, &nav, tile_id) else {
            tracing::debug!("device {}: press on unknown tile {tile_id}", sess.device.0);
            return;
        };
        let slot = match kind {
            PressKind::Tap => &tile.on.tap,
            PressKind::Long => &tile.on.long,
            PressKind::Double => &tile.on.double,
            PressKind::Hold => &tile.on.hold,
        };
        match slot {
            Some(a) => a.clone(),
            None => return,
        }
    };
    match action_nav(&action) {
        Some(Ok(cmd)) => navigate(st, sess, cmd),
        Some(Err(e)) => sess.send(ServerMsg::banner("error", e)),
        None => st.handler().action(sess, tile_id, action),
    }
}
