use std::net::SocketAddr;
use tessel_host::{app::AppState, paths, server};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt().with_max_level(tracing::Level::INFO).init();
    let dir = paths::config_dir()?;
    if tessel_host::defaults::ensure(&dir)? {
        tracing::info!("wrote default config to {}", dir.display());
    }
    let config = match tessel_core::load_dir(&dir) {
        Ok(c) => c,
        Err(e) => {
            tracing::error!("invalid config, starting empty: {e}");
            tessel_core::Config::default()
        }
    };
    if config.profiles.is_empty() {
        tracing::info!("no profiles in {} yet", dir.display());
    }
    let state = AppState::new(dir, config, paths::default_client_dir())?;
    let _watch = tessel_host::reload::watch(&state.config_dir, state.clone())?;
    let (code, _) = state.pairing.current();
    tracing::info!("pair code: {code}");
    let lan: SocketAddr = "0.0.0.0:7420".parse()?;
    let lo: SocketAddr = "127.0.0.1:7421".parse()?;
    server::run(state, lan, lo).await
}
