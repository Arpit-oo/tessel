// Release builds have no console window; CLI use attaches to the parent console instead.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tessel_host::{app::AppState, paths, server, tray};

const USAGE: &str = "\
usage:
  tessel                      run with a tray icon
  tessel --no-tray            run without a tray icon (Ctrl+C quits)
  tessel install-hooks [--settings <path>]
                              add Tessel's hooks to Claude Code's settings.json

options for running:
  --config-dir <path>         config folder (default %APPDATA%\\Tessel)
  --lan-port <n>              phone port (default 7420)
  --loopback-port <n>         hooks/pair-page/settings port (default 7421; tessel-hook reads
                              TESSEL_LOOPBACK_PORT)
  --tls-port <n>              app TLS port (default 7443; serves the same deck as --lan-port)
  --no-bluetooth              don't offer the Bluetooth link to the app

env: RUST_LOG (default warn,tessel=info), TESSEL_CLIENT_DIR (serve the client from disk)";

#[derive(Debug, PartialEq)]
struct RunOpts {
    tray: bool,
    config_dir: Option<PathBuf>,
    lan_port: u16,
    loopback_port: u16,
    tls_port: u16,
    bluetooth: bool,
}

#[derive(Debug, PartialEq)]
enum Cmd {
    Run(RunOpts),
    InstallHooks { settings: Option<PathBuf> },
    Help,
}

fn parse(args: &[String]) -> Result<Cmd, String> {
    match args.first().map(String::as_str) {
        Some("install-hooks") => match &args[1..] {
            [] => Ok(Cmd::InstallHooks { settings: None }),
            [flag, path] if flag == "--settings" => Ok(Cmd::InstallHooks { settings: Some(path.into()) }),
            _ => Err("install-hooks takes only --settings <path>".into()),
        },
        Some("-h" | "--help" | "help") => Ok(Cmd::Help),
        _ => {
            let mut o = RunOpts { tray: true, config_dir: None, lan_port: 7420, loopback_port: 7421, tls_port: 7443, bluetooth: true };
            let mut it = args.iter();
            while let Some(a) = it.next() {
                let mut value = || it.next().ok_or_else(|| format!("{a} needs a value"));
                let port = |v: &String| v.parse::<u16>().ok().filter(|p| *p != 0).ok_or_else(|| format!("bad port \"{v}\""));
                match a.as_str() {
                    "--no-tray" => o.tray = false,
                    "--no-bluetooth" => o.bluetooth = false,
                    "--config-dir" => o.config_dir = Some(value()?.into()),
                    "--lan-port" => o.lan_port = port(value()?)?,
                    "--loopback-port" => o.loopback_port = port(value()?)?,
                    "--tls-port" => o.tls_port = port(value()?)?,
                    other => return Err(format!("unknown argument \"{other}\"")),
                }
            }
            if o.lan_port == o.loopback_port || o.tls_port == o.lan_port || o.tls_port == o.loopback_port {
                return Err("--lan-port, --loopback-port and --tls-port must all differ".into());
            }
            Ok(Cmd::Run(o))
        }
    }
}

/// Whether stdout/stderr go somewhere. A release (GUI) build started from a terminal attaches to
/// that terminal's console; started from Explorer it has none.
fn attach_console() -> bool {
    use windows::Win32::System::Console::{AttachConsole, GetStdHandle, ATTACH_PARENT_PROCESS, STD_ERROR_HANDLE};
    let has_stderr = || unsafe { GetStdHandle(STD_ERROR_HANDLE) }.is_ok_and(|h| !h.is_invalid() && !h.0.is_null());
    has_stderr() || (unsafe { AttachConsole(ATTACH_PARENT_PROCESS) }.is_ok() && has_stderr())
}

/// Logs go to the console when there is one, else to `<config dir>\tessel.log`.
fn init_logging(console: bool, dir: &std::path::Path) {
    use tracing_subscriber::{fmt::writer::BoxMakeWriter, EnvFilter};
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("warn,tessel=info"));
    let file = (!console).then(|| std::fs::File::create(dir.join("tessel.log")).ok()).flatten();
    let (writer, ansi) = match file {
        Some(f) => (BoxMakeWriter::new(std::sync::Mutex::new(f)), false),
        None => (BoxMakeWriter::new(std::io::stderr), std::io::IsTerminal::is_terminal(&std::io::stderr())),
    };
    let _ = tracing_subscriber::fmt().with_env_filter(filter).with_writer(writer).with_ansi(ansi).try_init();
}

/// Claim the ports, then start logging, in that order: the log file is truncated on open, so
/// only the instance that owns the ports may open it. A second instance (or one that can't
/// bind) never touches the running instance's log.
fn start(o: &RunOpts, console: bool, dir: &std::path::Path) -> anyhow::Result<Bound> {
    let bound = bind(o)?;
    if matches!(bound, Bound::Listeners(..)) {
        init_logging(console, dir);
    }
    Ok(bound)
}

/// Is a Tessel host answering on the loopback port?
fn tessel_running(loopback_port: u16) -> bool {
    use std::io::{Read, Write};
    let addr = SocketAddr::from(([127, 0, 0, 1], loopback_port));
    let Ok(mut s) = TcpStream::connect_timeout(&addr, Duration::from_millis(300)) else { return false };
    let _ = s.set_read_timeout(Some(Duration::from_secs(2)));
    let req = format!("GET /api/pair-code HTTP/1.1\r\nHost: 127.0.0.1:{loopback_port}\r\nConnection: close\r\n\r\n");
    let mut resp = Vec::new();
    if s.write_all(req.as_bytes()).is_err() || s.read_to_end(&mut resp).is_err() {
        return false;
    }
    let resp = String::from_utf8_lossy(&resp);
    resp.starts_with("HTTP/1.1 200") && resp.contains("\"code\"")
}

enum Bound {
    Listeners(TcpListener, TcpListener),
    AlreadyRunning,
}

fn bind(o: &RunOpts) -> anyhow::Result<Bound> {
    let lan = TcpListener::bind(("0.0.0.0", o.lan_port));
    let lo = TcpListener::bind(("127.0.0.1", o.loopback_port));
    match (lan, lo) {
        (Ok(lan), Ok(lo)) => Ok(Bound::Listeners(lan, lo)),
        (lan, lo) => {
            // Release whichever port we did get, so the probe can't connect to our own backlog.
            let (lan, lo) = (lan.map(drop), lo.map(drop));
            if tessel_running(o.loopback_port) {
                return Ok(Bound::AlreadyRunning);
            }
            let (port, e) = match (lan, lo) {
                (Err(e), _) => (o.lan_port, e),
                (_, Err(e)) => (o.loopback_port, e),
                _ => unreachable!(),
            };
            anyhow::bail!("can't listen on port {port}: {e} (is another program using it?)")
        }
    }
}

/// Resolves on Ctrl+C or when the attached console window is closed (Windows then allows a few
/// seconds for a graceful quit). `false` if neither signal could be registered.
async fn quit_signal() -> bool {
    let close = async {
        match tokio::signal::windows::ctrl_close() {
            Ok(mut c) => c.recv().await.is_some(),
            Err(_) => std::future::pending().await,
        }
    };
    tokio::select! {
        r = tokio::signal::ctrl_c() => r.is_ok(),
        closed = close => closed,
    }
}

fn install_hooks(settings: Option<PathBuf>) -> anyhow::Result<()> {
    use tessel_host::install_hooks::{default_hook_exe, default_settings_path, install_and_describe};
    let settings = match settings {
        Some(s) => s,
        None => default_settings_path()?,
    };
    println!("{}", install_and_describe(&settings, &default_hook_exe()?)?);
    Ok(())
}

fn run(o: RunOpts, console: bool) -> anyhow::Result<()> {
    let dir = match &o.config_dir {
        Some(d) => {
            std::fs::create_dir_all(d)?;
            d.clone()
        }
        None => paths::config_dir()?,
    };
    let pair_url = format!("http://127.0.0.1:{}/pair", o.loopback_port);
    let (lan, lo) = match start(&o, console, &dir)? {
        Bound::Listeners(lan, lo) => (lan, lo),
        Bound::AlreadyRunning => {
            eprintln!("Tessel is already running; opening its pair page {pair_url}");
            if o.tray {
                tessel_host::actions::system::open_url(&pair_url)?;
            }
            return Ok(());
        }
    };

    if tessel_host::defaults::ensure(&dir)? {
        tracing::info!("wrote default config to {}", dir.display());
    }
    let (config, err) = tessel_host::reload::load_initial(&dir);
    let state = AppState::new(dir.clone(), config, tessel_host::embed::client_dir_override())?;
    let config_ok = err.is_none();
    *state.last_error.lock().unwrap() = err;
    if let Some(d) = &state.client_dir {
        tracing::info!("serving the client from {}", d.display());
    }

    let rt = tokio::runtime::Builder::new_multi_thread().enable_all().thread_name("tessel-rt").build()?;
    let reload_watch = {
        let _rt = rt.enter();
        if config_ok {
            // Timers of tiles removed while the host was off (never against the empty stand-in).
            state.widgets.prune_timers(&state.config.load().config);
        }
        tessel_host::actions::ActionRunner::install(&state, Arc::new(tessel_host::actions::RealBackend::new()?));
        tessel_host::widgets::install_real(&state);
        tessel_host::context_watch::spawn(state.clone());
        tessel_host::reload::watch(&state.config_dir, state.clone())?
    };
    let tls = tls_listener(&dir, o.tls_port, &state);
    let mdns = tessel_host::mdns::advertise(o.lan_port, state.secure.get());
    let bluetooth = o.bluetooth.then(|| {
        let lo = std::net::Ipv4Addr::LOCALHOST;
        tessel_host::bt::spawn(
            rt.handle().clone(),
            tessel_link::Targets { plain: (lo, o.lan_port).into(), tls: (lo, o.tls_port).into() },
        )
    });
    let ip = tessel_host::mdns::lan_ips().first().copied();
    if ip.is_none() {
        tracing::warn!("no LAN address found; phones can't reach this PC until it joins a network");
    }
    let ip = ip.unwrap_or(std::net::Ipv4Addr::LOCALHOST);
    let (code, _) = state.pairing.current();
    tracing::info!("settings http://127.0.0.1:{}/settings", o.loopback_port);
    tracing::info!("pair page {pair_url} — or open http://{ip}:{}/ on the phone and enter {code}", o.lan_port);

    let (stop_tx, stop_rx) = tokio::sync::watch::channel(false);
    let result = if o.tray {
        let quit = tray::QuitHandle::current();
        let server = {
            let (st, rt) = (state.clone(), rt.handle().clone());
            std::thread::Builder::new().name("tessel-server".into()).spawn(move || {
                let r = rt.block_on(server::run(st, lan, lo, tls, stop_rx));
                quit.quit(); // if the server stops on its own, take the tray down too
                r
            })?
        };
        rt.spawn(async move {
            if quit_signal().await {
                quit.quit();
            }
        });
        if state.devices.is_empty() {
            let _ = tessel_host::actions::system::open_url(&pair_url);
        }
        let settings_url = format!("http://127.0.0.1:{}/settings", o.loopback_port);
        let tray_result = tray::run(tray::TrayConfig { settings_url, pair_url, config_dir: dir }, quit);
        tracing::info!("quitting");
        state.shutdown();
        let _ = stop_tx.send(true);
        let server_result = server.join().unwrap_or_else(|_| Err(anyhow::anyhow!("server thread panicked")));
        server_result.and(tray_result)
    } else {
        let st = state.clone();
        rt.block_on(async move {
            tokio::spawn(async move {
                if quit_signal().await {
                    tracing::info!("Ctrl+C or console closed: quitting");
                    st.shutdown();
                    let _ = stop_tx.send(true);
                }
            });
            server::run(state.clone(), lan, lo, tls, stop_rx).await
        })
    };
    drop(reload_watch);
    drop(bluetooth);
    drop(mdns);
    // Dropping the remaining tasks drops their key guards, releasing any held keys.
    rt.shutdown_timeout(Duration::from_secs(1));
    result
}

/// The app's TLS listener (M2c): certificate from the config dir (made on first run) and the
/// port. Not fatal: without it the host still serves browsers and old app pairings, and the pair
/// QR simply carries no fingerprint.
fn tls_listener(dir: &std::path::Path, port: u16, state: &AppState) -> Option<server::TlsBind> {
    let identity = match tessel_host::tls::load_or_create(dir) {
        Ok(i) => i,
        Err(e) => {
            tracing::warn!("no TLS for the app: certificate unavailable: {e:#}");
            return None;
        }
    };
    let cfg = match tessel_host::tls::server_config(&identity) {
        Ok(c) => c,
        Err(e) => {
            tracing::warn!("no TLS for the app: {e:#}");
            return None;
        }
    };
    match TcpListener::bind(("0.0.0.0", port)) {
        Ok(l) => {
            let _ = state.secure.set(identity.secure(port));
            tracing::info!("app TLS key fingerprint {}", identity.fp.to_b64url());
            Some((l, cfg))
        }
        Err(e) => {
            tracing::warn!("no TLS for the app: can't listen on port {port}: {e}");
            None
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let console = attach_console();
    let cmd = match parse(&args) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("{e}\n\n{USAGE}");
            if !console {
                tray::message_box(&format!("{e}\n\n{USAGE}"), true);
            }
            std::process::exit(2);
        }
    };
    let (result, gui) = match cmd {
        Cmd::Help => {
            println!("{USAGE}");
            (Ok(()), false)
        }
        Cmd::InstallHooks { settings } => (install_hooks(settings), !console),
        Cmd::Run(o) => {
            let tray = o.tray;
            (run(o, console), tray)
        }
    };
    if let Err(e) = result {
        tracing::error!("{e:#}");
        eprintln!("error: {e:#}");
        if gui {
            tray::message_box(&format!("Tessel couldn't start:\n\n{e:#}"), true);
        }
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(args: &[&str]) -> Result<Cmd, String> {
        parse(&args.iter().map(|s| s.to_string()).collect::<Vec<_>>())
    }

    #[test]
    fn defaults_run_with_tray() {
        assert_eq!(p(&[]), Ok(Cmd::Run(RunOpts { tray: true, config_dir: None, lan_port: 7420, loopback_port: 7421, tls_port: 7443, bluetooth: true })));
    }

    #[test]
    fn headless_with_dir_and_ports() {
        let got = p(&["--no-tray", "--config-dir", "C:\\t\\cfg", "--lan-port", "17420", "--loopback-port", "17421", "--tls-port", "17443"]);
        assert_eq!(
            got,
            Ok(Cmd::Run(RunOpts {
                tray: false,
                config_dir: Some("C:\\t\\cfg".into()),
                lan_port: 17420,
                loopback_port: 17421,
                tls_port: 17443,
                bluetooth: true
            }))
        );
    }

    #[test]
    fn no_bluetooth_flag() {
        let Ok(Cmd::Run(o)) = p(&["--no-bluetooth"]) else { panic!() };
        assert!(!o.bluetooth);
    }

    #[test]
    fn install_hooks_forms() {
        assert_eq!(p(&["install-hooks"]), Ok(Cmd::InstallHooks { settings: None }));
        assert_eq!(p(&["install-hooks", "--settings", "x.json"]), Ok(Cmd::InstallHooks { settings: Some("x.json".into()) }));
        assert!(p(&["install-hooks", "--bogus"]).is_err());
    }

    /// A fake running Tessel: a loopback listener answering `/api/pair-code` like the host, and a
    /// held "LAN" port. Returns `(lan_port, loopback_port, listeners kept alive)`.
    fn fake_running_tessel() -> (u16, u16, Vec<TcpListener>) {
        use std::io::{Read, Write};
        let lan = TcpListener::bind("0.0.0.0:0").unwrap();
        let lo = TcpListener::bind("127.0.0.1:0").unwrap();
        let (lan_port, lo_port) = (lan.local_addr().unwrap().port(), lo.local_addr().unwrap().port());
        let server = lo.try_clone().unwrap();
        std::thread::spawn(move || {
            for mut s in server.incoming().flatten() {
                let mut buf = [0u8; 1024];
                let _ = s.read(&mut buf);
                let body = r#"{"code":"123456","expires_in_s":300}"#;
                let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                let _ = s.write_all(format!("{head}{body}").as_bytes());
            }
        });
        (lan_port, lo_port, vec![lan, lo])
    }

    #[test]
    fn second_instance_leaves_running_log_alone() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("tessel.log");
        std::fs::write(&log, "first instance's log\n").unwrap();
        let (lan_port, loopback_port, _keep) = fake_running_tessel();
        let o = RunOpts { tray: false, config_dir: None, lan_port, loopback_port, tls_port: 1, bluetooth: false };
        assert!(matches!(start(&o, false, dir.path()).unwrap(), Bound::AlreadyRunning));
        assert_eq!(std::fs::read_to_string(&log).unwrap(), "first instance's log\n", "log truncated");
    }

    #[test]
    fn bad_args_rejected() {
        assert!(p(&["--config-dir"]).is_err());
        assert!(p(&["--lan-port", "0"]).is_err());
        assert!(p(&["--lan-port", "abc"]).is_err());
        assert!(p(&["--lan-port", "7421"]).is_err()); // same as loopback
        assert!(p(&["--tls-port", "7420"]).is_err()); // same as LAN
        assert!(p(&["serve"]).is_err());
        assert_eq!(p(&["--help"]), Ok(Cmd::Help));
    }
}
