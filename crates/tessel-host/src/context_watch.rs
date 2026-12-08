//! Foreground-app watcher: when the focused window changes, every unlocked session follows the
//! `[[context]]` rule for the new exe. `apply_foreground` is the testable core; the Win32 thread
//! only feeds exe names into it.
use crate::app::AppState;
use std::path::Path;
use std::sync::{Arc, OnceLock};
use tokio::sync::mpsc::{unbounded_channel, UnboundedSender};
use windows::core::PWSTR;
use windows::Win32::Foundation::{CloseHandle, HWND};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Accessibility::{SetWinEventHook, HWINEVENTHOOK};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetForegroundWindow, GetMessageW, GetWindowThreadProcessId, TranslateMessage, EVENT_SYSTEM_FOREGROUND,
    MSG, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS,
};

/// Let every unlocked session follow the context rule for `exe`; sessions whose profile changed
/// are marked dirty (so they push a new snapshot). The exe is remembered for sessions that start
/// later. Returns how many changed.
pub fn apply_foreground(state: &AppState, exe: &str) -> usize {
    *state.foreground.lock().unwrap() = Some(exe.to_string());
    let cfg = state.config.load();
    let sessions: Vec<_> = state.sessions.lock().unwrap().values().cloned().collect();
    let mut changed = 0;
    // The PC editor runs in the browser that is in the foreground: it never follows. Notify-role
    // sessions show no deck.
    for s in sessions.into_iter().filter(|s| !s.pc_editor && !s.notify) {
        let device = state.device_name(&s.device);
        if s.nav.lock().unwrap().follow_context(exe, &cfg, &device) {
            s.mark_dirty();
            changed += 1;
        }
    }
    if let Some(p) = tessel_core::match_context(&cfg.global.context, exe) {
        tracing::debug!("foreground exe={exe} profile={p} sessions_changed={changed}");
    }
    changed
}

static TX: OnceLock<UnboundedSender<String>> = OnceLock::new();

/// Start watching the foreground window. Must be called inside a tokio runtime.
pub fn spawn(state: Arc<AppState>) {
    let (tx, mut rx) = unbounded_channel::<String>();
    if TX.set(tx).is_err() {
        tracing::warn!("context watcher already running");
        return;
    }
    tokio::spawn(async move {
        let mut last = String::new();
        while let Some(exe) = rx.recv().await {
            if exe.is_empty() || exe == last {
                continue;
            }
            apply_foreground(&state, &exe);
            last = exe;
        }
    });
    let spawned = std::thread::Builder::new().name("context-watch".into()).spawn(|| unsafe {
        // Report the window that is focused right now, then follow changes.
        report(GetForegroundWindow());
        let hook = SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            None,
            Some(on_foreground),
            0,
            0,
            WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
        );
        if hook.0.is_null() {
            tracing::warn!("SetWinEventHook failed; context switching disabled");
            return;
        }
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    });
    if let Err(e) = spawned {
        tracing::warn!("could not start context watcher thread: {e}");
    }
}

unsafe extern "system" fn on_foreground(_h: HWINEVENTHOOK, _event: u32, hwnd: HWND, _id_object: i32, _id_child: i32, _thread: u32, _time: u32) {
    report(hwnd);
}

/// Resolve the exe of `hwnd`'s process and send it to the consumer. Own process is skipped.
fn report(hwnd: HWND) {
    let Some(tx) = TX.get() else { return };
    if let Some(exe) = exe_of(hwnd) {
        let _ = tx.send(exe);
    }
}

fn exe_of(hwnd: HWND) -> Option<String> {
    if hwnd.0.is_null() {
        return None;
    }
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    if pid == 0 || pid == std::process::id() {
        return None;
    }
    let proc = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
    let mut buf = [0u16; 1024];
    let mut len = buf.len() as u32;
    let r = unsafe { QueryFullProcessImageNameW(proc, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len) };
    let _ = unsafe { CloseHandle(proc) };
    r.ok()?;
    let path = String::from_utf16_lossy(&buf[..len as usize]);
    let name = Path::new(&path).file_name()?.to_string_lossy().into_owned();
    Some(name)
}
