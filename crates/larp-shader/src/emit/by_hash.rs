//! Rules for single programs, keyed by hash: what the general forms cannot give a program, and
//! what in its console code justifies the exception. The title is never updated, so a program's
//! code never changes and a rule here is for good. A rule belongs here when only that program
//! needs it; what many programs need is a rule of the translation itself.
//!
//! Three kinds of rule, each with the key available where it is consulted:
//!
//! - Replaced code ([`CODE`]): a stretch of the program's GFX10 code is swapped for other
//!   GFX10 code before the program is decoded (a program may have several such stretches),
//!   on a host of 32-lane waves or on every host as the rule says ([`replace_code`],
//!   consulted from [`crate::native::NativeProgram::patched_code`], which every translation
//!   path builds its IR from). What follows – IR, structurisation, lowering – then treats the
//!   program like any other. The key is the length and FNV-1a of the code, the only bytes
//!   that path holds.
//! - Lowering rules ([`Rules`], [`TABLE`]): what the lowering does differently for the
//!   program ([`rules`], entered in `emit` for every form tried). The key is the first 8
//!   bytes of the BLAKE3 hash of the container's `DXIL` part (the console code and its stage
//!   data): the 16 hex digits whose first 8 the `translate` tool prints as `~code` beside a
//!   container's `#hash`.
//!
//! - Rules by the program's own hash ([`Rule`], [`WHOLE`], [`IDLE_LDS_READS`], and the
//!   lowering lists [`ALIKE`], [`HALF_WAVE_LDS`], [`BATCHED_LANE_READS`], [`COUNTED_VIEWS`],
//!   [`CHOSEN_SAMPLERS`], [`OWN_BARRIERS`], [`ORDERED_VIEWS`], [`EXCHANGED_ADDS`],
//!   [`STRIPPED_GONE`]): a
//!   form chosen for the program in `emit`, or a lowering detail ([`rule`], [`idle_lds_reads`],
//!   [`lowering`], [`stripped_gone`]: the lists' analyses are general, the lists say for which
//!   programs they are on). The key is the hash a program is known by ([`hash`]): the first 16 hex digits of the BLAKE3 of
//!   its container, which the saved shaders, the logs and the crash reports name it with.
//!
//! Containers that differ only around the code share either of the first two keys, so such a
//! rule holds for each of them; a rule of the third kind is for the one container.

use crate::dxbc::{Container, FourCC};
use crate::ir::Reg;

pub(in crate::emit) mod farcut; // C3LIGHT
pub(in crate::emit) mod leafcut; // C3LIGHT
pub(in crate::emit) mod sway; // C3LIGHT

/// A stretch of one program's code replaced by other code.
pub(crate) struct Code {
    /// The key: the length in bytes and the FNV-1a (64-bit) of the program's GFX10 code as
    /// stored, which is what is replaced. (Containers that differ only around the code share a
    /// rule.)
    pub len: usize,
    pub fnv: u64,
    /// The bytes replaced, `from..to`: `words`, then `s_nop` up to `to`.
    pub from: usize,
    pub to: usize,
    pub words: &'static [u32],
    /// Whether the rule holds on every host, or only on one of 32-lane waves (code that has
    /// no form there; a host with the console's waves runs the title's code as it is).
    pub every_host: bool,
}

/// The table.
pub(crate) const CODE: &[Code] = include!("by_hash/code.rs");

/// The replacement of CS_DefragHeap_ComputeRelocations' scan (0xcc..0x5dc), for the two builds
/// of the program in [`CODE`]: see the comment of the first.
const DEFRAG_SCAN: &[u32] = include!("by_hash/defrag_scan.rs");

const S_NOP: u32 = 0xBF80_0000;

/// C3LIGHT: the two passes that sort the screen's tiles for the sun's shadow by rays (0x67353810417f6c19 counts those of each
/// class, 0x4e9b58cc637d9272 writes them into the classes' lists; from LMB-Smoove 1.0.0 by way of Fidelity).
///
/// - A tile to trace has the class 22 + a level of 0 to 2, fewer rays the higher: `v_add_nc_u32 v, 22, v` becomes `v_mov_b32 v, 22`,
///   all rays always. A tile left to one ray for two, four or eight pixels keeps the others' old answers, and those stand still while
///   the leaves that cast the shadow move. `LARP_SUN_FULL_RATE=0`: the title's levels.
/// - A tile the rays shadow goes on to one of the title's further programs, near hair to one that draws the shadow maps over
///   the whole tile, as its rays meet no hair. Ours do (`apps/larp` `hair`): `v_and_b32 v, 0x8000, tile` takes no bit.
///   `LARP_HAIR_SUN_SHADOWS=off`: the title's choice, and no hair for the rays.
const SUN_TILES: [&[Code]; 2] = [
    &[
        Code { len: 4800, fnv: 0xf674_d57a_15df_1e2c, from: 0x248, to: 0x24c, words: &[0x7E06_0296], every_host: true },
        Code { len: 4544, fnv: 0x4fdb_e2f0_c8d3_ea21, from: 0x244, to: 0x248, words: &[0x7E0A_0296], every_host: true },
    ],
    &[
        Code { len: 4800, fnv: 0xf674_d57a_15df_1e2c, from: 0x17c, to: 0x184, words: &[0x3604_02FF, 0], every_host: true },
        Code { len: 4544, fnv: 0x4fdb_e2f0_c8d3_ea21, from: 0x178, to: 0x180, words: &[0x3608_06FF, 0], every_host: true },
    ],
];

/// [`SUN_TILES`] with those a switch leaves out empty.
fn sun_tiles() -> [&'static [Code]; 2] {
    static OFF: std::sync::OnceLock<[bool; 2]> = std::sync::OnceLock::new();
    let off = OFF.get_or_init(|| {
        ["LARP_SUN_FULL_RATE", "LARP_HAIR_SUN_SHADOWS"].map(|name| std::env::var(name).is_ok_and(|v| matches!(v.trim(), "0" | "off")))
    });
    std::array::from_fn(|i| if off[i] { &[][..] } else { SUN_TILES[i] })
}

/// The rules of [`CODE`] and [`SUN_TILES`] for a program's GFX10 code as stored, on this host, in the
/// tables' order: a program may have several, each a stretch of its own.
fn code_rules(code: &[u8]) -> impl Iterator<Item = &'static Code> {
    rules_of(code.len(), code_key(code), sun_tiles())
}

fn rules_of<const N: usize>(len: usize, fnv: u64, more: [&'static [Code]; N]) -> impl Iterator<Item = &'static Code> {
    CODE.iter()
        .chain(more.into_iter().flatten())
        .filter(|r| r.every_host || super::host_uses_wave32())
        .filter(move |r| r.len == len && r.fnv == fnv)
}

/// `code` (a program's GFX10 code as stored) with what [`CODE`] and [`SUN_TILES`] replace in that
/// program on this host.
pub(crate) fn replace_code(code: &mut [u8]) {
    let rules: Vec<&Code> = code_rules(code).collect();
    for rule in rules {
        put(code, rule);
    }
}

fn put(code: &mut [u8], rule: &Code) {
    let words = rule.words.iter().copied().chain(std::iter::repeat(S_NOP));
    for (at, word) in (rule.from..rule.to).step_by(4).zip(words) {
        code[at..at + 4].copy_from_slice(&word.to_le_bytes());
    }
}

/// The FNV-1a (64-bit) of a program's code as stored: with the code's length, the key of a
/// [`Code`] rule.
pub fn code_key(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

/// What is overridden for one program. The default overrides nothing.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Rules {
    /// `ds_swizzle_b32` gives 0 for a source lane outside EXEC, as the ISA has it (the
    /// instruction reads `thread_valid[j] ? data[j] : 0`), where every lane of the wave walks
    /// the code and EXEC is each lane's guard. Without the rule a swizzle reads whatever the
    /// source lane's register holds.
    pub swizzle_exec: bool,
    /// Registers whose values coming into a join over one of its edges the console never
    /// reads ([`Unread`]): the lowering takes those edges for dead (`Lower::live_edges`), so a
    /// value without a host form there stops nothing. The entry's comment says why no lane
    /// that comes that way reads them.
    pub unread: &'static [Unread],
}

/// Registers no lane carries to a read over one edge into a join: the join's and the
/// predecessor's block, each by the offset of its first instruction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Unread {
    pub join: usize,
    pub from: usize,
    pub regs: &'static [Reg],
}

/// (code hash, the saved container and the program's name, what is overridden).
const TABLE: &[(u64, &str, Rules)] = include!("by_hash/rules.rs");

/// The key of the program in `c`: see the module notes. None without a `DXIL` part.
fn key(c: &Container) -> Option<u64> {
    let code = c.part(FourCC::DXIL)?.data;
    let hash = blake3::hash(code);
    let mut first = [0u8; 8];
    first.copy_from_slice(&hash.as_bytes()[..8]);
    Some(u64::from_be_bytes(first))
}

/// The rules of the program in `c`.
pub(super) fn rules(c: &Container) -> Rules {
    let Some(key) = key(c) else {
        return Rules::default();
    };
    let Some(row) = TABLE.iter().find(|row| row.0 == key) else {
        return Rules::default();
    };
    row.2
}

thread_local! {
    /// The rules of the program being emitted on this thread ([`enter`]).
    static CURRENT: std::cell::Cell<Rules> =
        const { std::cell::Cell::new(Rules { swizzle_exec: false, unread: &[] }) };
}

/// Restores the rules that held before [`enter`] when dropped.
pub(super) struct Entered(Rules);

impl Drop for Entered {
    fn drop(&mut self) {
        CURRENT.set(self.0);
    }
}

/// Makes `rules` the current ones on this thread until the result is dropped: the lowering
/// reads them ([`current`]) for every form of the program it tries.
pub(super) fn enter(rules: Rules) -> Entered {
    Entered(CURRENT.replace(rules))
}

/// The rules of the program being emitted on this thread; none outside [`enter`].
pub(super) fn current() -> Rules {
    CURRENT.get()
}

thread_local! {
    /// The hash of the program being emitted on this thread ([`enter_hash`]).
    static HASH: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Restores the hash that held before [`enter_hash`] when dropped.
pub(super) struct EnteredHash(u64);

impl Drop for EnteredHash {
    fn drop(&mut self) {
        HASH.set(self.0);
    }
}

/// Makes `hash` ([`hash`]) the current program's on this thread until the result is dropped.
pub(super) fn enter_hash(hash: u64) -> EnteredHash {
    EnteredHash(HASH.replace(hash))
}

/// The hash of the program being emitted on this thread; 0 outside [`enter_hash`].
pub(super) fn current_hash() -> u64 {
    HASH.get()
}

/// What is done differently for a program.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Rule {
    /// A console wave64 compute program whose thread group is one console wave, on a host of
    /// 32-lane waves: the program as it is, with the per-lane branches around its cross-lane
    /// code taken by the whole console wave (`widen` in the parent module) and the two host
    /// waves exchanging through group memory – before the forms that leave skips out and
    /// before any approximate form. For a program whose wave is its unit of work (a tile, a probe):
    /// each half-wave on its own would compute half-tile results.
    WaveWide,
    /// A console wave64 compute program on a host of 32-lane waves: before any other form
    /// for such a host, the program as the console runs it with every thread carrying two
    /// console lanes (`lane_pairs` in the parent module). A host wave then is a whole console
    /// wave and gives the wave-wide values itself: no group barrier, no group memory but the
    /// dword the host waves count themselves with. The entry's comment names the wave-wide
    /// values and why each half-wave's own would be wrong.
    LanePairs,
    /// A console wave64 compute program whose thread group is one console wave, on a host of
    /// 32-lane waves: before any approximate form, the program as the console runs it. The
    /// per-lane branches around its wave-wide values are taken by the whole console wave
    /// (`widen` in the parent module, on the program with every skip left in), and the two
    /// host waves exchange those values through group memory. The entry's comment names the
    /// wave-wide values and why each half-wave's own would be wrong.
    ///
    /// Unlike [`Rule::WaveWide`] it is tried after the exact forms, with the resources
    /// (waterfall proofs) tracked on the per-lane form of the program and with the lowering's
    /// rules for console branches (`lower::with_console_branches`: lane loops kept whole in
    /// their regions, values made of scalars read without an exchange).
    ConsoleBranches,
    /// A console wave64 compute program whose thread group is one console wave, on a host of
    /// 32-lane waves: the program as it is, with the per-lane branches around its cross-lane
    /// code taken by the whole console wave (`widen` in the parent module) and the two host
    /// waves exchanging through group memory – before the forms that leave skips out and
    /// before any approximate form – and its first-lane reads of values made of scalars alone
    /// given as what each thread's scalars make (`lower::with_made`, `made`), with no
    /// exchange. For a program whose wave is its unit of work: each half-wave on its own would
    /// compute half-wave results.
    ///
    /// Not `emit`'s own wave-wide form, which starts from the program with its skips left
    /// out: there a wave with no lane in EXEC walks into loops the console never enters with
    /// EXEC empty, and a loop left by a VCC test (`s_cbranch_vccz` back while no lane's compare
    /// holds) never ends, since no lane's compare can hold. It runs to the iteration limit
    /// with every group barrier inside it, which is what stood on the card in four runs
    /// (`ptfx_CS_lightAtlas_Sprite`, 0x3898..0x612c, entered with the skip at 0x377c gone).
    WaveWideMade,
    /// A console wave64 compute program on a host of 32-lane waves whose only wave-wide values
    /// are the allocation idiom's (`lower::wave_local` proves it, or the rule does nothing):
    /// before any other form, each host wave as a wave of its own (`lower::with_local_waves`).
    /// Each host wave counts its own lanes and reserves its own slots with its own atomic add:
    /// no group barrier and no group memory but the dword the host waves count themselves with.
    /// For a program whose first form translates, with the two host waves exchanging lane masks
    /// and the reservation's base through group memory, and loses one host wave's slots on a
    /// host: the entry's comment says what was seen.
    LocalWaves,
}

const WHOLE: &[(u64, Rule)] = include!("by_hash/whole.rs");

/// Programs whose LDS reads stay inside the group's memory in the lanes outside EXEC
/// (`lower::with_idle_lds_reads`). Each of them runs on a host of 32-lane waves in a form that
/// leaves skips or early-outs out, so that every lane walks to the group barriers its LDS
/// accesses need; the lanes the console keeps out of a region then stand at its `ds_read`s
/// with whatever their address registers last held (the places of each program with its
/// entries).
// The same holds for every program that reads LDS under a guard; the rule is by hash only so
// that the other programs' translations stay as they are.
const IDLE_LDS_READS: &[u64] = include!("by_hash/idle_lds_reads.rs");

/// Whether the program in `c` is one of [`IDLE_LDS_READS`].
pub(super) fn idle_lds_reads(c: &Container) -> bool {
    idle_lds_reads_of(hash(c))
}

fn idle_lds_reads_of(h: u64) -> bool {
    IDLE_LDS_READS.contains(&h)
}

/// Programs that are one console wave per group and keep wave-uniform data in VGPRs: the
/// lowering asks [`super::alike`] what every lane of the console wave holds alike and which
/// blocks the wave reaches together, instead of the plainer `lower::lane_uniform` and
/// `lower::all_lane_blocks`. A first-lane read of a value alike in every lane is then the
/// lane's own value (no exchange), and a branch on such values is one the wave takes
/// together (the two host waves can meet behind it).
const ALIKE: &[u64] = include!("by_hash/alike.rs");

/// Programs whose LDS is read and written in one lane-branch region that only lanes of one
/// half of the console wave enter (`lower::lds_meetings` with the lane's number): one host wave
/// holds all of them, and the halves meet before and after the region.
const HALF_WAVE_LDS: &[u64] = include!("by_hash/half_wave_lds.rs");

/// Programs whose lane reads (`v_readlane_b32` at a lane of the other host wave, in a block
/// every lane runs) that stand together in one block share their two group barriers, one LDS
/// dword each (`Lower::lane_reads`).
const BATCHED_LANE_READS: &[u64] = include!("by_hash/batched_lane_reads.rs");

/// Programs that load a 4-dword buffer view from their table only to read its record count
/// (dword 2) as a number, and use the view for nothing else (`Lower::descriptor_data`): the
/// count is the host view's size over the stride of the program's used-resource entry, as for
/// a view an instruction uses.
const COUNTED_VIEWS: &[u64] = include!("by_hash/counted_views.rs");

/// Programs whose immediate sampler is one of two constants by the branch the wave took
/// (`Lower::chosen_samplers`): each constant gets a static sampler of its own, the sample is made
/// with each at the same place and coordinates, and each channel is taken from the sample of the
/// edge the wave came into the join by. The host has no sampler handle that control flow picks
/// (neither a phi nor a select of handles), so the program does not translate otherwise. What
/// the console code does, and the places of each program: with the entries.
const CHOSEN_SAMPLERS: &[u64] = include!("by_hash/chosen_samplers.rs");

/// Programs of several console waves per group, on a host of 32-lane waves, whose LDS needs no
/// barrier beyond the console's own when each host wave runs as a wave of its own (local waves,
/// `lower::with_local_waves`): between two of the console's `s_barrier`s, every LDS dword that
/// one lane writes and another lane reads is touched only by atomics, or by one lane alone. The
/// two host waves of a console wave then keep every order the program relies on without the
/// group barriers a console wave split in two otherwise gets before its LDS accesses
/// (`lower::lds_meetings`), and the wave-wide values are the allocation idiom's, whose
/// reservation may be an atomic add on a counter in LDS (`lower::wave_local`), shared by the
/// whole group as a buffer counter is by every group. These programs' local waves reserve no
/// exchange dwords. (The host waves' own count, `wave_base`, keeps its barrier in the prologue.)
///
/// The number is the LDS the program's own arrays take, in dwords (the console allocates in
/// 512-byte steps): the dword the host waves count themselves with (`wave_base`) goes after it,
/// inside the 32 KiB a host group may have. Every form of the program gets its LDS cut to that
/// number, so the program must not reach past it: say in the entry what bounds its addresses.
const OWN_BARRIERS: &[(u64, u32)] = include!("by_hash/own_barriers.rs");

/// Pixel programs whose unordered views are all rasterizer ordered on the console (its
/// primitive-ordered section, which waits for the earlier overlapping waves before it reads
/// and writes them): every UAV handle of the program is declared rasterizer ordered
/// (`Shader::heap_handle`). What in the console code shows which views the section orders:
/// with the entries.
const ORDERED_VIEWS: &[u64] = include!("by_hash/ordered_views.rs");

/// Compute programs whose LDS atomic adds (`ds_add_u32`, `ds_add_rtn_u32`) are emitted as a
/// compare-exchange loop on the dword (`lower::Lower::lds_exchanged_add`) instead of an
/// `atomicrmw add`: the same value stored, the same old value returned, for a host driver that
/// refuses the pipeline of the program with the atomic add. What the program adds and what
/// the driver refuses: with the entries.
const EXCHANGED_ADDS: &[u64] = include!("by_hash/exchanged_adds.rs");

/// The lowering details switched on for one program. The default switches nothing on.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Lowering {
    /// [`ALIKE`].
    pub alike: bool,
    /// [`HALF_WAVE_LDS`].
    pub halves: bool,
    /// [`BATCHED_LANE_READS`].
    pub batch: bool,
    /// [`COUNTED_VIEWS`].
    pub counted: bool,
    /// [`CHOSEN_SAMPLERS`].
    pub chosen_samplers: bool,
    /// [`OWN_BARRIERS`]: the dwords of LDS the program's own arrays take.
    pub own_barriers: Option<u32>,
    /// [`ORDERED_VIEWS`].
    pub ordered_views: bool,
    /// [`EXCHANGED_ADDS`].
    pub exchanged_adds: bool,
    /// [`ROUNDED_POINT_SAMPLES`].
    pub rounded_points: bool,
    /// [`BOUNDED_SCALAR_READS`].
    pub bounded_scalar_reads: bool,
    /// [`CUBE_ARRAYS`].
    pub cube_arrays: bool,
}

/// The lowering details of the program in `c`.
pub(super) fn lowering(c: &Container) -> Lowering {
    lowering_of(hash(c))
}

/// C3LMB, the three lists from larp-more-better v0.8.1 (GPL-3.0-or-later).
/// Programs whose samples of the console's 2D array dimension read a cube array (`lower`, `array_kind`): the code
/// works out a face and adds 8 times the slice. Read as a 2D array the sample gets nothing (black).
const CUBE_ARRAYS: &[u64] = include!("by_hash/cube_arrays.rs");
/// Programs whose point samples through an immediate sampler that rounds (truncation bit clear) move their
/// coordinates up by 1/512 of a texel, so NVIDIA's truncating sampler reads the texel the console rounds to.
const ROUNDED_POINT_SAMPLES: &[u64] = include!("by_hash/rounded_point_samples.rs");
/// Programs whose scalar buffer reads at a computed offset must stop at the title's view: each such entry is a slot
/// alone, so D3D12 gives zero past the view, as the console's range check does.
const BOUNDED_SCALAR_READS: &[u64] = include!("by_hash/bounded_scalar_reads.rs");

/// C4NAMED: programs that are translated with these passes ([`super::bitcode::opt`]) on top of the regular ones, as the card
/// has less work with them. Every pass of theirs is exact. `LARP_MORE_PASSES=0`: none.
const MORE_PASSES: &[(u64, u32)] = {
    use super::bitcode::opt::{MEETS, SHORT, STEPS, WHOLE};
    const MORE: u32 = MEETS | SHORT | STEPS | WHOLE;
    include!("by_hash/more_passes.rs")
};

/// The passes program `h` has on top of the regular ones.
pub(super) fn more_passes(h: u64) -> u32 {
    MORE_PASSES.iter().find(|e| e.0 == h && listed_on("LARP_MORE_PASSES")).map_or(0, |e| e.1)
}

/// A list's switch: `0` leaves the list out; the listed programs' keys take it ([`rules_for`]), no other's.
fn listed_on(name: &str) -> bool {
    std::env::var(name).ok().as_deref().map(str::trim) != Some("0")
}

/// C3LOOSE: color exports go to the declared targets in order (`super::color_output`); `LARP_TARGET_ORDER=0`: to
/// the target of the export's own number, as before. Only the programs with a gap among their targets differ, and
/// only their keys take it ([`rules_for`]).
pub(super) fn target_order() -> bool {
    listed_on("LARP_TARGET_ORDER")
}

fn lowering_of(h: u64) -> Lowering {
    Lowering {
        alike: ALIKE.contains(&h),
        halves: HALF_WAVE_LDS.contains(&h),
        batch: BATCHED_LANE_READS.contains(&h),
        counted: COUNTED_VIEWS.contains(&h),
        chosen_samplers: CHOSEN_SAMPLERS.contains(&h),
        own_barriers: OWN_BARRIERS.iter().find(|e| e.0 == h).map(|e| e.1),
        ordered_views: ORDERED_VIEWS.contains(&h),
        exchanged_adds: EXCHANGED_ADDS.contains(&h),
        rounded_points: ROUNDED_POINT_SAMPLES.contains(&h) && listed_on("LARP_ROUNDED_POINTS"),
        bounded_scalar_reads: BOUNDED_SCALAR_READS.contains(&h) && listed_on("LARP_BOUNDED_SCALAR_READS"),
        cube_arrays: CUBE_ARRAYS.contains(&h) && listed_on("LARP_CUBE_ARRAYS"),
    }
}

thread_local! {
    /// The lowering details of the program being emitted on this thread ([`enter_lowering`]).
    static LOWERING: std::cell::Cell<Lowering> =
        const { std::cell::Cell::new(Lowering {
            alike: false,
            halves: false,
            batch: false,
            counted: false,
            chosen_samplers: false,
            own_barriers: None,
            ordered_views: false,
            exchanged_adds: false,
            rounded_points: false,
            bounded_scalar_reads: false,
            cube_arrays: false,
        }) };
}

/// Restores the details that held before [`enter_lowering`] when dropped.
pub(super) struct EnteredLowering(Lowering);

impl Drop for EnteredLowering {
    fn drop(&mut self) {
        LOWERING.set(self.0);
    }
}

/// Makes `l` the current details on this thread until the result is dropped: the lowering
/// reads them ([`current_lowering`]) for every form of the program it tries.
pub(super) fn enter_lowering(l: Lowering) -> EnteredLowering {
    EnteredLowering(LOWERING.replace(l))
}

/// The lowering details of the program being emitted on this thread; none outside
/// [`enter_lowering`].
pub(super) fn current_lowering() -> Lowering {
    LOWERING.get()
}

/// Programs whose stripped forms (`ir::without_early_outs`, `ir::without_skips`, alone or under
/// the wave-wide branches) keep each `s_cbranch_execz` they leave out as a mark, and keep a wave
/// that has no lane left there from what the console does not run behind it (`ir::gone_on`,
/// `lower::Lower::gone`): at an early-out it ends; behind a skip it loads and stores nothing and
/// leaves every loop at its next test. What in the console code asks for it: with the entries.
///
/// Keyed by hash so that no other program reaches the code: CS_ClusterLightsWorldSpace
/// (d3e5b737ea7cc150), whose APPROXIMATE local-waves form also leaves early-outs out, chose
/// another form with it and stays as it was.
pub(super) const STRIPPED_GONE: &[u64] = include!("by_hash/stripped_gone.rs");

/// Whether the program in `c` is one of [`STRIPPED_GONE`].
pub(super) fn stripped_gone(c: &Container) -> bool {
    stripped_gone_of(hash(c))
}

fn stripped_gone_of(h: u64) -> bool {
    STRIPPED_GONE.contains(&h)
}

/// C4SECOND: whether program `h` reads its tables' constants only through the tables' lists
/// ([`super::HostShader::rooted`]): the sun's two tile programs, whose tiles went dark with their constants bound as root
/// constant buffers (PandaChanMan's report in Vodka, by way of Darner's 075bf172).
pub(super) fn reads_lists(h: u64) -> bool {
    matches!(h, 0x2f03_a2df_1050_3cef | 0x9991_e29f_eaa2_6e3e)
}

/// The hash `c` is known by, as a number (its 16 hex digits).
pub(super) fn hash(c: &Container) -> u64 {
    let h = blake3::hash(c.raw);
    u64::from_be_bytes(h.as_bytes()[..8].try_into().expect("8 bytes"))
}

/// The rule for the program in `c`, if it has one.
pub(super) fn rule(c: &Container) -> Option<Rule> {
    rule_of(hash(c))
}

fn rule_of(h: u64) -> Option<Rule> {
    WHOLE.iter().find(|e| e.0 == h).map(|e| e.1)
}

/// [`rules_for`] of a program no table names.
pub const NO_RULES: [u8; 32] = [0; 32];

/// The rules by hash that apply to the program in `container`, as one digest of their values
/// (not of their source text, so that a comment or the order of a table's entries changes
/// nothing): what each lookup above gives for it, the same lookups [`super::translate`]
/// consults, and the [`super::sites`] entry ([`super::sites::feed`]), each in a canonical
/// encoding behind a tag of its own; [`NO_RULES`] when none applies. The shader cache keys
/// each translation on it (`larp-gpu` `shader_cache`), and the tables' data files
/// (`by_hash/`, `sites/`) are not among the translator's sources ([`crate::sources`]): an
/// entry edited, added or removed changes the key of the programs it applies to and of no
/// other. What an entry's fields mean is this file's and the lowering's code, which are.
pub fn rules_for(container: &[u8]) -> [u8; 32] {
    let Ok(c) = Container::parse(container) else {
        return NO_RULES;
    };
    let h = hash(&c);
    let mut f = Feed(blake3::Hasher::new());
    let mut any = false;
    // [`CODE`] and [`SUN_TILES`], by the code of the program `translate` builds from
    // (`NativeProgram::patched_code`), on this host
    let program = super::translated_program(&c).ok();
    for rule in program.iter().flat_map(|p| code_rules(&p.code)) {
        let Code { len, fnv, from, to, words, every_host } = rule;
        f.u64(1);
        f.usize(*len);
        f.u64(*fnv);
        f.usize(*from);
        f.usize(*to);
        f.list(words, |f, &w| f.u32(w));
        f.bool(*every_host);
        any = true;
    }
    // [`TABLE`], by the code's key
    let r = rules(&c);
    if r != Rules::default() {
        let Rules { swizzle_exec, unread } = r;
        f.u64(2);
        f.bool(swizzle_exec);
        f.list(unread, |f, u| {
            let Unread { join, from, regs } = u;
            f.usize(*join);
            f.usize(*from);
            f.list(regs, |f, &r| f.reg(r));
        });
        any = true;
    }
    // [`WHOLE`]
    if let Some(rule) = rule_of(h) {
        f.u64(3);
        f.u64(match rule {
            Rule::WaveWide => 0,
            Rule::LanePairs => 1,
            Rule::ConsoleBranches => 2,
            Rule::WaveWideMade => 3,
            Rule::LocalWaves => 4,
        });
        any = true;
    }
    // the lowering lists
    let l = lowering_of(h);
    if l != Lowering::default() {
        let Lowering {
            alike,
            halves,
            batch,
            counted,
            chosen_samplers,
            own_barriers,
            ordered_views,
            exchanged_adds,
            rounded_points,
            bounded_scalar_reads,
            cube_arrays,
        } = l;
        f.u64(4);
        for on in [alike, halves, batch, counted, chosen_samplers] {
            f.bool(on);
        }
        match own_barriers {
            None => f.u64(0),
            Some(dwords) => {
                f.u64(1);
                f.u32(dwords);
            }
        }
        f.bool(ordered_views);
        f.bool(exchanged_adds);
        // (fed only when on: the other programs' keys stay as they were)
        if rounded_points {
            f.u64(9);
        }
        if bounded_scalar_reads {
            f.u64(10);
        }
        if cube_arrays {
            f.u64(40);
        }
        any = true;
    }
    if idle_lds_reads_of(h) {
        f.u64(5);
        any = true;
    }
    if stripped_gone_of(h) {
        f.u64(6);
        any = true;
    }
    // [`target_order`], where it changes the program
    if target_order() && super::targets_with_a_gap(&c) {
        f.u64(41);
        any = true;
    }
    let more = more_passes(h);
    if more != 0 {
        f.u64(42);
        f.u32(more);
        any = true;
    }
    // C3LIGHT: [`sway`], by the code it makes
    if let Some(p) = program.as_ref().filter(|p| sway::applied(p)) {
        f.u64(43);
        f.u64(p.vgprs.into());
        f.list(&p.code, |f, &b| f.u8(b));
        any = true;
    }
    // C3LIGHT: [`farcut`]
    let cuts = farcut::cuts(h);
    if !cuts.is_empty() {
        f.u64(44);
        f.list(cuts, |f, c| f.list(c, |f, &o| f.u64(o.into())));
        any = true;
    }
    // C3LIGHT: [`leafcut`]
    if let Some(at) = leafcut::product(h) {
        f.u64(45);
        f.u64(at.into());
        any = true;
    }
    // (tag 7)
    any |= super::sites::feed(h, &mut f);
    if any { *f.0.finalize().as_bytes() } else { NO_RULES }
}

/// The encoding [`rules_for`] digests: every number as 8 bytes little-endian, a list with its
/// length first, a choice by a number of its own.
pub(super) struct Feed(blake3::Hasher);

impl Feed {
    pub(super) fn u64(&mut self, v: u64) {
        self.0.update(&v.to_le_bytes());
    }

    pub(super) fn usize(&mut self, v: usize) {
        self.u64(v as u64);
    }

    pub(super) fn u32(&mut self, v: u32) {
        self.u64(u64::from(v));
    }

    pub(super) fn u8(&mut self, v: u8) {
        self.u64(u64::from(v));
    }

    pub(super) fn bool(&mut self, v: bool) {
        self.u64(u64::from(v));
    }

    pub(super) fn reg(&mut self, r: Reg) {
        match r {
            Reg::S(n) => {
                self.u64(0);
                self.u8(n);
            }
            Reg::Scc => self.u64(1),
            Reg::V(n) => {
                self.u64(2);
                self.u8(n);
            }
        }
    }

    pub(super) fn list<T>(&mut self, items: &[T], mut each: impl FnMut(&mut Self, &T)) {
        self.usize(items.len());
        for item in items {
            each(self, item);
        }
    }
}

#[cfg(test)]
mod lmb_tests {
    use super::*;

    #[test]
    fn the_ported_lists_name_their_programs_only() {
        assert_eq!((CUBE_ARRAYS.len(), ROUNDED_POINT_SAMPLES.len(), BOUNDED_SCALAR_READS.len()), (6, 1, 2));
        for &h in CUBE_ARRAYS {
            assert!(lowering_of(h).cube_arrays, "{h:016x}");
        }
        assert!(lowering_of(ROUNDED_POINT_SAMPLES[0]).rounded_points);
        assert!(BOUNDED_SCALAR_READS.iter().all(|&h| lowering_of(h).bounded_scalar_reads));
        let none = lowering_of(0);
        assert!(!none.cube_arrays && !none.rounded_points && !none.bounded_scalar_reads);
    }

    /// Both passes change together, each word is of the instruction it stands for, and only the class and the hair's bit change.
    #[test]
    fn c3light_the_sun_s_tiles_are_all_of_the_full_rate() {
        use crate::gfx10::decode;
        for (len, fnv, title) in [
            (4800, 0xf674_d57a_15df_1e2c, [(0x248, &[0x4A06_0696u32][..]), (0x17c, &[0x3604_02FF, 0x8000][..])]),
            (4544, 0x4fdb_e2f0_c8d3_ea21, [(0x244, &[0x4A0A_0A96][..]), (0x178, &[0x3608_06FF, 0x8000][..])]),
        ] {
            let mut code: Vec<u8> = S_NOP.to_le_bytes().repeat(len / 4);
            code[len - 4..].copy_from_slice(&0xBF81_0000u32.to_le_bytes()); // s_endpgm
            for (at, words) in title {
                code[at..at + words.len() * 4].copy_from_slice(&words.iter().flat_map(|w| w.to_le_bytes()).collect::<Vec<_>>());
            }
            let names = |code: &[u8]| {
                decode(code).unwrap().iter().filter_map(|i| i.name().filter(|n| n.starts_with("v_")).map(|n| (i.offset, n.to_owned()))).collect::<Vec<_>>()
            };
            let at = |name: &str, i: usize| (title[i].0, name.to_owned());
            assert_eq!(names(&code), [at("v_and_b32", 1), at("v_add_nc_u32", 0)]);
            let rules: Vec<_> = rules_of(len, fnv, SUN_TILES).collect();
            assert_eq!(rules.len(), 2);
            for rule in rules {
                put(&mut code, rule);
            }
            assert_eq!(names(&code), [at("v_and_b32", 1), at("v_mov_b32", 0)]);
        }
    }

    /// CS_Visibility's counts are bounded in the place of waits alone: the title's two instructions move up, nothing else goes.
    #[test]
    fn c3light_the_particles_visibility_has_bounded_loops() {
        use crate::gfx10::decode;
        let (len, fnv) = (1792, 0xab7f_5616_e2ee_8cca);
        let title = [
            (0x98, &[0xBF8C_C07F, 0x8102_BF25, 0x905E_8602][..]),
            (0x3a0, &[0xBF8C_3F73][..]),
            (0x418, &[0xBF8C_3F72][..]),
            (0x55c, &[0xBF8C_3F71][..]),
        ];
        let mut code: Vec<u8> = S_NOP.to_le_bytes().repeat(len / 4);
        code[len - 4..].copy_from_slice(&0xBF81_0000u32.to_le_bytes()); // s_endpgm
        for (at, words) in title {
            code[at..at + words.len() * 4].copy_from_slice(&words.iter().flat_map(|w: &u32| w.to_le_bytes()).collect::<Vec<_>>());
        }
        let rules: Vec<_> = rules_of(len, fnv, []).collect();
        assert_eq!(rules.len(), 5);
        for rule in rules {
            put(&mut code, rule);
        }
        let names: Vec<_> = decode(&code)
            .unwrap()
            .iter()
            .filter_map(|i| i.name().filter(|n| !matches!(*n, "s_nop" | "s_endpgm")).map(|n| (i.offset, n.to_owned())))
            .collect();
        let named = |at: usize, name: &str| (at, name.to_owned());
        assert_eq!(
            names,
            [
                named(0x98, "s_add_i32"),
                named(0x9c, "s_lshr_b32"),
                named(0xa0, "s_min_u32"),
                named(0x114, "s_min_u32"),
                named(0x3a0, "v_max_i32"),
                named(0x418, "v_max_i32"),
                named(0x55c, "v_max_i32"),
            ]
        );
    }

    #[test]
    fn c4named_more_passes_are_the_listed_programs_alone() {
        use crate::emit::bitcode::opt::{ALL, KNOWN};
        assert!(MORE_PASSES.is_sorted_by(|a, b| a.0 < b.0), "one entry a program, in order");
        assert!(MORE_PASSES.iter().all(|e| more_passes(e.0) == e.1 && e.1 & !KNOWN == 0 && e.1 & ALL == 0));
        assert_eq!((MORE_PASSES.len(), more_passes(0)), (13, 0));
    }
}
