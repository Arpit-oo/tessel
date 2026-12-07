//! Master volume of the default output device: `{level: 0..1, muted}`. `Slider` sets the level,
//! a `#mute` tap toggles mute.
use super::{BoxFut, LogOnce, WidgetSource};
use serde_json::{json, Value};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Notify;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VolumeState {
    pub level: f32,
    pub muted: bool,
}

/// The default render endpoint's volume. Real: [`CoreAudio`]; tests use a fake.
pub trait VolumeControl: Send + Sync + 'static {
    fn get(&self) -> BoxFut<'_, anyhow::Result<VolumeState>>;
    /// `level` is already clamped to 0..1.
    fn set_level(&self, level: f32) -> BoxFut<'_, anyhow::Result<()>>;
    fn toggle_mute(&self) -> BoxFut<'_, anyhow::Result<()>>;
}

/// Polls a [`VolumeControl`] (4 Hz, so keyboard volume keys show up quickly).
pub struct VolumeSource {
    ctl: Arc<dyn VolumeControl>,
    changed: Arc<Notify>,
    log: LogOnce,
}

impl VolumeSource {
    pub fn new(ctl: Arc<dyn VolumeControl>, changed: Arc<Notify>) -> Self {
        Self { ctl, changed, log: LogOnce::default() }
    }
}

impl WidgetSource for VolumeSource {
    fn kind(&self) -> &'static str {
        "volume"
    }
    fn interval(&self) -> Duration {
        Duration::from_millis(250)
    }
    fn changed(&self) -> Option<Arc<Notify>> {
        Some(self.changed.clone())
    }
    fn poll(&mut self) -> BoxFut<'_, Option<Value>> {
        Box::pin(async move {
            match self.ctl.get().await {
                Ok(s) => {
                    self.log.ok();
                    // Rounded so float noise doesn't count as a change.
                    let level = (s.level.clamp(0.0, 1.0) * 1000.0).round() / 1000.0;
                    Some(json!({ "level": level, "muted": s.muted }))
                }
                Err(e) => {
                    self.log.fail("reading volume", e);
                    None
                }
            }
        })
    }
}

#[cfg(windows)]
pub use core_audio::CoreAudio;

#[cfg(windows)]
mod core_audio {
    use super::{VolumeControl, VolumeState};
    use crate::widgets::{BoxFut, ComWorker, COM_TIMEOUT};
    use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
    use windows::Win32::Media::Audio::{eConsole, eRender, IMMDeviceEnumerator, MMDeviceEnumerator};
    use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};

    /// Core Audio on a dedicated COM (MTA) thread. The default endpoint is looked up on every call,
    /// so switching output devices just works.
    pub struct CoreAudio {
        worker: ComWorker<Option<IMMDeviceEnumerator>>,
    }

    fn endpoint(en: &mut Option<IMMDeviceEnumerator>) -> windows::core::Result<IAudioEndpointVolume> {
        // SAFETY: COM is initialised on this (worker) thread; the objects never leave it.
        unsafe {
            if en.is_none() {
                *en = Some(CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?);
            }
            let dev = en.as_ref().unwrap().GetDefaultAudioEndpoint(eRender, eConsole)?;
            dev.Activate(CLSCTX_ALL, None)
        }
    }

    impl CoreAudio {
        pub fn new() -> anyhow::Result<Self> {
            Ok(Self { worker: ComWorker::spawn("tessel-audio", COM_TIMEOUT, || None)? })
        }
    }

    impl VolumeControl for CoreAudio {
        fn get(&self) -> BoxFut<'_, anyhow::Result<VolumeState>> {
            Box::pin(async move {
                let r = self
                    .worker
                    .run(|en| -> windows::core::Result<VolumeState> {
                        let v = endpoint(en)?;
                        // SAFETY: valid interface on its own COM thread.
                        unsafe { Ok(VolumeState { level: v.GetMasterVolumeLevelScalar()?, muted: v.GetMute()?.as_bool() }) }
                    })
                    .await??;
                Ok(r)
            })
        }
        fn set_level(&self, level: f32) -> BoxFut<'_, anyhow::Result<()>> {
            Box::pin(async move {
                self.worker
                    .run(move |en| -> windows::core::Result<()> {
                        let v = endpoint(en)?;
                        // SAFETY: as above.
                        unsafe { v.SetMasterVolumeLevelScalar(level, std::ptr::null()) }
                    })
                    .await??;
                Ok(())
            })
        }
        fn toggle_mute(&self) -> BoxFut<'_, anyhow::Result<()>> {
            Box::pin(async move {
                self.worker
                    .run(|en| -> windows::core::Result<()> {
                        let v = endpoint(en)?;
                        // SAFETY: as above.
                        unsafe { v.SetMute(!v.GetMute()?.as_bool(), std::ptr::null()) }
                    })
                    .await??;
                Ok(())
            })
        }
    }
}
