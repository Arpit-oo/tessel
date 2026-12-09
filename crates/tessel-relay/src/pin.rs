//! The pin: SHA-256 of the host certificate's SubjectPublicKeyInfo, and a TLS client that accepts
//! a server only when its key matches it. Host name and validity dates are ignored (the host's
//! certificate is self-signed and the PC's address changes); the key is the identity.
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use base64::Engine;
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::WebPkiSupportedAlgorithms;
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{CertificateError, DigitallySignedStruct, SignatureScheme};
use sha2::{Digest, Sha256};
use std::fmt;
use std::io;
use std::sync::Arc;
use std::time::Duration;
use tokio::net::TcpStream;
use tokio_rustls::client::TlsStream;
use tokio_rustls::TlsConnector;

/// SHA-256 of a SubjectPublicKeyInfo (DER).
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Fingerprint(pub [u8; 32]);

impl Fingerprint {
    /// Of a DER SubjectPublicKeyInfo.
    pub fn of_spki(spki_der: &[u8]) -> Self {
        Self(Sha256::digest(spki_der).into())
    }

    /// Of the public key in a DER X.509 certificate; `None` if it does not parse.
    pub fn of_cert(cert_der: &[u8]) -> Option<Self> {
        spki_of_cert(cert_der).map(Self::of_spki)
    }

    /// The pair-payload form: base64url, no padding (43 chars).
    pub fn to_b64url(&self) -> String {
        URL_SAFE_NO_PAD.encode(self.0)
    }

    pub fn from_b64url(s: &str) -> Option<Self> {
        let v = URL_SAFE_NO_PAD.decode(s.trim()).ok()?;
        Some(Self(v.try_into().ok()?))
    }

    /// OkHttp `CertificatePinner` form: `sha256/` + standard (padded) base64.
    pub fn to_okhttp(&self) -> String {
        format!("sha256/{}", STANDARD.encode(self.0))
    }

    /// Constant-time comparison.
    pub fn matches(&self, other: &Fingerprint) -> bool {
        self.0.iter().zip(other.0.iter()).fold(0u8, |acc, (a, b)| acc | (a ^ b)) == 0
    }
}

impl fmt::Debug for Fingerprint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Fingerprint({})", self.to_b64url())
    }
}

/// One DER TLV: `(tag, content, whole TLV, rest)`.
fn tlv(input: &[u8]) -> Option<(u8, &[u8], &[u8], &[u8])> {
    let (&tag, rest) = input.split_first()?;
    let (&first, rest) = rest.split_first()?;
    let (len, rest) = if first < 0x80 {
        (first as usize, rest)
    } else {
        let n = (first & 0x7f) as usize;
        if n == 0 || n > 4 || rest.len() < n {
            return None;
        }
        let len = rest[..n].iter().fold(0usize, |acc, b| (acc << 8) | *b as usize);
        (len, &rest[n..])
    };
    if rest.len() < len {
        return None;
    }
    let header = input.len() - rest.len();
    Some((tag, &rest[..len], &input[..header + len], &rest[len..]))
}

/// The DER SubjectPublicKeyInfo (with its SEQUENCE header) of a DER X.509 certificate.
///
/// `Certificate ::= SEQUENCE { tbsCertificate SEQUENCE { [0] version OPTIONAL, serialNumber,
/// signature, issuer, validity, subject, subjectPublicKeyInfo, ... }, ... }`
pub fn spki_of_cert(cert_der: &[u8]) -> Option<&[u8]> {
    const SEQ: u8 = 0x30;
    let (tag, cert, _, _) = tlv(cert_der)?;
    if tag != SEQ {
        return None;
    }
    let (tag, tbs, _, _) = tlv(cert)?;
    if tag != SEQ {
        return None;
    }
    let mut rest = tbs;
    let (tag, _, _, r) = tlv(rest)?;
    if tag == 0xa0 {
        rest = r; // explicit version
    }
    // serialNumber INTEGER, then signature, issuer, validity, subject (all SEQUENCEs).
    let (tag, _, _, r) = tlv(rest)?;
    if tag != 0x02 {
        return None;
    }
    rest = r;
    for _ in 0..4 {
        let (tag, _, _, r) = tlv(rest)?;
        if tag != SEQ {
            return None;
        }
        rest = r;
    }
    let (tag, _, whole, _) = tlv(rest)?;
    (tag == SEQ).then_some(whole)
}

/// Accepts exactly one server key. The handshake signature is still verified with that key, so a
/// server that only replays the certificate (without its private key) is refused.
#[derive(Debug)]
struct PinnedVerifier {
    pin: Fingerprint,
    algs: WebPkiSupportedAlgorithms,
}

impl ServerCertVerifier for PinnedVerifier {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        match Fingerprint::of_cert(end_entity) {
            Some(fp) if fp.matches(&self.pin) => Ok(ServerCertVerified::assertion()),
            Some(_) => Err(rustls::Error::InvalidCertificate(CertificateError::ApplicationVerificationFailure)),
            None => Err(rustls::Error::InvalidCertificate(CertificateError::BadEncoding)),
        }
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(message, cert, dss, &self.algs)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(message, cert, dss, &self.algs)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.algs.supported_schemes()
    }
}

/// A TLS connector that trusts only `pin` (ring provider, explicit: never the process default).
pub fn connector(pin: Fingerprint) -> TlsConnector {
    // ring, deprecated in rustls only for lacking post-quantum key exchange; aws-lc-rs would need
    // cmake + nasm in the Android cross build. The pin, not the key exchange, is the trust anchor.
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let algs = provider.signature_verification_algorithms;
    let cfg = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .expect("ring supports the default TLS versions")
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(PinnedVerifier { pin, algs }))
        .with_no_client_auth();
    TlsConnector::from(Arc::new(cfg))
}

/// Why a pinned connect failed.
#[derive(Debug)]
pub enum ConnectError {
    /// Nothing answered in time, or the connection broke (address gone, port closed).
    Unreachable(io::Error),
    /// Something answered TLS with a different key. Never trusted.
    WrongKey,
}

impl fmt::Display for ConnectError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ConnectError::Unreachable(e) => write!(f, "unreachable: {e}"),
            ConnectError::WrongKey => f.write_str("server key does not match the pin"),
        }
    }
}

impl std::error::Error for ConnectError {}

fn is_cert_error(e: &io::Error) -> bool {
    e.get_ref()
        .and_then(|inner| inner.downcast_ref::<rustls::Error>())
        .is_some_and(|r| matches!(r, rustls::Error::InvalidCertificate(_)))
}

/// TCP connect + TLS handshake to `host:port` with the pinned `tls`, each step within `timeout`.
pub async fn connect_pinned(
    tls: &TlsConnector,
    host: &str,
    port: u16,
    timeout: Duration,
) -> Result<TlsStream<TcpStream>, ConnectError> {
    let timed_out = || ConnectError::Unreachable(io::Error::new(io::ErrorKind::TimedOut, "timed out"));
    let tcp = tokio::time::timeout(timeout, TcpStream::connect((host, port)))
        .await
        .map_err(|_| timed_out())?
        .map_err(ConnectError::Unreachable)?;
    let _ = tcp.set_nodelay(true);
    // The verifier ignores the name; an IP address also keeps SNI out of the ClientHello.
    let name = match host.parse::<std::net::IpAddr>() {
        Ok(ip) => ServerName::IpAddress(ip.into()),
        Err(_) => ServerName::try_from(host.to_string())
            .map_err(|e| ConnectError::Unreachable(io::Error::new(io::ErrorKind::InvalidInput, e)))?,
    };
    match tokio::time::timeout(timeout, tls.connect(name, tcp)).await {
        Err(_) => Err(timed_out()),
        Ok(Err(e)) if is_cert_error(&e) => Err(ConnectError::WrongKey),
        Ok(Err(e)) => Err(ConnectError::Unreachable(e)),
        Ok(Ok(s)) => Ok(s),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn b64url_round_trip_and_okhttp_form() {
        let fp = Fingerprint([0xfb; 32]);
        let s = fp.to_b64url();
        assert_eq!(s.len(), 43);
        assert!(!s.contains('+') && !s.contains('/') && !s.contains('='));
        assert_eq!(Fingerprint::from_b64url(&s), Some(fp));
        assert!(fp.to_okhttp().starts_with("sha256/") && fp.to_okhttp().ends_with('='));
        assert!(fp.to_okhttp().contains('+') || fp.to_okhttp().contains('/'));
        assert_eq!(Fingerprint::from_b64url("short"), None);
        assert_eq!(Fingerprint::from_b64url(&STANDARD.encode([1u8; 32])), None, "padded std base64 is not the pair form");
    }

    #[test]
    fn spki_matches_rcgen_public_key() {
        let key = rcgen::KeyPair::generate().unwrap();
        let cert = rcgen::CertificateParams::new(vec!["tessel".into()]).unwrap().self_signed(&key).unwrap();
        let spki = spki_of_cert(cert.der()).expect("parses");
        assert_eq!(spki, key.public_key_der().as_slice());
        assert!(Fingerprint::of_cert(cert.der()).unwrap().matches(&Fingerprint::of_spki(&key.public_key_der())));
    }

    #[test]
    fn garbage_is_not_a_cert() {
        assert!(spki_of_cert(&[]).is_none());
        assert!(spki_of_cert(&[0x30, 0x82, 0xff]).is_none());
        assert!(spki_of_cert(&[0x30, 0x03, 0x02, 0x01, 0x01]).is_none());
    }
}
