//! The OS and CRT, called through the game's own import slots.
//!
//! Nothing here links against a system library: each call loads the function pointer from the
//! game's IAT slot recorded in the link block. The symbols a freestanding image must define
//! (`memcpy` and friends, the allocator, `__chkstk`) are emitted into the mod by
//! `register!`, which forwards to the functions here.

use alloc::vec::Vec;
use core::alloc::{GlobalAlloc, Layout};
use core::cell::UnsafeCell;
use core::ffi::c_void;
use core::ops::{Deref, DerefMut};

use zrox_layout::Imp;

use crate::link::import;

macro_rules! imp {
    ($i:ident : fn($($a:ty),*) $(-> $r:ty)?) => {{
        let f = import(Imp::$i);
        // SAFETY: the patcher resolved this slot to the named import of the game.
        #[allow(unused_unsafe)]
        let f = unsafe { core::mem::transmute::<usize, unsafe extern "system" fn($($a),*) $(-> $r)?>(f) };
        f
    }};
}

// --- CRT -------------------------------------------------------------------------------------------

/// Ends the process through the CRT's `abort`.
pub fn abort() -> ! {
    unsafe { imp!(ABORT: fn())() };
    loop {
        core::hint::spin_loop();
    }
}

/// # Safety
/// As C `memcpy`.
pub unsafe fn memcpy(d: *mut c_void, s: *const c_void, n: usize) -> *mut c_void {
    imp!(MEMCPY: fn(*mut c_void, *const c_void, usize) -> *mut c_void)(d, s, n)
}
/// # Safety
/// As C `memmove`.
pub unsafe fn memmove(d: *mut c_void, s: *const c_void, n: usize) -> *mut c_void {
    imp!(MEMMOVE: fn(*mut c_void, *const c_void, usize) -> *mut c_void)(d, s, n)
}
/// # Safety
/// As C `memset`.
pub unsafe fn memset(d: *mut c_void, c: i32, n: usize) -> *mut c_void {
    imp!(MEMSET: fn(*mut c_void, i32, usize) -> *mut c_void)(d, c, n)
}
/// # Safety
/// As C `memcmp`.
pub unsafe fn memcmp(a: *const c_void, b: *const c_void, n: usize) -> i32 {
    imp!(MEMCMP: fn(*const c_void, *const c_void, usize) -> i32)(a, b, n)
}
/// # Safety
/// As MSVC's `__CxxFrameHandler3`.
pub unsafe fn cxx_frame_handler3(rec: *mut c_void, frame: *mut c_void, ctx: *mut c_void, dctx: *mut c_void) -> i32 {
    imp!(CXX_FRAME_HANDLER3: fn(*mut c_void, *mut c_void, *mut c_void, *mut c_void) -> i32)(rec, frame, ctx, dctx)
}

/// The game's CRT heap as a Rust allocator. `malloc` is 16-byte aligned on x64; larger alignments
/// over-allocate and keep the original pointer just below the returned block.
pub struct GameHeap;

unsafe impl GlobalAlloc for GameHeap {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        if l.align() <= 16 {
            return imp!(MALLOC: fn(usize) -> *mut u8)(l.size().max(1));
        }
        let raw = imp!(MALLOC: fn(usize) -> *mut u8)(l.size() + l.align() + 8);
        if raw.is_null() {
            return raw;
        }
        let p = ((raw as usize + 8 + l.align() - 1) & !(l.align() - 1)) as *mut u8;
        (p as *mut *mut u8).sub(1).write(raw);
        p
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        let raw = if l.align() <= 16 { p } else { (p as *mut *mut u8).sub(1).read() };
        imp!(FREE: fn(*mut u8))(raw)
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, new: usize) -> *mut u8 {
        if l.align() <= 16 {
            return imp!(REALLOC: fn(*mut u8, usize) -> *mut u8)(p, new.max(1));
        }
        let n = self.alloc(Layout::from_size_align_unchecked(new, l.align()));
        if !n.is_null() {
            memcpy(n as *mut c_void, p as *const c_void, l.size().min(new));
            self.dealloc(p, l);
        }
        n
    }
}

// --- Threads, locks, time ----------------------------------------------------------------------------

/// Starts an OS thread running `f(arg)`. Returns whether it started.
///
/// Mods run their actions inside the hook; a thread is only for work that must not block it
/// (writing a large file, for example). It must not touch game state.
///
/// # Safety
/// `f` must be sound to run on another thread with `arg`, which must stay valid for as long as `f`
/// uses it.
pub unsafe fn spawn_thread(f: unsafe extern "system" fn(*mut c_void) -> u32, arg: *mut c_void) -> bool {
    let h = unsafe {
        imp!(CREATE_THREAD: fn(*mut c_void, usize, unsafe extern "system" fn(*mut c_void) -> u32, *mut c_void, u32, *mut u32) -> *mut c_void)(
            core::ptr::null_mut(),
            0,
            f,
            arg,
            0,
            core::ptr::null_mut(),
        )
    };
    if !h.is_null() {
        unsafe { imp!(CLOSE_HANDLE: fn(*mut c_void) -> i32)(h) };
    }
    !h.is_null()
}

pub fn sleep_ms(ms: u32) {
    unsafe { imp!(SLEEP: fn(u32))(ms) }
}

pub fn thread_id() -> u32 {
    unsafe { imp!(GET_CURRENT_THREAD_ID: fn() -> u32)() }
}

/// Milliseconds on a monotonic clock (arbitrary origin).
pub fn now_ms() -> u64 {
    now_us() / 1000
}

/// Microseconds on the same monotonic clock as [`now_ms`].
pub fn now_us() -> u64 {
    let (mut c, mut f) = (0i64, 0i64);
    unsafe {
        imp!(QPC: fn(*mut i64) -> i32)(&mut c);
        imp!(QPF: fn(*mut i64) -> i32)(&mut f);
    }
    if f <= 0 {
        return 0;
    }
    ((c as i128 * 1_000_000) / f as i128) as u64
}

/// A mutex on the game's slim reader/writer lock imports (`SRWLOCK_INIT` is all zeroes, so it can
/// be a `static`).
pub struct Mutex<T> {
    lock: UnsafeCell<usize>,
    value: UnsafeCell<T>,
}

unsafe impl<T: Send> Sync for Mutex<T> {}
unsafe impl<T: Send> Send for Mutex<T> {}

impl<T> Mutex<T> {
    pub const fn new(v: T) -> Self {
        Self {
            lock: UnsafeCell::new(0),
            value: UnsafeCell::new(v),
        }
    }
    pub fn lock(&self) -> MutexGuard<'_, T> {
        unsafe { imp!(ACQUIRE_SRW_EXCLUSIVE: fn(*mut usize))(self.lock.get()) };
        MutexGuard { m: self }
    }
}

/// Takes a slim reader/writer lock (exclusive) that lives anywhere, e.g. in memory mods share.
///
/// # Safety
/// `lock` must point at an SRWLOCK (a zero-initialised pointer-sized word) that stays valid.
pub unsafe fn srw_acquire(lock: *mut usize) {
    #[cfg(not(test))]
    imp!(ACQUIRE_SRW_EXCLUSIVE: fn(*mut usize))(lock);
    #[cfg(test)]
    let _ = lock;
}

/// Releases a lock taken with [`srw_acquire`].
///
/// # Safety
/// The calling thread must hold `lock`.
pub unsafe fn srw_release(lock: *mut usize) {
    #[cfg(not(test))]
    imp!(RELEASE_SRW_EXCLUSIVE: fn(*mut usize))(lock);
    #[cfg(test)]
    let _ = lock;
}

pub struct MutexGuard<'a, T> {
    m: &'a Mutex<T>,
}

impl<T> Deref for MutexGuard<'_, T> {
    type Target = T;
    fn deref(&self) -> &T {
        unsafe { &*self.m.value.get() }
    }
}
impl<T> DerefMut for MutexGuard<'_, T> {
    fn deref_mut(&mut self) -> &mut T {
        unsafe { &mut *self.m.value.get() }
    }
}
impl<T> Drop for MutexGuard<'_, T> {
    fn drop(&mut self) {
        unsafe { imp!(RELEASE_SRW_EXCLUSIVE: fn(*mut usize))(self.m.lock.get()) };
    }
}

// --- Debug output and files ----------------------------------------------------------------------------

/// Sends a NUL-terminated string to the debugger channel.
pub fn debug_string(s: &[u8]) {
    debug_assert_eq!(s.last(), Some(&0));
    unsafe { imp!(OUTPUT_DEBUG_STRING_A: fn(*const u8))(s.as_ptr()) }
}

type Handle = *mut c_void;
const INVALID_HANDLE: isize = -1;
const GENERIC_READ: u32 = 0x8000_0000;
const GENERIC_WRITE: u32 = 0x4000_0000;
/// Others may read, write, rename and delete the files Z-ROX opens: a log can be followed,
/// rotated or removed while the game runs, and a mod loaded again by a tool can reopen its log.
const FILE_SHARE_ALL: u32 = 1 | 2 | 4;
const CREATE_ALWAYS: u32 = 2;
const OPEN_EXISTING: u32 = 3;
const FILE_ATTRIBUTE_NORMAL: u32 = 0x80;

/// A NUL-terminated UTF-16 path.
#[derive(Clone)]
pub struct WidePath(Vec<u16>);

impl WidePath {
    /// The path plus `suffix` (e.g. `".tmp"`).
    pub fn with_suffix(&self, suffix: &str) -> Self {
        let mut v = self.0.clone();
        v.pop();
        v.extend(suffix.encode_utf16());
        v.push(0);
        Self(v)
    }

    /// The path without its terminating NUL.
    pub fn units(&self) -> &[u16] {
        &self.0[..self.0.len() - 1]
    }

    /// Joins UTF-16 parts and a UTF-8 tail.
    pub fn join(parts: &[&[u16]], tail: &str) -> Self {
        let mut v: Vec<u16> = parts.iter().flat_map(|p| p.iter().copied()).collect();
        v.extend(tail.encode_utf16());
        v.push(0);
        Self(v)
    }
}

/// An open file.
pub struct File(Handle);

unsafe impl Send for File {}

impl File {
    fn open(path: &WidePath, access: u32, disposition: u32) -> Option<Self> {
        let h = unsafe {
            imp!(CREATE_FILE_W: fn(*const u16, u32, u32, *mut c_void, u32, u32, Handle) -> Handle)(
                path.0.as_ptr(),
                access,
                FILE_SHARE_ALL,
                core::ptr::null_mut(),
                disposition,
                FILE_ATTRIBUTE_NORMAL,
                core::ptr::null_mut(),
            )
        };
        (h as isize != INVALID_HANDLE && !h.is_null()).then_some(Self(h))
    }

    /// Creates (or truncates) a file for writing.
    pub fn create(path: &WidePath) -> Option<Self> {
        Self::open(path, GENERIC_WRITE, CREATE_ALWAYS)
    }

    /// Writes all of `data`. Returns whether it worked.
    pub fn write(&mut self, data: &[u8]) -> bool {
        let mut written = 0u32;
        let ok = unsafe {
            imp!(WRITE_FILE: fn(Handle, *const u8, u32, *mut u32, *mut c_void) -> i32)(
                self.0,
                data.as_ptr(),
                data.len() as u32,
                &mut written,
                core::ptr::null_mut(),
            )
        };
        ok != 0 && written as usize == data.len()
    }

    pub fn flush(&mut self) {
        unsafe { imp!(FLUSH_FILE_BUFFERS: fn(Handle) -> i32)(self.0) };
    }
}

impl Drop for File {
    fn drop(&mut self) {
        unsafe { imp!(CLOSE_HANDLE: fn(Handle) -> i32)(self.0) };
    }
}

/// Reads a whole small file (at most `max` bytes). `None` if it can't be opened.
pub fn read_file(path: &WidePath, max: usize) -> Option<Vec<u8>> {
    let f = File::open(path, GENERIC_READ, OPEN_EXISTING)?;
    let mut out = Vec::new();
    let mut buf = [0u8; 1024];
    loop {
        let mut n = 0u32;
        let ok = unsafe {
            imp!(READ_FILE: fn(Handle, *mut u8, u32, *mut u32, *mut c_void) -> i32)(
                f.0,
                buf.as_mut_ptr(),
                buf.len() as u32,
                &mut n,
                core::ptr::null_mut(),
            )
        };
        if ok == 0 || n == 0 || out.len() >= max {
            break;
        }
        out.extend_from_slice(&buf[..n as usize]);
    }
    out.truncate(max);
    Some(out)
}

/// The game executable's folder, UTF-16 with a trailing separator (empty if unknown).
pub fn exe_dir() -> Vec<u16> {
    let mut buf = [0u16; 520];
    let n = unsafe {
        imp!(GET_MODULE_FILE_NAME_W: fn(*mut c_void, *mut u16, u32) -> u32)(core::ptr::null_mut(), buf.as_mut_ptr(), buf.len() as u32)
    } as usize;
    if n == 0 || n >= buf.len() {
        return Vec::new();
    }
    let cut = buf[..n]
        .iter()
        .rposition(|&c| c == b'\\' as u16 || c == b'/' as u16)
        .map_or(0, |i| i + 1);
    buf[..cut].to_vec()
}

// --- Optional imports ------------------------------------------------------------------------------

/// A game import that is not in the link block, looked up by name once (see
/// [`crate::link::optional_import`]) and cached. `None` when the game doesn't import it.
macro_rules! opt_imp {
    ($name:literal : fn($($a:ty),*) $(-> $r:ty)?) => {{
        use core::sync::atomic::{AtomicUsize, Ordering};
        static CACHE: AtomicUsize = AtomicUsize::new(0);
        let mut f = CACHE.load(Ordering::Relaxed);
        if f == 0 && crate::link::is_linked() {
            f = crate::link::optional_import($name).unwrap_or(1);
            CACHE.store(f, Ordering::Relaxed);
        }
        if f <= 1 {
            None
        } else {
            // SAFETY: the game's import slot for this name; the signature is the documented one.
            Some(unsafe { core::mem::transmute::<usize, unsafe extern "system" fn($($a),*) $(-> $r)?>(f) })
        }
    }};
}

const INVALID_ATTRIBUTES: u32 = u32::MAX;
const ATTRIBUTE_DIRECTORY: u32 = 0x10;

/// The file's attributes, `None` if it doesn't exist (or the game imports no `GetFileAttributesW`).
pub fn file_attributes(path: &WidePath) -> Option<u32> {
    let f = opt_imp!("GetFileAttributesW": fn(*const u16) -> u32)?;
    let a = unsafe { f(path.0.as_ptr()) };
    (a != INVALID_ATTRIBUTES).then_some(a)
}

/// Whether `path` exists and is a folder.
pub fn is_dir(path: &WidePath) -> bool {
    file_attributes(path).is_some_and(|a| a & ATTRIBUTE_DIRECTORY != 0)
}

/// Creates a folder (its parent must exist). True if it exists afterwards.
pub fn create_dir(path: &WidePath) -> bool {
    if is_dir(path) {
        return true;
    }
    let Some(f) = opt_imp!("CreateDirectoryW": fn(*const u16, *mut c_void) -> i32) else { return false };
    unsafe { f(path.0.as_ptr(), core::ptr::null_mut()) };
    is_dir(path)
}

/// Deletes a file. True if it is gone afterwards.
pub fn delete_file(path: &WidePath) -> bool {
    if let Some(f) = opt_imp!("DeleteFileW": fn(*const u16) -> i32) {
        unsafe { f(path.0.as_ptr()) };
    }
    file_attributes(path).is_none()
}

/// Renames `from` to `to`, replacing `to` if it exists. Returns whether it worked.
pub fn rename_replace(from: &WidePath, to: &WidePath) -> bool {
    const REPLACE_EXISTING: u32 = 1;
    const WRITE_THROUGH: u32 = 8;
    let Some(f) = opt_imp!("MoveFileExW": fn(*const u16, *const u16, u32) -> i32) else { return false };
    unsafe { f(from.0.as_ptr(), to.0.as_ptr(), REPLACE_EXISTING | WRITE_THROUGH) != 0 }
}

/// Writes a whole file so that a reader (or a crash) sees either the old or the new contents: the
/// data goes to `<path>.tmp`, which then replaces `path`. Without `MoveFileExW` in the game, the
/// file is written in place. Returns whether it worked.
pub fn write_file_atomic(path: &WidePath, data: &[u8]) -> bool {
    let tmp = path.with_suffix(".tmp");
    let written = File::create(&tmp).is_some_and(|mut f| {
        let ok = f.write(data);
        f.flush();
        ok
    });
    if written && rename_replace(&tmp, path) {
        return true;
    }
    delete_file(&tmp);
    File::create(path).is_some_and(|mut f| {
        let ok = f.write(data);
        f.flush();
        ok
    })
}

/// One entry of a folder listing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DirEntry {
    pub name: alloc::string::String,
    pub is_dir: bool,
    pub size: u64,
    /// Last-write time (a Windows `FILETIME`: 100 ns units).
    pub modified: u64,
}

/// The entries of the folder `dir` (`.` and `..` left out). `None` if it can't be listed.
pub fn list_dir(dir: &WidePath) -> Option<Vec<DirEntry>> {
    let first = opt_imp!("FindFirstFileW": fn(*const u16, *mut u8) -> Handle)?;
    let next = opt_imp!("FindNextFileW": fn(Handle, *mut u8) -> i32)?;
    let close = opt_imp!("FindClose": fn(Handle) -> i32)?;
    let mut pattern: Vec<u16> = dir.units().to_vec();
    if !matches!(pattern.last(), Some(&c) if c == b'\\' as u16 || c == b'/' as u16) {
        pattern.push(b'\\' as u16);
    }
    pattern.extend("*".encode_utf16());
    pattern.push(0);
    // WIN32_FIND_DATAW: attributes (0), last write low (20) and high (24), size high (28) and low
    // (32), name (44, 260 units); 592 bytes.
    let mut data = [0u8; 640];
    let h = unsafe { first(pattern.as_ptr(), data.as_mut_ptr()) };
    if h as isize == INVALID_HANDLE || h.is_null() {
        return None;
    }
    let mut out = Vec::new();
    loop {
        let rd = |o: usize| u32::from_le_bytes([data[o], data[o + 1], data[o + 2], data[o + 3]]);
        let units: Vec<u16> = (0..260)
            .map(|i| u16::from_le_bytes([data[44 + 2 * i], data[45 + 2 * i]]))
            .take_while(|&c| c != 0)
            .collect();
        let name = alloc::string::String::from_utf16_lossy(&units);
        if name != "." && name != ".." {
            out.push(DirEntry {
                name,
                is_dir: rd(0) & ATTRIBUTE_DIRECTORY != 0,
                size: ((rd(28) as u64) << 32) | rd(32) as u64,
                modified: ((rd(24) as u64) << 32) | rd(20) as u64,
            });
        }
        if unsafe { next(h, data.as_mut_ptr()) } == 0 || out.len() >= 4096 {
            break;
        }
    }
    unsafe { close(h) };
    Some(out)
}

/// `(size, last-write time)` of the file at `path` (no wildcards), `None` if it doesn't exist.
pub fn file_stamp(path: &WidePath) -> Option<(u64, u64)> {
    let first = opt_imp!("FindFirstFileW": fn(*const u16, *mut u8) -> Handle)?;
    let close = opt_imp!("FindClose": fn(Handle) -> i32)?;
    let mut data = [0u8; 640];
    let h = unsafe { first(path.0.as_ptr(), data.as_mut_ptr()) };
    if h as isize == INVALID_HANDLE || h.is_null() {
        return None;
    }
    unsafe { close(h) };
    let rd = |o: usize| u32::from_le_bytes([data[o], data[o + 1], data[o + 2], data[o + 3]]) as u64;
    Some(((rd(28) << 32) | rd(32), (rd(24) << 32) | rd(20)))
}

// --- Loading DLLs ----------------------------------------------------------------------------------

/// Loads the DLL at `path` with the game's own `LoadLibraryExW` (or, failing that and if `ansi` is
/// given, `LoadLibraryExA` with that ANSI path), and returns its base address. The system loader
/// maps it, applies its relocations and registers its unwind data; a Z-ROX mod image has no imports
/// and no entry point, so nothing of it runs. `None` if it couldn't be loaded, or the game imports
/// neither function. Used by hot reload (`zrox::hot`); there is no way to unload a DLL again.
pub fn load_library(path: &WidePath, ansi: Option<&[u8]>) -> Option<usize> {
    if let Some(f) = opt_imp!("LoadLibraryExW": fn(*const u16, usize, u32) -> usize) {
        let m = unsafe { f(path.0.as_ptr(), 0, 0) };
        if m != 0 {
            return Some(m);
        }
    }
    let a = ansi?;
    let f = opt_imp!("LoadLibraryExA": fn(*const u8, usize, u32) -> usize)?;
    let mut z = a.to_vec();
    z.push(0);
    let m = unsafe { f(z.as_ptr(), 0, 0) };
    (m != 0).then_some(m)
}

// --- Process-wide memory ---------------------------------------------------------------------------

const MEM_COMMIT: u32 = 0x1000;
const MEM_RESERVE: u32 = 0x2000;
const PAGE_READWRITE: u32 = 0x04;

/// Commits `size` bytes of zeroed read-write memory at exactly `addr`. `false` if that range is
/// taken (by anything) or the game imports no `VirtualAlloc`.
pub fn alloc_at(addr: usize, size: usize) -> bool {
    let Some(f) = opt_imp!("VirtualAlloc": fn(usize, usize, u32, u32) -> usize) else { return false };
    unsafe { f(addr, size, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE) == addr }
}

/// What the OS says about the page at `addr`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Region {
    pub base: usize,
    pub size: usize,
    pub committed: bool,
    /// Page protection (`PAGE_*`).
    pub protect: u32,
}

impl Region {
    pub fn readable(&self) -> bool {
        self.committed && self.protect & 0x100 == 0 && self.protect & 0xEE != 0
    }
    pub fn writable(&self) -> bool {
        self.committed && self.protect & 0x100 == 0 && self.protect & 0xCC != 0
    }
    pub fn executable(&self) -> bool {
        self.committed && self.protect & 0x100 == 0 && self.protect & 0xF0 != 0
    }
}

/// The region `addr` lies in (`VirtualQueryEx` on this process).
pub fn query(addr: usize) -> Option<Region> {
    let q = opt_imp!("VirtualQueryEx": fn(Handle, usize, *mut u8, usize) -> usize)?;
    let me = opt_imp!("GetCurrentProcess": fn() -> Handle)?;
    // MEMORY_BASIC_INFORMATION: base (0), region size (24), state (32), protect (36); 48 bytes.
    let mut m = [0u8; 48];
    if unsafe { q(me(), addr, m.as_mut_ptr(), m.len()) } < 40 {
        return None;
    }
    let u64_at = |o: usize| u64::from_le_bytes(m[o..o + 8].try_into().unwrap_or([0; 8]));
    let u32_at = |o: usize| u32::from_le_bytes(m[o..o + 4].try_into().unwrap_or([0; 4]));
    Some(Region {
        base: u64_at(0) as usize,
        size: u64_at(24) as usize,
        committed: u32_at(32) == MEM_COMMIT,
        protect: u32_at(36),
    })
}

// --- Readable memory, asked cheaply (CGBJ C3STALL) ------------------------------------------------
//
// CGBJ C3STALL (docs/topics/zrox.md "Memory checks under larp (C3STALL)"): [`query`] costs about
// 2 ms in the title's big pools under larp (the kernel walks the page tables to the region's end).
// The body shape keeper checks its chain every 1.5 s inside the cheat-input job the title's main
// thread waits for: the play of 2026-12-07 had 64 world frames of 300-545 ms, and three of the four
// whose stacks were saved stood in `VirtualQueryEx` under `bodyshape` (`store_of`). [`readable`]
// asks the working set about the range's own pages instead (one call per 16 pages, no walk) and
// falls back to [`query`] only for a page that is not resident.

/// Checks answered from the working set, by a region query, and the queries' microseconds (total,
/// longest), since [`take_read_checks`] last took them.
static READ_CHECKS: [core::sync::atomic::AtomicU64; 4] = [const { core::sync::atomic::AtomicU64::new(0) }; 4];

/// What [`readable`] did since the last call: checks answered from the working set, checks that
/// needed a region query, the queries' total and longest microseconds.
pub fn take_read_checks() -> [u64; 4] {
    use core::sync::atomic::Ordering::Relaxed;
    [0, 1, 2, 3].map(|i| READ_CHECKS[i].swap(0, Relaxed))
}

/// Pages [`readable`] asks the working set about at most; a longer range takes a region query.
const RESIDENT_PAGES_MOST: usize = 256;
const PAGE: usize = 0x1000;

/// Whether `len` bytes at `addr` (at least one) can be read now: every page resident and readable
/// in the working set, else (a page paged out or never touched, the working set not askable) the
/// region holding `addr` committed, readable and reaching `addr + len`, as [`query`] says.
pub fn readable(addr: usize, len: usize) -> bool {
    use core::sync::atomic::Ordering::Relaxed;
    // The first 64 KiB are never mapped on Windows.
    let Some(end) = addr.checked_add(len.max(1)) else { return false };
    if addr < 0x10000 {
        return false;
    }
    if resident_readable(addr, end) {
        READ_CHECKS[0].fetch_add(1, Relaxed);
        return true;
    }
    let from = clock_us();
    let ok = query(addr).is_some_and(|r| r.readable() && end <= r.base.saturating_add(r.size));
    let us = clock_us().saturating_sub(from);
    READ_CHECKS[1].fetch_add(1, Relaxed);
    READ_CHECKS[2].fetch_add(us, Relaxed);
    READ_CHECKS[3].fetch_max(us, Relaxed);
    ok
}

/// The clock where the game's imports are linked (0 in host tests, which have none).
fn clock_us() -> u64 {
    if crate::link::is_linked() {
        now_us()
    } else {
        0
    }
}

/// `QueryWorkingSetEx` (`K32QueryWorkingSetEx`), found once in the process's loaded system DLLs
/// (the title imports none of its kind).
fn working_set_ex() -> Option<unsafe extern "system" fn(Handle, *mut c_void, u32) -> i32> {
    use core::sync::atomic::{AtomicUsize, Ordering::Relaxed};
    static F: AtomicUsize = AtomicUsize::new(0);
    let mut f = F.load(Relaxed);
    if f == 0 {
        // SAFETY: walks the loaded modules' export tables (`crate::win32`).
        let found = unsafe {
            crate::win32::resolve_proc("kernel32.dll", "K32QueryWorkingSetEx")
                .or_else(|| crate::win32::resolve_proc("kernelbase.dll", "K32QueryWorkingSetEx"))
        };
        f = found.map_or(1, |p| p as usize);
        F.store(f, Relaxed);
    }
    // SAFETY: the system's `K32QueryWorkingSetEx(HANDLE, PVOID, DWORD) -> BOOL`.
    (f > 1).then(|| unsafe { core::mem::transmute::<usize, unsafe extern "system" fn(Handle, *mut c_void, u32) -> i32>(f) })
}

/// Whether every page of `addr..end` is in the working set with a readable protection.
fn resident_readable(addr: usize, end: usize) -> bool {
    let first = addr & !(PAGE - 1);
    let pages = ((end - 1) & !(PAGE - 1)).wrapping_sub(first) / PAGE + 1;
    if pages > RESIDENT_PAGES_MOST {
        return false;
    }
    let Some(ask) = working_set_ex() else { return false };
    // PSAPI_WORKING_SET_EX_INFORMATION: the page's address, then its attributes.
    let mut entries = [[0usize; 2]; 16];
    let mut done = 0;
    while done < pages {
        let k = (pages - done).min(entries.len());
        for (i, e) in entries[..k].iter_mut().enumerate() {
            *e = [first + (done + i) * PAGE, 0];
        }
        // The current process's pseudo handle is -1.
        // SAFETY: `k` entries of 16 bytes, filled in by the system.
        if unsafe { ask(usize::MAX as Handle, entries.as_mut_ptr().cast(), (k * 16) as u32) } == 0 {
            return false;
        }
        if !entries[..k].iter().all(|e| page_readable(e[1])) {
            return false;
        }
        done += k;
    }
    true
}

/// A page's working-set attributes (`PSAPI_WORKING_SET_EX_BLOCK`): valid (bit 0), and while
/// valid its protection (bits 4-14) readable as [`Region::readable`] counts it. A guard page is
/// never valid.
pub fn page_readable(attributes: usize) -> bool {
    let protect = ((attributes >> 4) & 0x7FF) as u32;
    attributes & 1 != 0 && protect & 0x100 == 0 && protect & 0xEE != 0
}

/// CGBJ C3STALL: [`readable`] on this process's own pages (host tests have no game imports, so a
/// region query answers nothing: what is true here came from the working set).
#[cfg(all(test, target_os = "windows", target_arch = "x86_64"))]
mod readable_tests {
    use super::*;

    const NOACCESS: u32 = 0x01;
    const READONLY: u32 = 0x02;
    const RELEASE: u32 = 0x8000;

    #[test]
    fn the_working_sets_bits_read_as_a_regions_protection() {
        let valid = |protect: usize| 1 | protect << 4;
        assert!(page_readable(valid(0x04)), "read-write");
        assert!(page_readable(valid(0x20)), "execute-read");
        assert!(page_readable(valid(0x02 | 0x200)), "read-only, no cache");
        assert!(!page_readable(valid(0x01)), "no access");
        assert!(!page_readable(valid(0x10)), "execute only");
        assert!(!page_readable(0x04 << 4), "not resident");
    }

    #[test]
    fn touched_pages_answer_from_the_working_set_and_others_never_do() {
        type Alloc = unsafe extern "system" fn(*const c_void, usize, u32, u32) -> *mut c_void;
        type Protect = unsafe extern "system" fn(*const c_void, usize, u32, *mut u32) -> i32;
        type Free = unsafe extern "system" fn(*mut c_void, usize, u32) -> i32;
        struct Api {
            virtual_alloc: Alloc,
            virtual_protect: Protect,
            virtual_free: Free,
        }
        // SAFETY: kernel32's exports from the PEB, with their documented signatures.
        let api = unsafe {
            let at = |name: &str| crate::win32::resolve_proc("kernel32.dll", name).expect(name) as usize;
            Api {
                virtual_alloc: core::mem::transmute::<usize, Alloc>(at("VirtualAlloc")),
                virtual_protect: core::mem::transmute::<usize, Protect>(at("VirtualProtect")),
                virtual_free: core::mem::transmute::<usize, Free>(at("VirtualFree")),
            }
        };
        // SAFETY: plain allocations of this test, released at its end.
        unsafe {
            let base = (api.virtual_alloc)(core::ptr::null(), 4 * PAGE, MEM_RESERVE, PAGE_READWRITE) as usize;
            assert_ne!(base, 0);
            // Pages 0-2 committed; page 3 only reserved.
            assert_ne!((api.virtual_alloc)(base as *const c_void, 3 * PAGE, MEM_COMMIT, PAGE_READWRITE) as usize, 0);
            // Pages 0 and 1 touched (resident); page 2 committed but never touched.
            (base as *mut u8).write_volatile(1);
            ((base + PAGE) as *mut u8).write_volatile(1);
            let before = take_read_checks();
            assert!(readable(base + 8, 16), "a touched page");
            assert!(readable(base + PAGE - 8, 16), "across two touched pages");
            let fast = take_read_checks()[0];
            assert!(fast >= 2, "both from the working set ({before:?}, then {fast})");
            assert!(!readable(base + 2 * PAGE, 16), "never touched: not resident, left to the region query");
            assert!(!readable(base + 3 * PAGE, 16), "reserved only");
            assert!(!readable(base + PAGE, 2 * PAGE), "a range reaching an untouched page");
            let mut old = 0u32;
            assert_ne!((api.virtual_protect)(base as *const c_void, PAGE, NOACCESS, &mut old), 0);
            assert!(!readable(base + 8, 16), "no access");
            assert_ne!((api.virtual_protect)(base as *const c_void, PAGE, READONLY, &mut old), 0);
            // Read once: the page may have left the working set while it had no access.
            let _ = (base as *const u8).read_volatile();
            assert!(readable(base + 8, 16), "read-only");
            assert!(!readable(0x8000, 16), "the first 64 KiB");
            assert!(!readable(usize::MAX - 4, 16), "past the address space");
            assert!(!readable(base, (RESIDENT_PAGES_MOST + 1) * PAGE), "longer than the working set is asked for");
            (api.virtual_free)(base as *mut c_void, 0, RELEASE);
        }
    }
}
