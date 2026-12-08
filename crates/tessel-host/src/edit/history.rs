//! Edit history: `history/<entry-ts>-<device>.json`, one file per applied edit, newest 50 kept.
use super::EditOp;
use crate::devices::DeviceId;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Entries kept; older ones are deleted when a new one is recorded.
pub const KEEP: usize = 50;

/// One file an edit touched. Paths are relative to the config dir, with `/` separators.
/// `None` = the file did not exist (before) / was deleted (after).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FileChange {
    pub path: String,
    pub before: Option<String>,
    pub after: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Entry {
    pub device: String,
    pub op: serde_json::Value,
    pub files: Vec<FileChange>,
}

fn dir(config_dir: &Path) -> PathBuf {
    config_dir.join("history")
}

/// `(timestamp, device id, path)` of every entry, oldest first.
fn entries(config_dir: &Path) -> Vec<(u128, String, PathBuf)> {
    let Ok(rd) = std::fs::read_dir(dir(config_dir)) else { return vec![] };
    let mut all: Vec<_> = rd
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter_map(|p| {
            let stem = p.file_name()?.to_str()?.strip_suffix(".json")?;
            let (ts, device) = stem.split_once('-')?;
            Some((ts.parse().ok()?, device.to_string(), p.clone()))
        })
        .collect();
    all.sort();
    all
}

/// Store an applied edit, then drop all but the newest [`KEEP`] entries.
pub fn record(config_dir: &Path, device: &DeviceId, op: &EditOp, files: Vec<FileChange>) -> std::io::Result<()> {
    let all = entries(config_dir);
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    // Strictly after the newest entry, so file-name order is edit order even if the clock jumps.
    let ts = all.last().map_or(now, |(last, _, _)| now.max(last + 1));
    let entry = Entry {
        device: device.0.clone(),
        op: serde_json::to_value(op).unwrap_or_default(),
        files,
    };
    std::fs::create_dir_all(dir(config_dir))?;
    let path = dir(config_dir).join(format!("{ts:020}-{}.json", device.0));
    std::fs::write(&path, serde_json::to_string_pretty(&entry).expect("entry serializes"))?;
    let all = entries(config_dir);
    for (_, _, old) in all.iter().take(all.len().saturating_sub(KEEP)) {
        let _ = std::fs::remove_file(old);
    }
    Ok(())
}

/// The newest readable entry recorded by `device`, with its file path. Entries that cannot be
/// read or parsed are deleted (and logged) on the way, so they never block undo.
pub fn latest(config_dir: &Path, device: &DeviceId) -> Option<(PathBuf, Entry)> {
    let mine = entries(config_dir).into_iter().rev().filter(|(_, d, _)| d == &device.0);
    for (_, _, path) in mine {
        let parsed = std::fs::read_to_string(&path)
            .map_err(|e| e.to_string())
            .and_then(|t| serde_json::from_str::<Entry>(&t).map_err(|e| e.to_string()));
        match parsed {
            Ok(entry) => return Some((path, entry)),
            Err(e) => {
                tracing::warn!("dropping unreadable edit history entry {}: {e}", path.display());
                drop_entry(&path);
            }
        }
    }
    None
}

/// Whether `device` has a readable entry (unreadable ones are dropped, see [`latest`]).
pub fn has_entry(config_dir: &Path, device: &DeviceId) -> bool {
    latest(config_dir, device).is_some()
}

pub fn drop_entry(path: &Path) {
    if let Err(e) = std::fs::remove_file(path) {
        tracing::warn!("could not delete edit history entry {}: {e}", path.display());
    }
}
