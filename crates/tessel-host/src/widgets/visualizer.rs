//! Audio visualizer: WASAPI loopback capture -> 2048-point FFT -> 48 log-spaced bands.
//!
//! The host pushes one binary WebSocket frame per tick (~30 fps) to sessions that show a
//! visualizer tile: byte 0 is [`FRAME_TAG`], then [`BANDS`] bytes (0..255). Capture runs only
//! while some session shows a visualizer; the [`Capture`] trait keeps the OS out of the tests.
use rustfft::{num_complex::Complex, FftPlanner};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Number of bands per frame.
pub const BANDS: usize = 48;
/// FFT size and ring length, in samples.
pub const FFT_SIZE: usize = 2048;
/// First byte of every visualizer frame (`'V'`).
pub const FRAME_TAG: u8 = 0x56;
/// Time between frames while there is sound.
pub const FRAME_EVERY: Duration = Duration::from_millis(33);
/// Time between frames once the smoothed output has decayed to silence.
pub const SILENT_EVERY: Duration = Duration::from_secs(1);

const F_LO: f32 = 30.0;
const F_HI: f32 = 16_000.0;
/// Level that maps to 0 and 1 (dB relative to a full-scale sine).
const DB_FLOOR: f32 = -80.0;
const DB_CEIL: f32 = -10.0;
const ATTACK: f32 = 0.6;
const DECAY: f32 = 0.15;

/// Band levels (0..1, `n` of them, log-spaced 30 Hz to 16 kHz) of the last [`FFT_SIZE`] samples.
/// Shorter input is zero-padded. No smoothing; see [`Smoother`]. One-shot convenience over
/// [`Analyzer`], which keeps the FFT plan and window between calls.
pub fn bands(samples: &[f32], sample_rate: u32, n: usize) -> Vec<f32> {
    Analyzer::new().bands(samples, sample_rate, n)
}

/// FFT plan and Hann window, built once and reused for every frame.
pub struct Analyzer {
    fft: Arc<dyn rustfft::Fft<f32>>,
    window: Vec<f32>,
    /// Sum of the window; rescales so a full-scale sine reads 1.0.
    gain: f32,
}

impl Default for Analyzer {
    fn default() -> Self {
        Self::new()
    }
}

impl Analyzer {
    pub fn new() -> Self {
        let window: Vec<f32> = (0..FFT_SIZE)
            .map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / (FFT_SIZE - 1) as f32).cos())
            .collect();
        let gain = window.iter().sum();
        Self { fft: FftPlanner::<f32>::new().plan_fft_forward(FFT_SIZE), window, gain }
    }

    pub fn bands(&self, samples: &[f32], sample_rate: u32, n: usize) -> Vec<f32> {
        if n == 0 {
            return vec![];
        }
        let tail = &samples[samples.len().saturating_sub(FFT_SIZE)..];
        let pad = FFT_SIZE - tail.len();
        let mut spec: Vec<Complex<f32>> = (0..FFT_SIZE)
            .map(|i| Complex::new(if i < pad { 0.0 } else { tail[i - pad] * self.window[i] }, 0.0))
            .collect();
        self.fft.process(&mut spec);
        let mag: Vec<f32> = spec[..FFT_SIZE / 2].iter().map(|c| 2.0 * c.norm() / self.gain).collect();

        let hz_per_bin = sample_rate as f32 / FFT_SIZE as f32;
        let nyquist = sample_rate as f32 / 2.0;
        let ratio = (F_HI / F_LO).powf(1.0 / n as f32);
        (0..n)
            .map(|i| {
                let lo = F_LO * ratio.powi(i as i32);
                let hi = lo * ratio;
                if lo >= nyquist {
                    return 0.0;
                }
                // Strongest bin inside the band; narrow low bands (< 1 bin) use the bin at their centre.
                let first = (lo / hz_per_bin).ceil() as usize;
                let last = ((hi / hz_per_bin).ceil() as usize).min(mag.len());
                let peak = if first < last {
                    mag[first..last].iter().copied().fold(0.0, f32::max)
                } else {
                    mag[(((lo * hi).sqrt() / hz_per_bin).round() as usize).min(mag.len() - 1)]
                };
                let db = 20.0 * peak.max(1e-9).log10();
                ((db - DB_FLOOR) / (DB_CEIL - DB_FLOOR)).clamp(0.0, 1.0)
            })
            .collect()
    }
}

/// Per-band exponential smoothing: fast attack (0.6), slow decay (0.15).
#[derive(Default)]
pub struct Smoother(Vec<f32>);

impl Smoother {
    pub fn apply(&mut self, raw: &[f32]) -> &[f32] {
        self.0.resize(raw.len(), 0.0);
        for (s, &r) in self.0.iter_mut().zip(raw) {
            let k = if r > *s { ATTACK } else { DECAY };
            *s += (r - *s) * k;
            if *s < 0.002 {
                *s = 0.0; // let the tail reach exact zero so silence can be detected
            }
        }
        &self.0
    }
}

/// Smoothed levels as a wire frame.
pub fn frame(levels: &[f32]) -> Vec<u8> {
    let mut f = Vec::with_capacity(1 + levels.len());
    f.push(FRAME_TAG);
    f.extend(levels.iter().map(|l| (l.clamp(0.0, 1.0) * 255.0).round() as u8));
    f
}

/// Whether a frame carries no sound.
pub fn is_silent(frame: &[u8]) -> bool {
    frame.iter().skip(1).all(|&b| b == 0)
}

/// The most recent mono samples from the capture, shared with the capture callback.
#[derive(Clone, Default)]
pub struct Ring {
    buf: Arc<Mutex<RingBuf>>,
    errored: Arc<AtomicBool>,
}

struct RingBuf {
    samples: VecDeque<f32>,
    rate: u32,
    /// Samples ever pushed; tells the reader whether the stream delivered anything new.
    pushed: u64,
}

impl Default for RingBuf {
    fn default() -> Self {
        Self { samples: VecDeque::with_capacity(FFT_SIZE), rate: 0, pushed: 0 }
    }
}

impl Ring {
    /// Add interleaved samples, mixing `channels` down to mono.
    pub fn push(&self, interleaved: impl Iterator<Item = f32>, channels: usize, rate: u32) {
        let channels = channels.max(1);
        let mut r = self.buf.lock().unwrap_or_else(|e| e.into_inner());
        r.rate = rate;
        let (mut sum, mut n) = (0.0f32, 0);
        for s in interleaved {
            sum += s;
            n += 1;
            if n == channels {
                if r.samples.len() == FFT_SIZE {
                    r.samples.pop_front();
                }
                r.samples.push_back(sum / channels as f32);
                r.pushed += 1;
                (sum, n) = (0.0, 0);
            }
        }
    }

    /// Copy the samples into `out` (reusing its allocation); returns `(sample rate, total pushed)`.
    pub fn snapshot_into(&self, out: &mut Vec<f32>) -> (u32, u64) {
        out.clear();
        let r = self.buf.lock().unwrap_or_else(|e| e.into_inner());
        out.extend(r.samples.iter().copied());
        (r.rate, r.pushed)
    }

    /// `(samples, sample rate, total pushed so far)`.
    pub fn snapshot(&self) -> (Vec<f32>, u32, u64) {
        let mut v = Vec::with_capacity(FFT_SIZE);
        let (rate, pushed) = self.snapshot_into(&mut v);
        (v, rate, pushed)
    }

    /// The stream broke (device unplugged, default output switched); the host reopens capture.
    pub fn set_error(&self) {
        self.errored.store(true, Ordering::SeqCst);
    }

    pub fn has_error(&self) -> bool {
        self.errored.load(Ordering::SeqCst)
    }
}

/// Keeps a capture running; dropping it stops the capture.
pub type CaptureGuard = Box<dyn Send>;

/// An audio capture that fills a [`Ring`] while the returned guard lives.
pub trait Capture: Send + Sync + 'static {
    /// Start capturing. May block briefly (device setup); callers run it off the async runtime.
    fn start(&self, ring: Ring) -> anyhow::Result<CaptureGuard>;
    /// Identity of the device capture would use now; a change means the stream should be reopened.
    fn device_id(&self) -> Option<String> {
        None
    }
}

/// WASAPI loopback of the default output device via cpal.
pub struct CpalCapture;

struct StopOnDrop(Option<std::sync::mpsc::Sender<()>>);
impl Drop for StopOnDrop {
    fn drop(&mut self) {
        self.0.take(); // the capture thread sees the channel close and drops the stream
    }
}

impl Capture for CpalCapture {
    fn device_id(&self) -> Option<String> {
        use cpal::traits::{DeviceTrait, HostTrait};
        let d = cpal::default_host().default_output_device()?;
        d.id().ok().map(|i| i.to_string())
    }

    fn start(&self, ring: Ring) -> anyhow::Result<CaptureGuard> {
        // The cpal stream is not `Send`, so one thread owns it from build to drop.
        let (stop_tx, stop_rx) = std::sync::mpsc::channel::<()>();
        let (ready_tx, ready_rx) = std::sync::mpsc::channel::<anyhow::Result<()>>();
        std::thread::Builder::new().name("tessel-loopback".into()).spawn(move || match build_stream(&ring) {
            Ok(stream) => {
                let _ = ready_tx.send(Ok(()));
                let _ = stop_rx.recv(); // returns Err when the guard drops
                drop(stream);
            }
            Err(e) => {
                let _ = ready_tx.send(Err(e));
            }
        })?;
        match ready_rx.recv_timeout(Duration::from_secs(5)) {
            Ok(Ok(())) => Ok(Box::new(StopOnDrop(Some(stop_tx)))),
            Ok(Err(e)) => Err(e),
            Err(_) => Err(anyhow::anyhow!("audio device setup timed out")),
        }
    }
}

/// Whether a stream error means the stream stopped (reopen) rather than a passing glitch.
fn is_fatal(kind: cpal::ErrorKind) -> bool {
    use cpal::ErrorKind::*;
    !matches!(kind, Xrun | RealtimeDenied | DeviceChanged)
}

fn build_stream(ring: &Ring) -> anyhow::Result<cpal::Stream> {
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    use cpal::SampleFormat;
    let host = cpal::default_host();
    let device = host.default_output_device().ok_or_else(|| anyhow::anyhow!("no default output device"))?;
    let cfg = device.default_output_config()?;
    let (channels, rate) = (cfg.channels() as usize, cfg.sample_rate());
    // Fatal errors flag the ring; the host logs, reopens, and backs off. cpal also reports
    // glitches and notices through this callback (buffer xruns, a refused real-time priority,
    // a followed default-device change): the stream keeps running, so those must not reopen it.
    let flag = ring.clone();
    let err = move |e: cpal::Error| {
        if is_fatal(e.kind()) {
            tracing::warn!("visualizer: audio stream error: {e}");
            flag.set_error();
        } else {
            tracing::debug!("visualizer: audio stream notice: {e}");
        }
    };
    let ring = ring.clone();
    // An input stream on an output device is WASAPI loopback.
    let stream = match cfg.sample_format() {
        SampleFormat::F32 => {
            device.build_input_stream(cfg.into(), move |d: &[f32], _: &_| ring.push(d.iter().copied(), channels, rate), err, None)?
        }
        SampleFormat::I16 => device.build_input_stream(
            cfg.into(),
            move |d: &[i16], _: &_| ring.push(d.iter().map(|&s| f32::from(s) / 32768.0), channels, rate),
            err,
            None,
        )?,
        SampleFormat::I32 => device.build_input_stream(
            cfg.into(),
            move |d: &[i32], _: &_| ring.push(d.iter().map(|&s| s as f32 / 2_147_483_648.0), channels, rate),
            err,
            None,
        )?,
        other => anyhow::bail!("unsupported sample format {other}"),
    };
    stream.play()?;
    Ok(stream)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(freq: f32, rate: u32, len: usize) -> Vec<f32> {
        (0..len).map(|i| (std::f32::consts::TAU * freq * i as f32 / rate as f32).sin()).collect()
    }

    fn argmax(v: &[f32]) -> usize {
        v.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).unwrap().0
    }

    #[test]
    fn sine_1khz_peaks_in_right_band() {
        let b = bands(&sine(1000.0, 48_000, FFT_SIZE), 48_000, BANDS);
        // 1 kHz sits at 48 * ln(1000/30) / ln(16000/30) = 26.8 -> band 26.
        assert_eq!(argmax(&b), 26, "{b:?}");
        assert!(b[26] > 0.9, "full-scale sine should be near the top: {}", b[26]);
        assert!(b[10] < 0.2 && b[40] < 0.2, "far bands stay low");
    }

    #[test]
    fn only_stream_stopping_errors_are_fatal() {
        use cpal::ErrorKind::*;
        assert!(!is_fatal(Xrun) && !is_fatal(RealtimeDenied) && !is_fatal(DeviceChanged));
        assert!(is_fatal(DeviceNotAvailable) && is_fatal(StreamInvalidated) && is_fatal(BackendError));
    }

    #[test]
    fn silence_is_zero() {
        assert!(bands(&vec![0.0; FFT_SIZE], 48_000, BANDS).iter().all(|&v| v == 0.0));
        assert!(bands(&[], 44_100, BANDS).iter().all(|&v| v == 0.0));
    }

    #[test]
    fn output_len_48() {
        assert_eq!(bands(&sine(440.0, 44_100, 500), 44_100, 48).len(), 48);
        assert_eq!(bands(&sine(440.0, 44_100, 5000), 44_100, 48).len(), 48);
        assert_eq!(bands(&[], 48_000, 12).len(), 12);
    }

    #[test]
    fn smoother_attacks_fast_and_decays_to_zero() {
        let mut s = Smoother::default();
        assert!((s.apply(&[1.0])[0] - 0.6).abs() < 1e-6);
        let mut v = s.apply(&[0.0])[0];
        assert!((v - 0.51).abs() < 1e-6);
        for _ in 0..60 {
            v = s.apply(&[0.0])[0];
        }
        assert_eq!(v, 0.0);
    }

    #[test]
    fn frame_layout_and_silence() {
        let f = frame(&[1.0; BANDS]);
        assert_eq!((f.len(), f[0], f[1]), (49, 0x56, 255));
        assert!(!is_silent(&f));
        assert!(is_silent(&frame(&[0.0; BANDS])));
    }

    #[test]
    fn ring_mixes_to_mono_and_keeps_last_2048() {
        let r = Ring::default();
        r.push([1.0, 3.0, 5.0, 7.0].into_iter(), 2, 48_000);
        assert_eq!(r.snapshot().0, vec![2.0, 6.0]);
        r.push((0..3000).map(|_| 0.5), 1, 48_000);
        let (s, rate, pushed) = r.snapshot();
        assert_eq!((s.len(), rate, pushed), (FFT_SIZE, 48_000, 3002));
    }
}
