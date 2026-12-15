//! C3DROPIT (`sixty::CUT_STREAM`): a worker reads an archive through a handle
//! of its own. The file object `open_file` makes holds one synchronous handle,
//! and Windows serves a synchronous file object's reads one at a time, so
//! workers reading the same archive wait for each other. With the cut a read
//! takes a handle reopened from it (`ReOpenFile`, read-only: another file
//! object) and gives it back to the file's pool after the read. Only on a
//! drive known not to pay for seeks (asked at a file's first read with the
//! cut on): a spinning disk, or a drive the host cannot tell, reads through
//! the one handle as before, and so does a file the host refuses to reopen
//! (not tried again). The pool holds at most a handle a worker and goes with
//! the file object; with the cut off again it is left unused.
//!
//! From the fork DropItLikeItsHot (2409bb1, `dstorage/readers.rs`), which has
//! it from larpcity/larp #3951 (aptenstudio). GPL-3.0-or-later. See
//! docs/topics/dropit-ports.md "cpu".

use std::os::windows::io::{AsRawHandle, FromRawHandle};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU8, Ordering::Relaxed};

/// Not asked yet; more may be opened; no more are.
const UNKNOWN: u8 = 0;
const OPENS: u8 = 1;
const NONE: u8 = 2;

/// The handles a file's reads go through besides its own.
pub(super) struct Readers {
    /// Reopened handles, given back after each read.
    pool: Mutex<Vec<std::fs::File>>,
    state: AtomicU8,
}

impl Readers {
    pub(super) const fn new() -> Self {
        Readers {
            pool: Mutex::new(Vec::new()),
            state: AtomicU8::new(UNKNOWN),
        }
    }

    /// `seeks`: whether the drive pays for seeks (`None`: the host can't
    /// tell). Reads go side by side only where it is known not to.
    fn told(&self, seeks: Option<bool>) {
        self.state.store(if seeks == Some(false) { OPENS } else { NONE }, Relaxed);
    }

    /// A handle for one read of `file`: a returned one, else `file` reopened.
    /// `None` (read through `file`) when no more are opened.
    pub(super) fn take(&self, file: &std::fs::File) -> Option<std::fs::File> {
        match self.state.load(Relaxed) {
            UNKNOWN => {
                // (Two workers here at once ask twice and are told the same.)
                let seeks = seek_penalty(file);
                tracing::debug!(seek_penalty = ?seeks, "dstorage: drive asked for a file's readers");
                self.told(seeks);
                if seeks != Some(false) {
                    return None;
                }
            }
            OPENS => {}
            _ => return None,
        }
        if let Some(reader) = self.pool.lock().unwrap_or_else(|e| e.into_inner()).pop() {
            return Some(reader);
        }
        use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
        use windows_sys::Win32::Storage::FileSystem::{FILE_SHARE_READ, ReOpenFile};
        const GENERIC_READ: u32 = 0x8000_0000;
        // SAFETY: `file` is an open handle; the new one is ours alone.
        let handle = unsafe { ReOpenFile(file.as_raw_handle(), GENERIC_READ, FILE_SHARE_READ, 0) };
        if handle.is_null() || handle == INVALID_HANDLE_VALUE {
            let error = std::io::Error::last_os_error();
            if self.state.swap(NONE, Relaxed) != NONE {
                tracing::debug!(%error, "dstorage: a file could not be reopened: its reads stay on one handle");
            }
            return None;
        }
        // SAFETY: a handle we just opened and nobody else owns.
        Some(unsafe { std::fs::File::from_raw_handle(handle) })
    }

    /// Gives back a handle [`Self::take`] gave.
    pub(super) fn give(&self, reader: std::fs::File) {
        self.pool.lock().unwrap_or_else(|e| e.into_inner()).push(reader);
    }
}

/// Whether the drive under `file` pays for seeks (a spinning disk), where reads side by side
/// could cost more seeks than they save. `None` if the host can't tell.
fn seek_penalty(file: &std::fs::File) -> Option<bool> {
    use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, GetFinalPathNameByHandleW, OPEN_EXISTING, VOLUME_NAME_GUID,
    };
    use windows_sys::Win32::System::IO::DeviceIoControl;
    use windows_sys::Win32::System::Ioctl::{
        DEVICE_SEEK_PENALTY_DESCRIPTOR, IOCTL_STORAGE_QUERY_PROPERTY, PropertyStandardQuery, STORAGE_PROPERTY_QUERY,
        StorageDeviceSeekPenaltyProperty,
    };
    // `\\?\Volume{...}\the\path`: the volume is the part before the 4th `\`.
    let mut path = vec![0u16; 512];
    loop {
        // SAFETY: `path` holds `path.len()` characters.
        let n = unsafe {
            GetFinalPathNameByHandleW(file.as_raw_handle(), path.as_mut_ptr(), path.len() as u32, VOLUME_NAME_GUID)
        } as usize;
        match n {
            0 => return None,
            n if n >= path.len() => path.resize(n + 1, 0),
            n => break path.truncate(n),
        }
    }
    let end = path.iter().enumerate().filter(|&(_, &c)| c == u16::from(b'\\')).nth(3)?.0;
    path.truncate(end);
    path.push(0);
    // SAFETY: a NUL-terminated path; no access is asked, only queries.
    let handle = unsafe {
        CreateFileW(path.as_ptr(), 0, FILE_SHARE_READ | FILE_SHARE_WRITE, std::ptr::null(), OPEN_EXISTING, 0, std::ptr::null_mut())
    };
    if handle == INVALID_HANDLE_VALUE {
        return None;
    }
    // SAFETY: a handle we just opened and nobody else owns; closed on drop.
    let volume = unsafe { std::fs::File::from_raw_handle(handle) };
    let query = STORAGE_PROPERTY_QUERY {
        PropertyId: StorageDeviceSeekPenaltyProperty,
        QueryType: PropertyStandardQuery,
        AdditionalParameters: [0],
    };
    let mut answer = DEVICE_SEEK_PENALTY_DESCRIPTOR::default();
    let mut size = 0u32;
    // SAFETY: both buffers are the sizes passed; the call is synchronous.
    let ok = unsafe {
        DeviceIoControl(
            volume.as_raw_handle(),
            IOCTL_STORAGE_QUERY_PROPERTY,
            (&raw const query).cast(),
            size_of_val(&query) as u32,
            (&raw mut answer).cast(),
            size_of_val(&answer) as u32,
            &mut size,
            std::ptr::null_mut(),
        )
    };
    (ok != 0 && size as usize >= size_of_val(&answer)).then_some(answer.IncursSeekPenalty)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(tag: &str) -> std::path::PathBuf {
        let path = std::env::temp_dir().join(format!("larp-dstorage-{tag}-{}", std::process::id()));
        std::fs::write(&path, (0..64u8).collect::<Vec<u8>>()).unwrap();
        path
    }

    /// Readers taken at once are other file objects (positions apart), read
    /// the file's bytes and are kept for the next read.
    #[test]
    fn readers_are_file_objects_of_their_own() {
        use std::io::Seek;
        use std::os::windows::fs::FileExt;
        let path = scratch("readers");
        let file = std::fs::File::open(&path).unwrap();
        let readers = Readers::new();
        readers.told(Some(false));
        let (mut a, mut b) = (readers.take(&file).unwrap(), readers.take(&file).unwrap());
        assert!(a.as_raw_handle() != b.as_raw_handle() && a.as_raw_handle() != file.as_raw_handle());
        a.seek(std::io::SeekFrom::Start(9)).unwrap();
        assert_eq!(b.stream_position().unwrap(), 0);
        let mut four = [0u8; 4];
        assert_eq!(b.seek_read(&mut four, 30).unwrap(), 4);
        assert_eq!(four, [30, 31, 32, 33]);
        readers.give(a);
        readers.give(b);
        assert_eq!(readers.pool.lock().unwrap().len(), 2);
        drop(readers);
        drop(file);
        std::fs::remove_file(&path).unwrap();
    }

    /// Only a drive known not to seek opens readers; the host's answer for
    /// the drive at hand is taken without a fault.
    #[test]
    fn only_a_drive_known_not_to_seek_opens_readers() {
        let path = scratch("seeks");
        let file = std::fs::File::open(&path).unwrap();
        for (seeks, opens) in [(Some(false), true), (Some(true), false), (None, false)] {
            let readers = Readers::new();
            readers.told(seeks);
            assert_eq!(readers.take(&file).is_some(), opens, "{seeks:?}");
        }
        let readers = Readers::new();
        assert_eq!(readers.take(&file).is_some(), seek_penalty(&file) == Some(false));
        drop(file);
        std::fs::remove_file(&path).unwrap();
    }

    /// A file the host refuses to reopen (held without sharing) stops trying.
    #[test]
    fn a_file_that_cannot_be_reopened_stops_trying() {
        use std::os::windows::fs::OpenOptionsExt;
        let path = scratch("unshared");
        let file = std::fs::OpenOptions::new().read(true).share_mode(0).open(&path).unwrap();
        let readers = Readers::new();
        readers.told(Some(false));
        assert!(readers.take(&file).is_none());
        assert_eq!(readers.state.load(Relaxed), NONE);
        drop(file);
        std::fs::remove_file(&path).unwrap();
    }
}
