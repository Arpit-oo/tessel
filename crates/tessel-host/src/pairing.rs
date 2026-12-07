use rand::Rng;
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub const CODE_TTL: Duration = Duration::from_secs(5 * 60);
pub const LOCKOUT: Duration = Duration::from_secs(60);
pub const MAX_WRONG: u32 = 5;

#[derive(Debug, PartialEq, Eq)]
pub enum PairError {
    /// Wrong or expired code.
    Wrong,
    /// Locked out; even the right code is refused.
    Locked,
}

struct Inner {
    code: Option<(String, Instant)>,
    wrong: u32,
    locked_until: Option<Instant>,
}

/// Single-use 6-digit pair code with expiry and brute-force lockout.
pub struct Pairing {
    inner: Mutex<Inner>,
}

fn new_code() -> String {
    format!("{:06}", rand::rng().random_range(0..1_000_000u32))
}

impl Inner {
    fn fresh_code(&mut self, now: Instant) -> String {
        match &self.code {
            Some((c, exp)) if now < *exp => c.clone(),
            _ => {
                let c = new_code();
                self.code = Some((c.clone(), now + CODE_TTL));
                c
            }
        }
    }
}

impl Pairing {
    pub fn new() -> Self {
        Self { inner: Mutex::new(Inner { code: None, wrong: 0, locked_until: None }) }
    }

    /// The current code, generating a fresh one if none is valid. Returns `(code, seconds left)`.
    pub fn current(&self) -> (String, u64) {
        let mut g = self.inner.lock().unwrap();
        let now = Instant::now();
        let code = g.fresh_code(now);
        let left = g.code.as_ref().map_or(0, |(_, exp)| exp.saturating_duration_since(now).as_secs());
        (code, left)
    }

    /// Check a submitted code. On success the code is consumed and replaced.
    pub fn try_pair(&self, submitted: &str) -> Result<(), PairError> {
        let mut g = self.inner.lock().unwrap();
        let now = Instant::now();
        if let Some(until) = g.locked_until {
            if now < until {
                return Err(PairError::Locked);
            }
            g.locked_until = None;
            g.wrong = 0;
        }
        let valid = matches!(&g.code, Some((c, exp)) if now < *exp && c == submitted);
        if valid {
            g.wrong = 0;
            g.code = None;
            g.fresh_code(now);
            Ok(())
        } else {
            g.wrong += 1;
            if g.wrong >= MAX_WRONG {
                g.locked_until = Some(now + LOCKOUT);
            }
            Err(PairError::Wrong)
        }
    }
}

impl Default for Pairing {
    fn default() -> Self {
        Self::new()
    }
}
