//! Edit ops from the in-app editor, applied to the TOML files format-preservingly.
//!
//! An op is applied to in-memory `toml_edit` documents, the would-be config is loaded and
//! validated from a scratch copy, and only then are the files written (`*.tmp` + rename), the
//! change recorded in the history (for per-device undo) and the config hot-reloaded.
pub mod history;
mod ops;

use crate::app::AppState;
use crate::devices::DeviceId;
use history::FileChange;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tessel_core::Orientation;

/// Reply to an edit whose `rev` is not the current config revision.
pub const STALE: &str = "Changed elsewhere — try again";
/// Reply to an undo whose files were changed since (by another device or by hand).
pub const CANT_UNDO: &str = "Changed elsewhere — can't undo";

/// The level a tile op works on: a page, the orientation being edited and the folder path.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Target {
    pub profile: String,
    pub orientation: Orientation,
    #[serde(default)]
    pub folder: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemeScope { Global, Device }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WallpaperScope { Global, Device, Page }

/// One editor operation (wire: `{"op": "move", ...}`). Tile ids are the snapshot ids the client
/// sees (`"home/apps/build"`, `"home/1,0"`, `"home/#3"`); a tile's bare TOML `id` works too.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum EditOp {
    Move { #[serde(flatten)] target: Target, id: String, pos: [u8; 2] },
    Resize { #[serde(flatten)] target: Target, id: String, span: [u8; 2] },
    Swap { #[serde(flatten)] target: Target, a: String, b: String },
    Unplace { #[serde(flatten)] target: Target, id: String },
    Place { #[serde(flatten)] target: Target, id: String, pos: [u8; 2], span: [u8; 2] },
    AddTile { #[serde(flatten)] target: Target, tile: serde_json::Value, pos: [u8; 2], span: [u8; 2] },
    UpdateTile { #[serde(flatten)] target: Target, id: String, patch: serde_json::Value },
    DeleteTile { #[serde(flatten)] target: Target, id: String },
    SetGrid { #[serde(flatten)] target: Target, cols: u8, rows: u8 },
    AddPage { name: String, #[serde(default)] device_only: bool },
    RenamePage { profile: String, name: String },
    DeletePage { profile: String },
    ForkPage { profile: String },
    UnforkPage { profile: String },
    SetTheme { scope: ThemeScope, #[serde(default)] preset: Option<String>, patch: serde_json::Value },
    SetWallpaper {
        scope: WallpaperScope,
        #[serde(default)]
        profile: Option<String>,
        #[serde(default)]
        orientation: Option<Orientation>,
        patch: serde_json::Value,
    },
    /// This device's lyrics look (`[devices.<name>.lyrics]`): style, font, background, glow.
    SetLyrics { patch: serde_json::Value },
}

/// Serialises edits and undos (they read, check and write the same files).
static LOCK: Mutex<()> = Mutex::new(());

fn lock() -> std::sync::MutexGuard<'static, ()> {
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

/// Run `f` while no edit or undo runs (deleting an imported theme checks it is unused first).
pub(crate) fn locked<T>(f: impl FnOnce() -> T) -> T {
    let _g = lock();
    f()
}

/// Apply `op` for `device`, which last saw config revision `rev`. On success the files are
/// written, the edit is recorded for undo and the config reloaded; returns the config revision
/// after the edit (the client's next edit may use it before the new snapshot arrives). On error
/// nothing is written.
pub fn apply(st: &AppState, device: &DeviceId, rev: u64, op: EditOp) -> Result<u64, String> {
    apply_as(st, device, &st.device_name(device), rev, op)
}

/// [`apply`] with the device name the op works for given explicitly: the PC editor edits as
/// [`crate::app::PC_EDITOR`] (history, undo) for the device it views (`name`; `""` = shared).
pub fn apply_as(st: &AppState, device: &DeviceId, name: &str, rev: u64, op: EditOp) -> Result<u64, String> {
    let _g = lock();
    let mut files = Files::new(&st.config_dir);
    {
        let cfg = st.config.load();
        if cfg.rev != rev {
            return Err(STALE.into());
        }
        let known = st.devices.names();
        ops::run(&mut files, &cfg, name, &known, &op)?;
    }
    let changes = files.into_changes();
    if changes.is_empty() {
        return Ok(st.rev());
    }
    validate(&st.config_dir, &changes)?;
    write_files(&st.config_dir, &changes)?;
    if let Err(e) = history::record(&st.config_dir, device, &op, changes) {
        tracing::warn!("could not record edit history: {e}");
    }
    crate::reload::reload_now(st);
    Ok(st.rev())
}

/// Undo `device`'s latest edit, if its files still hold what that edit wrote. An entry that can
/// never apply (files changed since, or the restored config would be invalid) is dropped and
/// logged, so undo never gets stuck: the next undo looks at the one before. Unreadable entries
/// are skipped the same way (see [`history::latest`]). Returns the config revision after.
pub fn undo(st: &AppState, device: &DeviceId) -> Result<u64, String> {
    let _g = lock();
    let (path, entry) = history::latest(&st.config_dir, device).ok_or("Nothing to undo")?;
    let mut files = Files::new(&st.config_dir);
    for f in &entry.files {
        if files.read(&f.path)? != f.after {
            tracing::info!("device {}: undo refused, {} changed since; dropping {}", device.0, f.path, path.display());
            history::drop_entry(&path);
            return Err(CANT_UNDO.into());
        }
    }
    let back: Vec<FileChange> = entry
        .files
        .into_iter()
        .map(|f| FileChange { path: f.path, before: f.after, after: f.before })
        .collect();
    if let Err(e) = validate(&st.config_dir, &back) {
        tracing::warn!("device {}: undo would make the config invalid ({e}); dropping {}", device.0, path.display());
        history::drop_entry(&path);
        return Err(e);
    }
    // A write failure (disk, permissions) is transient: keep the entry so undo can be retried.
    write_files(&st.config_dir, &back)?;
    history::drop_entry(&path);
    crate::reload::reload_now(st);
    Ok(st.rev())
}

/// Whether `device` has an edit it could try to undo.
pub fn can_undo(st: &AppState, device: &DeviceId) -> bool {
    history::has_entry(&st.config_dir, device)
}

/// The config files an op reads and writes, by path relative to the config dir (`/`-separated).
/// Reads see this op's own earlier writes; nothing touches the disk until [`write_files`].
pub(crate) struct Files {
    dir: PathBuf,
    /// path -> (on disk before the op, after the op); `None` = no file.
    changed: BTreeMap<String, (Option<String>, Option<String>)>,
}

fn read_disk(dir: &Path, rel: &str) -> Result<Option<String>, String> {
    match std::fs::read_to_string(dir.join(rel)) {
        Ok(t) => Ok(Some(t)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("{rel}: {e}")),
    }
}

impl Files {
    fn new(dir: &Path) -> Self {
        Files { dir: dir.to_path_buf(), changed: BTreeMap::new() }
    }

    pub(crate) fn read(&mut self, rel: &str) -> Result<Option<String>, String> {
        match self.changed.get(rel) {
            Some((_, after)) => Ok(after.clone()),
            None => read_disk(&self.dir, rel),
        }
    }

    pub(crate) fn exists(&mut self, rel: &str) -> Result<bool, String> {
        Ok(self.read(rel)?.is_some())
    }

    /// Set the content of `rel` (`None` deletes it).
    pub(crate) fn write(&mut self, rel: &str, text: Option<String>) -> Result<(), String> {
        let before = match self.changed.remove(rel) {
            Some((before, _)) => before,
            None => read_disk(&self.dir, rel)?,
        };
        self.changed.insert(rel.to_string(), (before, text));
        Ok(())
    }

    fn into_changes(self) -> Vec<FileChange> {
        self.changed
            .into_iter()
            .filter(|(_, (b, a))| b != a)
            .map(|(path, (before, after))| FileChange { path, before, after })
            .collect()
    }
}

/// A fresh, empty scratch dir under the system temp dir.
fn scratch_dir() -> Result<PathBuf, String> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static N: AtomicU64 = AtomicU64::new(0);
    let d = std::env::temp_dir().join(format!("tessel-edit-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).map_err(|e| format!("scratch dir: {e}"))?;
    Ok(d)
}

/// Copy the files `load_dir` reads: `tessel.toml`, `profiles/*.toml`, `themes/*.toml`,
/// `devices/*/profiles/*.toml`.
fn copy_config(from: &Path, to: &Path) -> std::io::Result<()> {
    let copy_tomls = |src: &Path, dst: &Path| -> std::io::Result<()> {
        if !src.is_dir() {
            return Ok(());
        }
        std::fs::create_dir_all(dst)?;
        for e in std::fs::read_dir(src)? {
            let p = e?.path();
            if p.is_file() && p.extension().is_some_and(|x| x == "toml") {
                std::fs::copy(&p, dst.join(p.file_name().unwrap()))?;
            }
        }
        Ok(())
    };
    if from.join("tessel.toml").is_file() {
        std::fs::copy(from.join("tessel.toml"), to.join("tessel.toml"))?;
    }
    copy_tomls(&from.join("profiles"), &to.join("profiles"))?;
    // Imported themes: a preset may name one.
    copy_tomls(&from.join("themes"), &to.join("themes"))?;
    let devices = from.join("devices");
    if devices.is_dir() {
        for e in std::fs::read_dir(&devices)? {
            let d = e?.path();
            if d.is_dir() {
                copy_tomls(&d.join("profiles"), &to.join("devices").join(d.file_name().unwrap()).join("profiles"))?;
            }
        }
    }
    Ok(())
}

/// Load and validate the config as it would be after `changes`, without touching `dir`.
fn validate(dir: &Path, changes: &[FileChange]) -> Result<(), String> {
    let scratch = scratch_dir()?;
    let res = copy_config(dir, &scratch)
        .map_err(|e| format!("scratch copy: {e}"))
        .and_then(|()| put_files(&scratch, changes, false))
        .and_then(|()| tessel_core::load_dir(&scratch).map_err(|e| crate::reload::error_text(&scratch, &e)));
    let _ = std::fs::remove_dir_all(&scratch);
    res.map(|_| ())
}

/// Write each change's `after` under `root`; `atomic` writes `<file>.tmp` and renames it over.
fn put_files(root: &Path, changes: &[FileChange], atomic: bool) -> Result<(), String> {
    for c in changes {
        let path = root.join(&c.path);
        let res = match &c.after {
            Some(text) => (|| {
                if let Some(parent) = path.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                if atomic {
                    let mut tmp = path.clone().into_os_string();
                    tmp.push(".tmp");
                    std::fs::write(&tmp, text)?;
                    std::fs::rename(&tmp, &path)
                } else {
                    std::fs::write(&path, text)
                }
            })(),
            None => match std::fs::remove_file(&path) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
                r => r,
            },
        };
        res.map_err(|e| format!("Couldn't save {}: {e}", c.path))?;
    }
    Ok(())
}

fn write_files(dir: &Path, changes: &[FileChange]) -> Result<(), String> {
    put_files(dir, changes, true)
}
