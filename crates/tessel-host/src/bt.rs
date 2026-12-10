//! Bluetooth link, PC side: advertise an RFCOMM service and hand every connection to
//! [`tessel_link::serve`], which opens the tablet's streams to this PC's own plain and TLS ports.
//! Bluetooth is only a pipe here: pairing, TLS with the pinned key and token checks run above it,
//! the same as over `adb reverse`.
//!
//! The tablet must be paired with the PC in Windows Bluetooth settings first; the socket is bound
//! with encryption required. No adapter, or Bluetooth off: logged, the host runs as usual, and
//! the service is tried again every 30 s.
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::thread::JoinHandle;
use std::time::Duration;
use tessel_link::{Config, Targets};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use windows::core::{HSTRING, GUID};
use windows::Devices::Bluetooth::Rfcomm::{RfcommServiceId, RfcommServiceProvider};
use windows::Foundation::TypedEventHandler;
use windows::Networking::Sockets::{SocketProtectionLevel, StreamSocket, StreamSocketListener, StreamSocketListenerConnectionReceivedEventArgs};
use windows::Storage::Streams::{DataReader, DataWriter, InputStreamOptions, UnicodeEncoding};

/// The Tessel link's RFCOMM service id. The app connects to this UUID (`BtLink.kt`).
pub const SERVICE_UUID: u128 = 0x5e7d6c3a_1b2f_4c8e_9a41_7e55e1a7d001;
const SERVICE_NAME: &str = "Tessel";
const RETRY: Duration = Duration::from_secs(30);
const CHUNK: u32 = 16 * 1024;

/// Keeps the service advertised; dropping it stops advertising and closes the listener.
pub struct Bluetooth {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Drop for Bluetooth {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Start the Bluetooth link service on its own thread. Streams go to `targets` (this PC's
/// `127.0.0.1:<lan port>` and `127.0.0.1:<tls port>`); link tasks run on `rt`.
pub fn spawn(rt: tokio::runtime::Handle, targets: Targets) -> Bluetooth {
    let stop = Arc::new(AtomicBool::new(false));
    let s = stop.clone();
    let thread = std::thread::Builder::new()
        .name("tessel-bt".into())
        .spawn(move || run(rt, targets, s))
        .map_err(|e| tracing::warn!("bluetooth: no thread: {e}"))
        .ok();
    Bluetooth { stop, thread }
}

struct Service {
    provider: RfcommServiceProvider,
    _listener: StreamSocketListener,
    sockets: mpsc::Receiver<StreamSocket>,
}

impl Drop for Service {
    fn drop(&mut self) {
        let _ = self.provider.StopAdvertising();
    }
}

fn run(rt: tokio::runtime::Handle, targets: Targets, stop: Arc<AtomicBool>) {
    let mut warned = false;
    while !stop.load(Ordering::SeqCst) {
        match advertise() {
            Ok(svc) => {
                tracing::info!("bluetooth: link service up (pair the tablet with this PC in Bluetooth settings)");
                warned = false;
                while !stop.load(Ordering::SeqCst) {
                    match svc.sockets.recv_timeout(Duration::from_millis(500)) {
                        Ok(sock) => bridge(&rt, sock, targets),
                        Err(mpsc::RecvTimeoutError::Timeout) => {}
                        Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    }
                }
                drop(svc);
            }
            Err(e) => {
                if warned {
                    tracing::debug!("bluetooth: still unavailable: {e}");
                } else {
                    tracing::info!("bluetooth: link unavailable ({e}); trying again every {}s", RETRY.as_secs());
                    warned = true;
                }
                let until = std::time::Instant::now() + RETRY;
                while !stop.load(Ordering::SeqCst) && std::time::Instant::now() < until {
                    std::thread::sleep(Duration::from_millis(500));
                }
            }
        }
    }
}

fn advertise() -> windows::core::Result<Service> {
    let id = RfcommServiceId::FromUuid(GUID::from_u128(SERVICE_UUID))?;
    let provider = RfcommServiceProvider::CreateAsync(&id)?.join()?;
    let listener = StreamSocketListener::new()?;
    let (tx, rx) = mpsc::channel::<StreamSocket>();
    listener.ConnectionReceived(&TypedEventHandler::<StreamSocketListener, StreamSocketListenerConnectionReceivedEventArgs>::new(
        move |_, args| {
            if let Some(a) = args.as_ref() {
                let _ = tx.send(a.Socket()?);
            }
            Ok(())
        },
    ))?;
    listener
        .BindServiceNameWithProtectionLevelAsync(&id.AsString()?, SocketProtectionLevel::BluetoothEncryptionAllowNullAuthentication)?
        .join()?;
    // SDP service name (attribute 0x0100): text string, 8-bit length.
    let w = DataWriter::new()?;
    w.SetUnicodeEncoding(UnicodeEncoding::Utf8)?;
    w.WriteByte(0x25)?;
    w.WriteByte(SERVICE_NAME.len() as u8)?;
    w.WriteString(&HSTRING::from(SERVICE_NAME))?;
    provider.SdpRawAttributes()?.Insert(0x0100, &w.DetachBuffer()?)?;
    provider.StartAdvertising(&listener)?;
    Ok(Service { provider, _listener: listener, sockets: rx })
}

/// Pump one RFCOMM socket into the link engine. WinRT calls block, so each direction gets a
/// thread; the engine runs on tokio behind an in-memory pipe.
fn bridge(rt: &tokio::runtime::Handle, sock: StreamSocket, targets: Targets) {
    let peer = sock
        .Information()
        .and_then(|i| i.RemoteHostName())
        .and_then(|h| h.DisplayName())
        .map(|n| n.to_string_lossy())
        .unwrap_or_else(|_| "unknown device".into());
    tracing::info!("bluetooth: link from {peer}");

    let (ours, theirs) = tokio::io::duplex(256 * 1024);
    let (mut from_engine, mut to_engine) = tokio::io::split(ours);

    // Bluetooth → engine.
    let (in_tx, mut in_rx) = tokio::sync::mpsc::channel::<Vec<u8>>(32);
    let rd_sock = sock.clone();
    let _ = std::thread::Builder::new().name("tessel-bt-rx".into()).spawn(move || {
        let read = || -> windows::core::Result<()> {
            let reader = DataReader::CreateDataReader(&rd_sock.InputStream()?)?;
            reader.SetInputStreamOptions(InputStreamOptions::Partial)?;
            loop {
                let n = reader.LoadAsync(CHUNK)?.join()?;
                if n == 0 {
                    return Ok(());
                }
                let mut buf = vec![0u8; n as usize];
                reader.ReadBytes(&mut buf)?;
                if in_tx.blocking_send(buf).is_err() {
                    return Ok(());
                }
            }
        };
        if let Err(e) = read() {
            tracing::debug!("bluetooth: read ended: {e}");
        }
    });
    rt.spawn(async move {
        while let Some(b) = in_rx.recv().await {
            if to_engine.write_all(&b).await.is_err() {
                break;
            }
        }
        let _ = to_engine.shutdown().await;
    });

    // Engine → Bluetooth.
    let (out_tx, out_rx) = mpsc::channel::<Vec<u8>>();
    let wr_sock = sock;
    let _ = std::thread::Builder::new().name("tessel-bt-tx".into()).spawn(move || {
        let write = || -> windows::core::Result<()> {
            let writer = DataWriter::CreateDataWriter(&wr_sock.OutputStream()?)?;
            while let Ok(mut b) = out_rx.recv() {
                // Coalesce what is already queued into one store.
                while let Ok(more) = out_rx.try_recv() {
                    b.extend_from_slice(&more);
                    if b.len() >= 64 * 1024 {
                        break;
                    }
                }
                writer.WriteBytes(&b)?;
                writer.StoreAsync()?.join()?;
            }
            Ok(())
        };
        if let Err(e) = write() {
            tracing::debug!("bluetooth: write ended: {e}");
        }
        let _ = wr_sock.Close();
    });
    rt.spawn(async move {
        let mut buf = vec![0u8; CHUNK as usize];
        loop {
            match from_engine.read(&mut buf).await {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    if out_tx.send(buf[..n].to_vec()).is_err() {
                        break;
                    }
                }
            }
        }
        // Dropping out_tx ends the writer thread, which closes the socket (and so the reader).
    });

    rt.spawn(async move {
        match tessel_link::serve(theirs, Config::new(targets)).await {
            Ok(()) => tracing::info!("bluetooth: {peer} disconnected"),
            Err(e) => tracing::info!("bluetooth: link with {peer} closed: {e}"),
        }
    });
}
