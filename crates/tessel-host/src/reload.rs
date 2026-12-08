//! Hot reload: watch the config dir, re-load after a 200 ms quiet period.
use crate::app::AppState;
use notify::{RecursiveMode, Watcher};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;
use tessel_core::{Banner, ConfigError};
use tokio::sync::mpsc;

const DEBOUNCE: Duration = Duration::from_millis(200);

/// Keeps the watcher alive; dropping it stops hot reload.
pub struct Watch {
    _watcher: notify::RecommendedWatcher,
    task: tokio::task::JoinHandle<()>,
}

impl Drop for Watch {
    fn drop(&mut self) {
        self.task.abort();
    }
}

fn relevant(p: &Path) -> bool {
    p.extension().is_some_and(|x| x == "toml") && p.file_name().is_some_and(|n| n != "devices.toml" && n != "timers.toml")
}

/// `{file}:{line} {msg}`, with `:{line}` omitted when unknown. `file` is relative to the config dir.
pub fn error_text(dir: &Path, e: &ConfigError) -> String {
    let file = e.file.strip_prefix(dir).unwrap_or(&e.file).to_string_lossy().replace('\\', "/");
    match e.line {
        Some(l) => format!("{file}:{l} {}", e.msg),
        None => format!("{file} {}", e.msg),
    }
}

/// Load the config at startup. An invalid config yields an empty one plus the error banner to show.
pub fn load_initial(dir: &Path) -> (tessel_core::Config, Option<Banner>) {
    match tessel_core::load_dir(dir) {
        Ok(c) => (c, None),
        Err(e) => {
            tracing::error!("invalid config, starting empty: {e}");
            (tessel_core::Config::default(), Some(error_banner(dir, &e)))
        }
    }
}

pub fn error_banner(dir: &Path, e: &ConfigError) -> Banner {
    Banner { level: "error".into(), text: error_text(dir, e) }
}

/// Re-read the config now. On success swap it in and clear any error; on failure keep the old
/// config and show the error as a banner in every snapshot.
pub fn reload_now(st: &AppState) {
    match tessel_core::load_dir(&st.config_dir) {
        Ok(cfg) => {
            let had_error = st.last_error.lock().unwrap().take().is_some();
            if had_error || **st.config.load() != cfg {
                tracing::info!("config reloaded");
                st.config.store(Arc::new(cfg));
                st.rev.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                st.refresh_all();
            }
        }
        Err(e) => {
            tracing::error!("config error, keeping previous config: {e}");
            st.set_config_error(Some(error_banner(&st.config_dir, &e)));
        }
    }
}

pub fn watch(dir: &Path, st: Arc<AppState>) -> anyhow::Result<Watch> {
    let (tx, mut rx) = mpsc::unbounded_channel::<()>();
    let mut watcher = notify::recommended_watcher(move |ev: notify::Result<notify::Event>| match ev {
        Ok(ev) if ev.paths.iter().any(|p| relevant(p)) => {
            let _ = tx.send(());
        }
        Ok(_) => {}
        Err(e) => tracing::warn!("config watcher: {e}"),
    })?;
    watcher.watch(dir, RecursiveMode::Recursive)?;
    let task = tokio::spawn(async move {
        while rx.recv().await.is_some() {
            // Wait for the burst of events (editors write several) to go quiet.
            while let Ok(Some(())) = tokio::time::timeout(DEBOUNCE, rx.recv()).await {}
            reload_now(&st);
        }
    });
    Ok(Watch { _watcher: watcher, task })
}
