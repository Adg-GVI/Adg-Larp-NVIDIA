//! HTTPS through Windows' own client (WinHTTP: its certificates, its proxy settings): downloads, and
//! the short questions of `crate::web`.

use std::io::Write;

use anyhow::{Context, Result, bail};
use windows_sys::Win32::Networking::WinHttp::{
    WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_FLAG_SECURE, WINHTTP_QUERY_CONTENT_LENGTH, WINHTTP_QUERY_FLAG_NUMBER,
    WINHTTP_QUERY_RETRY_AFTER, WINHTTP_QUERY_STATUS_CODE, WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest,
    WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetTimeouts,
};

/// A WinHTTP handle, closed when it goes.
struct Handle(*mut core::ffi::c_void);

impl Handle {
    fn of(h: *mut core::ffi::c_void, what: &'static str) -> Result<Handle> {
        if h.is_null() {
            return Err(std::io::Error::last_os_error()).context(what);
        }
        Ok(Handle(h))
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: a handle WinHTTP gave us, closed once.
        unsafe { WinHttpCloseHandle(self.0) };
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// What a server answered to [`ask`].
pub struct Answer {
    pub status: u32,
    /// Seconds to wait before the next question; 0: it said nothing of it.
    pub retry_after: u32,
    pub body: Vec<u8>,
}

/// An address taken apart: secure or not, the host, the port, the path. Without TLS only this
/// machine's own (a test's server).
fn split(url: &str) -> Result<(bool, &str, u16, &str)> {
    let (secure, rest) = match (url.strip_prefix("https://"), url.strip_prefix("http://")) {
        (Some(rest), _) => (true, rest),
        (_, Some(rest)) if rest.starts_with("127.0.0.1:") => (false, rest),
        _ => bail!("not an https address"),
    };
    let (host, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
    let (host, port) = match host.split_once(':') {
        Some((host, port)) => (host, port.parse().context("the address' port")?),
        None => (host, 443),
    };
    Ok((secure, host, port, path))
}

/// Why a request of WinHTTP's failed, in words the phone can show; Windows has none for these.
fn failed() -> anyhow::Error {
    let code = std::io::Error::last_os_error().raw_os_error().unwrap_or(0);
    let why = match code {
        12002 => "Spotify did not answer in time",
        12007 | 12029 => "There is no way to Spotify now: is the internet there?",
        12030 => "The connection to Spotify broke off",
        12175 => "The connection to Spotify is not safe",
        _ => "Spotify cannot be reached",
    };
    anyhow::anyhow!("{why} ({code})")
}

/// `s` as a part of an address or of a form.
pub fn escaped(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            o.push(char::from(b));
        } else {
            o.push_str(&format!("%{b:02X}"));
        }
    }
    o
}

pub fn unescaped(s: &str) -> String {
    let (b, mut o, mut i) = (s.as_bytes(), Vec::with_capacity(s.len()), 0);
    while i < b.len() {
        let hex = |at: usize| b.get(at).and_then(|&c| char::from(c).to_digit(16)).map(|d| d as u8);
        match (b[i], hex(i + 1), hex(i + 2)) {
            (b'%', Some(h), Some(l)) => {
                o.push(h << 4 | l);
                i += 3;
            }
            (c, ..) => {
                o.push(if c == b'+' { b' ' } else { c });
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&o).into_owned()
}

/// A request that was sent and answered, and what it hangs on.
struct Request {
    request: Handle,
    _connection: Handle,
    _session: Handle,
}

impl Request {
    /// Says nothing about the user or the game but what `head` and `body` hold: the agent is plain.
    fn send(verb: &str, url: &str, head: &str, body: &[u8]) -> Result<Request> {
        let (secure, host, port, path) = split(url)?;
        let (agent, host, path, verb, head) = (wide("larp"), wide(host), wide(path), wide(verb), wide(head));
        // SAFETY: WinHTTP's calls in their order, with zero-ended strings and buffers that live
        // through each call; every handle is checked and closed by `Handle`.
        unsafe {
            let session = Handle::of(
                WinHttpOpen(agent.as_ptr(), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, std::ptr::null(), std::ptr::null(), 0),
                "WinHttpOpen",
            )?;
            WinHttpSetTimeouts(session.0, 10_000, 10_000, 15_000, 30_000);
            let connection = Handle::of(WinHttpConnect(session.0, host.as_ptr(), port, 0), "WinHttpConnect")?;
            let request = Handle::of(
                WinHttpOpenRequest(
                    connection.0,
                    verb.as_ptr(),
                    path.as_ptr(),
                    std::ptr::null(),
                    std::ptr::null(),
                    std::ptr::null(),
                    if secure { WINHTTP_FLAG_SECURE } else { 0 },
                ),
                "WinHttpOpenRequest",
            )?;
            let (heads, n) = if head.len() > 1 { (head.as_ptr(), head.len() as u32 - 1) } else { (std::ptr::null(), 0) };
            let size = body.len() as u32;
            if WinHttpSendRequest(request.0, heads, n, body.as_ptr().cast(), size, size, 0) == 0
                || WinHttpReceiveResponse(request.0, std::ptr::null_mut()) == 0
            {
                return Err(failed());
            }
            Ok(Request { request, _connection: connection, _session: session })
        }
    }

    fn number(&self, what: u32) -> Option<u32> {
        let (mut n, mut size) = (0u32, 4u32);
        // SAFETY: a number of 4 bytes, and its size, of an answered request.
        let ok = unsafe {
            WinHttpQueryHeaders(
                self.request.0,
                what | WINHTTP_QUERY_FLAG_NUMBER,
                std::ptr::null(),
                (&raw mut n).cast(),
                &mut size,
                std::ptr::null_mut(),
            )
        };
        (ok != 0).then_some(n)
    }

    /// The body, to `out`; `step(done, whole)` after each part (`whole` 0 when not known).
    fn body(&self, most: u64, out: &mut dyn Write, step: &mut dyn FnMut(u64, u64)) -> Result<u64> {
        let whole = u64::from(self.number(WINHTTP_QUERY_CONTENT_LENGTH).unwrap_or(0));
        if whole > most {
            bail!("{whole} bytes are more than expected");
        }
        let mut done = 0;
        let mut part = vec![0u8; 64 << 10];
        loop {
            let mut n = 0;
            // SAFETY: a buffer of the length named, of an answered request.
            if unsafe { WinHttpReadData(self.request.0, part.as_mut_ptr().cast(), part.len() as u32, &mut n) } == 0 {
                return Err(failed()).context("the answer stopped");
            }
            if n == 0 {
                break;
            }
            done += u64::from(n);
            if done > most {
                bail!("more bytes than expected");
            }
            out.write_all(&part[..n as usize])?;
            step(done, whole);
        }
        if whole != 0 && done != whole {
            bail!("{done} of {whole} bytes came");
        }
        Ok(done)
    }
}

/// A server answered, and with something else than what was asked for.
#[derive(Debug)]
pub struct Refused(pub u32);

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "the server answered {}", self.0)
    }
}

impl std::error::Error for Refused {}

/// `url` to `out`; `step(done, whole)` after each part (`whole` 0 when not known). At most `most`
/// bytes.
pub fn get(url: &str, most: u64, out: &mut dyn Write, step: &mut dyn FnMut(u64, u64)) -> Result<u64> {
    let r = Request::send("GET", url, "", &[])?;
    match r.number(WINHTTP_QUERY_STATUS_CODE) {
        Some(200) => r.body(most, out, step),
        other => Err(Refused(other.unwrap_or(0)).into()),
    }
}

/// Whatever the server answers to `verb` `url` with the header lines `head` and `body`.
pub fn ask(verb: &str, url: &str, head: &str, body: &[u8]) -> Result<Answer> {
    let r = Request::send(verb, url, head, body)?;
    let mut got = Vec::new();
    r.body(8 << 20, &mut got, &mut |_, _| {})?;
    let of = |what| r.number(what).unwrap_or(0);
    Ok(Answer { status: of(WINHTTP_QUERY_STATUS_CODE), retry_after: of(WINHTTP_QUERY_RETRY_AFTER), body: got })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_are_taken_apart() {
        assert_eq!(split("https://api.spotify.com/v1/me?a=b").unwrap(), (true, "api.spotify.com", 443, "/v1/me?a=b"));
        assert_eq!(split("http://127.0.0.1:43118/api/token").unwrap(), (false, "127.0.0.1", 43118, "/api/token"));
        assert!(split("http://example.com/").is_err() && split("http://127.0.0.1.example.com/").is_err());
        let text = "Señor & Ñandú = 100%";
        assert_eq!(escaped(text), "Se%C3%B1or%20%26%20%C3%91and%C3%BA%20%3D%20100%25");
        assert_eq!((unescaped(&escaped(text)), unescaped("a+b%2").as_str()), (text.to_owned(), "a b%2"));
    }
}
