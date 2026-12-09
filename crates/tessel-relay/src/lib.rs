//! Tessel app ↔ host transport security (M2c).
//!
//! - [`pin`]: the host key fingerprint (SHA-256 of the certificate's SubjectPublicKeyInfo) and a
//!   TLS client that trusts only that key.
//! - [`relay`]: a loopback HTTP/WebSocket relay that pipes the app's plain connections to the host
//!   over pinned TLS, and re-finds the host by mDNS when its address changes.
//! - [`discover`]: the mDNS browse, behind a trait for tests.
pub mod discover;
pub mod pin;
pub mod relay;

pub use discover::{Candidate, Discover, MdnsDiscover};
pub use pin::{connect_pinned, connector, spki_of_cert, ConnectError, Fingerprint};
pub use relay::{Moved, Relay, RelayConfig};
