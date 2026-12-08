//! Processes: who is using the CPU, RAM and GPU, and End task.
//!
//! - [`SystemProcs`] samples every process (sysinfo for CPU and memory, the Windows "GPU Engine"
//!   performance counters for GPU) and caches the result briefly, so the gauges and any open
//!   Processes sheets share one sample a second.
//! - [`Streams`] sends the top rows to each session that has the Processes sheet open, every
//!   second, and stops when the sheet closes or the session ends.
//! - [`kill`] ends a process by PID, refusing core Windows processes and Tessel itself.
//!
//! Per-process GPU %: the counter has one instance per (process, engine), named like
//! `pid_1234_luid_0x00000000_0x0000D1A3_phys_0_eng_0_engtype_3D`. Engines of the same type are
//! summed per process and the busiest engine type is the process's GPU % (what Task Manager's GPU
//! column shows), capped at 100.
use crate::app::Session;
use crate::protocol::ServerMsg;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, RwLock, Weak};
use std::time::{Duration, Instant};
use tokio::task::AbortHandle;

/// Rows a Processes sheet shows.
pub const SHEET_ROWS: usize = 8;

/// One process in a Processes sheet. `cpu` and `gpu` are 0..100 % of the whole machine.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ProcRow {
    pub pid: u32,
    pub name: String,
    pub cpu: f64,
    pub ram_mb: f64,
    pub gpu: f64,
    /// End task will refuse it ([`protected`]); the sheet disables the button.
    pub protected: bool,
}

/// What a top list or sheet is ordered by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Sort {
    #[default]
    Cpu,
    Ram,
    Gpu,
}

impl Sort {
    fn value(self, r: &ProcRow) -> f64 {
        match self {
            Sort::Cpu => r.cpu,
            Sort::Ram => r.ram_mb,
            Sort::Gpu => r.gpu,
        }
    }

    /// Order of comparison: this metric, then the others (so idle processes rank by what they
    /// do use, not alphabetically).
    fn keys(self) -> [Sort; 3] {
        match self {
            Sort::Cpu => [Sort::Cpu, Sort::Ram, Sort::Gpu],
            Sort::Ram => [Sort::Ram, Sort::Cpu, Sort::Gpu],
            Sort::Gpu => [Sort::Gpu, Sort::Cpu, Sort::Ram],
        }
    }
}

/// A gauge card's "who's using it" entry. `value`: % for CPU and GPU, MB for RAM.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Top {
    pub name: String,
    pub pid: u32,
    pub value: f64,
}

/// The `n` processes with the highest `by`, highest first; ties go to the higher use of the other
/// metrics, then by name and PID.
pub fn top(rows: &[ProcRow], by: Sort, n: usize) -> Vec<ProcRow> {
    let mut v: Vec<&ProcRow> = rows.iter().collect();
    v.sort_by(|a, b| {
        by.keys()
            .iter()
            .fold(std::cmp::Ordering::Equal, |o, k| o.then_with(|| k.value(b).total_cmp(&k.value(a))))
            .then_with(|| a.name.cmp(&b.name))
            .then_with(|| a.pid.cmp(&b.pid))
    });
    v.into_iter().take(n).cloned().collect()
}

/// The three processes using the most of `by`, skipping those using none of it.
pub fn top3(rows: &[ProcRow], by: Sort) -> Vec<Top> {
    top(rows, by, 3)
        .into_iter()
        .filter(|r| by.value(r) > 0.0)
        .map(|r| Top { value: by.value(&r), name: r.name, pid: r.pid })
        .collect()
}

/// Core Windows processes and Tessel itself; End task refuses them.
const PROTECTED: [&str; 10] = [
    "system", "smss.exe", "csrss.exe", "wininit.exe", "winlogon.exe", "services.exe", "lsass.exe", "svchost.exe",
    "dwm.exe", "tessel.exe",
];

/// Whether End task must refuse this process: PIDs 0 and 4, or a protected name (any case).
pub fn protected(name: &str, pid: u32) -> bool {
    pid == 0 || pid == 4 || PROTECTED.iter().any(|p| p.eq_ignore_ascii_case(name))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KillError {
    Protected,
    NotFound,
    AccessDenied,
    Other(String),
}

impl std::fmt::Display for KillError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            KillError::Protected => f.write_str("it's a protected Windows process"),
            KillError::NotFound => f.write_str("it's no longer running"),
            KillError::AccessDenied => f.write_str("access denied (it runs as administrator or another user)"),
            KillError::Other(e) => f.write_str(e),
        }
    }
}
impl std::error::Error for KillError {}

/// End the process `pid`, which the caller saw as `name` (TerminateProcess).
///
/// PIDs are reused, so the identity is checked on the process actually opened: the handle is
/// opened first, its image name read from that handle, and only if that name is not
/// [`protected`] and matches `name` (any case) is it terminated. A different (or exited)
/// process behind the PID is [`KillError::NotFound`]. PIDs 0 and 4 and this process are refused
/// before any OS call.
pub fn kill(pid: u32, name: &str) -> Result<(), KillError> {
    if pid == 0 || pid == 4 || pid == std::process::id() || protected(name, pid) {
        return Err(KillError::Protected);
    }
    terminate(pid, name)
}

#[cfg(windows)]
fn terminate(pid: u32, expected: &str) -> Result<(), KillError> {
    use windows::Win32::Foundation::{CloseHandle, ERROR_ACCESS_DENIED, ERROR_INVALID_PARAMETER, HANDLE, STILL_ACTIVE};
    use windows::Win32::System::Threading::{
        GetExitCodeProcess, OpenProcess, QueryFullProcessImageNameW, TerminateProcess, PROCESS_NAME_WIN32,
        PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE,
    };
    let map = |e: windows::core::Error| {
        if e.code() == ERROR_ACCESS_DENIED.to_hresult() {
            KillError::AccessDenied
        } else if e.code() == ERROR_INVALID_PARAMETER.to_hresult() {
            KillError::NotFound
        } else {
            KillError::Other(e.message())
        }
    };
    /// Closes the handle however we leave.
    struct Owned(HANDLE);
    impl Drop for Owned {
        fn drop(&mut self) {
            // SAFETY: a handle we opened and close once.
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
    // SAFETY: plain Win32 calls on a handle we own; the name buffer outlives the call and its
    // length is passed in and read back.
    unsafe {
        let h = Owned(OpenProcess(PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION, false, pid).map_err(map)?);
        let mut code = 0u32;
        GetExitCodeProcess(h.0, &mut code).map_err(map)?;
        // A handle can outlive its process. (Exit code 259 looks the same as running; harmless.)
        if code != STILL_ACTIVE.0 as u32 {
            return Err(KillError::NotFound);
        }
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        QueryFullProcessImageNameW(h.0, PROCESS_NAME_WIN32, windows::core::PWSTR(buf.as_mut_ptr()), &mut len).map_err(map)?;
        let path = String::from_utf16_lossy(&buf[..len as usize]);
        let actual = path.rsplit(['\\', '/']).next().unwrap_or(&path);
        if protected(actual, pid) {
            return Err(KillError::Protected);
        }
        if !actual.eq_ignore_ascii_case(expected) {
            return Err(KillError::NotFound); // the PID now belongs to another process
        }
        TerminateProcess(h.0, 1).map_err(map)
    }
}

#[cfg(not(windows))]
fn terminate(_pid: u32, _expected: &str) -> Result<(), KillError> {
    Err(KillError::Other("End task is only supported on Windows".into()))
}

/// `(pid, engine type)` from a "GPU Engine" counter instance name.
pub fn gpu_instance(name: &str) -> Option<(u32, &str)> {
    let rest = name.strip_prefix("pid_")?;
    let pid = rest.split('_').next()?.parse().ok()?;
    let (_, engtype) = rest.rsplit_once("_engtype_")?;
    (!engtype.is_empty()).then_some((pid, engtype))
}

/// GPU % per process from `(instance name, utilization %)` samples: engines of one type are
/// summed, the busiest type counts, capped at 100. Unparseable instances are skipped.
pub fn gpu_by_pid<'a>(samples: impl IntoIterator<Item = (&'a str, f64)>) -> HashMap<u32, f64> {
    let mut per_type: HashMap<(u32, &str), f64> = HashMap::new();
    for (name, v) in samples {
        if let Some(key) = gpu_instance(name) {
            if v.is_finite() && v > 0.0 {
                *per_type.entry(key).or_default() += v;
            }
        }
    }
    let mut out: HashMap<u32, f64> = HashMap::new();
    for ((pid, _), v) in per_type {
        let e = out.entry(pid).or_default();
        *e = e.max(v.min(100.0));
    }
    out
}

/// Every process's usage, sampled at most about once a second. Blocking: call off the runtime.
pub trait ProcSource: Send + Sync {
    fn rows(&self) -> Arc<Vec<ProcRow>>;
}

/// Samples newer than this are reused (the gauges and the sheets poll every second).
const REUSE_FOR: Duration = Duration::from_millis(800);

/// The real [`ProcSource`]: sysinfo plus the GPU Engine performance counters.
pub struct SystemProcs(Mutex<Sampler>);

struct Sampler {
    sys: Option<sysinfo::System>,
    cpus: f64,
    #[cfg(windows)]
    gpu: Option<pdh::GpuCounters>,
    #[cfg(windows)]
    gpu_tried: bool,
    last: Option<(Instant, Arc<Vec<ProcRow>>)>,
}

impl Default for SystemProcs {
    fn default() -> Self {
        Self::new()
    }
}

impl SystemProcs {
    pub fn new() -> Self {
        let cpus = std::thread::available_parallelism().map_or(1, |n| n.get()) as f64;
        Self(Mutex::new(Sampler {
            sys: None,
            cpus,
            #[cfg(windows)]
            gpu: None,
            #[cfg(windows)]
            gpu_tried: false,
            last: None,
        }))
    }
}

impl ProcSource for SystemProcs {
    fn rows(&self) -> Arc<Vec<ProcRow>> {
        let mut s = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((at, rows)) = &s.last {
            if at.elapsed() < REUSE_FOR {
                return rows.clone();
            }
        }
        let rows = Arc::new(s.sample());
        s.last = Some((Instant::now(), rows.clone()));
        rows
    }
}

impl Sampler {
    fn sample(&mut self) -> Vec<ProcRow> {
        #[cfg(windows)]
        let gpu = {
            if !self.gpu_tried {
                self.gpu_tried = true;
                self.gpu = match pdh::GpuCounters::open() {
                    Ok(g) => Some(g),
                    Err(e) => {
                        tracing::info!("per-process GPU unavailable: {e}");
                        None
                    }
                };
            }
            self.gpu.as_mut().map(|g| g.collect()).unwrap_or_default()
        };
        #[cfg(not(windows))]
        let gpu: HashMap<u32, f64> = HashMap::new();

        let first = self.sys.is_none();
        if first {
            match sysinfo::System::new() {
                Ok(s) => self.sys = Some(s),
                Err(e) => {
                    tracing::warn!("process list unavailable: {e}");
                    return vec![];
                }
            }
        }
        let Some(sys) = self.sys.as_mut() else { return vec![] };
        sys.refresh_processes_specifics(
            sysinfo::ProcessesToUpdate::All,
            true,
            sysinfo::ProcessRefreshKind::nothing().with_cpu().with_memory(),
        );
        let cpus = self.cpus;
        sys.processes()
            .values()
            .filter(|p| p.pid().as_u32() != 0)
            .map(|p| {
                let pid = p.pid().as_u32();
                let name = p.name().to_string_lossy().into_owned();
                ProcRow {
                    pid,
                    // The first refresh has no earlier sample to measure against.
                    cpu: if first { 0.0 } else { round1((p.cpu_usage() as f64 / cpus).clamp(0.0, 100.0)) },
                    ram_mb: round1(p.memory() as f64 / (1024.0 * 1024.0)),
                    gpu: round1(gpu.get(&pid).copied().unwrap_or(0.0)),
                    protected: protected(&name, pid),
                    name,
                }
            })
            .collect()
    }
}

fn round1(x: f64) -> f64 {
    (x * 10.0).round() / 10.0
}

#[cfg(windows)]
mod pdh {
    //! The `\GPU Engine(*)\Utilization Percentage` counter. It is a rate: each collection reports
    //! usage since the previous one, so the first collection after opening reads nothing.
    use std::collections::HashMap;
    use windows::core::PCWSTR;
    use windows::Win32::System::Performance::{
        PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterArrayW, PdhOpenQueryW,
        PDH_CSTATUS_NEW_DATA, PDH_CSTATUS_VALID_DATA, PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE, PDH_HCOUNTER,
        PDH_HQUERY, PDH_MORE_DATA,
    };

    pub struct GpuCounters {
        query: PDH_HQUERY,
        counter: PDH_HCOUNTER,
        /// Counter array buffer, reused (u64 keeps the item structs aligned).
        buf: Vec<u64>,
    }

    // SAFETY: PDH query handles may be used from any thread; access is serialised by the
    // sampler's mutex.
    unsafe impl Send for GpuCounters {}

    impl GpuCounters {
        pub fn open() -> Result<Self, String> {
            let path: Vec<u16> = r"\GPU Engine(*)\Utilization Percentage".encode_utf16().chain([0]).collect();
            // SAFETY: out-pointers to locals; the query is closed on failure or in Drop.
            unsafe {
                let mut query = PDH_HQUERY::default();
                let r = PdhOpenQueryW(PCWSTR::null(), 0, &mut query);
                if r != 0 {
                    return Err(format!("PdhOpenQuery failed ({r:#x})"));
                }
                let mut counter = PDH_HCOUNTER::default();
                let r = PdhAddEnglishCounterW(query, PCWSTR(path.as_ptr()), 0, &mut counter);
                if r != 0 {
                    PdhCloseQuery(query);
                    return Err(format!("no GPU Engine counters ({r:#x})"));
                }
                PdhCollectQueryData(query); // baseline for the first real reading
                Ok(Self { query, counter, buf: Vec::new() })
            }
        }

        /// GPU % per PID since the previous call.
        pub fn collect(&mut self) -> HashMap<u32, f64> {
            // SAFETY: the buffer is sized as PDH asks; items are read only up to the count it
            // returns, and their name pointers point into that same buffer.
            unsafe {
                if PdhCollectQueryData(self.query) != 0 {
                    return HashMap::new();
                }
                for _ in 0..3 {
                    let (mut size, mut count) = (0u32, 0u32);
                    let r = PdhGetFormattedCounterArrayW(self.counter, PDH_FMT_DOUBLE, &mut size, &mut count, None);
                    if r != PDH_MORE_DATA || size == 0 {
                        return HashMap::new();
                    }
                    self.buf.resize((size as usize).div_ceil(8), 0);
                    let mut size = (self.buf.len() * 8) as u32;
                    let items = self.buf.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W;
                    let r = PdhGetFormattedCounterArrayW(self.counter, PDH_FMT_DOUBLE, &mut size, &mut count, Some(items));
                    if r == PDH_MORE_DATA {
                        continue; // instances appeared in between
                    }
                    if r != 0 {
                        return HashMap::new();
                    }
                    let items = std::slice::from_raw_parts(items, count as usize);
                    let names: Vec<(String, f64)> = items
                        .iter()
                        .filter(|i| i.FmtValue.CStatus == PDH_CSTATUS_VALID_DATA || i.FmtValue.CStatus == PDH_CSTATUS_NEW_DATA)
                        .map(|i| (i.szName.to_string().unwrap_or_default(), i.FmtValue.Anonymous.doubleValue))
                        .collect();
                    return super::gpu_by_pid(names.iter().map(|(n, v)| (n.as_str(), *v)));
                }
                HashMap::new()
            }
        }
    }

    impl Drop for GpuCounters {
        fn drop(&mut self) {
            // SAFETY: closing the query we opened (also frees its counter).
            unsafe {
                PdhCloseQuery(self.query);
            }
        }
    }
}

struct Open {
    sort: Arc<Mutex<Sort>>,
    task: AbortHandle,
}

/// Processes sheets that are open, by session id; one streaming task each.
pub struct Streams {
    source: RwLock<Option<Arc<dyn ProcSource>>>,
    every: RwLock<Duration>,
    open: Mutex<HashMap<u64, Open>>,
}

impl Default for Streams {
    fn default() -> Self {
        Self { source: RwLock::new(None), every: RwLock::new(Duration::from_secs(1)), open: Mutex::new(HashMap::new()) }
    }
}

impl Streams {
    pub fn set_source(&self, src: Arc<dyn ProcSource>) {
        *self.source.write().unwrap() = Some(src);
    }

    /// How often rows go out (tests shorten it). Applies to sheets opened afterwards.
    pub fn set_interval(&self, every: Duration) {
        *self.every.write().unwrap() = every;
    }

    /// The session opened its Processes sheet, or changed its sort: rows go out now and then
    /// every second. Without a source (no process list on this OS) nothing is sent.
    pub fn open(&self, sess: &Arc<Session>, sort: Sort) {
        let Some(src) = self.source.read().unwrap().clone() else { return };
        let mut open = self.open.lock().unwrap();
        if let Some(o) = open.get(&sess.id) {
            if !o.task.is_finished() {
                *o.sort.lock().unwrap() = sort;
                let sess = sess.clone();
                tokio::spawn(async move { send_rows(&src, &sess, sort).await });
                return;
            }
        }
        let shared = Arc::new(Mutex::new(sort));
        let task = tokio::spawn(stream(Arc::downgrade(sess), src, shared.clone(), *self.every.read().unwrap()));
        if let Some(old) = open.insert(sess.id, Open { sort: shared, task: task.abort_handle() }) {
            old.task.abort();
        }
    }

    /// The session closed its sheet.
    pub fn close(&self, session: u64) {
        if let Some(o) = self.open.lock().unwrap().remove(&session) {
            o.task.abort();
        }
    }

    pub fn session_ended(&self, session: u64) {
        self.close(session);
    }
}

async fn send_rows(src: &Arc<dyn ProcSource>, sess: &Session, sort: Sort) {
    let src = src.clone();
    let Ok(rows) = tokio::task::spawn_blocking(move || src.rows()).await else { return };
    sess.send(ServerMsg::Processes { rows: top(&rows, sort, SHEET_ROWS) });
}

async fn stream(sess: Weak<Session>, src: Arc<dyn ProcSource>, sort: Arc<Mutex<Sort>>, every: Duration) {
    let mut tick = tokio::time::interval(every);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        tick.tick().await;
        let Some(s) = sess.upgrade() else { return };
        let by = *sort.lock().unwrap();
        send_rows(&src, &s, by).await;
    }
}

/// End task from a device: runs off the runtime, logs it, and answers with a banner plus a
/// [`ServerMsg::KillResult`] for the row.
pub fn request_kill(sess: Arc<Session>, device: String, pid: u32, name: String) {
    tokio::task::spawn_blocking(move || {
        let res = kill(pid, &name);
        let banner = match &res {
            Ok(()) => {
                tracing::info!("device {device} ended {name} (pid {pid})");
                ServerMsg::banner("info", format!("Ended {name} ({pid})"))
            }
            Err(e) => {
                tracing::info!("device {device}: end task {name} (pid {pid}) refused: {e}");
                ServerMsg::banner("error", match e {
                    KillError::NotFound => "That process already ended".to_string(),
                    e => format!("Can't end {name} ({pid}): {e}"),
                })
            }
        };
        sess.send(banner);
        sess.send(ServerMsg::KillResult { pid, ok: res.is_ok() });
    });
}
