//! Countdown timers, one per tile id, persisted in `timers.toml` so they survive a restart.
//!
//! A running timer stores its wall-clock end time, so time passes while the host is off. Every
//! method takes `now_ms` (wall-clock ms since the Unix epoch) instead of reading the clock.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// What the client gets: `{remaining_s, total_s, running}`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct TimerState {
    pub remaining_s: u64,
    pub total_s: u64,
    pub running: bool,
}

impl TimerState {
    /// A timer that was never started.
    pub fn idle(minutes: u32) -> Self {
        let total_s = u64::from(minutes) * 60;
        Self { remaining_s: total_s, total_s, running: false }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Entry {
    total_s: u64,
    /// Seconds left while paused (ignored while running).
    remaining_s: u64,
    /// Wall-clock end while running.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ends_at_ms: Option<u64>,
}

impl Entry {
    fn remaining_ms(&self, now_ms: u64) -> u64 {
        match self.ends_at_ms {
            Some(end) => end.saturating_sub(now_ms),
            None => self.remaining_s * 1000,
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

    /// State of `tile`, whose config says `minutes`. A stopped timer whose length changed in
    /// config starts over with the new length; a running one keeps going until reset.
    pub fn state(&self, tile: &str, minutes: u32, now_ms: u64) -> TimerState {
        match self.entries.get(tile) {
            Some(e) if e.ends_at_ms.is_some() || e.total_s == u64::from(minutes) * 60 => TimerState {
                remaining_s: e.remaining_ms(now_ms).div_ceil(1000),
                total_s: e.total_s,
                running: e.ends_at_ms.is_some(),
            },
            _ => TimerState::idle(minutes),
        }
    }

    /// Tap: start (from full if it finished), or pause.
    pub fn toggle(&mut self, tile: &str, minutes: u32, now_ms: u64) {
        let s = self.state(tile, minutes, now_ms);
        let entry = if s.running {
            Entry { total_s: s.total_s, remaining_s: s.remaining_s, ends_at_ms: None }
        } else {
            let left = if s.remaining_s == 0 { s.total_s } else { s.remaining_s };
            Entry { total_s: s.total_s, remaining_s: left, ends_at_ms: Some(now_ms + left * 1000) }
        };
        self.entries.insert(tile.to_string(), entry);
        self.save();
    }

    /// Long press: back to full, stopped.
    pub fn reset(&mut self, tile: &str) {
        if self.entries.remove(tile).is_some() {
            self.save();
        }
    }

    /// Stop timers that reached zero; returns their tile ids.
    pub fn tick(&mut self, now_ms: u64) -> Vec<String> {
        let mut done = vec![];
        for (tile, e) in &mut self.entries {
            if e.ends_at_ms.is_some_and(|end| end <= now_ms) {
                *e = Entry { total_s: e.total_s, remaining_s: 0, ends_at_ms: None };
                done.push(tile.clone());
            }
        }
        if !done.is_empty() {
            self.save();
        }
        done
    }

    pub fn any_running(&self) -> bool {
        self.entries.values().any(|e| e.ends_at_ms.is_some())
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
