//! Running tile actions on Windows: keystrokes, text, launching, media keys, power.
//!
//! Everything that touches the OS goes through [`Backend`], so [`run_action`] is testable with
//! [`RecordingBackend`]. [`KeyGuard`] is the watchdog: any key an action pressed is released when
//! the guard drops, whether the action finished, failed, panicked or its task was aborted.
pub mod input;
pub mod media;
pub mod power;
pub mod runner;
pub mod system;

use std::fmt;
use std::future::Future;
use std::pin::Pin;
use std::time::Duration;
use tessel_core::config::{Action, MediaCmd, PowerCmd};
use tessel_core::NavCmd;

pub use enigo::Key;
pub use input::{parse_hotkey, KeyGuard};
pub use runner::ActionRunner;

/// How long a hotkey is held before its keys are released. Some apps ignore a chord whose
/// down and up events arrive in the same millisecond.
pub const KEY_HOLD: Duration = Duration::from_millis(15);

pub type Result<T> = std::result::Result<T, ActionError>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActionError {
    /// Foreground window is elevated; Windows (UIPI) would silently drop our input.
    Elevated,
    /// Another action held the input gate for too long; this press was dropped, not queued.
    Busy,
    BadHotkey(String),
    Failed(String),
}

impl fmt::Display for ActionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ActionError::Elevated => f.write_str("target window is admin; Tessel can't send keys to it"),
            ActionError::Busy => f.write_str("busy: another action is sending keys"),
            ActionError::BadHotkey(m) | ActionError::Failed(m) => f.write_str(m),
        }
    }
}
impl std::error::Error for ActionError {}

/// The OS operations actions need. Implemented by [`RealBackend`] and, for tests, [`RecordingBackend`].
pub trait Backend: Send + Sync {
    fn key_down(&self, k: Key);
    fn key_up(&self, k: Key);
    fn text(&self, s: &str);
    fn launch(&self, path: &str, args: &[String]) -> anyhow::Result<()>;
    fn open_url(&self, u: &str) -> anyhow::Result<()>;
    fn media(&self, c: MediaCmd) -> anyhow::Result<()>;
    fn power(&self, c: PowerCmd) -> anyhow::Result<()>;
    /// True if the foreground window belongs to an elevated process we cannot inject input into.
    fn foreground_elevated(&self) -> bool;
    /// End the process that owns the foreground window; returns its image name.
    fn kill_foreground(&self) -> anyhow::Result<String> {
        anyhow::bail!("closing the app in front is not supported here")
    }
    /// Bring a window of the process named `app` to the front; false if none is open.
    fn focus_app(&self, _app: &str) -> anyhow::Result<bool> {
        anyhow::bail!("bringing an app to the front is not supported here")
    }
}

/// Where navigation actions inside a `multi` go. The WS session implements this by navigating
/// that device; tests record the commands.
pub trait NavSink: Send {
    fn nav(&mut self, cmd: NavCmd) -> std::result::Result<(), String>;
    /// A short success note for the device that pressed (e.g. "Closed chrome.exe").
    fn notice(&mut self, _text: String) {}
}

/// Serialises input emission across devices. Held only around one atomic input step (a hotkey
/// press/hold/release, or one `text`), never across `delay_ms` waits. A step that can't get it
/// within [`GATE_WAIT`] fails with [`ActionError::Busy`] instead of queueing, so a stale tap can't
/// fire seconds later into whatever window is focused by then.
#[derive(Default)]
pub struct InputGate(tokio::sync::Mutex<()>);

/// How long a step waits for the [`InputGate`] before the press is dropped.
pub const GATE_WAIT: Duration = Duration::from_millis(500);

impl InputGate {
    pub async fn acquire(&self) -> Result<tokio::sync::MutexGuard<'_, ()>> {
        tokio::time::timeout(GATE_WAIT, self.0.lock()).await.map_err(|_| ActionError::Busy)
    }
}

async fn enter<'g>(gate: Option<&'g InputGate>) -> Result<Option<tokio::sync::MutexGuard<'g, ()>>> {
    match gate {
        Some(g) => g.acquire().await.map(Some),
        None => Ok(None),
    }
}

fn failed(e: impl fmt::Display) -> ActionError {
    ActionError::Failed(e.to_string())
}

fn guard_elevated(b: &dyn Backend) -> Result<()> {
    if b.foreground_elevated() { Err(ActionError::Elevated) } else { Ok(()) }
}

/// Run one action to completion. `Multi` waits each step's `delay_ms` *before* running that step.
/// Cancel-safe: dropping the future mid-way releases any held keys (see [`KeyGuard`]).
pub fn run_action<'a>(
    backend: &'a dyn Backend,
    a: &'a Action,
    nav: &'a mut dyn NavSink,
) -> Pin<Box<dyn Future<Output = Result<()>> + Send + 'a>> {
    run_action_gated(backend, a, nav, None)
}

/// [`run_action`] with input steps serialised through `gate`.
///
/// Known limit: elevation is checked once per step, so if focus moves to an elevated window
/// during the [`KEY_HOLD`] the key-ups can be dropped by UIPI. The window is ~15 ms.
pub fn run_action_gated<'a>(
    backend: &'a dyn Backend,
    a: &'a Action,
    nav: &'a mut dyn NavSink,
    gate: Option<&'a InputGate>,
) -> Pin<Box<dyn Future<Output = Result<()>> + Send + 'a>> {
    Box::pin(async move {
        match a {
            Action::Hotkey(spec) => {
                let keys = parse_hotkey(spec)?;
                let _turn = enter(gate).await?;
                guard_elevated(backend)?;
                let mut guard = KeyGuard::new(backend);
                for k in keys {
                    guard.press(k);
                }
                tokio::time::sleep(KEY_HOLD).await;
                drop(guard); // releases in reverse order
                Ok(())
            }
            Action::Text(s) => {
                let _turn = enter(gate).await?;
                guard_elevated(backend)?;
                backend.text(s);
                Ok(())
            }
            Action::Launch { path, args } => backend.launch(path, args).map_err(failed),
            Action::Url(u) => backend.open_url(u).map_err(failed),
            Action::Media(c) => backend.media(*c).map_err(failed),
            Action::Power(c) => backend.power(*c).map_err(failed),
            Action::Multi(steps) => {
                for step in steps {
                    if step.delay_ms > 0 {
                        tokio::time::sleep(Duration::from_millis(step.delay_ms)).await;
                    }
                    run_action_gated(backend, &step.action, nav, gate).await?;
                }
                Ok(())
            }
            Action::Timer { .. } => Ok(()), // timers are a client-side widget; nothing for the host to do
            Action::Focus { app, path } => {
                if backend.focus_app(app).map_err(failed)? {
                    // Let the window take focus before a following step sends keys.
                    tokio::time::sleep(FOCUS_SETTLE).await;
                    return Ok(());
                }
                let shown = friendly_app_name(app);
                match path {
                    Some(p) => {
                        backend.launch(p, &[]).map_err(failed)?;
                        Err(ActionError::Failed(format!("{shown} wasn't open, so it's opening now. Tap again once it's up.")))
                    }
                    None => Err(ActionError::Failed(format!("{shown} isn't open on the PC."))),
                }
            }
            Action::KillActive => {
                let name = backend.kill_foreground().map_err(failed)?;
                nav.notice(format!("Closed {name}"));
                Ok(())
            }
            Action::Folder(_) | Action::Back | Action::Profile(_) | Action::OpenScreen(_) => {
                match crate::ws::action_nav(a) {
                    Some(Ok(cmd)) => nav.nav(cmd).map_err(ActionError::Failed),
                    Some(Err(e)) => Err(ActionError::Failed(e)),
                    None => Ok(()),
                }
            }
        }
    })
}

/// The name people know an app by: `Code.exe` → "VS Code", else the image name without `.exe`.
fn friendly_app_name(app: &str) -> &str {
    if app.eq_ignore_ascii_case("code.exe") {
        return "VS Code";
    }
    app.strip_suffix(".exe").or_else(|| app.strip_suffix(".EXE")).unwrap_or(app)
}

/// Pause after bringing a window forward, before the next step's keys go out.
pub const FOCUS_SETTLE: Duration = Duration::from_millis(150);

/// The real Windows backend.
pub struct RealBackend {
    keyboard: std::sync::Mutex<enigo::Enigo>,
}

impl RealBackend {
    /// Never panics on a poisoned lock: key releases must still go out after a panic elsewhere.
    fn kb(&self) -> std::sync::MutexGuard<'_, enigo::Enigo> {
        self.keyboard.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl RealBackend {
    pub fn new() -> anyhow::Result<Self> {
        let e = enigo::Enigo::new(&enigo::Settings::default())?;
        Ok(Self { keyboard: std::sync::Mutex::new(e) })
    }
}

impl Backend for RealBackend {
    fn key_down(&self, k: Key) {
        input::send_key(&mut self.kb(), k, enigo::Direction::Press);
    }
    fn key_up(&self, k: Key) {
        input::send_key(&mut self.kb(), k, enigo::Direction::Release);
    }
    fn text(&self, s: &str) {
        input::send_text(&mut self.kb(), s);
    }
    fn launch(&self, path: &str, args: &[String]) -> anyhow::Result<()> {
        system::launch(path, args)
    }
    fn open_url(&self, u: &str) -> anyhow::Result<()> {
        system::open_url(u)
    }
    fn media(&self, c: MediaCmd) -> anyhow::Result<()> {
        media::send(&mut self.kb(), c)
    }
    fn power(&self, c: PowerCmd) -> anyhow::Result<()> {
        power::run(c)
    }
    fn foreground_elevated(&self) -> bool {
        system::foreground_elevated()
    }
    fn kill_foreground(&self) -> anyhow::Result<String> {
        let (pid, name) = system::foreground_process().ok_or_else(|| anyhow::anyhow!("no app is in front"))?;
        if SHELL.iter().any(|s| s.eq_ignore_ascii_case(&name)) {
            anyhow::bail!("the desktop is in front, not an app");
        }
        crate::procs::kill(pid, &name).map_err(|e| anyhow::anyhow!("couldn't close {name}: {e}"))?;
        Ok(name)
    }
    fn focus_app(&self, app: &str) -> anyhow::Result<bool> {
        Ok(system::focus_app(app))
    }
}

/// Windows shell processes that own the desktop and taskbar: "close the app in front" never
/// ends them (that would take the taskbar down, not close an app).
const SHELL: [&str; 4] = ["explorer.exe", "ShellExperienceHost.exe", "StartMenuExperienceHost.exe", "SearchHost.exe"];

#[cfg(any(test, feature = "test-util"))]
pub use recording::{Call, RecordingBackend};

#[cfg(any(test, feature = "test-util"))]
mod recording {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Mutex;

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub enum Call {
        KeyDown(Key),
        KeyUp(Key),
        Text(String),
        Launch(String, Vec<String>),
        OpenUrl(String),
        Media(MediaCmd),
        Power(PowerCmd),
        KillForeground,
        Focus(String),
    }

    /// Records every call instead of touching the OS.
    #[derive(Default)]
    pub struct RecordingBackend {
        calls: Mutex<Vec<Call>>,
        elevated: AtomicBool,
        /// Process names `focus_app` finds open.
        open_apps: Mutex<Vec<String>>,
    }

    impl RecordingBackend {
        pub fn new() -> Self {
            Self::default()
        }
        pub fn calls(&self) -> Vec<Call> {
            self.calls.lock().unwrap_or_else(|e| e.into_inner()).clone()
        }
        pub fn set_open(&self, app: &str) {
            self.open_apps.lock().unwrap_or_else(|e| e.into_inner()).push(app.to_ascii_lowercase());
        }
        pub fn set_elevated(&self, v: bool) {
            self.elevated.store(v, Ordering::SeqCst);
        }
        fn rec(&self, c: Call) {
            self.calls.lock().unwrap_or_else(|e| e.into_inner()).push(c);
        }
    }

    impl Backend for RecordingBackend {
        fn key_down(&self, k: Key) { self.rec(Call::KeyDown(k)) }
        fn key_up(&self, k: Key) { self.rec(Call::KeyUp(k)) }
        fn text(&self, s: &str) { self.rec(Call::Text(s.into())) }
        fn launch(&self, path: &str, args: &[String]) -> anyhow::Result<()> {
            self.rec(Call::Launch(path.into(), args.to_vec()));
            Ok(())
        }
        fn open_url(&self, u: &str) -> anyhow::Result<()> {
            self.rec(Call::OpenUrl(u.into()));
            Ok(())
        }
        fn media(&self, c: MediaCmd) -> anyhow::Result<()> {
            self.rec(Call::Media(c));
            Ok(())
        }
        fn power(&self, c: PowerCmd) -> anyhow::Result<()> {
            self.rec(Call::Power(c));
            Ok(())
        }
        fn foreground_elevated(&self) -> bool {
            self.elevated.load(Ordering::SeqCst)
        }
        fn kill_foreground(&self) -> anyhow::Result<String> {
            self.rec(Call::KillForeground);
            Ok("notepad.exe".into())
        }
        fn focus_app(&self, app: &str) -> anyhow::Result<bool> {
            self.rec(Call::Focus(app.into()));
            Ok(self.open_apps.lock().unwrap_or_else(|e| e.into_inner()).contains(&app.to_ascii_lowercase()))
        }
    }
}
