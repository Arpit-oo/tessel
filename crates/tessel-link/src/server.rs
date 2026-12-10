//! PC side of the link: answer HELLO, open each stream the tablet asks for to a local port, and
//! pipe bytes with per-stream flow control.
use crate::frame::{read_frame, Frame, Kind, INITIAL_WINDOW, MAX_PAYLOAD, TARGET_PLAIN, TARGET_TLS};
use std::collections::HashMap;
use std::io;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::{mpsc, Semaphore};
use tokio::task::JoinHandle;
use tokio::time::{sleep_until, timeout, Instant};

/// Where streams go on this PC.
#[derive(Debug, Clone, Copy)]
pub struct Targets {
    /// OPEN target 0: the plain listener (`127.0.0.1:7420`).
    pub plain: SocketAddr,
    /// OPEN target 1: the TLS listener (`127.0.0.1:7443`).
    pub tls: SocketAddr,
}

#[derive(Debug, Clone)]
pub struct Config {
    pub targets: Targets,
    /// Drop the link after this long without any frame (the tablet pings every 15 s).
    pub idle_timeout: Duration,
    /// How long the tablet has to send HELLO.
    pub hello_timeout: Duration,
    pub connect_timeout: Duration,
}

impl Config {
    pub fn new(targets: Targets) -> Config {
        Config { targets, idle_timeout: Duration::from_secs(45), hello_timeout: Duration::from_secs(10), connect_timeout: Duration::from_secs(5) }
    }
}

enum Inbound {
    Data(Vec<u8>),
    Fin,
}

struct StreamHandle {
    inbound: mpsc::UnboundedSender<Inbound>,
    /// DATA received from the tablet and not yet credited back (bounded by the window).
    unacked: Arc<AtomicUsize>,
    /// Credit for DATA this side may send to the tablet.
    credit: Arc<Semaphore>,
    task: JoinHandle<()>,
}

/// Serve one link until it closes, errs, or goes quiet. Every stream it opened is closed on return.
pub async fn serve<S>(link: S, cfg: Config) -> io::Result<()>
where
    S: AsyncRead + AsyncWrite + Send + 'static,
{
    let (mut rd, mut wr) = tokio::io::split(link);

    // HELLO first, both ways.
    match timeout(cfg.hello_timeout, read_frame(&mut rd)).await {
        Ok(Ok(Some(f))) if f.is_valid_hello() => {}
        Ok(Ok(Some(_))) => return Err(io::Error::new(io::ErrorKind::InvalidData, "bad hello (another protocol or version)")),
        Ok(Ok(None)) => return Ok(()),
        Ok(Err(e)) => return Err(e),
        Err(_) => return Err(io::Error::new(io::ErrorKind::TimedOut, "no hello")),
    }
    wr.write_all(&Frame::hello().encode()).await?;
    wr.flush().await?;

    // One writer owns the socket's write half.
    let (out_tx, mut out_rx) = mpsc::channel::<Vec<u8>>(256);
    let writer = tokio::spawn(async move {
        while let Some(bytes) = out_rx.recv().await {
            if wr.write_all(&bytes).await.is_err() {
                break;
            }
            // Batch what is already queued before flushing.
            let mut ok = true;
            while let Ok(more) = out_rx.try_recv() {
                if wr.write_all(&more).await.is_err() {
                    ok = false;
                    break;
                }
            }
            if !ok || wr.flush().await.is_err() {
                break;
            }
        }
        let _ = wr.shutdown().await;
    });

    // One reader turns the socket into frames (read_frame is not cancel-safe, so it gets its own task).
    let (frame_tx, mut frame_rx) = mpsc::channel::<io::Result<Frame>>(64);
    let reader = tokio::spawn(async move {
        loop {
            match read_frame(&mut rd).await {
                Ok(Some(f)) => {
                    if frame_tx.send(Ok(f)).await.is_err() {
                        return;
                    }
                }
                Ok(None) => return,
                Err(e) => {
                    let _ = frame_tx.send(Err(e)).await;
                    return;
                }
            }
        }
    });

    let (done_tx, mut done_rx) = mpsc::unbounded_channel::<u32>();
    let mut streams: HashMap<u32, StreamHandle> = HashMap::new();
    let mut deadline = Instant::now() + cfg.idle_timeout;

    let result: io::Result<()> = loop {
        tokio::select! {
            f = frame_rx.recv() => {
                let f = match f {
                    Some(Ok(f)) => f,
                    Some(Err(e)) => break Err(e),
                    None => break Ok(()),
                };
                deadline = Instant::now() + cfg.idle_timeout;
                if let Err(e) = on_frame(f, &cfg, &mut streams, &out_tx, &done_tx).await {
                    break Err(e);
                }
            }
            Some(id) = done_rx.recv() => {
                streams.remove(&id);
            }
            _ = sleep_until(deadline) => {
                break Err(io::Error::new(io::ErrorKind::TimedOut, "link went quiet"));
            }
        }
    };

    for (_, s) in streams.drain() {
        s.task.abort();
    }
    reader.abort();
    drop(out_tx);
    let _ = timeout(Duration::from_secs(1), writer).await;
    result
}

async fn on_frame(
    f: Frame,
    cfg: &Config,
    streams: &mut HashMap<u32, StreamHandle>,
    out: &mpsc::Sender<Vec<u8>>,
    done: &mpsc::UnboundedSender<u32>,
) -> io::Result<()> {
    let send = |frame: Frame| {
        let out = out.clone();
        async move { out.send(frame.encode()).await.map_err(|_| io::Error::new(io::ErrorKind::BrokenPipe, "link writer gone")) }
    };
    match f.kind {
        Kind::Ping => send(Frame::new(Kind::Pong, 0, f.payload)).await?,
        Kind::Pong => {}
        Kind::Hello => return Err(io::Error::new(io::ErrorKind::InvalidData, "second hello")),
        Kind::Open => {
            let target = match f.payload.first() {
                Some(&TARGET_PLAIN) => Some(cfg.targets.plain),
                Some(&TARGET_TLS) => Some(cfg.targets.tls),
                _ => None,
            };
            match target {
                Some(addr) if f.stream != 0 && !streams.contains_key(&f.stream) => {
                    let (in_tx, in_rx) = mpsc::unbounded_channel();
                    let unacked = Arc::new(AtomicUsize::new(0));
                    let credit = Arc::new(Semaphore::new(INITIAL_WINDOW as usize));
                    let task = tokio::spawn(run_stream(
                        f.stream,
                        addr,
                        cfg.connect_timeout,
                        in_rx,
                        unacked.clone(),
                        credit.clone(),
                        out.clone(),
                        done.clone(),
                    ));
                    streams.insert(f.stream, StreamHandle { inbound: in_tx, unacked, credit, task });
                }
                _ => send(Frame::new(Kind::Rst, f.stream, Vec::new())).await?,
            }
        }
        Kind::Data => {
            if let Some(s) = streams.get(&f.stream) {
                let now = s.unacked.fetch_add(f.payload.len(), Ordering::SeqCst) + f.payload.len();
                if now > INITIAL_WINDOW as usize {
                    return Err(io::Error::new(io::ErrorKind::InvalidData, "peer ignored the flow-control window"));
                }
                let _ = s.inbound.send(Inbound::Data(f.payload));
            }
            // DATA for a stream already gone (closed or reset meanwhile): drop it.
        }
        Kind::Fin => {
            if let Some(s) = streams.get(&f.stream) {
                let _ = s.inbound.send(Inbound::Fin);
            }
        }
        Kind::Rst => {
            if let Some(s) = streams.remove(&f.stream) {
                s.task.abort();
            }
        }
        Kind::Window => {
            let credit = f.credit().ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "bad window frame"))?;
            if let Some(s) = streams.get(&f.stream) {
                // Never let the credit pile past what a sane peer could grant.
                if s.credit.available_permits() + credit as usize <= Semaphore::MAX_PERMITS.min(64 * INITIAL_WINDOW as usize) {
                    s.credit.add_permits(credit as usize);
                }
            }
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn run_stream(
    id: u32,
    addr: SocketAddr,
    connect_timeout: Duration,
    mut inbound: mpsc::UnboundedReceiver<Inbound>,
    unacked: Arc<AtomicUsize>,
    credit: Arc<Semaphore>,
    out: mpsc::Sender<Vec<u8>>,
    done: mpsc::UnboundedSender<u32>,
) {
    let rst = |out: mpsc::Sender<Vec<u8>>| async move {
        let _ = out.send(Frame::new(Kind::Rst, id, Vec::new()).encode()).await;
    };
    let tcp = match timeout(connect_timeout, TcpStream::connect(addr)).await {
        Ok(Ok(t)) => t,
        Ok(Err(e)) => {
            tracing::debug!("bt link: stream {id} → {addr}: {e}");
            rst(out).await;
            let _ = done.send(id);
            return;
        }
        Err(_) => {
            tracing::debug!("bt link: stream {id} → {addr}: connect timed out");
            rst(out).await;
            let _ = done.send(id);
            return;
        }
    };
    let _ = tcp.set_nodelay(true);
    let (mut rd, mut wr) = tcp.into_split();

    let up = async {
        while let Some(m) = inbound.recv().await {
            match m {
                Inbound::Data(bytes) => {
                    wr.write_all(&bytes).await?;
                    unacked.fetch_sub(bytes.len(), Ordering::SeqCst);
                    out.send(Frame::window(id, bytes.len() as u32).encode())
                        .await
                        .map_err(|_| io::Error::new(io::ErrorKind::BrokenPipe, "link gone"))?;
                }
                Inbound::Fin => {
                    wr.shutdown().await?;
                    return Ok(());
                }
            }
        }
        Err(io::Error::new(io::ErrorKind::BrokenPipe, "link gone"))
    };

    let down = async {
        let mut buf = vec![0u8; MAX_PAYLOAD];
        loop {
            // Wait for at least one byte of credit, then take as much as is there (only this task
            // takes permits, so what we see stays ours).
            // With no credit left, still notice the local end closing (peek reads nothing).
            let mut one = [0u8; 1];
            let eof = tokio::select! {
                p = credit.acquire() => {
                    p.map_err(|_| io::Error::other("closed"))?.forget();
                    false
                }
                r = rd.peek(&mut one) => {
                    if r? == 0 {
                        true
                    } else {
                        credit.acquire().await.map_err(|_| io::Error::other("closed"))?.forget();
                        false
                    }
                }
            };
            if eof {
                out.send(Frame::new(Kind::Fin, id, Vec::new()).encode())
                    .await
                    .map_err(|_| io::Error::new(io::ErrorKind::BrokenPipe, "link gone"))?;
                return Ok::<(), io::Error>(());
            }
            let extra = credit.available_permits().min(MAX_PAYLOAD - 1);
            if extra > 0 {
                if let Ok(p) = credit.try_acquire_many(extra as u32) {
                    p.forget();
                }
            }
            let avail = 1 + extra;
            let n = rd.read(&mut buf[..avail]).await?;
            if n < avail {
                credit.add_permits(avail - n);
            }
            if n == 0 {
                out.send(Frame::new(Kind::Fin, id, Vec::new()).encode())
                    .await
                    .map_err(|_| io::Error::new(io::ErrorKind::BrokenPipe, "link gone"))?;
                return Ok::<(), io::Error>(());
            }
            out.send(Frame::new(Kind::Data, id, buf[..n].to_vec()).encode())
                .await
                .map_err(|_| io::Error::new(io::ErrorKind::BrokenPipe, "link gone"))?;
        }
    };

    if let Err(e) = tokio::try_join!(up, down) {
        tracing::debug!("bt link: stream {id}: {e}");
        rst(out.clone()).await;
    }
    let _ = done.send(id);
}
