//! C3COLD (docs/topics/pipelines.md "The warm start"): which of the title's pipelines have
//! their blob on disk, known by the title's own description alone.
//!
//! A pipeline nothing has drawn with is made at the menu for its blob only (`super::make`), and at
//! a start after the first nearly all have one. Finding that out took each pipeline's programs'
//! translations, read from the shader cache, its root signature and a hash over all its code
//! (`super::blobs::name`): about two thirds of the workers' time of a warm start, for pipelines it
//! then left alone.
//!
//! [`FILE`] keeps the answer: the title pipeline's key (`super::make::key_of`) and the name of its
//! blob, 16 bytes each, behind a tag over all that a name is made from besides the title's
//! description ([`tag`]): the sources that make it, the translator and its settings, the replacement
//! shaders and the host. A file of another tag is not used, and the start finds out as before. An
//! entry counts only while its blob is in the folder ([`load`]). One that is wrong all the same
//! costs a compile at the first draw, never a wrong pipeline: what is drawn with is always looked
//! up by its name.
//!
//! C3LIVE: another build's file is set aside under its own tag, not written over ([`set_aside`]): two lines of work that
//! take turns on one cache both start warm.
//!
//! [`HOST_FILE`] says which host the blobs were made for and since when. A new driver refuses the
//! old one's blobs, so a blob older than that counts as none ([`since`]): the pipelines are then
//! made anew at the menu, and not one by one at their first draws.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime};

const FILE: &str = "ready-pipelines.bin";
const TAG: &[u8; 8] = b"VICREDY1";
const HOST_FILE: &str = "host.txt";
/// How many other builds' files are kept.
const ASIDE_MOST: usize = 6;

type Half = [u8; 16];

/// The title pipelines' keys with their blobs' names; `None` until [`load`].
static KNOWN: Mutex<Option<HashMap<Half, Half>>> = Mutex::new(None);
/// [`KNOWN`] has what the file lacks.
static CHANGED: AtomicBool = AtomicBool::new(false);
/// Pipelines [`has`] found.
static HITS: AtomicU64 = AtomicU64::new(0);

/// The 16 bytes of 32 hex digits.
fn half(hex: &str) -> Option<Half> {
    let mut out = [0u8; 16];
    if hex.len() != 32 || !hex.is_ascii() {
        return None;
    }
    for (i, b) in out.iter_mut().enumerate() {
        *b = u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).ok()?;
    }
    Some(out)
}

/// The host the blobs are for, as text: the adapter and its driver's version. `None` if it is not
/// to be had.
fn host_text() -> Option<&'static str> {
    use windows::Win32::Graphics::Dxgi::IDXGIDevice;
    use windows::core::Interface;
    static TEXT: OnceLock<Option<String>> = OnceLock::new();
    TEXT.get_or_init(|| {
        let adapter = crate::host::host()?.adapter.as_ref()?;
        // SAFETY: plain queries of a live adapter.
        let (desc, driver) = unsafe { (adapter.GetDesc().ok()?, adapter.CheckInterfaceSupport(&IDXGIDevice::IID).ok()?) };
        Some(format!(
            "vendor {:04x} device {:04x} subsystem {:08x} revision {:02x} driver {}.{}.{}.{}",
            desc.VendorId,
            desc.DeviceId,
            desc.SubSysId,
            desc.Revision,
            driver >> 48 & 0xffff,
            driver >> 32 & 0xffff,
            driver >> 16 & 0xffff,
            driver & 0xffff
        ))
    })
    .as_deref()
}

/// What [`HOST_FILE`] holds: the host, then the seconds since 1970 its blobs begin at.
fn parse_host(text: &str) -> Option<(&str, u64)> {
    let mut lines = text.lines();
    Some((lines.next()?, lines.next()?.trim().parse().ok()?))
}

/// The host file of `dir` for the host `now`, at `at`: since when its blobs count, and whether the
/// file was written. A folder with no such file keeps its blobs (they are from before the file).
fn since_in(dir: &Path, now: &str, at: SystemTime) -> (SystemTime, bool) {
    let path = dir.join(HOST_FILE);
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    let before = parse_host(&text);
    let secs = match before {
        Some((host, since)) if host == now => return (SystemTime::UNIX_EPOCH + Duration::from_secs(since), false),
        Some((host, _)) => {
            tracing::info!(
                before = host,
                now,
                "pipelines: another card or driver than their blobs were made with, they are made anew before the game"
            );
            at.duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs())
        }
        None => 0,
    };
    let written = std::fs::create_dir_all(dir).and_then(|()| std::fs::write(&path, format!("{now}\n{secs}\n")));
    if let Err(e) = written {
        tracing::warn!(error = %e, "pipelines: the host they are made for is not saved");
    }
    (SystemTime::UNIX_EPOCH + Duration::from_secs(secs), true)
}

/// Blobs written before this are another host's. The beginning of time where every blob counts:
/// one host so far, no host to ask, or vkd3d-proton (a folder per host, `super::blobs`).
pub(super) fn since() -> SystemTime {
    static SINCE: OnceLock<SystemTime> = OnceLock::new();
    *SINCE.get_or_init(|| {
        if crate::host::on_wine() || crate::pix::capturing() {
            return SystemTime::UNIX_EPOCH;
        }
        match (super::blobs::dir(), host_text()) {
            (Some(dir), Some(host)) => since_in(dir, host, SystemTime::now()).0,
            _ => SystemTime::UNIX_EPOCH,
        }
    })
}

/// The host took the blob at `path`: one older than [`since`] is this host's after all, and
/// counts from now on.
pub(super) fn accepted(path: &Path) {
    let since = since();
    if since == SystemTime::UNIX_EPOCH {
        return;
    }
    if std::fs::metadata(path).and_then(|m| m.modified()).is_ok_and(|at| at < since) {
        let _ = std::fs::File::options().write(true).open(path).and_then(|f| f.set_modified(SystemTime::now()));
    }
}

/// What a translation depends on besides its program, as `shader_cache`'s `build` has it. Said
/// again here because that file is part of its own answer: any edit of it, were it only to let this
/// one call `build`, has every stored translation made anew (run c3play1: all 19,092).
fn translator(h: &mut blake3::Hasher) {
    use larp_shader::emit;
    for source in larp_shader::sources().iter().copied().chain([include_str!("../shader_cache.rs")]) {
        h.update(blake3::hash(source.as_bytes()).as_bytes());
    }
    crate::descriptor::host::probe_view_limit();
    h.update(&emit::loop_limit().to_le_bytes());
    h.update(&emit::view_heap_limit().to_le_bytes());
    h.update(&emit::view_title_limit().to_le_bytes());
    h.update(&[u8::from(emit::host_uses_wave32())]);
    for name in larp_shader::SWITCHES {
        h.update(name.as_bytes());
        h.update(&[0]);
        h.update(std::env::var_os(name).unwrap_or_default().as_encoded_bytes());
        h.update(&[0]);
    }
    h.update(&emit::shader_opt().to_le_bytes());
}

/// What a blob's name depends on besides the title's description.
fn tag() -> [u8; 32] {
    let mut h = blake3::Hasher::new();
    // The sources a host description and its name are made by, not the program's file: a build
    // that changes none of them keeps the list.
    for source in [
        include_str!("host.rs"),
        include_str!("blobs.rs"),
        include_str!("samplers.rs"),
        include_str!("seed/samplers.txt"),
        include_str!("../pipeline.rs"),
        include_str!("../resource.rs"),
        include_str!("../shader_replace.rs"),
    ] {
        h.update(blake3::hash(source.as_bytes()).as_bytes());
    }
    translator(&mut h);
    h.update(host_text().unwrap_or_default().as_bytes());
    for name in ["LARP_SHADER_REPLACE", "LARP_SHADER_REPLACE_NORT"] {
        h.update(name.as_bytes());
        let Some(dir) = std::env::var_os(name) else { continue };
        let mut files: Vec<String> = std::fs::read_dir(&dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|f| {
                let m = f.metadata().ok()?;
                Some(format!("{:?} {} {:?}", f.file_name(), m.len(), m.modified().ok()))
            })
            .collect();
        files.sort_unstable();
        files.iter().for_each(|f| {
            h.update(f.as_bytes());
        });
    }
    h.update(&[u8::from(crate::nort::off())]);
    *h.finalize().as_bytes()
}

static TAGGED: OnceLock<[u8; 32]> = OnceLock::new();

/// The names of the blobs in `dir` that count: whole by their length, and not before `since`.
fn on_disk(dir: &Path, since: SystemTime) -> HashSet<Half> {
    let next = AtomicU64::new(0);
    let all = Mutex::new(HashSet::new());
    std::thread::scope(|s| {
        for _ in 0..8 {
            s.spawn(|| {
                let mut found = Vec::new();
                loop {
                    let i = next.fetch_add(1, Relaxed);
                    if i > 0xff {
                        break;
                    }
                    let first = format!("{i:02x}");
                    for f in std::fs::read_dir(dir.join(&first)).into_iter().flatten().flatten() {
                        // (On Windows the folder's listing has them: no call per file.)
                        let counts = f.metadata().is_ok_and(|m| {
                            m.len() > super::blobs::HEADER as u64 && m.modified().is_ok_and(|at| at >= since)
                        });
                        if counts && let Some(name) = f.file_name().to_str().and_then(|rest| half(&format!("{first}{rest}"))) {
                            found.push(name);
                        }
                    }
                }
                all.lock().unwrap_or_else(|e| e.into_inner()).extend(found);
            });
        }
    });
    all.into_inner().unwrap_or_else(|e| e.into_inner())
}

/// The entries of a file's bytes behind the tag `tag`; none for another.
fn parse(bytes: &[u8], tag: &[u8; 32]) -> HashMap<Half, Half> {
    let Some(entries) = bytes.strip_prefix(TAG).and_then(|b| b.strip_prefix(tag)) else { return HashMap::new() };
    entries
        .as_chunks::<32>()
        .0
        .iter()
        .map(|e| {
            let (key, name) = e.split_at(16);
            (key.try_into().expect("16 bytes"), name.try_into().expect("16 bytes"))
        })
        .collect()
}

/// The name another build's file is kept under.
fn aside_name(tag: &[u8]) -> String {
    let tag: String = tag.iter().take(8).map(|b| format!("{b:02x}")).collect();
    format!("ready-pipelines.{tag}.bin")
}

/// The entries kept for `tag` in `dir`: the last start's file, else the one set aside.
fn read_for(dir: &Path, tag: &[u8; 32]) -> HashMap<Half, Half> {
    let known = parse(&std::fs::read(dir.join(FILE)).unwrap_or_default(), tag);
    if known.is_empty() { parse(&std::fs::read(dir.join(aside_name(tag))).unwrap_or_default(), tag) } else { known }
}

/// Before [`FILE`] is written for `tag`: another build's goes under its own name, and of those only the newest stay.
fn set_aside(dir: &Path, tag: &[u8; 32]) {
    use std::io::Read;
    let mut head = [0u8; TAG.len() + 32];
    let read = std::fs::File::open(dir.join(FILE)).and_then(|mut f| f.read_exact(&mut head));
    let Some(old) = head.strip_prefix(TAG).filter(|old| read.is_ok() && *old != tag) else { return };
    if std::fs::rename(dir.join(FILE), dir.join(aside_name(old))).is_err() {
        return;
    }
    let mut aside: Vec<_> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|f| f.file_name().to_str().is_some_and(|n| n.len() == aside_name(old).len() && n.starts_with("ready-pipelines.") && n.ends_with(".bin")))
        .filter_map(|f| Some((f.metadata().ok()?.modified().ok()?, f.path())))
        .collect();
    aside.sort();
    for (_, path) in aside.iter().rev().skip(ASIDE_MOST) {
        let _ = std::fs::remove_file(path);
    }
}

/// Reads the file, and keeps of it what is in the blobs' folder. `LARP_PIPELINES_INDEX=0`: none.
pub(super) fn load() {
    let began = Instant::now();
    let Some(dir) = super::blobs::dir() else { return };
    if std::env::var("LARP_PIPELINES_INDEX").is_ok_and(|v| v == "0") {
        tracing::info!("pipelines: each one's blob is looked up by its programs (LARP_PIPELINES_INDEX=0)");
        return;
    }
    let tag = TAGGED.get_or_init(tag);
    let tagged = began.elapsed();
    let mut known = read_for(dir, tag);
    let listed = known.len();
    if listed > 0
        && let Some(entries) = super::blobs::entries()
    {
        let there = on_disk(&entries, since());
        known.retain(|_, name| there.contains(name));
    }
    tracing::info!(
        known = known.len(),
        listed,
        tag_ms = tagged.as_millis() as u64,
        ms = began.elapsed().as_millis() as u64,
        "pipelines: those known to have their blob on disk (none after a change of what makes them, the \
         replacement shaders, the card or its driver)"
    );
    let mut all = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
    // (Noted by workers meanwhile.)
    if let Some(noted) = all.take() {
        known.extend(noted);
    }
    *all = Some(known);
}

/// Whether the title pipeline with `key` is known to have its blob on disk.
pub(super) fn knows(key: &str) -> bool {
    let Some(key) = half(key) else { return false };
    KNOWN.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|k| k.contains_key(&key))
}

/// [`knows`], for one then left alone (counted, [`hits`]).
pub(super) fn has(key: &str) -> bool {
    let has = knows(key);
    if has {
        HITS.fetch_add(1, Relaxed);
    }
    has
}

/// The host pipeline of the title pipeline with `key` has the blob `name` (on disk, or handed to
/// its writers).
pub(super) fn note(key: &str, name: &str) {
    let (Some(key), Some(name)) = (half(key), half(name)) else { return };
    if KNOWN.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new).insert(key, name) != Some(name) {
        CHANGED.store(true, Relaxed);
    }
}

/// Pipelines left alone by [`has`] since the start.
pub(super) fn hits() -> u64 {
    HITS.load(Relaxed)
}

/// Whether the file lacks something.
pub(super) fn waiting() -> bool {
    TAGGED.get().is_some() && CHANGED.load(Relaxed)
}

/// Writes the file if it lacks something: whole, to a temporary name renamed over it.
pub(super) fn save() {
    let (Some(dir), Some(tag)) = (super::blobs::dir(), TAGGED.get()) else { return };
    if !CHANGED.swap(false, Relaxed) {
        return;
    }
    let mut out = [&TAG[..], &tag[..]].concat();
    let count = {
        let known = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
        let Some(known) = known.as_ref() else { return };
        for (key, name) in known {
            out.extend_from_slice(key);
            out.extend_from_slice(name);
        }
        known.len()
    };
    let tmp = dir.join(format!("{FILE}.tmp"));
    set_aside(dir, tag);
    match std::fs::write(&tmp, &out).and_then(|()| std::fs::rename(&tmp, dir.join(FILE))) {
        Ok(()) => tracing::debug!(count, "pipelines: those with their blob on disk are listed for the next start"),
        Err(e) => {
            CHANGED.store(true, Relaxed);
            tracing::warn!(error = %e, "pipelines: the list of those with their blob on disk is not saved");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("larp-ready-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_new_driver_makes_the_old_ones_blobs_count_as_none() {
        let dir = folder("host");
        let at = SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000);
        // A folder from before the file keeps what it has; so does the same host again.
        assert_eq!(since_in(&dir, "card driver 1", at), (SystemTime::UNIX_EPOCH, true));
        assert_eq!(since_in(&dir, "card driver 1", at), (SystemTime::UNIX_EPOCH, false));
        assert_eq!(since_in(&dir, "card driver 2", at), (at, true));
        let later = at + Duration::from_secs(60);
        assert_eq!(since_in(&dir, "card driver 2", later), (at, false), "since it was first seen");

        // Blobs of before, of after, and one cut short within its header.
        let blobs = dir.join("blobs");
        let file = |name: &str, len: usize, secs: i64| {
            let path = blobs.join(&name[..2]).join(&name[2..]);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, vec![1u8; len]).unwrap();
            let at = if secs < 0 { at - Duration::from_secs(60) } else { at + Duration::from_secs(60) };
            std::fs::File::options().write(true).open(&path).unwrap().set_modified(at).unwrap();
        };
        let [old, new, short] = ["00", "a1", "ff"].map(|b| b.repeat(16));
        file(&old, 100, -1);
        file(&new, 100, 1);
        file(&short, 8, 1);
        assert_eq!(on_disk(&blobs, at), HashSet::from([half(&new).unwrap()]));
        assert_eq!(on_disk(&blobs, SystemTime::UNIX_EPOCH).len(), 2);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn another_builds_file_is_set_aside_and_found_again() {
        let dir = folder("aside");
        let file = |tag: u8| [&TAG[..], &[tag; 32], &[tag; 32]].concat();
        let write = |tag: u8| {
            set_aside(&dir, &[tag; 32]);
            std::fs::write(dir.join(FILE), file(tag)).unwrap();
        };
        write(1);
        write(1);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "its own is written over");
        write(2);
        for tag in [1u8, 2] {
            assert_eq!(read_for(&dir, &[tag; 32]), HashMap::from([([tag; 16], [tag; 16])]));
        }
        assert!(read_for(&dir, &[3; 32]).is_empty());
        for tag in 3..20 {
            write(tag);
        }
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1 + ASIDE_MOST);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_file_reads_back_under_its_own_tag_only() {
        let (key, name) = (half(&"12".repeat(16)).unwrap(), half(&"ab".repeat(16)).unwrap());
        let bytes = [&TAG[..], &[7; 32], &key[..], &name[..], &[1, 2, 3]].concat();
        assert_eq!(parse(&bytes, &[7; 32]), HashMap::from([(key, name)]), "a cut entry is left out");
        assert!(parse(&bytes, &[8; 32]).is_empty());
        assert!(parse(b"", &[7; 32]).is_empty());
        assert_eq!(half("not hex"), None);
    }
}
