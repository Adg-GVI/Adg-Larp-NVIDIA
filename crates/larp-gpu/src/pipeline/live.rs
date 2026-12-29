//! C3LIVE: programs left out of the frame, or put in place of others, while the game runs (docs/topics/live.md "Switches while it runs"). A
//! dev build's alone. In a file of its own under `make`: the index of finished pipelines is keyed to the text of
//! `pipeline.rs` and `host.rs` (`super::ready` `tag`), and a line more there has every player's pipelines looked at anew.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, OnceLock, PoisonError, RwLock};

use super::super::{SHADERS, Shader, Translated, pipeline};
use super::HostPipeline;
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
}
static OTHERS: RwLock<Vec<Other>> = RwLock::new(Vec::new());
static ANY_OTHER: AtomicBool = AtomicBool::new(false);
/// The host pipelines made with it, by the one each stands in for (`None`: refused), and how often one was set.
static MADE: RwLock<Option<HashMap<usize, Option<&'static HostPipeline>>>> = RwLock::new(None);
static SET: AtomicU64 = AtomicU64::new(0);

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
    if let Some(dxil) = dxil {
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
        others.push(Other { stage: of.stage, hash: of.hash.clone(), shader });
    } else {
        others.retain(|o| o.hash != hash || o.stage != stage);
    }
    // (Each is made anew at its next draw. The ones made stay for the lists that still name them.)
    *MADE.write().unwrap_or_else(PoisonError::into_inner) = None;
    SET.store(0, Relaxed);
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
    let made = MADE.read().unwrap_or_else(PoisonError::into_inner);
    (SET.load(Relaxed), made.as_ref().map_or(0, |m| m.values().filter(|p| p.is_none()).count()))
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

    /// The pipeline to set where the title's `this` would set `p`, if one of its programs has other code now. (Not for a
    /// quad mask variant, whose pixel program is another translation.)
    pub(crate) fn other_for(p: &HostPipeline, this: This) -> Option<&'static HostPipeline> {
        use windows::core::Interface;
        if !ANY_OTHER.load(Relaxed) || this.is_null() {
            return None;
        }
        let key = p.pso.as_raw() as usize;
        if let Some(made) = MADE.read().unwrap_or_else(PoisonError::into_inner).as_ref().and_then(|m| m.get(&key).copied()) {
            SET.fetch_add(u64::from(made.is_some()), Relaxed);
            return made;
        }
        let title = pipeline(this);
        let same = title.host.made().is_some_and(|own| own.pso.as_raw() == p.pso.as_raw());
        let shaders: Vec<Arc<Shader>> = {
            let others = OTHERS.read().unwrap_or_else(PoisonError::into_inner);
            let other = |s: &Arc<Shader>| others.iter().find(|o| o.hash == s.hash && o.stage == s.stage).map(|o| o.shader.clone());
            if !same || !title.shaders.iter().any(|s| other(s).is_some()) {
                return None;
            }
            title.shaders.iter().map(|s| other(s).unwrap_or_else(|| s.clone())).collect()
        };
        let made = HostPipeline::new(&shaders, title.host.graphics.as_deref(), false);
        let fits = made.as_ref().is_some_and(|m| m.root.as_raw() == p.root.as_raw());
        match &made {
            Some(_) if fits => tracing::info!(?shaders, "live: a pipeline with other code is made"),
            Some(_) => tracing::error!(?shaders, "live: other code has another root signature: not used"),
            None => tracing::error!(?shaders, "live: a pipeline with other code could not be made (are its bindings the program's own?)"),
        }
        let made: Option<&'static HostPipeline> = made.filter(|_| fits).map(|m| &*Box::leak(Box::new(m)));
        MADE.write().unwrap_or_else(PoisonError::into_inner).get_or_insert_with(HashMap::new).insert(key, made);
        made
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

    pub(crate) fn live_save(hash: &str, folder: &std::path::Path) -> Result<&'static str, String> {
        save(hash, folder)
    }

    pub(crate) fn live_known() -> String {
        known()
    }
}
