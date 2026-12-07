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
    BadHotkey(String),
    Failed(String),
}

impl fmt::Display for ActionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ActionError::Elevated => f.write_str("target window is admin; Tessel can't send keys to it"),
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
}

/// Where navigation actions inside a `multi` go. The WS session implements this by navigating
/// that device; tests record the commands.
pub trait NavSink: Send {
    fn nav(&mut self, cmd: NavCmd) -> std::result::Result<(), String>;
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
    Box::pin(async move {
        match a {
            Action::Hotkey(spec) => {
                let keys = parse_hotkey(spec)?;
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
                    run_action(backend, &step.action, nav).await?;
                }
                Ok(())
            }
            Action::Timer { .. } => Ok(()), // timers are a client-side widget; nothing for the host to do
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

/// The real Windows backend.
pub struct RealBackend {
    keyboard: std::sync::Mutex<enigo::Enigo>,
}

impl RealBackend {
    pub fn new() -> anyhow::Result<Self> {
        let e = enigo::Enigo::new(&enigo::Settings::default())?;
        Ok(Self { keyboard: std::sync::Mutex::new(e) })
    }
}

impl Backend for RealBackend {
    fn key_down(&self, k: Key) {
        input::send_key(&mut self.keyboard.lock().unwrap(), k, enigo::Direction::Press);
    }
    fn key_up(&self, k: Key) {
        input::send_key(&mut self.keyboard.lock().unwrap(), k, enigo::Direction::Release);
    }
    fn text(&self, s: &str) {
        input::send_text(&mut self.keyboard.lock().unwrap(), s);
    }
    fn launch(&self, path: &str, args: &[String]) -> anyhow::Result<()> {
        system::launch(path, args)
    }
    fn open_url(&self, u: &str) -> anyhow::Result<()> {
        system::open_url(u)
    }
    fn media(&self, c: MediaCmd) -> anyhow::Result<()> {
        media::send(&mut self.keyboard.lock().unwrap(), c)
    }
    fn power(&self, c: PowerCmd) -> anyhow::Result<()> {
        power::run(c)
    }
    fn foreground_elevated(&self) -> bool {
        system::foreground_elevated()
    }
}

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
    }

    /// Records every call instead of touching the OS.
    #[derive(Default)]
    pub struct RecordingBackend {
        calls: Mutex<Vec<Call>>,
        elevated: AtomicBool,
    }

    impl RecordingBackend {
        pub fn new() -> Self {
            Self::default()
        }
        pub fn calls(&self) -> Vec<Call> {
            self.calls.lock().unwrap().clone()
        }
        pub fn set_elevated(&self, v: bool) {
            self.elevated.store(v, Ordering::SeqCst);
        }
        fn rec(&self, c: Call) {
            self.calls.lock().unwrap().push(c);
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
    }
}
