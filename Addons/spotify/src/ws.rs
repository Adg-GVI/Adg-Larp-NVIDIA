//! A WebSocket client for Soloist on this machine: text frames both ways (RFC 6455), no TLS (the
//! server listens on the loopback address only).

use std::io::{ErrorKind, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

use anyhow::{Context, Result, bail};

/// A message longer than this is not one of Soloist's.
const MOST: usize = 4 << 20;

pub struct Ws {
    stream: TcpStream,
    /// Bytes read and not yet taken apart.
    got: Vec<u8>,
    /// The message whose last frame has not come.
    message: Vec<u8>,
    mask: u32,
}

impl Ws {
    /// Connects to `at`; [`Ws::next`] then waits `wait` at the longest.
    pub fn connect(at: SocketAddr, wait: Duration) -> Result<Ws> {
        let mut stream = TcpStream::connect_timeout(&at, Duration::from_secs(2)).context("connecting")?;
        stream.set_read_timeout(Some(Duration::from_secs(2)))?;
        stream.set_write_timeout(Some(Duration::from_secs(2)))?;
        stream.set_nodelay(true)?;
        // The key is for proxies between the two ends; there are none here.
        write!(
            stream,
            "GET / HTTP/1.1\r\nHost: {at}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
             Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n"
        )?;
        let mut got: Vec<u8> = Vec::new();
        let head = loop {
            if let Some(end) = got.windows(4).position(|w| w == b"\r\n\r\n") {
                break end + 4;
            }
            let mut b = [0; 1024];
            let n = stream.read(&mut b).context("the server's answer")?;
            if n == 0 || got.len() > 16384 {
                bail!("no answer to the upgrade");
            }
            got.extend_from_slice(&b[..n]);
        };
        let first = String::from_utf8_lossy(&got[..head]).lines().next().unwrap_or_default().to_owned();
        if first.split_whitespace().nth(1) != Some("101") {
            bail!("no WebSocket there: {first}");
        }
        got.drain(..head);
        stream.set_read_timeout(Some(wait))?;
        let mask = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.subsec_nanos()) | 1;
        Ok(Ws { stream, got, message: Vec::new(), mask })
    }

    /// The next message, or `None` when none came in the wait. An error: the connection is gone.
    pub fn next(&mut self) -> Result<Option<String>> {
        loop {
            while let Some(frame) = take_frame(&mut self.got)? {
                match frame.opcode {
                    0..=2 => {
                        self.message.extend(frame.payload);
                        if self.message.len() > MOST {
                            bail!("a message too long");
                        }
                        if frame.last {
                            let text = String::from_utf8_lossy(&std::mem::take(&mut self.message)).into_owned();
                            return Ok(Some(text));
                        }
                    }
                    8 => bail!("closed by Soloist"),
                    9 => self.frame(10, &frame.payload)?,
                    _ => {}
                }
            }
            let mut b = [0; 16384];
            match self.stream.read(&mut b) {
                Ok(0) => bail!("the connection ended"),
                Ok(n) => self.got.extend_from_slice(&b[..n]),
                Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => return Ok(None),
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) => return Err(e.into()),
            }
        }
    }

    pub fn send(&mut self, text: &str) -> Result<()> {
        self.frame(1, text.as_bytes())
    }

    fn frame(&mut self, opcode: u8, payload: &[u8]) -> Result<()> {
        self.mask = self.mask.wrapping_mul(0x9E37_79B1).rotate_left(13) | 1;
        self.stream.write_all(&client_frame(opcode, payload, self.mask.to_le_bytes()))?;
        Ok(())
    }
}

struct Frame {
    last: bool,
    opcode: u8,
    payload: Vec<u8>,
}

/// One whole frame off the front of `got`; `None` until all of it is there.
fn take_frame(got: &mut Vec<u8>) -> Result<Option<Frame>> {
    let [a, b, ..] = got[..] else { return Ok(None) };
    let (len, mut at) = match b & 0x7F {
        126 if got.len() >= 4 => (u64::from(u16::from_be_bytes([got[2], got[3]])), 4),
        127 if got.len() >= 10 => (u64::from_be_bytes(got[2..10].try_into()?), 10),
        126 | 127 => return Ok(None),
        n => (u64::from(n), 2),
    };
    if len > MOST as u64 {
        bail!("a frame too long");
    }
    let mask = if b & 0x80 != 0 {
        let Some(m) = got.get(at..at + 4) else { return Ok(None) };
        at += 4;
        [m[0], m[1], m[2], m[3]]
    } else {
        [0; 4]
    };
    let end = at + len as usize;
    if got.len() < end {
        return Ok(None);
    }
    let payload = got[at..end].iter().enumerate().map(|(i, x)| x ^ mask[i % 4]).collect();
    got.drain(..end);
    Ok(Some(Frame { last: a & 0x80 != 0, opcode: a & 0x0F, payload }))
}

/// A frame as a client sends it: always masked.
fn client_frame(opcode: u8, payload: &[u8], mask: [u8; 4]) -> Vec<u8> {
    let mut f = vec![0x80 | opcode];
    match payload.len() {
        n @ 0..=125 => f.push(0x80 | n as u8),
        n @ 126..=0xFFFF => {
            f.push(0x80 | 126);
            f.extend((n as u16).to_be_bytes());
        }
        n => {
            f.push(0x80 | 127);
            f.extend((n as u64).to_be_bytes());
        }
    }
    f.extend(mask);
    f.extend(payload.iter().enumerate().map(|(i, x)| x ^ mask[i % 4]));
    f
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_of_every_length_read_back() {
        for n in [0, 5, 125, 126, 300, 70_000] {
            let text = vec![b'x'; n];
            let whole = client_frame(1, &text, [1, 2, 3, 4]);
            let mut part = whole[..whole.len() - 1].to_vec();
            assert!(take_frame(&mut part).unwrap().is_none(), "not all of it is there");
            part.push(whole[whole.len() - 1]);
            part.push(0x81);
            let f = take_frame(&mut part).unwrap().unwrap();
            assert!(f.last && f.opcode == 1 && f.payload == text);
            assert_eq!(part, [0x81], "the next frame stays");
        }
    }

    /// Against a server of ours: the upgrade, a message in two frames, a ping, a command back.
    #[test]
    fn talks_with_a_server() {
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let at = server.local_addr().unwrap();
        let other = std::thread::spawn(move || {
            let (mut s, _) = server.accept().unwrap();
            let mut head: Vec<u8> = Vec::new();
            while !head.ends_with(b"\r\n\r\n") {
                let mut b = [0];
                s.read_exact(&mut b).unwrap();
                head.push(b[0]);
            }
            s.write_all(b"HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\n\r\n").unwrap();
            s.write_all(&[0x01, 3, b'{', b'"', b'a', 0x89, 1, b'!', 0x80, 4, b'"', b':', b'1', b'}']).unwrap();
            // The pong, then the command.
            let mut got = Vec::new();
            let mut seen = Vec::new();
            while seen.len() < 2 {
                let mut b = [0; 256];
                let n = s.read(&mut b).unwrap();
                got.extend_from_slice(&b[..n]);
                while let Some(f) = take_frame(&mut got).unwrap() {
                    seen.push((f.opcode, String::from_utf8(f.payload).unwrap()));
                }
            }
            seen
        });
        let mut ws = Ws::connect(at, Duration::from_millis(500)).unwrap();
        assert_eq!(ws.next().unwrap().as_deref(), Some("{\"a\":1}"));
        ws.send("play").unwrap();
        assert_eq!(other.join().unwrap(), [(10, "!".to_owned()), (1, "play".to_owned())]);
        assert!(ws.next().is_err(), "the server is gone");
    }
}
