//! The host's TLS identity for the Android app (M2c): a self-signed certificate made on first run
//! and kept in the config dir, its key fingerprint (what the app pins, from the pair QR), and a
//! stable instance id (what the app looks for in mDNS when the PC's address changes).
//!
//! Browsers keep using plain HTTP on the LAN port; the TLS port serves the same router.
use std::io::Write;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tessel_relay::Fingerprint;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;
use tokio_rustls::rustls;
use tokio_rustls::server::TlsStream;

pub const DEFAULT_TLS_PORT: u16 = 7443;
pub const CERT_FILE: &str = "tls-cert.der";
pub const KEY_FILE: &str = "tls-key.der";
pub const ID_FILE: &str = "host-id";

/// A handshake that has not finished in this long is dropped.
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);
/// At most this many handshakes in flight; further connections are closed at once (a LAN peer
/// opening thousands of idle connections can't pile up tasks).
const MAX_HANDSHAKES: usize = 64;

/// The certificate, its key and the instance id.
pub struct Identity {
    pub cert_der: Vec<u8>,
    /// PKCS#8.
    pub key_der: Vec<u8>,
    pub fp: Fingerprint,
    pub id: String,
}

/// What pairing and mDNS tell the app about the TLS listener.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Secure {
    /// [`Fingerprint::to_b64url`] of the certificate's key.
    pub fp: String,
    pub id: String,
    pub tls_port: u16,
}

impl Identity {
    pub fn secure(&self, tls_port: u16) -> Secure {
        Secure { fp: self.fp.to_b64url(), id: self.id.clone(), tls_port }
    }
}

/// Load the identity from `dir`, or create (and save) it. A damaged certificate or key is
/// replaced, which changes the fingerprint (paired apps must pair again); the id is kept.
pub fn load_or_create(dir: &Path) -> anyhow::Result<Identity> {
    let id = load_or_create_id(dir)?;
    match load(dir) {
        Ok(Some((cert_der, key_der, fp))) => return Ok(Identity { cert_der, key_der, fp, id }),
        Ok(None) => {}
        Err(e) => tracing::warn!("TLS certificate in {} is unusable ({e:#}); making a new one", dir.display()),
    }
    let key = rcgen::KeyPair::generate()?;
    let mut params = rcgen::CertificateParams::new(vec!["tessel.local".to_string()])?;
    params.distinguished_name = rcgen::DistinguishedName::new();
    params.distinguished_name.push(rcgen::DnType::CommonName, format!("Tessel host {id}"));
    // The app pins the key and ignores dates; a far expiry keeps other TLS stacks quiet too.
    params.not_before = rcgen::date_time_ymd(2024, 1, 1);
    params.not_after = rcgen::date_time_ymd(2099, 12, 31);
    let cert = params.self_signed(&key)?;
    let cert_der = cert.der().to_vec();
    let key_der = key.serialize_der();
    let fp = Fingerprint::of_cert(&cert_der).ok_or_else(|| anyhow::anyhow!("generated certificate does not parse"))?;
    write_private(&dir.join(KEY_FILE), &key_der)?;
    write_private(&dir.join(CERT_FILE), &cert_der)?;
    tracing::info!("made a new TLS certificate in {}", dir.display());
    Ok(Identity { cert_der, key_der, fp, id })
}

/// `Ok(None)`: no files yet.
fn load(dir: &Path) -> anyhow::Result<Option<(Vec<u8>, Vec<u8>, Fingerprint)>> {
    let (cert_p, key_p) = (dir.join(CERT_FILE), dir.join(KEY_FILE));
    if !cert_p.exists() && !key_p.exists() {
        return Ok(None);
    }
    let cert_der = std::fs::read(&cert_p)?;
    let key_der = std::fs::read(&key_p)?;
    let spki = tessel_relay::spki_of_cert(&cert_der).ok_or_else(|| anyhow::anyhow!("certificate does not parse"))?;
    let key = rcgen::KeyPair::try_from(key_der.as_slice()).map_err(|e| anyhow::anyhow!("key: {e}"))?;
    anyhow::ensure!(key.public_key_der() == spki, "key does not belong to the certificate");
    let fp = Fingerprint::of_spki(spki);
    Ok(Some((cert_der, key_der, fp)))
}

fn load_or_create_id(dir: &Path) -> anyhow::Result<String> {
    let p = dir.join(ID_FILE);
    if let Ok(s) = std::fs::read_to_string(&p) {
        let s = s.trim();
        if valid_id(s) {
            return Ok(s.to_string());
        }
    }
    use base64::Engine;
    let bytes: [u8; 16] = rand::random();
    let id = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes);
    write_private(&p, id.as_bytes())?;
    Ok(id)
}

fn valid_id(s: &str) -> bool {
    (8..=64).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// Write via a temp file + rename, readable by the current user only. The temp file is created
/// empty and restricted *before* the secret is written into it, so the bytes never sit in a
/// file with the folder's inherited ACL.
fn write_private(path: &Path, data: &[u8]) -> anyhow::Result<()> {
    let tmp: PathBuf = path.with_extension("tmp");
    let _ = std::fs::remove_file(&tmp); // a stale temp file may carry a looser ACL
    drop(std::fs::OpenOptions::new().write(true).create_new(true).open(&tmp)?);
    if let Err(e) = restrict_to_current_user(&tmp) {
        // %APPDATA% is already private to the user by default; this only tightens it further.
        // (Some file systems, e.g. exFAT, have no ACLs at all.)
        tracing::warn!("could not restrict {}: {e}", tmp.display());
    }
    {
        let mut f = std::fs::OpenOptions::new().write(true).truncate(true).open(&tmp)?;
        f.write_all(data)?;
        f.sync_all()?;
    }
    std::fs::rename(&tmp, path)?;
    Ok(())
}

/// Replace the file's DACL with a protected one granting only the current user (no inherited
/// Administrators / SYSTEM entries).
#[cfg(windows)]
fn restrict_to_current_user(path: &Path) -> anyhow::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows::core::{PCWSTR, PWSTR};
    use windows::Win32::Foundation::{CloseHandle, LocalFree, GENERIC_ALL, HANDLE, HLOCAL};
    use windows::Win32::Security::Authorization::{
        SetEntriesInAclW, SetNamedSecurityInfoW, EXPLICIT_ACCESS_W, NO_MULTIPLE_TRUSTEE, SET_ACCESS, SE_FILE_OBJECT,
        TRUSTEE_IS_SID, TRUSTEE_IS_USER, TRUSTEE_W,
    };
    use windows::Win32::Security::{
        GetTokenInformation, TokenUser, ACL, DACL_SECURITY_INFORMATION, NO_INHERITANCE,
        PROTECTED_DACL_SECURITY_INFORMATION, TOKEN_QUERY, TOKEN_USER,
    };
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token)?;
        let mut len = 0u32;
        let _ = GetTokenInformation(token, TokenUser, None, 0, &mut len);
        let mut buf = vec![0u64; (len as usize).div_ceil(8).max(1)];
        let got = GetTokenInformation(token, TokenUser, Some(buf.as_mut_ptr().cast()), len, &mut len);
        let _ = CloseHandle(token);
        got?;
        let user = &*(buf.as_ptr() as *const TOKEN_USER);
        let ea = EXPLICIT_ACCESS_W {
            grfAccessPermissions: GENERIC_ALL.0,
            grfAccessMode: SET_ACCESS,
            grfInheritance: NO_INHERITANCE,
            Trustee: TRUSTEE_W {
                pMultipleTrustee: std::ptr::null_mut(),
                MultipleTrusteeOperation: NO_MULTIPLE_TRUSTEE,
                TrusteeForm: TRUSTEE_IS_SID,
                TrusteeType: TRUSTEE_IS_USER,
                ptstrName: PWSTR(user.User.Sid.0.cast()),
            },
        };
        let mut acl: *mut ACL = std::ptr::null_mut();
        let r = SetEntriesInAclW(Some(&[ea]), None, &mut acl);
        anyhow::ensure!(r.is_ok(), "SetEntriesInAcl: {r:?}");
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        let r = SetNamedSecurityInfoW(
            PCWSTR(wide.as_ptr()),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
            None,
            None,
            Some(acl),
            None,
        );
        let _ = LocalFree(Some(HLOCAL(acl.cast())));
        anyhow::ensure!(r.is_ok(), "SetNamedSecurityInfo: {r:?}");
    }
    Ok(())
}

#[cfg(not(windows))]
fn restrict_to_current_user(path: &Path) -> anyhow::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    Ok(())
}

/// rustls server config for `id` (ring provider, explicitly: never the process default).
pub fn server_config(id: &Identity) -> anyhow::Result<Arc<rustls::ServerConfig>> {
    // ring: deprecated in rustls only for lacking post-quantum key exchange (see tessel-relay).
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let cfg = rustls::ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()?
        .with_no_client_auth()
        .with_single_cert(
            vec![rustls::pki_types::CertificateDer::from(id.cert_der.clone())],
            rustls::pki_types::PrivateKeyDer::Pkcs8(id.key_der.clone().into()),
        )?;
    Ok(Arc::new(cfg))
}

/// An axum listener yielding finished TLS connections. Handshakes run on their own tasks, so a
/// slow or silent client never holds up the others.
pub struct TlsListener {
    rx: mpsc::Receiver<(TlsStream<TcpStream>, SocketAddr)>,
    local: SocketAddr,
}

impl TlsListener {
    pub fn new(tcp: TcpListener, cfg: Arc<rustls::ServerConfig>) -> std::io::Result<Self> {
        let local = tcp.local_addr()?;
        let (tx, rx) = mpsc::channel(32);
        let acceptor = tokio_rustls::TlsAcceptor::from(cfg);
        let slots = Arc::new(tokio::sync::Semaphore::new(MAX_HANDSHAKES));
        tokio::spawn(async move {
            loop {
                let accepted = tokio::select! {
                    a = tcp.accept() => a,
                    _ = tx.closed() => return,
                };
                let (stream, peer) = match accepted {
                    Ok(x) => x,
                    Err(e) => {
                        tracing::debug!("TLS accept failed: {e}");
                        tokio::time::sleep(Duration::from_millis(50)).await;
                        continue;
                    }
                };
                let Ok(slot) = slots.clone().try_acquire_owned() else {
                    tracing::debug!("TLS: too many handshakes in flight; dropping {peer}");
                    continue;
                };
                let (acceptor, tx) = (acceptor.clone(), tx.clone());
                tokio::spawn(async move {
                    let _slot = slot;
                    match tokio::time::timeout(HANDSHAKE_TIMEOUT, acceptor.accept(stream)).await {
                        Ok(Ok(tls)) => {
                            let _ = tx.send((tls, peer)).await;
                        }
                        Ok(Err(e)) => tracing::debug!("TLS handshake from {peer} failed: {e}"),
                        Err(_) => tracing::debug!("TLS handshake from {peer} timed out"),
                    }
                });
            }
        });
        Ok(Self { rx, local })
    }
}

impl axum::serve::Listener for TlsListener {
    type Io = TlsStream<TcpStream>;
    type Addr = SocketAddr;

    async fn accept(&mut self) -> (Self::Io, Self::Addr) {
        match self.rx.recv().await {
            Some(x) => x,
            None => std::future::pending().await,
        }
    }

    fn local_addr(&self) -> std::io::Result<Self::Addr> {
        Ok(self.local)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn created_once_then_reused() {
        let dir = tempfile::tempdir().unwrap();
        let a = load_or_create(dir.path()).unwrap();
        for f in [CERT_FILE, KEY_FILE, ID_FILE] {
            assert!(dir.path().join(f).exists(), "{f} not written");
        }
        let b = load_or_create(dir.path()).unwrap();
        assert_eq!(a.fp, b.fp);
        assert_eq!(a.id, b.id);
        assert_eq!(a.cert_der, b.cert_der);
        assert!(valid_id(&a.id));
        assert_eq!(Fingerprint::of_cert(&a.cert_der), Some(a.fp));
        // Another config dir is another host.
        let other = tempfile::tempdir().unwrap();
        let c = load_or_create(other.path()).unwrap();
        assert_ne!(a.fp, c.fp);
        assert_ne!(a.id, c.id);
    }

    #[test]
    fn damaged_key_is_replaced_and_id_kept() {
        let dir = tempfile::tempdir().unwrap();
        let a = load_or_create(dir.path()).unwrap();
        std::fs::write(dir.path().join(KEY_FILE), b"not a key").unwrap();
        let b = load_or_create(dir.path()).unwrap();
        assert_ne!(a.fp, b.fp);
        assert_eq!(a.id, b.id);
        // And the replacement sticks.
        assert_eq!(load_or_create(dir.path()).unwrap().fp, b.fp);
    }

    #[test]
    fn key_of_another_cert_is_refused() {
        let (d1, d2) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        load_or_create(d1.path()).unwrap();
        load_or_create(d2.path()).unwrap();
        std::fs::copy(d2.path().join(KEY_FILE), d1.path().join(KEY_FILE)).unwrap();
        assert!(load(d1.path()).is_err());
    }

    #[test]
    fn server_config_builds() {
        let dir = tempfile::tempdir().unwrap();
        server_config(&load_or_create(dir.path()).unwrap()).unwrap();
    }
}
