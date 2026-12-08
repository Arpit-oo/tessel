//! System gauges: CPU, RAM, network (sysinfo) and, with an NVIDIA GPU, GPU load and temperature
//! (NVML, loaded at runtime; absent → the GPU fields are left out).
//!
//! Data: `{cpu, ram, gpu?, gpu_temp?, net_up, net_down, levels:{cpu, ram, gpu?, gpu_temp?},
//! history:{cpu:[..60]}, top:{cpu, ram, gpu}, gpu_info?:{name, vram_used_mb, vram_total_mb,
//! temp_c}}`. Percentages and °C are 0..100; network is bytes/s. `top.<metric>` lists the (up to)
//! three processes using the most of it as `{name, pid, value}` (value: % for CPU/GPU, MB for RAM);
//! a GPU-temperature card shows `top.gpu`. `gpu_info` needs NVML.
use super::{BoxFut, WidgetSource};
use crate::procs::{top3, ProcSource, Sort, SystemProcs};
use std::sync::Arc;
use serde_json::{json, Map, Value};
use std::collections::VecDeque;
use std::time::Instant;
use sysinfo::{Networks, System};

/// CPU samples kept for the sparkline (one per second).
pub const HISTORY: usize = 60;

/// Colour band for a 0..100 reading: `"normal"`, `"amber"` at ≥70, `"red"` at ≥90.
pub fn threshold_colour(value: f32) -> &'static str {
    if value >= 90.0 {
        "red"
    } else if value >= 70.0 {
        "amber"
    } else {
        "normal"
    }
}

enum Gpu {
    Unknown,
    Absent,
    Present(Box<nvml_wrapper::Nvml>),
}

/// The gauge source. Sampling (sysinfo, NVML load and queries) runs on the blocking pool.
pub struct Gauges(Arc<std::sync::Mutex<Sampler>>);

/// What NVML reports for the first GPU.
struct GpuReading {
    util: f32,
    temp: f32,
    name: Option<String>,
    vram_used_mb: u64,
    vram_total_mb: u64,
}

struct Sampler {
    procs: Arc<dyn ProcSource>,
    sys: System,
    nets: Networks,
    last_net: Instant,
    gpu: Gpu,
    gpu_error_logged: bool,
    history: VecDeque<f64>,
}

impl Gauges {
    pub fn new() -> anyhow::Result<Self> {
        Self::with_procs(Arc::new(SystemProcs::new()))
    }

    /// Gauges reading top processes from `procs` (shared with the Processes sheets).
    pub fn with_procs(procs: Arc<dyn ProcSource>) -> anyhow::Result<Self> {
        Ok(Self(Arc::new(std::sync::Mutex::new(Sampler::new(procs)?))))
    }
}

impl Sampler {
    fn new(procs: Arc<dyn ProcSource>) -> anyhow::Result<Self> {
        let mut sys = System::new()?;
        sys.refresh_cpu_usage(); // baseline: the first reading after this one is meaningful
        Ok(Self {
            procs,
            sys,
            nets: Networks::new_with_refreshed_list()?,
            last_net: Instant::now(),
            gpu: Gpu::Unknown,
            gpu_error_logged: false,
            history: VecDeque::with_capacity(HISTORY),
        })
    }

    /// GPU utilisation, temperature, name and memory, if an NVIDIA GPU answers.
    fn gpu(&mut self) -> Option<GpuReading> {
        if let Gpu::Unknown = self.gpu {
            self.gpu = match nvml_wrapper::Nvml::init() {
                Ok(n) => Gpu::Present(Box::new(n)),
                Err(e) => {
                    tracing::info!("no NVML ({e}); GPU gauges hidden");
                    Gpu::Absent
                }
            };
        }
        let Gpu::Present(nvml) = &self.gpu else { return None };
        let read = || -> Result<GpuReading, nvml_wrapper::error::NvmlError> {
            let d = nvml.device_by_index(0)?;
            let util = d.utilization_rates()?.gpu as f32;
            let temp = d.temperature(nvml_wrapper::enum_wrappers::device::TemperatureSensor::Gpu)? as f32;
            // Name and memory are extras: their failure doesn't hide the gauge.
            let name = d.name().ok();
            let (vram_used_mb, vram_total_mb) = d.memory_info().map_or((0, 0), |m| (m.used >> 20, m.total >> 20));
            Ok(GpuReading { util, temp, name, vram_used_mb, vram_total_mb })
        };
        match read() {
            Ok(v) => Some(v),
            Err(e) => {
                if !self.gpu_error_logged {
                    tracing::warn!("reading GPU gauges: {e}");
                    self.gpu_error_logged = true;
                }
                None
            }
        }
    }

    fn sample(&mut self) -> Value {
        self.sys.refresh_cpu_usage();
        self.sys.refresh_memory();
        self.nets.refresh(true);
        let secs = self.last_net.elapsed().as_secs_f64().max(0.001);
        self.last_net = Instant::now();
        let (rx, tx) = self.nets.iter().fold((0u64, 0u64), |(r, t), (_, d)| (r + d.received(), t + d.transmitted()));

        let cpu = round1(self.sys.global_cpu_usage() as f64);
        let total = self.sys.total_memory();
        let ram = if total == 0 { 0.0 } else { round1(self.sys.used_memory() as f64 * 100.0 / total as f64) };
        if self.history.len() == HISTORY {
            self.history.pop_front();
        }
        self.history.push_back(cpu);

        let mut levels = Map::new();
        levels.insert("cpu".into(), threshold_colour(cpu as f32).into());
        levels.insert("ram".into(), threshold_colour(ram as f32).into());
        let mut v = json!({
            "cpu": cpu,
            "ram": ram,
            "net_up": (tx as f64 / secs).round() as u64,
            "net_down": (rx as f64 / secs).round() as u64,
            "history": { "cpu": self.history },
        });
        if let Some(g) = self.gpu() {
            v["gpu"] = g.util.into();
            v["gpu_temp"] = g.temp.into();
            levels.insert("gpu".into(), threshold_colour(g.util).into());
            levels.insert("gpu_temp".into(), threshold_colour(g.temp).into());
            v["gpu_info"] = json!({
                "name": g.name,
                "vram_used_mb": g.vram_used_mb,
                "vram_total_mb": g.vram_total_mb,
                "temp_c": g.temp,
            });
        }
        let rows = self.procs.rows();
        v["top"] = json!({
            "cpu": top3(&rows, Sort::Cpu),
            "ram": top3(&rows, Sort::Ram),
            "gpu": top3(&rows, Sort::Gpu),
        });
        v["levels"] = Value::Object(levels);
        v
    }
}

fn round1(x: f64) -> f64 {
    (x * 10.0).round() / 10.0
}

impl WidgetSource for Gauges {
    fn kind(&self) -> &'static str {
        "gauge"
    }
    fn poll(&mut self) -> BoxFut<'_, Option<Value>> {
        let s = self.0.clone();
        Box::pin(async move {
            tokio::task::spawn_blocking(move || s.lock().unwrap_or_else(|e| e.into_inner()).sample()).await.ok()
        })
    }
}
