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
//! C3NORT: `<hash>.<stage>.inputs` beside a container gives the replacement views that
//! another program of the frame bound ([`Input`], `docs/topics/ray-tracing-off.md` "Inputs from
//! other programs"): `t<SLOT_INPUTS + k> space1`, each a one-view table the layer makes at the
//! replacement's dispatch from what the source program's table held at its last dispatch.
//! A `counts` line there gives it counters ([`Counts`], "Counters" in the same topic): 64-bit sums
//! it adds to in a buffer of the layer's at `u<SLOT_RT_COUNTS> space1`, logged every 30 s by name
//! with the self-checks its `check` lines state. A line `openings` gives it the openings of the
//! title's rooms to the outside at `t<SLOT_OPENINGS> space1` (`crate::openings`).
//!
//! C3NORT fx78: the fixes' switch (`shaders/replace-nort/README.md` "The fixes' switch"): one word,
//! `LARP_NORT_FLAGS` ([`FlagsMode`]), written into the counters' buffer at [`NORT_FLAGS_AT`] behind a
//! submission when it changes ([`counts_copy`]), read there by every counting replacement through
//! `flags.hlsli`'s `nort_flag(bit)`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};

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
    /// C3NORT: a file of the set without ray tracing ([`NORT`]).
    nort: bool,
    /// C3NORT: the views of other programs its `.inputs` file declares (none without one).
    inputs: Vec<Input>,
    /// C3NORT: the counters its `.inputs` file declares (none without a `counts` line).
    counts: Option<Counts>,
    /// C3NORT: its `.inputs` file has the line `views as the translation`
    /// ([`Declared::as_translation`]).
    as_translation: bool,
    /// C3NORT: its `.inputs` file has the line `openings` ([`SLOT_OPENINGS`]).
    openings: bool,
}

/// C3NORT: the bytes of the replacements' counters' buffer (`u<SLOT_RT_COUNTS> space1`), and
/// the most sums one `counts` line names. 4 KB and, from 0x1000, 384 bytes more (phone63: the 4 KB were
/// full; 34992f2b65a789a5's sums at 0x1000, phone65: 6a62009bc6a4146e's at 0x1040), shadow70: the distant
/// sun-shadow files' at 0x1080..0x1140 (siblings75: the title's tile lists at 0x1100), lamps72: the lamps' at 0x1140.
pub const COUNTS_BYTES: u32 = 0x1180;
/// C3HUNT: and more of them behind the state, where the first bytes are full: copied back behind those in each slot
/// ([`SLOT_BYTES`]). 84cab312955c0693's at its start; then, in a dev build, what the lamps' memory does
/// (lamp_history.hlsli `LAMP_HISTORY_SUMS_AT`).
pub(crate) const SUMS_AT: u32 = LOOK_AT + LOOK_BYTES;
// C3HUNT: in dev, b48d's eight cascade sums (meter.hlsli), then two room arrival counts (roomcells.hlsli).
// C3HUNT: the dev resolve probe follows those counts, 16 words of 8 bytes per band.
const SUMS_BYTES: u32 = if cfg!(any(test, feature = "monitors")) { 0x250 } else { 0x100 };
/// C3HUNT: what one copy of the sums takes: the first bytes of the buffer, then its last.
const SLOT_BYTES: u32 = COUNTS_BYTES + SUMS_BYTES + if cfg!(feature = "monitors") { 48 } else { 0 };

// C3HUNT: the dev copy alone includes the rooms' readiness, after the sums.
#[cfg(feature = "monitors")]
mod room_ready;
/// C3NORT: the counters' buffer on the card: what is copied back ([`COUNTS_BYTES`]) and the
/// rooms' cells' head and cells behind it (roomcells.hlsli `RC_HEAD_AT`, `RC_AT`, `RC_CELLS`, `RC_BYTES`),
/// then the day rays' kept light by opening place and way out (`RC_DAY_AT`, 32 places of `RC_DAY_BINS`
/// of `RC_DAY_BYTES`, ghost59), which are not; then the fixes' switch and first daylight blend ([`NORT_FLAGS_AT`], 16 bytes); then the
/// irradiance cache's room rays per entry ([`IC_ROOM_AT`]); then the primary probes' rooms per entry ([`PRIMARY_ROOM_AT`]);
/// then what was seen standing in the rooms' openings ([`LOOK_AT`]); then the sums the first bytes had no room for ([`SUMS_AT`]).
pub(crate) const STATE_BYTES: u32 = SUMS_AT + SUMS_BYTES;
/// C3NORT, switch bit 9 `roomb58e` (`shaders/replace-nort/icroom.hlsli` `ICR_AT`; `docs/topics/ray-tracing-off.md`
/// "The irradiance cache's rooms"): per irradiance-cache entry (32768, the title's count buffers' words) a half word,
/// the entry's rays b58eb3ca6ee46427 found meeting the camera's room since efc24eb5fd16cf7a last took them.
pub(crate) const IC_ROOM_AT: u32 = NORT_FLAGS_AT + 16;
const IC_ROOM_BYTES: u32 = 32768 * 2;
/// C3NORT r85, switch bit 13 `roomprimary` (`shaders/replace-nort/iproom.hlsli` `IPR_AT`; `docs/topics/ray-tracing-off.md`
/// "The primary probes' rooms"): per primary probe entry (131072, the 17 bits of the virtual table's entry index) a half
/// word, 0x8000 | the region 3592426e3e9142d8 found for the probe, which fb351395fc26d2d8 takes and empties.
pub(crate) const PRIMARY_ROOM_AT: u32 = IC_ROOM_AT + IC_ROOM_BYTES;
const PRIMARY_ROOM_BYTES: u32 = 131072 * 2;
/// C3NORT r97, switch bit 5 `doorsees06bb` (`shaders/replace-nort/openings.hlsli` `NORT_LOOK_AT`, `NORT_LOOK_BYTES`;
/// `docs/topics/ray-tracing-off.md` "Indoors"): per opening's place ([`crate::openings::MOST`]) its tag and, in 32 x 4 bins of
/// it, which were seen and which of them open.
pub(crate) const LOOK_AT: u32 = PRIMARY_ROOM_AT + PRIMARY_ROOM_BYTES;
const LOOK_BYTES: u32 = crate::openings::MOST as u32 * 48;
/// C3NORT fx78 (`shaders/replace-nort/README.md` "The fixes' switch"): the byte of the counters' buffer
/// holding the run's flags word (`LARP_NORT_FLAGS`, [`FlagsMode`]), which every replacement reading
/// `flags.hlsli`'s `nort_flag` reads there: past the day rays' table (roomcells.hlsli `RC_DAY_AT` and its bytes).
pub(crate) const NORT_FLAGS_AT: u32 = 0x11c0 + 4096 * 64 + 32 * 16 * 80;
const COUNTS_MOST: usize = 32;

/// C3NORT (`docs/topics/ray-tracing-off.md` "Counters"): what a replacement counts, a line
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
    /// Sums at other places of the buffer, from lines `more byte <hex> u64 <name>...` after the
    /// `counts` line, each with the checks on its own names (its own `more` is empty): for sums
    /// that came when the bytes after the first block were taken.
    pub(crate) more: Vec<Counts>,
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

    /// C3HUNT: where a copy of the sums ([`SLOT_BYTES`]) has them; `None`: they are not all in it.
    fn copied(&self) -> Option<usize> {
        let r = self.bytes();
        if r.end <= COUNTS_BYTES {
            Some(r.start as usize)
        } else if r.start >= SUMS_AT && r.end <= SUMS_AT + SUMS_BYTES {
            Some((r.start - SUMS_AT + COUNTS_BYTES) as usize)
        } else {
            None
        }
    }

    /// Its blocks: itself, then those of its `more` lines.
    fn blocks(&self) -> impl Iterator<Item = &Counts> {
        std::iter::once(self).chain(&self.more)
    }
}

/// What an `.inputs` file declares.
#[derive(Debug, Default, PartialEq, Eq)]
struct Declared {
    inputs: Vec<Input>,
    counts: Option<Counts>,
    /// C3NORT (`docs/topics/ray-tracing-off.md` "The dark shade"): the line `views as the
    /// translation`. The program is the translation's code (restored, maybe added to): it reads each
    /// table entry as the translation does, a view's slot at the entries the translation names
    /// (`slot_views`), elsewhere either a slot or a buffer's bytes by their place (the top bit, the
    /// form a typed buffer view takes for raw reads), and the 16-bit twins (`half_views`). Without
    /// the line a replacement is shown every entry as a view (`EVERY_ENTRY`), and an entry the
    /// translation reads raw from a typed buffer view is then a typed descriptor read raw: runs
    /// c3nort8/c3nort9, the restored miss passes and even the translation's own container in the
    /// set, darkened the shade (about 13 % dark against c3nort7's 1-3 % without them).
    as_translation: bool,
    /// C3NORT (`docs/topics/ray-tracing-off.md` "Indoors"): the line `openings`: the program
    /// reads the openings of the title's rooms to the outside at `t<SLOT_OPENINGS> space1`.
    openings: bool,
}

/// C3NORT: the first register of a replacement's inputs (`t240..t243 space1`), and how many
/// (`docs/topics/ray-tracing-off.md` "Inputs from other programs"). Below the layer's own
/// registers (`t248` on) and above every root parameter of the title's.
pub const SLOT_INPUTS: u8 = 240;
pub const INPUTS: u8 = 4;
/// C3NORT: three more of them, past the rooms' openings (`t245`..`t247 space1`).
const SLOT_INPUTS_MORE: u8 = 245;
const INPUTS_MORE: u8 = 3;

/// C3NORT: whether root SRV `slot` is a replacement's input ([`Input`]).
pub(crate) fn is_input_slot(slot: u8) -> bool {
    (SLOT_INPUTS..SLOT_INPUTS + INPUTS).contains(&slot) || (SLOT_INPUTS_MORE..SLOT_INPUTS_MORE + INPUTS_MORE).contains(&slot)
}

/// C3NORT: the openings of the title's rooms to the outside (`crate::openings`): a raw root SRV
/// (`t244 space1`, a root descriptor) of a replacement whose `.inputs` file has the line `openings`.
pub const SLOT_OPENINGS: u8 = SLOT_INPUTS + INPUTS;

/// C3NORT: whether root SRV `slot` is the layer's for a replacement, not a root parameter of
/// the title's: an input or the rooms' openings. (Asked by the diagnostics' dumps of the root's views.)
#[cfg(any(test, feature = "diagnostics"))]
pub(crate) fn is_layer_slot(slot: u8) -> bool {
    is_input_slot(slot) || slot == SLOT_OPENINGS
}

/// C3NORT: an input of a replacement (a line of its `.inputs` file,
/// `t<240+k> from <source hash>[|<source hash>...] <stage> table <n> byte <hex>`): the view at byte
/// `byte` of the view table whose user-data dword is `n` in program `source`'s translation (the
/// addressing of `shaders/replace/README.md` "Descriptors", `ud[n] + byte`), as that table held it at
/// the source's last dispatch (any pipeline holding it), bound to `t<SLOT_INPUTS + k> space1` of the
/// replacement as a one-view table: a shader view of its texture (an unordered view's texture as a
/// shader view in the unordered view's format). A null 2D view until the source has dispatched, and
/// where its view has ended or is no texture's (`GetDimensions` answers 0).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Input {
    pub(crate) k: u8,
    /// The source programs' hashes (their 16 hex digits as numbers), one or more, and their stage.
    /// C3HUNT: several where the title runs one of several forms of a program, by the picture's size
    /// or a setting, that hold the view at the same place; read is the one bound last
    /// ([`Places::read`]).
    pub(crate) sources: Vec<u64>,
    pub(crate) stage: &'static str,
    /// The user-data dword of the source's table, and the byte of the view in it (a multiple of 32).
    pub(crate) table: u32,
    pub(crate) byte: u32,
    /// The line ends in `texture3d`: the replacement declares a `Texture3D` there. Its null view
    /// is a 3D one, and a view of a texture of another dimension binds as the null view (as does a
    /// 3D texture's at an input without the word), so the view always has the declared dimension.
    pub(crate) texture3d: bool,
    /// The line ends in `pair`: the title keeps two textures at that place and swaps them every
    /// frame (a history: read there, the other one written), and the reader runs before the source
    /// in a frame. The one the source last read is then two frames old; the other, which it reads
    /// next, holds the last frame's ([`Kept`]). Where the place never changes its texture: that one.
    pub(crate) pair: bool,
}

impl Input {
    /// The place read, for the log: `<source>[|<source>...].<stage>/table <n>/byte <hex>`; of all its
    /// sources, or of `one`.
    fn place(&self, one: Option<u64>) -> String {
        let sources = match one {
            Some(source) => format!("{source:016x}"),
            None => self.sources.iter().map(|s| format!("{s:016x}")).collect::<Vec<_>>().join("|"),
        };
        format!("{sources}.{}/table {}/byte {:#x}", self.stage, self.table, self.byte)
    }
}

/// The usable files of the folder, or why the folder was not read.
static FOLDER: OnceLock<Result<HashMap<(String, &'static str), File>, String>> = OnceLock::new();

/// C3NORT: **the set without ray tracing** (`shaders/replace-nort`, compiled into
/// `target/shader-replace-nort`): replacements of the title's trace programs that trace no rays,
/// used in place of the folder's own while the setting has ray tracing off (`crate::nort`). Its
/// folder ([`nort_folder`]) need not exist; read at [`open`] with the folder. A file of it binds no
/// structure: a `.views` file beside one is refused, and [`apply`] takes the structure views a
/// substituted walk's translation declares out of the interface, so its dispatch binds no host
/// structure and is not dropped for the want of one.
static NORT: OnceLock<HashMap<(String, &'static str), File>> = OnceLock::new();
/// C3NORT: programs that took a file of the set without ray tracing.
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
    // C3NORT: the set without ray tracing first while ray tracing is off.
    if crate::nort::off()
        && let Some(f) = NORT.get().and_then(|n| n.get(&key))
    {
        return Some(f);
    }
    if hash == STEADY_LIGHT && !steady_light() {
        return None;
    }
    files().get(&key)
}

/// C3PT: the code of a compute program of ours that lies in the set beside those for the title's, by the number its file is
/// named by, which is no program's of the title's (`crate::pt`).
pub(crate) fn ours(number: &str) -> Option<&'static [u8]> {
    file(number, "compute").map(|f| f.bytes.as_slice())
}

/// C3LIGHT: the title's temporal resolve of the bounced light (`shaders/replace/34fb51b8a0312e82.compute.hlsl`;
/// `docs/topics/bounced-light.md` "The light's memory").
const STEADY_LIGHT: &str = "34fb51b8a0312e82";

/// Whether its steadier replacement runs: unless `LARP_GI_STEADY=0`.
fn steady_light() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = !std::env::var("LARP_GI_STEADY").is_ok_and(|v| matches!(v.trim(), "0" | "off"));
        tracing::info!("bounced light: {} (LARP_GI_STEADY)", if on { "the longer memory" } else { "the title's own memory" });
        on
    })
}

/// Reads the folder, once. Called at the start of `larp run` and
/// `translate`, before any program is translated; each stops on the error,
/// which names the folders looked for.
pub fn open() -> Result<(), String> {
    FOLDER.get_or_init(|| folder().and_then(|dir| read(&dir))).as_ref().map(|_| ()).map_err(Clone::clone)?;
    NORT.get_or_init(read_nort);
    Ok(())
}

/// C3NORT: the folder of the set without ray tracing: `LARP_SHADER_REPLACE_NORT` when set,
/// else the first of [`nort_places`] that exists; `None` without one.
fn nort_folder() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("LARP_SHADER_REPLACE_NORT").filter(|d| !d.is_empty()) {
        return Some(PathBuf::from(dir));
    }
    nort_places(&std::env::current_exe().ok()?).into_iter().find(|d| d.is_dir())
}

/// Where the set without ray tracing is looked for beside the executable: its own folder, the one
/// above (`target\release\larp.exe`: `target\shader-replace-nort`, where `apps/larp/build.rs` puts
/// it) and the one above that.
fn nort_places(exe: &Path) -> Vec<PathBuf> {
    exe.ancestors().skip(1).take(3).map(|d| d.join("shader-replace-nort")).collect()
}

/// C3NORT: the set without ray tracing's usable files (none without its folder); a file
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
        .map(|m| {
            m.iter()
                .flat_map(|(k, f)| f.counts.iter().flat_map(Counts::blocks).map(move |c| (k.clone(), c.bytes())))
                .collect()
        })
        .unwrap_or_default();
    files.retain(|key, f| {
        let Some((range, other, r)) = f.counts.iter().flat_map(Counts::blocks).map(Counts::bytes).find_map(|range| {
            let (other, r) = first.iter().find(|(k, r)| k != key && r.start < range.end && range.start < r.end)?;
            Some((range, other, r))
        }) else {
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

/// C3NORT: programs that took a file of the set without ray tracing, and the files in it.
/// C3NORT: the set's compute programs by number (their hash's 16 hex digits), so a
/// dispatch asks without allocating.
static NORT_IDS: OnceLock<std::collections::HashSet<u64>> = OnceLock::new();

/// C3NORT: whether the program runs from the set without ray tracing this run (ray tracing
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

/// C3NORT: a program of the set without ray tracing is bound for a dispatch: the first of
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

/// C3NORT: `host` without the structure views a substituted walk's translation declares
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
    #[cfg(feature = "monitors")]
    with_dev(dir, &mut paths);
    paths.sort();
    let (declarations, paths): (Vec<PathBuf>, Vec<PathBuf>) =
        paths.into_iter().partition(|p| p.extension().is_some_and(|e| e == "views"));
    let (interfaces, paths): (Vec<PathBuf>, Vec<PathBuf>) =
        paths.into_iter().partition(|p| p.extension().is_some_and(|e| e == "interface"));
    // C3NORT: the inputs from other programs.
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
    // C3NORT: as a `.views` file: a refused declaration leaves its container unused (it was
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
                        file.openings = declared.openings;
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
    // C3NORT: the counters of the set's files share one buffer: a file whose bytes an earlier
    // one (by name) takes is refused, and so is one that also binds u252 for its positions' counts
    // (`crate::rt`): its shader would add to one buffer and be bound the other. A block declared alike (its
    // byte and names) by several files is theirs together (lamps72: the five CS_TraceShadowRays files').
    let mut counting: Vec<(String, &'static str)> =
        files.iter().filter(|(_, f)| f.counts.is_some()).map(|(k, _)| k.clone()).collect();
    counting.sort();
    let mut taken: Vec<((String, &'static str), std::ops::Range<u32>, Vec<String>)> = Vec::new();
    for key in counting {
        let f = &files[&key];
        let blocks: Vec<(std::ops::Range<u32>, Vec<String>)> =
            f.counts.iter().flat_map(Counts::blocks).map(|c| (c.bytes(), c.names.clone())).collect();
        let why = if f.views.iter().any(|v| v.positions) {
            Some(format!("its counters and its structure views' positions both bind u{SLOT_RT_COUNTS} space1"))
        } else {
            blocks.iter().find_map(|(range, names)| {
                let (k, r, _) = taken
                    .iter()
                    .find(|(_, r, n)| r.start < range.end && range.start < r.end && !(r == range && n == names))?;
                Some(format!(
                    "its counters' bytes {:#x}..{:#x} overlap {}.{}'s {:#x}..{:#x}",
                    range.start, range.end, k.0, k.1, r.start, r.end
                ))
            })
        };
        match why {
            Some(why) => {
                refused += 1;
                let path = files.remove(&key).map(|f| f.path.display().to_string()).unwrap_or_default();
                tracing::warn!(file = %path, "shader replacement refused: {why}; the translation is used");
            }
            None => taken.extend(blocks.into_iter().map(|(range, names)| (key.clone(), range, names))),
        }
    }
    REFUSED.fetch_add(refused, Relaxed);
    tracing::info!(
        folder = %dir.display(),
        usable = files.len(),
        with_structure_views = files.values().filter(|f| !f.views.is_empty()).count(),
        with_interface = files.values().filter(|f| f.interface.is_some()).count(),
        with_inputs = files.values().filter(|f| !f.inputs.is_empty()).count(), // C3NORT
        with_counts = files.values().filter(|f| f.counts.is_some()).count(),
        refused,
        "shader replacements: folder read"
    );
    Ok(files)
}

/// C3HUNT: what the build made for a dev build alone (`apps/larp/build.rs` `dev_flavour`: programs that count more, with their
/// declarations), in `<folder>-dev` beside the folder, takes the place of its files of the same names.
#[cfg(feature = "monitors")]
fn with_dev(dir: &Path, paths: &mut Vec<PathBuf>) {
    let Some(name) = dir.file_name().and_then(|n| n.to_str()) else { return };
    let Ok(more) = std::fs::read_dir(dir.with_file_name(format!("{name}-dev"))) else { return };
    for path in more.flatten().map(|e| e.path()).filter(|p| p.is_file()) {
        paths.retain(|p| p.file_name() != path.file_name());
        paths.push(path);
    }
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

/// C3NORT: what an `.inputs` file declares ([`Input`]): one per line (`#` begins a comment),
/// `t<240+k> from <16 lower-case hex digits>[|<16 more>...] <vertex|pixel|compute|mesh> table <decimal
/// user-data dword> byte <hex byte, 0x optional> [texture3d|pair]`; `k` 0 to 3 and 5 to 7, each at most
/// once; several sources, each once, for the forms of one program the title chooses from
/// ([`Input::sources`]); the byte a multiple of 32 (a view descriptor's place); `texture3d` where the
/// replacement declares a
/// `Texture3D` ([`Input::texture3d`]); `pair` for the other of a place's two textures
/// ([`Input::pair`]). And the counters ([`Counts`]): at most one line `counts byte <hex>
/// u64 <name>...` (names of lower-case letters, digits and `_`, each once, at most 32; the byte a
/// multiple of 8, the sums within [`COUNTS_BYTES`] or behind [`SUMS_AT`]) and any lines `check <names joined by +> <=
/// <names joined by +>` naming its counters. And `views as the translation`
/// ([`Declared::as_translation`]) and `openings` ([`Declared::openings`]), each at most once. At
/// least one of them all.
fn inputs(text: &str) -> Result<Declared, String> {
    let mut inputs: Vec<Input> = Vec::new();
    let mut counts: Option<Counts> = None;
    let mut more: Vec<Counts> = Vec::new();
    let mut as_translation = false;
    let mut openings = false;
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
        // The rooms' openings.
        if words[0] == "openings" {
            if words.len() != 1 || openings {
                return Err(format!("line {}: an `openings` line is that word alone, once", n + 1));
            }
            openings = true;
            continue;
        }
        // The counters.
        if words[0] == "counts" || words[0] == "more" {
            let first = words[0] == "counts";
            let bad = |what: &str| format!("line {}: {what} (a line is `{} byte <hex> u64 <name>...`)", n + 1, words[0]);
            let [_, "byte", byte, "u64", names @ ..] = words.as_slice() else {
                return Err(bad("not of that form"));
            };
            if first && counts.is_some() {
                return Err(bad("counts declared twice"));
            }
            if !first && counts.is_none() {
                return Err(bad("more counters before the counts line"));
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
                let had = counts.iter().chain(&more).any(|c| c.names.iter().any(|n| n == name));
                if had || names[..i].contains(name) {
                    return Err(bad(&format!("counter {name} named twice")));
                }
            }
            let names = names.iter().map(|s| (*s).to_owned()).collect();
            let block = Counts { byte, names, checks: Vec::new(), more: Vec::new() };
            if block.copied().is_none() {
                return Err(bad(&format!(
                    "its sums end at byte {:#x}, past the counters' buffer ({COUNTS_BYTES:#x} bytes, and {SUMS_BYTES:#x} from {SUMS_AT:#x})",
                    block.bytes().end
                )));
            }
            if counts.iter().chain(&more).any(|c| c.bytes().start < block.bytes().end && block.bytes().start < c.bytes().end) {
                return Err(bad("its sums lie over another of the file's lines'"));
            }
            if first {
                counts = Some(block);
            } else {
                more.push(block);
            }
            continue;
        }
        if words[0] == "check" {
            checks.push((n, words[1..].to_vec()));
            continue;
        }
        let bad = |what: &str| {
            format!(
                "line {}: {what} (a line is `t<240+k> from <source hash>[|<source hash>...] <stage> table <user-data dword> \
                 byte <hex>`)",
                n + 1
            )
        };
        let &[register, "from", source, stage, "table", table, "byte", byte, ref rest @ ..] = words.as_slice() else {
            return Err(bad("not of that form"));
        };
        let (texture3d, pair) = match rest {
            [] => (false, false),
            ["texture3d"] => (true, false),
            ["pair"] => (false, true),
            _ => return Err(bad("not of that form (after the byte: nothing, `texture3d` or `pair`)")),
        };
        let register: u32 = register
            .strip_prefix('t')
            .and_then(|r| r.parse().ok())
            .ok_or_else(|| bad(&format!("register {register} is not t<number>")))?;
        let first = u32::from(SLOT_INPUTS);
        if !u8::try_from(register).is_ok_and(is_input_slot) {
            return Err(bad(&format!(
                "register t{register}: the inputs are t{first}..t{} and t{SLOT_INPUTS_MORE}..t{}",
                first + u32::from(INPUTS) - 1,
                SLOT_INPUTS_MORE + INPUTS_MORE - 1
            )));
        }
        let k = (register - first) as u8;
        let mut sources: Vec<u64> = Vec::new();
        for source in source.split('|') {
            if source.len() != 16 || !source.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
                return Err(bad(&format!("source {source} is not 16 lower-case hex digits")));
            }
            let id = u64::from_str_radix(source, 16).map_err(|_| bad("source"))?;
            if sources.contains(&id) {
                return Err(bad(&format!("source {source} named twice")));
            }
            sources.push(id);
        }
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
        inputs.push(Input { k, sources, stage, table, byte, texture3d, pair });
    }
    for (n, words) in checks {
        let bad = |what: &str| {
            format!("line {}: {what} (a line is `check <name> [+ <name>]... <= <name> [+ <name>]...`)", n + 1)
        };
        // On the names of one line: of a `more` line where one of its names is among them.
        let of = more.iter().position(|c| words.iter().any(|w| c.names.iter().any(|n| n == w)));
        let block = match of {
            Some(k) => Some(&mut more[k]),
            None => counts.as_mut(),
        };
        let Some(c) = block else {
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
    if inputs.is_empty() && counts.is_none() && !as_translation && !openings {
        return Err("it declares no input, no counts, no views and no openings line".to_owned());
    }
    if let Some(c) = counts.as_mut() {
        c.more = more;
    }
    Ok(Declared { inputs, counts, as_translation, openings })
}

// C3HUNT. Never re-submit the retired room-light experiments, including copies
// kept by the live compiler. See docs/topics/ray-tracing-off.md "The seen day".
fn retired_room_program(size: usize, digest: &str) -> bool {
    match size {
        205_536 => digest.starts_with("7797e2546be5b794"), // c3hunt94
        205_528 => digest.starts_with("d130959e6d95af8c"), // c3hunt103
        25_464 => digest.starts_with("8172bf815249a6e8"),  // paired writer
        _ => false,
    }
}

pub(crate) fn check_room_program(hash: &str, bytes: &[u8]) -> Result<(), String> {
    if matches!(hash, "b48d48f8304e5bd3" | "b957ea3d24638c72")
        && retired_room_program(bytes.len(), blake3::hash(bytes).to_hex().as_str())
    {
        return Err(format!("retired room-light shader {hash} from a GPU hang (c3hunt94/103)"));
    }
    Ok(())
}

#[test]
fn retired_room_programs_exclude_both_hangs_and_allow_the_original_pair() {
    assert!(retired_room_program(205_536, "7797e2546be5b794"));
    assert!(retired_room_program(205_528, "d130959e6d95af8c"));
    assert!(retired_room_program(25_464, "8172bf815249a6e8"));
    assert!(!retired_room_program(204_364, "a88120fbfdd8b775"));
    assert!(!retired_room_program(25_392, "d34a3f566f3bd269"));
    assert!(!retired_room_program(205_528, "a88120fbfdd8b775"));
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
    check_room_program(&hash, &bytes)?;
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
        openings: false,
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
        // C3NORT: a typed SRV binds only at a declared input (a texture view).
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
    // C3NORT: the inputs, said only where there are some.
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

/// C3NORT: the declared inputs, for the log: `t<240+k>=` and its place ([`Input::place`]).
fn inputs_text(inputs: &[Input]) -> String {
    if inputs.is_empty() {
        return "none declared".to_owned();
    }
    inputs
        .iter()
        .map(|i| {
            let pair = if i.pair { "/pair" } else { "" };
            format!("t{}={}{pair}", SLOT_INPUTS + i.k, i.place(None))
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// C3NORT: `host` with the inputs `inputs` declared: root SRV `t<SLOT_INPUTS + k> space1`
/// each, a one-view table (`pipeline::host`).
fn with_inputs(host: &mut HostShader, inputs: &[Input]) {
    for i in inputs {
        let slot = SLOT_INPUTS + i.k;
        if !host.root_srvs.contains(&slot) {
            host.root_srvs.push(slot);
        }
    }
}

/// C3NORT: `host` with the counters' buffer declared where `counts` is some: the root UAV
/// `u<SLOT_RT_COUNTS> space1`, a root descriptor (`pipeline::host`), bound to the layer's buffer
/// ([`counts_address`]) for a stage whose replacement counts.
fn with_counts(host: &mut HostShader, counts: Option<&Counts>) {
    if counts.is_some() && !host.root_uavs.contains(&SLOT_RT_COUNTS) {
        host.root_uavs.push(SLOT_RT_COUNTS);
    }
}

/// C3NORT: `host` with the rooms' openings declared where `on`: the root SRV
/// `t<SLOT_OPENINGS> space1`, a root descriptor (`pipeline::host`) of the layer's buffer
/// (`crate::openings`).
fn with_openings(host: &mut HostShader, on: bool) {
    if on && !host.root_srvs.contains(&SLOT_OPENINGS) {
        host.root_srvs.push(SLOT_OPENINGS);
    }
}

/// C3NORT: the declared counters, for the log.
fn counts_text(counts: Option<&Counts>) -> String {
    let Some(c) = counts else {
        return "none declared".to_owned();
    };
    let block = |c: &Counts| {
        let checks: Vec<String> = c.checks.iter().map(|k| check_text(c, k)).collect();
        format!(
            "bytes {:#x}..{:#x}: {}{}{}",
            c.bytes().start,
            c.bytes().end,
            c.names.join(" "),
            if checks.is_empty() { "" } else { "; checks " },
            checks.join(", ")
        )
    };
    format!("u{SLOT_RT_COUNTS} space1 {}", c.blocks().map(block).collect::<Vec<_>>().join("; and "))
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
    // C3NORT: a file of the set without ray tracing binds no structure.
    let mut plain;
    let host_for_views: &HostShader = if file.nort {
        plain = host.clone();
        without_views(&mut plain);
        &plain
    } else {
        host
    };
    let with = match with_views(host_for_views, &file.views)
        .and_then(|mut with| crate::sunrays::declare(hash, &mut with).map(|()| with))
        .and_then(|mut with| crate::lamphistory::declare(hash, &mut with).map(|()| with)) // C3HUNT
        .and_then(|mut with| crate::lightlater::declare(hash, &mut with).map(|()| with)) // C3HUNT
    {
        Ok(mut with) => {
            with_inputs(&mut with, &file.inputs); // C3NORT
            with_counts(&mut with, file.counts.as_ref());
            with_openings(&mut with, file.openings);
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
    // C3NORT: a file that reads its views as the translation does keeps the translation's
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
        without_ray_tracing = file.nort, // C3NORT
        inputs = %inputs_text(&file.inputs), // C3NORT
        counts = %counts_text(file.counts.as_ref()),
        openings = file.openings,
        views = if file.as_translation { "as the translation (its slots, bytes by place, twins)" } else { "every entry a view" }, // C3NORT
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
        rooted: Vec::new(),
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

// ------------------------------------------------- C3NORT: inputs from other programs at run time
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
/// the replacements in use read as inputs: what a bind of the program keeps ([`source_bound`]);
/// with whether a consumer the switch does not apply to reads it (`LARP_REPLACE_INPUTS_ONLY`
/// [`inputs_only`]), so the bind keeps it in the switch's off windows too.
pub(crate) fn input_wants(hash: &str, stage: &str) -> Vec<(u32, u32, bool)> {
    static WANTED: OnceLock<HashMap<(u64, &'static str), Vec<(u32, u32, bool)>>> = OnceLock::new();
    if !opened() {
        return Vec::new();
    }
    let wanted = WANTED.get_or_init(|| {
        let mut wanted: HashMap<(u64, &'static str), Vec<(u32, u32, bool)>> = HashMap::new();
        let mut keys: Vec<&(String, &'static str)> =
            files().keys().chain(NORT.get().into_iter().flat_map(HashMap::keys)).collect();
        keys.sort();
        keys.dedup();
        let only = inputs_only();
        for (hash, stage) in keys {
            // (The file in use: the set without ray tracing's first while it is off.)
            let Some(f) = file(hash, stage) else { continue };
            // (With the switch on single registers its sources keep their views in the off windows
            // too: the first frame of an on window then reads the last frame's, not one of before.)
            let always = !switched(only, hash) || inputs_registers().is_some();
            for i in &f.inputs {
                for &source in &i.sources {
                    let at = wanted.entry((source, i.stage)).or_default();
                    match at.iter_mut().find(|p| (p.0, p.1) == (i.table, i.byte)) {
                        Some(p) => p.2 |= always,
                        None => at.push((i.table, i.byte, always)),
                    }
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
    /// What the view is of: its resource, or the address of the memory it names.
    pub(crate) texture: Option<u64>,
    /// C3HUNT: the number of this bind among those of all sources, so that of an input's several the
    /// one bound last is known, within a frame too.
    order: u64,
}

/// The frames within which a place's other texture, or one handed to a reader, is of the same use.
const PLACE_FRAMES: u64 = 8;

/// What a source's place held at its last dispatch and, where it changes its texture, what it held
/// last of another one ([`Input::pair`]).
#[derive(Debug, Default)]
struct Kept {
    last: Option<Seen>,
    other: Option<Seen>,
    /// The textures last handed to readers since the source's last dispatch, the last one's and the
    /// pair's other: tested against what the source itself reads at its next (`HISTORY`).
    given: [Option<u64>; 2],
    /// A `pair` input reads the place.
    paired: bool,
}

impl Kept {
    /// The source is bound with `seen` there: whether each texture handed out since is the one it
    /// reads now (`None`: none was, or no `pair` input reads the place).
    fn bound(&mut self, seen: Seen) -> [Option<bool>; 2] {
        // (Not run for a while, another of the input's sources in its place: nothing to test against.)
        if self.last.is_some_and(|last| seen.frame.saturating_sub(last.frame) > PLACE_FRAMES) {
            self.given = [None; 2];
        }
        if let Some(last) = self.last
            && last.texture != seen.texture
        {
            self.other = Some(last);
        }
        self.last = Some(seen);
        let given = std::mem::take(&mut self.given);
        given.map(|g| g.filter(|_| self.paired).map(|g| Some(g) == seen.texture))
    }
}

/// The textures readers were handed at places `pair` inputs read, against the one the source then
/// read itself: the last one's the same, another; the pair's other the same, another.
static HISTORY: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];

/// The sources' places, by (source, stage, table, byte), and the binds of them all so far.
#[derive(Debug, Default)]
struct Places {
    kept: HashMap<(u64, &'static str, u32, u32), Kept>,
    binds: u64,
}

impl Places {
    /// The source of `at` is bound in `frame` with `record`, a view of `texture`, there
    /// ([`Kept::bound`]).
    fn bound(
        &mut self,
        at: (u64, &'static str, u32, u32),
        record: Option<(u32, u32)>,
        texture: Option<u64>,
        frame: u64,
    ) -> [Option<bool>; 2] {
        self.binds += 1;
        self.kept.entry(at).or_default().bound(Seen { record, frame, texture, order: self.binds })
    }

    /// What `input` reads now, and the source it was read for: of its sources the one bound last
    /// (C3HUNT: the title runs one form of the program at a time, by the picture's size or a setting,
    /// so the last one bound is the one it runs now; one of before the change is older by its order).
    /// For a `pair` input the place's other texture, whichever source held it, while it was in use a
    /// moment ago.
    fn read(&self, input: &Input) -> Option<(u64, Seen)> {
        let held = || input.sources.iter().filter_map(|&s| Some((s, self.kept.get(&(s, input.stage, input.table, input.byte))?)));
        let (source, last) = held().filter_map(|(s, k)| Some((s, k.last?))).max_by_key(|(_, seen)| seen.order)?;
        let other = held()
            .filter(|_| input.pair)
            .flat_map(|(_, k)| [k.last, k.other])
            .flatten()
            .filter(|o| o.texture != last.texture && last.frame.saturating_sub(o.frame) <= PLACE_FRAMES)
            .max_by_key(|o| o.order);
        Some((source, other.unwrap_or(last)))
    }
}

static SEEN: std::sync::Mutex<Option<Places>> = std::sync::Mutex::new(None);

/// Program `hash` of `stage` is bound for a draw or dispatch, its table at user-data dword `table`
/// holding `record` at byte `byte`: kept for the inputs that read it. The record, not the view: a
/// view whose resource the title releases before a reader's dispatch is found ended there
/// (`crate::descriptor` generations), never another resource made at its address.
pub(crate) fn source_bound(hash: &str, stage: &str, table: u32, byte: u32, record: Option<(u32, u32)>) {
    let (Ok(id), Some(stage)) = (u64::from_str_radix(hash, 16), stage_static(stage)) else {
        return;
    };
    use crate::descriptor::View;
    let texture = record.and_then(|(i, generation)| crate::descriptor::view_of_record(i, generation)).and_then(|view| match view {
        View::Shader(resource, _) | View::Unordered(resource, _, _) => Some(resource as u64),
        View::Placed(_, _, desc) => Some(u64::from(desc[10]) | u64::from(desc[11]) << 32),
        _ => None,
    });
    let same = SEEN
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get_or_insert_with(Places::default)
        .bound((id, stage, table, byte), record, texture, crate::frame::current());
    for (k, same) in same.into_iter().enumerate() {
        if let Some(same) = same {
            HISTORY[2 * k + usize::from(!same)].fetch_add(1, Relaxed);
        }
    }
}

/// What `input` reads of its source's place, and that source: what the place held at its last
/// dispatch, or for a `pair` input the other of its two textures ([`Places::read`]); none before a
/// source has dispatched.
pub(crate) fn source_seen(input: &Input) -> Option<(u64, Seen)> {
    SEEN.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|places| places.read(input))
}

/// `input` was found at `seen`, its source `source`: noted, for what that source reads itself at its
/// next dispatch.
pub(crate) fn input_given(input: &Input, source: u64, seen: &Seen) {
    let mut places = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(kept) = places.as_mut().and_then(|p| p.kept.get_mut(&(source, input.stage, input.table, input.byte))) {
        kept.paired |= input.pair;
        kept.given[usize::from(input.pair)] = seen.texture;
    }
}

// C3HUNT: b48d reads the same cascade constants as 191e, even while the title does not
// bind 191e (meter.hlsli nort_casc_copy). Its byte 60 is 191e's branch at 0x1380. A missing
// or GPU-owned view gives no evidence that the atlas is idle.
static CASCADES_OFF_AT: AtomicU64 = AtomicU64::new(u64::MAX);

pub(crate) fn cascade_gate(view: Option<crate::descriptor::View>) {
    let frame = crate::frame::current();
    let mut word = [0u8; 4];
    let off = matches!(view, Some(crate::descriptor::View::Constant(address, size))
        if size >= 64 && address != 0 && address <= u64::MAX - 64
        && !crate::regions::touches_taken(address as usize + 60, 4)
        && crate::host::read_into((address + 60) as *const u8, &mut word)
        && word == [0; 4]);
    CASCADES_OFF_AT.store(if off { frame } else { u64::MAX }, Relaxed);
}

/// Only these three probes use the copied gate. A fresh producer takes precedence, including
/// a producer whose table is wrong. The reader can run before b48d in the same frame.
fn idle_atlas(input: &Input, consumer: &str, producer: Option<u64>, gate: u64, now: u64) -> bool {
    matches!(consumer, "3592426e3e9142d8" | "b58eb3ca6ee46427" | "f607780aa8e502d0")
        && input.k == 0 && input.sources == [0x191e_caed_66ee_a3b1] && input.stage == "compute"
        && input.table == 4 && input.byte == 0x360 && !input.pair && !input.texture3d
        && gate != u64::MAX && now.checked_sub(gate).is_some_and(|age| age <= 1)
        && producer.is_none_or(|last| gate.saturating_sub(last) > 1)
}

pub(crate) fn cascades_off(consumer: &str, input: &Input, producer: Option<u64>) -> bool {
    input.k == 0 && idle_atlas(input, consumer, producer, CASCADES_OFF_AT.load(Relaxed), crate::frame::current())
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
    /// The inputs switched off (`LARP_REPLACE_INPUTS`, [`inputs_on_for`]): the null view, nothing
    /// looked up or noted as read.
    Off,
    /// The title disabled cascades, so these probes have no atlas to read.
    CascadesOff,
}

static INPUT_COUNTS: [AtomicU64; 11] = [const { AtomicU64::new(0) }; 11];

/// C3NORT round 3 (`docs/topics/ray-tracing-off.md` "Inputs from other programs", the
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
    static MODE: crate::apart::Apart<OnceLock<InputsMode>> = crate::apart::Apart(OnceLock::new());
    *MODE.get_or_init(|| {
        let text = std::env::var("LARP_REPLACE_INPUTS").ok();
        let mode = inputs_mode_parse(text.as_deref()).unwrap_or_else(|why| {
            tracing::warn!("replacement inputs: {why}; they stay on");
            InputsMode::On
        });
        if mode != InputsMode::On {
            tracing::info!(mode = ?mode, "replacement inputs: LARP_REPLACE_INPUTS (C3NORT round 3)");
        }
        mode
    })
}

/// C3NORT (`docs/topics/ray-tracing-off.md` "Inputs from other programs", the switch):
/// `LARP_REPLACE_INPUTS_ONLY=<hash>[,<hash>...]` from the variable's text (`None`: unset or
/// empty): the consumers the switch applies to, and the entries that are not 16 hex digits (left
/// out). Empty entries (a trailing comma) are skipped.
fn inputs_only_parse(text: Option<&str>) -> (Option<Vec<u64>>, Vec<String>) {
    let Some(text) = text.map(str::trim).filter(|t| !t.is_empty()) else { return (None, Vec::new()) };
    let (mut listed, mut bad) = (Vec::new(), Vec::new());
    for entry in text.split(',').map(str::trim).filter(|e| !e.is_empty()) {
        match u64::from_str_radix(entry, 16) {
            Ok(id) if entry.len() == 16 && entry.bytes().all(|b| b.is_ascii_hexdigit()) => {
                if !listed.contains(&id) {
                    listed.push(id);
                }
            }
            _ => bad.push(entry.to_owned()),
        }
    }
    (Some(listed), bad)
}

/// The run's `LARP_REPLACE_INPUTS_ONLY` list (`None`: unset, the switch applies to every
/// consumer), read once; said once, and each malformed entry once.
fn inputs_only() -> Option<&'static [u64]> {
    static ONLY: OnceLock<Option<Vec<u64>>> = OnceLock::new();
    ONLY.get_or_init(|| {
        let text = std::env::var("LARP_REPLACE_INPUTS_ONLY").ok();
        let (listed, bad) = inputs_only_parse(text.as_deref());
        for entry in &bad {
            tracing::warn!(
                "replacement inputs: LARP_REPLACE_INPUTS_ONLY entry {entry:?} is not 16 hex digits; it is left out"
            );
        }
        if let Some(listed) = &listed {
            let hashes: Vec<String> = listed.iter().map(|h| format!("{h:016x}")).collect();
            tracing::info!(
                consumers = %hashes.join(","),
                mode = ?inputs_mode(),
                "replacement inputs: LARP_REPLACE_INPUTS_ONLY: the switch applies to these consumers only; every \
                 other consumer keeps its inputs on all run (C3NORT)"
            );
        }
        listed
    })
    .as_deref()
}

/// Whether the switch applies to consumer `hash` under `only` (`None`: to every consumer).
fn switched(only: Option<&[u64]>, hash: &str) -> bool {
    only.is_none_or(|only| u64::from_str_radix(hash, 16).is_ok_and(|id| only.contains(&id)))
}

/// Whether the inputs are on for consumer `hash` when the switch says `on` under `only`.
fn inputs_on_under(on: bool, only: Option<&[u64]>, hash: &str) -> bool {
    on || !switched(only, hash)
}

/// C3NORT (`docs/topics/ray-tracing-off.md` "Inputs from other programs", the switch):
/// `LARP_REPLACE_INPUTS_REGISTERS=<t240..>[,<t...>]` from the variable's text (`None`: unset or
/// empty): the registers (`k`) the switch applies to, and the entries that name none (left out).
fn inputs_registers_parse(text: Option<&str>) -> (Option<Vec<u8>>, Vec<String>) {
    let Some(text) = text.map(str::trim).filter(|t| !t.is_empty()) else { return (None, Vec::new()) };
    let (mut listed, mut bad) = (Vec::new(), Vec::new());
    for entry in text.split(',').map(str::trim).filter(|e| !e.is_empty()) {
        match entry.strip_prefix('t').and_then(|r| r.parse::<u8>().ok()).filter(|r| is_input_slot(*r)) {
            Some(register) => listed.push(register - SLOT_INPUTS),
            None => bad.push(entry.to_owned()),
        }
    }
    (Some(listed), bad)
}

/// The run's `LARP_REPLACE_INPUTS_REGISTERS` (`None`: unset, the switch applies to every register),
/// read once and said once.
fn inputs_registers() -> Option<&'static [u8]> {
    static REGISTERS: OnceLock<Option<Vec<u8>>> = OnceLock::new();
    REGISTERS
        .get_or_init(|| {
            let text = std::env::var("LARP_REPLACE_INPUTS_REGISTERS").ok();
            let (listed, bad) = inputs_registers_parse(text.as_deref());
            for entry in &bad {
                tracing::warn!("replacement inputs: LARP_REPLACE_INPUTS_REGISTERS entry {entry:?} is no input's register; it is left out");
            }
            if listed.is_some() {
                tracing::info!(
                    registers = text.as_deref().unwrap_or_default(),
                    mode = ?inputs_mode(),
                    "replacement inputs: LARP_REPLACE_INPUTS_REGISTERS: the switch applies to these registers only; every \
                     other register keeps its view all run (C3NORT)"
                );
            }
            listed
        })
        .as_deref()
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

/// C3HUNT: the programs that make the bloom's first level (`shaders/replace/bloom_level.hlsli`). Their input is the scene's
/// depth, for the rendered picture's size alone; without it they are the title's.
pub(crate) const BLOOM: [&str; 2] = ["93cbd0fbe56c13e3", "84cab312955c0693"];

/// Whether the switch has the inputs on now (for the consumers it applies to: [`inputs_on_for`]).
pub(crate) fn inputs_on() -> bool {
    inputs_mode() != InputsMode::Off && INPUTS_ON.load(Relaxed)
}

/// Whether a bind of consumer `hash` gives its replacement's input `k` now: the switch's state, or on
/// all run for a consumer `LARP_REPLACE_INPUTS_ONLY` or a register `LARP_REPLACE_INPUTS_REGISTERS`
/// does not list. C3HUNT: with a trial's `glow=0` [`BLOOM`] gets none.
pub(crate) fn inputs_on_for(hash: &str, k: u8) -> bool {
    if BLOOM.contains(&hash) && !crate::trial::on(crate::trial::Name::Glow, true) {
        return false;
    }
    inputs_on_under(inputs_on(), inputs_only(), hash) || inputs_registers().is_some_and(|r| !r.contains(&k))
}

/// The world's first frame (the first with 1000 draws or more since the frame before), found by
/// [`frame_presented`] when a window switch needs it.
static WORLD: OnceLock<std::time::Instant> = OnceLock::new();

/// Milliseconds since the world's first frame (`None`: not found yet): the windows of
/// `LARP_REPLACE_INPUTS=alternate`, `LARP_NORT_FLAGS` and `LARP_SKIP_PIPELINES=cycle` count from it.
pub(crate) fn world_since_ms() -> Option<u64> {
    WORLD.get().map(|w| w.elapsed().as_millis() as u64)
}

/// At the present of `frame`, `drawn` draws run on the host so far (`crate::queue`): finds the
/// world's first frame, and with `alternate` switches the inputs at each window's start, said
/// with the frame. C3NORT fx78: and the fixes' switch's word (`LARP_NORT_FLAGS=alternate|cycle`,
/// [`flags_presented`]) by its own windows from the same first frame.
pub(crate) fn frame_presented(frame: u64, drawn: u64) {
    static LAST: AtomicU64 = AtomicU64::new(0);
    let mode = inputs_mode();
    let flags = !matches!(flags_mode(), FlagsMode::Fixed(_));
    if !flags && !matches!(mode, InputsMode::Alternate(_)) && !crate::pipeline::skips_cycle() {
        return;
    }
    let before = LAST.swap(drawn, Relaxed);
    if WORLD.get().is_none() && drawn.saturating_sub(before) >= 1000 {
        WORLD.get_or_init(std::time::Instant::now);
        tracing::info!(frame, "replacement inputs: the world's first frame (1000 draws or more); the windows count from here");
    }
    let since = world_since_ms();
    if flags {
        flags_presented(frame, since);
    }
    let InputsMode::Alternate(every) = mode else { return };
    let (on, window) = inputs_window(mode, since);
    let Some(window) = window else { return };
    if INPUTS_WINDOW.swap(window, Relaxed) != window {
        INPUTS_ON.store(on, Relaxed);
        tracing::info!(
            frame,
            window,
            parity = if window % 2 == 0 { "even" } else { "odd" },
            every_s = every as f64 / 1000.0,
            "replacement inputs: switched {} (C3NORT round 3, LARP_REPLACE_INPUTS=alternate)",
            if on { "on" } else { "off" }
        );
    }
}

pub(crate) fn input_counted(got: InputGot) {
    INPUT_COUNTS[got as usize].fetch_add(1, Relaxed);
}

/// The lines [`input_said`] says of one input at most.
const INPUT_SAYS: usize = 16;

/// The first dispatch of `consumer` that read input `k` with a view of a texture: said once per
/// (consumer, k), and the first with the null view once per (consumer, k, why). C3HUNT: and each again
/// with another of its sources (`source`, the one bound last) or another size of the texture (0 x 0
/// for none), a change of the picture's size; [`INPUT_SAYS`] lines an input at most.
pub(crate) fn input_said(
    consumer: &str,
    k: u8,
    input: &Input,
    source: Option<u64>,
    got: InputGot,
    size: (u64, u32),
    what: impl FnOnce() -> String,
) {
    type Said = (InputGot, Option<u64>, (u64, u32));
    static SAID: std::sync::Mutex<Vec<(String, u8, Vec<Said>)>> = std::sync::Mutex::new(Vec::new());
    let mut said = SAID.lock().unwrap_or_else(|e| e.into_inner());
    let at = match said.iter().position(|(c, kk, _)| c == consumer && *kk == k) {
        Some(at) => at,
        None => {
            said.push((consumer.to_owned(), k, Vec::new()));
            said.len() - 1
        }
    };
    let lines = &mut said[at].2;
    if lines.len() >= INPUT_SAYS || lines.contains(&(got, source, size)) {
        return;
    }
    lines.push((got, source, size));
    drop(said);
    let source = input.place(source);
    if got == InputGot::Bound {
        tracing::info!("replacement input: {consumer} t{} from {source} ({})", SLOT_INPUTS + k, what());
    } else {
        tracing::info!("replacement input: {consumer} t{} from {source}: the null view ({got:?}: {})", SLOT_INPUTS + k, what());
    }
}

/// C3HUNT: the dispatches of a consumer in a row without a view at one of its inputs that are a fault
/// ([`input_fed`]): 10 s and more of a program that runs once or twice a frame, where the longest wait
/// for a source at a run's start was 3.3 s (the logs of the 119 runs without ray tracing that say it).
const UNFED_MOST: u32 = 600;

/// How long an input of a consumer has gone without a view ([`input_fed`]).
#[derive(Debug, Default)]
struct Unfed {
    /// The consumer's dispatches in a row that found none.
    row: u32,
    said: bool,
}

impl Unfed {
    /// A dispatch found the input so: whether to say now that it goes without, once a run. Switched
    /// off (`LARP_REPLACE_INPUTS`) neither counts nor ends a row.
    fn found(&mut self, got: InputGot) -> bool {
        match got {
            InputGot::Off => return false,
            InputGot::Bound | InputGot::CascadesOff => self.row = 0,
            _ => self.row = self.row.saturating_add(1),
        }
        let say = !self.said && self.row >= UNFED_MOST;
        self.said |= say;
        say
    }
}

/// C3HUNT: a dispatch of `consumer` found its input `k` so ([`InputGot::Bound`] or why not). An input
/// that stays without a view is a fault of ours that nothing else shows: the replacement goes on
/// without it (the marches of the set without ray tracing marched no ray at any picture size whose
/// depth pyramid was not the 3x4 one, and no line said so). One warning a (consumer, register), naming
/// every source.
pub(crate) fn input_fed(consumer: &str, k: u8, input: &Input, got: InputGot) {
    static UNFED: std::sync::Mutex<Vec<(String, u8, Unfed)>> = std::sync::Mutex::new(Vec::new());
    let mut unfed = UNFED.lock().unwrap_or_else(|e| e.into_inner());
    let at = match unfed.iter().position(|(c, kk, _)| c == consumer && *kk == k) {
        Some(at) => at,
        None => {
            unfed.push((consumer.to_owned(), k, Unfed::default()));
            unfed.len() - 1
        }
    };
    let say = unfed[at].2.found(got);
    drop(unfed);
    if say {
        tracing::warn!(
            "replacement input: {consumer} t{} without a view for {UNFED_MOST} of its dispatches in a row ({got:?}), from {}: \
             the replacement works without it; the title runs none of these programs here, or another form of them that its \
             .inputs line does not name (C3HUNT)",
            SLOT_INPUTS + k,
            input.place(None)
        );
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
        + n(InputGot::CascadesOff)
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
    // The consumers `on_now` applies to (`LARP_REPLACE_INPUTS_ONLY`); every other one is on.
    let only = match inputs_only() {
        None => "all".to_owned(),
        Some(listed) => listed.iter().map(|h| format!("{h:016x}")).collect::<Vec<_>>().join(","),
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
        null_cascades_off = n(InputGot::CascadesOff),
        mode = ?inputs_mode(),
        on_now = inputs_on(),
        switched = %only,
        registers = %inputs_registers().map_or("all".to_owned(), |r| r.iter().map(|k| format!("t{}", SLOT_INPUTS + k)).collect::<Vec<_>>().join(",")),
        // At the places `pair` inputs read: was the texture handed to a reader the one the source
        // itself reads in that frame (the last one's, the pair's other).
        last_same = HISTORY[0].load(Relaxed),
        last_another = HISTORY[1].load(Relaxed),
        pair_same = HISTORY[2].load(Relaxed),
        pair_another = HISTORY[3].load(Relaxed),
        window = %window,
        "replacement inputs since the start (C3NORT): replacements' reads of other programs' views, bound (of \
         them from an earlier frame's source dispatch, and with no layout stated in the reader's list) and null by why"
    );
}

// ------------------------------------------------- C3NORT fx78: the fixes' switch
// (`shaders/replace-nort/README.md` "The fixes' switch", `shaders/replace-nort/flags.hlsli`)

/// The names of the switch's bits, as `flags.hlsli` lists them. Bit 3 was
/// round 78's `him_b48d` (retired: c3nort78in0's meter points showed his pixels have an instance and a
/// room, so its branch could never act on him); r91's `skyshare06bb` takes it: 06bb's rays out of an opening keep the
/// sky by their elevation (the squares in the picture frame's glass), off in the default until a run shows it act.
/// Bits 7 and 8 (fill80's removals of b48d's stand-ins, the room's fill and the day rays' lookup beyond their opening)
/// were retired in r87 (neither is in the base); r94 takes them: 7 `daycells` (b48d, 3592: a cell of the rooms never lit by
/// day gives the room's light by day) and 8 `paneroom` (06bb: a pane's closed ray takes the room's cells' mean, the ghosts in
/// the door's glass at night; r96: a lying one keeps the light beside it). r97: bit 7 also has a cell answer inside only once the
/// room's daylight has settled, and puts the openings' light into the cells. r96: bits 4 and 15, b48d's, by night: 4 `flatfill`, a
/// pin, a cell answers with its room's mean, 15 `lampcap` with 4 times it at most (the glow beside a lamp). r97: bit 5
/// `doorsees06bb`, 06bb's reflected ray asks what stands in the opening it leaves by. Those five off in the default until a run
/// shows them act. Out: fx78's `edges559d` (4: its tiles counted 0 in every run) and `casc0873` (5: neither fault it was a suspect
/// for moved), r94's `panewall` (15). A retired bit's name is `spare`, and a mask with one is refused ([`FLAGS_TAKEN`]; none now).
/// Bit 9 (icroom.hlsli) gives the irradiance cache's entries in the camera's room that room (b58e, efc24eb5).
/// r85: bit 13 the primary probes' rooms (3592, fb351395fc26d2d8: the mirror); r85's bits 10-12 (young34fb, fewefc2,
/// roomhitb58e) are removed. r86: bit 10 a b58e ray that meets the camera's room before any cascade hit carries the
/// light of the room's cell it met (r87: the first from 1.25 m on), which a53a7977fe762268 gives it in place of the sky
/// (the window lights' overshoot), bit 11 b48d's room rays are no day rays with the camera in a room (the far side's
/// light; r87: only where the room's cache lights bring the day in, b957ea3d24638c72's L0), bit 12 b48d's seen day ray
/// takes its opening's learned share (the stile's speckle). r86's bit 14 (young06bb, the doorway's trail: no effect in
/// c3nort87walk) is removed; r87: bit 14 a 3592 probe of the camera's room is a closed room but for its openings, which
/// 2fe078146e7045ff lights with the room's light (closedprimary: the mirror's door). r88: bits 10 and 12 (roomlightb58e
/// with a53a's replacement, shareb48d: neutral in c3nort88room) are removed and their numbers taken: bit 10 `placedgate`
/// (bit 11's day gate without the camera's fill light, b957: the bathroom's gate). r90: r88's bit 12 (ownopening) is
/// removed (no effect in c3nort89room) and the bit taken by `oldprobe`, the old fault of bit 13 for the run that pinned it
/// (c3nortroom91); r95: out, the bit `seenday`'s (b48d: the daylight the picture shows through a room's openings); r88's
/// bit 15 (stilldome: the sky dome's bins out of view keep their light, roomcells.hlsli rc_dome_step) is the only rule
/// now, its bit retired.
pub(crate) const FLAG_NAMES: [&str; 16] = [
    "room06bb",
    "pane06bb",
    "seed34fb",
    "skyshare06bb",
    "flatfill",
    "doorsees06bb",
    "trail34fb",
    "daycells",
    "paneroom",
    "roomb58e",
    "placedgate",
    "nodayb48d",
    "seenday",
    "roomprimary",
    "closedprimary",
    "lampcap",
];
/// The bits the switch takes: 0-15 (3 taken again in r91, 7, 8 and 15 in r94, 4, 5 and 15 in r96 and r97; a retired bit is taken
/// out here).
const FLAGS_TAKEN: u32 = 0xffff;
/// The most masks of `cycle`.
const FLAGS_CYCLE_MOST: usize = 8;
/// C3NORT r88: the word with `LARP_NORT_FLAGS` unset (or empty): the bits the runs adopted, 0 `room06bb`, 9
/// `roomb58e`, 11 `nodayb48d`, 13 `roomprimary` and 14 `closedprimary` (docs/topics/ray-tracing-off.md "The fixes'
/// switch": c3nort86room, c3nort87walk/88walk, c3nort88room); r95: and 3 `skyshare06bb` (c3nortroom91); r98: and 5, 7, 8 and 15
/// (c3nortnight96, r97d, r97n, 98walkc, 98walke). `LARP_NORT_FLAGS=0x0` gives the old path, every fix off.
/// C3HUNT: use the existing placed-light gate and measured daylight together.
/// See docs/topics/ray-tracing-off.md "The seen day". No shader substitution.
pub(crate) const NORT_FLAGS_DEFAULT: u32 = 0xffa9;

/// `LARP_NORT_FLAGS`: `<mask>` (hex `0x..` or decimal; unset or empty: [`NORT_FLAGS_DEFAULT`]; `0x0`: every fix off, the old picture):
/// that word all run; `alternate:<seconds>:<mask>`: 0 before the world's first frame (as
/// `LARP_REPLACE_INPUTS=alternate` finds it, [`frame_presented`]), then `mask` in every odd window
/// of that many seconds from it and 0 in the even ones; `cycle:<seconds>:<m0>,<m1>,..` (1 to
/// [`FLAGS_CYCLE_MOST`] masks): 0 before the world's first frame, then window k takes mask k mod n.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FlagsMode {
    Fixed(u32),
    /// Window length in milliseconds, and the mask of the odd windows.
    Alternate(u64, u32),
    /// Window length in milliseconds, the masks (the first `n` of the array), and `n` (1 to [`FLAGS_CYCLE_MOST`]).
    Cycle(u64, [u32; FLAGS_CYCLE_MOST], usize),
}

/// C3HUNT: dev builds allow the 34fb probe on bit 20, independently selecting
/// diffuse and glossy on 21 and 22. Neither selector is valid without the meter.
fn resolve_pin_mask(mask: u32) -> bool {
    let pins = mask & !FLAGS_TAKEN;
    pins == 0 || (cfg!(feature = "monitors") && pins & !0x700000 == 0 && pins & 0x100000 != 0)
}

/// A mask's text: hex with `0x`, else decimal.
fn flags_mask_parse(text: &str) -> Option<u32> {
    let text = text.trim();
    let mask = match text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
        Some(hex) => u32::from_str_radix(hex, 16).ok()?,
        None => text.parse::<u32>().ok()?,
    };
    resolve_pin_mask(mask).then_some(mask)
}

/// A window's length in milliseconds from its text in seconds (1 or more).
fn flags_seconds_parse(text: &str) -> Option<u64> {
    let seconds = text.trim().parse::<f64>().ok().filter(|s| s.is_finite() && *s >= 1.0)?;
    Some((seconds * 1000.0) as u64)
}

/// [`FlagsMode`] from the variable's text (`None`: unset).
fn flags_mode_parse(text: Option<&str>) -> Result<FlagsMode, String> {
    let Some(text) = text.map(str::trim).filter(|t| !t.is_empty()) else { return Ok(FlagsMode::Fixed(NORT_FLAGS_DEFAULT)) };
    let bad = || {
        format!(
            "LARP_NORT_FLAGS={text} is not <mask>, alternate:<seconds, 1 or more>:<mask> or cycle:<seconds, 1 or \
             more>:<mask>,<mask>,.. (1 to {FLAGS_CYCLE_MOST} masks; a mask 0x0..0xffff, dev 34fb meter bit 20 with optional bits 21 and 22)"
        )
    };
    if let Some(rest) = text.strip_prefix("alternate:") {
        let (seconds, mask) = rest.split_once(':').ok_or_else(bad)?;
        let every = flags_seconds_parse(seconds).ok_or_else(bad)?;
        let mask = flags_mask_parse(mask).ok_or_else(bad)?;
        return Ok(FlagsMode::Alternate(every, mask));
    }
    if let Some(rest) = text.strip_prefix("cycle:") {
        let (seconds, list) = rest.split_once(':').ok_or_else(bad)?;
        let every = flags_seconds_parse(seconds).ok_or_else(bad)?;
        let mut masks = [0u32; FLAGS_CYCLE_MOST];
        let mut n = 0;
        for item in list.split(',') {
            if n == FLAGS_CYCLE_MOST {
                return Err(bad());
            }
            masks[n] = flags_mask_parse(item).ok_or_else(bad)?;
            n += 1;
        }
        return Ok(FlagsMode::Cycle(every, masks, n));
    }
    flags_mask_parse(text).map(FlagsMode::Fixed).ok_or_else(bad)
}

/// The form a mode was given in, for the lines.
fn flags_form(mode: FlagsMode) -> &'static str {
    match mode {
        FlagsMode::Fixed(_) => "LARP_NORT_FLAGS",
        FlagsMode::Alternate(..) => "LARP_NORT_FLAGS=alternate",
        FlagsMode::Cycle(..) => "LARP_NORT_FLAGS=cycle",
    }
}

/// A mask's bits by name (`none` for 0).
fn flags_names(mask: u32) -> String {
    let names: Vec<String> = (0u32..32)
        .filter(|b| (mask >> b) & 1 == 1)
        .map(|b| match b {
            20 => "meter34fb".to_owned(),
            21 => "diffuse34fb".to_owned(),
            22 => "glossy34fb".to_owned(),
            _ => FLAG_NAMES.get(b as usize).map_or_else(|| format!("bit{b}"), |n| (*n).to_owned()),
        })
        .collect();
    if names.is_empty() { "none".to_owned() } else { names.join("+") }
}

/// The run's [`FlagsMode`] (a value not understood: 0, every fix off, said once), said at its
/// first use; a fixed word is the switch's word from here ([`FLAGS_NOW`]).
pub(crate) fn flags_mode() -> FlagsMode {
    static MODE: OnceLock<FlagsMode> = OnceLock::new();
    *MODE.get_or_init(|| {
        let text = std::env::var("LARP_NORT_FLAGS").ok();
        let unset = text.as_deref().is_none_or(|t| t.trim().is_empty());
        let mode = flags_mode_parse(text.as_deref()).unwrap_or_else(|why| {
            tracing::warn!("nort flags: {why}; the word stays 0 (every fix off)");
            FlagsMode::Fixed(0)
        });
        match mode {
            FlagsMode::Fixed(mask) => {
                FLAGS_NOW.store(mask, Relaxed);
                if unset {
                    tracing::info!(
                        "nort flags: {mask:#x} (default, all run: LARP_NORT_FLAGS unset; 0x0 is the old path) [{}] (C3NORT r88)",
                        flags_names(mask)
                    );
                } else {
                    tracing::info!("nort flags: {mask:#x} (fixed, all run) [{}] (C3NORT fx78, LARP_NORT_FLAGS)", flags_names(mask));
                }
            }
            FlagsMode::Alternate(every, mask) => tracing::info!(
                "nort flags: 0x0 (before the world) [none]; then {mask:#x} [{}] in the odd windows of {} s from the \
                 world's first frame, 0x0 in the even ones (C3NORT fx78, LARP_NORT_FLAGS=alternate)",
                flags_names(mask),
                every as f64 / 1000.0
            ),
            FlagsMode::Cycle(every, masks, n) => tracing::info!(
                "nort flags: 0x0 (before the world) [none]; then window k of {} s from the world's first frame takes \
                 mask k mod {n} of {} (C3NORT fx78, LARP_NORT_FLAGS=cycle)",
                every as f64 / 1000.0,
                masks[..n].iter().map(|&m| format!("{m:#x} [{}]", flags_names(m))).collect::<Vec<_>>().join(", ")
            ),
        }
        mode
    })
}

/// The word the switch wants now ([`frame_presented`] moves it with the windows).
static FLAGS_NOW: AtomicU32 = AtomicU32::new(0);
/// The word last given to the card's buffer (written behind a submission, [`flags_take`]): 0 when
/// the buffer is made (zeroed).
static FLAGS_SENT: AtomicU32 = AtomicU32::new(0);
/// The writes taken, for the upload slots, and those recorded behind a submission.
static FLAGS_SEQ: AtomicU64 = AtomicU64::new(0);
static FLAGS_WRITES: AtomicU64 = AtomicU64::new(0);
/// The word as the newest copy back found it on the card (low 32 bits) and that copy's number
/// (high 32 bits; 0: none landed yet): the switch's self-check.
static FLAGS_CARD: AtomicU64 = AtomicU64::new(0);
/// The current window of `alternate` (`u64::MAX`: none yet).
static FLAGS_WINDOW: AtomicU64 = AtomicU64::new(u64::MAX);

/// The word the switch wants now.
pub(crate) fn flags_now() -> u32 {
    flags_mode();
    FLAGS_NOW.load(Relaxed)
}

/// The word of `mode` at `since` ms from the world's first frame (`None`: before it), and the
/// window (`None`: no windows).
fn flags_window(mode: FlagsMode, since: Option<u64>) -> (u32, Option<u64>) {
    match (mode, since) {
        (FlagsMode::Fixed(mask), _) => (mask, None),
        (FlagsMode::Alternate(..), None) => (0, None),
        (FlagsMode::Alternate(every, mask), Some(t)) => {
            let window = t / every.max(1);
            (if window % 2 == 1 { mask } else { 0 }, Some(window))
        }
        (FlagsMode::Cycle(..), None) => (0, None),
        (FlagsMode::Cycle(every, masks, n), Some(t)) => {
            let window = t / every.max(1);
            (masks[(window % n.max(1) as u64) as usize], Some(window))
        }
    }
}

/// The card's word as the newest copy found it, for the lines: `0x.. (copy n)` or `none landed`.
fn flags_card_text() -> String {
    let card = FLAGS_CARD.load(Relaxed);
    match card >> 32 {
        0 => "none landed".to_owned(),
        copy => format!("{:#x} (copy {copy})", card as u32),
    }
}

/// At the present of `frame`, with `since` ms from the world's first frame: with `alternate` or `cycle`,
/// the word of the window, said at each window's start with the word the card held at the newest copy
/// back (the last window's, once a copy landed in it: the self-check). Written into the card's buffer
/// behind the next submission ([`counts_copy`]): every replacement's dispatch of a later submission reads it.
fn flags_presented(frame: u64, since: Option<u64>) {
    let mode = flags_mode();
    let (mask, window) = flags_window(mode, since);
    let Some(window) = window else { return };
    if FLAGS_WINDOW.swap(window, Relaxed) != window {
        let before = FLAGS_NOW.swap(mask, Relaxed);
        let every_s = match mode {
            FlagsMode::Alternate(every, _) | FlagsMode::Cycle(every, ..) => every as f64 / 1000.0,
            FlagsMode::Fixed(_) => 0.0,
        };
        tracing::info!(
            frame,
            every_s,
            "nort flags: {mask:#x} (window {window}) [{}]; was {before:#x}; the card held {} at the newest copy back; \
             written {} times so far (C3NORT fx78, {})",
            flags_names(mask),
            flags_card_text(),
            FLAGS_WRITES.load(Relaxed),
            flags_form(mode)
        );
    }
}

// ------------------------------------------------- C3NORT: replacements' counters at run time
// (`docs/topics/ray-tracing-off.md` "Counters")

/// Whether the replacement in use for program `hash` of `stage` counts ([`Counts`]): a bind of it
/// gives `u<SLOT_RT_COUNTS> space1` the layer's counters' buffer ([`counts_address`]).
pub(crate) fn counts_declared(hash: &str, stage: &str) -> bool {
    opened() && file(hash, stage).is_some_and(|f| f.counts.is_some())
}

/// The counters' buffer: [`STATE_BYTES`] in the card's memory (`Host::uav_buffer`, committed,
/// so zeroed when made), kept for the process's life. Shaders add to it with atomics and keep the
/// state they share there (gi.hlsli's room mean, sky light and indoor share; the cascades' copy;
/// the rooms' cells, past [`COUNTS_BYTES`]).
/// The CPU does not map it: the line every 30 s reads a copy of its first [`COUNTS_BYTES`] and its last (from [`SUMS_AT`]) in
/// `back`, a readback buffer of two pairs of [`SLOT_BYTES`] slots (a copy takes the pair the newest landed
/// does not hold, and fills both of its slots, one after the other: [`record_copy`]), mapped for
/// the process's life.
struct CountsBuffer {
    buffer: windows::Win32::Graphics::Direct3D12::ID3D12Resource,
    gpu: u64,
    back: windows::Win32::Graphics::Direct3D12::ID3D12Resource,
    data: usize,
    /// When it was made ([`copy_ms`]).
    made_ms: u64,
    /// C3NORT fx78: an upload buffer of [`FLAGS_UP_SLOTS`] slots of 16 bytes, mapped for the process's life,
    /// from which the flags word is copied into the buffer ([`record_flags`]); `None` if it could not be made
    /// (said once: the flags stay 0 on the card, every fix off).
    up: Option<(windows::Win32::Graphics::Direct3D12::ID3D12Resource, usize)>,
}

/// The readback buffer's slots: two pairs, each an early and a late copy.
const COUNTS_SLOTS: u64 = 4;
/// C3NORT fx78: behind the slots, the flags word as each pair's copy found it (4 bytes a pair).
const FLAGS_BACK_AT: u64 = COUNTS_SLOTS * SLOT_BYTES as u64;
/// C3NORT fx78: the flags' upload slots, used in turn, one per write (a write only at a change of the
/// word: a slot is used again 64 changes later, long after its copy has run).
const FLAGS_UP_SLOTS: u64 = 64;

// SAFETY: D3D12 objects are free-threaded; `data` is a persistent mapping only read here, under
// [`COPIES`]'s lock.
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
            let made = crate::host::host().and_then(|host| {
                let buffer = host.uav_buffer(crate::hostmem::Pool::Bind, u64::from(STATE_BYTES))?;
                let back = host.read_back_buffer(crate::hostmem::Pool::Bind, FLAGS_BACK_AT + 16)?;
                let mut data = std::ptr::null_mut();
                // SAFETY: a live readback buffer, mapped whole for the process's life (read only
                // after a copy into it has run: `counts_landed`).
                unsafe { back.Map(0, None, Some(&mut data)) }.ok()?;
                (!data.is_null()).then(|| (buffer, back, data as usize))
            });
            let Some((buffer, back, data)) = made else {
                tracing::warn!(
                    "replacement counters: their buffer could not be made; the dispatches of the replacements that \
                     count are dropped"
                );
                return None;
            };
            crate::host::name(&buffer, || "replacement counters (u252 space1)".into());
            crate::host::name(&back, || "replacement counters' copies back".into());
            // SAFETY: a live buffer.
            let gpu = unsafe { buffer.GetGPUVirtualAddress() };
            tracing::info!(
                bytes = STATE_BYTES,
                copied = SLOT_BYTES,
                "replacement counters: their buffer is made, in the card's memory (a copy of it read back every \
                 second, its sums written every 30 s)"
            );
            let up = crate::host::host()
                .and_then(|host| host.upload_buffer(crate::hostmem::Pool::Bind, FLAGS_UP_SLOTS * 16))
                .map(|(up, data)| (up, data as usize));
            match &up {
                Some((up, _)) => crate::host::name(up, || "replacement flags (LARP_NORT_FLAGS) up".into()),
                None => tracing::warn!(
                    "nort flags: their upload buffer could not be made; the word stays 0 on the card (every fix off)"
                ),
            }
            Some(CountsBuffer { buffer, gpu, back, data, made_ms: copy_ms(), up })
        })
        .as_ref()
        .map(|b| b.gpu)
}

/// The copies of the counters' buffer read back: asked once a second ([`counts_ask`]), each
/// recorded behind a submission's lists (`crate::copyback::behind`, [`counts_copy`]) and landed
/// once that submission has run (`crate::host` `read_backs`, [`counts_landed`]). One is in the
/// air at a time, into the pair of slots the newest landed does not hold, so that pair is not
/// written while the line reads it. One that has not landed after [`COPY_STUCK_MS`] (its list
/// cleared unrun) is lost: it no longer holds the next, and should it land after all, it is
/// counted but not read (the next may be writing its pair).
struct Copies {
    /// The number of the newest copy taken (from 1), and when, in ms ([`copy_ms`]).
    sent: u64,
    sent_ms: u64,
    /// Whether `sent` is in the air.
    in_air: bool,
    /// The number of the newest copy landed (0: none yet), its pair, and when.
    landed: u64,
    landed_pair: u8,
    landed_ms: u64,
    /// Since the start: copies recorded behind a submission's lists (taken, less those whose list
    /// was not recorded), landed, lost (in the air past [`COPY_STUCK_MS`] and not landed since),
    /// and asked for but not recorded (no list). Self-check: recorded = landings + in the air + lost.
    recorded: u64,
    landings: u64,
    lost: u64,
    no_list: u64,
}

static COPIES: std::sync::Mutex<Copies> = std::sync::Mutex::new(Copies {
    sent: 0,
    sent_ms: 0,
    in_air: false,
    landed: 0,
    landed_pair: 0,
    landed_ms: 0,
    recorded: 0,
    landings: 0,
    lost: 0,
    no_list: 0,
});

/// The room's mean light (its luma, in the units b48d's rays have before their store scale) in each
/// copy landed since the last line ([`counts_landed`], about one a second; at most
/// [`ROOM_LIGHTS_MOST`]): the 30 s sums cannot show a mean that settles in three
/// (`docs/topics/ray-tracing-off.md` "Indoors").
static ROOM_LIGHT: std::sync::Mutex<Vec<f32>> = std::sync::Mutex::new(Vec::new());
const ROOM_LIGHTS_MOST: usize = 64;

/// Where the mean's three 32-bit floats lie (`shaders/replace-nort/gi.hlsli` `GI_ROOM_AT`).
const ROOM_LIGHT_AT: usize = 0x1e0;

/// The luma of the room's mean light in a copy of the counters' buffer, as gi.hlsli's `gi_luma` has it.
fn room_luma(copy: &[u8]) -> f32 {
    let channel = |k: usize| {
        let at = ROOM_LIGHT_AT + 4 * k;
        f32::from_le_bytes([copy[at], copy[at + 1], copy[at + 2], copy[at + 3]])
    };
    0.2125 * channel(0) + 0.7154 * channel(1) + 0.0721 * channel(2)
}

fn room_lights() -> std::sync::MutexGuard<'static, Vec<f32>> {
    ROOM_LIGHT.lock().unwrap_or_else(|e| e.into_inner())
}

/// Where b48d48f8304e5bd3's meter of the light on the screen lies (`shaders/replace-nort/meter.hlsli`
/// `NORT_METER_AT`): eleven 32-bit floats (the means [`METER_NAMES`] names, then the points behind the
/// first five), then the dispatches that wrote them.
const METER_AT: usize = 0x2a0;
const METER_FLOATS: usize = 11;
const METER_NAMES: [&str; 6] = ["room_bounce", "room_lit", "out_bounce", "out_lit", "sky_lit", "store_scale"];

/// A reading of the meter.
type Meter = [f32; METER_FLOATS];

/// The meter in each copy landed since the last line ([`counts_landed`], as [`ROOM_LIGHT`]), `None`
/// where b48d had not run since the copy before; and the dispatches of the last one read.
static METER: std::sync::Mutex<(u32, Vec<Option<Meter>>)> = std::sync::Mutex::new((0, Vec::new()));

fn meters() -> std::sync::MutexGuard<'static, (u32, Vec<Option<Meter>>)> {
    METER.lock().unwrap_or_else(|e| e.into_inner())
}

/// The meter in a copy of the counters' buffer: its floats and its dispatches.
fn meter(copy: &[u8]) -> (Meter, u32) {
    let word = |k: usize| {
        let at = METER_AT + 4 * k;
        u32::from_le_bytes([copy[at], copy[at + 1], copy[at + 2], copy[at + 3]])
    };
    (std::array::from_fn(|k| f32::from_bits(word(k))), word(METER_FLOATS))
}

/// The readings for the log: each mean's series by its name (`-` where the pass did not run), and
/// the points behind the last one's means; none without a reading.
fn meter_text(readings: &[Option<Meter>]) -> Option<(String, String)> {
    let last = readings.iter().rev().find_map(Option::as_ref)?;
    let series: Vec<String> = METER_NAMES
        .iter()
        .enumerate()
        .map(|(k, name)| {
            let values: Vec<String> =
                readings.iter().map(|r| r.as_ref().map_or_else(|| "-".to_owned(), |r| format!("{:.4e}", r[k]))).collect();
            format!("{name}: {}", values.join(" "))
        })
        .collect();
    let points: Vec<String> = last[METER_NAMES.len()..].iter().map(|p| format!("{p:.0}")).collect();
    Some((series.join("; "), points.join("/")))
}

/// The rooms' slots in a copy of the counters' buffer (roomcells.hlsli `RC_ROOM_AT`) and the camera's word beside them.
const ROOM_SLOTS_AT: usize = 0xe00;
const CAMERA_ROOM_AT: usize = 0x1f8;

/// A 16-bit float.
fn half(h: u16) -> f32 {
    let (e, m) = (i32::from(h >> 10 & 31), f32::from(h & 1023));
    let v = if e == 0 { m * 2f32.powi(-24) } else { (1024.0 + m) * 2f32.powi(e - 25) };
    if h >> 15 == 0 { v } else { -v }
}

/// The rooms' cells in one copy.
#[derive(Clone, Copy, PartialEq, Debug)]
struct RoomCells {
    /// Rooms with light of their own, their cells, those of them in view.
    rooms: u32,
    cells: u32,
    seen: u32,
    /// The camera's room (0: outside or a doorway), its light (luma before the store scale), the outside's.
    camera: u32,
    light: f32,
    outside: f32,
}

fn room_cells(copy: &[u8]) -> RoomCells {
    let word = |at: usize| u32::from_le_bytes([copy[at], copy[at + 1], copy[at + 2], copy[at + 3]]);
    let camera = match word(CAMERA_ROOM_AT) & 8191 {
        r if r < 8190 => r,
        _ => 0,
    };
    let mut out = RoomCells { rooms: 0, cells: 0, seen: 0, camera, light: 0.0, outside: 0.0 };
    let mut newest = 0;
    for k in 0..32 {
        let at = ROOM_SLOTS_AT + 16 * k;
        let (s, rg, bo, n) = (word(at), word(at + 4), word(at + 8), word(at + 12));
        let (room, cells) = (s & 8191, s >> 13 & 2047);
        if n >= newest {
            newest = n;
            out.outside = half((bo >> 16) as u16);
        }
        if cells == 0 {
            continue;
        }
        out.rooms += 1;
        out.cells += cells;
        out.seen += s >> 24;
        if camera != 0 && room == camera {
            out.light = 0.2125 * half(rg as u16) + 0.7154 * half((rg >> 16) as u16) + 0.0721 * half(bo as u16);
        }
    }
    out
}

/// The line's values: rooms/cells/seen/camera's room/its light/outside, a copy each.
fn room_cells_text(kept: &[RoomCells]) -> Option<String> {
    kept.iter().any(|r| r.cells > 0).then(|| {
        kept.iter()
            .map(|r| format!("{}/{}/{}/{:#x}/{:.4e}/{:.4e}", r.rooms, r.cells, r.seen, r.camera, r.light, r.outside))
            .collect::<Vec<_>>()
            .join(" ")
    })
}

/// The rooms' cells in each copy landed since the last line ([`counts_landed`], as [`ROOM_LIGHT`]).
static ROOM_CELLS: std::sync::Mutex<Vec<RoomCells>> = std::sync::Mutex::new(Vec::new());

fn room_cells_kept() -> std::sync::MutexGuard<'static, Vec<RoomCells>> {
    ROOM_CELLS.lock().unwrap_or_else(|e| e.into_inner())
}

/// C3NORT r91: the sums kept apart by the switch's word ([`ByWord`]), by name and byte of the counters' buffer, as
/// the `.inputs` files name them (a test holds them equal): 3592426e3e9142d8's block (the primary probes' tags, bits 12 to
/// 14, and the day gate's fill light, bit 10) and 06bb6e728c7c99bf's (the rays out of an opening, bits 0 and 3). r94: the day
/// gate (b957) and the day rays it leaves or takes (b48d, bits 10 and 11), the rays filled from a cell and those whose cell
/// was never lit by day (b48d's, in b0095's line, bit 7), the panes the room closes in and those with its cells' mean (06bb's,
/// bit 8) beside the counts they are part of. r95: b48d's day rays of the second try and their light, those with the
/// picture's, and the rays from the back of a blind and theirs (bit 12). r96: the panes that kept the light beside them (bit 8),
/// the rays a cell gave less than it held (bits 4 and 15) and the filled rays with their light. r97: the rays that met something
/// in the opening they left by (bit 5) and the openings' light put into the cells (bit 7).
const BY_WORD: [(&str, &str, usize); 30] = [
    ("3592426e3e9142d8", "primary_walked", 0x650),
    ("3592426e3e9142d8", "primary_tagged", 0x658),
    ("3592426e3e9142d8", "tag_takes", 0x6f8),
    ("3592426e3e9142d8", "tag_turned", 0x6b0),
    ("3592426e3e9142d8", "gate_lights", 0x660),
    ("3592426e3e9142d8", "gate_fill", 0x668),
    ("3592426e3e9142d8", "closed_rays", 0x700),
    ("06bb6e728c7c99bf", "misses", 0x150),
    ("06bb6e728c7c99bf", "ray_out", 0x170),
    ("06bb6e728c7c99bf", "ray_low", 0x178),
    ("b957ea3d24638c72", "gate_over", 0x720),
    ("b48d48f8304e5bd3", "day_rays", 0x28),
    ("b48d48f8304e5bd3", "day_switched", 0x38),
    ("b0095eb50222e808", "fills_cell", 0x7b8),
    ("b0095eb50222e808", "fills_unlearnt", 0x780),
    ("06bb6e728c7c99bf", "over", 0x180),
    ("06bb6e728c7c99bf", "room_closed_flag", 0x128),
    ("06bb6e728c7c99bf", "pane_closed", 0x198),
    ("06bb6e728c7c99bf", "pane_cells", 0x188),
    ("b48d48f8304e5bd3", "day_moved_back", 0xd8),
    ("b48d48f8304e5bd3", "day_back_luma_x1024", 0x98),
    ("b48d48f8304e5bd3", "day_own", 0x18),
    ("b48d48f8304e5bd3", "thin_rays", 0xa8),
    ("b48d48f8304e5bd3", "thin_luma_x1024", 0xb8),
    ("b58eb3ca6ee46427", "pane_kept", 0x600),
    ("b58eb3ca6ee46427", "fills_capped", 0x5a0),
    ("b48d48f8304e5bd3", "room_filled", 0x68),
    ("b48d48f8304e5bd3", "fill_luma_x1024", 0x88),
    ("06bb6e728c7c99bf", "ray_shut", 0x1d8),
    ("b58eb3ca6ee46427", "win_luma_x1024", 0x598),
];
/// C3NORT r96, r97: the checks whose sums stand in different `counts` lines (a file's `check` sees one line alone): the
/// left side's sums and the one that bounds them, by [`BY_WORD`]'s names. The programs add the right side first.
const CROSS_CHECKS: [(&[&str], &str); 3] =
    [(&["pane_cells", "pane_kept"], "pane_closed"), (&["ray_shut"], "room_closed_flag"), (&["fills_capped"], "fills_cell")];

/// [`CROSS_CHECKS`] with their two sides, the left from `early` and the right from `late` as [`sums_text`] has them; whether
/// every one passed.
fn cross_checks_text(early: &[u8], late: &[u8]) -> (String, bool) {
    let sum = |name: &str, from: &[u8]| {
        let at = BY_WORD.iter().find(|w| w.1 == name).expect("a sum of BY_WORD's").2;
        u128::from(u64::from_le_bytes(std::array::from_fn(|k| from[at + k])))
    };
    let mut all = true;
    let checks = CROSS_CHECKS.map(|(left, right)| {
        let (l, r) = (left.iter().map(|n| sum(n, early)).sum::<u128>(), sum(right, late));
        all &= l <= r;
        format!("{} <= {right}: {} ({l}, {r})", left.join(" + "), if l <= r { "passed" } else { "FAILED" })
    });
    (checks.join(", "), all)
}

/// How long the card must have held a word before its sums count as that word's: the light and the probes' tags of the
/// window before are in the picture and in the tables for some seconds.
const BY_WORD_SETTLE_MS: u64 = 7000;
type WordSums = [u64; BY_WORD.len()];

/// What the sums grew by under each word of the switch, with `alternate` and `cycle`. The 30 s lines straddle windows of a
/// few seconds, and with a cycle of 30 or 60 s they hold the same masks together every time (c3nortpf2a), so no mask's share
/// can be had from them. Each second's copy carries the word the card held with the sums: what they grew by between two
/// copies of one word is that word's, once it has been held [`BY_WORD_SETTLE_MS`]; all else is `settling`'s.
#[derive(Debug)]
struct ByWord {
    first: Option<WordSums>,
    /// The last copy: its word, when it landed (ms), its sums; and when the first copy with that word landed.
    last: Option<(u32, u64, WordSums)>,
    since: u64,
    /// Each word's ms and sums, and those of the seconds after a switch.
    words: Vec<(u32, u64, WordSums)>,
    settling: (u64, WordSums),
}

impl ByWord {
    const fn new() -> ByWord {
        ByWord { first: None, last: None, since: 0, words: Vec::new(), settling: (0, [0; BY_WORD.len()]) }
    }

    /// A copy that found `word` on the card landed at `ms`.
    fn land(&mut self, word: u32, ms: u64, sums: WordSums) {
        match self.last {
            None => {
                self.first = Some(sums);
                self.since = ms;
            }
            Some((was, at, had)) => {
                let (held, into) = if was == word && at >= self.since + BY_WORD_SETTLE_MS {
                    let found = self.words.iter().position(|w| w.0 == word);
                    if found.is_none() {
                        self.words.push((word, 0, [0; BY_WORD.len()]));
                    }
                    let k = found.unwrap_or(self.words.len() - 1);
                    let w = &mut self.words[k];
                    (&mut w.1, &mut w.2)
                } else {
                    (&mut self.settling.0, &mut self.settling.1)
                };
                *held += ms.saturating_sub(at);
                for (k, sum) in into.iter_mut().enumerate() {
                    *sum = sum.wrapping_add(sums[k].wrapping_sub(had[k]));
                }
                if was != word {
                    self.since = ms;
                }
            }
        }
        self.last = Some((word, ms, sums));
    }

    /// The line's values, each word's seconds and sums, and whether the parts add up to what the sums grew by since the
    /// first copy; none before two copies have landed.
    fn text(&self) -> Option<(String, bool)> {
        let (first, (_, _, last)) = (self.first?, self.last?);
        if self.settling.0 == 0 && self.words.is_empty() {
            return None;
        }
        let one = |name: String, ms: u64, sums: &WordSums| {
            let sums = BY_WORD.iter().zip(sums).map(|((_, n, _), v)| format!("{n}={v}")).collect::<Vec<_>>().join(" ");
            format!("{name} {:.1} s {sums}", ms as f64 / 1000.0)
        };
        let mut words: Vec<_> = self.words.iter().collect();
        words.sort_by_key(|w| w.0);
        let mut parts: Vec<String> = words.iter().map(|w| one(format!("{:#x}", w.0), w.1, &w.2)).collect();
        parts.push(one("settling".to_owned(), self.settling.0, &self.settling.1));
        let passed = (0..BY_WORD.len()).all(|k| {
            let all = self.words.iter().fold(self.settling.1[k], |s, w| s.wrapping_add(w.2[k]));
            all == last[k].wrapping_sub(first[k])
        });
        Some((parts.join("; "), passed))
    }
}

/// The sums by word of the copies landed ([`counts_landed`], as [`ROOM_LIGHT`]).
static BY_WORDS: std::sync::Mutex<ByWord> = std::sync::Mutex::new(ByWord::new());

fn by_words() -> std::sync::MutexGuard<'static, ByWord> {
    BY_WORDS.lock().unwrap_or_else(|e| e.into_inner())
}

/// A copy is asked for ([`counts_ask`]) and not yet taken by a submission.
static COPY_ASKED: AtomicBool = AtomicBool::new(false);

/// A copy in the air this long is taken as lost.
const COPY_STUCK_MS: u64 = 5000;

fn copy_ms() -> u64 {
    static START: OnceLock<std::time::Instant> = OnceLock::new();
    START.get_or_init(std::time::Instant::now).elapsed().as_millis() as u64
}

fn copies() -> std::sync::MutexGuard<'static, Copies> {
    COPIES.lock().unwrap_or_else(|e| e.into_inner())
}

/// Once a second (`crate::hostmem`'s): asks for a copy of the counters' buffer, once it is made.
pub(crate) fn counts_ask() {
    if COUNTS_BUFFER.get().is_some_and(Option::is_some) {
        COPY_ASKED.store(true, Relaxed);
    }
}

/// A copy of the counters' buffer into a pair of slots of the readback buffer, taken by a
/// submission ([`counts_copy`]): recorded behind its lists ([`CountsCopy::record`]), then either
/// [`CountsCopy::not_recorded`] or its number and pair deferred to the list's landing
/// ([`counts_landed`]). C3NORT fx78: or (and, ahead of the copy) a write of the flags word
/// ([`FlagsWrite`]) when the word the card holds is not the one the switch wants.
pub(crate) struct CountsCopy {
    buffer: &'static CountsBuffer,
    /// The copy back, if one is taken: its number, and the pair of slots it fills (the one the
    /// newest landed copy does not hold).
    copy: Option<(u64, u8)>,
    flags: Option<FlagsWrite>,
}

/// C3NORT fx78: a write of the flags word into the counters' buffer at [`NORT_FLAGS_AT`],
/// copied from byte `at` of the flags' upload buffer, which holds `mask`; the card held `before`.
#[derive(Debug, Clone, Copy)]
struct FlagsWrite {
    mask: u32,
    before: u32,
    at: u64,
}

/// The copy asked for, if one is and none is in the air (`crate::copyback::behind`, for each
/// submission). One in the air past [`COPY_STUCK_MS`] is counted lost and no longer holds it.
/// C3NORT fx78: and the flags word's write, when the switch wants another word than the one
/// last written ([`flags_take`]).
pub(crate) fn counts_copy() -> Option<CountsCopy> {
    let asked = COPY_ASKED.load(Relaxed);
    let (want, sent) = (flags_now(), FLAGS_SENT.load(Relaxed));
    if !asked && want == sent {
        return None;
    }
    let buffer = COUNTS_BUFFER.get()?.as_ref()?;
    let flags = flags_take(buffer, want, sent);
    let copy = if asked { copy_take() } else { None };
    if copy.is_none() && flags.is_none() {
        return None;
    }
    Some(CountsCopy { buffer, copy, flags })
}

/// The copy asked for, if none is in the air ([`counts_copy`]): its number and pair.
fn copy_take() -> Option<(u64, u8)> {
    let mut c = copies();
    let now = copy_ms();
    if c.in_air && now < c.sent_ms + COPY_STUCK_MS {
        return None;
    }
    if !COPY_ASKED.swap(false, Relaxed) {
        return None;
    }
    if c.in_air {
        c.lost += 1;
    }
    c.sent += 1;
    c.sent_ms = now;
    c.in_air = true;
    // Counted as recorded from here (under the lock), taken back if its list is not: the line's
    // self-check holds at every moment it can look.
    c.recorded += 1;
    let pair = if c.landed == 0 { 0 } else { (c.landed_pair + 1) % 2 };
    Some((c.sent, pair))
}

/// C3NORT fx78: the flags word's write, if the switch wants `want` and the card was last
/// given `sent` (the buffer is zeroed when made: 0 until the first write), taken by this
/// submission alone: `want` put into the next upload slot.
fn flags_take(buffer: &CountsBuffer, want: u32, sent: u32) -> Option<FlagsWrite> {
    if want == sent {
        return None;
    }
    let (_, data) = buffer.up.as_ref()?;
    FLAGS_SENT.compare_exchange(sent, want, Relaxed, Relaxed).ok()?;
    let at = 16 * (FLAGS_SEQ.fetch_add(1, Relaxed) % FLAGS_UP_SLOTS);
    // SAFETY: the upload buffer holds FLAGS_UP_SLOTS slots of 16 bytes, mapped for the process's
    // life; this slot was last copied from 64 writes ago, long run.
    unsafe { (*data as *mut u8).add(at as usize).cast::<u32>().write_volatile(want) };
    Some(FlagsWrite { mask: want, before: sent, at })
}

impl CountsCopy {
    /// Records on `list`, behind the submission's lists: the flags word's write if it holds one
    /// ([`record_flags`]); then the copy, if it holds one: a barrier (the shaders' adds and
    /// stores before it), the buffer's bytes into its pair's early slot, a barrier, then into its
    /// late slot ([`record_copy`]), and the flags word into the pair's word behind the slots.
    pub(crate) fn record(&self, list: &windows::Win32::Graphics::Direct3D12::ID3D12GraphicsCommandList) {
        if let (Some(f), Some((up, _))) = (&self.flags, &self.buffer.up) {
            record_flags(list, &self.buffer.buffer, up, f.at);
        }
        if let Some((_, pair)) = self.copy {
            record_copy(list, &self.buffer.buffer, &self.buffer.back, pair);
            // SAFETY: an open list; the buffer is in the copy's read since record_copy's first
            // barrier, and the word's place behind the readback buffer's slots is written by no
            // other copy of this list.
            unsafe {
                list.CopyBufferRegion(
                    &self.buffer.back,
                    FLAGS_BACK_AT + 4 * u64::from(pair),
                    &self.buffer.buffer,
                    u64::from(NORT_FLAGS_AT),
                    4,
                );
            }
        }
    }

    /// The list holding it is recorded: its number and pair, for the list's landing ((0, 0)
    /// for a write of the flags alone: [`counts_landed`] passes over number 0).
    pub(crate) fn sent(self) -> (u64, u8) {
        if let Some(f) = self.flags {
            FLAGS_WRITES.fetch_add(1, Relaxed);
            tracing::debug!(mask = f.mask, before = f.before, "nort flags: the word's write recorded behind a submission");
        }
        self.copy.unwrap_or((0, 0))
    }

    /// The list that would hold it could not be recorded: not counted as recorded, asked again;
    /// the flags word to be written again (unless the switch has moved on since).
    pub(crate) fn not_recorded(self) {
        if let Some(f) = self.flags {
            let _ = FLAGS_SENT.compare_exchange(f.mask, f.before, Relaxed, Relaxed);
        }
        let Some((number, _)) = self.copy else { return };
        let mut c = copies();
        c.no_list += 1;
        c.recorded = c.recorded.saturating_sub(1);
        if c.sent == number {
            c.in_air = false;
        } else {
            // A newer copy was taken past it: it was counted lost.
            c.lost = c.lost.saturating_sub(1);
        }
        COPY_ASKED.store(true, Relaxed);
    }
}

/// C3NORT fx78: records on `list` the copy of the flags word from byte `at` of `up` (the
/// flags' upload buffer) into the counters' buffer `buffer` at [`NORT_FLAGS_AT`]: a global barrier
/// from every stage's unordered access to the copy's write, the copy, and a global barrier from it
/// back to every stage's unordered access (the shaders of the submissions behind read the word).
/// The layer's barriers are the enhanced kind; without them, a UAV barrier each side, as
/// [`record_copy`] has.
fn record_flags(
    list: &windows::Win32::Graphics::Direct3D12::ID3D12GraphicsCommandList,
    buffer: &windows::Win32::Graphics::Direct3D12::ID3D12Resource,
    up: &windows::Win32::Graphics::Direct3D12::ID3D12Resource,
    at: u64,
) {
    use windows::Win32::Graphics::Direct3D12::*;
    use windows::core::Interface;
    let barrier = |b: &D3D12_GLOBAL_BARRIER| D3D12_BARRIER_GROUP {
        Type: D3D12_BARRIER_TYPE_GLOBAL,
        NumBarriers: 1,
        Anonymous: D3D12_BARRIER_GROUP_0 { pGlobalBarriers: b },
    };
    let to_copy = D3D12_GLOBAL_BARRIER {
        SyncBefore: D3D12_BARRIER_SYNC_ALL,
        SyncAfter: D3D12_BARRIER_SYNC_COPY,
        AccessBefore: D3D12_BARRIER_ACCESS_UNORDERED_ACCESS,
        AccessAfter: D3D12_BARRIER_ACCESS_COPY_DEST,
    };
    let to_shaders = D3D12_GLOBAL_BARRIER {
        SyncBefore: D3D12_BARRIER_SYNC_COPY,
        SyncAfter: D3D12_BARRIER_SYNC_ALL,
        AccessBefore: D3D12_BARRIER_ACCESS_COPY_DEST,
        AccessAfter: D3D12_BARRIER_ACCESS_UNORDERED_ACCESS,
    };
    // SAFETY: an open list and groups pointing at live barriers; both buffers live for the
    // process; the word lies inside the buffer (STATE_BYTES) and the slot inside `up`.
    unsafe {
        let list7 = list.cast::<ID3D12GraphicsCommandList7>().ok();
        let uav = || D3D12_RESOURCE_BARRIER { Type: D3D12_RESOURCE_BARRIER_TYPE_UAV, ..Default::default() };
        match &list7 {
            Some(l) => l.Barrier(&[barrier(&to_copy)]),
            None => list.ResourceBarrier(&[uav()]),
        }
        list.CopyBufferRegion(buffer, u64::from(NORT_FLAGS_AT), up, at, 4);
        match &list7 {
            Some(l) => l.Barrier(&[barrier(&to_shaders)]),
            None => list.ResourceBarrier(&[uav()]),
        }
    }
}

/// Records on `list` a copy of `buffer`'s sums (the counters' buffer, unordered access; its first [`COUNTS_BYTES`], then those
/// from [`SUMS_AT`]) into pair `pair` of `back` (a readback buffer of [`COUNTS_SLOTS`] slots, in the copy-destination state): a global
/// barrier from every stage's unordered access to the copy's read (the layer's barriers are the
/// enhanced kind, `crate::barriers`; a buffer has no layout), the early copy into slot `2 pair`, a
/// global barrier from copies to copies, then the late copy into slot `2 pair + 1`. The late copy
/// starts once the early one has ended, so every sum in it is at least that in the early one, also
/// while shaders on the other queue add during the copies: a check's left side read from the early
/// copy and its right side from the late one holds whenever the shaders' adds keep it ([`sums_text`]).
/// (A legacy UAV barrier orders shaders' unordered accesses among themselves, not a copy behind
/// them, nor two copies.)
fn record_copy(
    list: &windows::Win32::Graphics::Direct3D12::ID3D12GraphicsCommandList,
    buffer: &windows::Win32::Graphics::Direct3D12::ID3D12Resource,
    back: &windows::Win32::Graphics::Direct3D12::ID3D12Resource,
    pair: u8,
) {
    use windows::Win32::Graphics::Direct3D12::*;
    use windows::core::Interface;
    let bytes = u64::from(SLOT_BYTES);
    let early = 2 * u64::from(pair) * bytes;
    let barrier = |b: &D3D12_GLOBAL_BARRIER| D3D12_BARRIER_GROUP {
        Type: D3D12_BARRIER_TYPE_GLOBAL,
        NumBarriers: 1,
        Anonymous: D3D12_BARRIER_GROUP_0 { pGlobalBarriers: b },
    };
    let shaders = D3D12_GLOBAL_BARRIER {
        SyncBefore: D3D12_BARRIER_SYNC_ALL,
        SyncAfter: D3D12_BARRIER_SYNC_COPY,
        AccessBefore: D3D12_BARRIER_ACCESS_UNORDERED_ACCESS,
        AccessAfter: D3D12_BARRIER_ACCESS_COPY_SOURCE,
    };
    // The early copy's writes before the late copy's: a write-after-write on the readback buffer,
    // which orders the two copies whole.
    let copies = D3D12_GLOBAL_BARRIER {
        SyncBefore: D3D12_BARRIER_SYNC_COPY,
        SyncAfter: D3D12_BARRIER_SYNC_COPY,
        AccessBefore: D3D12_BARRIER_ACCESS_COPY_DEST,
        AccessAfter: D3D12_BARRIER_ACCESS_COPY_DEST,
    };
    // SAFETY: an open list and groups pointing at live barriers; both buffers live for the
    // process (or the caller's test); both slots lie inside `back` (pair 0 or 1 of COUNTS_SLOTS).
    unsafe {
        let copy = |to: u64| {
            list.CopyBufferRegion(back, to, buffer, 0, u64::from(COUNTS_BYTES));
            list.CopyBufferRegion(back, to + u64::from(COUNTS_BYTES), buffer, u64::from(SUMS_AT), u64::from(SUMS_BYTES));
            #[cfg(feature = "monitors")]
            {
                list.CopyBufferRegion(back, to + bytes - 48, buffer, u64::from(NORT_FLAGS_AT), 16);
                list.CopyBufferRegion(back, to + bytes - 32, buffer, room_ready::START, 32);
            }
        };
        let list7 = list.cast::<ID3D12GraphicsCommandList7>().ok();
        let uav = || D3D12_RESOURCE_BARRIER { Type: D3D12_RESOURCE_BARRIER_TYPE_UAV, ..Default::default() };
        match &list7 {
            Some(l) => l.Barrier(&[barrier(&shaders)]),
            None => list.ResourceBarrier(&[uav()]),
        }
        copy(early);
        match &list7 {
            Some(l) => l.Barrier(&[barrier(&copies)]),
            None => list.ResourceBarrier(&[uav()]),
        }
        copy(early + bytes);
    }
}

/// The submission holding copy `number` into pair `pair` has run (`crate::host` `read_backs`):
/// the pair holds the buffer as the card had it there. A lost copy landing late is counted, not
/// read: the copy taken past it may be writing the same pair. Number 0: a submission that only
/// wrote the flags word ([`CountsCopy::sent`]), no copy.
pub(crate) fn counts_landed(number: u64, pair: u8) {
    if number == 0 {
        return;
    }
    let mut c = copies();
    c.landings += 1;
    if number == c.sent {
        c.in_air = false;
        if number > c.landed {
            c.landed = number;
            c.landed_pair = pair;
            c.landed_ms = copy_ms();
            if let Some(buffer) = COUNTS_BUFFER.get().and_then(Option::as_ref) {
                // C3NORT fx78: the flags word as this copy found it (behind the slots).
                // SAFETY: the mapping holds the slots and 16 bytes behind them; the pair's word was
                // written by this copy, the newest landed (under the lock).
                let card = unsafe {
                    (buffer.data as *const u8).add((FLAGS_BACK_AT + 4 * u64::from(pair)) as usize).cast::<u32>().read_volatile()
                };
                FLAGS_CARD.store(u64::from(card) | number << 32, Relaxed);
                let bytes = SLOT_BYTES as usize;
                let slot = (2 * usize::from(pair) + 1) * bytes;
                // SAFETY: the mapping holds COUNTS_SLOTS slots of SLOT_BYTES; the late slot of the
                // pair just landed, which no copy writes while it is the newest landed (under the lock).
                let copy = unsafe { std::slice::from_raw_parts((buffer.data as *const u8).add(slot), bytes) };
                #[cfg(feature = "monitors")]
                {
                    // SAFETY: the same completed pair, its early slot immediately precedes the late one.
                    let early = unsafe { std::slice::from_raw_parts((buffer.data as *const u8).add(slot - bytes), bytes) };
                    room_ready::report(number, early, copy);
                    // C3HUNT: the ordinary named checks span multiple flag windows. Keep
                    // a stable pair's cumulative counts by the actual card word as well.
                    if card & 0x100000 != 0 {
                        let at = (COUNTS_BYTES + 0x150) as usize;
                        let stable = early[at..at + 256] == copy[at..at + 256];
                        let values: [u64; 32] = std::array::from_fn(|i| {
                            let p = at + i * 8;
                            u64::from_le_bytes(copy[p..p + 8].try_into().unwrap())
                        });
                        tracing::info!(
                            "C3HUNT resolve pin: copy={number} flags={card:#x} stable={stable} mat={:?} wood={:?}",
                            &values[..16], &values[16..],
                        );
                    }
                }
                let mut lights = room_lights();
                if lights.len() < ROOM_LIGHTS_MOST {
                    lights.push(room_luma(copy));
                }
                let mut kept = meters();
                if kept.1.len() < ROOM_LIGHTS_MOST {
                    let (reading, dispatches) = meter(copy);
                    let ran = dispatches != kept.0;
                    kept.0 = dispatches;
                    kept.1.push(ran.then_some(reading));
                }
                let mut cells = room_cells_kept();
                if cells.len() < ROOM_LIGHTS_MOST {
                    cells.push(room_cells(copy));
                }
                // r91: the sums by the word the card held, as this copy found both.
                by_words().land(
                    card,
                    c.landed_ms,
                    BY_WORD.map(|(_, _, at)| u64::from_le_bytes(std::array::from_fn(|k| copy[at + k]))),
                );
            }
        }
    } else {
        c.lost = c.lost.saturating_sub(1);
    }
}

/// C3NORT round 3: dispatches bound with the counters' buffer, by program (its hash's
/// number): a pass whose sums stay 0 while it is bound ran no thread that adds.
static COUNTED_BINDS: std::sync::Mutex<Option<HashMap<u64, u64>>> = std::sync::Mutex::new(None);

/// A dispatch of program `hash` is bound with the counters' buffer.
pub(crate) fn counts_bound(hash: &str) {
    let Ok(id) = u64::from_str_radix(hash, 16) else { return };
    *COUNTED_BINDS.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new).entry(id).or_default() += 1;
}

/// The sums of `c` in a copy of the counters' buffer's sums at `data` ([`record_copy`], [`counts_line`]).
fn sums(data: *const u8, c: &Counts) -> Vec<u64> {
    let at = c.copied().expect("declared within the copy (`inputs`)");
    (0..c.names.len())
        // SAFETY: `data` holds SLOT_BYTES and the sums lie within, each on 8 bytes.
        // (The test's mapping of a buffer shaders added to before it was read.)
        .map(|i| unsafe { data.add(at + 8 * i).cast::<u64>().read_volatile() })
        .collect()
}

/// The sums by name (`late`), and each check as passed or FAILED with its two sides: the left
/// from `early`, the right from `late`, read after it. Sums only grow, so a check that holds for
/// the shader's adds holds for those reads too. The line passes a pair's early copy and its late
/// one ([`record_copy`]: the late copy begins once the early one has ended, so shaders on the
/// other queue adding during the copies cannot fail a check). Whether every check passed.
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

/// The counters' first copy has not landed: whether that is expected (the buffer made less than
/// [`COPY_STUCK_MS`] ago, or a copy in the air for less than that) rather than a fault.
fn first_copy_due(now: u64, made_ms: u64, in_air: bool, sent_ms: u64) -> bool {
    now < made_ms + COPY_STUCK_MS || (in_air && now < sent_ms + COPY_STUCK_MS)
}

/// Every 30 s in every build (`crate::hostmem`'s cadence), once the counters' buffer is made: each
/// counting replacement's sums since the start, by name, and its checks, from the newest pair of
/// copies of the buffer read back ([`Copies`]: asked every second, so up to about a second and the
/// frames in the air behind the line). A failed check is a WARN; so is no copy landed in a buffer
/// older than [`COPY_STUCK_MS`] with none in the air (INFO before: the first copy not landed yet).
pub(crate) fn counts_line() {
    static IN_USE: OnceLock<Vec<(String, &'static str, &'static Counts)>> = OnceLock::new();
    let Some(buffer) = COUNTS_BUFFER.get().and_then(Option::as_ref) else {
        return;
    };
    // C3NORT fx78: the fixes' switch, with what the card held at the newest copy (its self-check: the
    // word wanted and last written are the card's once a copy has landed behind the write).
    if flags_mode() != FlagsMode::Fixed(0) || FLAGS_WRITES.load(Relaxed) > 0 {
        let (now, sent) = (flags_now(), FLAGS_SENT.load(Relaxed));
        tracing::info!(
            writes = FLAGS_WRITES.load(Relaxed),
            "nort flags on the card: {} at the newest copy back; wanted {now:#x} [{}], last written {sent:#x} (C3NORT fx78)",
            flags_card_text(),
            flags_names(now)
        );
    }
    let in_use = IN_USE.get_or_init(|| {
        let mut keys: Vec<&(String, &'static str)> =
            files().keys().chain(NORT.get().into_iter().flat_map(HashMap::keys)).collect();
        keys.sort();
        keys.dedup();
        keys.into_iter()
            .flat_map(|(hash, stage)| {
                let counts = file(hash, stage).and_then(|f| f.counts.as_ref());
                counts.into_iter().flat_map(Counts::blocks).map(move |c| (hash.clone(), *stage, c))
            })
            .collect()
    });
    // The newest pair landed (`Copies`), taken out of its slots while no copy can be recorded
    // into them; none yet: said, and nothing more.
    let bytes = SLOT_BYTES as usize;
    let now = copy_ms();
    let (copy, landed, age_ms, in_air, sent_ms, [asked_left, recorded, landings, lost, no_list]) = {
        let c = copies();
        let copy = (c.landed > 0).then(|| {
            let slot = 2 * usize::from(c.landed_pair) * bytes;
            // SAFETY: the mapping holds COUNTS_SLOTS slots of SLOT_BYTES; the pair of the newest
            // copy landed, written by no copy in the air (one at a time, into the other pair).
            unsafe { std::slice::from_raw_parts((buffer.data as *const u8).add(slot), 2 * bytes) }.to_vec()
        });
        let asked = u64::from(COPY_ASKED.load(Relaxed));
        (
            copy,
            c.landed,
            now.saturating_sub(c.landed_ms),
            c.in_air,
            c.sent_ms,
            [asked, c.recorded, c.landings, c.lost, c.no_list],
        )
    };
    // Its own check: every copy recorded landed, is in the air, or was lost.
    let in_air_n = u64::from(in_air);
    let kept = recorded == landings + in_air_n + lost;
    let check = if kept { "passed" } else { "FAILED" };
    let Some(copy) = copy else {
        let buffer_ms = now.saturating_sub(buffer.made_ms);
        if kept && first_copy_due(now, buffer.made_ms, in_air, sent_ms) {
            tracing::info!(
                buffer_ms,
                recorded,
                landings,
                in_air = in_air_n,
                lost,
                no_list,
                asked_left,
                check,
                "replacement counters: their first copy has not landed yet; their sums are not written (ms since \
                 the buffer was made; copies recorded behind a submission, landed, in the air, lost, not recorded \
                 for want of a list, one asked and not yet taken; recorded = landings + in_air + lost)"
            );
        } else {
            tracing::warn!(
                buffer_ms,
                recorded,
                landings,
                in_air = in_air_n,
                lost,
                no_list,
                asked_left,
                check,
                "replacement counters: no copy of their buffer has landed in its first seconds, none in the air (or \
                 their own check FAILED); their sums are not written (ms since the buffer was made; copies recorded \
                 behind a submission, landed, in the air, lost, not recorded for want of a list, one asked and not \
                 yet taken; recorded = landings + in_air + lost)"
            );
        }
        return;
    };
    if kept {
        tracing::info!(
            copy = landed,
            age_ms,
            recorded,
            landings,
            in_air = in_air_n,
            lost,
            no_list,
            asked_left,
            check,
            "replacement counters: the sums below are those of the newest copy of their buffer read back (its \
             number, ms since it landed; copies recorded behind a submission, landed, in the air, lost, not \
             recorded for want of a list, one asked and not yet taken; recorded = landings + in_air + lost)"
        );
    } else {
        tracing::warn!(
            copy = landed,
            age_ms,
            recorded,
            landings,
            in_air = in_air_n,
            lost,
            no_list,
            asked_left,
            check,
            "replacement counters: a self-check FAILED: the copies of their buffer recorded are not those landed, \
             in the air and lost (the newest's number, ms since it landed; copies recorded, landed, in the air, \
             lost, not recorded for want of a list, one asked and not yet taken)"
        );
    }
    // The room's mean light in each copy landed since the last line; none while no room was seen.
    let lights = std::mem::take(&mut *room_lights());
    if lights.iter().any(|l| *l > 0.0) {
        let n = lights.len();
        let values = lights.iter().map(|l| format!("{l:.4}")).collect::<Vec<_>>().join(" ");
        tracing::info!(
            n,
            values,
            "replacement counters: the room's mean light, about once a second since the last line (ray tracing off: \
             the luma a missed ray of a room takes, before the exposure)"
        );
    }
    // The light on the screen in each copy landed since the last line, with ray tracing off and on.
    let readings = std::mem::take(&mut meters().1);
    if let Some((means, points)) = meter_text(&readings) {
        tracing::info!(
            n = readings.len(),
            means,
            points,
            "replacement counters: the light on the screen, about once a second since the last line (C3NORT \
             meter.hlsli: geometric means of 32 x 18 points, before the store scale; - where the pass did not run; \
             points: those behind the last one's room_bounce/room_lit/out_bounce/out_lit/sky_lit)"
        );
    }
    // The rooms' cells in each copy landed since the last line; none while no room has any.
    let cells = std::mem::take(&mut *room_cells_kept());
    if let Some(values) = room_cells_text(&cells) {
        tracing::info!(
            n = cells.len(),
            jumps = crate::openings::jumps(),
            far = crate::openings::far_jumps(),
            values,
            "replacement counters: the rooms' cells, about once a second since the last line (C3NORT \
             roomcells.hlsli: rooms/cells/seen now/the camera's room/its light/the outside's, before the store scale; \
             jumps: the camera's cuts since the start; far: those of them over 4 m, which alone stop 34fb's seed)"
        );
    }
    // r91: the sums by the switch's word, where it moves.
    if matches!(flags_mode(), FlagsMode::Alternate(..) | FlagsMode::Cycle(..))
        && let Some((values, passed)) = by_words().text()
    {
        if passed {
            tracing::info!(
                values,
                check = "passed",
                "nort flags by word since the start (C3NORT r91): what the sums grew by while the card held each \
                 word, from 7 s after its first copy on; settling: the seconds before that, at each switch"
            );
        } else {
            tracing::warn!(
                values,
                check = "FAILED",
                "nort flags by word since the start (C3NORT r91): a self-check FAILED: the words' parts do not add \
                 up to what the sums grew by"
            );
        }
    }
    // r96, r97: the checks between sums of different lines.
    let (checks, passed) = cross_checks_text(&copy[..bytes], &copy[bytes..]);
    if passed {
        tracing::info!(checks, "replacement counters: checks across the lines (C3NORT r96, r97)");
    } else {
        tracing::warn!(checks, "replacement counters: checks across the lines (C3NORT r96, r97): a self-check FAILED");
    }
    let (early, late) = (copy.as_ptr(), copy[bytes..].as_ptr());
    for (hash, stage, c) in in_use {
        let binds = u64::from_str_radix(hash, 16)
            .ok()
            .and_then(|id| COUNTED_BINDS.lock().unwrap_or_else(|e| e.into_inner()).as_ref()?.get(&id).copied())
            .unwrap_or(0);
        let (sums, checks, passed) = sums_text(c, &sums(early, c), &sums(late, c));
        if passed {
            tracing::info!(
                hash = %hash,
                stage = *stage,
                byte = format_args!("{:#x}", c.byte),
                binds,
                sums = %sums,
                checks = %checks,
                "replacement counters since the start (C3NORT): the sums a replacement added, by name, and its \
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
                "replacement counters since the start (C3NORT): a self-check FAILED; the sums a replacement \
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
mod rooms_tests;

#[cfg(test)]
mod tests {
    use super::*;

    /// CS_ScreenProbes_TemporalResolve's six forms (with and without the reflective caustics, of three
    /// variants) and the probes' screen trace's two (with and without the sorting of its rays): what
    /// the set's files name for a view of the one or the other (C3HUNT).
    pub(super) const RESOLVES: [u64; 6] = [
        0x34fb_51b8_a031_2e82,
        0x2fc5_d11e_ce80_c884,
        0x2bed_88a0_3a2f_5558,
        0x5053_352a_c437_0ca1,
        0x3b4f_6eb5_edb7_9848,
        0xcf76_6305_7382_2d04,
    ];
    pub(super) const SCREEN_TRACES: [u64; 2] = [0xcb6a_dcc6_da26_13ff, 0xaff1_2364_7773_4c5c];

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
            rooted: Vec::new(),
        }
    }

    /// The play build's own set is found without `LARP_SHADER_REPLACE_NORT` (the user's play of
    /// 2026-12-10 had every trace program dropped for want of it).
    #[test]
    fn the_set_without_ray_tracing_is_looked_for_beside_the_build() {
        let places = nort_places(Path::new(r"E:\x\target\release\larp.exe"));
        assert_eq!(places[0], Path::new(r"E:\x\target\release\shader-replace-nort"));
        assert_eq!(places[1], Path::new(r"E:\x\target\shader-replace-nort"));
        assert_eq!(places.len(), 3);
    }

    /// C3NORT: a file of the set without ray tracing gets the interface of the walk's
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

    /// Input `t<240 + k>` from the compute programs `sources`, a 2D texture of one.
    fn input_from(k: u8, sources: &[u64], table: u32, byte: u32) -> Input {
        Input { k, sources: sources.to_vec(), stage: "compute", table, byte, texture3d: false, pair: false }
    }

    /// C3NORT: an `.inputs` file's lines, comments and blank lines.
    #[test]
    fn inputs_are_read_from_their_lines() {
        let text = "# the radiance cache and the depth\n t240 from e6d8226a6870f577 compute table 5 byte 0x40 # a UAV\n\n\
                    t242 from 3102e95d21de2555|2dc602192abf6288 compute table 5 byte 20\n";
        let read = inputs(text).expect("two inputs");
        assert_eq!(read.counts, None);
        assert_eq!(
            read.inputs,
            vec![
                input_from(0, &[0xe6d8_226a_6870_f577], 5, 0x40),
                input_from(2, &[0x3102_e95d_21de_2555, 0x2dc6_0219_2abf_6288], 5, 0x20),
            ]
        );
        assert_eq!(
            inputs_text(&read.inputs),
            "t240=e6d8226a6870f577.compute/table 5/byte 0x40 t242=3102e95d21de2555|2dc602192abf6288.compute/table 5/byte 0x20"
        );
        // The two past the openings, and the other of a pair.
        let read = inputs("t245 from cb6adcc6da2613ff compute table 5 byte 0xa0\nt246 from 34fb51b8a0312e82 compute table 5 byte 0x120 pair\n")
            .expect("two inputs");
        assert_eq!(read.inputs.iter().map(|i| (i.k, i.pair)).collect::<Vec<_>>(), [(5, false), (6, true)]);
        let mut h = host();
        with_inputs(&mut h, &read.inputs);
        assert!(h.root_srvs.contains(&245) && h.root_srvs.contains(&246) && !is_input_slot(SLOT_OPENINGS) && !is_input_slot(248));
    }

    /// C3NORT: which of a history's two textures a reader is handed that runs before the source
    /// in a frame, and the count of whether it was the one the source then reads.
    #[test]
    fn a_pair_s_other_texture_is_the_last_frame_s() {
        // C3HUNT: the resolve's second form takes over in frame 15 and holds the same two there.
        let (first, second) = (0x34fb_51b8_a031_2e82u64, 0x2fc5_d11e_ce80_c884u64);
        let plain = input_from(3, &[first, second], 5, 0x120);
        let pair = Input { k: 6, pair: true, ..plain.clone() };
        let mut places = Places::default();
        let bind = |places: &mut Places, source: u64, frame: u64, texture: u64| {
            places.bound((source, "compute", 5, 0x120), Some((texture as u32, 0)), Some(texture), frame)
        };
        assert!(places.read(&pair).is_none());
        for frame in 10..20u64 {
            let source = if frame < 15 { first } else { second };
            // The readers, before the source: it last read `frame - 1`'s, and reads `frame`'s now.
            if frame > 11 {
                let ((ran, last), (_, other)) = (places.read(&plain).expect("seen"), places.read(&pair).expect("seen"));
                assert_eq!(ran, if frame < 16 { first } else { second }, "frame {frame}");
                assert_eq!((last.texture, other.texture), (Some((frame - 1) % 2), Some(frame % 2)), "frame {frame}");
                let kept = places.kept.get_mut(&(ran, "compute", 5, 0x120)).expect("kept");
                (kept.paired, kept.given) = (true, [last.texture, other.texture]);
                let same = if frame == 15 { [None, None] } else { [Some(false), Some(true)] };
                assert_eq!(bind(&mut places, source, frame, frame % 2), same, "frame {frame}");
            } else {
                assert_eq!(bind(&mut places, source, frame, frame % 2), [None, None]);
            }
            // Bound twice in a frame (more than one dispatch): the same two.
            assert_eq!(bind(&mut places, source, frame, frame % 2), [None, None]);
        }
        // A place that keeps its texture: that one, for both; another of long ago is not taken.
        for frame in 20..40u64 {
            bind(&mut places, second, frame, 7);
        }
        assert_eq!(places.read(&pair).expect("seen").1.texture, Some(7));
        assert_eq!(places.read(&plain).expect("seen").1.texture, Some(7));
        // The first form again: what it was handed in frame 14 is not tested against what it reads now.
        assert_eq!(bind(&mut places, first, 40, 8), [None, None]);
        assert_eq!(places.read(&plain).map(|(ran, seen)| (ran, seen.texture)), Some((first, Some(8))));
        assert_eq!(places.read(&pair).map(|(ran, seen)| (ran, seen.texture)), Some((first, Some(7))));
    }

    /// C3HUNT: an input of several sources is given the one that ran, whichever the title runs at the
    /// picture's size, through changes of the size there and back; within one frame too. (The scene's
    /// depth, from the nine depth pyramids: only the 3x4 and the 2x2 were named, and the title ran the
    /// 3x3.)
    #[test]
    fn an_input_of_several_sources_is_given_the_one_that_ran() {
        let set = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("shaders").join("replace-nort");
        let text = std::fs::read_to_string(set.join("b48d48f8304e5bd3.compute.inputs")).expect("the file");
        let depth = inputs(&text).expect("it reads").inputs.into_iter().find(|i| i.k == 1).expect("t241");
        assert_eq!(depth.sources.len(), 9);
        let (three_by_four, three_by_three, four_by_three) = (0x57e2_2fc8_9b75_3d80u64, 0x2dc6_0219_2abf_6288u64, 0x422b_8982_321f_5205u64);
        let mut places = Places::default();
        let bind = |places: &mut Places, source: u64, frame: u64, texture: u64| {
            places.bound((source, "compute", 5, 0x20), Some((texture as u32, 1)), Some(texture), frame);
        };
        let given = |places: &Places| places.read(&depth).map(|(ran, seen)| (ran, seen.texture.expect("a texture"), seen.record));
        assert_eq!(given(&places), None, "before any ran");
        // Each size alone, twice a frame as the title runs it; the depth is remade with the size.
        let mut frame = 100;
        for (n, source) in [three_by_three, three_by_four, four_by_three, three_by_three, three_by_four].into_iter().enumerate() {
            let texture = 50 + n as u64;
            for _ in 0..3 {
                for _ in 0..2 {
                    bind(&mut places, source, frame, texture);
                    assert_eq!(given(&places), Some((source, texture, Some((texture as u32, 1)))), "size {n}, frame {frame}");
                }
                frame += 1;
            }
        }
        // A change within one frame: the later bind.
        bind(&mut places, three_by_four, frame, 60);
        bind(&mut places, four_by_three, frame, 61);
        assert_eq!(given(&places).map(|g| (g.0, g.1)), Some((four_by_three, 61)));
        // The one that ran last holds no view there: that is what is read, not an older one's.
        places.bound((three_by_three, "compute", 5, 0x20), None, None, frame);
        assert_eq!(places.read(&depth).map(|(ran, seen)| (ran, seen.record)), Some((three_by_three, None)));
        // Another place of a source, and a program not named: nothing to this input.
        places.bound((three_by_four, "compute", 5, 0x40), Some((9, 9)), Some(9), frame);
        places.bound((0x142d_d782_c6be_d4ac, "compute", 5, 0x20), Some((8, 8)), Some(8), frame);
        assert_eq!(places.read(&depth).map(|(ran, _)| ran), Some(three_by_three));
    }

    /// C3HUNT: every reader of the scene's depth names all nine depth pyramids at one register, and none
    /// is left at t242; what each reads of the resolve and the screen trace names their other forms.
    #[test]
    fn the_scene_s_depth_is_found_at_every_picture_size() {
        let set = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("shaders").join("replace-nort");
        // CS_InitDepthPyramid2x2, 2x3, 2x4, 3x2, 3x3, 3x4, 4x2, 4x3, 4x4.
        const PYRAMIDS: [u64; 9] = [
            0x3102_e95d_21de_2555,
            0xadce_5d70_0b5d_62ff,
            0x0600_53cd_2600_4855,
            0xcaf8_b94c_0aac_f773,
            0x2dc6_0219_2abf_6288,
            0x57e2_2fc8_9b75_3d80,
            0x4933_8bee_b3dd_ee9f,
            0x422b_8982_321f_5205,
            0x731d_3da2_c35a_9194,
        ];
        let mut readers = Vec::new();
        for file in std::fs::read_dir(&set).expect("the set").flatten() {
            let name = file.file_name().to_string_lossy().into_owned();
            let Some(hash) = name.strip_suffix(".compute.inputs") else { continue };
            let d = inputs(&in_a_dev_build(&std::fs::read_to_string(file.path()).expect("the file"))).expect("it reads");
            for i in &d.inputs {
                if i.sources.iter().any(|s| PYRAMIDS.contains(s)) {
                    assert_eq!((i.k, &i.sources[..], i.table, i.byte, i.pair), (1, &PYRAMIDS[..], 5, 0x20, false), "{hash}");
                    readers.push(hash.to_owned());
                }
                for forms in [&RESOLVES[..], &SCREEN_TRACES[..]] {
                    assert!(!i.sources.contains(&forms[0]) || i.sources == forms, "{hash} t{}", 240 + u32::from(i.k));
                }
            }
            let code = std::fs::read_to_string(set.join(format!("{hash}.compute.hlsl"))).expect("the file");
            assert!(!d.inputs.iter().any(|i| i.k == 2) && !code.contains("register(t242, space1)"), "{hash}: t242 is free");
        }
        readers.sort();
        assert_eq!(readers, ["06bb6e728c7c99bf", "36f04a4ed0ad1d9b", "aab1b3c7248ee5de", "b48d48f8304e5bd3"]);
        let include = std::fs::read_to_string(set.join("gi.hlsli")).expect("the include");
        assert!(include.contains("Texture2D<float4> gi_depth : register(t241, space1);") && !include.contains("t242"));
    }

    /// C3HUNT: an input that stays without a view is said once, after [`UNFED_MOST`] dispatches in a
    /// row: not one whose source comes late, nor one the switch turns off.
    #[test]
    fn an_input_without_a_source_is_said_once() {
        let mut never = Unfed::default();
        let said: Vec<u32> = (1..=5 * UNFED_MOST).filter(|_| never.found(InputGot::NoSource)).collect();
        assert_eq!(said, [UNFED_MOST]);
        // Late, then lost with its view ended (a size whose source is not named), then found again.
        let mut late = Unfed::default();
        assert!((1..UNFED_MOST).all(|_| !late.found(InputGot::NoSource)));
        assert!(!late.found(InputGot::Bound));
        assert!((1..UNFED_MOST).all(|_| !late.found(InputGot::Ended)));
        assert!(late.found(InputGot::NoSource), "ended or none: one row");
        assert!(!late.found(InputGot::Bound) && (0..2 * UNFED_MOST).all(|_| !late.found(InputGot::Ended)), "once a run");
        // The switch by windows: a row goes on over an off window, which alone is none.
        let mut switched = Unfed::default();
        assert!((0..2 * UNFED_MOST).all(|_| !switched.found(InputGot::Off)));
        assert!((1..UNFED_MOST).all(|_| !switched.found(InputGot::NoSource)));
        assert!(!switched.found(InputGot::Off) && switched.found(InputGot::NoSource));
    }

    #[test]
    fn cascade_gate_needs_a_fresh_zero_and_an_idle_producer() {
        let input = input_from(0, &[0x191e_caed_66ee_a3b1], 4, 0x360);
        let probe = "3592426e3e9142d8";
        for hash in [probe, "b58eb3ca6ee46427", "f607780aa8e502d0"] {
            assert!(idle_atlas(&input, hash, Some(10), 12, 12));
            assert!(idle_atlas(&input, hash, None, 12, 13));
        }
        for (producer, gate) in [(12, 12), (11, 12), (9, 10), (9, u64::MAX), (9, 13)] {
            assert!(!idle_atlas(&input, probe, Some(producer), gate, 12));
        }
        assert!(!idle_atlas(&input, "17829ac71aab4e8d", None, 12, 12));
        assert!(!idle_atlas(&input_from(0, &[1], 4, 0x360), probe, None, 12, 12));
        let mut row = Unfed::default();
        assert!((1..UNFED_MOST).all(|_| !row.found(InputGot::Ended)));
        assert!(!row.found(InputGot::CascadesOff));
        assert!((1..UNFED_MOST).all(|_| !row.found(InputGot::Ended)));
        assert!(row.found(InputGot::Ended));
    }

    /// C3NORT: the switch on single registers (`LARP_REPLACE_INPUTS_REGISTERS`).
    #[test]
    fn the_inputs_switch_reads_its_registers() {
        assert_eq!(inputs_registers_parse(None), (None, vec![]));
        assert_eq!(inputs_registers_parse(Some(" ")), (None, vec![]));
        assert_eq!(inputs_registers_parse(Some("t245,t246")), (Some(vec![5, 6]), vec![]));
        assert_eq!(
            inputs_registers_parse(Some("t243, t244,245,t999,")),
            (Some(vec![3]), vec!["t244".to_owned(), "245".to_owned(), "t999".to_owned()])
        );
    }

    /// C3NORT: sums at more than one place, each line with the checks on its own names.
    #[test]
    fn more_counts_lie_apart() {
        let text = "counts byte 0x40 u64 a b\nmore byte 0x100 u64 c d\nmore byte 0x10 u64 e\ncheck a <= b\ncheck d <= c\n";
        let c = inputs(text).expect("it reads").counts.expect("counts");
        assert_eq!(c.blocks().map(|b| (b.byte, b.names.join(" "), b.checks.len())).collect::<Vec<_>>(), [
            (0x40, "a b".to_owned(), 1),
            (0x100, "c d".to_owned(), 1),
            (0x10, "e".to_owned(), 0)
        ]);
        assert_eq!(check_text(&c.more[0], &c.more[0].checks[0]), "d <= c");
        for (text, says) in [
            ("more byte 0 u64 a", "more counters before the counts line"),
            ("counts byte 0 u64 a b\nmore byte 8 u64 c", "lie over another"),
            ("counts byte 0 u64 a b\nmore byte 0x10 u64 a", "counter a named twice"),
            ("counts byte 0 u64 a b\nmore byte 0x10 u64 c\ncheck c <= a", "a is not a counter"),
        ] {
            let why = inputs(text).expect_err(text);
            assert!(why.contains(says), "{text:?}: {why:?} does not say {says:?}");
        }
    }

    /// C3NORT: what an `.inputs` file is refused for, each with why.
    #[test]
    fn inputs_are_refused_with_why() {
        const GOOD: &str = "t240 from e6d8226a6870f577 compute table 5 byte 0x40";
        let twice = format!("{GOOD}\n{GOOD}");
        for (text, says) in [
            ("u240 from e6d8226a6870f577 compute table 5 byte 0x40", "is not t<number>"),
            ("t24x from e6d8226a6870f577 compute table 5 byte 0x40", "is not t<number>"),
            ("t244 from e6d8226a6870f577 compute table 5 byte 0x40", "the inputs are t240..t243"),
            ("t241 from 57e22fc89b753d80| compute table 5 byte 0x20", "is not 16 lower-case hex digits"),
            ("t241 from 57e22fc89b753d80|2dc6 compute table 5 byte 0x20", "source 2dc6 is not 16 lower-case hex digits"),
            ("t241 from 57e22fc89b753d80|2dc602192abf6288|57e22fc89b753d80 compute table 5 byte 0x20", "57e22fc89b753d80 named twice"),
            ("t241 from 57e22fc89b753d80 | 2dc602192abf6288 compute table 5 byte 0x20", "not of that form"),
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
            ("openings\nopenings\n", "line 2: an `openings` line is that word alone, once"),
            ("openings t244\n", "line 1: an `openings` line is that word alone, once"),
        ] {
            let why = inputs(text).expect_err(text);
            assert!(why.contains(says), "{text:?}: {why:?} does not say {says:?}");
        }
    }

    /// C3NORT: a `counts` line and its checks, with or without inputs; the counters bind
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

    /// C3NORT round 3: the miss passes' own `.inputs` files read: the march's ten counters
    /// first (the entry counters last of them), then the indoor ones (`docs/topics/ray-tracing-off.md`
    /// "Indoors"), their blocks apart, and their checks. Each takes the bounce light at t243, but 06bb the title's
    /// picture of its instances there (refl72: b48d's table 4 +0xbe0).
    #[test]
    fn the_miss_passes_count_their_sums_apart() {
        let set = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("shaders").join("replace-nort");
        let (history, instances) = (&RESOLVES[..], [0xb48d_48f8_304e_5bd3]);
        let read = |hash: &str| {
            let text = std::fs::read_to_string(set.join(format!("{hash}.compute.inputs"))).expect("the file");
            let d = inputs(&in_a_dev_build(&text)).expect("it reads");
            let bounce = d.inputs.iter().find(|i| i.k == 3).expect("t243");
            let at = if hash == "06bb6e728c7c99bf" { (&instances[..], 4, 0xbe0) } else { (history, 5, 0x120) };
            assert_eq!((&bounce.sources[..], bounce.table, bounce.byte), at, "{hash}");
            // The miss passes: the same history as it stood after the last frame, its length, and that frame's depth.
            let last: Vec<_> = d.inputs.iter().filter(|i| i.k > 3).map(|i| (i.k, &i.sources[..], i.table, i.byte, i.pair)).collect();
            let want = [(5, &SCREEN_TRACES[..], 5, 0xa0, false), (6, history, 5, 0x120, true), (7, history, 5, 0x80, true)];
            assert_eq!(last, if hash == "36f04a4ed0ad1d9b" { &[][..] } else { &want[..] }, "{hash}");
            d.counts.expect("counts")
        };
        let (b48d, o6bb) = (read("b48d48f8304e5bd3"), read("06bb6e728c7c99bf"));
        let gate = b48d.more.last().expect("cascade gate");
        assert_eq!(gate.bytes(), SUMS_AT + 0x100..SUMS_AT + 0x140);
        assert_eq!(gate.checks.len(), 4);
        // b48d counts no hit refused off the screen and no ray not marched: their places are its day rays' (ghost59).
        for (c, march) in [
            (&b48d, "hits + refused_facing <= marched"),
            (&o6bb, "hits + refused_facing + refused_off <= marched"),
        ] {
            assert_eq!(&c.names[8..10], ["threads", "threads_with_ray"]);
            let texts: Vec<String> = c.checks.iter().map(|k| check_text(c, k)).collect();
            assert_eq!(texts[..2], [march, "threads_with_ray <= threads"]);
        }
        assert_eq!((b48d.names.len(), b48d.checks.len()), (32, 16));
        let at = |name: &str| 8 * b48d.names.iter().position(|n| n == name).expect(name);
        // As its code adds them: the missed rays of no room's pixels that go into a room, the room's hits on a face its
        // pixel lies behind (room72, `gi_a[6]`, after `room` and `room_hits`), and the mean's steps (gi.hlsli
        // `gi_room_put`, GI_ROOM_STEPS_AT).
        assert_eq!(
            ["outside", "goes_in", "room_behind", "goes_in_luma_x1024", "room_steps"].map(at),
            [0x70, 0xa0, 0x80, 0x90, 0xd0]
        );
        assert_eq!(["room", "room_hits"].map(at), [0x50, 0x58]);
        assert_eq!(check_text(&b48d, &b48d.checks[15]), "room_hits + room_behind <= room");
        // r87: fill80's removals (bits 7 and 8) are retired; their words, where room_special (`gi_a[5]`) and
        // goes_in_portal were, are bit 11's day gate's day_gated (the rays it would take off the day that keep it) and
        // r87's day_shared (bit 12), which r88 removed: its word is roomcells.hlsli's dome_rail_x1024 (r90,
        // RC_DOME_RAIL_AT; r88's dome_held_x1024), not among b48d's wave sums; r88: day_moved's word is fill_room_luma_x1024 (`gi_b[4]`).
        assert_eq!(["day_gated", "dome_rail_x1024", "fill_room_luma_x1024"].map(at), [0x78, 0xc0, 0xb0]);
        assert!(!b48d.names.iter().any(|n| ["room_special", "goes_in_portal", "room_unfilled", "day_unmoved", "day_shared", "day_moved"].contains(&n.as_str())));
        let code = std::fs::read_to_string(set.join("b48d48f8304e5bd3.compute.hlsl")).expect("the file");
        assert!(code.contains("gi_a[5] = nort_day_gated ? 1ull : 0ull;"));
        assert!(code.contains("gi_b[4] = gi_fix(gi_filled && rc_typical, gi_out);"));
        // r95: words 21 and 23 (outside_luma_x1024, room_hit_luma_x1024 before) are bit 12's thin rays and their light.
        assert_eq!(["thin_rays", "thin_luma_x1024"].map(at), [0xa8, 0xb8]);
        assert!(code.contains("gi_b[3] = nort_thin ? 1ull : 0ull;") && code.contains("gi_b[5] = gi_fix(nort_thin, gi_out);"));
        assert!(!b48d.names.iter().any(|n| ["outside_luma_x1024", "room_hit_luma_x1024", "day_edge"].contains(&n.as_str())));
        assert!(code.contains("gi_count_at(GI_COUNTS_AT + 144u, gi_b, 6u);") && code.contains("gi_count_at(GI_COUNTS_AT + 200u, gi_c, 1u);"));
        assert!(!code.contains("rc.still") && !code.contains("NORT_FLAG_STILLDOME"), "r90: the dome's one rule, no bit");
        let rc = std::fs::read_to_string(set.join("roomcells.hlsli")).expect("roomcells.hlsli");
        assert!(rc.contains("#define RC_DOME_RAIL_AT 0xc0u "), "dome_rail_x1024 is b48d's word 24");
        assert!(rc.contains("rc_dome_step(f.cut, dome)") && !rc.contains("still_dome") && !rc.contains("f.still"));
        assert!(!["NOFILLB48D", "NOBEYONDB48D", "gi_unfilled", "nort_unmoved"].iter().any(|n| code.contains(n)));
        assert_eq!(check_text(&b48d, &b48d.checks[2]), "room_hits + room_sky + room_filled + day_rays <= room");
        // r95: the day rays with the picture's light (place 3; day_edge, those of a cone's share, until then), and how far
        // the kept light of the title's lay from their own (`gi_count_kept`: in the march's places 3 and 7, and
        // GI_ROOM_STEPS_AT + 40); r86: place 7 (day_kept, measured equal to day_rays) is
        // day_switched, the rays switch bit 11 (nodayb48d) took off the day where the day gate passes (r87).
        assert_eq!(["day_own", "day_switched", "day_kept_off_x1024"].map(at), [0x18, 0x38, 0xf8]);
        assert!(!b48d.names.iter().any(|n| n == "day_kept"));
        assert!(code.contains("bool nort_day_asked = nort_out && rc_inside && nort_flag(NORT_FLAG_NODAYB48D);"));
        assert!(code.contains("nort_day_off = nort_day_asked && nort_day_gate;"));
        assert!(code.contains("nort_day_gated = nort_day_asked && !nort_day_gate;"));
        assert!(code.contains("nort_out = nort_out && !nort_day_off;"));
        // The gate (roomcells.hlsli): group 0's first lane latches b957's L0, every wave reads it, with bit 11 only.
        assert!(code.contains("nort_daygate_latch(rc_cam);") && code.contains("nort_day_gate = nort_daygate(rc_cam, nort_day_none);"));
        // r95: bit 12 with the gate (so with bit 11), the camera's room alone, and bit 10 where it has no light of its own.
        assert!(code.contains("rc_seenday(rc, nort_flag(NORT_FLAG_SEENDAY), rc_inside, rc_cam, nort_day_gate, nort_day_none, nort_flag(NORT_FLAG_PLACEDGATE));"));
        assert_eq!(code.matches("NORT_FLAG_SEENDAY").count(), 1);
        assert!(code.contains("gi_share = (gi_seen == 0u) ? nort_open_get(nort_day.place, nort_day.tag) : ((gi_seen == 2u) ? 1.0f : 0.0f);"));
        assert!(!code.contains("gi_share_kept") && !code.contains("SHAREB48D"), "r88: bit 12 (shareb48d) is removed");
        assert!(code.contains("gi_count_kept(gi_dr.own, gi_dr.kept && !gi_dr.own, nort_day_off, gi_title, gi_daylight);"));
        assert_eq!(code.matches("nort_flag(NORT_FLAG_NODAYB48D)").count(), 2);
        assert!(!b48d.names.iter().any(|n| ["refused_off", "not_marched", "room_step_rays"].contains(&n.as_str())));
        // The day rays (`gi_count_day`, in three of the march's places), and the rays beyond an opening.
        assert_eq!(
            ["day_seen", "day_rays", "day_luma_x1024", "day_seen_open", "room_through"].map(at),
            [0x20, 0x28, 0x30, 0xc8, 0xe0]
        );
        // The light of those whose probes beyond gave nothing, those looked up beyond their opening and those of them
        // whose second try looked at the pixel (`gi_b` 1 and 4, `gi_count_four` 0); no ray is kept on another lookup
        // to compare (ghost51).
        assert_eq!(["day_back_luma_x1024", "day_moved_back"].map(at), [0x98, 0xd8]);
        let texts: Vec<String> = b48d.checks.iter().map(|k| check_text(&b48d, k)).collect();
        assert_eq!(texts[5..7], ["day_moved_back <= day_rays", "day_back_luma_x1024 <= day_luma_x1024"]);
        assert_eq!(texts[7..11], [
            "day_own <= day_moved_back",
            "thin_rays <= threads_with_ray",
            "day_switched + day_gated <= room",
            "fill_room_luma_x1024 <= fill_luma_x1024",
        ]);
        assert!(!texts.iter().any(|t| t.contains("day_kept")), "{texts:?}");
        assert!(!b48d.names.iter().any(|n| n.contains("_ref")), "{:?}", b48d.names);
        assert_eq!((o6bb.names.len(), o6bb.checks.len()), (22, 12));
        assert_eq!((b48d.bytes(), o6bb.bytes()), (0..0x100, 0x100..0x1b0));
        // refl77: 06bb's word 7 (0x138, roommap.hlsli ROOMMAP_FLIPS_AT) is b48d's room map flips, not its unmarched rays.
        assert_eq!(o6bb.names[7], "map_flips");
        // A room's surface (its instance's places, else its tile) is closed in wherever the camera is (floor71, refl72):
        // r94: bit 8's panes the room closes in (pane_closed, where water76's over_out was until then); apart, the
        // misses of a pixel just uncovered that take some of the title's sky (the streaks behind him) and bit 0's rays
        // beyond an opening.
        assert_eq!(
            o6bb.names[18..].join(" "),
            "room_closed pane_closed uncovered_sky open_beyond"
        );
        // fx78: bit 0's closed-in rays, those beyond an opening and those whose ray leaves through one, all of the misses.
        assert_eq!(check_text(&o6bb, &o6bb.checks[5]), "room_closed_flag + open_beyond + ray_out <= misses");
        // r94: bit 8's panes are of both the rays over the depth buffer and those the room closes in; of them those with
        // the cells' mean.
        assert_eq!(check_text(&o6bb, &o6bb.checks[6]), "pane_closed <= over");
        assert_eq!(check_text(&o6bb, &o6bb.checks[7]), "pane_closed <= room_closed_flag");
        assert_eq!(check_text(&o6bb, &o6bb.checks[8]), "pane_cells <= pane_closed");
        assert_eq!(check_text(&o6bb, &o6bb.checks[9]), "uncovered_sky <= misses");
        // Round 78: bit 0's rays out through an opening, r91: bit 3's too level for the sky (was bit 1's
        // pane_edge_refused), the water's
        // (refl72: over the depth buffer's surface) and r94's pane_cells.
        assert_eq!(o6bb.names[14..18].join(" "), "ray_out ray_low over pane_cells");
        assert!(!o6bb.names.iter().any(|n| ["him_kept", "closed_luma_x1024", "room_luma_x1024"].contains(&n.as_str())));
        assert_eq!(check_text(&o6bb, &o6bb.checks[10]), "over <= threads_with_ray");
        assert_eq!(check_text(&o6bb, &o6bb.checks[11]), "ray_low + ray_out + open_beyond <= misses");
        let code = std::fs::read_to_string(set.join("06bb6e728c7c99bf.compute.hlsl")).expect("the file");
        // room73-check: the rays the room closes in (its tile's, not left open: no window's pane or water seen from outside).
        assert_eq!(code.matches("bool gi_room_in = gi_tile && (gi_open < 1.0f);").count(), 1);
        // Round 78: words 14 to 16 (ray_out, ray_low, over); no luma sum.
        assert_eq!(code.matches("gi_count_at(GI_COUNTS_AT + 112u, gi_t, 3u);").count(), 1);
        assert!(code.contains("gi_t[0] = gi_ray_out ? 1ull : 0ull;") && code.contains("gi_t[1] = gi_ray_low ? 1ull : 0ull;"));
        // r91, bit 3: a ray out of an opening takes its share of the sky and the rest of the room's light; with the bit off
        // the share is 1 and the title's miss light stays as it was.
        for s in [
            "float gi_sky_share = nort_flag(NORT_FLAG_SKYSHARE06BB) ? nort_sky_share(float3(_787, _790, _785)) : 1.0f;",
            "bool gi_ray_out = gi_leaves && !gi_shut && (gi_sky_share > 0.0f);",
            "bool gi_ray_low = gi_leaves && !gi_shut && !gi_ray_out;",
            // r97, bit 5: asked only of a ray that leaves and with the bit; nothing of it in the light or the count without.
            "NortLook gi_look = (NortLook)0;\n            if (gi_leaves && nort_flag(NORT_FLAG_DOORSEES06BB))\n",
            "gi_look = nort_look(gi_ctx, gi_cam_room, float3(_792, _797, _800), float3(_787, _790, _785));",
            "bool gi_shut = gi_look.sees == 1u;",
            "float3 gi_shut_light = (-1.0f).xxx;\n            if (gi_shut && gi_look.now)\n",
            "gi_shut_light = rc_day_seen(gi_ctx, gi_look.p);",
            ": gi_shut_lit ? float4(_12809 ? float3(0.0f, 0.0f, 0.0f) : (gi_shut_light * _12806), 0.0f)\n                : (gi_room_closed ? ",
            "gi_s[0] = gi_shut ? 1ull : 0ull;",
            ": ((gi_ray_out && (gi_sky_share < 1.0f)) ? float4(lerp(gi_room_light, gi_title.xyz, gi_sky_share), 0.0f)",
        ] {
            assert_eq!(code.matches(s).count(), 1, "{s}");
        }
        assert!(!code.contains("gi_fix(gi_room_in") && !code.contains("gi_fix(gi_closed") && !code.contains("GI_COUNTS_AT + 120u"));
        assert_eq!(code.matches("gi_count_four(144u, gi_rc ? 1ull : 0ull, gi_pane_closed ? 1ull : 0ull, gi_uncovered_sky ? 1ull : 0ull,").count(), 1);
        // r94: each side of a check before what it bounds: over and room_closed_flag, pane_closed, pane_cells and
        // pane_kept (r96); ray_shut (r97) after room_closed_flag.
        let places = [
            "gi_count_at(GI_COUNTS_AT + 112u, gi_t, 3u);",
            "gi_count_at(0x128u, gi_l, 1u);",
            "gi_count_at(0x1d8u, gi_s, 1u);",
            "gi_count_four(144u, gi_rc",
            "gi_l[0] = (gi_pane_closed && gi_pane_cells) ? 1ull : 0ull;",
            "gi_count_at(0x188u, gi_l, 1u);",
            "gi_l[0] = (gi_pane_closed && gi_pane_kept) ? 1ull : 0ull;",
            "gi_count_at(0x600u, gi_l, 1u);",
        ]
        .map(|s| {
            assert_eq!(code.matches(s).count(), 1, "{s}");
            code.find(s).expect("it is there")
        });
        assert!(places.is_sorted(), "06bb's counts in the checks' order: {places:?}");
        // r94, bit 8: a pane's closed ray takes the cells' mean (the view's where the room has none); r96: a lying one keeps
        // the light beside it where that is known, else GI_WALL of that mean. The three kinds leave nothing else.
        for s in [
            "bool gi_pane_in = nort_flag(NORT_FLAG_PANEROOM) && gi_over && gi_by_room;",
            "gi_pane_cells = (gi_cam_room != 0u) && rc_mean(gi_cam_room, gi_cells);",
            "bool gi_pane_lies = gi_pane_in && gi_faces_up(float3(_792, _797, _800), float3(_787, _790, _785));",
            "bool gi_pane_kept = gi_pane_lies && gi_known;",
            "if (gi_pane_in && !gi_pane_kept)\n",
            "gi_cells *= gi_pane_lies ? GI_WALL : 1.0f;",
            "gi_room_light = gi_pane_cells ? (_12809 ? float3(0.0f, 0.0f, 0.0f) : (gi_cells * _12806)) : gi_mean;",
            "bool gi_pane_closed = gi_pane_in && gi_room_closed;",
            "float3 gi_room_light = gi_known ? (GI_WALL * gi_last) : gi_mean;",
        ] {
            assert_eq!(code.matches(s).count(), 1, "{s}");
        }
        assert_eq!(
            code.matches("bool gi_over_out = gi_over && gi_cam && gi_px_room && gi_faces_up(float3(_792, _797, _800), float3(_787, _790, _785)) && gi_beyond_room(gi_ctx, float3(_792, _797, _800));").count(),
            1
        );
        assert_eq!(code.matches("gi_px_room = gi_px_room && !gi_over_out;").count(), 1);
        assert_eq!(code.matches("gi_t[2] = gi_over ? 1ull : 0ull;").count(), 1);
        // The water (over the depth buffer: its last depth is the bed's, so "another" surface, and open) is no uncovered pixel.
        assert_eq!(code.matches("bool gi_uncovered_sky = (gi_own >= 2u) && !gi_over && !gi_hit.hit &&").count(), 1);
        // The last frame's light (gi.hlsli `gi_count_at`): b48d's and 06bb's, where their code adds them.
        assert_eq!(o6bb.more.iter().map(|c| (c.bytes(), c.checks.len())).collect::<Vec<_>>(), [(0x1d8..0x1e0, 0), (0x2d0..0x300, 3), (0xdd0..0xdf8, 2)]);
        assert_eq!(o6bb.more[0].names, ["ray_shut"], "r97, bit 5");
        assert_eq!(
            o6bb.more[1].names.join(" "),
            "probe_hits_tested probe_hits_old probe_bounce_tested probe_bounce_old probe_bounce_beside roomed"
        );
        assert_eq!(
            o6bb.more[2].names.join(" "),
            "room_rays trail_unseeded resolve_young resolve_seeded resolve_seed_off_x1024"
        );
        // room73: 06bb's rays the room closes in; the word after it (room73's glass_in until trail79) is 34fb's
        // trail_unseeded (LARP_NORT_FLAGS bit 6), which 06bb leaves alone.
        assert!(code.contains("gi_l[0] = gi_room_in ? 1ull : 0ull;") && !code.contains("gi_l[1] = gi_glass_in ? 1ull : 0ull;"));
        assert_eq!(check_text(&o6bb.more[2], &o6bb.more[2].checks[0]), "trail_unseeded <= resolve_young");
        assert_eq!(check_text(&o6bb.more[2], &o6bb.more[2].checks[1]), "resolve_seeded <= resolve_young");
        // (34fb adds its young and seeded pixels at 0xde0-0xdf7, where b48d's young count was: ghost57.)
        for (hash, adds) in [
            ("b48d48f8304e5bd3", "gi_count_at(0x2d0u, gi_l, 5u);"),
            ("34fb51b8a0312e82", "gi_counts.InterlockedAdd64(0xde0u, uint64_t(c.x), o);"),
            ("06bb6e728c7c99bf", "gi_count_at(0x2f8u, gi_l, 1u);"),
            ("06bb6e728c7c99bf", "gi_count_at(0xdd0u, gi_l, 1u);"),
            ("34fb51b8a0312e82", "gi_counts.InterlockedAdd64(0xdd8u, uint64_t(s.z), o);"),
        ] {
            let code = std::fs::read_to_string(set.join(format!("{hash}.compute.hlsl"))).expect("the file");
            assert_eq!(code.matches(adds).count(), 1, "{hash}");
        }
        let code = std::fs::read_to_string(set.join("b48d48f8304e5bd3.compute.hlsl")).expect("the file");
        // r96, bits 4 and 15 (fills_capped after fills_cell) and r97, bit 7: the openings' light goes into the cells of the
        // camera's room alone, where the day gate lets the day in: 0 by night and with the bit off.
        for pin in [
            "rc.flatfill = nort_flag(NORT_FLAG_FLATFILL);",
            "rc.lampcap = nort_flag(NORT_FLAG_LAMPCAP);",
            "if (rc.daycells && nort_day_gate && rc_inside && (_875 == rc_cam))\n",
            "rc_win = RC_WINDOW * rc.sky * rc_window(_875, float3(_460, _464, _448), rc_n);",
            "rc_w[0] = gi_fix(rc_win > 0.0f, rc_win.xxx);",
            "gi_count_at(0x598u, rc_w, 1u);",
        ] {
            assert_eq!(code.matches(pin).count(), 1, "b48d: {pin}");
        }
        let at = |text: &str| code.find(text).unwrap_or_else(|| panic!("{text}"));
        assert!(at("rc_count(rc_s, uint4(") < at("gi_l[0] = (rc_fills && rc_capped) ? 1ull : 0ull;\n                            gi_count_at(0x5a0u, gi_l, 1u);"));
        assert!(at("nort_daygate_latch(rc_cam);") < at("rc_settle(rc, ") && at("rc_settle(rc, ") < at("rc_take(rc, "));
        assert!(!code.contains("gi_count_at(0xde0u"), "b48d's young count is retired (34fb's young and seeded pixels are there)");
        // The see-through things' trace: its sums lie past the sky's luma 06bb leaves at 0x1f0 (gi.hlsli).
        let o36f0 = read("36f04a4ed0ad1d9b");
        assert_eq!(o36f0.bytes(), 0x200..0x2a0);
        // room73: judged_in (the camera in a room, or outside with the cell beyond the facade) where camera_in was.
        assert_eq!(o36f0.names[16..].join(" "), "judged_in near room_tile outside_kept");
        // Near the camera ("Indoors"): the near cells, those given their own light and their tint scale, where the
        // indoor share, the camera's known word and the bounce light were; a check's right side is added first.
        assert_eq!((o36f0.names[7].as_str(), o36f0.names[14].as_str()), ("near_t_x1024", "near_own"));
        let texts: Vec<String> = o36f0.checks.iter().map(|k| check_text(&o36f0, k)).collect();
        assert!(texts.iter().any(|t| t == "near <= missed") && texts.iter().any(|t| t == "near_own <= near"), "{texts:?}");
        let code = std::fs::read_to_string(set.join("36f04a4ed0ad1d9b.compute.hlsl")).expect("the file");
        for pin in [
            "(_484 < NORT_NEAR_ROOM) && (gi_d > 0.0f);",
            "nort_near_tint(gi_near, gi_cell, gi_beside, gi_sky);",
            "bool gi_inside = (gi_cam && (gi_tile || gi_near)) || gi_beyond;",
            "room_beyond_facade(float2(_462, _457), _484, ROOM_FACADE_CELL, ROOM_FACADE_CELL_SHARE);",
            "&& !(gi_d == 0.0f) && !gi_near_own;",
            "gi_a[7] = gi_near_own ? uint64_t(gi_t * 1024.0f) : 0ull;",
            "gi_count_four(128u, gi_judged_in ? 1ull : 0ull, gi_near ? 1ull : 0ull,",
            "gi_count_four(96u, gi_inside ? 1ull : 0ull, gi_removed ? 1ull : 0ull, gi_near_own ? 1ull : 0ull,",
        ] {
            assert_eq!(code.matches(pin).count(), 1, "36f0: {pin}");
        }
        let code = std::fs::read_to_string(set.join("aab1b3c7248ee5de.compute.hlsl")).expect("the file");
        assert_eq!(code.matches("(_441 > 0.0f) && (_441 < NORT_NEAR_ROOM)").count(), 1, "aab1's near cells");
    }

    /// C3NORT (`docs/topics/ray-tracing-off.md` "The dark shade"): the restored miss passes
    /// read their tables as the translation does, and the `views` line is read once, in one form.
    #[test]
    fn the_miss_passes_read_their_views_as_the_translation() {
        let set = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("shaders").join("replace-nort");
        for hash in ["b48d48f8304e5bd3", "06bb6e728c7c99bf", "aab1b3c7248ee5de", "b0095eb50222e808"] {
            let text = std::fs::read_to_string(set.join(format!("{hash}.compute.inputs"))).expect("the file");
            assert!(inputs(&text).expect("it reads").as_translation, "{hash}");
        }
        assert!(!inputs("counts byte 0 u64 a\n").expect("counts alone").as_translation);
        assert!(inputs("views as the translation # its slots\n").expect("the line alone").as_translation);
        for bad in ["views\n", "views as translation\n", "views as the translation\nviews as the translation\n"] {
            assert!(inputs(bad).is_err(), "{bad}");
        }
    }

    /// C3NORT fx78: `LARP_NORT_FLAGS`, the word of each window, the bits' names, and the word's place as
    /// `flags.hlsli` reads it (its `NORT_FLAGS_AT` and its bits' names and numbers are this file's).
    #[test]
    fn the_nort_flags_switch_by_window_parity() {
        // C3HUNT: bits 10 and 12 use the original daylight pair.
        assert_eq!(NORT_FLAGS_DEFAULT, 0xffa9);
        assert_eq!(
            flags_names(NORT_FLAGS_DEFAULT),
            "room06bb+skyshare06bb+doorsees06bb+daycells+paneroom+roomb58e+placedgate+nodayb48d+seenday+roomprimary+closedprimary+lampcap"
        );
        assert_eq!(flags_mode_parse(None), Ok(FlagsMode::Fixed(0xffa9)));
        assert_eq!(flags_mode_parse(Some("")), Ok(FlagsMode::Fixed(0xffa9)));
        assert_eq!(flags_mode_parse(Some("  ")), Ok(FlagsMode::Fixed(0xffa9)));
        assert_eq!(flags_mode_parse(Some("0xeba9")), Ok(FlagsMode::Fixed(0xeba9)));
        assert_eq!(flags_mode_parse(Some("0")), Ok(FlagsMode::Fixed(0)));
        assert_eq!(flags_mode_parse(Some("0x0")), Ok(FlagsMode::Fixed(0)));
        assert_eq!(flags_mode_parse(Some("cycle:20:0x6a01,0x6e01,0x7a01,0x2a01,0x0")).map(|m| flags_window(m, Some(80_000)).0), Ok(0));
        assert_eq!(flags_mode_parse(Some("0x37")), Ok(FlagsMode::Fixed(0x37)));
        assert_eq!(flags_mode_parse(Some(" 0X10 ")), Ok(FlagsMode::Fixed(0x10)));
        assert_eq!(flags_mode_parse(Some("55")), Ok(FlagsMode::Fixed(55)));
        assert_eq!(flags_mode_parse(Some("0x7e77")), Ok(FlagsMode::Fixed(0x7e77)));
        assert_eq!(flags_mode_parse(Some("alternate:4:0x37")), Ok(FlagsMode::Alternate(4_000, 0x37)));
        assert_eq!(flags_mode_parse(Some(" alternate:2.5:5 ")), Ok(FlagsMode::Alternate(2_500, 5)));
        // Bit 3 (round 78's him_b48d, refused until r90) is r91's skyshare06bb.
        assert_eq!(flags_mode_parse(Some("0x6a09")), Ok(FlagsMode::Fixed(0x6a09)));
        assert!(flags_mode_parse(Some("cycle:15:0x6a01,0x7a01,0x6e01,0x6a09,0x0")).is_ok());
        assert!(flags_mode_parse(Some("cycle:20:0x6a09,0x7e09,0x6e09,0x4e09")).is_ok());
        // Bits 7 and 8 (retired in r87) are r94's daycells and paneroom, 15 r96's lampcap.
        for (good, mask) in [("0x80", 0x80), ("0x100", 0x100), ("0x8000", 0x8000), ("0xffff", 0xffff), ("0x6e81", 0x6e81), ("0xeb01", 0xeb01), ("0x6aa9", 0x6aa9)] {
            assert_eq!(flags_mode_parse(Some(good)), Ok(FlagsMode::Fixed(mask)));
        }
        for good in ["cycle:20:0x6a01,0x6e01,0x6e81", "cycle:16:0x6a01,0x6b01,0xeb01", "alternate:4:0x180", "cycle:20:0x6a09,0x6b09,0x6b19,0xeb09"] {
            assert!(flags_mode_parse(Some(good)).is_ok(), "{good}");
        }
        // Bit 16 remains refused in every form.
        for bad in [
            "x", "0x", "-1", "0x10000", "65536", "alternate:", "alternate:4", "alternate:4:", "alternate:0:1",
            "alternate:0.5:1", "alternate:x:1", "alternate:4:0xg", "alternate:4:0x10000", "0x1ffff",
            "alternate:4:0x10088", "cycle:4:0x10088", "cycle:4:0,0x1013f", "cycle:20:0x6a01,0x1ea01",
        ] {
            assert!(flags_mode_parse(Some(bad)).is_err(), "{bad}");
        }
        let alt = FlagsMode::Alternate(4_000, 0x21);
        assert_eq!(flags_window(alt, None), (0, None), "0 before the world");
        assert_eq!(flags_window(alt, Some(0)), (0, Some(0)), "even windows 0");
        assert_eq!(flags_window(alt, Some(3_999)), (0, Some(0)));
        assert_eq!(flags_window(alt, Some(4_000)), (0x21, Some(1)), "odd windows the mask");
        assert_eq!(flags_window(alt, Some(8_000)), (0, Some(2)));
        assert_eq!(flags_window(alt, Some(12_345)), (0x21, Some(3)));
        assert_eq!(flags_window(FlagsMode::Fixed(6), Some(4_000)), (6, None));
        assert_eq!(flags_window(FlagsMode::Fixed(6), None), (6, None));
        assert_eq!(flags_names(0), "none");
        assert_eq!(flags_names(0x21), "room06bb+doorsees06bb");
        assert_eq!(flags_names(0x37), "room06bb+pane06bb+seed34fb+flatfill+doorsees06bb");
        assert_eq!(flags_names(0x8), "skyshare06bb");
        assert_eq!(flags_names(0x6a09), "room06bb+skyshare06bb+roomb58e+nodayb48d+roomprimary+closedprimary");
        assert_eq!(flags_names(0x8040), "trail34fb+lampcap");
        assert_eq!(flags_names(0x180), "daycells+paneroom");
        assert_eq!(flags_names(0xeb01), "room06bb+paneroom+roomb58e+nodayb48d+roomprimary+closedprimary+lampcap");
        assert_eq!(flags_names(0x400), "placedgate");
        assert_eq!(flags_names(0x3e00), "roomb58e+placedgate+nodayb48d+seenday+roomprimary");
        assert_eq!(flags_names(0x2a00), "roomb58e+nodayb48d+roomprimary");
        assert_eq!(flags_names(0x1a00), "roomb58e+nodayb48d+seenday");
        assert_eq!(flags_names(0x10000), "bit16");
        // r88: r86's bits 10 (roomlightb58e) and 12 (shareb48d) are removed, their numbers taken by r88's fixes.
        assert!(!FLAG_NAMES.iter().any(|n| ["roomlightb58e", "shareb48d"].contains(n)), "r88's removals");
        assert_eq!(flags_names(0x7e01), "room06bb+roomb58e+placedgate+nodayb48d+seenday+roomprimary+closedprimary");
        // r90: r88's bit 12 (ownopening) removed; bit 15 retired. r95: r90's oldprobe, the pin run's, is out, bit 12 seenday's.
        assert!(!FLAG_NAMES.iter().any(|n| ["ownopening", "stilldome", "oldprobe"].contains(n)), "r90's and r95's removals");
        // r96, r97: fx78's bits 4 and 5 and r94's 15 are out, their numbers taken.
        assert!(!FLAG_NAMES.iter().any(|n| ["edges559d", "casc0873", "panewall"].contains(n)), "r96's and r97's removals");
        let waiting = [1, 2, 4, 6].iter().fold(0u32, |w, b| w | (1 << b));
        assert_eq!(NORT_FLAGS_DEFAULT & waiting, 0, "unconfirmed trial flags");
        assert!(!FLAG_NAMES.iter().any(|n| ["young34fb", "fewefc2", "roomhitb58e"].contains(n)), "r85's bits 10-12 are removed");
        // r87: fill80's bits 7 and 8 retired, r86's bit 14 (young06bb) removed, bit 14 the primary probes' closed room.
        assert!(!FLAG_NAMES.iter().any(|n| ["nofillb48d", "nobeyondb48d", "young06bb"].contains(n)), "r87's removals");
        assert_eq!(flags_names(0x6200), "roomb58e+roomprimary+closedprimary");
        assert_eq!(flags_names(0x7000), "seenday+roomprimary+closedprimary");
        // flags.hlsli: the word's byte and the bits as named here.
        let set = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("shaders").join("replace-nort");
        let include = std::fs::read_to_string(set.join("flags.hlsli")).expect("flags.hlsli");
        let figure = |name: &str| {
            let text = include.split(&format!("#define {name} ")).nth(1).expect(name).split_whitespace().next().expect(name);
            let digits = text.trim_end_matches('u');
            digits.strip_prefix("0x").map_or_else(|| digits.parse(), |h| u32::from_str_radix(h, 16)).expect(name)
        };
        assert_eq!(figure("NORT_FLAGS_AT"), NORT_FLAGS_AT);
        assert!(NORT_FLAGS_AT % 16 == 0 && NORT_FLAGS_AT + 4 <= STATE_BYTES);
        for (bit, name) in FLAG_NAMES.iter().enumerate() {
            assert!(include.contains(&format!("//   {bit} {name} ")), "flags.hlsli lists bit {bit} as {name}");
            if *name == "spare" {
                // A retired bit has no define, and larp refuses a mask with it.
                assert_eq!((FLAGS_TAKEN >> bit) & 1, 0, "bit {bit} is spare but taken");
                continue;
            }
            assert_eq!(figure(&format!("NORT_FLAG_{}", name.to_uppercase())), bit as u32, "{name}");
            assert_eq!((FLAGS_TAKEN >> bit) & 1, 1, "bit {bit} ({name}) refused");
        }
        assert!(!include.contains("NORT_FLAG_HIM_B48D"), "round 78's bit 3 is gone");
        assert!(["NOFILLB48D", "NOBEYONDB48D", "YOUNG06BB", "ROOMLIGHTB58E", "SHAREB48D", "OWNOPENING", "STILLDOME", "OLDPROBE", "EDGES559D", "CASC0873", "PANEWALL"].iter().all(|n| !include.contains(&format!("NORT_FLAG_{n}"))));
    }

    #[test]
    fn resolve_pin_checks_masks_and_bands() {
        let cycle = flags_mode_parse(Some("cycle:23:0x10ffa9,0x30ffa9,0x50ffa9,0x70ffa9"));
        assert_eq!(cycle.is_ok(), cfg!(feature = "monitors"));
        if let Ok(mode) = cycle {
            for k in 0..4 {
                assert_eq!(flags_window(mode, Some(k * 23_000)).0, 0x10ffa9 | ((k as u32) << 21));
            }
        }
        for invalid in [0x20ffa9, 0x40ffa9, 0x60ffa9, 0x80ffa9, 0x11ffa9, 0x110ffa9] {
            assert!(!resolve_pin_mask(invalid));
        }
        assert_eq!(flags_names(0x700000), "meter34fb+diffuse34fb+glossy34fb");
        assert_eq!(SUMS_AT + 0x150, 0x9b920);
        assert_eq!(STATE_BYTES, 0x9ba20);
        let set = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../shaders/replace-nort");
        let file = std::fs::read_to_string(set.join("34fb51b8a0312e82.compute.inputs")).unwrap();
        let counts = inputs(&in_a_dev_build(&file)).unwrap().counts.unwrap();
        for (i, band) in ["mat", "wood"].into_iter().enumerate() {
            let block = &counts.more[i + 1];
            assert_eq!(block.copied(), Some((COUNTS_BYTES + 0x150) as usize + 128 * i));
            assert_eq!(block.names.len(), 16);
            assert_eq!(block.checks.len(), 11);
            assert_eq!(block.names[0], format!("{band}_total"));
            assert_eq!(block.names[8], format!("{band}_d_valid"));
            assert_eq!(block.names[12], format!("{band}_g_valid"));
            let mut good = [0; 16];
            good[0] = 4;
            good[2] = 4;
            good[5] = 4;
            assert!(sums_text(block, &good, &good).2);
            good[5] -= 1;
            assert!(!sums_text(block, &good, &good).2);
        }
    }

    /// r91: the sums by the switch's word ([`ByWord`]): a copy a second, words of 13 s in turn, each sum growing at a rate of
    /// its word's. Each word is given its own rate, over the seconds it was held past the settling alone; the parts add up;
    /// the bytes are the ones the `.inputs` files name.
    #[test]
    fn nort_flags_sums_are_kept_apart_by_word() {
        let mut by = ByWord::new();
        assert_eq!(by.text(), None);
        let (words, mut sums) = ([0x6a01u32, 0x7a01, 0x0], [5u64; BY_WORD.len()]);
        for s in 0..=78u64 {
            let word = words[(s / 13 % 3) as usize];
            if s > 0 {
                // What ran in the second before this copy: the word's rate, 100 a second and 3 a second for 0x6a01's
                // tag_takes and tag_turned, 100 and 40 for 0x7a01's, none for 0x0's.
                let ran = words[((s - 1) / 13 % 3) as usize];
                let (takes, turned) = match ran {
                    0x6a01 => (100, 3),
                    0x7a01 => (100, 40),
                    _ => (0, 0),
                };
                sums[2] += takes;
                sums[3] += turned;
            }
            by.land(word, 1000 * s, sums);
            if s == 0 {
                assert_eq!(by.text(), None, "one copy says nothing");
            }
        }
        // A word first found at 13 k: its seconds from 13 k + 7 to 13 k + 12, twice.
        for (word, takes, turned) in [(0x6a01, 1000, 30), (0x7a01, 1000, 400), (0x0, 0, 0)] {
            let w = by.words.iter().find(|w| w.0 == word).expect("the word");
            assert_eq!((w.1, w.2[2], w.2[3]), (10_000, takes, turned), "{word:#x}");
        }
        let (text, passed) = by.text().expect("a line");
        assert!(passed, "{text}");
        assert!(text.contains("0x7a01 10.0 s primary_walked=0 primary_tagged=0 tag_takes=1000 tag_turned=400 "), "{text}");
        by.settling.1[2] += 1;
        assert!(!by.text().expect("a line").1, "a part too many fails the check");
        let set = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("shaders").join("replace-nort");
        for (k, (_, name, at)) in BY_WORD.iter().enumerate() {
            assert!(BY_WORD[..k].iter().all(|(_, n, a)| n != name && a != at), "{name} twice");
        }
        for (hash, name, at) in BY_WORD {
            let text = std::fs::read_to_string(set.join(format!("{hash}.compute.inputs"))).expect("the file");
            let file = inputs(&in_a_dev_build(&text)).expect("it reads");
            let c = file.counts.expect("counts");
            let (b, k) = c.blocks().find_map(|b| Some((b, b.names.iter().position(|n| n == name)?))).unwrap_or_else(|| panic!("{hash} {name}"));
            assert_eq!(b.byte as usize + 8 * k, at, "{hash} {name}");
            assert!(at + 8 <= COUNTS_BYTES as usize);
        }
    }

    /// r96, r97: the checks between sums of different lines ([`CROSS_CHECKS`]): each side is found by its name, the left read from
    /// the early copy and the right from the late one, and a left side over its bound fails.
    #[test]
    fn sums_of_different_lines_bound_each_other() {
        let at = |name: &str| BY_WORD.iter().find(|w| w.1 == name).expect("named").2;
        let copy = |sums: &[(&str, u64)]| {
            let mut bytes = vec![0u8; COUNTS_BYTES as usize];
            for (name, v) in sums {
                bytes[at(name)..at(name) + 8].copy_from_slice(&v.to_le_bytes());
            }
            bytes
        };
        let none = copy(&[]);
        assert!(cross_checks_text(&none, &none).1);
        let early = copy(&[("pane_cells", 3), ("pane_kept", 2), ("ray_shut", 7), ("fills_capped", 9)]);
        let late = copy(&[("pane_closed", 5), ("room_closed_flag", 7), ("fills_cell", 9)]);
        let (text, passed) = cross_checks_text(&early, &late);
        assert!(passed && text.starts_with("pane_cells + pane_kept <= pane_closed: passed (5, 5), ray_shut <= room_closed_flag: passed"), "{text}");
        for over in ["pane_cells", "pane_kept", "ray_shut", "fills_capped"] {
            let mut more = early.clone();
            more[at(over)] += 1;
            let (text, passed) = cross_checks_text(&more, &late);
            assert!(!passed && text.matches("FAILED").count() == 1, "{over}: {text}");
        }
    }

    /// C3NORT round 78: `LARP_NORT_FLAGS=cycle:<s>:<m0>,..`: 1 to 8 masks, window k takes mask k mod n,
    /// 0 before the world; bad forms refused.
    #[test]
    fn the_nort_flags_cycle_by_window() {
        let masks = |list: &[u32]| {
            let mut all = [0u32; FLAGS_CYCLE_MOST];
            all[..list.len()].copy_from_slice(list);
            all
        };
        assert_eq!(flags_mode_parse(Some("cycle:5:0,0x1,0x3")), Ok(FlagsMode::Cycle(5_000, masks(&[0, 1, 3]), 3)));
        assert_eq!(flags_mode_parse(Some(" cycle:2.5:0x10 ")), Ok(FlagsMode::Cycle(2_500, masks(&[0x10]), 1)));
        assert_eq!(flags_mode_parse(Some("cycle:4: 0x1 , 2 ,0X4")), Ok(FlagsMode::Cycle(4_000, masks(&[1, 2, 4]), 3)));
        let eight = "cycle:3:0,1,2,4,0x10,0x20,0x40,0x200";
        assert_eq!(flags_mode_parse(Some(eight)), Ok(FlagsMode::Cycle(3_000, masks(&[0, 1, 2, 4, 0x10, 0x20, 0x40, 0x200]), 8)));
        for bad in [
            "cycle", "cycle:", "cycle:4", "cycle:4:", "cycle:0:1", "cycle:0.5:1,2", "cycle:x:1", "cycle:-4:1",
            "cycle:4:1,", "cycle:4:,1", "cycle:4:1,,2", "cycle:4:0xg", "cycle:4:1,0x10000", "cycle:4:65536",
            "cycle:4:0x10088", "cycle:4:1,0x37,0x100bf", "cycle:4:0,1,2,4,0x10,0x20,0x40,0x80,0x100", "cycle:4:1:2",
            "cycle 4:1", "cycles:4:1",
        ] {
            assert!(flags_mode_parse(Some(bad)).is_err(), "{bad}");
        }
        let cycle = FlagsMode::Cycle(5_000, masks(&[0, 0x1, 0x21]), 3);
        assert_eq!(flags_window(cycle, None), (0, None), "0 before the world");
        assert_eq!(flags_window(cycle, Some(0)), (0, Some(0)), "window 0: mask 0");
        assert_eq!(flags_window(cycle, Some(4_999)), (0, Some(0)));
        assert_eq!(flags_window(cycle, Some(5_000)), (0x1, Some(1)));
        assert_eq!(flags_window(cycle, Some(10_000)), (0x21, Some(2)));
        assert_eq!(flags_window(cycle, Some(15_000)), (0, Some(3)), "window 3: mask 3 mod 3");
        assert_eq!(flags_window(cycle, Some(27_500)), (0x21, Some(5)));
        let one = FlagsMode::Cycle(2_000, masks(&[0x10]), 1);
        assert_eq!(flags_window(one, None), (0, None));
        assert_eq!(flags_window(one, Some(0)), (0x10, Some(0)));
        assert_eq!(flags_window(one, Some(9_000)), (0x10, Some(4)));
        assert_eq!(flags_form(cycle), "LARP_NORT_FLAGS=cycle");
    }

    /// C3NORT round 3: `LARP_REPLACE_INPUTS` and the windows it switches by.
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

    /// C3NORT: `LARP_REPLACE_INPUTS_ONLY`, its list and the consumers the switch leaves on.
    #[test]
    fn the_inputs_switch_applies_to_the_listed_consumers_only() {
        assert_eq!(inputs_only_parse(None), (None, vec![]));
        assert_eq!(inputs_only_parse(Some("  ")), (None, vec![]), "empty: unset");
        assert_eq!(inputs_only_parse(Some("f607780aa8e502d0")), (Some(vec![0xf607_780a_a8e5_02d0]), vec![]));
        assert_eq!(
            inputs_only_parse(Some(" f607780aa8e502d0 , B48D48F8304E5BD3,f607780aa8e502d0,")),
            (Some(vec![0xf607_780a_a8e5_02d0, 0xb48d_48f8_304e_5bd3]), vec![]),
            "trimmed, either case, once each, a trailing comma skipped"
        );
        let bad = ["f607780aa8e502d", "f607780aa8e502d00", "0xf607780aa8e502", "+607780aa8e502d0", "g607780aa8e502d0"];
        let text = format!("06bb6e728c7c99bf,{}", bad.join(","));
        let (listed, refused) = inputs_only_parse(Some(text.as_str()));
        assert_eq!(listed, Some(vec![0x06bb_6e72_8c7c_99bf]), "malformed entries left out");
        assert_eq!(refused, bad.iter().map(|b| b.to_string()).collect::<Vec<_>>());
        let (all_bad, _) = inputs_only_parse(Some("zz"));
        assert_eq!(all_bad, Some(vec![]), "set with no good entry: the switch applies to no consumer");

        let listed = [0xf607_780a_a8e5_02d0];
        let only = Some(&listed[..]);
        // Unset: the switch applies to every consumer, as before.
        assert!(!inputs_on_under(false, None, "f607780aa8e502d0"));
        assert!(!inputs_on_under(false, None, "b48d48f8304e5bd3"));
        assert!(inputs_on_under(true, None, "b48d48f8304e5bd3"));
        // Listed: off in an off window, on in an on window; unlisted: on in both.
        assert!(!inputs_on_under(false, only, "f607780aa8e502d0"));
        assert!(inputs_on_under(true, only, "f607780aa8e502d0"));
        assert!(inputs_on_under(false, only, "b48d48f8304e5bd3"), "an unlisted consumer is on in an off window");
        assert!(inputs_on_under(true, only, "b48d48f8304e5bd3"));
        assert!(inputs_on_under(false, Some(&[][..]), "f607780aa8e502d0"), "an empty list: every consumer on");
        // Its sources' places: kept in off windows exactly when an unlisted consumer reads them.
        assert!(switched(None, "b48d48f8304e5bd3"));
        assert!(switched(only, "f607780aa8e502d0"));
        assert!(!switched(only, "b48d48f8304e5bd3"));
        let (alt, since) = (InputsMode::Alternate(20_000), Some(25_000));
        let (on, _) = inputs_window(alt, since);
        assert!(!on && inputs_on_under(on, only, "06bb6e728c7c99bf") && !inputs_on_under(on, only, "f607780aa8e502d0"));
    }

    /// C3NORT (`docs/topics/ray-tracing-off.md` "Counters"): the sun cascades' and the white
    /// balance's files read: 191e's 32 sums at 0x480..0x580 (the probe estimate's bins, the probes'
    /// colour texel (0,1) and the baked LUT's centre texel from 0x500), its estimate texture at t240
    /// and the LUT at t241 as a 3D texture; f607's at 0x400..0x478 reading 191e's atlas, its probes
    /// split by its two lists in the last two. Both blocks clear of the state gi.hlsli and
    /// roommap.hlsli keep (0x1b0..0x200), of the room map (0x800..0xc00), and of each other.
    #[test]
    fn the_cascades_and_the_white_balance_count_apart() {
        let set = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("shaders").join("replace-nort");
        let read = |hash: &str| {
            let text = std::fs::read_to_string(set.join(format!("{hash}.compute.inputs"))).expect("the file");
            inputs(&text).expect("it reads")
        };
        let (c191e, f607) = (read("191ecaed66eea3b1"), read("f607780aa8e502d0"));
        let awb = input_from(0, &[0x052a_2316_a03b_9ba1], 5, 0x0);
        let lut = Input { k: 1, byte: 0x20, texture3d: true, ..awb.clone() };
        assert_eq!(c191e.inputs, [awb, lut]);
        let atlas = input_from(0, &[0x191e_caed_66ee_a3b1], 4, 0x360);
        assert_eq!(f607.inputs, [atlas]);
        let (a, b) = (c191e.counts.expect("191e counts"), f607.counts.expect("f607 counts"));
        assert_eq!((a.bytes(), b.bytes()), (0x480..0x580, 0x400..0x478));
        assert_eq!((a.names.len(), a.checks.len(), b.checks.len()), (32, 10, 3));
        assert_eq!(b.names[12..], ["dispatches", "probes_c15", "probes_c16"]);
        assert_eq!(check_text(&b, &b.checks[1]), "probes_c15 + probes_c16 <= probes");
        let at = |name: &str| a.byte as usize + 8 * a.names.iter().position(|n| n == name).expect(name);
        assert_eq!((at("t11_lt5k"), at("t11_ge13k"), at("pre01_reads"), at("pre01_b_x1024")), (0x500, 0x528, 0x530, 0x550));
        assert_eq!((at("lut_reads"), at("lut_null"), at("lut_b_x1024")), (0x558, 0x560, 0x578));
        let texts: Vec<String> = a.checks.iter().map(|k| check_text(&a, k)).collect();
        assert_eq!(
            texts[6..],
            [
                "t11_lt5k + t11_5k_7k + t11_7k_9k + t11_9k_11k + t11_11k_13k + t11_ge13k <= awb_reads",
                "pre01_zero <= pre01_reads",
                "pre01_reads <= awb_reads",
                "lut_reads + lut_null <= dispatches",
            ]
        );
        for r in [a.bytes(), b.bytes()] {
            assert!(r.end <= 0x1b0 || r.start >= 0x200, "{r:?}");
            assert!(r.end <= 0x800, "{r:?}");
        }
        assert!(b.bytes().end <= a.bytes().start);
        // `texture3d` only after the byte, once.
        assert!(inputs("t240 from 052a2316a03b9ba1 compute table 5 byte 0x20 texture3d texture3d\n").is_err());
        assert!(inputs("t240 from 052a2316a03b9ba1 compute table 5 byte 0x20 3d\n").is_err());
    }

    /// C3NORT (`docs/topics/ray-tracing-off.md` "Irradiance-cache rays from the cascades"):
    /// IrradianceCache_GatherVBuffer_WithFar's file reads 191e's atlas at t240 as f607 does and
    /// counts 23 sums at 0x580..0x638; every counting file of the set keeps its block apart from
    /// the others', from the state gi.hlsli and roommap.hlsli keep (0x1b0..0x200), from the meter and
    /// the openings' shares (0x2a0..0x400) and from the room map and the constants' copy (0x800..0xe00);
    /// CS_TemporalResolve1_Alpha's (phone63, glass) past the 4 KB, at 0x1000..0x1040, and
    /// LightMixOutputCS_Scene_Emitters' (phone65) behind it, at 0x1040..0x1080, the distant sun-shadow
    /// files' (shadow70; a1b20 and e8c9 alike since siblings75) behind those, at 0x1080..0x1140, the lamps' at 0x1140.
    #[test]
    fn the_irradiance_cache_march_counts_apart() {
        let set = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("shaders").join("replace-nort");
        let text = std::fs::read_to_string(set.join("b58eb3ca6ee46427.compute.inputs")).expect("the file");
        let d = inputs(&text).expect("it reads");
        let atlas = input_from(0, &[0x191e_caed_66ee_a3b1], 4, 0x360);
        assert_eq!(d.inputs, [atlas]);
        let c = d.counts.expect("counts");
        assert_eq!((c.bytes(), c.names.len(), c.checks.len()), (0x580..0x630, 22, 13));
        // icroom (switch bit 9): word 2 room_rays (was missed, every ray), word 12 room_probes (was up_rays), the latter
        // efc24eb5fd16cf7a's, which declares the block alike.
        assert_eq!(c.names[..3].join(" "), "dispatches rays room_rays");
        assert_eq!((c.names[12].as_str(), c.names[13].as_str()), ("room_probes", "down_rays"));
        // r85: word 17 room_sky (bit 9's walk meets the room before any cascade hit; was jumps_out). r88: r86-r87's
        // switch bit 10 (roomlightb58e) and a53a7977fe762268's replacement are removed: word 16 (room_shaded_luma_x1024)
        // counted nothing, and the line ends before word 22 (room_shaded). r96, r97: words 3 and 4 are b48d's win_luma_x1024
        // (bit 7; 559d's split_refused until then) and fills_capped (bits 4 and 15; was 06bb's over_out), 16 06bb's pane_kept (bit 8).
        assert_eq!((c.names[16].as_str(), c.names[17].as_str()), ("pane_kept", "room_sky"));
        assert_eq!(c.names.last().map(String::as_str), Some("n_fallback"));
        assert_eq!(c.names[3..6].join(" "), "win_luma_x1024 fills_capped no_casc");
        // No pass but theirs adds there: 559d's and 06bb's old sums are out, and neither of these two files counts the words.
        for (hash, gone) in [("559d9f0184e15fe3", "REFUSED"), ("06bb6e728c7c99bf", "0x5a0u"), ("b58eb3ca6ee46427", "icm_count(3u"),
            ("b58eb3ca6ee46427", "icm_count(4u"), ("b58eb3ca6ee46427", "icm_count(16u"), ("efc24eb5fd16cf7a", "icm_count(")] {
            let code = std::fs::read_to_string(set.join(format!("{hash}.compute.hlsl"))).expect("the file");
            assert!(!code.contains(gone), "{hash}: {gone}");
        }
        let texts: Vec<String> = c.checks.iter().map(|k| check_text(&c, k)).collect();
        assert_eq!(texts[0], "room_rays <= rays");
        assert_eq!(texts[1], "no_casc + marched <= rays");
        assert_eq!(texts[11], "room_probes <= room_rays");
        assert_eq!(texts[12..], ["room_sky <= room_rays"]);
        let igc = inputs(&std::fs::read_to_string(set.join("efc24eb5fd16cf7a.compute.inputs")).expect("the file")).expect("it reads");
        let ic = igc.counts.expect("counts");
        assert_eq!((ic.bytes(), &ic.names, igc.inputs.len(), igc.openings), (c.bytes(), &c.names, 0, false));
        // r88: CS_IrradianceCache_Shade's replacement (r86-r87, bit 10) is removed.
        assert!(!set.join("a53a7977fe762268.compute.hlsl").exists() && !set.join("a53a7977fe762268.compute.inputs").exists());
        assert!(d.openings, "b58e: the tail's origin (icroom.hlsli)");
        assert_eq!(texts[2], "hit_entry + hit_exit + hit_ground + left_casc + ended_shadow <= marched");
        let mut blocks = Vec::new();
        // siblings75: every block, `more` lines too, with its names: blocks overlap only where declared alike.
        let mut every = Vec::new();
        for e in std::fs::read_dir(&set).expect("the set").flatten() {
            let path = e.path();
            if path.extension().and_then(|x| x.to_str()) != Some("inputs") {
                continue;
            }
            let d = inputs(&in_a_dev_build(&std::fs::read_to_string(&path).expect("the file"))).expect("it reads");
            if let Some(c) = d.counts {
                let r = c.bytes();
                // fx78: 0x1d0..0x1e0, between the room sums and the room's mean, is 559d's and 06bb's ray_shut (r97).
                for kept in [0x1b0..0x1d0, 0x1e0..0x200, 0x2a0..0x400, 0x800..0x1000u32] {
                    assert!(r.end <= kept.start || r.start >= kept.end, "{path:?} {r:?} {kept:?}");
                }
                every.extend(c.blocks().map(|b| (path.clone(), b.bytes(), b.names.clone())));
                blocks.push((path, r));
            }
        }
        for (i, (pa, a, na)) in every.iter().enumerate() {
            for (pb, b, nb) in &every[i + 1..] {
                assert!((a == b && na == nb) || a.end <= b.start || b.end <= a.start, "{pa:?} {a:?} against {pb:?} {b:?}");
            }
        }
        let lists = every.iter().filter(|(_, r, n)| *r == (0x1100..0x1140) && n[0] == "frames").count();
        assert_eq!(lists, 3, "the tile lists' block, alike in a1b20, 1782, e8c9: {every:?}");
        // lamps72: the five CS_TraceShadowRays files share afeea's former block, 0x1140..0x1180 (afeea counts no more).
        let lamps = ["002e93a6cc2aa355", "07c93bfb77fecebb", "0e64f14fae060d04", "96ccb14ef981fd85", "dbdbf36298727135"];
        let lamp = |p: &std::path::PathBuf| lamps.iter().any(|h| p.ends_with(format!("{h}.compute.inputs")));
        assert_eq!(blocks.len(), 25, "b48d 06bb 36f0 191e f607 b58e efc2 3592 fb35 2fe0 b957 aab1 b009 34fb 3499 6a62 a1b2 1782 e8c9 559d, 5 lamps: {blocks:?}");
        assert!(blocks.iter().any(|(p, r)| p.ends_with("559d9f0184e15fe3.compute.inputs") && *r == (0x1d0..0x1d8)), "{blocks:?}");
        // r97: 0873 (casc0873 removed) counts nothing and reads no switch.
        assert!(!set.join("0873f80dd84a3c5c.compute.inputs").exists());
        assert!(!std::fs::read_to_string(set.join("0873f80dd84a3c5c.compute.hlsl")).expect("the file").contains("nort_flag("));
        assert_eq!(blocks.iter().filter(|(p, r)| lamp(p) && *r == (0x1140..0x1180)).count(), 5, "{blocks:?}");
        // phone63: CS_TemporalResolve1_Alpha's in the 64 bytes past the 4 KB; phone65: LightMixOutputCS_Scene_Emitters'
        // in the 64 after them; shadow70: the distant sun-shadow files' in the 256 after those; the rooms' cells' head
        // behind them.
        assert!(blocks.iter().any(|(p, r)| p.ends_with("34992f2b65a789a5.compute.inputs") && *r == (0x1000..0x1040)), "{blocks:?}");
        assert!(blocks.iter().any(|(p, r)| p.ends_with("6a62009bc6a4146e.compute.inputs") && *r == (0x1040..0x1080)), "{blocks:?}");
        assert!(blocks.iter().any(|(p, r)| p.ends_with("a1b20bc47e3c9597.compute.inputs") && *r == (0x1080..0x10c0)), "{blocks:?}");
        assert!(blocks.iter().any(|(p, r)| p.ends_with("17829ac71aab4e8d.compute.inputs") && *r == (0x10c0..0x1100)), "{blocks:?}");
        // siblings75: e8c962358d862e3f counts into a1b20's block, declared alike; 0x1100..0x1140 is the tile lists' `more`.
        assert!(blocks.iter().any(|(p, r)| p.ends_with("e8c962358d862e3f.compute.inputs") && *r == (0x1080..0x10c0)), "{blocks:?}");
        assert!(blocks.iter().all(|(_, r)| r.end <= COUNTS_BYTES), "{blocks:?}");
        let full = |p: &std::path::PathBuf| ["a1b20bc47e3c9597", "e8c962358d862e3f"].iter().any(|h| p.ends_with(format!("{h}.compute.inputs")));
        // icroom: InsideGeometryCheck counts into the irradiance cache march's block, declared alike.
        // (r86-r87: CS_IrradianceCache_Shade a53a7977fe762268 too, switch bit 10: removed in r88.)
        let ic = |p: &std::path::PathBuf| ["b58eb3ca6ee46427", "efc24eb5fd16cf7a"].iter().any(|h| p.ends_with(format!("{h}.compute.inputs")));
        // r85: the primary probes' InsideGeometryCheck counts into the primary march's block, declared alike; r86:
        // CS_Primary_Shade 2fe078146e7045ff too; r87: CS_LightMixer_SampleIrradianceCache b957ea3d24638c72 (the day gate).
        let pr = |p: &std::path::PathBuf| {
            ["3592426e3e9142d8", "fb351395fc26d2d8", "2fe078146e7045ff", "b957ea3d24638c72"].iter().any(|h| p.ends_with(format!("{h}.compute.inputs")))
        };
        for (i, (pa, a)) in blocks.iter().enumerate() {
            for (pb, b) in &blocks[i + 1..] {
                let shared = ((lamp(pa) && lamp(pb)) || (full(pa) && full(pb)) || (ic(pa) && ic(pb)) || (pr(pa) && pr(pb))) && a == b;
                assert!(shared || a.end <= b.start || b.end <= a.start, "{pa:?} {a:?} against {pb:?} {b:?}");
            }
        }
    }

    /// C3NORT (`docs/topics/ray-tracing-off.md` "Distant sun shadow from the cascades"): the four distant
    /// sun-shadow files read 191e's atlas at t240; a1b20 and e8c9 (full resolution) count eight sums together at
    /// 0x1080, 1782 at 0x10c0, and the three the title's tile lists alike at 0x1100 (siblings75), before the cells' head.
    #[test]
    fn the_distant_sun_shadows_count_apart() {
        let set = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("shaders").join("replace-nort");
        let atlas = input_from(0, &[0x191e_caed_66ee_a3b1], 4, 0x360);
        // lamps72: afeea48bbb9913ad (no ray in c3nort70play) reads the atlas and counts nothing; its block is the lamps'.
        let afeea = inputs(&std::fs::read_to_string(set.join("afeea48bbb9913ad.compute.inputs")).expect("the file")).expect("it reads");
        assert_eq!((afeea.inputs, afeea.counts), (vec![atlas.clone()], None));
        // siblings75: e8c962358d862e3f (the full-resolution leak-plug trace) counts into a1b20's block, declared alike;
        // the three counting files declare the title's tile lists alike at 0x1100 (lightshadows.hlsli nort_distant_lists).
        for (hash, at) in [("a1b20bc47e3c9597", 0x1080u32), ("17829ac71aab4e8d", 0x10c0), ("e8c962358d862e3f", 0x1080)] {
            let d = inputs(&std::fs::read_to_string(set.join(format!("{hash}.compute.inputs"))).expect("the file")).expect("it reads");
            assert_eq!(d.inputs, std::slice::from_ref(&atlas), "{hash}");
            let c = d.counts.expect("counts");
            assert_eq!(
                (c.bytes(), c.names.join(" "), c.checks.len()),
                // shadow73: the shadowed share in each band (cascade 2, 3, past it); shadow77: the rays past it beyond
                // 600 m (cascade 3's empty texels until then, under 1 % of its rays in c3nort76play's drive).
                (at..at + 0x40, "c2_rays c3_rays out_rays c2_shaded c3_shaded out_shaded out_far march_hits".to_owned(), 5),
                "{hash}"
            );
            assert_eq!(
                c.more.iter().map(|m| (m.bytes(), m.names.join(" "), m.checks.len())).collect::<Vec<_>>(),
                [(0x1100..0x1140, "frames tiles t_casc t_misc t_casc_cb t_misc_cb t_other t_distant".to_owned(), 2)],
                "{hash}"
            );
            let src = std::fs::read_to_string(set.join(format!("{hash}.compute.hlsl"))).expect("the file");
            assert!(src.contains(&format!("#define NORT_DISTANT_COUNTS_AT {at:#x}u")), "{hash}");
            assert!(src.contains("#define NORT_DISTANT_LISTS_AT 0x1100u"), "{hash}");
            assert!(src.contains("nort_distant_begin(_39, asuint(_52_m0[1u]).y);") && src.contains("nort_distant_flush();"), "{hash}");
            assert!(
                src.contains("nort_distant_lists(_39, asuint(_52_m0[1u]).y, gl_WorkGroupID.x + asuint(_52_m0[1u]).w, gl_LocalInvocationIndex);"),
                "{hash}"
            );
        }
        assert_eq!(COUNTS_BYTES, 0x1180);
    }

    /// C3NORT lamps72 (`docs/topics/ray-tracing-off.md` "The programs and their stand-ins"): the five CS_TraceShadowRays files march
    /// (no define holds it off) and declare one block alike at 0x1140, which the set takes as theirs together.
    #[test]
    fn the_lamps_march_and_count_together() {
        let set = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("shaders").join("replace-nort");
        let names = "rays marched camera_off hits left self_kept hits_at_origin far_rays";
        for hash in ["002e93a6cc2aa355", "07c93bfb77fecebb", "0e64f14fae060d04", "96ccb14ef981fd85", "dbdbf36298727135"] {
            let d = inputs(&std::fs::read_to_string(set.join(format!("{hash}.compute.inputs"))).expect("the file")).expect("it reads");
            let c = d.counts.expect("counts");
            assert_eq!((c.bytes(), c.names.join(" "), c.checks.len()), (0x1140..0x1180, names.to_owned(), 5), "{hash}");
            let src = std::fs::read_to_string(set.join(format!("{hash}.compute.hlsl"))).expect("the file");
            assert!(src.contains("#define NORT_LIGHT_COUNTS_AT 0x1140u") && src.contains("    nort_light_flush();"), "{hash}");
        }
        let header = std::fs::read_to_string(set.join("lightshadows.hlsli")).expect("the file");
        assert!(!header.contains("NORT_LIGHT_MARCH"), "the lamps' march is held off");
    }

    /// C3NORT (`docs/topics/ray-tracing-off.md` "Primary rays from the cascades"):
    /// Primary_GatherVBuffer_WithFar's file reads 191e's atlas at t240 as f607 does and counts 32
    /// sums at 0x640..0x740, the irradiance-cache cells' states in the order of icact.hlsli's `IC_*`
    /// numbers.
    #[test]
    fn the_primary_march_counts_its_cells() {
        let set = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("shaders").join("replace-nort");
        let text = std::fs::read_to_string(set.join("3592426e3e9142d8.compute.inputs")).expect("the file");
        let d = inputs(&text).expect("it reads");
        let atlas = input_from(0, &[0x191e_caed_66ee_a3b1], 4, 0x360);
        assert_eq!(d.inputs, [atlas]);
        assert!(!d.as_translation, "three entries the translation does not name are read: the layout's staged slot, or null");
        let c = d.counts.expect("counts");
        assert_eq!((c.bytes(), c.names.len(), c.checks.len()), (0x640..0x740, 32, 15));
        assert!(!c.names.iter().any(|n| ["gate_lit", "down_rays", "ic_none", "open_share_x1024", "closed_other"].contains(&n.as_str())), "r88, r90: their words taken");
        // r85 (switch bit 13): word 2 primary_walked (was `missed`, every ray), word 3 primary_tagged (was `title_hits`,
        // 0 in this set), the latter fb351395fc26d2d8's, which declares the block alike.
        assert_eq!(c.names[..4].join(" "), "dispatches rays primary_walked primary_tagged");
        let igc = inputs(&std::fs::read_to_string(set.join("fb351395fc26d2d8.compute.inputs")).expect("the file")).expect("it reads");
        let ic = igc.counts.as_ref().expect("counts");
        assert_eq!((ic.bytes(), &ic.names, igc.inputs.len(), igc.openings), (c.bytes(), &c.names, 0, false));
        assert!(d.openings, "3592: the openings (iproom.hlsli)");
        // r86: word 22 primary_lit (was ic_null), CS_Primary_Shade 2fe078146e7045ff's, which declares the block alike
        // (r87: switch bit 14). r87: words 24-27 bit 14's closed rays (were ic_inside .. ic_shaded, 0 in every line),
        // 30-31 2fe0's units line (were ic_region_off, eye_blocked); 4, 5, 28, 29 (null_atlas, no_copy, near_rays,
        // near_hits) b957ea3d24638c72's day gate (switch bit 11), which declares the block alike too.
        // r88: word 5 (gate_lit) is bit 10's gate_fill. r90: words 14 and 23 (down_rays, ic_none; r88's open_share_x1024
        // and closed_other) are fb35's tag_turned and tag_takes, the index's own counters.
        assert_eq!(c.names[4..6].join(" "), "gate_lights gate_fill");
        assert_eq!(c.names[13..15].join(" "), "up_rays tag_turned");
        assert_eq!(
            c.names[20..28].join(" "),
            "act_tries act_stores primary_lit tag_takes closed_rays closed_met closed_open closed_luma_x1024"
        );
        for hash in ["2fe078146e7045ff", "b957ea3d24638c72"] {
            let shade = inputs(&std::fs::read_to_string(set.join(format!("{hash}.compute.inputs"))).expect("the file")).expect("it reads");
            let sc = shade.counts.as_ref().expect("counts");
            assert_eq!(
                (sc.bytes(), &sc.names, shade.inputs.len(), shade.openings, shade.as_translation),
                (c.bytes(), &c.names, 0, false, true),
                "{hash}"
            );
        }
        assert_eq!(c.names[28..].join(" "), "gate_over gate_l0_x1024 sky_up sky_up_over_outside_x1024");
        let texts: Vec<String> = c.checks.iter().map(|k| check_text(&c, k)).collect();
        assert_eq!(texts[0], "primary_tagged <= primary_walked");
        assert_eq!(texts[1], "no_casc + marched <= rays");
        assert_eq!(texts[3..6], ["up_rays <= marched", "up_hits <= up_rays", "up_rays + down_hits <= marched"]);
        assert_eq!(texts[8], "act_stores <= act_tries");
        assert_eq!(
            texts[9..],
            [
                "closed_met <= closed_rays",
                "closed_rays <= rays",
                "closed_open <= rays",
                "tag_turned <= tag_takes",
                "primary_tagged <= tag_takes",
                "gate_fill + gate_over <= gate_lights"
            ]
        );
        let include = std::fs::read_to_string(set.join("icact.hlsli")).expect("the include");
        for (k, name) in ["IC_NULL", "IC_NONE", "IC_INSIDE", "IC_UNTRACED", "IC_LIT", "IC_SHADED"].iter().enumerate() {
            assert!(include.contains(&format!("#define {name} {k}u")), "{name} is {k}");
        }
    }

    /// C3NORT ("Primary rays from the cascades"), on the card: icact.hlsli's `ic_cell` gives
    /// the irradiance-cache cell the title's own block gives. The block is taken as it stands in
    /// 3592426e3e9142d8's file (from its first constant to its store, the store turned into a
    /// value), both run on known constants (3 levels of 32 x 32 x 16 cells of 1, 2 and 4 m behind a
    /// view shift of 16): a hit in level 0 and one in level 1 whose cells are worked out by hand,
    /// one outside every level, one on the last level's border (which the title takes), and 1020
    /// spread over and past the levels.
    #[test]
    fn a_marched_hit_asks_for_the_title_s_cell() {
        use crate::ported::testcard::{Card, word};
        use windows::Win32::Graphics::Direct3D12::*;
        let set = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("shaders").join("replace-nort");
        let include = std::fs::read_to_string(set.join("icact.hlsli")).expect("the include");
        let gather = std::fs::read_to_string(set.join("3592426e3e9142d8.compute.hlsl")).expect("the file").replace("\r\n", "\n");
        // The title's block for a traced hit.
        let (first, last) = ("uint _7364 = 1588u + shift_4_640;", "_7892 = _8836;");
        assert_eq!((gather.matches(first).count(), gather.matches(last).count()), (1, 1), "the block's ends");
        let (from, to) = (gather.find(first).expect("its start"), gather.find(last).expect("its end"));
        let block = &gather[from..to];
        let (store, value) = ("rwbuf_5_256[", "] = 8.9683101716788292539118693330555e-44f.xxxx;");
        assert_eq!((block.matches(store).count(), block.matches(value).count()), (1, 1), "the block's one store");
        let block = block.replace(store, "title = (").replace(value, ");");
        const SHIFT: u32 = 16;
        const CASES: usize = 1024;
        const CASES_AT: usize = 4096;
        let source = format!(
            "{include}\n\
             ByteAddressBuffer raw_4_640 : register(t0);\n\
             RWByteAddressBuffer o : register(u0);\n\
             static uint _571;\n\
             [numthreads(64, 1, 1)] void main(uint3 id : SV_DispatchThreadID) {{\n\
               const uint shift_4_640 = {SHIFT}u;\n\
               uint4 a = raw_4_640.Load4({CASES_AT}u + 32u * id.x), b = raw_4_640.Load4({CASES_AT}u + 32u * id.x + 16u);\n\
               float _470 = asfloat(a.x), _472 = asfloat(a.y), _474 = asfloat(a.z);\n\
               uint _4201 = a.w;\n\
               float _766 = asfloat(b.x), _776 = asfloat(b.y), _733 = asfloat(b.z);\n\
               uint title = 0xffffffffu;\n\
               {{\n{block}\n}}\n\
               uint ours;\n\
               float3 d = float3(_766, _776, _733);\n\
               if (!ic_cell(raw_4_640, shift_4_640, mad(asfloat(_4201), d, float3(_470, _472, _474)), d, ours)) ours = 0xffffffffu;\n\
               else ours = min(ours, 134217727u);\n\
               o.Store2(8u * id.x, uint2(ours, title));\n\
             }}\n"
        );
        let code = dxc_compute(&source);
        let mut card = Card::new();
        let device = card.device.clone();
        let root_view = |kind| D3D12_ROOT_PARAMETER1 {
            ParameterType: kind,
            Anonymous: D3D12_ROOT_PARAMETER1_0 {
                Descriptor: D3D12_ROOT_DESCRIPTOR1 {
                    ShaderRegister: 0,
                    RegisterSpace: 0,
                    Flags: D3D12_ROOT_DESCRIPTOR_FLAG_NONE,
                },
            },
            ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
        };
        let params = [root_view(D3D12_ROOT_PARAMETER_TYPE_SRV), root_view(D3D12_ROOT_PARAMETER_TYPE_UAV)];
        let (root, _) = crate::pipeline::host::root_signature(&device, &params, &[], true).expect("made");
        let desc = D3D12_COMPUTE_PIPELINE_STATE_DESC {
            // SAFETY: a borrowed pointer the description never releases.
            pRootSignature: unsafe { std::mem::transmute_copy(&root) },
            CS: D3D12_SHADER_BYTECODE { pShaderBytecode: code.as_ptr().cast(), BytecodeLength: code.len() },
            ..Default::default()
        };
        // SAFETY: a live description.
        let pso: ID3D12PipelineState = unsafe { device.CreateComputePipelineState(&desc) }.expect("a pipeline");
        // The constants: level L's box is centred on (3, -2, 1), 16 * 2^L m to each side in x and
        // y, 8 * 2^L in z: 32 x 32 x 16 cells of 2^L m.
        let (input, to, input_at) = card.shared((CASES_AT + 32 * CASES) as u64);
        let put = |byte: usize, bits: u32| {
            assert!(byte + 4 <= CASES_AT + 32 * CASES);
            // SAFETY: a word inside the mapped buffer, which no work of the card reads yet.
            unsafe { to.add(byte).cast::<u32>().write_volatile(bits) };
        };
        let constant = |byte: usize, bits: u32| put(SHIFT as usize + byte, bits);
        constant(1420, 32);
        constant(1424, 16);
        constant(1840, 3);
        for l in 0..3usize {
            let (xy, z) = ((16 << l) as f32, (8 << l) as f32);
            constant(1588 + 16 * l, (-3.0 / xy).to_bits());
            constant(1592 + 16 * l, (2.0 / xy).to_bits());
            constant(1596 + 16 * l, (-1.0 / z).to_bits());
            constant(1600 + 16 * l, (1.0 / xy).to_bits());
            constant(1680 + 16 * l, (1.0 / z).to_bits());
        }
        // Origin, t, direction.
        let mut cases: Vec<([f32; 3], f32, [f32; 3])> = vec![
            // Back 0.25 m: (7.95, -2.3, 1.1), in level 0 at (20.95, 15.7, 8.1) cells: cell (20, 15, 8).
            ([3.2, -2.3, 1.1], 5.0, [1.0, 0.0, 0.0]),
            // (3.6, 17.75, 0.4): past level 0 in y, in level 1 at (16.3, 25.875, 7.7): cell (16, 25, 7).
            ([3.6, -2.0, 0.4], 20.0, [0.0, 1.0, 0.0]),
            // (3, 197.75, 1): outside level 2 (its edge at 62).
            ([3.0, -2.0, 1.0], 200.0, [0.0, 1.0, 0.0]),
            // y 62: on level 2's edge, f = 1 exactly, at (16.15, 32, 8.15) cells: cell (16, 31, 8).
            ([3.6, -2.0, 1.6], 64.25, [0.0, 1.0, 0.0]),
        ];
        let mut seed = 0x2545_f491u32;
        let mut unit = || {
            // xorshift32: the same cases at every run.
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            (seed >> 8) as f32 / 16_777_216.0
        };
        while cases.len() < CASES {
            let o = [(unit() - 0.5) * 130.0, (unit() - 0.5) * 130.0, (unit() - 0.5) * 66.0];
            let d = [unit() - 0.5, unit() - 0.5, unit() - 0.5];
            let n = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
            let t = 0.05 + 20.0 * unit();
            if n > 0.05 {
                cases.push((o, t, [d[0] / n, d[1] / n, d[2] / n]));
            }
        }
        for (i, (o, t, d)) in cases.iter().enumerate() {
            for (k, v) in [o[0], o[1], o[2], *t, d[0], d[1], d[2], 0.0].iter().enumerate() {
                put(CASES_AT + 32 * i + 4 * k, v.to_bits());
            }
        }
        let (output, data, output_at) = card.shared(8 * CASES as u64);
        // SAFETY: an open list; everything it names lives until it ran.
        unsafe {
            let l = &card.list;
            l.SetComputeRootSignature(&root);
            l.SetPipelineState(&pso);
            l.SetComputeRootShaderResourceView(0, input_at);
            l.SetComputeRootUnorderedAccessView(1, output_at);
            l.Dispatch((CASES / 64) as u32, 1, 1);
        }
        card.run();
        let got: Vec<(u32, u32)> = (0..CASES).map(|i| (word(data, 2 * i), word(data, 2 * i + 1))).collect();
        let cell = |x: u32, y: u32, z: u32, l: u32| z + 16 * (y + 32 * (x + 32 * l));
        let none = u32::MAX;
        assert_eq!(got[0], (cell(20, 15, 8, 0), cell(20, 15, 8, 0)), "in level 0 (ours, the title's)");
        assert_eq!(got[1], (cell(16, 25, 7, 1), cell(16, 25, 7, 1)), "in level 1");
        assert_eq!(got[2], (none, none), "outside every level");
        assert_eq!(got[3], (cell(16, 31, 8, 2), cell(16, 31, 8, 2)), "on the last level's edge");
        let apart: Vec<_> = got.iter().zip(&cases).filter(|((ours, title), _)| ours != title).take(8).collect();
        assert!(apart.is_empty(), "ours and the title's apart: {apart:?}");
        for l in 0..3u32 {
            let n = got.iter().filter(|g| g.0 != none && g.0 / (16 * 32 * 32) == l).count();
            assert!(n >= 8, "level {l} has {n} of the cases");
        }
        assert!(got.iter().filter(|g| g.0 == none).count() >= 8, "some lie outside");
        drop((input, output));
    }

    /// C3NORT: the rooms' files (`docs/topics/ray-tracing-off.md` "Indoors"): the see-through
    /// cells' schedule and the white balance's last step count at the bytes their code adds at; the
    /// schedule reads the scene's depth as CS_GatherAlphaVBuffer_WithFar does (blocks58).
    #[test]
    fn the_rooms_files_count_where_their_code_adds() {
        let set = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("shaders").join("replace-nort");
        // (The scene's depth at t241: `the_scene_s_depth_is_found_at_every_picture_size`.)
        for (hash, bytes, names, checks, reads) in [
            ("aab1b3c7248ee5de", 0x740..0x768, "visible probe_lit listed room_sent room_sky", 3, vec![(1, 5, 0x20)]),
            (
                "b0095eb50222e808",
                0x768..0x800,
                "dispatches camera_room camera_outside fills_unlearnt cell_samples cell_held cell_unlit cell_dropped cells_made fills \
                 fills_cell fills_room cell_frames cells_empty cells_freed cells_again cells_again_same known_luma_x1024 \
                 guessed_luma_x1024",
                9,
                vec![],
            ),
        ] {
            let text = std::fs::read_to_string(set.join(format!("{hash}.compute.inputs"))).expect("the file");
            let d = inputs(&text).expect("it reads");
            assert!(d.as_translation, "{hash}");
            assert_eq!(d.inputs.iter().map(|i| (i.k, i.table, i.byte)).collect::<Vec<_>>(), reads, "{hash}");
            let c = d.counts.expect("counts");
            assert_eq!((c.bytes(), c.names.join(" ").as_str(), c.checks.len()), (bytes.clone(), names, checks), "{hash}");
            let code = std::fs::read_to_string(set.join(format!("{hash}.compute.hlsl"))).expect("the file");
            // The rooms' cells' sums (from 0x788) b48d adds: roomcells.hlsli `RC_SUMS_AT` + 8 * RC_*; r94: and 0x780.
            for at in bytes.step_by(8).filter(|at| *at < 0x780) {
                assert!(code.contains(&format!("{at:#x}u")), "{hash} adds at {at:#x}");
            }
        }
        let include = std::fs::read_to_string(set.join("roomcells.hlsli")).expect("the include");
        assert!(include.contains("#define RC_SUMS_AT 0x788u ") && include.contains("#define RC_UNLEARNT_AT 0x780u "));
        let b0095 = std::fs::read_to_string(set.join("b0095eb50222e808.compute.hlsl")).expect("the file");
        assert!(!b0095.contains("0x780u"), "camera_marks' word is b48d's fills_unlearnt");
        // Its check's right side, fills_cell (RC_MADE + 2), is added before it.
        let added = |s: &str| include.find(s).unwrap_or_else(|| panic!("{s}"));
        assert!(added("(RC_SUMS_AT + 8u * (RC_MADE + k), uint64_t(b[k]), o);") < added("InterlockedAdd64(RC_UNLEARNT_AT, uint64_t(u), o);"));
        for (k, name) in ["SAMPLES", "HELD", "UNLIT", "DROPPED", "MADE", "FILLS", "FILL_CELL", "FILL_ROOM", "FRAMES", "EMPTY"]
            .into_iter()
            .chain(["FREED", "AGAIN", "AGAIN_SAME", "KNOWN", "GUESSED"])
            .enumerate()
        {
            let line = format!("#define RC_{name} {k}u");
            assert!(include.lines().any(|l| l.split("//").next().is_some_and(|d| d.trim_end() == line)), "{name} is sum {k}");
        }
    }

    /// C3NORT: the room's mean light is read from a copy where gi.hlsli keeps it.
    #[test]
    fn the_room_s_light_is_read_where_the_shaders_keep_it() {
        let mut copy = vec![0u8; COUNTS_BYTES as usize];
        for (k, v) in [1.0f32, 2.0, 4.0].iter().enumerate() {
            copy[ROOM_LIGHT_AT + 4 * k..ROOM_LIGHT_AT + 4 * k + 4].copy_from_slice(&v.to_le_bytes());
        }
        assert!((room_luma(&copy) - (0.2125 + 2.0 * 0.7154 + 4.0 * 0.0721)).abs() < 1e-6);
        let set = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("shaders").join("replace-nort");
        let include = std::fs::read_to_string(set.join("gi.hlsli")).expect("the include");
        assert!(include.contains(&format!("#define GI_ROOM_AT {ROOM_LIGHT_AT:#x}u")));
        assert!(include.contains("dot(l, float3(0.2125f, 0.7154f, 0.0721f))"));
    }

    /// C3NORT: the rooms' cells' slots are read from a copy where roomcells.hlsli keeps them, and the
    /// buffer on the card has room for its cells.
    #[test]
    fn the_rooms_cells_are_read_where_the_shaders_keep_them() {
        assert_eq!([half(0x3c00), half(0x3800), half(0xc000), half(0x7bff), half(1)], [1.0, 0.5, -2.0, 65504.0, 2f32.powi(-24)]);
        let mut copy = vec![0u8; 4096];
        let mut put = |at: usize, words: &[u32]| {
            for (k, w) in words.iter().enumerate() {
                copy[at + 4 * k..at + 4 * k + 4].copy_from_slice(&w.to_le_bytes());
            }
        };
        put(0x1f8, &[0xc000_0000 | 0x123]);
        put(0xe00 + 16 * 3, &[0x123 | 169 << 13 | 25 << 24, 0x3c00 | 0x3c00 << 16, 0x3c00 | 0x3800 << 16, 900]);
        put(0xe00 + 16 * 4, &[0x124 | 7 << 13, 0x4000, 0x4000 << 16, 899]);
        let r = room_cells(&copy);
        assert_eq!((r.rooms, r.cells, r.seen, r.camera), (2, 176, 25, 0x123));
        assert!((r.light - 1.0).abs() < 1e-6 && (r.outside - 0.5).abs() < 1e-6, "{r:?}");
        assert_eq!(room_cells_text(&[r]).as_deref(), Some("2/176/25/0x123/1.0000e0/5.0000e-1"));
        assert_eq!(room_cells_text(&[]), None);
        let set = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("shaders").join("replace-nort");
        let include = std::fs::read_to_string(set.join("roomcells.hlsli")).expect("the include");
        let figure = |name: &str| {
            let text = include.split(&format!("#define {name} ")).nth(1).expect(name).split_whitespace().next().expect(name);
            let digits = text.trim_end_matches('u');
            digits.strip_prefix("0x").map_or_else(|| digits.parse(), |h| u32::from_str_radix(h, 16)).expect(name)
        };
        assert_eq!(figure("RC_ROOM_AT") as usize, ROOM_SLOTS_AT);
        // The cells, then the day rays' table to the buffer's end (ghost59), a place for each of the openings' places.
        assert_eq!(figure("RC_AT") + figure("RC_CELLS") * figure("RC_BYTES"), figure("RC_DAY_AT"));
        let places = crate::openings::MOST as u32;
        // fx78: then the fixes' switch's word (flags.hlsli NORT_FLAGS_AT), the state's last 16 bytes.
        assert_eq!(figure("RC_DAY_AT") + places * figure("RC_DAY_BINS") * figure("RC_DAY_BYTES"), NORT_FLAGS_AT);
        assert_eq!(figure("RC_ARRIVAL_COUNT"), NORT_FLAGS_AT + 4);
        // C3HUNT: the two 128-byte resolve bands follow the early counters.
        assert_eq!(figure("RC_EARLY_COUNT") + 16, SUMS_AT + 0x150);
        assert_eq!(figure("RC_EARLY_COUNT") + 16 + 2 * 128, STATE_BYTES);
        assert_eq!((figure("RC_ARRIVAL_AT"), figure("RC_ARRIVAL_AT") + 8), (NORT_FLAGS_AT + 8, IC_ROOM_AT));
        #[cfg(feature = "monitors")]
        assert_eq!((figure("RC_SUMS_AT") + 8 * figure("RC_FRAMES")) as usize, room_ready::FRAMES);
        // icroom (switch bit 9): then the irradiance cache's room rays, a half word per entry, to the state's end; its
        // copy of the cells' layout and the camera's word as roomcells.hlsli and roommap.hlsli have them.
        // r85 (switch bit 13): then the primary probes' rooms, a half word per entry (iproom.hlsli, its own test).
        assert_eq!((NORT_FLAGS_AT + 16, IC_ROOM_AT + 2 * 32768, PRIMARY_ROOM_AT + 2 * 131072), (IC_ROOM_AT, PRIMARY_ROOM_AT, LOOK_AT));
        // r97 (switch bit 5): then what was seen in the openings, a record for each of their places, to the state's end.
        let openings = std::fs::read_to_string(set.join("openings.hlsli")).expect("openings.hlsli");
        for text in [format!("#define NORT_LOOK_AT {LOOK_AT:#x}u "), format!("#define NORT_LOOK_BYTES {}u ", LOOK_BYTES / places), format!("#define NORT_OPENINGS {places}u\n")] {
            assert_eq!(openings.matches(&text).count(), 1, "{text}");
        }
        // C3HUNT: and behind them the sums the first bytes had no room for, to the state's end.
        assert_eq!((LOOK_AT % 16, SUMS_AT, STATE_BYTES), (0, LOOK_AT + places * 48, SUMS_AT + SUMS_BYTES));
        // The settled daylight's word (r97, switch bit 7) is the head's free one, between the day gate and the cells in use.
        assert_eq!((figure("NORT_DAYGATE_ACC_AT") + 4, figure("RC_SETTLE_AT") + 4), (figure("RC_SETTLE_AT"), figure("RC_USED_AT")));
        let ic = std::fs::read_to_string(set.join("icroom.hlsli")).expect("icroom.hlsli");
        let ic_figure = |name: &str| {
            let text = ic.split(&format!("#define {name} ")).nth(1).expect(name).split_whitespace().next().expect(name);
            let digits = text.trim_end_matches('u');
            digits.strip_prefix("0x").map_or_else(|| digits.parse(), |h| u32::from_str_radix(h, 16)).expect(name)
        };
        assert_eq!(
            ["ICR_AT", "ICR_PROBES", "ICR_CELLS_AT", "ICR_CELL_BYTES", "ICR_CELLS", "ICR_SHIFT", "ICR_TRIES", "ICR_WALK", "ICR_TAIL_AT"].map(ic_figure),
            [IC_ROOM_AT, 32768, figure("RC_AT"), figure("RC_BYTES"), figure("RC_CELLS"), figure("RC_SHIFT"), figure("RC_TRIES"), figure("RC_WALK"), figure("RC_TAIL_AT")]
        );
        assert!(ic.contains("#define ICR_FACING 0.2f") && include.contains("#define RC_FACING 0.2f"));
        let map = std::fs::read_to_string(set.join("roommap.hlsli")).expect("roommap.hlsli");
        assert!(ic.contains("#define ICR_CAMERA_AT 0x1f8u") && map.contains("#define GI_CAMERA_ROOM_AT 0x1f8u"));
        for (theirs, ours) in [
            (
                "return 0x80000000u | (room << 14u) | ((u.x & 31u) << 9u) | ((u.y & 31u) << 4u) | (u.z & 15u);",
                "return 0x80000000u | (room << 14u) | ((u.x & 31u) << 9u) | ((u.y & 31u) << 4u) | (u.z & 15u);",
            ),
            (
                "{ return RC_AT + RC_BYTES * ((((key * 0x9e3779b1u) >> RC_SHIFT) + i) & (RC_CELLS - 1u)); }",
                "{ return ICR_CELLS_AT + ICR_CELL_BYTES * ((((key * 0x9e3779b1u) >> ICR_SHIFT) + i) & (ICR_CELLS - 1u)); }",
            ),
            ("uint4 p = gi_counts.Load4(at + 4u);", "uint pw = ICR_BUFFER.Load(at + 16u);"),
            ("if (((p.w & 15u) != 0u) && ((p.w & facing) != 0u))", "if (((pw & 15u) != 0u) && ((pw & facing) != 0u))"),
            ("uint facing = rc_sides(-d, RC_FACING) << 4u;", "float3 g = -d;"),
        ] {
            assert!(include.contains(theirs) && ic.contains(ours), "{theirs} / {ours}");
        }
        assert_eq!((figure("RC_DAY_AT") % 16, figure("RC_DAY_BYTES") % 16), (0, 0), "Load4 and Store4 on 16 bytes");
        assert_eq!(1 << (32 - figure("RC_SHIFT")), figure("RC_CELLS"));
        assert!(figure("RC_HEAD_AT") >= COUNTS_BYTES);
        // 34fb's seed (ghost57) reads the outside's light and the hold word by hand-copied offsets, and the day's share
        // by copied figures: they must stay where roomcells.hlsli keeps them.
        assert!(figure("RC_HOLD_AT") >= figure("RC_USED_AT") + 16 && figure("RC_HOLD_AT") + 4 <= figure("RC_AT"));
        assert!(include.contains("gi_counts.Store(RC_HOLD_AT, (f.hold ? 1u : 0u) | (f.cut ? 2u : 0u));"));
        assert!(include.contains("#define RC_DAY 0.04f") && include.contains("#define RC_NIGHT 0.5f"));
        let resolve = std::fs::read_to_string(set.join("34fb51b8a0312e82.compute.hlsl")).expect("the resolve");
        let (sky_a, sky_b, hold) = (figure("RC_HEAD_AT") + 8, figure("RC_HEAD_AT") + 16, figure("RC_HOLD_AT"));
        assert!(resolve.contains(&format!("gi_counts.Load({sky_a:#x}u), gi_counts.Load({sky_b:#x}u), gi_counts.Load({hold:#x}u)")));
        assert!(resolve.contains("#define NORT_SEED_DAY 0.04f") && resolve.contains("#define NORT_SEED_NIGHT 0.5f"));
        let roommap = std::fs::read_to_string(set.join("roommap.hlsli")).expect("the include");
        assert!(roommap.contains(&format!("{CAMERA_ROOM_AT:#x}u")));
    }

    /// C3NORT: the meter is read from a copy where meter.hlsli keeps it, and its line gives each
    /// mean by name, `-` where the pass had not run since the copy before.
    #[test]
    fn the_meter_is_read_where_the_shader_keeps_it() {
        let mut copy = vec![0u8; COUNTS_BYTES as usize];
        for k in 0..METER_FLOATS {
            copy[METER_AT + 4 * k..METER_AT + 4 * k + 4].copy_from_slice(&(k as f32 + 0.5).to_le_bytes());
        }
        copy[METER_AT + 44..METER_AT + 48].copy_from_slice(&7u32.to_le_bytes());
        let (reading, dispatches) = meter(&copy);
        assert_eq!((reading[0], reading[5], reading[10], dispatches), (0.5, 5.5, 10.5, 7));
        let mut other = reading;
        other[6..].copy_from_slice(&[10.0, 11.0, 12.0, 13.0, 14.0]);
        let (means, points) = meter_text(&[Some(reading), None, Some(other)]).expect("two readings");
        assert!(means.starts_with("room_bounce: 5.0000e-1 - 5.0000e-1; room_lit: 1.5000e0 - 1.5000e0; "), "{means}");
        assert!(means.ends_with("; store_scale: 5.5000e0 - 5.5000e0"), "{means}");
        assert_eq!(points, "10/11/12/13/14");
        assert_eq!(meter_text(&[None, None]), None);
        let set = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("shaders").join("replace-nort");
        let include = std::fs::read_to_string(set.join("meter.hlsli")).expect("the include");
        assert!(include.contains(&format!("#define NORT_METER_AT {METER_AT:#x}u")));
        assert!(include.contains("gi_counts.InterlockedAdd(NORT_METER_AT + 44u, 1u, o);"));
    }

    /// C3NORT: the line `openings`, alone or with others; the rooms' openings bind as a raw view at
    /// t244 space1 only where it is declared, and only b48d's file of the set has it.
    #[test]
    fn the_openings_are_declared_by_their_line() {
        let alone = inputs("openings # at t244\n").expect("the line alone");
        assert!(alone.openings && alone.inputs.is_empty() && alone.counts.is_none() && !alone.as_translation);
        assert!(!inputs("counts byte 0 u64 a\n").expect("counts alone").openings);
        let raw = Binding { kind: 4, space: ROOT_CBV_SPACE, lower: 244, upper: 244, structure: false };
        let mut h = host();
        with_openings(&mut h, false);
        assert!(!declared(&h, &raw, 244), "not declared without the line");
        with_openings(&mut h, true);
        with_openings(&mut h, true);
        assert_eq!(h.root_srvs.iter().filter(|s| **s == SLOT_OPENINGS).count(), 1);
        assert!(declared(&h, &raw, 244));
        assert!(!declared(&h, &Binding { kind: 3, ..raw }, 244), "no texture binds there");
        assert!(!is_input_slot(SLOT_OPENINGS) && !is_rtas_slot(SLOT_OPENINGS) && is_layer_slot(SLOT_OPENINGS));
        let set = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("shaders").join("replace-nort");
        let mut with = Vec::new();
        for e in std::fs::read_dir(&set).expect("the set").flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let Some(hash) = name.strip_suffix(".compute.inputs") else { continue };
            if inputs(&in_a_dev_build(&std::fs::read_to_string(e.path()).expect("the file"))).expect("it reads").openings {
                with.push(hash.to_owned());
            }
        }
        with.sort();
        // fx78: 06bb reads the openings too (bit 0's portal test); only b48d's binds step the tail (openings.rs).
        // icroom: b58e reads only the tail's origin (switch bit 9), which every reader's tail has.
        // r85: 3592 reads the list (switch bit 13, iproom.hlsli: a probe beyond an opening), camera-relative as the probes.
        assert_eq!(with, ["06bb6e728c7c99bf", "3592426e3e9142d8", "b48d48f8304e5bd3", "b58eb3ca6ee46427"]);
    }

    /// C3NORT: the counters' line says no copy landed yet as expected (INFO) in the buffer's
    /// first seconds and while a copy is in the air, a fault (WARN) after.
    #[test]
    fn the_first_copy_is_due_for_its_first_seconds() {
        let stuck = COPY_STUCK_MS;
        assert!(first_copy_due(1_000, 0, false, 0), "a buffer just made");
        assert!(first_copy_due(100_000, 99_000, false, 0), "made a second ago");
        assert!(first_copy_due(100_000, 0, true, 100_000 - stuck + 1), "a copy in the air");
        assert!(!first_copy_due(100_000, 0, true, 100_000 - stuck), "a copy in the air too long: lost");
        assert!(!first_copy_due(stuck, 0, false, 0), "an old buffer, nothing in the air");
    }

    /// An `.inputs` file of the sources as a dev build has it (`apps/larp/build.rs` `given`).
    pub(super) fn in_a_dev_build(text: &str) -> String {
        text.lines().map(|l| l.strip_prefix("dev ").unwrap_or(l)).collect::<Vec<_>>().join("\n")
    }

    /// C3HUNT: what the folder's own programs add to lies apart, with ray tracing on or off, in a dev build too: two files name one
    /// place only where they declare it alike, and none a place of the set without ray tracing. The bloom's two programs run in one
    /// frame and count each for itself.
    #[test]
    fn the_two_sets_count_apart() {
        let shaders = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("shaders");
        let blocks = |set: &str| -> Vec<(String, std::ops::Range<u32>, Vec<String>)> {
            let files = std::fs::read_dir(shaders.join(set)).expect("the set").flatten().map(|e| e.path());
            files
                .filter(|p| p.extension().is_some_and(|e| e == "inputs"))
                .flat_map(|p| {
                    let text = in_a_dev_build(&std::fs::read_to_string(&p).expect("the file"));
                    let counts = inputs(&text).unwrap_or_else(|e| panic!("{}: {e}", p.display())).counts;
                    let name = p.file_name().expect("a name").to_string_lossy().into_owned();
                    counts.iter().flat_map(Counts::blocks).map(|c| (name.clone(), c.bytes(), c.names.clone())).collect::<Vec<_>>()
                })
                .collect()
        };
        let (own, nort) = (blocks("replace"), blocks("replace-nort"));
        let over = |a: &std::ops::Range<u32>, b: &std::ops::Range<u32>| a.start < b.end && b.start < a.end;
        for (i, (file, at, names)) in own.iter().enumerate() {
            for (other, place, theirs) in &own[i + 1..] {
                assert!(!over(at, place) || (at == place && names == theirs), "{file} {at:?} against {other} {place:?}");
            }
            for (other, place, _) in &nort {
                assert!(!over(at, place), "{file} {at:?} against {other}'s {place:?} without ray tracing");
            }
        }
        let bloom = |hash: &str| own.iter().filter(|b| b.0.starts_with(hash)).map(|b| (b.1.clone(), b.2.join(" "))).collect::<Vec<_>>();
        assert_eq!(bloom("93cbd0fbe56c13e3"), [(0x630..0x638, "bloom_held".to_owned())]);
        assert_eq!(bloom("84cab312955c0693"), [(SUMS_AT..SUMS_AT + 8, "bloom_held_mask".to_owned())]);
        assert_eq!(own.iter().filter(|b| b.1.start == SUMS_AT + 16).count(), 5, "the lamps' traces, one place: {own:?}");
    }

    /// C3HUNT: a dev build's own files stand in the place of the folder's of the same names.
    #[cfg(feature = "monitors")]
    #[test]
    fn a_dev_build_runs_what_was_made_for_it() {
        let exe = std::env::current_exe().expect("the test's path");
        let dir = exe.parent().expect("its folder").join(format!("c3hunt-dev-set-test-{}", std::process::id()));
        let (set, dev) = (dir.join("set"), dir.join("set-dev"));
        let mut paths = vec![set.join("a.dxil"), set.join("b.dxil")];
        with_dev(&set, &mut paths);
        assert_eq!(paths.len(), 2, "no folder of its own");
        std::fs::create_dir_all(&dev).expect("made");
        for name in ["a.dxil", "a.inputs"] {
            std::fs::write(dev.join(name), "").expect("written");
        }
        with_dev(&set, &mut paths);
        paths.sort();
        std::fs::remove_dir_all(&dir).ok();
        assert_eq!(paths, [set.join("b.dxil"), dev.join("a.dxil"), dev.join("a.inputs")]);
    }

    /// C3NORT: what a `counts` or `check` line is refused for, each with why.
    #[test]
    fn counts_are_refused_with_why() {
        let long = format!("counts byte 0 u64 {}", (0..33).map(|i| format!("c{i}")).collect::<Vec<_>>().join(" "));
        // Two sums from the buffer's last 8 bytes: the second past its end, wherever the end lies.
        let past = format!("counts byte {:#x} u64 a b", COUNTS_BYTES - 8);
        // C3HUNT: and so with those behind the state, which itself takes none.
        let end = format!("counts byte {:#x} u64 a b", SUMS_AT + SUMS_BYTES - 8);
        let state = format!("counts byte {:#x} u64 a b", SUMS_AT - 8);
        assert_eq!(inputs(&format!("counts byte {SUMS_AT:#x} u64 a")).expect("it reads").counts.expect("counts").copied(), Some(COUNTS_BYTES as usize));
        for (text, says) in [
            (end.as_str(), "past the counters' buffer"),
            (state.as_str(), "past the counters' buffer"),
            ("counts byte 0x4 u64 a", "not a multiple of 8"),
            ("counts byte zz u64 a", "is not hex"),
            ("counts byte 0 u64", "0 counters named"),
            (long.as_str(), "33 counters named"),
            (past.as_str(), "past the counters' buffer"),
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
            ("# nothing", "declares no input, no counts, no views and no openings line"),
        ] {
            let why = inputs(text).expect_err(text);
            assert!(why.contains(says), "{text:?}: {why:?} does not say {says:?}");
        }
    }

    /// C3NORT, on the card: a program compiled as the set is (dxc, `cs_6_6`), adding its
    /// wave's sums with 64-bit atomics at u252 space1 as gi.hlsli's `gi_count` does, bound as the
    /// layer binds a counting replacement (a root UAV of a buffer in the card's memory), lands its
    /// sums where the 30 s line reads them ([`sums`] of a copy read back as the layer records it,
    /// [`record_copy`], each copy an early and a late slot of its own pair), past 32 bits too; the
    /// bytes before its block stay 0 (the buffer zeroed when made), and the checks come out as
    /// their sums say.
    #[test]
    fn a_replacements_counter_adds_land_in_its_sums() {
        use crate::ported::testcard::Card;
        use windows::Win32::Graphics::Direct3D12::*;
        let c = inputs(
            "counts byte 0x40 u64 threads even high\nmore byte 0x9b7d8 u64 behind\ncheck even <= threads\ncheck threads <= even\n",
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
                 uint64_t o; counts.InterlockedAdd64(0x9b7d8u, v[0], o);\n\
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
        // As the layer makes them (`counts_address`): the buffer committed in the card's memory
        // (zeroed when made), a readback buffer of two slots.
        let made = |heap: D3D12_HEAP_TYPE, size: u64, flags, state| {
            let mut made: Option<ID3D12Resource> = None;
            // SAFETY: a plain creation.
            unsafe {
                device.CreateCommittedResource(
                    &D3D12_HEAP_PROPERTIES { Type: heap, ..Default::default() },
                    D3D12_HEAP_FLAG_NONE,
                    &crate::ported::testcard::buffer_desc(size, flags),
                    state,
                    None,
                    &mut made,
                )
            }
            .expect("a buffer");
            made.expect("a buffer")
        };
        let buffer = made(
            D3D12_HEAP_TYPE_DEFAULT,
            u64::from(STATE_BYTES),
            D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
            D3D12_RESOURCE_STATE_COMMON,
        );
        let back =
            made(D3D12_HEAP_TYPE_READBACK, FLAGS_BACK_AT, D3D12_RESOURCE_FLAG_NONE, D3D12_RESOURCE_STATE_COPY_DEST);
        // SAFETY: a live buffer.
        let gpu = unsafe { buffer.GetGPUVirtualAddress() };
        const GROUPS: u64 = 256;
        let dispatch = |card: &Card, times: u32| {
            // SAFETY: an open list; everything it names lives until it ran.
            unsafe {
                let l = &card.list;
                l.SetComputeRootSignature(&root);
                l.SetPipelineState(&pso);
                l.SetComputeRootUnorderedAccessView(0, gpu);
                for _ in 0..times {
                    l.Dispatch(GROUPS as u32, 1, 1);
                }
            }
        };
        // A copy into pair 1 behind two dispatches, one into pair 0 behind a third, as the layer
        // records them behind a submission's lists (each pair: its early slot, then its late one).
        dispatch(&card, 2);
        record_copy(&card.list, &buffer, &back, 1);
        card.run();
        dispatch(&card, 1);
        record_copy(&card.list, &buffer, &back, 0);
        card.run();
        let mut mapped = std::ptr::null_mut();
        // SAFETY: a live readback buffer, its copies run.
        unsafe { back.Map(0, None, Some(&mut mapped)) }.expect("mapped");
        let data = mapped.cast::<u8>().cast_const();
        // SAFETY: the four slots lie inside the mapping.
        let slot = |s: usize| unsafe { data.add(s * SLOT_BYTES as usize) };
        let threads = 2 * GROUPS * 64;
        let third = 3 * GROUPS * 64;
        let (early, late) = (sums(slot(2), &c), sums(slot(3), &c));
        let before = Counts { byte: 0, names: (0..8).map(|i| i.to_string()).collect(), checks: Vec::new(), more: Vec::new() };
        let seen = format!(
            "slots 2, 3 {early:?} {late:?}, slots 0, 1 {:?} {:?}, before the block {:?}",
            sums(slot(0), &c),
            sums(slot(1), &c),
            sums(slot(3), &before)
        );
        assert_eq!(early, [threads, threads / 2, threads << 32], "the first copy's early slot (2): {seen}");
        assert_eq!(late, early, "the first copy's late slot (3), nothing added between: {seen}");
        for s in [0, 1] {
            assert_eq!(sums(slot(s), &c), [third, third / 2, third << 32], "the second copy, pair 0, slot {s}: {seen}");
        }
        for s in 0..4 {
            assert_eq!(sums(slot(s), &before), [0; 8], "the bytes before the block, slot {s}: {seen}");
        }
        // C3HUNT: and what lies behind the state, in the same copies.
        assert_eq!([0, 1, 2, 3].map(|s| sums(slot(s), &c.more[0])[0]), [third, third, threads, threads]);
        let (text, checks, passed) = sums_text(&c, &early, &late);
        assert_eq!(text, format!("threads={threads} even={} high={}", threads / 2, threads << 32));
        assert!(!passed);
        assert_eq!(
            checks,
            format!("even <= threads: passed ({} <= {threads}), threads <= even: FAILED ({threads} > {})", threads / 2, threads / 2)
        );
        // SAFETY: mapped above.
        unsafe { back.Unmap(0, None) };
        drop(buffer);
    }

    /// The compiler `apps/larp/build.rs` takes: the one `DXC` names (`probes/Build.ps1` sets it), else
    /// the newest of the Windows Kits.
    pub(super) fn dxc_exe() -> PathBuf {
        let dxc = std::env::var_os("DXC").filter(|d| !d.is_empty()).map(PathBuf::from).or_else(|| {
            let kits = PathBuf::from(std::env::var_os("ProgramFiles(x86)").unwrap_or_default()).join(r"Windows Kits\10\bin");
            let mut found: Vec<PathBuf> = std::fs::read_dir(kits)
                .into_iter()
                .flatten()
                .flatten()
                .map(|v| v.path().join("x64").join("dxc.exe"))
                .filter(|e| e.is_file())
                .collect();
            found.sort();
            found.pop()
        });
        dxc.expect("dxc (DXC names it, or the Windows Kits have it)")
    }

    /// A compute program from HLSL as `apps/larp/build.rs` compiles the sets (dxc: `DXC`, else
    /// the newest of the Windows Kits; `cs_6_6`). Panics without a compiler.
    fn dxc_compute(source: &str) -> Vec<u8> {
        let dxc = dxc_exe();
        let exe = std::env::current_exe().expect("the test's path");
        // A folder of its own: tests of one process compile side by side.
        static MADE: AtomicU64 = AtomicU64::new(0);
        let n = MADE.fetch_add(1, Relaxed);
        let dir = exe.parent().expect("its folder").join(format!("c3nort-counts-test-{}-{n}", std::process::id()));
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

    /// C3NORT: an `.inputs` file with no container beside it is refused at the folder's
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

    /// C3NORT: a texture (a typed SRV) binds at an input's register only where its
    /// replacement declares that input, and nothing else binds there.
    #[test]
    fn an_input_binds_a_texture_at_its_register_only() {
        let mut h = host();
        let typed = |r: u32| Binding { kind: 3, space: ROOT_CBV_SPACE, lower: r, upper: r, structure: false };
        assert!(!declared(&h, &typed(240), 240), "not declared without the input");
        with_inputs(&mut h, &[input_from(0, &[1], 5, 0x40)]);
        assert!(declared(&h, &typed(240), 240));
        assert!(!declared(&h, &typed(241), 241), "another input is not declared");
        assert!(!declared(&h, &Binding { kind: 4, ..typed(240) }, 240), "a raw view does not bind there");
        assert!(!declared(&h, &typed(u32::from(SLOT_TABLES)), u32::from(SLOT_TABLES)), "a texture binds at inputs only");
        assert!(interface(&h).ends_with("; inputs t space1 [240]"), "{}", interface(&h));
    }

    /// C3NORT: an unordered view's words as a shader view's, per dimension.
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

    /// C3NORT, on the card: a source program writes a texel through an unordered view made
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

// C3NORT icroom (switch bit 9): the irradiance cache's rooms on the card (`shaders/replace-nort/icroom.hlsli`).
#[cfg(test)]
mod icroom_tests;

// C3NORT r85 (switch bits 10-13): the primary probes' rooms on the card (`shaders/replace-nort/iproom.hlsli`), and
// the other r85 bits by their text.
#[cfg(test)]
mod iproom_tests;

// C3HUNT: the bloom's first level by the rendered pixel's size (`shaders/replace/bloom_level.hlsli`).
#[cfg(test)]
mod bloom_tests;

// C3LIGHT: the final gather without a draw of its own for each pixel (`shaders/replace/final_gather.hlsli`).
#[cfg(test)]
mod gather_tests;

// C3HUNT: what a pixel of the lamps' shadows had in the last frame (`shaders/replace/lamp_history.hlsli`).
#[cfg(test)]
mod lamp_tests;

// C3HUNT: the resolve of the bounced light, whole: a memory still growing (`shaders/replace/34fb51b8a0312e82.compute.hlsl`).
#[cfg(test)]
mod resolve_tests;
