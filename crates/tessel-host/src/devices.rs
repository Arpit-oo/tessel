use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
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

#[derive(Default, Serialize, Deserialize)]
struct File {
    #[serde(default, rename = "device")]
    devices: Vec<Record>,
}

/// Paired devices, persisted to `devices.toml` (token hashes only).
pub struct Devices {
    path: PathBuf,
    records: Mutex<Vec<Record>>,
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
        Ok(Self { path, records: Mutex::new(file.devices) })
    }

    fn save(&self, records: &[Record]) -> anyhow::Result<()> {
        let text = toml::to_string_pretty(&File { devices: records.to_vec() })?;
        let tmp = self.path.with_extension("toml.tmp");
        std::fs::write(&tmp, text)?;
        std::fs::rename(&tmp, &self.path)?;
        Ok(())
    }

    /// Register a new device and return `(id, token)`. The token is shown once; only its hash is stored.
    pub fn add(&self, name: &str) -> anyhow::Result<(DeviceId, String)> {
        let token = hex::encode(rand::random::<[u8; 32]>());
        let id = hex::encode(rand::random::<[u8; 8]>());
        let mut recs = self.records.lock().unwrap();
        recs.push(Record { id: id.clone(), name: name.to_string(), hash: hash_token(&token), last_seen: now_s() });
        self.save(&recs)?;
        Ok((DeviceId(id), token))
    }

    pub fn verify(&self, token: &str) -> Option<DeviceId> {
        let hash = hash_token(token);
        let mut recs = self.records.lock().unwrap();
        let now = now_s();
        let rec = recs.iter_mut().find(|r| r.hash == hash)?;
        let id = DeviceId(rec.id.clone());
        if now.saturating_sub(rec.last_seen) >= LAST_SEEN_WRITE_INTERVAL_S {
            rec.last_seen = now;
            if let Err(e) = self.save(&recs) {
                tracing::warn!("could not persist devices.toml: {e}");
            }
        }
        Some(id)
    }

    /// Forget a device (its token stops verifying). `false` if it was not registered.
    pub fn remove(&self, id: &DeviceId) -> anyhow::Result<bool> {
        let mut recs = self.records.lock().unwrap();
        let Some(i) = recs.iter().position(|r| r.id == id.0) else { return Ok(false) };
        let removed = recs.remove(i);
        if let Err(e) = self.save(&recs) {
            recs.insert(i, removed); // keep memory and disk in step
            return Err(e);
        }
        Ok(true)
    }

    pub fn name_of(&self, id: &DeviceId) -> Option<String> {
        self.records.lock().unwrap().iter().find(|r| r.id == id.0).map(|r| r.name.clone())
    }

    /// Names of all paired devices (duplicates possible if two pairings share a name).
    pub fn names(&self) -> Vec<String> {
        self.records.lock().unwrap().iter().map(|r| r.name.clone()).collect()
    }

    pub fn len(&self) -> usize {
        self.records.lock().unwrap().len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}
