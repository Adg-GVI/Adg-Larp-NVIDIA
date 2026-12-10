//! Our own compiled shaders in place of the translator's output, chosen by
//! the title program's hash (the binding contract: `shaders/replace/README.md`).
//!
//! The folder ([`folder`]) is `LARP_SHADER_REPLACE=<folder>` when that is
//! set, else the first that exists of `shader-replace` in the executable's
//! folder (a distribution's layout) and `..\..\shader-replace` from it (the
//! build tree: the executable is `target\<target>\<profile>\larp.exe`,
//! and the build compiles the replacements into `target\shader-replace`).
//! `larp run` and `translate` stop at their start, with the folders
//! they looked for, when none is found or it cannot be read ([`open`]):
//! the programs the layer runs are those with their replacements.
//!
//! The folder holds `<hash>.<stage>.dxil`: the 16 hex digits the layer
//! prints for a program, and `vertex`, `pixel`, `compute` or `mesh`. Only
//! the code is replaced: the translation still runs (or comes from the
//! shader cache, which therefore never holds a replacement) and its
//! [`HostShader`] is kept, its `dxil` swapped for the file's bytes. So a
//! replacement binds a subset of what the translation binds; that is
//! checked against the container's `PSV0` at the program's first use.
//!
//! The folder is read once per process, at [`open`]; every file is checked
//! then and a file that is not a usable container is refused with one
//! line. A refused file, or a replacement whose bindings the host does not
//! declare, leaves the translation in place.
//!
//! Beside a container, `<hash>.<stage>.views` declares the structure views
//! the replacement traces with ray queries ([`View`]): what the translation
//! of a program in `sites::TABLE` declares when its walk is substituted, for
//! a program whose walk is not. [`apply`] adds them to the translation's
//! interface. A view declared with `positions` also has its top level's
//! instance array and the pool of the triangles' positions (`crate::rt`) and
//! the counters (`u252`) bound, for the replacement's position reads. A
//! `heap` line says the replacement also traces structures it picks from the
//! view heap by index, which the layer shows in their slots (`crate::rt`
//! "heap slots").
//!
//! A program that does not translate has no interface to take. Its
//! replacement comes with `<hash>.<stage>.interface` ([`Interface`]): the
//! interface is made from the console's layout and that file
//! ([`without_translation`]).
//!
//! CGBJ C3NORT: `<hash>.<stage>.inputs` beside a container gives the replacement views that
//! another program of the frame bound ([`Input`], `docs/topics/ray-tracing-off.md` "Inputs from
//! other programs"): `t<SLOT_INPUTS + k> space1`, each a one-view table the layer makes at the
//! replacement's dispatch from what the source program's table held at its last dispatch.
//! A `counts` line there gives it counters ([`Counts`], "Counters" in the same topic): 64-bit sums
//! it adds to in a buffer of the layer's at `u<SLOT_RT_COUNTS> space1`, logged every 30 s by name
//! with the self-checks its `check` lines state.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};

use larp_shader::emit::sites::{RTAS_VIEWS, SLOT_RT_COUNTS, SLOT_RTAS, USER_RTAS, is_rtas_slot};
use larp_shader::emit::{
    HostShader, ROOT_CBV_SPACE, SAMPLER_SPACE, SLOT_SHIFTS, SLOT_STRIDES, SLOT_TABLES, StaticSampler, USER_DATA_SPACE,
    USER_GROUP_BASE, UserData,
};
use larp_shader::{Container, DxilProgram, FourCC, HwStage, NativeProgram, ResourceType, RootType, ShaderKind};

/// The stages a replacement can be for, as the layer names them.
const STAGES: [(&str, ShaderKind); 4] = [
    ("vertex", ShaderKind::Vertex),
    ("pixel", ShaderKind::Pixel),
    ("compute", ShaderKind::Compute),
    ("mesh", ShaderKind::Mesh),
];

/// The layer's name of a translated program's stage.
pub fn stage_name(stage: HwStage) -> Option<&'static str> {
    match stage {
        HwStage::Vs => Some("vertex"),
        HwStage::Ps => Some("pixel"),
        HwStage::Cs => Some("compute"),
        HwStage::Ms => Some("mesh"),
        _ => None,
    }
}

/// A resource bound by register, as `PSV0` lists it.
#[derive(Debug, Clone, Copy)]
struct Binding {
    /// PSV resource type: 1 sampler, 2 CBV, 3 to 5 SRV (typed, raw,
    /// structured), 6 to 9 UAV (the same, and structured with a counter).
    kind: u32,
    space: u32,
    lower: u32,
    upper: u32,
    /// Whether the resource is a `RaytracingAccelerationStructure` (DXIL
    /// resource kind 16, in the records of `PSV0` version 1 and later; a raw
    /// SRV by its type).
    structure: bool,
}

/// DXIL's resource kind of a `RaytracingAccelerationStructure`.
const KIND_STRUCTURE: u32 = 16;

/// A structure view a replacement declares: the host top level bound at
/// `t<SLOT_RTAS + k> space1` is the one the title's view names that begins
/// at dword `dword` of the descriptor table at root parameter `slot`, as the
/// translation of a substituted walk declares it (`emit::sites`: root SRV
/// `SLOT_RTAS + k` and a user-data dword of kind `USER_RTAS + k` naming the
/// table and dword, which the shader does not read).
///
/// With `positions` (the word after the dword): also the root UAVs
/// `u<SLOT_INSTANCES + k> space1`, the instance array of that top level,
/// `u<SLOT_POOL> space1`, the pool of the bottom levels' copies of their
/// triangles' positions, and `u<SLOT_RT_COUNTS> space1`, the counters the
/// replacement adds to (`crate::rt::POSITION_COUNTS_AT`), all read only but
/// the counters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct View {
    k: u8,
    slot: u8,
    dword: u32,
    positions: bool,
}

impl std::fmt::Display for Binding {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (class, what) = match self.kind {
            4 if self.structure => ('t', "ray-tracing structure"),
            1 => ('s', "sampler"),
            2 => ('b', "constant buffer"),
            3 => ('t', "typed SRV"),
            4 => ('t', "raw SRV"),
            5 => ('t', "structured SRV"),
            6 => ('u', "typed UAV"),
            7 => ('u', "raw UAV"),
            8 => ('u', "structured UAV"),
            9 => ('u', "structured UAV with a counter"),
            _ => ('?', "resource of unknown type"),
        };
        write!(f, "{what} {class}{}", self.lower)?;
        if self.upper != self.lower {
            write!(f, "..{}", self.upper)?;
        }
        write!(f, " space{}", self.space)
    }
}

/// A usable file of the folder.
struct File {
    path: PathBuf,
    /// The container, its digest set if the file's did not match.
    bytes: Vec<u8>,
    /// Whether the file's digest was wrong (zero: compiled without
    /// validation) and was set.
    digest_set: bool,
    bindings: Vec<Binding>,
    /// The structure views its `.views` file declares (none without one).
    views: Vec<View>,
    /// Its `.views` file has a `heap` line: it picks structures from the view heap.
    heap: bool,
    /// Its `.interface` file, for a program that does not translate.
    interface: Option<Interface>,
    /// CGBJ C3NORT: a file of the set without ray tracing ([`NORT`]).
    nort: bool,
    /// CGBJ C3NORT: the views of other programs its `.inputs` file declares (none without one).
    inputs: Vec<Input>,
    /// CGBJ C3NORT: the counters its `.inputs` file declares (none without a `counts` line).
    counts: Option<Counts>,
    /// CGBJ C3NORT: its `.inputs` file has the line `views as the translation`
    /// ([`Declared::as_translation`]).
    as_translation: bool,
}

/// CGBJ C3NORT: the bytes of the replacements' counters' buffer (`u<SLOT_RT_COUNTS> space1`), and
/// the most sums one `counts` line names.
pub const COUNTS_BYTES: u32 = 4096;
const COUNTS_MOST: usize = 32;

/// CGBJ C3NORT (`docs/topics/ray-tracing-off.md` "Counters"): what a replacement counts, a line
/// `counts byte <hex> u64 <name>...` of its `.inputs` file: 64-bit sums, one per name, from byte
/// `byte` of the layer's counters' buffer, which every replacement that counts binds whole at
/// `u<SLOT_RT_COUNTS> space1` (the shader adds at that byte itself); and lines `check <name> [+
/// <name>]... <= <name> [+ <name>]...`, the self-checks the line every 30 s states as passed or
/// failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Counts {
    pub(crate) byte: u32,
    pub(crate) names: Vec<String>,
    pub(crate) checks: Vec<Check>,
}

/// A `check` line: the sum of the counters `left` (indices into [`Counts::names`]) is at most the
/// sum of `right`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Check {
    pub(crate) left: Vec<usize>,
    pub(crate) right: Vec<usize>,
}

impl Counts {
    /// The bytes of the buffer its sums take.
    fn bytes(&self) -> std::ops::Range<u32> {
        self.byte..self.byte + 8 * self.names.len() as u32
    }
}

/// What an `.inputs` file declares.
#[derive(Debug, Default, PartialEq, Eq)]
struct Declared {
    inputs: Vec<Input>,
    counts: Option<Counts>,
    /// CGBJ C3NORT (`docs/topics/ray-tracing-off.md` "The dark shade"): the line `views as the
    /// translation`. The program is the translation's code (restored, maybe added to): it reads each
    /// table entry as the translation does, a view's slot at the entries the translation names
    /// (`slot_views`), elsewhere either a slot or a buffer's bytes by their place (the top bit, the
    /// form a typed buffer view takes for raw reads), and the 16-bit twins (`half_views`). Without
    /// the line a replacement is shown every entry as a view (`EVERY_ENTRY`), and an entry the
    /// translation reads raw from a typed buffer view is then a typed descriptor read raw: runs
    /// c3nort8/c3nort9, the restored miss passes and even the translation's own container in the
    /// set, darkened the shade (about 13 % dark against c3nort7's 1-3 % without them).
    as_translation: bool,
}

/// CGBJ C3NORT: the first register of a replacement's inputs (`t240..t243 space1`), and how many
/// (`docs/topics/ray-tracing-off.md` "Inputs from other programs"). Below the layer's own
/// registers (`t248` on) and above every root parameter of the title's.
pub const SLOT_INPUTS: u8 = 240;
pub const INPUTS: u8 = 4;

/// CGBJ C3NORT: whether root SRV `slot` is a replacement's input ([`Input`]).
pub(crate) fn is_input_slot(slot: u8) -> bool {
    (SLOT_INPUTS..SLOT_INPUTS + INPUTS).contains(&slot)
}

/// CGBJ C3NORT: an input of a replacement (a line of its `.inputs` file,
/// `t<240+k> from <source hash> <stage> table <n> byte <hex>`): the view at byte `byte` of the
/// view table whose user-data dword is `n` in program `source`'s translation (the addressing of
/// `shaders/replace/README.md` "Descriptors", `ud[n] + byte`), as that table held it at the
/// source's last dispatch (any pipeline holding it), bound to `t<SLOT_INPUTS + k> space1` of the
/// replacement as a one-view table: a shader view of its texture (an unordered view's texture as a
/// shader view in the unordered view's format). A null 2D view until the source has dispatched, and
/// where its view has ended or is no texture's (`GetDimensions` answers 0).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Input {
    pub(crate) k: u8,
    /// The source program's hash (its 16 hex digits as a number) and stage.
    pub(crate) source: u64,
    pub(crate) stage: &'static str,
    /// The user-data dword of the source's table, and the byte of the view in it (a multiple of 32).
    pub(crate) table: u32,
    pub(crate) byte: u32,
}

/// The usable files of the folder, or why the folder was not read.
static FOLDER: OnceLock<Result<HashMap<(String, &'static str), File>, String>> = OnceLock::new();

/// CGBJ C3NORT: **the set without ray tracing** (`shaders/replace-nort`, compiled into
/// `target/shader-replace-nort`): replacements of the title's trace programs that trace no rays,
/// used in place of the folder's own while the setting has ray tracing off (`crate::nort`). Its
/// folder ([`nort_folder`]) need not exist; read at [`open`] with the folder. A file of it binds no
/// structure: a `.views` file beside one is refused, and [`apply`] takes the structure views a
/// substituted walk's translation declares out of the interface, so its dispatch binds no host
/// structure and is not dropped for the want of one.
static NORT: OnceLock<HashMap<(String, &'static str), File>> = OnceLock::new();
/// CGBJ C3NORT: programs that took a file of the set without ray tracing.
static NORT_REPLACED: AtomicU64 = AtomicU64::new(0);

/// Programs replaced; files refused (when the folder was read, or at a
/// program's first use); files whose program does not translate.
static REPLACED: AtomicU64 = AtomicU64::new(0);
static REFUSED: AtomicU64 = AtomicU64::new(0);
static UNTRANSLATED: AtomicU64 = AtomicU64::new(0);
/// Programs replaced without a translation (an interface from the layout and the file).
static WITHOUT: AtomicU64 = AtomicU64::new(0);

/// The programs whose replacement in use picks structures from the view heap, by hash.
static HEAP: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

/// What `<hash>.<stage>.interface` declares, one per line (`#` begins a comment):
/// - `user <index> group-base`: user-data dword `index` is the number of the first thread
///   group in x (`USER_GROUP_BASE`), which a dispatch in parts sets;
/// - `strides`: the root SRV `t<SLOT_STRIDES> space1`, the stride table of the view heap's
///   buffer views, which also has those views made ready for the dispatch;
/// - `sampler <n> <w0> <w1> <w2> <w3> [compare]`: the immediate sampler `s<n> space0`, the
///   console's four sampler words in hex (a comparison sampler with `compare`), `n` from 0
///   without gaps.
///
/// The rest of the interface is the console layout's (see [`without_translation`]).
#[derive(Debug, Clone, Default)]
struct Interface {
    group_base: Option<u32>,
    strides: bool,
    samplers: Vec<([u32; 4], bool)>,
}

/// The usable file for program `hash` of `stage`.
fn file(hash: &str, stage: &str) -> Option<&'static File> {
    let stage = STAGES.iter().find(|s| s.0 == stage)?.0;
    let key = (hash.to_owned(), stage);
    // CGBJ C3NORT: the set without ray tracing first while ray tracing is off.
    if crate::nort::off()
        && let Some(f) = NORT.get().and_then(|n| n.get(&key))
    {
        return Some(f);
    }
    files().get(&key)
}

/// Reads the folder, once. Called at the start of `larp run` and
/// `translate`, before any program is translated; each stops on the error,
/// which names the folders looked for.
pub fn open() -> Result<(), String> {
    FOLDER.get_or_init(|| folder().and_then(|dir| read(&dir))).as_ref().map(|_| ()).map_err(Clone::clone)?;
    NORT.get_or_init(read_nort);
    Ok(())
}

/// CGBJ C3NORT: the folder of the set without ray tracing: `LARP_SHADER_REPLACE_NORT` when set,
/// else the first that exists of `<executable's folder>\shader-replace-nort` and
/// `<executable's folder>\..\..\shader-replace-nort` (as [`folder`]); `None` without one.
fn nort_folder() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("LARP_SHADER_REPLACE_NORT").filter(|d| !d.is_empty()) {
        return Some(PathBuf::from(dir));
    }
    let exe = std::env::current_exe().ok()?;
    let at = exe.parent()?;
    [Some(at), at.parent().and_then(Path::parent)]
        .into_iter()
        .flatten()
        .map(|d| d.join("shader-replace-nort"))
        .find(|d| d.is_dir())
}

/// CGBJ C3NORT: the set without ray tracing's usable files (none without its folder); a file
/// with structure views is refused.
fn read_nort() -> HashMap<(String, &'static str), File> {
    let Some(dir) = nort_folder() else {
        tracing::info!(
            "shader replacements: no set without ray tracing (shader-replace-nort; LARP_SHADER_REPLACE_NORT names \
             one): with ray tracing off, every program that traces rays is dropped"
        );
        return HashMap::new();
    };
    let mut files = match read(&dir) {
        Ok(files) => files,
        Err(why) => {
            tracing::warn!("shader replacements: the set without ray tracing is not used: {why}");
            return HashMap::new();
        }
    };
    files.retain(|_, f| {
        let traces = !f.views.is_empty() || f.heap;
        if traces {
            REFUSED.fetch_add(1, Relaxed);
            tracing::warn!(
                file = %f.path.display(),
                "shader replacement refused: a file of the set without ray tracing declares structure views; the \
                 folder's own is used"
            );
        }
        !traces
    });
    // Counters share one buffer with the folder's own: a file whose bytes one of those takes for
    // another program is refused (`read` checks each set within itself).
    let first: Vec<((String, &'static str), std::ops::Range<u32>)> = FOLDER
        .get()
        .and_then(|f| f.as_ref().ok())
        .map(|m| m.iter().filter_map(|(k, f)| Some((k.clone(), f.counts.as_ref()?.bytes()))).collect())
        .unwrap_or_default();
    files.retain(|key, f| {
        let Some(range) = f.counts.as_ref().map(Counts::bytes) else { return true };
        let Some((other, r)) = first.iter().find(|(k, r)| k != key && r.start < range.end && range.start < r.end) else {
            return true;
        };
        REFUSED.fetch_add(1, Relaxed);
        tracing::warn!(
            file = %f.path.display(),
            "shader replacement refused: its counters' bytes {:#x}..{:#x} overlap {}.{}'s {:#x}..{:#x} in the \
             folder's own set; the folder's own is used",
            range.start,
            range.end,
            other.0,
            other.1,
            r.start,
            r.end
        );
        false
    });
    for f in files.values_mut() {
        f.nort = true;
    }
    files
}

/// CGBJ C3NORT: programs that took a file of the set without ray tracing, and the files in it.
/// CGBJ C3NORT: the set's compute programs by number (their hash's 16 hex digits), so a
/// dispatch asks without allocating.
static NORT_IDS: OnceLock<std::collections::HashSet<u64>> = OnceLock::new();

/// CGBJ C3NORT: whether the program runs from the set without ray tracing this run (ray tracing
/// off and a file in the set): its code then walks no structure and reads no title memory by
/// address, whatever its translation's plan says, so `draw` does not count it as running with its
/// walks. `stage` as `pipeline::Shader` names it.
pub(crate) fn without_ray_tracing(hash: &str, stage: &str) -> bool {
    // Every file of the set is a compute program (asked per dispatch: draws stop here).
    if stage != "compute" || !crate::nort::off() {
        return false;
    }
    let ids = NORT_IDS.get_or_init(|| {
        NORT.get()
            .map(|n| {
                n.keys().filter(|(_, st)| *st == "compute").filter_map(|(h, _)| u64::from_str_radix(h, 16).ok()).collect()
            })
            .unwrap_or_default()
    });
    u64::from_str_radix(hash, 16).is_ok_and(|id| ids.contains(&id))
}

/// CGBJ C3NORT: a program of the set without ray tracing is bound for a dispatch: the first of
/// each is said once, so a run names which of the set's programs the title runs
/// (`docs/topics/ray-tracing-off.md` "What a run must show").
pub(crate) fn nort_dispatched(hash: &str) {
    static SAID: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
    let mut said = SAID.lock().unwrap_or_else(|e| e.into_inner());
    if !said.iter().any(|h| h == hash) {
        said.push(hash.to_owned());
        tracing::info!(hash, "ray tracing off: a program of the set without ray tracing dispatched");
    }
}

pub fn nort_counts() -> (u64, usize) {
    (NORT_REPLACED.load(Relaxed), NORT.get().map_or(0, HashMap::len))
}

/// CGBJ C3NORT: `host` without the structure views a substituted walk's translation declares
/// ([`with_views`]'s, in place of the walk's): their root SRVs, the user-data dwords naming them,
/// and the instance arrays, positions' pool and counters beside them.
fn without_views(host: &mut HostShader) {
    let rtas = |k: u32| (USER_RTAS..USER_RTAS + u32::from(RTAS_VIEWS)).contains(&k);
    host.user_data.retain(|u| !matches!(u.root, RootType::Other(k) if rtas(k)));
    host.root_srvs.retain(|&s| !is_rtas_slot(s));
    let instances = crate::rt::SLOT_INSTANCES..crate::rt::SLOT_INSTANCES + RTAS_VIEWS;
    host.root_uavs.retain(|&s| !instances.contains(&s) && s != crate::rt::SLOT_POOL && s != SLOT_RT_COUNTS);
}

/// The usable files, read by [`open`] at the start.
fn files() -> &'static HashMap<(String, &'static str), File> {
    FOLDER.get().and_then(|f| f.as_ref().ok()).expect("shader_replace::open succeeded at the start")
}

/// The replacements' folder: `LARP_SHADER_REPLACE` when set, else the
/// first that exists of `<executable's folder>\shader-replace` and
/// `<executable's folder>\..\..\shader-replace`.
fn folder() -> Result<PathBuf, String> {
    if let Some(dir) = std::env::var_os("LARP_SHADER_REPLACE") {
        return Ok(PathBuf::from(dir));
    }
    let exe = std::env::current_exe()
        .map_err(|e| format!("no replacement shaders: the executable's folder is not known ({e})"))?;
    let at = exe.parent().unwrap_or(Path::new("."));
    let looked: Vec<PathBuf> =
        [Some(at), at.parent().and_then(Path::parent)].into_iter().flatten().map(|d| d.join("shader-replace")).collect();
    looked.iter().find(|d| d.is_dir()).cloned().ok_or_else(|| {
        let looked: Vec<String> = looked.iter().map(|d| d.display().to_string()).collect();
        format!(
            "no replacement shaders: none of these folders exists: {} (LARP_SHADER_REPLACE=<folder> names another)",
            looked.join(", ")
        )
    })
}

fn read(dir: &Path) -> Result<HashMap<(String, &'static str), File>, String> {
    let mut files = HashMap::new();
    let mut refused = 0u64;
    let entries = std::fs::read_dir(dir)
        .map_err(|e| format!("the replacement shaders' folder {} cannot be read: {e}", dir.display()))?;
    let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).filter(|p| p.is_file()).collect();
    paths.sort();
    let (declarations, paths): (Vec<PathBuf>, Vec<PathBuf>) =
        paths.into_iter().partition(|p| p.extension().is_some_and(|e| e == "views"));
    let (interfaces, paths): (Vec<PathBuf>, Vec<PathBuf>) =
        paths.into_iter().partition(|p| p.extension().is_some_and(|e| e == "interface"));
    // CGBJ C3NORT: the inputs from other programs.
    let (input_files, paths): (Vec<PathBuf>, Vec<PathBuf>) =
        paths.into_iter().partition(|p| p.extension().is_some_and(|e| e == "inputs"));
    for path in paths {
        match load(&path) {
            Ok((key, file)) => {
                files.insert(key, file);
            }
            Err(why) => {
                refused += 1;
                tracing::warn!(file = %path.display(), "shader replacement refused: {why}; the translation is used");
            }
        }
    }
    for path in declarations {
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or_default();
        let declared = key(name, ".views").ok_or_else(|| {
            "not named <16 lower-case hex digits>.<vertex|pixel|compute|mesh>.views".to_owned()
        });
        let declared = declared.and_then(|(hash, stage, _)| {
            let key = (hash, stage);
            if !files.contains_key(&key) {
                return Err(format!(
                    "a declaration of structure views with no usable {}.{}.dxil beside it",
                    key.0, key.1
                ));
            }
            let views = views(&path);
            match views {
                Ok((views, heap)) => {
                    let file = files.get_mut(&key).expect("checked above");
                    file.views = views;
                    file.heap = heap;
                    Ok(())
                }
                Err(why) => {
                    // The container was written to trace these views: without them it is not used.
                    let name = files.remove(&key).map(|f| f.path.display().to_string()).unwrap_or_default();
                    Err(format!("{why}; the replacement {name} beside it is not used"))
                }
            }
        });
        if let Err(why) = declared {
            refused += 1;
            tracing::warn!(file = %path.display(), "shader replacement refused: {why}; the translation is used");
        }
    }
    for path in interfaces {
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or_default();
        let declared = key(name, ".interface")
            .ok_or_else(|| "not named <16 lower-case hex digits>.<vertex|pixel|compute|mesh>.interface".to_owned())
            .and_then(|(hash, stage, _)| {
                let key = (hash, stage);
                if !files.contains_key(&key) {
                    return Err(format!("an interface with no usable {}.{}.dxil beside it", key.0, key.1));
                }
                let interface = read_interface(&path)?;
                files.get_mut(&key).expect("checked above").interface = Some(interface);
                Ok(())
            });
        if let Err(why) = declared {
            refused += 1;
            tracing::warn!(file = %path.display(), "shader replacement interface refused: {why}");
        }
    }
    // CGBJ C3NORT: as a `.views` file: a refused declaration leaves its container unused (it was
    // written to read those views).
    for path in input_files {
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or_default();
        let declared = key(name, ".inputs")
            .ok_or_else(|| "not named <16 lower-case hex digits>.<vertex|pixel|compute|mesh>.inputs".to_owned())
            .and_then(|(hash, stage, _)| {
                let key = (hash, stage);
                if !files.contains_key(&key) {
                    return Err(format!("inputs with no usable {}.{}.dxil beside them", key.0, key.1));
                }
                let read = std::fs::read_to_string(&path).map_err(|e| format!("unreadable: {e}")).and_then(|t| inputs(&t));
                match read {
                    Ok(declared) => {
                        let file = files.get_mut(&key).expect("checked above");
                        file.inputs = declared.inputs;
                        file.counts = declared.counts;
                        file.as_translation = declared.as_translation;
                        Ok(())
                    }
                    Err(why) => {
                        let name = files.remove(&key).map(|f| f.path.display().to_string()).unwrap_or_default();
                        Err(format!("{why}; the replacement {name} beside it is not used"))
                    }
                }
            });
        if let Err(why) = declared {
            refused += 1;
            tracing::warn!(file = %path.display(), "shader replacement inputs refused: {why}; the translation is used");
        }
    }
    // CGBJ C3NORT: the counters of the set's files share one buffer: a file whose bytes an earlier
    // one (by name) takes is refused, and so is one that also binds u252 for its positions' counts
    // (`crate::rt`): its shader would add to one buffer and be bound the other.
    let mut counting: Vec<(String, &'static str)> =
        files.iter().filter(|(_, f)| f.counts.is_some()).map(|(k, _)| k.clone()).collect();
    counting.sort();
    let mut taken: Vec<((String, &'static str), std::ops::Range<u32>)> = Vec::new();
    for key in counting {
        let f = &files[&key];
        let range = f.counts.as_ref().map(Counts::bytes).unwrap_or_default();
        let why = if f.views.iter().any(|v| v.positions) {
            Some(format!("its counters and its structure views' positions both bind u{SLOT_RT_COUNTS} space1"))
        } else {
            taken.iter().find(|(_, r)| r.start < range.end && range.start < r.end).map(|(k, r)| {
                format!(
                    "its counters' bytes {:#x}..{:#x} overlap {}.{}'s {:#x}..{:#x}",
                    range.start, range.end, k.0, k.1, r.start, r.end
                )
            })
        };
        match why {
            Some(why) => {
                refused += 1;
                let path = files.remove(&key).map(|f| f.path.display().to_string()).unwrap_or_default();
                tracing::warn!(file = %path, "shader replacement refused: {why}; the translation is used");
            }
            None => taken.push((key, range)),
        }
    }
    REFUSED.fetch_add(refused, Relaxed);
    tracing::info!(
        folder = %dir.display(),
        usable = files.len(),
        with_structure_views = files.values().filter(|f| !f.views.is_empty()).count(),
        with_interface = files.values().filter(|f| f.interface.is_some()).count(),
        with_inputs = files.values().filter(|f| !f.inputs.is_empty()).count(), // CGBJ C3NORT
        with_counts = files.values().filter(|f| f.counts.is_some()).count(),
        refused,
        "shader replacements: folder read"
    );
    Ok(files)
}

/// The (hash, stage name, stage) a file of the folder is for, by its name:
/// `<16 lower-case hex digits>.<stage><suffix>`.
fn key(name: &str, suffix: &str) -> Option<(String, &'static str, ShaderKind)> {
    name.strip_suffix(suffix)
        .and_then(|stem| stem.split_once('.'))
        .filter(|(hash, _)| hash.len() == 16 && hash.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')))
        .and_then(|(hash, stage)| STAGES.iter().find(|s| s.0 == stage).map(|s| (hash.to_owned(), s.0, s.1)))
}

/// The structure views a `.views` file declares: one per line, `<k> <root
/// parameter> <dword>` (decimal; `#` begins a comment), `k` below
/// `RTAS_VIEWS` and each at most once, the dword a multiple of 8 (a view
/// descriptor is 32 bytes), optionally followed by the word `positions`
/// ([`View`]); and a line `heap` for a replacement that also picks
/// structures from the view heap. Whether it has that line.
fn views(path: &Path) -> Result<(Vec<View>, bool), String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("unreadable: {e}"))?;
    let mut views: Vec<View> = Vec::new();
    let mut heap = false;
    for (n, line) in text.lines().enumerate() {
        let line = line.split('#').next().unwrap_or_default().trim();
        if line.is_empty() {
            continue;
        }
        if line == "heap" {
            heap = true;
            continue;
        }
        let bad =
            |what: &str| format!("line {}: {what} (a line is `<k> <root parameter> <dword>` [positions])", n + 1);
        let mut words: Vec<&str> = line.split_whitespace().collect();
        let positions = words.len() == 4 && words[3] == "positions";
        if positions {
            words.pop();
        }
        let words: Vec<u32> = words
            .into_iter()
            .map(str::parse)
            .collect::<Result<_, _>>()
            .map_err(|_| bad("not three decimal numbers"))?;
        let &[k, slot, dword] = words.as_slice() else {
            return Err(bad("not three numbers"));
        };
        if k >= u32::from(RTAS_VIEWS) {
            return Err(bad(&format!("structure view {k}: there are {RTAS_VIEWS} (t{SLOT_RTAS}..)")));
        }
        let slot = u8::try_from(slot).map_err(|_| bad(&format!("root parameter {slot}")))?;
        if dword % 8 != 0 {
            return Err(bad(&format!("dword {dword} is not the start of a descriptor (a multiple of 8)")));
        }
        if views.iter().any(|v| u32::from(v.k) == k) {
            return Err(bad(&format!("structure view {k} declared twice")));
        }
        views.push(View { k: k as u8, slot, dword, positions });
    }
    if views.is_empty() {
        return Err("it declares no structure view".to_owned());
    }
    Ok((views, heap))
}

/// What an `.interface` file declares ([`Interface`]).
fn read_interface(path: &Path) -> Result<Interface, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("unreadable: {e}"))?;
    let mut f = Interface::default();
    for (n, line) in text.lines().enumerate() {
        let line = line.split('#').next().unwrap_or_default().trim();
        if line.is_empty() {
            continue;
        }
        let bad = |what: &str| format!("line {}: {what}", n + 1);
        let words: Vec<&str> = line.split_whitespace().collect();
        match words.as_slice() {
            ["user", index, "group-base"] => {
                let index = index.parse().map_err(|_| bad("not a decimal user-data dword"))?;
                if f.group_base.replace(index).is_some() {
                    return Err(bad("the group base declared twice"));
                }
            }
            ["strides"] => f.strides = true,
            ["sampler", at, w @ ..] if (4..=5).contains(&w.len()) => {
                let at: usize = at.parse().map_err(|_| bad("not a decimal sampler number"))?;
                if at != f.samplers.len() {
                    return Err(bad(&format!("sampler {at} where s{} comes next", f.samplers.len())));
                }
                let compare = match w.get(4) {
                    None => false,
                    Some(&"compare") => true,
                    Some(_) => return Err(bad("the word after the sampler's four is not `compare`")),
                };
                let mut words = [0u32; 4];
                for (k, word) in w[..4].iter().enumerate() {
                    words[k] = u32::from_str_radix(word.trim_start_matches("0x"), 16)
                        .map_err(|_| bad("a sampler word that is not hex"))?;
                }
                f.samplers.push((words, compare));
            }
            _ => {
                return Err(bad(
                    "not `user <index> group-base`, `strides` or `sampler <n> <four hex words> [compare]`",
                ));
            }
        }
    }
    Ok(f)
}

/// CGBJ C3NORT: what an `.inputs` file declares ([`Input`]): one per line (`#` begins a comment),
/// `t<240+k> from <16 lower-case hex digits> <vertex|pixel|compute|mesh> table <decimal user-data
/// dword> byte <hex byte, 0x optional>`; `k` 0 to 3, each at most once; the byte a multiple of 32
/// (a view descriptor's place). And the counters ([`Counts`]): at most one line `counts byte <hex>
/// u64 <name>...` (names of lower-case letters, digits and `_`, each once, at most 32; the byte a
/// multiple of 8, the sums within [`COUNTS_BYTES`]) and any lines `check <names joined by +> <=
/// <names joined by +>` naming its counters. At least one input or a `counts` line.
fn inputs(text: &str) -> Result<Declared, String> {
    let mut inputs: Vec<Input> = Vec::new();
    let mut counts: Option<Counts> = None;
    let mut as_translation = false;
    let mut checks: Vec<(usize, Vec<&str>)> = Vec::new();
    let hex = |text: &str| u32::from_str_radix(text.trim_start_matches("0x"), 16).ok();
    for (n, line) in text.lines().enumerate() {
        let line = line.split('#').next().unwrap_or_default().trim();
        if line.is_empty() {
            continue;
        }
        let words: Vec<&str> = line.split_whitespace().collect();
        // The table entries as the translation reads them.
        if words[0] == "views" {
            if words.as_slice() != ["views", "as", "the", "translation"] || as_translation {
                return Err(format!("line {}: a `views` line is `views as the translation`, once", n + 1));
            }
            as_translation = true;
            continue;
        }
        // The counters.
        if words[0] == "counts" {
            let bad = |what: &str| format!("line {}: {what} (a line is `counts byte <hex> u64 <name>...`)", n + 1);
            let ["counts", "byte", byte, "u64", names @ ..] = words.as_slice() else {
                return Err(bad("not of that form"));
            };
            if counts.is_some() {
                return Err(bad("counts declared twice"));
            }
            let byte = hex(*byte).ok_or_else(|| bad(&format!("byte {byte} is not hex")))?;
            if byte % 8 != 0 {
                return Err(bad(&format!("byte {byte:#x} is not a multiple of 8 (a 64-bit sum's place)")));
            }
            if names.is_empty() || names.len() > COUNTS_MOST {
                return Err(bad(&format!("{} counters named: 1 to {COUNTS_MOST}", names.len())));
            }
            for (i, name) in names.iter().enumerate() {
                if !name.bytes().all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'_')) {
                    return Err(bad(&format!("counter {name} is not of lower-case letters, digits and _")));
                }
                if names[..i].contains(name) {
                    return Err(bad(&format!("counter {name} named twice")));
                }
            }
            let end = byte + 8 * names.len() as u32;
            if end > COUNTS_BYTES {
                return Err(bad(&format!("its sums end at byte {end:#x}, past the counters' buffer ({COUNTS_BYTES:#x} bytes)")));
            }
            counts = Some(Counts { byte, names: names.iter().map(|s| (*s).to_owned()).collect(), checks: Vec::new() });
            continue;
        }
        if words[0] == "check" {
            checks.push((n, words[1..].to_vec()));
            continue;
        }
        let bad = |what: &str| {
            format!(
                "line {}: {what} (a line is `t<240+k> from <source hash> <stage> table <user-data dword> byte <hex>`)",
                n + 1
            )
        };
        let &[register, "from", source, stage, "table", table, "byte", byte] = words.as_slice() else {
            return Err(bad("not of that form"));
        };
        let register: u32 = register
            .strip_prefix('t')
            .and_then(|r| r.parse().ok())
            .ok_or_else(|| bad(&format!("register {register} is not t<number>")))?;
        let first = u32::from(SLOT_INPUTS);
        if !(first..first + u32::from(INPUTS)).contains(&register) {
            return Err(bad(&format!("register t{register}: the inputs are t{first}..t{}", first + u32::from(INPUTS) - 1)));
        }
        let k = (register - first) as u8;
        if source.len() != 16 || !source.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
            return Err(bad(&format!("source {source} is not 16 lower-case hex digits")));
        }
        let source = u64::from_str_radix(source, 16).map_err(|_| bad("source"))?;
        let stage = STAGES
            .iter()
            .find(|s| s.0 == stage)
            .map(|s| s.0)
            .ok_or_else(|| bad(&format!("stage {stage} is not vertex, pixel, compute or mesh")))?;
        let table: u32 = table.parse().map_err(|_| bad(&format!("table {table} is not a decimal user-data dword")))?;
        let byte = hex(byte).ok_or_else(|| bad(&format!("byte {byte} is not hex")))?;
        if byte % 32 != 0 {
            return Err(bad(&format!("byte {byte:#x} is not the start of a view descriptor (a multiple of 0x20)")));
        }
        if inputs.iter().any(|i| i.k == k) {
            return Err(bad(&format!("t{register} declared twice")));
        }
        inputs.push(Input { k, source, stage, table, byte });
    }
    for (n, words) in checks {
        let bad = |what: &str| {
            format!("line {}: {what} (a line is `check <name> [+ <name>]... <= <name> [+ <name>]...`)", n + 1)
        };
        let Some(c) = counts.as_mut() else {
            return Err(bad("a check with no counts line"));
        };
        let at = words.iter().position(|w| *w == "<=").ok_or_else(|| bad("no <="))?;
        let side = |words: &[&str]| -> Result<Vec<usize>, String> {
            // name (+ name)*
            if words.len() % 2 == 0 || words.iter().skip(1).step_by(2).any(|w| *w != "+") {
                return Err(bad("a side is not names joined by +"));
            }
            words
                .iter()
                .step_by(2)
                .map(|w| c.names.iter().position(|name| name == w).ok_or_else(|| bad(&format!("{w} is not a counter of the counts line"))))
                .collect()
        };
        let (left, right) = (side(&words[..at])?, side(&words[at + 1..])?);
        c.checks.push(Check { left, right });
    }
    if inputs.is_empty() && counts.is_none() && !as_translation {
        return Err("it declares no input, no counts and no views line".to_owned());
    }
    Ok(Declared { inputs, counts, as_translation })
}

/// A file of the folder: its key (hash, stage) and contents, or why it is
/// refused.
fn load(path: &Path) -> Result<((String, &'static str), File), String> {
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or_default();
    let Some((hash, stage, kind)) = key(name, ".dxil") else {
        return Err(
            "not named <16 lower-case hex digits>.<vertex|pixel|compute|mesh>.dxil (or .views, a declaration)".to_owned()
        );
    };
    let mut bytes = std::fs::read(path).map_err(|e| format!("unreadable: {e}"))?;
    let c = Container::parse(&bytes).map_err(|e| format!("its container does not parse ({e})"))?;
    if c.size != bytes.len() {
        return Err(format!("{} bytes, its container {}", bytes.len(), c.size));
    }
    let part = c.part(FourCC::DXIL).ok_or("a container without a DXIL part")?;
    let program = DxilProgram::parse(part.data).map_err(|e| format!("its DXIL part does not parse: {e}"))?;
    if program.kind != kind {
        return Err(format!("a {:?} program, named {stage}", program.kind));
    }
    if c.part(FourCC::RTS0).is_some() {
        return Err("it has a root signature of its own (RTS0); the host's is made from the translation".to_owned());
    }
    let bindings = bindings(&c)?;
    let digest = larp_shader::emit::container_digest(&bytes);
    let digest_set = bytes[4..20] != digest;
    if digest_set {
        bytes[4..20].copy_from_slice(&digest);
    }
    let file = File {
        path: path.to_owned(),
        bytes,
        digest_set,
        bindings,
        views: Vec::new(),
        heap: false,
        interface: None,
        nort: false,
        inputs: Vec::new(),
        counts: None,
        as_translation: false,
    };
    Ok(((hash, stage), file))
}

/// The resources a container binds by register (`PSV0`: the runtime
/// info's size and the info, the resource count, the record size, the
/// records, each starting type, space, lower and upper register, from
/// version 1 (24-byte records) then the resource kind and flags).
fn bindings(c: &Container) -> Result<Vec<Binding>, String> {
    let psv = c.part(FourCC::PSV0).ok_or("no PSV0 part: its bindings cannot be checked")?.data;
    let word = |at: usize| {
        psv.get(at..at + 4)
            .map(|b| u32::from_le_bytes(b.try_into().expect("4 bytes")))
            .ok_or_else(|| "a PSV0 part cut short".to_owned())
    };
    let info = word(0)? as usize;
    let count = word(4 + info)? as usize;
    if count == 0 {
        return Ok(Vec::new());
    }
    let stride = word(8 + info)? as usize;
    if stride < 16 {
        return Err(format!("PSV0 resource records of {stride} bytes"));
    }
    (0..count)
        .map(|i| {
            let at = 12 + info + i * stride;
            Ok(Binding {
                kind: word(at)?,
                space: word(at + 4)?,
                lower: word(at + 8)?,
                upper: word(at + 12)?,
                structure: stride >= 24 && word(at + 16)? == KIND_STRUCTURE,
            })
        })
        .collect()
}

/// Whether the host's root signature declares register `register` of
/// binding `b`'s kind for a stage translated as `host`
/// (`pipeline::host::HostPipeline::new`): user data as root constants at
/// `b0 space0`, root views at `b/t/u<root parameter> space1` (SRVs and UAVs
/// are raw views or, the layer's own, root descriptors), immediate samplers
/// at `s<n> space0`. A structure binds only at a host structure's slot
/// (`t<SLOT_RTAS + k>`), and nothing else does.
fn declared(host: &HostShader, b: &Binding, register: u32) -> bool {
    let root = |slots: &[u8]| b.space == ROOT_CBV_SPACE && u8::try_from(register).is_ok_and(|r| slots.contains(&r));
    match b.kind {
        2 => {
            (b.space == USER_DATA_SPACE && register == 0 && host.user_data_dwords() > 0) || root(&host.root_cbvs)
        }
        4 => {
            root(&host.root_srvs)
                && u8::try_from(register).is_ok_and(is_rtas_slot) == b.structure
                && !u8::try_from(register).is_ok_and(is_input_slot)
        }
        // CGBJ C3NORT: a typed SRV binds only at a declared input (a texture view).
        3 => root(&host.root_srvs) && u8::try_from(register).is_ok_and(is_input_slot),
        7 => root(&host.root_uavs),
        1 => b.space == SAMPLER_SPACE && (register as usize) < host.static_samplers.len(),
        _ => false,
    }
}

/// What the host declares for a stage translated as `host`, for the log.
fn interface(host: &HostShader) -> String {
    let slots = |s: &[u8]| s.iter().map(u8::to_string).collect::<Vec<_>>().join(",");
    let user = host
        .user_data
        .iter()
        .map(|u| format!("{}:{}/{:?}/{}", u.index, u.slot, u.root, u.dword))
        .collect::<Vec<_>>()
        .join(" ");
    let (structures, raw): (Vec<u8>, Vec<u8>) = host.root_srvs.iter().partition(|&&s| is_rtas_slot(s));
    // CGBJ C3NORT: the inputs, said only where there are some.
    let (inputs, raw): (Vec<u8>, Vec<u8>) = raw.into_iter().partition(|&s| is_input_slot(s));
    let inputs = if inputs.is_empty() { String::new() } else { format!("; inputs t space1 [{}]", slots(&inputs)) };
    format!(
        "user data b0 space0 {} dwords [dword:root parameter/type/dword {user}]; root CBVs b space1 [{}]; raw SRVs t \
         space1 [{}]; structures t space1 [{}]; raw UAVs u space1 [{}]; immediate samplers s0..s{} space0{inputs}",
        host.user_data_dwords(),
        slots(&host.root_cbvs),
        slots(&raw),
        slots(&structures),
        slots(&host.root_uavs),
        host.static_samplers.len() as i64 - 1,
    )
}

/// CGBJ C3NORT: the declared inputs, for the log: `t<240+k>=<source>.<stage>/table <n>/byte <hex>`.
fn inputs_text(inputs: &[Input]) -> String {
    if inputs.is_empty() {
        return "none declared".to_owned();
    }
    inputs
        .iter()
        .map(|i| format!("t{}={:016x}.{}/table {}/byte {:#x}", SLOT_INPUTS + i.k, i.source, i.stage, i.table, i.byte))
        .collect::<Vec<_>>()
        .join(" ")
}

/// CGBJ C3NORT: `host` with the inputs `inputs` declared: root SRV `t<SLOT_INPUTS + k> space1`
/// each, a one-view table (`pipeline::host`).
fn with_inputs(host: &mut HostShader, inputs: &[Input]) {
    for i in inputs {
        let slot = SLOT_INPUTS + i.k;
        if !host.root_srvs.contains(&slot) {
            host.root_srvs.push(slot);
        }
    }
}

/// CGBJ C3NORT: `host` with the counters' buffer declared where `counts` is some: the root UAV
/// `u<SLOT_RT_COUNTS> space1`, a root descriptor (`pipeline::host`), bound to the layer's buffer
/// ([`counts_address`]) for a stage whose replacement counts.
fn with_counts(host: &mut HostShader, counts: Option<&Counts>) {
    if counts.is_some() && !host.root_uavs.contains(&SLOT_RT_COUNTS) {
        host.root_uavs.push(SLOT_RT_COUNTS);
    }
}

/// CGBJ C3NORT: the declared counters, for the log.
fn counts_text(counts: Option<&Counts>) -> String {
    let Some(c) = counts else {
        return "none declared".to_owned();
    };
    let checks: Vec<String> = c.checks.iter().map(|k| check_text(c, k)).collect();
    format!(
        "u{SLOT_RT_COUNTS} space1 bytes {:#x}..{:#x}: {}{}{}",
        c.bytes().start,
        c.bytes().end,
        c.names.join(" "),
        if checks.is_empty() { "" } else { "; checks " },
        checks.join(", ")
    )
}

/// A check as its line has it: `a + b <= c`.
fn check_text(c: &Counts, k: &Check) -> String {
    let side = |s: &[usize]| s.iter().map(|&i| c.names[i].as_str()).collect::<Vec<_>>().join(" + ");
    format!("{} <= {}", side(&k.left), side(&k.right))
}

/// The declared structure views, for the log: `t<slot>=<root parameter>/<dword>`, and
/// `+positions` for one declared with them.
fn views_text(views: &[View]) -> String {
    if views.is_empty() {
        return "none declared".to_owned();
    }
    let positions = |v: &View| {
        if v.positions {
            format!("+positions(u{},u{})", crate::rt::SLOT_INSTANCES + v.k, crate::rt::SLOT_POOL)
        } else {
            String::new()
        }
    };
    views
        .iter()
        .map(|v| format!("t{}={}/{}{}", SLOT_RTAS + v.k, v.slot, v.dword, positions(v)))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Whether a container binds the positions' pool (`u<SLOT_POOL> space1`).
fn reads_positions(file: &File) -> bool {
    file.bindings.iter().any(|b| {
        b.kind == 7 && b.space == ROOT_CBV_SPACE && (b.lower..=b.upper).contains(&u32::from(crate::rt::SLOT_POOL))
    })
}

/// vkd3d-proton's hash of a shader (`vkd3d_shader_hash`, FNV-1 over the
/// bytes): the name of its dumps (`VKD3D_SHADER_DUMP_PATH`).
fn fnv1(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| h.wrapping_mul(0x0000_0100_0000_01b3) ^ u64::from(b))
}

/// `host` with the structure views `views` declared as the translation of a
/// substituted walk declares them (`emit::sites`): root SRV `SLOT_RTAS + k`,
/// and a user-data dword of kind `USER_RTAS + k` naming the view's table and
/// dword, at the first dword after the translation's last (so the root
/// constants, `user_data_dwords`, cover it). A view the translation already
/// declares must be declared at the same place; why not otherwise.
fn with_views(host: &HostShader, views: &[View]) -> Result<HostShader, String> {
    let mut with = host.clone();
    for v in views {
        let root = RootType::Other(USER_RTAS + u32::from(v.k));
        if let Some(u) = host.user_data.iter().find(|u| u.root == root) {
            if (u.slot, u.dword) != (v.slot, v.dword) {
                return Err(format!(
                    "it declares structure view {} at root parameter {} dword {}, the translation at root parameter {} \
                     dword {}",
                    v.k, v.slot, v.dword, u.slot, u.dword
                ));
            }
        } else {
            let index = with.user_data.iter().map(|u| u.index + 1).max().unwrap_or(0);
            with.user_data.push(UserData { index, slot: v.slot, root, dword: v.dword });
        }
        let slot = SLOT_RTAS + v.k;
        if !with.root_srvs.contains(&slot) {
            with.root_srvs.push(slot);
        }
        if v.positions {
            for slot in [crate::rt::SLOT_INSTANCES + v.k, crate::rt::SLOT_POOL, SLOT_RT_COUNTS] {
                if !with.root_uavs.contains(&slot) {
                    with.root_uavs.push(slot);
                }
            }
        }
    }
    Ok(with)
}

/// Puts the replacement for program `hash` of `stage`, if the folder has a
/// usable one, in place of `host`'s code, with the structure views it
/// declares added to the interface. The file's path when it did.
pub fn apply(hash: &str, stage: &str, host: &mut HostShader) -> Option<&'static Path> {
    let file = file(hash, stage)?;
    // CGBJ C3NORT: a file of the set without ray tracing binds no structure.
    let mut plain;
    let host_for_views: &HostShader = if file.nort {
        plain = host.clone();
        without_views(&mut plain);
        &plain
    } else {
        host
    };
    let with = match with_views(host_for_views, &file.views) {
        Ok(mut with) => {
            with_inputs(&mut with, &file.inputs); // CGBJ C3NORT
            with_counts(&mut with, file.counts.as_ref());
            with
        }
        Err(why) => {
            REFUSED.fetch_add(1, Relaxed);
            tracing::warn!(
                hash,
                stage,
                file = %file.path.display(),
                "shader replacement refused: {why}; the translation is used"
            );
            return None;
        }
    };
    let undeclared = file.bindings.iter().find_map(|b| {
        let unbounded = b.upper < b.lower || b.upper - b.lower >= 256;
        (unbounded || (b.lower..=b.upper).any(|r| !declared(&with, b, r))).then_some(b)
    });
    if let Some(b) = undeclared {
        REFUSED.fetch_add(1, Relaxed);
        tracing::warn!(
            hash,
            stage,
            file = %file.path.display(),
            "shader replacement refused: it binds {b}, which the host does not declare for this program (it \
             declares: {}); the translation is used",
            interface(&with)
        );
        return None;
    }
    *host = with;
    host.dxil = file.bytes.clone();
    // CGBJ C3NORT: a file that reads its views as the translation does keeps the translation's
    // slots, bytes by place and twins ([`Declared::as_translation`]).
    if !file.as_translation {
        // The replacement's own code says how it reads its views: no place is
        // shown an unsigned twin for it (`crate::halves`).
        host.half_views.clear();
        host.half_accesses = 0;
        // And it takes every entry of its tables as a view's slot alone: none
        // is named by its bytes' place for it
        // (`larp_shader::emit::BYTES_IN_HEAP`).
        host.slot_views = host
            .user_data
            .iter()
            .filter(|u| u.root == RootType::Table)
            .map(|u| (u.slot, larp_shader::emit::EVERY_ENTRY))
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect();
    }
    // (nor are the translation's meetings its)
    host.lds_meetings = [0; 2];
    REPLACED.fetch_add(1, Relaxed);
    if file.nort {
        NORT_REPLACED.fetch_add(1, Relaxed);
    }
    if file.heap {
        let mut heap = HEAP.lock().unwrap_or_else(|e| e.into_inner());
        if !heap.iter().any(|h| h == hash) {
            heap.push(hash.to_owned());
        }
    }
    tracing::info!(
        hash,
        stage,
        file = %file.path.display(),
        size = file.bytes.len(),
        blake3 = %&blake3::hash(&file.bytes).to_hex()[..16],
        vkd3d_hash = format_args!("{:016x}", fnv1(&file.bytes)),
        digest = if file.digest_set { "set (the file's did not match)" } else { "kept" },
        structure_views = %views_text(&file.views),
        heap_structures = file.heap,
        positions = if reads_positions(file) { "read" } else { "not read" },
        without_ray_tracing = file.nort, // CGBJ C3NORT
        inputs = %inputs_text(&file.inputs), // CGBJ C3NORT
        counts = %counts_text(file.counts.as_ref()),
        views = if file.as_translation { "as the translation (its slots, bytes by place, twins)" } else { "every entry a view" }, // CGBJ C3NORT
        interface = %interface(host),
        "shader replaced"
    );
    Some(&file.path)
}

/// Program `hash` of `stage` does not translate: said if the folder has a
/// replacement for it, which then is not used.
pub fn untranslated(hash: &str, stage: &str) {
    let Some(file) = file(hash, stage) else {
        return;
    };
    if file.interface.is_some() {
        // Its interface from the layout was refused: said there.
        return;
    }
    UNTRANSLATED.fetch_add(1, Relaxed);
    tracing::warn!(
        hash,
        stage,
        file = %file.path.display(),
        "shader replacement not used: the program does not translate, and its binding interface comes from the \
         translation"
    );
}

/// For program `hash` of `stage`, which does not translate, the interface
/// its replacement's `.interface` file asks for, if the folder has both: what
/// [`apply`] then puts the replacement in. Made from the console layout
/// `native`, as the translation binds the same parameters:
/// - user data for each `Constants` and `Table` parameter: dword `d` of the
///   parameter at index `user_data + d` (a parameter's ranges share it);
/// - the table lists `t<SLOT_TABLES>` when a table holds views;
/// - root descriptors (`Descriptor` parameters) as root views `b`, `t` or
///   `u<root parameter> space1` by the kind the used-resource list gives (a
///   root UAV gets no bias dword: the replacement reads it from its start);
/// - what the file adds ([`Interface`]).
///
/// A program with a spilled user-data table is refused (its parameters'
/// dwords are not where the layout says), as is a layout parameter of another
/// kind.
pub fn without_translation(hash: &str, stage: &str, native: &NativeProgram) -> Option<HostShader> {
    let file = file(hash, stage)?;
    let f = file.interface.as_ref()?;
    let refuse = |why: String| {
        REFUSED.fetch_add(1, Relaxed);
        tracing::warn!(hash, stage, file = %file.path.display(), "shader replacement refused: {why}");
        None
    };
    if larp_shader::spill::is_spilled(native) {
        return refuse("the program does not translate and has a spilled user-data table".to_owned());
    }
    let mut host = HostShader {
        stage: native.stage,
        dxil: Vec::new(),
        user_data: Vec::new(),
        samplers: Vec::new(),
        static_samplers: Vec::new(),
        root_cbvs: Vec::new(),
        root_srvs: Vec::new(),
        root_uavs: Vec::new(),
        root_indexed_views: Vec::new(),
        half_views: Vec::new(),
        half_accesses: 0,
        lds_meetings: [0; 2],
        constant_reads: Vec::new(),
        slot_views: Vec::new(),
    };
    for p in &native.layout {
        match p.root {
            RootType::Constants | RootType::Table => {
                for dword in 0..p.sgprs.max(1) {
                    let index = u32::from(p.user_data) + dword;
                    if !host.user_data.iter().any(|u| u.index == index) {
                        host.user_data.push(UserData { index, slot: p.slot, root: p.root, dword });
                    }
                }
            }
            RootType::Descriptor => {
                let kinds: Vec<ResourceType> =
                    native.used.iter().filter(|u| u.slot == p.slot && u.root == p.root).map(|u| u.kind).collect();
                let list = match kinds.first() {
                    Some(ResourceType::Cbv) => &mut host.root_cbvs,
                    Some(ResourceType::Srv) => &mut host.root_srvs,
                    Some(ResourceType::Uav) => &mut host.root_uavs,
                    _ => return refuse(format!("root descriptor parameter {} is read as {kinds:?}", p.slot)),
                };
                if !list.contains(&p.slot) {
                    list.push(p.slot);
                }
            }
            RootType::ImmediateSampler | RootType::ResourceHeap | RootType::SamplerHeap => {}
            RootType::Other(n) => return refuse(format!("a layout parameter of kind {n}")),
        }
    }
    let views_in_tables =
        native.used.iter().any(|u| u.root == RootType::Table && !matches!(u.kind, ResourceType::Sampler));
    if views_in_tables {
        host.root_srvs.push(SLOT_TABLES);
    }
    if f.strides {
        host.root_srvs.push(SLOT_STRIDES);
    }
    // The bytes each raw buffer view of the heap begins early by, as the
    // translation binds them for a program that reads views from tables or
    // the heap.
    if views_in_tables || f.strides {
        host.root_srvs.push(SLOT_SHIFTS);
    }
    if let Some(index) = f.group_base {
        if host.user_data.iter().any(|u| u.index == index) {
            return refuse(format!("user-data dword {index} is the layout's and the group base's"));
        }
        host.user_data.push(UserData { index, slot: 0, root: RootType::Other(USER_GROUP_BASE), dword: 0 });
    }
    for &(words, compare) in &f.samplers {
        let mut s = StaticSampler::from_words(words);
        if compare {
            s.filter |= 0x80;
        }
        host.samplers.push(words);
        host.static_samplers.push(s);
    }
    host.user_data.sort_by_key(|u| u.index);
    WITHOUT.fetch_add(1, Relaxed);
    tracing::debug!(
        hash,
        stage,
        file = %file.path.display(),
        interface = %interface(&host),
        "shader replacement: the program does not translate, the replacement's interface is made from the console \
         layout and its .interface file"
    );
    Some(host)
}

/// Whether the replacement in use for program `hash` picks structures from
/// the view heap (its `.views` file's `heap` line).
pub fn heap_structures(hash: &str) -> bool {
    HEAP.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|h| h == hash)
}

// ------------------------------------------------- CGBJ C3NORT: inputs from other programs at run time
// (`docs/topics/ray-tracing-off.md` "Inputs from other programs")

/// Whether the folder was read (not in unit tests).
fn opened() -> bool {
    FOLDER.get().is_some_and(Result::is_ok)
}

/// The stage name as [`STAGES`] has it.
fn stage_static(stage: &str) -> Option<&'static str> {
    STAGES.iter().find(|s| s.0 == stage).map(|s| s.0)
}

/// The inputs of the replacement in use for program `hash` of `stage` (none without one): what a
/// bind of the program gives `t<SLOT_INPUTS + k>`.
pub(crate) fn inputs_of(hash: &str, stage: &str) -> &'static [Input] {
    if !opened() {
        return &[];
    }
    file(hash, stage).map_or(&[], |f| &f.inputs)
}

/// The places (user-data dword of a table, byte in it) of program `hash` of `stage` whose views
/// the replacements in use read as inputs: what a bind of the program keeps ([`source_bound`]).
pub(crate) fn input_wants(hash: &str, stage: &str) -> Vec<(u32, u32)> {
    static WANTED: OnceLock<HashMap<(u64, &'static str), Vec<(u32, u32)>>> = OnceLock::new();
    if !opened() {
        return Vec::new();
    }
    let wanted = WANTED.get_or_init(|| {
        let mut wanted: HashMap<(u64, &'static str), Vec<(u32, u32)>> = HashMap::new();
        let mut keys: Vec<&(String, &'static str)> =
            files().keys().chain(NORT.get().into_iter().flat_map(HashMap::keys)).collect();
        keys.sort();
        keys.dedup();
        for (hash, stage) in keys {
            // (The file in use: the set without ray tracing's first while it is off.)
            let Some(f) = file(hash, stage) else { continue };
            for i in &f.inputs {
                let at = wanted.entry((i.source, i.stage)).or_default();
                if !at.contains(&(i.table, i.byte)) {
                    at.push((i.table, i.byte));
                }
            }
        }
        wanted
    });
    let (Ok(id), Some(stage)) = (u64::from_str_radix(hash, 16), stage_static(stage)) else {
        return Vec::new();
    };
    wanted.get(&(id, stage)).cloned().unwrap_or_default()
}

/// What a source's table held at an input's place at its last dispatch: the view's record (its
/// index and generation, `crate::descriptor::view_record`; none: no view there), and the frame.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Seen {
    pub(crate) record: Option<(u32, u32)>,
    pub(crate) frame: u64,
}

/// By (source, stage, table, byte).
type SeenMap = HashMap<(u64, &'static str, u32, u32), Seen>;
static SEEN: std::sync::Mutex<Option<SeenMap>> = std::sync::Mutex::new(None);

/// Program `hash` of `stage` is bound for a draw or dispatch, its table at user-data dword `table`
/// holding `record` at byte `byte`: kept for the inputs that read it. The record, not the view: a
/// view whose resource the title releases before a reader's dispatch is found ended there
/// (`crate::descriptor` generations), never another resource made at its address.
pub(crate) fn source_bound(hash: &str, stage: &str, table: u32, byte: u32, record: Option<(u32, u32)>) {
    let (Ok(id), Some(stage)) = (u64::from_str_radix(hash, 16), stage_static(stage)) else {
        return;
    };
    let frame = crate::frame::current();
    SEEN.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new).insert((id, stage, table, byte), Seen {
        record,
        frame,
    });
}

/// What the source of `input` held at its last dispatch, if it has dispatched.
pub(crate) fn source_seen(input: &Input) -> Option<Seen> {
    SEEN.lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .and_then(|s| s.get(&(input.source, input.stage, input.table, input.byte)).copied())
}

/// How a replacement's dispatch found an input ([`input_counted`]); each dispatch counts
/// [`InputGot::Total`] once and exactly one of the bound or null kinds, so they add up to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum InputGot {
    Total,
    /// A view of the source's texture.
    Bound,
    /// Of those bound: the source's dispatch was of an earlier frame (the reader runs before it in a
    /// frame, or on another thread ahead of it); and the reader's list stated no layout of the
    /// texture before the read (the layout is the one the lists before it left).
    Earlier,
    Unstated,
    /// The null view: the source has not dispatched yet, or its table held no view there; its view
    /// ended (the resource released); a view of no texture (a buffer, constants); not made (the
    /// host refused the view or has no texture for it); the reader's list left the texture in a
    /// layout that does not hold a shader's read.
    NoSource,
    Ended,
    NotTexture,
    NotMade,
    Layout,
    /// The inputs switched off (`LARP_REPLACE_INPUTS`, [`inputs_on`]): the null view, nothing
    /// looked up or noted as read.
    Off,
}

static INPUT_COUNTS: [AtomicU64; 10] = [const { AtomicU64::new(0) }; 10];

/// CGBJ C3NORT round 3 (`docs/topics/ray-tracing-off.md` "Inputs from other programs", the
/// switch): `LARP_REPLACE_INPUTS` unset or `1`: on; `0`: off for the whole run;
/// `alternate:<seconds>`: from the world's first frame (the first with 1000 draws or more since
/// the frame before, as `probes/runlog.py` finds the world), off in every odd window of that
/// many seconds and on in the even ones (on before the world). Off: no source's bind keeps its
/// views and every input register gets the null view ([`InputGot::Off`]), so a run compares the
/// two by window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum InputsMode {
    On,
    Off,
    /// Window length in milliseconds.
    Alternate(u64),
}

/// [`InputsMode`] from the variable's text (`None`: unset).
fn inputs_mode_parse(text: Option<&str>) -> Result<InputsMode, String> {
    let Some(text) = text.map(str::trim) else { return Ok(InputsMode::On) };
    match text {
        "" | "1" | "on" => Ok(InputsMode::On),
        "0" | "off" => Ok(InputsMode::Off),
        _ => {
            let seconds = text
                .strip_prefix("alternate:")
                .and_then(|s| s.trim().parse::<f64>().ok())
                .filter(|s| s.is_finite() && *s >= 1.0)
                .ok_or_else(|| format!("LARP_REPLACE_INPUTS={text} is not 0, 1 or alternate:<seconds, 1 or more>"))?;
            Ok(InputsMode::Alternate((seconds * 1000.0) as u64))
        }
    }
}

/// The run's [`InputsMode`] (a value not understood: on, said once).
fn inputs_mode() -> InputsMode {
    static MODE: OnceLock<InputsMode> = OnceLock::new();
    *MODE.get_or_init(|| {
        let text = std::env::var("LARP_REPLACE_INPUTS").ok();
        let mode = inputs_mode_parse(text.as_deref()).unwrap_or_else(|why| {
            tracing::warn!("replacement inputs: {why}; they stay on");
            InputsMode::On
        });
        if mode != InputsMode::On {
            tracing::info!(mode = ?mode, "replacement inputs: LARP_REPLACE_INPUTS (CGBJ C3NORT round 3)");
        }
        mode
    })
}

/// Whether the inputs are on under `mode`, `since_world_ms` after the world's first frame (`None`:
/// before it), and the window (`None` where the mode has none or before the world).
pub(crate) fn inputs_window(mode: InputsMode, since_world_ms: Option<u64>) -> (bool, Option<u64>) {
    match (mode, since_world_ms) {
        (InputsMode::On, _) => (true, None),
        (InputsMode::Off, _) => (false, None),
        (InputsMode::Alternate(_), None) => (true, None),
        (InputsMode::Alternate(every), Some(t)) => {
            let window = t / every.max(1);
            (window % 2 == 0, Some(window))
        }
    }
}

/// Whether the inputs are on now ([`frame_presented`] moves it with the windows).
static INPUTS_ON: AtomicBool = AtomicBool::new(true);
/// The current window (`u64::MAX`: none yet).
static INPUTS_WINDOW: AtomicU64 = AtomicU64::new(u64::MAX);

/// Whether a bind keeps and gives replacements' inputs now.
pub(crate) fn inputs_on() -> bool {
    inputs_mode() != InputsMode::Off && INPUTS_ON.load(Relaxed)
}

/// At the present of `frame`, `drawn` draws run on the host so far (`crate::queue`): finds the
/// world's first frame, and with `alternate` switches the inputs at each window's start, said
/// with the frame.
pub(crate) fn frame_presented(frame: u64, drawn: u64) {
    static LAST: AtomicU64 = AtomicU64::new(0);
    static WORLD: OnceLock<std::time::Instant> = OnceLock::new();
    let mode = inputs_mode();
    let InputsMode::Alternate(every) = mode else { return };
    let before = LAST.swap(drawn, Relaxed);
    if WORLD.get().is_none() && drawn.saturating_sub(before) >= 1000 {
        WORLD.get_or_init(std::time::Instant::now);
        tracing::info!(frame, "replacement inputs: the world's first frame (1000 draws or more); the windows count from here");
    }
    let since = WORLD.get().map(|w| w.elapsed().as_millis() as u64);
    let (on, window) = inputs_window(mode, since);
    let Some(window) = window else { return };
    if INPUTS_WINDOW.swap(window, Relaxed) != window {
        INPUTS_ON.store(on, Relaxed);
        tracing::info!(
            frame,
            window,
            parity = if window % 2 == 0 { "even" } else { "odd" },
            every_s = every as f64 / 1000.0,
            "replacement inputs: switched {} (CGBJ C3NORT round 3, LARP_REPLACE_INPUTS=alternate)",
            if on { "on" } else { "off" }
        );
    }
}

pub(crate) fn input_counted(got: InputGot) {
    INPUT_COUNTS[got as usize].fetch_add(1, Relaxed);
}

/// The first dispatch of `consumer` that read input `k` with a view of a texture: said once per
/// (consumer, k), and the first with the null view once per (consumer, k, why).
pub(crate) fn input_said(consumer: &str, k: u8, input: &Input, got: InputGot, what: impl FnOnce() -> String) {
    static SAID: std::sync::Mutex<Vec<(String, u8, InputGot)>> = std::sync::Mutex::new(Vec::new());
    let mut said = SAID.lock().unwrap_or_else(|e| e.into_inner());
    if said.iter().any(|(c, kk, g)| c == consumer && *kk == k && *g == got) {
        return;
    }
    said.push((consumer.to_owned(), k, got));
    drop(said);
    let source = format!("{:016x}.{}/table {}/byte {:#x}", input.source, input.stage, input.table, input.byte);
    if got == InputGot::Bound {
        tracing::info!("replacement input: {consumer} t{} from {source} ({})", SLOT_INPUTS + k, what());
    } else {
        tracing::info!("replacement input: {consumer} t{} from {source}: the null view ({got:?}: {})", SLOT_INPUTS + k, what());
    }
}

/// Every 30 s in every build (`crate::hostmem`'s cadence), once any replacement read an input:
/// the dispatches' inputs since the start, by how they were found. Its parts add up to the total.
pub(crate) fn inputs_line() {
    let c: Vec<u64> = INPUT_COUNTS.iter().map(|c| c.load(Relaxed)).collect();
    let total = c[InputGot::Total as usize];
    if total == 0 {
        return;
    }
    let n = |g: InputGot| c[g as usize];
    let nulls = n(InputGot::NoSource)
        + n(InputGot::Ended)
        + n(InputGot::NotTexture)
        + n(InputGot::NotMade)
        + n(InputGot::Layout)
        + n(InputGot::Off);
    let bound = n(InputGot::Bound);
    if bound + nulls != total {
        // (Counted on several threads: a dispatch between the loads. Said at the next line.)
        return;
    }
    let window = match INPUTS_WINDOW.load(Relaxed) {
        u64::MAX => "none".to_owned(),
        w => format!("{w} ({})", if w % 2 == 0 { "even" } else { "odd" }),
    };
    tracing::info!(
        total,
        bound,
        earlier_frame = n(InputGot::Earlier),
        layout_unstated = n(InputGot::Unstated),
        null = nulls,
        null_no_source = n(InputGot::NoSource),
        null_ended = n(InputGot::Ended),
        null_not_texture = n(InputGot::NotTexture),
        null_not_made = n(InputGot::NotMade),
        null_layout = n(InputGot::Layout),
        null_switched_off = n(InputGot::Off),
        mode = ?inputs_mode(),
        on_now = inputs_on(),
        window = %window,
        "replacement inputs since the start (CGBJ C3NORT): replacements' reads of other programs' views, bound (of \
         them from an earlier frame's source dispatch, and with no layout stated in the reader's list) and null by why"
    );
}

// ------------------------------------------------- CGBJ C3NORT: replacements' counters at run time
// (`docs/topics/ray-tracing-off.md` "Counters")

/// Whether the replacement in use for program `hash` of `stage` counts ([`Counts`]): a bind of it
/// gives `u<SLOT_RT_COUNTS> space1` the layer's counters' buffer ([`counts_address`]).
pub(crate) fn counts_declared(hash: &str, stage: &str) -> bool {
    opened() && file(hash, stage).is_some_and(|f| f.counts.is_some())
}

/// The counters' buffer: [`COUNTS_BYTES`] in memory the CPU maps (write-back, the card's
/// `shared_buffer`, as `crate::rt`'s counts), zeroed when made, kept for the process's life.
/// Shaders add to it with atomics; the line every 30 s reads it through the mapping.
struct CountsBuffer {
    _buffer: windows::Win32::Graphics::Direct3D12::ID3D12Resource,
    gpu: u64,
    data: usize,
}

// SAFETY: D3D12 objects are free-threaded; `data` is a persistent mapping only read here.
unsafe impl Send for CountsBuffer {}
// SAFETY: as above.
unsafe impl Sync for CountsBuffer {}

static COUNTS_BUFFER: OnceLock<Option<CountsBuffer>> = OnceLock::new();

/// The counters' buffer's card address, made at the first bind of a replacement that counts;
/// `None` if it could not be made (said once; such a dispatch is dropped, as one whose counters
/// `crate::rt` does not have).
pub(crate) fn counts_address() -> Option<u64> {
    COUNTS_BUFFER
        .get_or_init(|| {
            let made = crate::host::host()
                .and_then(|h| h.shared_buffer(crate::hostmem::Pool::Bind, u64::from(COUNTS_BYTES)));
            let Some((buffer, data)) = made else {
                tracing::warn!(
                    "replacement counters: their buffer could not be made; the dispatches of the replacements that \
                     count are dropped"
                );
                return None;
            };
            crate::host::name(&buffer, || "replacement counters (u252 space1)".into());
            // SAFETY: the mapping of a buffer of that many bytes; a live buffer.
            let gpu = unsafe {
                std::ptr::write_bytes(data, 0, COUNTS_BYTES as usize);
                buffer.GetGPUVirtualAddress()
            };
            tracing::info!(bytes = COUNTS_BYTES, "replacement counters: their buffer is made (read every 30 s)");
            Some(CountsBuffer { _buffer: buffer, gpu, data: data as usize })
        })
        .as_ref()
        .map(|b| b.gpu)
}

/// CGBJ C3NORT round 3: dispatches bound with the counters' buffer, by program (its hash's
/// number): a pass whose sums stay 0 while it is bound ran no thread that adds.
static COUNTED_BINDS: std::sync::Mutex<Option<HashMap<u64, u64>>> = std::sync::Mutex::new(None);

/// A dispatch of program `hash` is bound with the counters' buffer.
pub(crate) fn counts_bound(hash: &str) {
    let Ok(id) = u64::from_str_radix(hash, 16) else { return };
    *COUNTED_BINDS.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new).entry(id).or_default() += 1;
}

/// The sums of `c` in the counters' buffer mapped at `data`.
fn sums(data: *const u8, c: &Counts) -> Vec<u64> {
    (0..c.names.len())
        // SAFETY: the mapping holds COUNTS_BYTES and the sums lie within (`inputs`), each on 8
        // bytes; shaders add to them while they are read (a sum may be one add behind).
        .map(|i| unsafe { data.add(c.byte as usize + 8 * i).cast::<u64>().read_volatile() })
        .collect()
}

/// The sums by name (`late`), and each check as passed or FAILED with its two sides: the left
/// from `early`, the right from `late`, read after it. Sums only grow, so a check that holds for
/// the shader's adds holds for those reads too, while the shaders keep adding (one add in flight
/// between them aside). Whether every check passed.
fn sums_text(c: &Counts, early: &[u64], late: &[u64]) -> (String, String, bool) {
    let text = c.names.iter().zip(late).map(|(n, v)| format!("{n}={v}")).collect::<Vec<_>>().join(" ");
    let mut all = true;
    let checks: Vec<String> = c
        .checks
        .iter()
        .map(|k| {
            let sum = |s: &[usize], from: &[u64]| s.iter().map(|&i| u128::from(from[i])).sum::<u128>();
            let (left, right) = (sum(&k.left, early), sum(&k.right, late));
            let passed = left <= right;
            all &= passed;
            if passed {
                format!("{}: passed ({left} <= {right})", check_text(c, k))
            } else {
                format!("{}: FAILED ({left} > {right})", check_text(c, k))
            }
        })
        .collect();
    let checks = if checks.is_empty() { "none stated".to_owned() } else { checks.join(", ") };
    (text, checks, all)
}

/// Every 30 s in every build (`crate::hostmem`'s cadence), once the counters' buffer is made: each
/// counting replacement's sums since the start, by name, and its checks. A failed check is a WARN.
pub(crate) fn counts_line() {
    static IN_USE: OnceLock<Vec<(String, &'static str, &'static Counts)>> = OnceLock::new();
    let Some(buffer) = COUNTS_BUFFER.get().and_then(Option::as_ref) else {
        return;
    };
    let in_use = IN_USE.get_or_init(|| {
        let mut keys: Vec<&(String, &'static str)> =
            files().keys().chain(NORT.get().into_iter().flat_map(HashMap::keys)).collect();
        keys.sort();
        keys.dedup();
        keys.into_iter()
            .filter_map(|(hash, stage)| Some((hash.clone(), *stage, file(hash, stage)?.counts.as_ref()?)))
            .collect()
    });
    let data = buffer.data as *const u8;
    for (hash, stage, c) in in_use {
        let binds = u64::from_str_radix(hash, 16)
            .ok()
            .and_then(|id| COUNTED_BINDS.lock().unwrap_or_else(|e| e.into_inner()).as_ref()?.get(&id).copied())
            .unwrap_or(0);
        let early = sums(data, c);
        let late = sums(data, c);
        let (sums, checks, passed) = sums_text(c, &early, &late);
        if passed {
            tracing::info!(
                hash = %hash,
                stage = *stage,
                byte = format_args!("{:#x}", c.byte),
                binds,
                sums = %sums,
                checks = %checks,
                "replacement counters since the start (CGBJ C3NORT): the sums a replacement added, by name, and its \
                 self-checks"
            );
        } else {
            tracing::warn!(
                hash = %hash,
                stage = *stage,
                byte = format_args!("{:#x}", c.byte),
                binds,
                sums = %sums,
                checks = %checks,
                "replacement counters since the start (CGBJ C3NORT): a self-check FAILED; the sums a replacement \
                 added, by name"
            );
        }
    }
}

/// Programs replaced, files refused and files for programs that do not
/// translate (and have no interface of their own), since the start.
pub fn counts() -> [u64; 3] {
    [REPLACED.load(Relaxed), REFUSED.load(Relaxed), UNTRANSLATED.load(Relaxed)]
}

/// The diagnostics report's line.
#[cfg(feature = "diagnostics")]
pub(crate) fn report() {
    let [replaced, refused, untranslated] = counts();
    let without_translation = WITHOUT.load(Relaxed);
    tracing::debug!(
        replaced,
        without_translation,
        refused,
        untranslated,
        "shader replacements since the start: programs replaced, of which without a translation (an interface \
         from the layout), files refused (when the folder was read or at the program's first use), files for \
         programs that do not translate"
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn host() -> HostShader {
        HostShader {
            stage: HwStage::Cs,
            dxil: Vec::new(),
            user_data: vec![UserData { index: 0, slot: 1, root: RootType::Table, dword: 0 }],
            samplers: Vec::new(),
            static_samplers: Vec::new(),
            root_cbvs: Vec::new(),
            root_srvs: vec![SLOT_TABLES, SLOT_SHIFTS],
            root_uavs: vec![3],
            root_indexed_views: Vec::new(),
            half_views: Vec::new(),
            half_accesses: 0,
            lds_meetings: [0; 2],
            constant_reads: Vec::new(),
            slot_views: Vec::new(),
        }
    }

    /// CGBJ C3NORT: a file of the set without ray tracing gets the interface of the walk's
    /// translation without the structure views [`with_views`] declares: what is left is the
    /// translation's own, as before the views were added.
    #[test]
    fn the_set_without_ray_tracing_binds_no_structure() {
        let plain = host();
        let views = [
            View { k: 0, slot: 1, dword: 8, positions: true },
            View { k: 2, slot: 1, dword: 48, positions: false },
        ];
        let mut traced = with_views(&plain, &views).expect("views at free places");
        assert!(traced.root_srvs.iter().any(|&s| is_rtas_slot(s)));
        assert!(traced.root_uavs.contains(&crate::rt::SLOT_POOL));
        without_views(&mut traced);
        assert_eq!(traced.root_srvs, plain.root_srvs);
        assert_eq!(traced.root_uavs, plain.root_uavs);
        assert_eq!(traced.user_data.len(), plain.user_data.len());
        assert!(!traced.user_data.iter().any(|u| matches!(u.root, RootType::Other(k) if k >= USER_RTAS && k < USER_RTAS + u32::from(RTAS_VIEWS))));
    }

    /// CGBJ C3NORT: an `.inputs` file's lines, comments and blank lines.
    #[test]
    fn inputs_are_read_from_their_lines() {
        let text = "# the radiance cache and the depth\n t240 from e6d8226a6870f577 compute table 5 byte 0x40 # a UAV\n\n\
                    t242 from 3102e95d21de2555 compute table 5 byte 20\n";
        let read = inputs(text).expect("two inputs");
        assert_eq!(read.counts, None);
        assert_eq!(
            read.inputs,
            vec![
                Input { k: 0, source: 0xe6d8_226a_6870_f577, stage: "compute", table: 5, byte: 0x40 },
                Input { k: 2, source: 0x3102_e95d_21de_2555, stage: "compute", table: 5, byte: 0x20 },
            ]
        );
    }

    /// CGBJ C3NORT: what an `.inputs` file is refused for, each with why.
    #[test]
    fn inputs_are_refused_with_why() {
        const GOOD: &str = "t240 from e6d8226a6870f577 compute table 5 byte 0x40";
        let twice = format!("{GOOD}\n{GOOD}");
        for (text, says) in [
            ("u240 from e6d8226a6870f577 compute table 5 byte 0x40", "is not t<number>"),
            ("t24x from e6d8226a6870f577 compute table 5 byte 0x40", "is not t<number>"),
            ("t244 from e6d8226a6870f577 compute table 5 byte 0x40", "the inputs are t240..t243"),
            ("t239 from e6d8226a6870f577 compute table 5 byte 0x40", "the inputs are t240..t243"),
            ("t240 from e6d8226a6870f577 geometry table 5 byte 0x40", "stage geometry"),
            ("t240 from E6D8226A6870F577 compute table 5 byte 0x40", "16 lower-case hex digits"),
            ("t240 from e6d8226a compute table 5 byte 0x40", "16 lower-case hex digits"),
            ("t240 from e6d8226a6870f577 compute table x byte 0x40", "not a decimal user-data dword"),
            ("t240 from e6d8226a6870f577 compute table 5 byte zz", "is not hex"),
            ("t240 from e6d8226a6870f577 compute table 5 byte 0x44", "not the start of a view descriptor"),
            ("t240 e6d8226a6870f577 compute table 5 byte 0x40", "not of that form"),
            ("t240 from e6d8226a6870f577 compute table 5 byte 0x40 extra", "not of that form"),
            (twice.as_str(), "t240 declared twice"),
            ("# nothing\n\n", "declares no input"),
        ] {
            let why = inputs(text).expect_err(text);
            assert!(why.contains(says), "{text:?}: {why:?} does not say {says:?}");
        }
    }

    /// CGBJ C3NORT: a `counts` line and its checks, with or without inputs; the counters bind
    /// the layer's buffer as a raw UAV at u252 space1 only where they are declared.
    #[test]
    fn counts_are_read_with_their_checks() {
        let text = "t240 from e6d8226a6870f577 compute table 5 byte 0x40\n\
                    counts byte 0x40 u64 marched hits refused_facing refused_off # the march's\n\
                    check hits + refused_facing + refused_off <= marched\ncheck hits <= marched + refused_off\n";
        let read = inputs(text).expect("an input and counts");
        assert_eq!(read.inputs.len(), 1);
        let c = read.counts.expect("counts");
        assert_eq!(c.byte, 0x40);
        assert_eq!(c.names, ["marched", "hits", "refused_facing", "refused_off"]);
        assert_eq!(c.bytes(), 0x40..0x60);
        assert_eq!(
            c.checks,
            vec![Check { left: vec![1, 2, 3], right: vec![0] }, Check { left: vec![1], right: vec![0, 3] }]
        );
        assert_eq!(
            counts_text(Some(&c)),
            "u252 space1 bytes 0x40..0x60: marched hits refused_facing refused_off; checks hits + refused_facing + \
             refused_off <= marched, hits <= marched + refused_off"
        );
        // Counts alone are a declaration.
        let alone = inputs("counts byte 0 u64 a\n").expect("counts alone");
        assert!(alone.inputs.is_empty() && alone.counts.is_some());
        // Bound where declared only.
        let raw = Binding { kind: 7, space: ROOT_CBV_SPACE, lower: 252, upper: 252, structure: false };
        let mut h = host();
        with_counts(&mut h, None);
        assert!(!declared(&h, &raw, 252), "not declared without counts");
        with_counts(&mut h, Some(&c));
        assert!(declared(&h, &raw, 252));
        // Sums and checks as the line says them: the left side read first, the right after.
        let (sums, checks, passed) = sums_text(&c, &[10, 4, 3, 2], &[11, 5, 3, 2]);
        assert_eq!(sums, "marched=11 hits=5 refused_facing=3 refused_off=2");
        assert_eq!(checks, "hits + refused_facing + refused_off <= marched: passed (9 <= 11), hits <= marched + refused_off: passed (4 <= 13)");
        assert!(passed);
        let (_, checks, passed) = sums_text(&c, &[5, 4, 3, 2], &[5, 4, 3, 2]);
        assert!(!passed);
        assert!(checks.starts_with("hits + refused_facing + refused_off <= marched: FAILED (9 > 5)"), "{checks}");
    }

    /// CGBJ C3NORT round 3: the miss passes' own `.inputs` files read: ten counters each, the
    /// entry counters last, their blocks apart, and both checks.
    #[test]
    fn the_miss_passes_count_ten_sums_apart() {
        let set = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("shaders").join("replace-nort");
        let read = |hash: &str| {
            let text = std::fs::read_to_string(set.join(format!("{hash}.compute.inputs"))).expect("the file");
            inputs(&text).expect("it reads").counts.expect("counts")
        };
        let (b48d, o6bb) = (read("b48d48f8304e5bd3"), read("06bb6e728c7c99bf"));
        for c in [&b48d, &o6bb] {
            assert_eq!(c.names.len(), 10);
            assert_eq!(&c.names[8..], ["threads", "threads_with_ray"]);
            let texts: Vec<String> = c.checks.iter().map(|k| check_text(c, k)).collect();
            assert_eq!(texts, ["hits + refused_facing + refused_off <= marched", "threads_with_ray <= threads"]);
        }
        assert_eq!((b48d.bytes(), o6bb.bytes()), (0..0x50, 0x80..0xd0));
    }

    /// CGBJ C3NORT (`docs/topics/ray-tracing-off.md` "The dark shade"): the restored miss passes
    /// read their tables as the translation does, and the `views` line is read once, in one form.
    #[test]
    fn the_miss_passes_read_their_views_as_the_translation() {
        let set = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("shaders").join("replace-nort");
        for hash in ["b48d48f8304e5bd3", "06bb6e728c7c99bf"] {
            let text = std::fs::read_to_string(set.join(format!("{hash}.compute.inputs"))).expect("the file");
            assert!(inputs(&text).expect("it reads").as_translation, "{hash}");
        }
        assert!(!inputs("counts byte 0 u64 a\n").expect("counts alone").as_translation);
        assert!(inputs("views as the translation # its slots\n").expect("the line alone").as_translation);
        for bad in ["views\n", "views as translation\n", "views as the translation\nviews as the translation\n"] {
            assert!(inputs(bad).is_err(), "{bad}");
        }
    }

    /// CGBJ C3NORT round 3: `LARP_REPLACE_INPUTS` and the windows it switches by.
    #[test]
    fn the_inputs_switch_by_window_parity() {
        assert_eq!(inputs_mode_parse(None), Ok(InputsMode::On));
        assert_eq!(inputs_mode_parse(Some("1")), Ok(InputsMode::On));
        assert_eq!(inputs_mode_parse(Some("0")), Ok(InputsMode::Off));
        assert_eq!(inputs_mode_parse(Some("alternate:20")), Ok(InputsMode::Alternate(20_000)));
        assert_eq!(inputs_mode_parse(Some(" alternate:2.5 ")), Ok(InputsMode::Alternate(2_500)));
        for bad in ["alternate:", "alternate:0", "alternate:x", "2", "alternate:-5"] {
            assert!(inputs_mode_parse(Some(bad)).is_err(), "{bad}");
        }
        let alt = InputsMode::Alternate(20_000);
        assert_eq!(inputs_window(alt, None), (true, None), "on before the world");
        assert_eq!(inputs_window(alt, Some(0)), (true, Some(0)));
        assert_eq!(inputs_window(alt, Some(19_999)), (true, Some(0)));
        assert_eq!(inputs_window(alt, Some(20_000)), (false, Some(1)), "odd windows off");
        assert_eq!(inputs_window(alt, Some(45_000)), (true, Some(2)));
        assert_eq!(inputs_window(alt, Some(61_000)), (false, Some(3)));
        assert_eq!(inputs_window(InputsMode::Off, Some(45_000)), (false, None));
        assert_eq!(inputs_window(InputsMode::On, Some(25_000)), (true, None));
    }

    /// CGBJ C3NORT: what a `counts` or `check` line is refused for, each with why.
    #[test]
    fn counts_are_refused_with_why() {
        let long = format!("counts byte 0 u64 {}", (0..33).map(|i| format!("c{i}")).collect::<Vec<_>>().join(" "));
        for (text, says) in [
            ("counts byte 0x4 u64 a", "not a multiple of 8"),
            ("counts byte zz u64 a", "is not hex"),
            ("counts byte 0 u64", "0 counters named"),
            (long.as_str(), "33 counters named"),
            ("counts byte 0xff8 u64 a b", "past the counters' buffer"),
            ("counts byte 0 u64 a A", "counter A is not of lower-case"),
            ("counts byte 0 u64 a b a", "counter a named twice"),
            ("counts 0 u64 a", "not of that form"),
            ("counts byte 0 u32 a", "not of that form"),
            ("counts byte 0 u64 a\ncounts byte 8 u64 b", "counts declared twice"),
            ("check a <= b", "a check with no counts line"),
            ("counts byte 0 u64 a b\ncheck a b", "no <="),
            ("counts byte 0 u64 a b\ncheck a < b", "no <="),
            ("counts byte 0 u64 a b\ncheck a <= c", "c is not a counter"),
            ("counts byte 0 u64 a b\ncheck a b <= b", "not names joined by +"),
            ("counts byte 0 u64 a b\ncheck <= b", "not names joined by +"),
            ("counts byte 0 u64 a b\ncheck a + <= b", "not names joined by +"),
            ("# nothing", "declares no input, no counts and no views line"),
        ] {
            let why = inputs(text).expect_err(text);
            assert!(why.contains(says), "{text:?}: {why:?} does not say {says:?}");
        }
    }

    /// CGBJ C3NORT, on the card: a program compiled as the set is (dxc, `cs_6_6`), adding its
    /// wave's sums with 64-bit atomics at u252 space1 as gi.hlsli's `gi_count` does, bound as the
    /// layer binds a counting replacement (a root UAV of a buffer the CPU maps, `shared_buffer`'s
    /// kind), lands its sums where the 30 s line reads them ([`sums`]), past 32 bits too; the
    /// bytes before its block stay 0, and the checks come out as their sums say.
    #[test]
    fn a_replacements_counter_adds_land_in_its_sums() {
        use crate::ported::testcard::Card;
        use windows::Win32::Graphics::Direct3D12::*;
        let c = inputs(
            "counts byte 0x40 u64 threads even high\ncheck even <= threads\ncheck threads <= even\n",
        )
        .expect("counts")
        .counts
        .expect("counts");
        let source = "RWByteAddressBuffer counts : register(u252, space1);\n\
             [numthreads(64, 1, 1)] void main(uint3 id : SV_DispatchThreadID) {\n\
               uint64_t v[3];\n\
               v[0] = WaveActiveSum(uint64_t(1));\n\
               v[1] = WaveActiveSum(uint64_t((id.x & 1u) == 0u ? 1u : 0u));\n\
               v[2] = WaveActiveSum(uint64_t(1) << 32);\n\
               if (WaveIsFirstLane()) {\n\
                 [unroll] for (uint k = 0u; k < 3u; k++) { uint64_t o; counts.InterlockedAdd64(64u + 8u * k, v[k], o); }\n\
               }\n\
             }\n";
        let code = dxc_compute(source);
        let mut card = Card::new();
        let device = card.device.clone();
        let params = [D3D12_ROOT_PARAMETER1 {
            ParameterType: D3D12_ROOT_PARAMETER_TYPE_UAV,
            Anonymous: D3D12_ROOT_PARAMETER1_0 {
                Descriptor: D3D12_ROOT_DESCRIPTOR1 {
                    ShaderRegister: u32::from(SLOT_RT_COUNTS),
                    RegisterSpace: ROOT_CBV_SPACE,
                    Flags: D3D12_ROOT_DESCRIPTOR_FLAG_NONE,
                },
            },
            ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
        }];
        let (root, _) = crate::pipeline::host::root_signature(&device, &params, &[], true).expect("made");
        let desc = D3D12_COMPUTE_PIPELINE_STATE_DESC {
            // SAFETY: a borrowed pointer the description never releases.
            pRootSignature: unsafe { std::mem::transmute_copy(&root) },
            CS: D3D12_SHADER_BYTECODE { pShaderBytecode: code.as_ptr().cast(), BytecodeLength: code.len() },
            ..Default::default()
        };
        // SAFETY: a live description.
        let pso: ID3D12PipelineState = unsafe { device.CreateComputePipelineState(&desc) }.expect("a pipeline");
        let (buffer, data, gpu) = card.shared(u64::from(COUNTS_BYTES));
        const GROUPS: u64 = 256;
        // SAFETY: an open list; everything it names lives until it ran.
        unsafe {
            let l = &card.list;
            l.SetComputeRootSignature(&root);
            l.SetPipelineState(&pso);
            l.SetComputeRootUnorderedAccessView(0, gpu);
            l.Dispatch(GROUPS as u32, 1, 1);
            l.Dispatch(GROUPS as u32, 1, 1);
        }
        card.run();
        let threads = 2 * GROUPS * 64;
        let late = sums(data, &c);
        assert_eq!(late, [threads, threads / 2, threads << 32]);
        let before = Counts { byte: 0, names: (0..8).map(|i| i.to_string()).collect(), checks: Vec::new() };
        assert_eq!(sums(data, &before), [0; 8], "the bytes before the block");
        let (text, checks, passed) = sums_text(&c, &late, &late);
        assert_eq!(text, format!("threads={threads} even={} high={}", threads / 2, threads << 32));
        assert!(!passed);
        assert_eq!(
            checks,
            format!("even <= threads: passed ({} <= {threads}), threads <= even: FAILED ({threads} > {})", threads / 2, threads / 2)
        );
        drop(buffer);
    }

    /// A compute program from HLSL as `apps/larp/build.rs` compiles the sets (dxc: `DXC`, else
    /// the newest of the Windows Kits; `cs_6_6`). Panics without a compiler.
    fn dxc_compute(source: &str) -> Vec<u8> {
        let dxc = std::env::var_os("DXC").filter(|d| !d.is_empty()).map(PathBuf::from).or_else(|| {
            let mut found: Vec<PathBuf> = std::fs::read_dir(r"C:\Program Files (x86)\Windows Kits\10\bin")
                .into_iter()
                .flatten()
                .flatten()
                .map(|v| v.path().join("x64").join("dxc.exe"))
                .filter(|e| e.is_file())
                .collect();
            found.sort();
            found.pop()
        });
        let dxc = dxc.expect("dxc (DXC names it, or the Windows Kits have it)");
        let exe = std::env::current_exe().expect("the test's path");
        let dir = exe.parent().expect("its folder").join(format!("c3nort-counts-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("made");
        let (from, to) = (dir.join("counts.hlsl"), dir.join("counts.dxil"));
        std::fs::write(&from, source).expect("written");
        let run = std::process::Command::new(&dxc)
            .args(["-nologo", "-T", "cs_6_6", "-E", "main", "-HV", "2021", "-O3", "-Qstrip_reflect"])
            .arg(&from)
            .arg("-Fo")
            .arg(&to)
            .output()
            .expect("dxc runs");
        let code = std::fs::read(&to);
        std::fs::remove_dir_all(&dir).ok();
        assert!(run.status.success(), "dxc: {}", String::from_utf8_lossy(&run.stderr));
        code.expect("compiled")
    }

    /// CGBJ C3NORT: an `.inputs` file with no container beside it is refused at the folder's
    /// read (counted), and makes no file.
    #[test]
    fn inputs_without_their_replacement_are_refused() {
        // (A folder beside the test's own program: in its build folder.)
        let exe = std::env::current_exe().expect("the test's path");
        let dir = exe.parent().expect("its folder").join(format!("c3nort-inputs-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("made");
        std::fs::write(dir.join("0123456789abcdef.compute.inputs"), "t240 from e6d8226a6870f577 compute table 5 byte 0x40\n")
            .expect("written");
        let before = REFUSED.load(Relaxed);
        let read = read(&dir);
        std::fs::remove_dir_all(&dir).ok();
        let files = read.expect("the folder reads");
        assert!(files.is_empty());
        assert!(REFUSED.load(Relaxed) > before, "the inputs are refused");
    }

    /// CGBJ C3NORT: a texture (a typed SRV) binds at an input's register only where its
    /// replacement declares that input, and nothing else binds there.
    #[test]
    fn an_input_binds_a_texture_at_its_register_only() {
        let mut h = host();
        let typed = |r: u32| Binding { kind: 3, space: ROOT_CBV_SPACE, lower: r, upper: r, structure: false };
        assert!(!declared(&h, &typed(240), 240), "not declared without the input");
        with_inputs(&mut h, &[Input { k: 0, source: 1, stage: "compute", table: 5, byte: 0x40 }]);
        assert!(declared(&h, &typed(240), 240));
        assert!(!declared(&h, &typed(241), 241), "another input is not declared");
        assert!(!declared(&h, &Binding { kind: 4, ..typed(240) }, 240), "a raw view does not bind there");
        assert!(!declared(&h, &typed(u32::from(SLOT_TABLES)), u32::from(SLOT_TABLES)), "a texture binds at inputs only");
        assert!(interface(&h).ends_with("; inputs t space1 [240]"), "{}", interface(&h));
    }

    /// CGBJ C3NORT: an unordered view's words as a shader view's, per dimension.
    #[test]
    fn an_unordered_view_is_read_as_a_shader_view_of_its_texture() {
        // 2D: format, dimension, mip 2, plane 1.
        let s = crate::descriptor::host::srv_of_unordered(&[2, 4, 2, 1, 0, 0, 0, 0, 0, 0]).expect("2D");
        assert_eq!(s, [2, 4, 0x1688, 0, 2, 1, 1, 0, 0, 0]);
        // 2D array: mip 1, slices 3..5, plane 0.
        let s = crate::descriptor::host::srv_of_unordered(&[10, 5, 1, 3, 2, 0, 0, 0, 0, 0]).expect("2D array");
        assert_eq!(s, [10, 5, 0x1688, 0, 1, 1, 3, 2, 0, 0]);
        // 3D: every slice of mip 0.
        let s = crate::descriptor::host::srv_of_unordered(&[2, 8, 0, 4, 8, 0, 0, 0, 0, 0]).expect("3D");
        assert_eq!(s, [2, 8, 0x1688, 0, 0, 1, 0, 0, 0, 0]);
        assert!(crate::descriptor::host::srv_of_unordered(&[0, 1, 0, 0, 16, 0, 0, 0, 0, 0]).is_none(), "a buffer's");
    }

    /// CGBJ C3NORT, on the card: a source program writes a texel through an unordered view made
    /// from the title's words; a reader with the layer's input parameter (a one-view table at
    /// `t240 space1`, `pipeline::host::input_range`) reads that texel and the texture's size
    /// through the shader view made from those words (`srv_of_unordered`), and zeros and size 0
    /// through the null input view (`null_view_on`). Not the bind's own path (`crate::draw`
    /// `replacement_input`), which needs the title's heaps.
    #[test]
    fn an_input_reads_the_texel_its_source_wrote() {
        use crate::descriptor::host::{null_view_on, srv_desc, srv_of_unordered, uav_desc};
        use crate::ported::testcard::{Card, compute_program, word};
        use windows::Win32::Graphics::Direct3D12::*;
        use windows::Win32::Graphics::Dxgi::Common::*;
        let mut card = Card::new();
        let device = card.device.clone();
        // SAFETY (this block): plain creations on the test's device.
        let (heap, texture) = unsafe {
            let heap: ID3D12DescriptorHeap = device
                .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                    Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
                    NumDescriptors: 3,
                    Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                    NodeMask: 0,
                })
                .expect("a view heap");
            let mut texture: Option<ID3D12Resource> = None;
            device
                .CreateCommittedResource(
                    &D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() },
                    D3D12_HEAP_FLAG_NONE,
                    &D3D12_RESOURCE_DESC {
                        Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
                        Width: 4,
                        Height: 2,
                        DepthOrArraySize: 1,
                        MipLevels: 1,
                        Format: DXGI_FORMAT_R32G32B32A32_FLOAT,
                        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                        Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
                        ..Default::default()
                    },
                    D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                    None,
                    &mut texture,
                )
                .expect("a texture");
            (heap, texture.expect("a texture"))
        };
        // SAFETY: a plain query.
        let step = u64::from(unsafe { device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV) });
        // SAFETY: plain queries of a live heap.
        let (cpu0, gpu0) = unsafe { (heap.GetCPUDescriptorHandleForHeapStart(), heap.GetGPUDescriptorHandleForHeapStart()) };
        let cpu = |i: u64| D3D12_CPU_DESCRIPTOR_HANDLE { ptr: cpu0.ptr + (i * step) as usize };
        let gpu = |i: u64| D3D12_GPU_DESCRIPTOR_HANDLE { ptr: gpu0.ptr + i * step };
        // The title's words of a 2D unordered view (R32G32B32A32_FLOAT, mip 0, plane 0): slot 0;
        // the shader view made from them: slot 1; the null input view: slot 2.
        let uav = [2u32, 4, 0, 0, 0, 0, 0, 0, 0, 0];
        let srv = srv_of_unordered(&uav).expect("a 2D view's");
        // SAFETY: slots of the heap; a live texture.
        unsafe {
            device.CreateUnorderedAccessView(&texture, None::<&ID3D12Resource>, Some(&uav_desc(&uav)), cpu(0));
            device.CreateShaderResourceView(&texture, Some(&srv_desc(&srv)), cpu(1));
        }
        null_view_on(&device, cpu(2));
        let table = |range: D3D12_DESCRIPTOR_RANGE1, keep: &mut Vec<Box<D3D12_DESCRIPTOR_RANGE1>>| {
            keep.push(Box::new(range));
            D3D12_ROOT_PARAMETER1 {
                ParameterType: D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE,
                Anonymous: D3D12_ROOT_PARAMETER1_0 {
                    DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE1 {
                        NumDescriptorRanges: 1,
                        pDescriptorRanges: &**keep.last().expect("pushed"),
                    },
                },
                ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
            }
        };
        let mut ranges = Vec::new();
        let source_params = [table(
            D3D12_DESCRIPTOR_RANGE1 {
                RangeType: D3D12_DESCRIPTOR_RANGE_TYPE_UAV,
                NumDescriptors: 1,
                BaseShaderRegister: 0,
                RegisterSpace: 0,
                Flags: D3D12_DESCRIPTOR_RANGE_FLAG_DESCRIPTORS_VOLATILE | D3D12_DESCRIPTOR_RANGE_FLAG_DATA_VOLATILE,
                OffsetInDescriptorsFromTableStart: 0,
            },
            &mut ranges,
        )];
        let reader_params = [
            D3D12_ROOT_PARAMETER1 {
                ParameterType: D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS,
                Anonymous: D3D12_ROOT_PARAMETER1_0 {
                    Constants: D3D12_ROOT_CONSTANTS { ShaderRegister: 0, RegisterSpace: 0, Num32BitValues: 1 },
                },
                ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
            },
            table(crate::pipeline::host::input_range(SLOT_INPUTS), &mut ranges),
            D3D12_ROOT_PARAMETER1 {
                ParameterType: D3D12_ROOT_PARAMETER_TYPE_UAV,
                Anonymous: D3D12_ROOT_PARAMETER1_0 {
                    Descriptor: D3D12_ROOT_DESCRIPTOR1 {
                        ShaderRegister: 0,
                        RegisterSpace: 0,
                        Flags: D3D12_ROOT_DESCRIPTOR_FLAG_DATA_VOLATILE,
                    },
                },
                ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
            },
        ];
        let (source_root, _) = crate::pipeline::host::root_signature(&device, &source_params, &[], true).expect("made");
        let (reader_root, _) = crate::pipeline::host::root_signature(&device, &reader_params, &[], true).expect("made");
        let pso = |root: &ID3D12RootSignature, code: &[u8]| -> ID3D12PipelineState {
            let desc = D3D12_COMPUTE_PIPELINE_STATE_DESC {
                // SAFETY: a borrowed pointer the description never releases.
                pRootSignature: unsafe { std::mem::transmute_copy(root) },
                CS: D3D12_SHADER_BYTECODE { pShaderBytecode: code.as_ptr().cast(), BytecodeLength: code.len() },
                ..Default::default()
            };
            // SAFETY: a live description.
            unsafe { device.CreateComputePipelineState(&desc) }.expect("a pipeline")
        };
        let source = compute_program(
            "RWTexture2D<float4> o : register(u0);\n\
             [numthreads(1, 1, 1)] void main() { o[uint2(2, 1)] = float4(1.5, 2.5, 3.5, 4.5); }",
        );
        let reader = compute_program(
            "cbuffer C : register(b0) { uint at; }\nTexture2D<float4> input : register(t240, space1);\n\
             RWByteAddressBuffer o : register(u0);\n\
             [numthreads(1, 1, 1)] void main() {\n\
               uint w, h; input.GetDimensions(w, h);\n\
               o.Store4(at, asuint(input.Load(int3(2, 1, 0))));\n\
               o.Store2(at + 16, uint2(w, h));\n\
             }",
        );
        let (source_pso, reader_pso) = (pso(&source_root, &source), pso(&reader_root, &reader));
        let (buffer, data, out) = card.shared(256);
        // SAFETY: an open list; everything it names lives until it ran.
        unsafe {
            let l = &card.list;
            l.SetDescriptorHeaps(&[Some(heap.clone())]);
            l.SetComputeRootSignature(&source_root);
            l.SetPipelineState(&source_pso);
            l.SetComputeRootDescriptorTable(0, gpu(0));
            l.Dispatch(1, 1, 1);
            l.ResourceBarrier(&[crate::host::transition(
                &texture,
                D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
            )]);
            l.SetComputeRootSignature(&reader_root);
            l.SetPipelineState(&reader_pso);
            l.SetComputeRootUnorderedAccessView(2, out);
            l.SetComputeRoot32BitConstant(0, 0, 0);
            l.SetComputeRootDescriptorTable(1, gpu(1));
            l.Dispatch(1, 1, 1);
            l.SetComputeRoot32BitConstant(0, 32, 0);
            l.SetComputeRootDescriptorTable(1, gpu(2));
            l.Dispatch(1, 1, 1);
        }
        card.run();
        let words: Vec<u32> = (0..14).map(|k| word(data, k)).collect();
        assert_eq!(&words[..6], &[1.5f32.to_bits(), 2.5f32.to_bits(), 3.5f32.to_bits(), 4.5f32.to_bits(), 4, 2]);
        assert_eq!(&words[8..14], &[0; 6], "the null input view reads zeros and size 0");
        drop((buffer, texture, heap));
    }
}
