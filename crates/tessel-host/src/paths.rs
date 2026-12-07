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
