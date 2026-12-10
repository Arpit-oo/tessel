//! Frames: `type:u8 | stream:u32 BE | len:u16 BE | payload[len]`.
use std::io;
use tokio::io::{AsyncRead, AsyncReadExt};

pub const MAGIC: &[u8; 4] = b"TSLK";
pub const VERSION: u8 = 1;
/// Largest payload either side sends (and accepts).
pub const MAX_PAYLOAD: usize = 16 * 1024;
/// Bytes of DATA a side may send on one stream before the receiver credits them back.
pub const INITIAL_WINDOW: u32 = 256 * 1024;
pub const HEADER_LEN: usize = 7;

/// Stream targets carried by OPEN.
pub const TARGET_PLAIN: u8 = 0;
pub const TARGET_TLS: u8 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Kind {
    Hello = 0,
    Open = 1,
    Data = 2,
    Fin = 3,
    Rst = 4,
    Window = 5,
    Ping = 6,
    Pong = 7,
}

impl Kind {
    pub fn from_u8(b: u8) -> Option<Kind> {
        Some(match b {
            0 => Kind::Hello,
            1 => Kind::Open,
            2 => Kind::Data,
            3 => Kind::Fin,
            4 => Kind::Rst,
            5 => Kind::Window,
            6 => Kind::Ping,
            7 => Kind::Pong,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub kind: Kind,
    pub stream: u32,
    pub payload: Vec<u8>,
}

impl Frame {
    pub fn new(kind: Kind, stream: u32, payload: impl Into<Vec<u8>>) -> Frame {
        Frame { kind, stream, payload: payload.into() }
    }

    pub fn hello() -> Frame {
        let mut p = MAGIC.to_vec();
        p.push(VERSION);
        Frame::new(Kind::Hello, 0, p)
    }

    pub fn window(stream: u32, credit: u32) -> Frame {
        Frame::new(Kind::Window, stream, credit.to_be_bytes())
    }

    /// The payload as a `u32` (WINDOW).
    pub fn credit(&self) -> Option<u32> {
        let b: [u8; 4] = self.payload.as_slice().try_into().ok()?;
        Some(u32::from_be_bytes(b))
    }

    pub fn is_valid_hello(&self) -> bool {
        self.kind == Kind::Hello && self.stream == 0 && self.payload.len() == 5 && &self.payload[..4] == MAGIC && self.payload[4] == VERSION
    }

    pub fn encode(&self) -> Vec<u8> {
        debug_assert!(self.payload.len() <= MAX_PAYLOAD);
        let mut out = Vec::with_capacity(HEADER_LEN + self.payload.len());
        out.push(self.kind as u8);
        out.extend_from_slice(&self.stream.to_be_bytes());
        out.extend_from_slice(&(self.payload.len() as u16).to_be_bytes());
        out.extend_from_slice(&self.payload);
        out
    }
}

/// Next frame, or `None` on a clean end of stream between frames. Unknown types and oversized
/// payloads are errors (the link is then closed).
pub async fn read_frame<R: AsyncRead + Unpin>(r: &mut R) -> io::Result<Option<Frame>> {
    let mut head = [0u8; HEADER_LEN];
    let n = r.read(&mut head[..1]).await?;
    if n == 0 {
        return Ok(None);
    }
    r.read_exact(&mut head[1..]).await?;
    let kind = Kind::from_u8(head[0]).ok_or_else(|| bad(format!("unknown frame type {}", head[0])))?;
    let stream = u32::from_be_bytes([head[1], head[2], head[3], head[4]]);
    let len = u16::from_be_bytes([head[5], head[6]]) as usize;
    if len > MAX_PAYLOAD {
        return Err(bad(format!("frame of {len} bytes")));
    }
    let mut payload = vec![0u8; len];
    r.read_exact(&mut payload).await?;
    Ok(Some(Frame { kind, stream, payload }))
}

fn bad(msg: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn round_trip() {
        let f = Frame::new(Kind::Data, 0x01020304, b"hey".to_vec());
        let bytes = f.encode();
        assert_eq!(&bytes[..7], &[2, 1, 2, 3, 4, 0, 3]);
        let mut r = bytes.as_slice();
        assert_eq!(read_frame(&mut r).await.unwrap(), Some(f));
        assert_eq!(read_frame(&mut r).await.unwrap(), None);
    }

    #[tokio::test]
    async fn rejects_unknown_type_and_big_frames() {
        let mut r: &[u8] = &[9, 0, 0, 0, 0, 0, 0];
        assert!(read_frame(&mut r).await.is_err());
        let mut big = vec![2, 0, 0, 0, 1];
        big.extend_from_slice(&((MAX_PAYLOAD + 1) as u16).to_be_bytes());
        let mut r = big.as_slice();
        assert!(read_frame(&mut r).await.is_err());
    }

    #[tokio::test]
    async fn truncated_frame_is_an_error() {
        let mut r: &[u8] = &[2, 0, 0, 0, 1, 0, 5, b'a'];
        assert!(read_frame(&mut r).await.is_err());
    }

    #[test]
    fn hello_and_window() {
        assert!(Frame::hello().is_valid_hello());
        assert!(!Frame::new(Kind::Hello, 0, b"TSLK\x02".to_vec()).is_valid_hello());
        assert_eq!(Frame::window(3, 70000).credit(), Some(70000));
    }
}
