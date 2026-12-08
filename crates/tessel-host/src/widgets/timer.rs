//! Timers (countdown or stopwatch), one per timer key, persisted in `timers.toml` so they
//! survive a restart. A key is a timer tile's id, or `"<clock tile>#timer"` for a clock card's
//! timer face.
//!
//! A running timer stores wall-clock times (a countdown its end, a stopwatch its start), so time
//! passes while the host is off. Every method takes `now_ms` (wall-clock ms since the Unix epoch)
//! instead of reading the clock.
//!
//! The config gives a timer's length and mode; a preset picked on the card (`#m5`, `#sw`)
//! overrides them until the config itself changes.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
pub use tessel_core::config::TimerMode;

/// A timer's settings from config (`minutes`, `mode`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TimerCfg {
    pub minutes: u32,
    pub mode: TimerMode,
}

impl From<u32> for TimerCfg {
    /// A countdown of `minutes`.
    fn from(minutes: u32) -> Self {
        Self { minutes, mode: TimerMode::Countdown }
    }
}

/// A clock card's timer face: config has no timer for it, so it starts as this.
pub const CLOCK_FACE_TIMER: TimerCfg = TimerCfg { minutes: 5, mode: TimerMode::Countdown };

/// A chip on the timer card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Preset {
    Minutes(u32),
    Stopwatch,
}

/// Countdown lengths the card offers (sub-targets `m1`, `m5`, `m10`, `m25`).
pub const PRESET_MINUTES: [u32; 4] = [1, 5, 10, 25];

impl Preset {
    /// The chip a sub-target names: `"m5"` → 5 minutes, `"sw"` → stopwatch.
    pub fn from_sub(sub: &str) -> Option<Self> {
        if sub == "sw" {
            return Some(Self::Stopwatch);
        }
        let m: u32 = sub.strip_prefix('m')?.parse().ok()?;
        PRESET_MINUTES.contains(&m).then_some(Self::Minutes(m))
    }
}

/// What the client gets: `{remaining_s, total_s, running, mode, elapsed_s}`. A countdown fills
/// `remaining_s`/`total_s`; a stopwatch fills `elapsed_s` (and has both at zero).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct TimerState {
    pub remaining_s: u64,
    pub total_s: u64,
    pub running: bool,
    pub mode: TimerMode,
    pub elapsed_s: u64,
}

impl TimerState {
    /// A timer that was never started.
    pub fn idle(cfg: impl Into<TimerCfg>) -> Self {
        Entry::fresh(cfg.into()).view(0)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Entry {
    #[serde(default)]
    mode: TimerMode,
    /// Countdown length.
    total_s: u64,
    /// Countdown: seconds left while paused (ignored while running).
    remaining_s: u64,
    /// Countdown: wall-clock end while running.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ends_at_ms: Option<u64>,
    /// Stopwatch: time counted before the current run.
    #[serde(default, skip_serializing_if = "is_zero")]
    elapsed_ms: u64,
    /// Stopwatch: wall-clock start of the current run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    started_ms: Option<u64>,
    /// Config this entry was made under. Absent in older files: a countdown of `total_s`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    base_minutes: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    base_mode: Option<TimerMode>,
}

fn is_zero(v: &u64) -> bool {
    *v == 0
}

impl Entry {
    /// Stopped at the start, counting `mode` with `total_s`, made under `base`.
    fn new(mode: TimerMode, total_s: u64, base: TimerCfg) -> Self {
        Self {
            mode,
            total_s,
            remaining_s: total_s,
            ends_at_ms: None,
            elapsed_ms: 0,
            started_ms: None,
            base_minutes: Some(base.minutes),
            base_mode: Some(base.mode),
        }
    }

    /// The timer `cfg` describes, stopped at the start.
    fn fresh(cfg: TimerCfg) -> Self {
        let total_s = match cfg.mode {
            TimerMode::Countdown => u64::from(cfg.minutes) * 60,
            TimerMode::Stopwatch => 0,
        };
        Self::new(cfg.mode, total_s, cfg)
    }

    fn base(&self) -> TimerCfg {
        TimerCfg {
            minutes: self.base_minutes.unwrap_or((self.total_s / 60) as u32),
            mode: self.base_mode.unwrap_or(TimerMode::Countdown),
        }
    }

    fn running(&self) -> bool {
        self.ends_at_ms.is_some() || self.started_ms.is_some()
    }

    /// Still this tile's timer under `cfg`: running (it runs until reset), or made under it.
    fn applies(&self, cfg: TimerCfg) -> bool {
        self.running() || self.base() == cfg
    }

    fn remaining_ms(&self, now_ms: u64) -> u64 {
        match self.ends_at_ms {
            Some(end) => end.saturating_sub(now_ms),
            None => self.remaining_s * 1000,
        }
    }

    fn elapsed_ms(&self, now_ms: u64) -> u64 {
        self.elapsed_ms + self.started_ms.map_or(0, |s| now_ms.saturating_sub(s))
    }

    fn view(&self, now_ms: u64) -> TimerState {
        match self.mode {
            TimerMode::Countdown => TimerState {
                remaining_s: self.remaining_ms(now_ms).div_ceil(1000),
                total_s: self.total_s,
                running: self.ends_at_ms.is_some(),
                mode: self.mode,
                elapsed_s: 0,
            },
            TimerMode::Stopwatch => TimerState {
                remaining_s: 0,
                total_s: 0,
                running: self.started_ms.is_some(),
                mode: self.mode,
                elapsed_s: self.elapsed_ms(now_ms) / 1000,
            },
        }
    }
}

pub struct Timers {
    path: PathBuf,
    entries: BTreeMap<String, Entry>,
}

impl Timers {
    /// Load from `path`; a missing or unreadable file gives no timers.
    pub fn load(path: &Path) -> Self {
        let entries = match std::fs::read_to_string(path) {
            Ok(s) => toml::from_str(&s).unwrap_or_else(|e| {
                tracing::warn!("ignoring {}: {e}", path.display());
                BTreeMap::new()
            }),
            Err(_) => BTreeMap::new(),
        };
        Self { path: path.to_path_buf(), entries }
    }

    /// The timer `key` runs under `cfg`: its entry if that still applies, else a fresh one. A
    /// stopped timer whose config changed starts over with the new config; a running one keeps
    /// going until reset.
    fn current(&self, key: &str, cfg: TimerCfg) -> Entry {
        match self.entries.get(key) {
            Some(e) if e.applies(cfg) => e.clone(),
            _ => Entry::fresh(cfg),
        }
    }

    /// State of `key`, whose config says `cfg`.
    pub fn state(&self, key: &str, cfg: impl Into<TimerCfg>, now_ms: u64) -> TimerState {
        self.current(key, cfg.into()).view(now_ms)
    }

    /// Tap: start (a finished countdown from full), or pause.
    pub fn toggle(&mut self, key: &str, cfg: impl Into<TimerCfg>, now_ms: u64) {
        let mut e = self.current(key, cfg.into());
        match e.mode {
            TimerMode::Countdown if e.ends_at_ms.is_some() => {
                e.remaining_s = e.remaining_ms(now_ms).div_ceil(1000);
                e.ends_at_ms = None;
            }
            TimerMode::Countdown => {
                let left = if e.remaining_s == 0 { e.total_s } else { e.remaining_s };
                e.remaining_s = left;
                e.ends_at_ms = Some(now_ms + left * 1000);
            }
            TimerMode::Stopwatch => match e.started_ms.take() {
                Some(start) => e.elapsed_ms += now_ms.saturating_sub(start),
                None => e.started_ms = Some(now_ms),
            },
        }
        self.entries.insert(key.to_string(), e);
        self.save();
    }

    /// Long press: back to the start, stopped. A preset picked on the card stays picked.
    pub fn reset(&mut self, key: &str, cfg: impl Into<TimerCfg>) {
        let cfg = cfg.into();
        let fresh = Entry::fresh(cfg);
        let keep = match self.entries.get(key) {
            Some(e) if e.base() == cfg && (e.mode, e.total_s) != (fresh.mode, fresh.total_s) => {
                Some(Entry::new(e.mode, e.total_s, cfg))
            }
            _ => None,
        };
        let changed = match keep {
            Some(e) => self.entries.insert(key.to_string(), e.clone()) != Some(e),
            None => self.entries.remove(key).is_some(),
        };
        if changed {
            self.save();
        }
    }

    /// A chip on the card: make `key` a stopped timer of that length (or a stopwatch). Refused
    /// (`false`) while it runs.
    pub fn preset(&mut self, key: &str, cfg: impl Into<TimerCfg>, preset: Preset) -> bool {
        let cfg = cfg.into();
        if self.current(key, cfg).running() {
            return false;
        }
        let e = match preset {
            Preset::Minutes(m) => Entry::new(TimerMode::Countdown, u64::from(m) * 60, cfg),
            Preset::Stopwatch => Entry::new(TimerMode::Stopwatch, 0, cfg),
        };
        self.entries.insert(key.to_string(), e);
        self.save();
        true
    }

    /// Stop countdowns that reached zero; returns their keys.
    pub fn tick(&mut self, now_ms: u64) -> Vec<String> {
        let mut done = vec![];
        for (key, e) in &mut self.entries {
            if e.ends_at_ms.is_some_and(|end| end <= now_ms) {
                e.remaining_s = 0;
                e.ends_at_ms = None;
                done.push(key.clone());
            }
        }
        if !done.is_empty() {
            self.save();
        }
        done
    }

    /// Drop the timers whose key `keep` refuses (their tile left the config), saving if any
    /// went. Returns how many went.
    pub fn retain(&mut self, mut keep: impl FnMut(&str) -> bool) -> usize {
        let before = self.entries.len();
        self.entries.retain(|k, _| keep(k));
        let gone = before - self.entries.len();
        if gone > 0 {
            self.save();
        }
        gone
    }

    /// The keys of the stored timers (tests and pruning).
    pub fn keys(&self) -> impl Iterator<Item = &str> {
        self.entries.keys().map(String::as_str)
    }

    pub fn any_running(&self) -> bool {
        self.entries.values().any(Entry::running)
    }

    fn save(&self) {
        let res = toml::to_string(&self.entries).map_err(anyhow::Error::from).and_then(|s| {
            let tmp = self.path.with_extension("toml.tmp");
            std::fs::write(&tmp, s)?;
            std::fs::rename(&tmp, &self.path)?;
            Ok(())
        });
        if let Err(e) = res {
            tracing::warn!("saving {}: {e}", self.path.display());
        }
    }
}
