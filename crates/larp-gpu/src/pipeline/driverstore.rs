//! C3CPU (docs/topics/pipelines.md "The driver's own cache"): the driver's shader cache without a
//! disk flush for every shader it stores.
//!
//! The driver keeps compiled code in a file its `NvMemMapStoragex.dll` maps into this process. That
//! library stores one shader at a time under one lock, and has the mapping and the file on the disk
//! before it lets go (`FlushViewOfFile`, `FlushFileBuffers`). A flush of a small file takes a
//! millisecond (`cold_bench`), of larp's, 4 GB, 36 ms (c3cpu11), and in a first launch (c3cpu10) 13 of
//! the 16 workers stood at that lock behind one in the flush: 8 to 17 pipelines a second, with 4 to 8
//! of 16 processors busy. `ID3D12Device9::ShaderCacheControl` does not stop it: with every implicit
//! cache off the library stores and flushes as before.
//!
//! The library's two calls are answered here at once, and a thread of ours puts the same files on the
//! disk every [`EVERY`] while any is owed. What the driver wrote is in Windows' own cache of the file
//! from its call on: every process sees it, and the end of this one loses nothing. Only the machine
//! going down in between can leave the file half written. So while a flush is owed a mark with the
//! files' names lies in the pipelines' folder ([`MARK`]), and a start that finds one from before the
//! machine's last start warns and names them, at each start until they are gone or made anew
//! ([`after_a_crash`]). They are the driver's files: nothing here removes them.
//!
//! `LARP_DRIVER_FLUSH`: `1` leaves the calls as the driver has them; `alternate` does so in every
//! fourth window of the hold's line (`super::held`), to measure what it is worth.

use std::collections::BTreeMap;
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use windows_sys::Win32::Foundation::{CloseHandle, DUPLICATE_SAME_ACCESS, DuplicateHandle, HANDLE};
use windows_sys::Win32::Storage::FileSystem::{
    BY_HANDLE_FILE_INFORMATION, FlushFileBuffers, GetFileInformationByHandle, GetFinalPathNameByHandleW,
};
use windows_sys::Win32::System::LibraryLoader::{GET_MODULE_HANDLE_EX_FLAG_PIN, GetModuleHandleExW};
use windows_sys::Win32::System::Memory::{
    FlushViewOfFile, PAGE_READWRITE, VirtualProtect,
};
use windows_sys::Win32::System::SystemInformation::GetTickCount64;
use windows_sys::Win32::System::Threading::GetCurrentProcess;
use windows_sys::core::{BOOL, w};

/// A file owed for this long is put on the disk.
const EVERY: Duration = Duration::from_secs(30);

/// In the pipelines' folder while a flush is owed: when the machine was started (seconds since 1970),
/// and below it the files.
const MARK: &str = "driver-flush.txt";
/// A [`MARK`] the machine went down over.
const LOST: &str = "driver-flush-lost.txt";

/// Whether the calls are answered at once.
pub(crate) static LATER: AtomicBool = AtomicBool::new(true);
/// Whether the library's calls are ours.
static BEGUN: AtomicBool = AtomicBool::new(false);

/// Calls answered at once; calls made as the driver has them, and their microseconds; flushes of ours
/// and theirs.
static PUT_OFF: AtomicU64 = AtomicU64::new(0);
static MADE: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
static OURS: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
/// Ranges of mappings those flushed.
static RANGES: AtomicU64 = AtomicU64::new(0);

/// What is owed: the files by volume and number, a handle of ours each, and the ranges of the mappings
/// as the library asked for them (start and bytes, 0: to the mapping's end). Nothing is asked of
/// Windows about a range while the library waits: `VirtualQuery` walks the mapping's pages, 30 ms of
/// 4 GB, as long as the flush (c3cpu11).
struct Owed {
    files: BTreeMap<(u32, u64), usize>,
    views: BTreeMap<usize, usize>,
    since: Option<Instant>,
}
static OWED: Mutex<Owed> = Mutex::new(Owed { files: BTreeMap::new(), views: BTreeMap::new(), since: None });

type View = unsafe extern "system" fn(*const c_void, usize) -> BOOL;
type File = unsafe extern "system" fn(HANDLE) -> BOOL;

/// As the driver has it, timed.
fn as_it_is(call: impl FnOnce() -> BOOL) -> BOOL {
    let at = Instant::now();
    let ok = call();
    MADE[0].fetch_add(1, Relaxed);
    MADE[1].fetch_add(at.elapsed().as_micros() as u64, Relaxed);
    ok
}

unsafe extern "system" fn flush_view(at: *const c_void, bytes: usize) -> BOOL {
    if !LATER.load(Relaxed) {
        // SAFETY: the driver's own arguments, handed on.
        return as_it_is(|| unsafe { FlushViewOfFile(at, bytes) });
    }
    let mut owed = OWED.lock().unwrap_or_else(|e| e.into_inner());
    let asked = owed.views.entry(at as usize).or_insert(bytes);
    *asked = if *asked == 0 || bytes == 0 { 0 } else { bytes.max(*asked) };
    owed.since.get_or_insert_with(Instant::now);
    PUT_OFF.fetch_add(1, Relaxed);
    1
}

unsafe extern "system" fn flush_file(file: HANDLE) -> BOOL {
    // SAFETY: the driver's own open file; the query writes one struct of ours, the copy of the handle is ours to close.
    unsafe {
        let mut is = BY_HANDLE_FILE_INFORMATION::default();
        if LATER.load(Relaxed) && GetFileInformationByHandle(file, &mut is) != 0 {
            let which = (is.dwVolumeSerialNumber, u64::from(is.nFileIndexHigh) << 32 | u64::from(is.nFileIndexLow));
            let mut owed = OWED.lock().unwrap_or_else(|e| e.into_inner());
            let mut held = owed.files.contains_key(&which);
            if !held {
                let mut copy: HANDLE = std::ptr::null_mut();
                let me = GetCurrentProcess();
                held = DuplicateHandle(me, file, me, &mut copy, 0, 0, DUPLICATE_SAME_ACCESS) != 0;
                if held {
                    owed.files.insert(which, copy as usize);
                    held = write_mark(owed.files.values());
                    if !held {
                        owed.files.remove(&which);
                        CloseHandle(copy);
                    }
                }
            }
            if held {
                owed.since.get_or_insert_with(Instant::now);
                PUT_OFF.fetch_add(1, Relaxed);
                return 1;
            }
        }
        as_it_is(|| FlushFileBuffers(file))
    }
}

fn mark() -> Option<PathBuf> {
    Some(super::blobs::dir()?.join(MARK))
}

/// When the machine was started, in seconds since 1970 (its clock may be set meanwhile: [`SAME`]).
fn started() -> u64 {
    // SAFETY: a plain query.
    let up = unsafe { GetTickCount64() } / 1000;
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |now| now.as_secs()).saturating_sub(up)
}
/// Two starts of the machine less far apart than this are one.
const SAME: u64 = 60;

/// Writes the mark with the names of the files owed. Without it nothing is put off.
fn write_mark<'a>(files: impl Iterator<Item = &'a usize>) -> bool {
    let Some(mark) = mark() else { return cfg!(test) };
    let mut text = format!("{}\n", started());
    for &file in files {
        let mut name = [0u16; 1024];
        // SAFETY: our own copy of the handle; writes up to the room given.
        let n = unsafe { GetFinalPathNameByHandleW(file as HANDLE, name.as_mut_ptr(), name.len() as u32, 0) } as usize;
        if n == 0 || n >= name.len() {
            return false;
        }
        text += &String::from_utf16_lossy(&name[..n]);
        text.push('\n');
    }
    std::fs::write(mark, text).is_ok()
}

/// The files a mark of `text` names that the machine went down over: none if it has not started
/// again since.
fn half_written(text: &str, started: u64) -> Vec<&Path> {
    let mut lines = text.lines();
    match lines.next().and_then(|l| l.trim().parse::<u64>().ok()) {
        Some(then) if then.abs_diff(started) > SAME => lines.map(Path::new).collect(),
        _ => Vec::new(),
    }
}

/// Whether the file at `path` is there still as it was `then` (not made since).
fn there_since(path: &Path, then: SystemTime) -> bool {
    std::fs::metadata(path).is_ok_and(|m| m.created().is_ok_and(|made| made <= then))
}

/// Before the device is made: where the machine went down while a flush was owed, the driver's cache
/// of this program may be half written. Says so, with its name.
pub(crate) fn after_a_crash() {
    let Some(dir) = super::blobs::dir() else { return };
    let (mark, lost) = (dir.join(MARK), dir.join(LOST));
    if std::fs::read_to_string(&mark).is_ok_and(|text| !half_written(&text, started()).is_empty()) {
        let _ = std::fs::rename(&mark, &lost);
    }
    let Ok(text) = std::fs::read_to_string(&lost) else { return };
    let then = std::fs::metadata(&lost).and_then(|m| m.modified()).unwrap_or(UNIX_EPOCH);
    let files: Vec<&str> = text.lines().skip(1).filter(|f| there_since(Path::new(f), then)).collect();
    if files.is_empty() {
        let _ = std::fs::remove_file(lost);
        return;
    }
    tracing::warn!(
        ?files,
        "the driver's shader cache: the PC went down before its last shaders were on the disk, these files may be damaged; with wrong pictures or crashes, delete them while no game runs (the driver makes them again)"
    );
}

/// Puts on the disk what is owed.
pub(crate) fn settle() {
    let (files, views) = {
        let mut owed = OWED.lock().unwrap_or_else(|e| e.into_inner());
        owed.since = None;
        (std::mem::take(&mut owed.files), std::mem::take(&mut owed.views))
    };
    if files.is_empty() && views.is_empty() {
        return;
    }
    let at = Instant::now();
    RANGES.fetch_add(views.len() as u64, Relaxed);
    for (view, bytes) in views {
        // SAFETY: a range of a mapping; one gone since is refused, another there since is flushed.
        unsafe { FlushViewOfFile(view as *const c_void, bytes) };
    }
    for file in files.into_values() {
        // SAFETY: our own copy of the handle.
        unsafe {
            FlushFileBuffers(file as HANDLE);
            CloseHandle(file as HANDLE);
        }
    }
    OURS[0].fetch_add(1, Relaxed);
    OURS[1].fetch_add(at.elapsed().as_micros() as u64, Relaxed);
    let owed = OWED.lock().unwrap_or_else(|e| e.into_inner());
    if owed.files.is_empty()
        && let Some(mark) = mark()
    {
        let _ = std::fs::remove_file(mark);
    }
}

/// The calls so far: answered at once, made as the driver has them with their ms, ours with theirs.
pub(crate) fn counts() -> [u64; 6] {
    let ms = |n: &AtomicU64| n.load(Relaxed) / 1000;
    [PUT_OFF.load(Relaxed), MADE[0].load(Relaxed), ms(&MADE[1]), OURS[0].load(Relaxed), ms(&OURS[1]), RANGES.load(Relaxed)]
}

/// A window of the hold's line is over: with `alternate`, whether the next one puts the flushes off.
pub(super) fn by_turns() {
    static TURN: AtomicU64 = AtomicU64::new(0);
    if begun() && std::env::var("LARP_DRIVER_FLUSH").is_ok_and(|v| v.trim() == "alternate") {
        LATER.store(TURN.fetch_add(1, Relaxed) % 4 != 2, Relaxed);
    }
}

/// Whether the library's calls are ours.
pub(crate) fn begun() -> bool {
    BEGUN.load(Relaxed)
}

/// Takes the library's two calls over, once it is there (the driver loads it with the device or its
/// first shader). Asked again until it is.
pub(crate) fn begin() {
    static ONCE: Mutex<bool> = Mutex::new(false);
    let mut done = ONCE.lock().unwrap_or_else(|e| e.into_inner());
    if *done || std::env::var("LARP_DRIVER_FLUSH").is_ok_and(|v| v.trim() == "1") {
        return;
    }
    let mut library = std::ptr::null_mut();
    // SAFETY: a plain query, which keeps the library loaded.
    if unsafe { GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_PIN, w!("NvMemMapStoragex.dll"), &mut library) } == 0 {
        return;
    }
    *done = true;
    // SAFETY: a loaded library's own headers and import table; its two entries are replaced by functions of their types.
    let taken = unsafe {
        let view = imported(library as usize, "FlushViewOfFile");
        let file = imported(library as usize, "FlushFileBuffers");
        match (view, file) {
            (Some(view), Some(file)) => {
                put(view, flush_view as View as usize) && put(file, flush_file as File as usize)
            }
            _ => false,
        }
    };
    tracing::info!(taken, "the driver's shader cache: its disk flush for every shader is put off (LARP_DRIVER_FLUSH=1: as it is)");
    BEGUN.store(taken, Relaxed);
    if taken {
        let spawned = std::thread::Builder::new().name("larp-driver-flush".into()).spawn(|| {
            loop {
                std::thread::sleep(Duration::from_secs(1));
                let since = OWED.lock().unwrap_or_else(|e| e.into_inner()).since;
                if since.is_some_and(|since| since.elapsed() >= EVERY) {
                    settle();
                }
            }
        });
        if spawned.is_err() {
            LATER.store(false, Relaxed);
        }
    }
}

/// The import table's entry of `name` in the library loaded at `base`.
///
/// # Safety
/// `base` is a loaded 64-bit library.
unsafe fn imported(base: usize, name: &str) -> Option<*mut usize> {
    // SAFETY: the loader has mapped the headers and the import directory whole.
    unsafe {
        let word = |at: usize| ((base + at) as *const u32).read_unaligned() as usize;
        let text = |at: usize| std::ffi::CStr::from_ptr((base + at) as *const _);
        let optional = word(0x3C) + 24;
        let mut library = word(optional + 112 + 8);
        while library != 0 && word(library + 12) != 0 {
            let (names, places) = (word(library), word(library + 16));
            for i in 0.. {
                let entry = ((base + names + 8 * i) as *const u64).read_unaligned();
                if names == 0 || entry == 0 {
                    break;
                }
                if entry >> 63 == 0 && text(entry as usize + 2).to_bytes() == name.as_bytes() {
                    return Some((base + places + 8 * i) as *mut usize);
                }
            }
            library += 20;
        }
        None
    }
}

/// Writes `to` into the import table's entry `at`.
///
/// # Safety
/// `at` is such an entry, and `to` a function of its type.
unsafe fn put(at: *mut usize, to: usize) -> bool {
    // SAFETY: eight aligned bytes of the library's import table, made writable for the one write.
    unsafe {
        let mut old = 0;
        if VirtualProtect(at.cast(), 8, PAGE_READWRITE, &mut old) == 0 {
            return false;
        }
        std::sync::atomic::AtomicUsize::from_ptr(at).store(to, Relaxed);
        VirtualProtect(at.cast(), 8, old, &mut old);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mark_counts_only_once_the_machine_has_started_again() {
        let text = "1000000\n\\\\?\\C:\\a\\1.nvph\nD:\\b\\2.nvph\n";
        assert!(half_written(text, 1_000_000 + SAME).is_empty(), "the same start of the machine");
        assert_eq!(half_written(text, 1_009_000), [Path::new(r"\\?\C:\a\1.nvph"), Path::new(r"D:\b\2.nvph")]);
        assert!(half_written("", 5).is_empty() && half_written("no number\nD:\\b\\x.nvph", 5).is_empty());
        let path = std::env::temp_dir().join(format!("larp-driverstore-{}-a.nvph", std::process::id()));
        std::fs::write(&path, b"stored").expect("a file");
        let now = SystemTime::now() + Duration::from_secs(5);
        assert!(there_since(&path, now) && !there_since(&path, UNIX_EPOCH), "made since is another file");
        std::fs::remove_file(&path).expect("gone");
        assert!(!there_since(&path, now));
    }

    #[test]
    fn an_import_is_found_by_its_name_and_put_off_calls_reach_the_disk_later() {
        // This program's own table: the same reader, on a library that surely imports the call.
        let mut kernel = std::ptr::null_mut();
        // SAFETY: a system library that stays loaded; its tables are only read.
        unsafe {
            assert_ne!(GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_PIN, w!("KERNEL32.DLL"), &mut kernel), 0);
            let at = imported(kernel as usize, "NtFlushBuffersFile").or_else(|| imported(kernel as usize, "RtlAllocateHeap"));
            assert!(at.is_some_and(|at| *at != 0), "a name it imports");
            assert!(imported(kernel as usize, "NoSuchCallAtAll").is_none());
        }
        use std::os::windows::io::AsRawHandle;
        let path = std::env::temp_dir().join(format!("larp-driverstore-{}", std::process::id()));
        std::fs::write(&path, b"stored").expect("a file");
        let file = std::fs::File::options().read(true).write(true).open(&path).expect("the file");
        let before = counts();
        LATER.store(true, Relaxed);
        for _ in 0..3 {
            // SAFETY: an open file of ours.
            assert_ne!(unsafe { flush_file(file.as_raw_handle()) }, 0);
        }
        // Ranges are kept as they were asked for: the longest from a start, 0 being the longest.
        let bytes = [0u8; 64];
        let (start, next) = (bytes.as_ptr(), bytes[8..].as_ptr());
        for (at, n) in [(start, 8), (start, 16), (start, 4), (next, 8), (next, 0), (next, 8)] {
            // SAFETY: put off, so only the numbers are kept.
            assert_ne!(unsafe { flush_view(at.cast(), n) }, 0);
        }
        // Only what is this test's own: others make pipelines meanwhile, and the driver's flushes for them are put off here too.
        let mut is = BY_HANDLE_FILE_INFORMATION::default();
        // SAFETY: an open file of ours; the query writes one struct of ours.
        assert_ne!(unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut is) }, 0);
        let which = (is.dwVolumeSerialNumber, u64::from(is.nFileIndexHigh) << 32 | u64::from(is.nFileIndexLow));
        {
            let mut owed = OWED.lock().unwrap();
            assert_eq!([start, next].map(|at| owed.views.remove(&(at as usize))), [Some(16), Some(0)]);
            assert!(owed.files.contains_key(&which), "the file, by its number: once, however often");
        }
        settle();
        let after = counts();
        assert!(after[0] - before[0] >= 9 && after[3] > before[3], "{before:?} {after:?}");
        assert!(!OWED.lock().unwrap().files.contains_key(&which));
        drop(file);
        std::fs::remove_file(&path).expect("gone");
    }
}
