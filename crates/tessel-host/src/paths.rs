use std::path::PathBuf;

/// `%APPDATA%\Tessel` (created if missing).
pub fn config_dir() -> anyhow::Result<PathBuf> {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .ok_or_else(|| anyhow::anyhow!("APPDATA is not set"))?;
    let dir = base.join("Tessel");
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// Built client (`client/dist`) relative to the workspace root. Task 12 replaces this with an embedded copy.
pub fn default_client_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../client/dist")
}
