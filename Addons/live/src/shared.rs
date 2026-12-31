//! C3HUNT: big answers beside the line (docs/topics/live.md "The line"): memory this process and the program outside both have,
//! instead of the socket. Windows hands on what goes over a loopback socket in one put-off call on one processor, 18 MB of a
//! still in up to 75 ms, and whatever else that processor serves waits meanwhile: timers, the sound (run c3hunt25).
//!
//! A section of the page file's, made for one connection that asked for it, with a name nobody can guess, which only that
//! connection is told, and for this user alone. It goes with the connection; one that is too small gives way to a larger.

use std::ptr::null_mut;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

use windows_sys::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, INVALID_HANDLE_VALUE, LocalFree};
use windows_sys::Win32::Security::Authorization::{ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1};
use windows_sys::Win32::Security::{GetTokenInformation, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER, TokenUser};
use windows_sys::Win32::System::Memory::{
    CreateFileMappingW, FILE_MAP_ALL_ACCESS, MEMORY_MAPPED_VIEW_ADDRESS, MapViewOfFile, PAGE_READWRITE, UnmapViewOfFile,
};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

use crate::serve::Bytes;

/// An answer of more than this, its text and its bytes together, lies here; a smaller one is quicker by the socket.
pub const LEAST: usize = 16 << 10;
/// The first section's size, and what one is kept at: a larger one goes with the next answer that fits in this.
const FIRST: usize = 64 << 10;
const KEPT: usize = 64 << 20;

/// Big answers and their bytes since the start: by memory, and by the socket.
static BY: [[AtomicU64; 2]; 2] = [const { [const { AtomicU64::new(0) }; 2] }; 2];

/// Counts one big answer of `bytes`.
pub fn count(by_socket: bool, bytes: usize) {
    let of = &BY[usize::from(by_socket)];
    of[0].fetch_add(1, Relaxed);
    of[1].fetch_add(bytes as u64, Relaxed);
}

/// `[[by memory, their bytes], [by the socket, their bytes]]`.
pub fn so_far() -> [[u64; 2]; 2] {
    [0, 1].map(|by| [0, 1].map(|of: usize| BY[by][of].load(Relaxed)))
}

/// What a connection that asked for it has.
pub struct Shared {
    section: Section,
}

impl Shared {
    /// With its name in it from the first byte on: who opens it sees that it is the one meant.
    pub fn new() -> Result<Shared, String> {
        let section = Section::new(FIRST)?;
        section.put(0, section.name.as_bytes());
        Ok(Shared { section })
    }

    /// `name size`, for the one who asked.
    pub fn told(&self) -> String {
        format!("{} {}", self.section.name, self.section.size)
    }

    /// Lays an answer there, its text first, and says under which name. What was there before is written over: its reader has
    /// copied it, or it would not ask again.
    pub fn lay(&mut self, text: &str, bytes: &[Bytes]) -> Result<&str, String> {
        let need = text.len() + bytes.iter().map(|b| b.len()).sum::<usize>();
        if need > self.section.size || self.section.size > KEPT && need <= KEPT {
            self.section = Section::new(need.next_power_of_two().max(FIRST))?;
        }
        let mut at = 0;
        for piece in std::iter::once(text.as_bytes()).chain(bytes.iter().map(|b| &**b)) {
            self.section.put(at, piece);
            at += piece.len();
        }
        Ok(&self.section.name)
    }
}

struct Section {
    name: String,
    size: usize,
    handle: HANDLE,
    view: MEMORY_MAPPED_VIEW_ADDRESS,
}

fn failed(what: &str) -> String {
    // SAFETY: takes nothing.
    format!("{what}: Windows' error {}", unsafe { GetLastError() })
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

impl Section {
    fn new(size: usize) -> Result<Section, String> {
        let who = ThisUser::new()?;
        let rules = SECURITY_ATTRIBUTES { nLength: size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: who.0, bInheritHandle: 0 };
        let name = format!("larp-live-{}", crate::serve::key());
        let (words, whole) = (wide(&name), size as u64);
        // SAFETY: `rules` and the name live through the call.
        let handle = unsafe {
            CreateFileMappingW(INVALID_HANDLE_VALUE, &rules, PAGE_READWRITE, (whole >> 32) as u32, whole as u32, words.as_ptr())
        };
        // SAFETY: takes nothing.
        let there = !handle.is_null() && unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
        if handle.is_null() {
            return Err(failed("no memory to share"));
        }
        // SAFETY: the section just made, all of it; null is looked for below.
        let view = unsafe { MapViewOfFile(handle, FILE_MAP_ALL_ACCESS, 0, 0, 0) };
        let section = Section { name, size, handle, view };
        if there {
            return Err("the memory's name was taken".into());
        }
        if section.view.Value.is_null() {
            return Err(failed("the shared memory has no place here"));
        }
        Ok(section)
    }

    fn put(&self, at: usize, bytes: &[u8]) {
        assert!(at + bytes.len() <= self.size, "past the shared memory's end");
        // SAFETY: within the view (above), which is this section's own; the other side reads, and only once it is told.
        unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), self.view.Value.cast::<u8>().add(at), bytes.len()) };
    }
}

impl Drop for Section {
    fn drop(&mut self) {
        // SAFETY: the section's own view (if it got one) and handle, each closed once.
        unsafe {
            if !self.view.Value.is_null() {
                UnmapViewOfFile(self.view);
            }
            CloseHandle(self.handle);
        }
    }
}

/// The rule by which the user this process runs for may open a thing, and nobody else.
struct ThisUser(PSECURITY_DESCRIPTOR);

impl ThisUser {
    fn new() -> Result<ThisUser, String> {
        let mut token: HANDLE = null_mut();
        // SAFETY: this process' own token, into a place for it.
        if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) } == 0 {
            return Err(failed("this process' token"));
        }
        // (A user and his identity: 88 bytes at the most.)
        let (mut user, mut filled) = ([0u64; 32], 0u32);
        // SAFETY: as many bytes as `user` has; the token is closed once, after its use.
        let got = unsafe { GetTokenInformation(token, TokenUser, user.as_mut_ptr().cast(), size_of_val(&user) as u32, &mut filled) };
        let why = (got == 0).then(|| failed("this process' user"));
        // SAFETY: as above.
        unsafe { CloseHandle(token) };
        if let Some(why) = why {
            return Err(why);
        }
        let mut text: *mut u16 = null_mut();
        // SAFETY: Windows filled a TOKEN_USER in, whose identity lies behind it in `user`; the text is Windows' until freed.
        let identity = unsafe {
            if ConvertSidToStringSidW((*user.as_ptr().cast::<TOKEN_USER>()).User.Sid, &mut text) == 0 {
                return Err(failed("this user's identity"));
            }
            let n = (0..).take_while(|&i| *text.add(i) != 0).count();
            let identity = String::from_utf16_lossy(std::slice::from_raw_parts(text, n));
            LocalFree(text.cast());
            identity
        };
        let mut rule: PSECURITY_DESCRIPTOR = null_mut();
        // (Protected: nothing inherited. One entry: all of it, to this user.)
        let words = wide(&format!("D:P(A;;GA;;;{identity})"));
        // SAFETY: the words end in 0; the rule is Windows' until `drop` frees it.
        if unsafe { ConvertStringSecurityDescriptorToSecurityDescriptorW(words.as_ptr(), SDDL_REVISION_1, &mut rule, null_mut()) } == 0 {
            return Err(failed("the rule for this user"));
        }
        Ok(ThisUser(rule))
    }
}

impl Drop for ThisUser {
    fn drop(&mut self) {
        // SAFETY: made by Windows for us to free, once.
        unsafe { LocalFree(self.0) };
    }
}

/// The memory `name` as a program outside opens it: its first `n` bytes. `None`: there is none.
#[cfg(test)]
pub fn outside(name: &str, n: usize) -> Option<Vec<u8>> {
    use windows_sys::Win32::System::Memory::{FILE_MAP_READ, OpenFileMappingW};
    let words = wide(name);
    // SAFETY: the name ends in 0; what is read lies within the view (Windows refuses a longer one); each is closed once.
    unsafe {
        let handle = OpenFileMappingW(FILE_MAP_READ, 0, words.as_ptr());
        if handle.is_null() {
            return None;
        }
        let view = MapViewOfFile(handle, FILE_MAP_READ, 0, 0, n);
        CloseHandle(handle);
        assert!(!view.Value.is_null(), "{}", failed(name));
        let mut bytes = vec![0; n];
        std::ptr::copy_nonoverlapping(view.Value.cast::<u8>(), bytes.as_mut_ptr(), n);
        UnmapViewOfFile(view);
        Some(bytes)
    }
}

/// What the PC does while `work` runs: the most put-off time of one processor, all of them together, and how late a
/// time-critical thread's sleeps of 1 ms ended.
#[cfg(test)]
pub fn beside<T>(work: impl FnOnce() -> T) -> (String, T) {
    use std::sync::atomic::AtomicBool;
    use std::time::{Duration, Instant};
    use windows_sys::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_TIME_CRITICAL};
    #[link(name = "ntdll")]
    unsafe extern "system" {
        fn NtQuerySystemInformation(class: u32, out: *mut core::ffi::c_void, len: u32, filled: *mut u32) -> i32;
    }
    // `SYSTEM_PROCESSOR_PERFORMANCE_INFORMATION`: idle, kernel, user, put-off work, interrupts (100 ns), how many.
    let put_off = || {
        let (mut of, mut filled) = ([[0u64; 6]; 64], 0u32);
        // SAFETY: as many bytes as `of` has.
        unsafe { NtQuerySystemInformation(8, of.as_mut_ptr().cast(), size_of_val(&of) as u32, &mut filled) };
        of.map(|p| p[3])
    };
    static OVER: AtomicBool = AtomicBool::new(false);
    OVER.store(false, Relaxed);
    let sleeper = std::thread::spawn(|| {
        // SAFETY: this thread's own priority.
        unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL) };
        let mut late = Vec::new();
        while !OVER.load(Relaxed) {
            let began = Instant::now();
            std::thread::sleep(Duration::from_millis(1));
            late.push(began.elapsed().as_secs_f64() * 1000.0 - 1.0);
        }
        late.sort_by(f64::total_cmp);
        late
    });
    let before = put_off();
    let out = work();
    let after = put_off();
    OVER.store(true, Relaxed);
    let late = sleeper.join().expect("the sleeper");
    let ms: Vec<f64> = before.iter().zip(after).map(|(a, b)| (b - a) as f64 / 1e4).collect();
    let over = |most: f64| late.iter().filter(|l| **l > most).count();
    let told = format!(
        "put-off work {:.0} ms on one processor at the most, {:.0} on all; of {} sleeps of 1 ms the latest {:.1} ms over, {} over 5 ms, {} over 20 ms",
        ms.iter().fold(0.0f64, |a, b| a.max(*b)),
        ms.iter().sum::<f64>(),
        late.len(),
        late.last().copied().unwrap_or(0.0),
        over(5.0),
        over(20.0)
    );
    (told, out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_section_grows_and_a_large_one_goes_again() {
        let mut shared = Shared::new().unwrap();
        let mut lay = |text: &str, n: usize| {
            let name = shared.lay(text, &[Bytes::Own(vec![3; n / 2]), Bytes::Own(vec![4; n - n / 2])]).unwrap().to_owned();
            let there = outside(&name, text.len() + n).unwrap();
            assert_eq!(&there[..text.len()], text.as_bytes());
            assert!(there[text.len()..].iter().enumerate().all(|(i, v)| *v == if i < n / 2 { 3 } else { 4 }));
            (name, shared.section.size)
        };
        let (first, size) = lay("a text", 1000);
        assert_eq!(size, FIRST);
        assert_eq!(lay("", FIRST).0, first, "as much as it holds");
        let (second, size) = lay("x", FIRST);
        assert!(second != first && size == 2 * FIRST);
        assert_eq!(lay("smaller again", 40), (second, size), "it stays");
        let (large, size) = lay("", KEPT + 1);
        assert_eq!(size, 2 * KEPT);
        assert_eq!(lay("", KEPT + 9), (large.clone(), size), "as long as such answers come");
        let (after, size) = lay("", FIRST + 1);
        assert!(after != large && size == 2 * FIRST);
        assert!(outside(&large, 1).is_none());
    }
}
