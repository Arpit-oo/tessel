use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DeviceId(pub String);

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Record {
    id: String,
    name: String,
    /// Hex SHA-256 of the token.
    hash: String,
    /// Unix seconds.
    last_seen: u64,
}

pub use tessel_core::snapshot::Viewport;

#[derive(Default, Serialize, Deserialize)]
struct File {
    #[serde(default, rename = "device")]
    devices: Vec<Record>,
    /// Last screen size each device reported, by device name (so it survives re-pairing).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    viewports: BTreeMap<String, Viewport>,
}

struct State {
    records: Vec<Record>,
    viewports: BTreeMap<String, Viewport>,
}

/// Paired devices, persisted to `devices.toml` (token hashes only), and the screen size each
/// device name last reported (for the PC editor's preview).
pub struct Devices {
    path: PathBuf,
    state: Mutex<State>,
}

/// Persist `last_seen` at most this often per device.
const LAST_SEEN_WRITE_INTERVAL_S: u64 = 60;

fn now_s() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

pub fn hash_token(token: &str) -> String {
    hex::encode(Sha256::digest(token.as_bytes()))
}

impl Devices {
    pub fn load(config_dir: &Path) -> anyhow::Result<Self> {
        let path = config_dir.join("devices.toml");
        let file: File = if path.exists() {
            toml::from_str(&std::fs::read_to_string(&path)?)
                .map_err(|e| anyhow::anyhow!("{}: {e}", path.display()))?
        } else {
            File::default()
        };
        Ok(Self { path, state: Mutex::new(State { records: file.devices, viewports: file.viewports }) })
    }

    fn save(&self, st: &State) -> anyhow::Result<()> {
        let text = toml::to_string_pretty(&File { devices: st.records.clone(), viewports: st.viewports.clone() })?;
        let tmp = self.path.with_extension("toml.tmp");
        std::fs::write(&tmp, text)?;
        std::fs::rename(&tmp, &self.path)?;
        Ok(())
    }

    /// Register a new device and return `(id, token)`. The token is shown once; only its hash is stored.
    pub fn add(&self, name: &str) -> anyhow::Result<(DeviceId, String)> {
        let token = hex::encode(rand::random::<[u8; 32]>());
        let id = hex::encode(rand::random::<[u8; 8]>());
        let mut st = self.state.lock().unwrap();
        st.records.push(Record { id: id.clone(), name: name.to_string(), hash: hash_token(&token), last_seen: now_s() });
        if let Err(e) = self.save(&st) {
            st.records.pop();
            return Err(e);
        }
        Ok((DeviceId(id), token))
    }

    pub fn verify(&self, token: &str) -> Option<DeviceId> {
        let hash = hash_token(token);
        let mut st = self.state.lock().unwrap();
        let now = now_s();
        let rec = st.records.iter_mut().find(|r| r.hash == hash)?;
        let id = DeviceId(rec.id.clone());
        if now.saturating_sub(rec.last_seen) >= LAST_SEEN_WRITE_INTERVAL_S {
            rec.last_seen = now;
            if let Err(e) = self.save(&st) {
                tracing::warn!("could not persist devices.toml: {e}");
            }
        }
        Some(id)
    }

    /// Forget a device (its token stops verifying). `false` if it was not registered.
    pub fn remove(&self, id: &DeviceId) -> anyhow::Result<bool> {
        let mut st = self.state.lock().unwrap();
        let Some(i) = st.records.iter().position(|r| r.id == id.0) else { return Ok(false) };
        let removed = st.records.remove(i);
        if let Err(e) = self.save(&st) {
            st.records.insert(i, removed); // keep memory and disk in step
            return Err(e);
        }
        Ok(true)
    }

    pub fn name_of(&self, id: &DeviceId) -> Option<String> {
        self.state.lock().unwrap().records.iter().find(|r| r.id == id.0).map(|r| r.name.clone())
    }

    /// Names of all paired devices (duplicates possible if two pairings share a name).
    pub fn names(&self) -> Vec<String> {
        self.state.lock().unwrap().records.iter().map(|r| r.name.clone()).collect()
    }

    /// Store the screen size device `name` reports. `Ok(true)` if it changed (and was saved).
    pub fn set_viewport(&self, name: &str, vp: Viewport) -> anyhow::Result<bool> {
        let mut st = self.state.lock().unwrap();
        if st.viewports.get(name) == Some(&vp) {
            return Ok(false);
        }
        let old = st.viewports.insert(name.to_string(), vp);
        if let Err(e) = self.save(&st) {
            match old {
                Some(v) => st.viewports.insert(name.to_string(), v),
                None => st.viewports.remove(name),
            };
            return Err(e);
        }
        Ok(true)
    }

    /// The screen size device `name` last reported.
    pub fn viewport_of(&self, name: &str) -> Option<Viewport> {
        self.state.lock().unwrap().viewports.get(name).copied()
    }

    pub fn len(&self) -> usize {
        self.state.lock().unwrap().records.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}
