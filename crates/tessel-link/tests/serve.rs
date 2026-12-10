//! The PC side of the link against a minimal tablet-side client over an in-memory pipe.
use std::net::SocketAddr;
use std::time::Duration;
use tessel_link::frame::{read_frame, Frame, Kind, INITIAL_WINDOW, TARGET_PLAIN, TARGET_TLS};
use tessel_link::{serve, Config, Targets};
use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream, ReadHalf, WriteHalf};
use tokio::net::TcpListener;
use tokio::task::JoinHandle;
use tokio::time::timeout;

const T: Duration = Duration::from_secs(5);

struct Client {
    rd: ReadHalf<DuplexStream>,
    wr: WriteHalf<DuplexStream>,
    server: JoinHandle<std::io::Result<()>>,
}

impl Client {
    async fn send(&mut self, f: Frame) {
        self.wr.write_all(&f.encode()).await.unwrap();
    }
    async fn recv(&mut self) -> Option<Frame> {
        timeout(T, read_frame(&mut self.rd)).await.expect("frame in time").unwrap()
    }
    /// Next frame that isn't a WINDOW credit.
    async fn recv_skip_window(&mut self) -> Option<Frame> {
        loop {
            let f = self.recv().await?;
            if f.kind != Kind::Window {
                return Some(f);
            }
        }
    }
}

async fn start(cfg: Config) -> Client {
    let (a, b) = tokio::io::duplex(1 << 20);
    let server = tokio::spawn(serve(b, cfg));
    let (rd, wr) = tokio::io::split(a);
    let mut c = Client { rd, wr, server };
    c.send(Frame::hello()).await;
    let h = c.recv().await.expect("hello back");
    assert!(h.is_valid_hello());
    c
}

fn closed_port() -> SocketAddr {
    // Bind and drop: nothing listens there now.
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    l.local_addr().unwrap()
}

/// Reads until EOF, then answers `got:<bytes>` and closes.
async fn echo_after_eof() -> SocketAddr {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    tokio::spawn(async move {
        loop {
            let (mut s, _) = l.accept().await.unwrap();
            tokio::spawn(async move {
                let mut got = Vec::new();
                s.read_to_end(&mut got).await.unwrap();
                let mut reply = b"got:".to_vec();
                reply.extend_from_slice(&got);
                s.write_all(&reply).await.unwrap();
            });
        }
    });
    addr
}

fn targets(plain: SocketAddr, tls: SocketAddr) -> Config {
    Config::new(Targets { plain, tls })
}

#[tokio::test]
async fn pipes_a_stream_with_half_close() {
    let echo = echo_after_eof().await;
    let mut c = start(targets(echo, closed_port())).await;
    c.send(Frame::new(Kind::Open, 1, vec![TARGET_PLAIN])).await;
    c.send(Frame::new(Kind::Data, 1, b"hello".to_vec())).await;
    c.send(Frame::new(Kind::Fin, 1, vec![])).await;

    let mut got = Vec::new();
    let mut credited = 0;
    loop {
        let f = c.recv().await.expect("frame");
        assert_eq!(f.stream, 1);
        match f.kind {
            Kind::Window => credited += f.credit().unwrap(),
            Kind::Data => got.extend_from_slice(&f.payload),
            Kind::Fin => break,
            k => panic!("unexpected {k:?}"),
        }
    }
    assert_eq!(got, b"got:hello");
    assert_eq!(credited, 5, "the 5 bytes written were credited back");
}

#[tokio::test]
async fn tls_target_goes_to_the_tls_port() {
    let echo = echo_after_eof().await;
    let mut c = start(targets(closed_port(), echo)).await;
    c.send(Frame::new(Kind::Open, 7, vec![TARGET_TLS])).await;
    c.send(Frame::new(Kind::Fin, 7, vec![])).await;
    let f = c.recv_skip_window().await.unwrap();
    assert_eq!((f.kind, f.stream, f.payload.as_slice()), (Kind::Data, 7, &b"got:"[..]));
}

#[tokio::test]
async fn refused_connection_resets_the_stream_only() {
    let echo = echo_after_eof().await;
    let mut c = start(targets(closed_port(), echo)).await;
    c.send(Frame::new(Kind::Open, 1, vec![TARGET_PLAIN])).await;
    let f = c.recv().await.unwrap();
    assert_eq!((f.kind, f.stream), (Kind::Rst, 1));
    // The link is still fine.
    c.send(Frame::new(Kind::Open, 3, vec![TARGET_TLS])).await;
    c.send(Frame::new(Kind::Fin, 3, vec![])).await;
    let f = c.recv_skip_window().await.unwrap();
    assert_eq!((f.kind, f.stream), (Kind::Data, 3));
}

#[tokio::test]
async fn bad_open_is_reset() {
    let mut c = start(targets(closed_port(), closed_port())).await;
    c.send(Frame::new(Kind::Open, 0, vec![TARGET_PLAIN])).await; // stream 0 is the link's own
    assert_eq!(c.recv().await.unwrap().kind, Kind::Rst);
    c.send(Frame::new(Kind::Open, 5, vec![9])).await; // unknown target
    let f = c.recv().await.unwrap();
    assert_eq!((f.kind, f.stream), (Kind::Rst, 5));
}

#[tokio::test]
async fn ping_pong() {
    let mut c = start(targets(closed_port(), closed_port())).await;
    c.send(Frame::new(Kind::Ping, 0, b"12345678".to_vec())).await;
    let f = c.recv().await.unwrap();
    assert_eq!((f.kind, f.payload.as_slice()), (Kind::Pong, &b"12345678"[..]));
}

#[tokio::test]
async fn bad_hello_closes_the_link() {
    let (a, b) = tokio::io::duplex(4096);
    let server = tokio::spawn(serve(b, targets(closed_port(), closed_port())));
    let (_rd, mut wr) = tokio::io::split(a);
    wr.write_all(&Frame::new(Kind::Hello, 0, b"TSLK\x09".to_vec()).encode()).await.unwrap();
    assert!(timeout(T, server).await.unwrap().unwrap().is_err());
}

#[tokio::test]
async fn sends_no_more_than_the_window_until_credited() {
    // A local server that pushes 1 MiB as soon as a stream connects.
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    const TOTAL: usize = 1 << 20;
    tokio::spawn(async move {
        let (mut s, _) = l.accept().await.unwrap();
        s.write_all(&vec![7u8; TOTAL]).await.unwrap();
    });
    let mut c = start(targets(addr, closed_port())).await;
    c.send(Frame::new(Kind::Open, 1, vec![TARGET_PLAIN])).await;

    let mut got = 0usize;
    // Without credit the PC stops at the window.
    loop {
        match timeout(Duration::from_millis(400), read_frame(&mut c.rd)).await {
            Ok(Ok(Some(f))) if f.kind == Kind::Data => got += f.payload.len(),
            Ok(Ok(Some(f))) => panic!("unexpected {:?}", f.kind),
            Ok(other) => panic!("link ended: {other:?}"),
            Err(_) => break, // quiet: it is waiting for credit
        }
    }
    assert_eq!(got, INITIAL_WINDOW as usize);
    // Credit the rest; everything arrives, then FIN.
    c.send(Frame::window(1, (TOTAL - got) as u32)).await;
    loop {
        let f = c.recv().await.unwrap();
        match f.kind {
            Kind::Data => got += f.payload.len(),
            Kind::Fin => break,
            k => panic!("unexpected {k:?}"),
        }
    }
    assert_eq!(got, TOTAL);
}

#[tokio::test]
async fn peer_ignoring_the_window_closes_the_link() {
    // A local server that accepts and never reads.
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    tokio::spawn(async move {
        let (_s, _) = l.accept().await.unwrap();
        tokio::time::sleep(Duration::from_secs(30)).await;
    });
    let mut c = start(targets(addr, closed_port())).await;
    c.send(Frame::new(Kind::Open, 1, vec![TARGET_PLAIN])).await;
    // Send far past the window without waiting for credit.
    let chunk = vec![1u8; 16 * 1024];
    for _ in 0..(INITIAL_WINDOW as usize / chunk.len() + 64) {
        if c.wr.write_all(&Frame::new(Kind::Data, 1, chunk.clone()).encode()).await.is_err() {
            break;
        }
    }
    let r = timeout(T, &mut c.server).await.unwrap().unwrap();
    assert!(r.is_err());
}

#[tokio::test]
async fn many_streams_at_once() {
    let echo = echo_after_eof().await;
    let mut c = start(targets(echo, closed_port())).await;
    for id in 1..=20u32 {
        c.send(Frame::new(Kind::Open, id, vec![TARGET_PLAIN])).await;
        c.send(Frame::new(Kind::Data, id, format!("s{id}").into_bytes())).await;
        c.send(Frame::new(Kind::Fin, id, vec![])).await;
    }
    let mut replies = std::collections::HashMap::<u32, Vec<u8>>::new();
    let mut fins = 0;
    while fins < 20 {
        let f = c.recv().await.unwrap();
        match f.kind {
            Kind::Data => replies.entry(f.stream).or_default().extend_from_slice(&f.payload),
            Kind::Fin => fins += 1,
            Kind::Window => {}
            k => panic!("unexpected {k:?}"),
        }
    }
    for id in 1..=20u32 {
        assert_eq!(replies[&id], format!("got:s{id}").into_bytes());
    }
}

#[tokio::test]
async fn reset_from_the_tablet_closes_the_local_socket() {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    let (tx, rx) = tokio::sync::oneshot::channel();
    tokio::spawn(async move {
        let (mut s, _) = l.accept().await.unwrap();
        let mut b = [0u8; 16];
        let n = s.read(&mut b).await.unwrap_or(0);
        let _ = tx.send(n);
    });
    let mut c = start(targets(addr, closed_port())).await;
    c.send(Frame::new(Kind::Open, 1, vec![TARGET_PLAIN])).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    c.send(Frame::new(Kind::Rst, 1, vec![])).await;
    assert_eq!(timeout(T, rx).await.unwrap().unwrap(), 0, "local socket saw EOF");
}

#[tokio::test]
async fn quiet_link_is_dropped() {
    let mut cfg = targets(closed_port(), closed_port());
    cfg.idle_timeout = Duration::from_millis(200);
    let mut c = start(cfg).await;
    let r = timeout(T, &mut c.server).await.unwrap().unwrap();
    assert_eq!(r.unwrap_err().kind(), std::io::ErrorKind::TimedOut);
}

#[tokio::test]
async fn tablet_hanging_up_ends_serve_cleanly() {
    let c = start(targets(closed_port(), closed_port())).await;
    let Client { rd, wr, server } = c;
    drop(rd);
    drop(wr);
    assert!(timeout(T, server).await.unwrap().unwrap().is_ok());
}
