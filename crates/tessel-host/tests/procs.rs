//! Processes: protection list, End task, top-N ordering, per-process GPU counter parsing and the
//! Processes stream. The only process ever terminated here is a `ping` child this test spawned.
use std::sync::Arc;
use std::time::Duration;
use tessel_host::app::AppState;
use tessel_host::devices::DeviceId;
use tessel_host::procs::{self, KillError, ProcRow, ProcSource, Sort};
use tessel_host::protocol::Out;

fn row(pid: u32, name: &str, cpu: f64, ram_mb: f64, gpu: f64) -> ProcRow {
    ProcRow { pid, name: name.into(), cpu, ram_mb, gpu, protected: procs::protected(name, pid) }
}

#[test]
fn protected_names_and_pids() {
    for pid in [0, 4] {
        assert!(procs::protected("whatever.exe", pid), "pid {pid}");
    }
    for name in [
        "System", "smss.exe", "csrss.exe", "wininit.exe", "winlogon.exe", "services.exe", "lsass.exe", "svchost.exe",
        "dwm.exe", "tessel.exe", "SYSTEM", "Csrss.EXE", "SvcHost.exe", "DWM.EXE", "Tessel.exe",
    ] {
        assert!(procs::protected(name, 1234), "{name}");
    }
    for name in ["explorer.exe", "chrome.exe", "ping.exe", "systemsettings.exe", "csrss", "svchost.exe.bak"] {
        assert!(!procs::protected(name, 1234), "{name}");
    }
    // Refused before any OS call.
    assert_eq!(procs::kill(0, "x.exe"), Err(KillError::Protected));
    assert_eq!(procs::kill(4, "System"), Err(KillError::Protected));
    assert_eq!(procs::kill(1234, "csrss.exe"), Err(KillError::Protected), "a protected name is refused up front");
    assert_eq!(procs::kill(std::process::id(), "procs.exe"), Err(KillError::Protected), "never ourselves");
}

#[test]
fn kill_unknown_pid_not_found() {
    // Windows PIDs are multiples of 4, so this one never exists.
    assert_eq!(procs::kill(u32::MAX - 2, "ghost.exe"), Err(KillError::NotFound));
}

#[cfg(windows)]
#[test]
fn kill_spawned_child_works() {
    let mut child = std::process::Command::new("ping")
        .args(["-n", "30", "127.0.0.1"])
        .stdout(std::process::Stdio::null())
        .spawn()
        .expect("spawn ping");
    let pid = child.id();
    // The PID now "belongs" to another image (PID reuse): refused, and the child keeps running.
    assert_eq!(procs::kill(pid, "chrome.exe"), Err(KillError::NotFound));
    std::thread::sleep(Duration::from_millis(200));
    assert!(child.try_wait().unwrap().is_none(), "a name mismatch must not end the process");
    // The real name, in any case, ends it.
    assert_eq!(procs::kill(pid, "PING.EXE"), Ok(()));
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            assert!(!status.success(), "terminated, not finished: {status:?}");
            break;
        }
        assert!(std::time::Instant::now() < deadline, "ping {pid} still running");
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(procs::kill(pid, "PING.EXE"), Err(KillError::NotFound), "gone after");
}

#[test]
fn top3_sorted_desc() {
    let rows = vec![
        row(10, "a.exe", 5.0, 900.0, 0.0),
        row(11, "b.exe", 38.0, 100.0, 12.5),
        row(12, "c.exe", 12.0, 2400.0, 70.0),
        row(13, "d.exe", 38.0, 50.0, 3.0),
        row(14, "e.exe", 0.0, 10.0, 0.0),
    ];
    let names = |t: Vec<procs::Top>| t.into_iter().map(|t| (t.name, t.pid, t.value)).collect::<Vec<_>>();
    // Values descend; a tie goes to the higher use of the other metrics, then the name.
    assert_eq!(
        names(procs::top3(&rows, Sort::Cpu)),
        [("b.exe".to_string(), 11, 38.0), ("d.exe".into(), 13, 38.0), ("c.exe".into(), 12, 12.0)]
    );
    assert_eq!(
        names(procs::top3(&rows, Sort::Ram)),
        [("c.exe".to_string(), 12, 2400.0), ("a.exe".into(), 10, 900.0), ("b.exe".into(), 11, 100.0)]
    );
    // Idle processes don't make the GPU list.
    assert_eq!(names(procs::top3(&rows, Sort::Gpu)), [("c.exe".to_string(), 12, 70.0), ("b.exe".into(), 11, 12.5), ("d.exe".into(), 13, 3.0)]);
    assert!(procs::top3(&[row(1, "x.exe", 0.0, 0.0, 0.0)], Sort::Gpu).is_empty());
    let top8 = procs::top(&rows, Sort::Ram, 8);
    assert_eq!(top8.iter().map(|r| r.pid).collect::<Vec<_>>(), [12, 10, 11, 13, 14]);
    // Idle on the GPU: ranked by CPU, then RAM, then name; never alphabetically first.
    let idle = vec![row(1, "a.exe", 0.0, 10.0, 0.0), row(2, "z.exe", 9.0, 5.0, 0.0), row(3, "m.exe", 0.0, 80.0, 0.0), row(4, "b.exe", 0.0, 10.0, 0.0)];
    assert_eq!(procs::top(&idle, Sort::Gpu, 8).iter().map(|r| r.pid).collect::<Vec<_>>(), [2, 3, 1, 4]);
    // CPU tie between b.exe and d.exe: b.exe uses more RAM.
    let tie = vec![row(13, "d.exe", 38.0, 500.0, 0.0), row(11, "b.exe", 38.0, 100.0, 0.0)];
    assert_eq!(procs::top(&tie, Sort::Cpu, 2)[0].pid, 13);
}

#[test]
fn gpu_counter_parse() {
    assert_eq!(
        procs::gpu_instance("pid_1234_luid_0x00000000_0x0000D1A3_phys_0_eng_0_engtype_3D"),
        Some((1234, "3D"))
    );
    assert_eq!(
        procs::gpu_instance("pid_88_luid_0x00000000_0x0000D1A3_phys_0_eng_12_engtype_VideoDecode"),
        Some((88, "VideoDecode"))
    );
    assert_eq!(procs::gpu_instance("_Total"), None);
    assert_eq!(procs::gpu_instance("pid_x_luid_0_engtype_3D"), None);

    let samples = [
        // pid 1234: two 3D engines (summed: 40), a copy engine (5) → 40, the busiest engine type.
        ("pid_1234_luid_0x00000000_0x0000D1A3_phys_0_eng_0_engtype_3D", 30.0),
        ("pid_1234_luid_0x00000000_0x0000D1A3_phys_0_eng_1_engtype_3D", 10.0),
        ("pid_1234_luid_0x00000000_0x0000D1A3_phys_0_eng_5_engtype_Copy", 5.0),
        // pid 88: video decode only.
        ("pid_88_luid_0x00000000_0x0000D1A3_phys_0_eng_12_engtype_VideoDecode", 22.5),
        // Overlapping engines can add up past 100: capped.
        ("pid_7_luid_0x00000000_0x0000D1A3_phys_0_eng_0_engtype_3D", 80.0),
        ("pid_7_luid_0x00000000_0x0000AAAA_phys_0_eng_0_engtype_3D", 60.0),
        ("garbage", 99.0),
    ];
    let by_pid = procs::gpu_by_pid(samples);
    assert_eq!(by_pid.len(), 3);
    assert_eq!(by_pid[&1234], 40.0);
    assert_eq!(by_pid[&88], 22.5);
    assert_eq!(by_pid[&7], 100.0);
}

struct Fake(Vec<ProcRow>);
impl ProcSource for Fake {
    fn rows(&self) -> Arc<Vec<ProcRow>> {
        Arc::new(self.0.clone())
    }
}

fn processes_msgs(rx: &mut tokio::sync::mpsc::UnboundedReceiver<Out>) -> Vec<serde_json::Value> {
    let mut v = vec![];
    while let Ok(out) = rx.try_recv() {
        if let Out::Text(t) = out {
            let m: serde_json::Value = serde_json::from_str(&t).unwrap();
            if m["t"] == "processes" {
                v.push(m);
            }
        }
    }
    v
}

#[tokio::test]
async fn processes_stream_only_while_open() {
    let d = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(d.path().join("profiles")).unwrap();
    std::fs::write(d.path().join("profiles/home.toml"), "name = \"Home\"\ngrid = { cols = 1, rows = 1 }\n").unwrap();
    let st = AppState::new(d.path().to_path_buf(), tessel_core::load_dir(d.path()).unwrap(), None).unwrap();
    let rows: Vec<ProcRow> = (0..12).map(|i| row(100 + i, &format!("p{i}.exe"), i as f64, 1000.0 - i as f64, 0.0)).collect();
    st.procs.set_source(Arc::new(Fake(rows)));
    st.procs.set_interval(Duration::from_millis(20));
    let (sess, mut rx) = st.add_session(DeviceId("tab".into()));

    tokio::time::sleep(Duration::from_millis(80)).await;
    assert!(processes_msgs(&mut rx).is_empty(), "nothing before the sheet opens");

    st.procs.open(&sess, Sort::Cpu);
    tokio::time::sleep(Duration::from_millis(100)).await;
    let msgs = processes_msgs(&mut rx);
    assert!(msgs.len() >= 2, "streams while open: {}", msgs.len());
    let rows = msgs[0]["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 8, "top 8");
    assert_eq!(rows[0]["pid"], 111);
    assert_eq!(rows[0]["name"], "p11.exe");
    for k in ["cpu", "ram_mb", "gpu"] {
        assert!(rows[0][k].is_number(), "{k}");
    }

    st.procs.open(&sess, Sort::Ram); // re-sort: replies at once, then keeps streaming
    tokio::time::sleep(Duration::from_millis(60)).await;
    let msgs = processes_msgs(&mut rx);
    assert_eq!(msgs.last().unwrap()["rows"][0]["pid"], 100);

    st.procs.close(sess.id);
    tokio::time::sleep(Duration::from_millis(30)).await;
    processes_msgs(&mut rx);
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(processes_msgs(&mut rx).is_empty(), "stops when the sheet closes");

    st.procs.open(&sess, Sort::Cpu);
    tokio::time::sleep(Duration::from_millis(50)).await;
    st.procs.session_ended(sess.id);
    tokio::time::sleep(Duration::from_millis(30)).await;
    processes_msgs(&mut rx);
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(processes_msgs(&mut rx).is_empty(), "stops when the session drops");
}

#[tokio::test]
async fn kill_reply_is_banner_plus_result() {
    let d = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(d.path().join("profiles")).unwrap();
    std::fs::write(d.path().join("profiles/home.toml"), "name = \"Home\"
grid = { cols = 1, rows = 1 }
").unwrap();
    let st = AppState::new(d.path().to_path_buf(), tessel_core::load_dir(d.path()).unwrap(), None).unwrap();
    let (sess, mut rx) = st.add_session(DeviceId("tab".into()));
    let mut msgs = vec![];
    let mut collect = |rx: &mut tokio::sync::mpsc::UnboundedReceiver<Out>, want: usize| {
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while msgs.len() < want && std::time::Instant::now() < deadline {
            match rx.try_recv() {
                Ok(Out::Text(t)) => {
                    let m: serde_json::Value = serde_json::from_str(&t).unwrap();
                    if m["t"] == "banner" || m["t"] == "kill_result" {
                        msgs.push(m);
                    }
                }
                _ => std::thread::sleep(Duration::from_millis(10)),
            }
        }
        msgs.clone()
    };

    procs::request_kill(sess.clone(), "tab".into(), u32::MAX - 2, "ghost.exe".into());
    tokio::time::sleep(Duration::from_millis(10)).await;
    let got = collect(&mut rx, 2);
    assert_eq!(got[0], serde_json::json!({"t":"banner","level":"error","text":"That process already ended"}));
    assert_eq!(got[1], serde_json::json!({"t":"kill_result","pid":u32::MAX - 2,"ok":false}));

    procs::request_kill(sess.clone(), "tab".into(), 4, "System".into());
    tokio::time::sleep(Duration::from_millis(10)).await;
    let got = collect(&mut rx, 4);
    assert_eq!(got[2]["level"], "error");
    assert_eq!(got[2]["text"], "Can't end System (4): it's a protected Windows process");
    assert_eq!(got[3], serde_json::json!({"t":"kill_result","pid":4,"ok":false}));
}
