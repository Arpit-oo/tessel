use crate::devices::{DeviceId, Devices};
use crate::pairing::Pairing;
use arc_swap::ArcSwap;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tessel_core::Config;

/// Per-connected-device state. Task 4 fills this in (nav state, outbound channel, ...).
#[derive(Default)]
pub struct DeviceSession {}

pub struct AppState {
    pub config: ArcSwap<Config>,
    pub config_dir: PathBuf,
    pub devices: Devices,
    pub pairing: Pairing,
    /// Live sessions by device (placeholder until Task 4).
    pub sessions: Mutex<HashMap<DeviceId, DeviceSession>>,
    /// Directory served at `/` when it exists.
    pub client_dir: PathBuf,
}

impl AppState {
    pub fn new(config_dir: PathBuf, config: Config, client_dir: PathBuf) -> anyhow::Result<Arc<Self>> {
        let devices = Devices::load(&config_dir)?;
        Ok(Arc::new(Self {
            config: ArcSwap::from_pointee(config),
            config_dir,
            devices,
            pairing: Pairing::new(),
            sessions: Mutex::new(HashMap::new()),
            client_dir,
        }))
    }
}
