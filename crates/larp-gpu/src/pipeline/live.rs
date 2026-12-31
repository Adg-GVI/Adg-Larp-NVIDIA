//! C3LIVE: programs left out of the frame, or put in place of others, while the game runs (docs/topics/live.md "Switches while it runs"). A
//! dev build's alone. In a file of its own under `make`: the index of finished pipelines is keyed to the text of
//! `pipeline.rs` and `host.rs` (`super::ready` `tag`), and a line more there has every player's pipelines looked at anew.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, OnceLock, PoisonError, RwLock};

use super::super::{SHADERS, Shader, Translated, pipeline};
use super::{HostPipeline, Pending};
use crate::object::This;

/// The programs left out now, and how many draws, dispatches and indirect calls that took since they were named.
static OUT: RwLock<Vec<String>> = RwLock::new(Vec::new());
static ANY_OUT: AtomicBool = AtomicBool::new(false);
static LEFT: AtomicU64 = AtomicU64::new(0);

/// A program with other code: the shader in place of the title's.
struct Other {
    stage: &'static str,
    hash: String,
    shader: Arc<Shader>,
    /// C3HUNT: binds of it, since the last change, in a variant of its pipeline (a quad's sample mask, a second form), which
    /// keeps its own code.
    variants: AtomicU64,
}
static OTHERS: RwLock<Vec<Other>> = RwLock::new(Vec::new());
static ANY_OTHER: AtomicBool = AtomicBool::new(false);
/// C3HUNT: what stands for a host pipeline of the title's, one of whose programs has other code. It is made on a thread of its
/// own while the frame goes on with the title's: the driver takes up to seconds (2,797 ms for `df11dcd012cd7382` in c3hunt30), and
/// a frame that waited for it was half a second in which nothing was drawn, told as "no draw of it in this view".
struct Stand {
    /// Which making it is of: one taken back meanwhile is put nowhere.
    serial: u64,
    /// The programs of the title's pipeline.
    hashes: Vec<String>,
    /// Kept, so that no other pipeline comes to its address.
    _of: Arc<Pending>,
    is: Is,
    /// How often it was set since the last change.
    set: AtomicU64,
}
#[derive(Clone, Copy)]
enum Is {
    Making,
    Refused,
    Made(&'static HostPipeline),
}
/// By the pipeline each stands in for. (Taken after [`OTHERS`] where both are.)
static STANDS: RwLock<Option<HashMap<usize, Stand>>> = RwLock::new(None);

/// A making begins for the pipeline at `key`: its number; none if it stands there already.
fn begin(key: usize, hashes: Vec<String>, of: Arc<Pending>) -> Option<u64> {
    static SERIAL: AtomicU64 = AtomicU64::new(1);
    let mut stands = STANDS.write().unwrap_or_else(PoisonError::into_inner);
    let stands = stands.get_or_insert_with(HashMap::new);
    if stands.contains_key(&key) {
        return None;
    }
    let serial = SERIAL.fetch_add(1, Relaxed);
    stands.insert(key, Stand { serial, hashes, _of: of, is: Is::Making, set: AtomicU64::new(0) });
    Some(serial)
}

/// Give a pipeline a permanent address only if it can still be set on a list.
fn finish(key: usize, serial: u64, accept: impl FnOnce() -> Is) -> bool {
    let mut stands = STANDS.write().unwrap_or_else(PoisonError::into_inner);
    let stand = stands.as_mut().and_then(|all| all.get_mut(&key)).filter(|s| s.serial == serial);
    let Some(stand) = stand else { return false };
    stand.is = accept();
    true
}

/// The code of program `hash` changes: what was made or is being made with it stands no more, and the counts begin anew. (The
/// ones made stay for the lists that still name them.)
fn forget(hash: &str) {
    let mut stands = STANDS.write().unwrap_or_else(PoisonError::into_inner);
    let stands = stands.get_or_insert_with(HashMap::new);
    stands.retain(|_, s| !s.hashes.iter().any(|h| h == hash));
    stands.values().for_each(|s| s.set.store(0, Relaxed));
}

/// Makes the pipeline of `shaders` that stands for the one at `key`.
fn make(key: usize, serial: u64, shaders: &[Arc<Shader>], of: &Pending) {
    use windows::core::Interface;
    let began = std::time::Instant::now();
    let made = HostPipeline::new(shaders, of.graphics.as_deref(), false);
    let ms = began.elapsed().as_millis() as u64;
    let fits = made.as_ref().zip(of.made()).is_some_and(|(m, own)| m.root.as_raw() == own.root.as_raw());
    match &made {
        Some(_) if fits => tracing::info!(?shaders, ms, "live: a pipeline with other code is made"),
        Some(_) => tracing::error!(?shaders, "live: other code has another root signature: not used"),
        None => tracing::error!(?shaders, "live: a pipeline with other code could not be made (are its bindings the program's own?)"),
    }
    let accept = || made.filter(|_| fits).map_or(Is::Refused, |m| Is::Made(Box::leak(Box::new(m))));
    if !finish(key, serial, accept) {
        tracing::info!(?shaders, "live: its code was changed again meanwhile: not used");
    }
}

/// Leaves out the draws and dispatches of every pipeline with one of these programs from here on; none: all run again.
/// How many calls that had taken until now.
pub(super) fn leave_out(hashes: Vec<String>) -> u64 {
    let mut out = OUT.write().unwrap_or_else(PoisonError::into_inner);
    ANY_OUT.store(!hashes.is_empty(), Relaxed);
    *out = hashes;
    LEFT.swap(0, Relaxed)
}

/// Puts `dxil`, compiled code with the bindings of the program's own, in the place of program `hash` of `stage`; `None`: its
/// own again. An error: there is no such program.
pub(super) fn put(hash: &str, stage: &str, dxil: Option<Vec<u8>>) -> Result<(), String> {
    let mut others = OTHERS.write().unwrap_or_else(PoisonError::into_inner);
    tracing::info!(stage, hash, bytes = dxil.as_ref().map_or(0, Vec::len), "live: other code is asked for (0: its own again)");
    if let Some(dxil) = dxil {
        crate::shader_replace::check_room_program(hash, &dxil)?;
        tracing::info!(stage, hash, blake3 = %blake3::hash(&dxil).to_hex(), "live: replacement bytecode");
        let of = {
            let all = SHADERS.lock().unwrap_or_else(PoisonError::into_inner);
            all.as_ref().and_then(|all| all.values().find(|s| s.hash == hash && s.stage == stage).cloned())
        };
        let of = of.ok_or_else(|| format!("no program {stage} {hash} has been met in this run"))?;
        let own = of.translated().ok_or("the program does not translate: nothing to take its bindings from")?;
        let mut host = own.host.clone();
        host.dxil = dxil;
        let new = Translated { host, used: own.used.clone(), replaced: true, ..*own };
        let translated = OnceLock::new();
        let _ = translated.set(Some(new));
        let shader = Arc::new(Shader {
            stage: of.stage,
            hash: of.hash.clone(),
            container: of.container.clone(),
            translated,
            quad: OnceLock::new(),
            masks: OnceLock::new(),
            raw: false,
        });
        others.retain(|o| o.hash != hash || o.stage != stage);
        others.push(Other { stage: of.stage, hash: of.hash.clone(), shader, variants: AtomicU64::new(0) });
    } else {
        others.retain(|o| o.hash != hash || o.stage != stage);
    }
    // (Each is made anew at its next draw.)
    forget(hash);
    others.iter().for_each(|o| o.variants.store(0, Relaxed));
    ANY_OTHER.store(!others.is_empty(), Relaxed);
    Ok(())
}

/// The code of program `hash` into `folder`: `<hash>.<stage>.dxil` as the card runs it now (a replacement's where it has one) and
/// `<hash>.<stage>.cdxil` as the title gave it. Its stage.
pub(super) fn save(hash: &str, folder: &std::path::Path) -> Result<&'static str, String> {
    let of = {
        let all = SHADERS.lock().unwrap_or_else(PoisonError::into_inner);
        all.as_ref().and_then(|all| all.values().find(|s| s.hash == hash).cloned())
    };
    let of = of.ok_or_else(|| format!("no program {hash} has been met in this run"))?;
    let write = |kind: &str, bytes: &[u8]| {
        let file = folder.join(format!("{hash}.{}.{kind}", of.stage));
        std::fs::write(&file, bytes).map_err(|e| format!("{}: {e}", file.display()))
    };
    write("cdxil", &of.container)?;
    write("dxil", &of.translated().ok_or("the program does not translate")?.host.dxil)?;
    Ok(of.stage)
}

/// How often a pipeline with other code was set since the last change, and those of them that could not be made.
pub(super) fn put_counts() -> (u64, usize) {
    let stands = STANDS.read().unwrap_or_else(PoisonError::into_inner);
    let all = || stands.iter().flat_map(HashMap::values);
    (all().map(|s| s.set.load(Relaxed)).sum(), all().filter(|s| matches!(s.is, Is::Refused)).count())
}

/// C3HUNT: the same for one program: how often its pipelines were set, how many were refused, how many are being made, and its
/// binds in a variant, which keeps its own code.
fn counts_of(hash: &str, variants: u64) -> [u64; 4] {
    let stands = STANDS.read().unwrap_or_else(PoisonError::into_inner);
    let mut out = [0, 0, 0, variants];
    for s in stands.iter().flat_map(HashMap::values).filter(|s| s.hashes.iter().any(|h| h == hash)) {
        out[0] += s.set.load(Relaxed);
        out[1] += u64::from(matches!(s.is, Is::Refused));
        out[2] += u64::from(matches!(s.is, Is::Making));
    }
    out
}

/// C3HUNT: [`counts_of`] each program with other code.
pub(super) fn put_each() -> Vec<(String, [u64; 4])> {
    let others = OTHERS.read().unwrap_or_else(PoisonError::into_inner);
    others.iter().map(|o| (o.hash.clone(), counts_of(&o.hash, o.variants.load(Relaxed)))).collect()
}

/// What is known of each program met: `stage hash replaced buffers address images threads`, a line each.
pub(super) fn known() -> String {
    use std::fmt::Write;
    let all: Vec<Arc<Shader>> = {
        let all = SHADERS.lock().unwrap_or_else(PoisonError::into_inner);
        all.iter().flat_map(|all| all.values().cloned()).collect()
    };
    let mut out = String::new();
    for s in all {
        // (Those translated already: the others drew nothing yet.)
        let Some(Some(t)) = s.translated.get() else { continue };
        let threads = t.threads.map_or_else(|| "-".to_owned(), |[x, y, z]| format!("{x}x{y}x{z}"));
        let flags = [t.replaced, t.stores, t.stores_by_address, t.stores_images].map(|b| if b { '1' } else { '0' });
        let _ = writeln!(out, "{} {} {} {} {} {} {threads}", s.stage, s.hash, flags[0], flags[1], flags[2], flags[3]);
    }
    out
}

impl HostPipeline {
    /// Whether the title's pipeline `this` has a program that is left out now.
    pub(crate) fn out_now(this: This) -> bool {
        if !ANY_OUT.load(Relaxed) || this.is_null() {
            return false;
        }
        let out = OUT.read().unwrap_or_else(PoisonError::into_inner);
        pipeline(this).shaders.iter().any(|s| out.contains(&s.hash))
    }

    /// The same at a call that then does not run: counted.
    pub(crate) fn leaves_out(this: This) -> bool {
        let out = Self::out_now(this);
        if out {
            LEFT.fetch_add(1, Relaxed);
        }
        out
    }

    /// The pipeline to set where the title's `this` would set `p`, if one of its programs has other code now and it is made. (Not
    /// for a quad mask variant, whose pixel program is another translation, nor for a second form: counted.)
    pub(crate) fn other_for(p: &HostPipeline, this: This) -> Option<&'static HostPipeline> {
        use windows::core::Interface;
        if !ANY_OTHER.load(Relaxed) || this.is_null() {
            return None;
        }
        let key = p.pso.as_raw() as usize;
        {
            let stands = STANDS.read().unwrap_or_else(PoisonError::into_inner);
            if let Some(stand) = stands.as_ref().and_then(|all| all.get(&key)) {
                let Is::Made(made) = stand.is else { return None };
                stand.set.fetch_add(1, Relaxed);
                return Some(made);
            }
        }
        let title = pipeline(this);
        let same = title.host.made().is_some_and(|own| own.pso.as_raw() == p.pso.as_raw());
        // (Held until the making has begun: [`put`] takes back what it began with.)
        let others = OTHERS.read().unwrap_or_else(PoisonError::into_inner);
        let other = |s: &Arc<Shader>| others.iter().find(|o| o.hash == s.hash && o.stage == s.stage);
        if !same || !title.shaders.iter().any(|s| other(s).is_some()) {
            title.shaders.iter().filter_map(other).for_each(|o| {
                o.variants.fetch_add(1, Relaxed);
            });
            return None;
        }
        let shaders: Vec<Arc<Shader>> = title.shaders.iter().map(|s| other(s).map_or_else(|| s.clone(), |o| o.shader.clone())).collect();
        let of = title.host.clone();
        let serial = begin(key, title.shaders.iter().map(|s| s.hash.clone()).collect(), of.clone())?;
        drop(others);
        if let Err(e) = std::thread::Builder::new().name("live: other code".into()).spawn(move || make(key, serial, &shaders, &of)) {
            tracing::error!(error = %e, "live: no thread to make a pipeline with other code");
            finish(key, serial, || Is::Refused);
        }
        None
    }

    pub(crate) fn live_leave_out(hashes: Vec<String>) -> u64 {
        leave_out(hashes)
    }

    pub(crate) fn live_put(hash: &str, stage: &str, dxil: Option<Vec<u8>>) -> Result<(), String> {
        put(hash, stage, dxil)
    }

    pub(crate) fn live_put_counts() -> (u64, usize) {
        put_counts()
    }

    pub(crate) fn live_put_each() -> Vec<(String, [u64; 4])> {
        put_each()
    }

    pub(crate) fn live_save(hash: &str, folder: &std::path::Path) -> Result<&'static str, String> {
        save(hash, folder)
    }

    pub(crate) fn live_known() -> String {
        known()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// C3HUNT: one that is being made counts as that and is not set; one whose code was changed again meanwhile is put nowhere;
    /// a change of another program leaves it alone.
    #[test]
    fn a_pipeline_that_comes_late_is_not_put_in_place() {
        let of = || Arc::new(Pending::new(Vec::new(), None));
        let names = |h: &str| vec!["c3hunt-test-vertex".to_owned(), h.to_owned()];
        let (a, b, key) = ("c3hunt-test-a", "c3hunt-test-b", usize::MAX);
        let first = begin(key, names(a), of()).expect("nothing stands there");
        assert_eq!(begin(key, names(a), of()), None, "one making at a time");
        let second = begin(key - 1, names(b), of()).expect("another pipeline");
        assert_eq!((counts_of(a, 0), counts_of(b, 7)), ([0, 0, 1, 0], [0, 0, 1, 7]));
        forget(a);
        assert_eq!(counts_of(a, 0), [0; 4]);
        assert!(!finish(key, first, || panic!("retained a cancelled pipeline")));
        assert_eq!((counts_of(a, 0), counts_of(b, 0)), ([0; 4], [0, 0, 1, 0]));
        // Asked for again, and the first making ends after that.
        let again = begin(key, names(a), of()).expect("it was forgotten");
        assert!(!finish(key, first, || panic!("retained the old pipeline")) && finish(key, again, || Is::Refused));
        assert_eq!(counts_of(a, 0), [0, 1, 0, 0]);
        // The program both share.
        assert_eq!(counts_of("c3hunt-test-vertex", 0), [0, 1, 1, 0]);
        forget("c3hunt-test-vertex");
        assert!(!finish(key - 1, second, || Is::Refused));
    }
}
