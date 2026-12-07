use std::net::SocketAddr;
use tessel_host::{app::AppState, paths, server};

/// `tessel install-hooks [--settings <path>]`: merge Tessel's Claude Code hooks, then exit.
fn install_hooks(args: &[String]) -> anyhow::Result<()> {
    use tessel_host::install_hooks::{default_hook_exe, default_settings_path, install, Outcome};
    let settings = match args {
        [] => default_settings_path()?,
        [flag, path] if flag == "--settings" => path.into(),
        _ => anyhow::bail!("usage: tessel install-hooks [--settings <path>]"),
    };
    let exe = default_hook_exe()?;
    if !exe.exists() {
        eprintln!("warning: {} not found; hooks will do nothing until it is there", exe.display());
    }
    match install(&settings, &exe)? {
        Outcome::Unchanged => println!("Tessel hooks already installed in {}", settings.display()),
        Outcome::Written { backup } => {
            println!("Installed Tessel hooks in {}", settings.display());
            if let Some(b) = backup {
                println!("Backup: {}", b.display());
            }
        }
    }
    Ok(())
}

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("install-hooks") => install_hooks(&args[1..]),
        Some(other) => anyhow::bail!("unknown command \"{other}\" (try: install-hooks)"),
        None => serve(),
    }
}

#[tokio::main]
async fn serve() -> anyhow::Result<()> {
    tracing_subscriber::fmt().with_max_level(tracing::Level::INFO).init();
    let dir = paths::config_dir()?;
    if tessel_host::defaults::ensure(&dir)? {
        tracing::info!("wrote default config to {}", dir.display());
    }
    let (config, err) = tessel_host::reload::load_initial(&dir);
    if config.profiles.is_empty() {
        tracing::info!("no profiles in {} yet", dir.display());
    }
    let state = AppState::new(dir, config, paths::default_client_dir())?;
    *state.last_error.lock().unwrap() = err;
    tessel_host::actions::ActionRunner::install(&state, std::sync::Arc::new(tessel_host::actions::RealBackend::new()?));
    tessel_host::widgets::install_real(&state);
    tessel_host::context_watch::spawn(state.clone());
    let _watch = tessel_host::reload::watch(&state.config_dir, state.clone())?;
    let (code, _) = state.pairing.current();
    tracing::info!("pair code: {code}");
    let lan: SocketAddr = "0.0.0.0:7420".parse()?;
    let lo: SocketAddr = "127.0.0.1:7421".parse()?;
    server::run(state, lan, lo).await
}
