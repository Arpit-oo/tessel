//! Hotkey parsing, the key-release watchdog, and enigo keyboard helpers.
use super::{ActionError, Backend, Key, Result};
use enigo::{Direction, Enigo, Keyboard};

/// Releases every key it pressed, in reverse order, when dropped.
pub struct KeyGuard<'a> {
    backend: &'a dyn Backend,
    down: Vec<Key>,
}

impl<'a> KeyGuard<'a> {
    pub fn new(backend: &'a dyn Backend) -> Self {
        Self { backend, down: vec![] }
    }

    pub fn press(&mut self, k: Key) {
        self.backend.key_down(k);
        self.down.push(k);
    }
}

impl Drop for KeyGuard<'_> {
    fn drop(&mut self) {
        // Attempt every release even if one panics (and never panic out of drop).
        while let Some(k) = self.down.pop() {
            let b = self.backend;
            if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| b.key_up(k))).is_err() {
                tracing::error!("releasing {k:?} panicked");
            }
        }
    }
}

fn bad(spec: &str, why: impl std::fmt::Display) -> ActionError {
    ActionError::BadHotkey(format!("bad hotkey \"{spec}\": {why}"))
}

/// Parse `"ctrl+shift+b"` into keys in press order. Names are case-insensitive.
pub fn parse_hotkey(spec: &str) -> Result<Vec<Key>> {
    if spec.trim().is_empty() {
        return Err(bad(spec, "empty"));
    }
    spec.split('+').map(|t| key_named(t.trim()).ok_or_else(|| bad(spec, format!("unknown key \"{}\"", t.trim())))).collect()
}

fn key_named(name: &str) -> Option<Key> {
    let n = name.to_ascii_lowercase();
    let k = match n.as_str() {
        "ctrl" | "control" => Key::Control,
        "shift" => Key::Shift,
        "alt" => Key::Alt,
        "win" | "windows" | "meta" | "super" | "cmd" => Key::Meta,
        "enter" | "return" => Key::Return,
        "esc" | "escape" => Key::Escape,
        "tab" => Key::Tab,
        "space" => Key::Space,
        "backspace" => Key::Backspace,
        "delete" | "del" => Key::Delete,
        "insert" | "ins" => Key::Insert,
        "home" => Key::Home,
        "end" => Key::End,
        "pageup" | "pgup" => Key::PageUp,
        "pagedown" | "pgdn" => Key::PageDown,
        "up" => Key::UpArrow,
        "down" => Key::DownArrow,
        "left" => Key::LeftArrow,
        "right" => Key::RightArrow,
        "capslock" => Key::CapsLock,
        "printscreen" | "prtsc" => Key::PrintScr,
        // Layout-dependent: sends whatever key produces '+' (the =/+ key on US layouts).
        "plus" => Key::Unicode('+'),
        _ => return fkey(&n).or_else(|| single_char(&n)),
    };
    Some(k)
}

fn fkey(n: &str) -> Option<Key> {
    const F: [Key; 24] = [
        Key::F1, Key::F2, Key::F3, Key::F4, Key::F5, Key::F6, Key::F7, Key::F8, Key::F9, Key::F10, Key::F11, Key::F12,
        Key::F13, Key::F14, Key::F15, Key::F16, Key::F17, Key::F18, Key::F19, Key::F20, Key::F21, Key::F22, Key::F23, Key::F24,
    ];
    let num: usize = n.strip_prefix('f')?.parse().ok()?;
    (1..=24).contains(&num).then(|| F[num - 1])
}

fn single_char(n: &str) -> Option<Key> {
    let mut it = n.chars();
    match (it.next(), it.next()) {
        (Some(c), None) if c.is_ascii_graphic() && c != '+' => Some(Key::Unicode(c)),
        _ => None,
    }
}

pub(super) fn send_key(e: &mut Enigo, k: Key, d: Direction) {
    if let Err(err) = e.key(k, d) {
        tracing::warn!("key {k:?} {d:?} failed: {err}");
    }
}

pub(super) fn send_text(e: &mut Enigo, s: &str) {
    if let Err(err) = e.text(s) {
        tracing::warn!("typing text failed: {err}");
    }
}
