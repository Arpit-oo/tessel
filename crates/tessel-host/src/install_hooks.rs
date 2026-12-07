//! `tessel install-hooks`: merge Tessel's hook entries into Claude Code's `settings.json`.
//!
//! Existing entries whose command mentions `tessel-hook` are replaced, so re-running (or moving the
//! exe) never duplicates. Other hooks and settings are left as they are. The file is backed up to
//! `settings.json.tessel-bak-<unix>` before it is rewritten; an unchanged file is not touched.
use anyhow::{bail, Context};
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};

const MARKER: &str = "tessel-hook";
const STATUS_EVENTS: &[&str] = &[
    "SessionStart",
    "UserPromptSubmit",
    "PreToolUse",
    "PostToolUse",
    "PostToolUseFailure",
    "Notification",
    "Stop",
    "SubagentStart",
    "SubagentStop",
    "SessionEnd",
];
const STATUS_TIMEOUT_S: u64 = 5;
const PERMISSION_TIMEOUT_S: u64 = 25;

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Settings already had exactly these entries.
    Unchanged,
    /// Settings written; `backup` is the copy of the previous file, if there was one.
    Written { backup: Option<PathBuf> },
}

/// `~/.claude/settings.json`.
pub fn default_settings_path() -> anyhow::Result<PathBuf> {
    let home = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .context("cannot find the home directory (USERPROFILE / HOME unset)")?;
    Ok(PathBuf::from(home).join(".claude").join("settings.json"))
}

/// `tessel-hook.exe` next to the running executable.
pub fn default_hook_exe() -> anyhow::Result<PathBuf> {
    let exe = std::env::current_exe().context("cannot locate the running executable")?;
    let dir = exe.parent().context("executable has no parent directory")?;
    Ok(dir.join(if cfg!(windows) { "tessel-hook.exe" } else { "tessel-hook" }))
}

/// Shell command for one hook. Claude Code runs hook commands through a shell (Git Bash on
/// Windows), where backslashes are escapes, so the path uses forward slashes and is quoted.
fn command(hook_exe: &Path, event: &str) -> String {
    format!("\"{}\" {event}", hook_exe.to_string_lossy().replace('\\', "/"))
}

fn is_ours(hook: &Value) -> bool {
    hook.get("command").and_then(Value::as_str).is_some_and(|c| c.contains(MARKER))
}

/// Settings JSON with Tessel's entries merged in.
pub fn merge(mut settings: Value, hook_exe: &Path) -> anyhow::Result<Value> {
    let Some(root) = settings.as_object_mut() else { bail!("settings.json is not a JSON object") };
    let hooks = root.entry("hooks").or_insert_with(|| Value::Object(Map::new()));
    let Some(hooks) = hooks.as_object_mut() else { bail!("\"hooks\" in settings.json is not an object") };
    let wanted = STATUS_EVENTS
        .iter()
        .map(|e| (*e, "status", STATUS_TIMEOUT_S))
        .chain(std::iter::once(("PermissionRequest", "permission", PERMISSION_TIMEOUT_S)));
    for (event, arg, timeout) in wanted {
        let groups = hooks.entry(event).or_insert_with(|| Value::Array(vec![]));
        let Some(groups) = groups.as_array_mut() else { bail!("\"hooks.{event}\" in settings.json is not an array") };
        // Drop earlier Tessel entries (and groups that held only those).
        groups.retain_mut(|g| {
            let Some(list) = g.get_mut("hooks").and_then(Value::as_array_mut) else { return true };
            let before = list.len();
            list.retain(|h| !is_ours(h));
            !(list.is_empty() && before > 0)
        });
        groups.push(json!({
            "matcher": "*",
            "hooks": [{ "type": "command", "command": command(hook_exe, arg), "timeout": timeout }]
        }));
    }
    Ok(settings)
}

/// Merge Tessel's hooks into the settings file at `settings_path` (created if missing).
pub fn install(settings_path: &Path, hook_exe: &Path) -> anyhow::Result<Outcome> {
    let existing = match std::fs::read(settings_path) {
        Ok(b) => Some(b),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(e).with_context(|| format!("reading {}", settings_path.display())),
    };
    let current: Value = match &existing {
        Some(b) if !b.iter().all(u8::is_ascii_whitespace) => serde_json::from_slice(b)
            .with_context(|| format!("{} is not valid JSON; not changing it", settings_path.display()))?,
        _ => json!({}),
    };
    let merged = merge(current.clone(), hook_exe)?;
    if existing.is_some() && merged == current {
        return Ok(Outcome::Unchanged);
    }
    let backup = match &existing {
        Some(bytes) => Some(write_backup(settings_path, bytes)?),
        None => None,
    };
    if let Some(dir) = settings_path.parent() {
        std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    }
    let tmp = settings_path.with_extension("json.tessel-tmp");
    let mut text = serde_json::to_string_pretty(&merged)?;
    text.push('\n');
    std::fs::write(&tmp, text).with_context(|| format!("writing {}", tmp.display()))?;
    std::fs::rename(&tmp, settings_path).with_context(|| format!("replacing {}", settings_path.display()))?;
    Ok(Outcome::Written { backup })
}

/// [`install`], then describe the outcome for a person (shown by the CLI and the tray).
pub fn install_and_describe(settings_path: &Path, hook_exe: &Path) -> anyhow::Result<String> {
    let mut lines = Vec::new();
    if !hook_exe.exists() {
        lines.push(format!("Warning: {} not found; hooks will do nothing until it is there.", hook_exe.display()));
    }
    match install(settings_path, hook_exe)? {
        Outcome::Unchanged => lines.push(format!("Tessel hooks already installed in {}", settings_path.display())),
        Outcome::Written { backup } => {
            lines.push(format!("Installed Tessel hooks in {}", settings_path.display()));
            if let Some(b) = backup {
                lines.push(format!("Backup: {}", b.display()));
            }
        }
    }
    Ok(lines.join("\n"))
}

fn write_backup(settings_path: &Path, bytes: &[u8]) -> anyhow::Result<PathBuf> {
    let unix = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let name = settings_path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let base = settings_path.with_file_name(format!("{name}.tessel-bak-{unix}"));
    let mut path = base.clone();
    let mut n = 1;
    while path.exists() {
        path = PathBuf::from(format!("{}-{n}", base.display()));
        n += 1;
    }
    std::fs::write(&path, bytes).with_context(|| format!("writing backup {}", path.display()))?;
    Ok(path)
}
