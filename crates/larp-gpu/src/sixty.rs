//! C3SIXTY (ours, not the author's): where a title frame's time goes,
//! in one line every five seconds ("sixty: ..."), so that one run names what
//! bounds the frame rate. `docs/topics/core3-sixty-line.md` "The line".
//!
//! `LARP_SIXTY`: unset or 0 nothing (every hook below returns at once);
//! 1 the line; 2 the line and the sampler (below), which costs frame time.
//!
//! What the line holds, each part per frame over the line's window:
//! - the presents: their count, the times between them, and their sum
//!   against the window (a check);
//! - the processor time of every thread of the process by its role
//!   (`QueryThreadCycleTime`, read at each line): the title's threads by
//!   the function they were made to run ([`title_thread`], from the title's
//!   `CreateThread`), its update thread by its game tick ([`tick_begin`]),
//!   the layer's threads by their names, the D3D12 runtime's background
//!   threads ("D3D Background Thread N", made by `D3D12Core.dll`) by theirs,
//!   the rest as the host's; the process's own count
//!   (`QueryProcessCycleTime`) against the threads' sum (a check: threads
//!   that began and ended inside the window are the difference);
//! - the title's waits the layer sees: the frame throttle
//!   (`FUN_142474740`, the render thread's wait for the frame before's
//!   fence; hooked by `apps/larp` `sixty.rs`), Reflex's sleep and the game
//!   tick, the title's calls of `ExecuteCommandLists` and its present into
//!   the layer, its `Sleep` loops and its blocking waits
//!   (`WaitForSingleObject(Ex)`, `WaitForMultipleObjects`, served by
//!   `larp-hle` `waits.rs` while this is on) by thread role, with the
//!   places in the title that wait longest ([`title_wait`]); what a frame
//!   thread's window holds besides its work and its waits is its `rest`
//!   (ready but not running, or blocked inside the layer);
//! - the recording threads' work items (`FUN_1443c4370`, one handed-out
//!   list's recording; hooked by `apps/larp` `sixty.rs`, [`rec_item`]): how
//!   many, their wall time and processor time, and how long at least one
//!   ran (the recording's span of the frame);
//! - the layer's submission by stage (`crate::submitzones`'s places and
//!   stages, timed exclusively: a stage stops while a place inside it runs),
//!   on the title's submit thread, against its `ExecuteCommandLists` time (a
//!   check), and the layer's own D3D12 calls inside them;
//! - the layer's preparing of submissions and its waits for the card (the
//!   frame line's), and the card's clock: how long the card had nothing of
//!   ours queued (`crate::host`'s `CARD_CLOCK_US`), against the window;
//! - with `LARP_SIXTY=2`, the sampler: every 2 ms each of the frame threads
//!   (render, recording, submit, update) and the D3D12 background threads
//!   that ran since is stopped for its instruction pointer, and the
//!   processor time since the last look goes to the module it points into
//!   (title, the layer's executable, system DLLs, `D3D12Core`, NVIDIA's
//!   driver `nvwgf2umx`, NVIDIA's compiler `nvgpucomp64`, Streamline/NGX,
//!   other) and to the function there (the module's function table), the
//!   heaviest of which the line names (`hot_*`); a sample found parked in a
//!   system call is its own class, and where the frame threads stand (parked
//!   or ready) is named by the stub and its first title or larp callers,
//!   unwound from a copy of the stack (`park_*`, `parks_*`); the threads'
//!   kernel time (`kern`); the recording threads' heaviest blocks of larp's
//!   code (`line_rec`, named to source lines offline); a frame thread whose
//!   cycles did not grow while it was stopped and not in a system call
//!   stands `ready` (preempted, or a page in); a recording thread running
//!   in a system DLL is named with its callers (`sysc_rec`: who calls the
//!   heap's allocations);
//! - the recording's spans (round 4): their longest item a frame
//!   (`rec_long`) and its share of the span, its order and start in the
//!   span, the time one item ran alone (`rec_solo`) and the span's last
//!   lone stretch (`rec_tail`), the span were the items' wall spread evenly
//!   over the recording threads (`rec_even`); the cuts' own counters
//!   (`marks`, `marks_skipped`, `feed_n`, `feed_held`, `feed_mb`);
//! - `bound=`: the part at 85 % or more of the frame (inferred: that part
//!   holds it), else `chain` (the frame is a chain of waits between the
//!   parts); `largest=` the largest part either way; `card_title` the card
//!   idle while larp was not preparing either (waiting for the title's
//!   lists), `rec_span_share` the recording's span over the frame;
//! - `pso_*`: pipelines created in the window, a frame.
//!
//! Fix candidates (off unless set):
//! - `LARP_SIXTY_FLIGHTS=2|turns`: the throttle waits for the frame two
//!   before, not the one before ([`throttle_token`]);
//! - `LARP_SIXTY_BG=off|low|off-turns|low-turns`: the D3D12 runtime's
//!   background work, off (`ID3D12Device6::SetBackgroundProcessingMode`,
//!   `DISABLE_BACKGROUND_WORK`) or its threads at the lowest priority
//!   (lowered only, and given back their own); `-turns` every other four
//!   lines (20 s), for an A/B inside one run (the line's `bg=`);
//! - `LARP_SIXTY_CUTS=none|marks|feed|jobs|marks,feed,jobs|turns|passes:<s>,<s>,...`:
//!   cuts in larp's recording and what else a word of [`CUT_WORDS`] names;
//!   on without it: [`CUTS_DEFAULT`] ([`cuts_init`]); `turns` none, marks, feed, both, four lines each (needs
//!   `LARP_SIXTY`); `passes:` one state (`none`, or `marks`, `feed`, `jobs`
//!   joined by `+`) a bench pass, switched at
//!   the pass's first mark ([`bench_pass`]), so each state flies the same
//!   path (round 5). The line's `cuts=` (`mixed` when a pass began inside).
//! - by draw list (round 5, [`ItemKey`]): the spans' longest items
//!   (`rec_long_by`), the items that ended a span alone (`rec_last_by`),
//!   every item's wall (`rec_items_by`), as `title@<function>/<int>/<slot>`.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE, LocalFree};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentProcessId, GetCurrentThread, GetCurrentThreadId, GetThreadDescription, GetThreadId,
    OpenThread, THREAD_GET_CONTEXT, THREAD_QUERY_LIMITED_INFORMATION, THREAD_SET_LIMITED_INFORMATION, THREAD_SUSPEND_RESUME,
};
use windows_sys::Win32::System::WindowsProgramming::{QueryProcessCycleTime, QueryThreadCycleTime};

#[cfg(feature = "monitors")]
pub(crate) mod ask; // C3LIVE
mod critical; // C3BV
pub(crate) mod items; // C3LMB
pub mod jobs; // C3CPU
mod places; // C3LMB
mod tail; // C3LMB
pub use tail::{Note, note};

/// What `LARP_SIXTY` asks for: 0 nothing, 1 the line, 2 with the sampler.
pub fn on() -> u8 {
    static ON: OnceLock<u8> = OnceLock::new();
    *ON.get_or_init(|| {
        let level = std::env::var("LARP_SIXTY").ok().and_then(|v| v.trim().parse::<u8>().ok()).unwrap_or(0).min(2);
        if level > 0 {
            tracing::info!(
                level,
                flights = flights(),
                bg = %std::env::var("LARP_SIXTY_BG").unwrap_or_default(),
                "sixty: the frame's time by thread, wait and card every 5 s (LARP_SIXTY)"
            );
        }
        level
    })
}

/// `LARP_SIXTY_FLIGHTS`: `2` the throttle waits for the frame two before;
/// `turns` it does so every other [`TURN_S`] seconds, for an A/B inside one
/// run (the line says the share of its throttle calls made so,
/// `flights2_share`); else as the title has it.
pub fn flights() -> &'static str {
    static ON: OnceLock<&'static str> = OnceLock::new();
    ON.get_or_init(|| match std::env::var("LARP_SIXTY_FLIGHTS").as_deref().map(str::trim) {
        Ok("2") => "2",
        Ok("turns") => "turns",
        _ => "1",
    })
}

/// The length of a turn of `LARP_SIXTY_FLIGHTS=turns`.
const TURN_S: u64 = 20;

/// Whether the throttle waits for the frame two before now.
fn two_flights_now() -> bool {
    static START: OnceLock<Instant> = OnceLock::new();
    match flights() {
        "2" => true,
        "turns" => START.get_or_init(Instant::now).elapsed().as_secs() / TURN_S % 2 == 1,
        _ => false,
    }
}

/// What `LARP_SIXTY_BG` does to the D3D12 runtime's background threads.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Bg {
    /// As they are.
    Normal = 0,
    /// `SetBackgroundProcessingMode(DISABLE_BACKGROUND_WORK)`.
    Off = 1,
    /// Their threads at `THREAD_PRIORITY_LOWEST`.
    Low = 2,
}

/// `LARP_SIXTY_BG`: the state it asks for, and whether by turns.
fn bg_parse(text: &str) -> Option<(Bg, bool)> {
    match text.trim() {
        "off" => Some((Bg::Off, false)),
        "low" => Some((Bg::Low, false)),
        "off-turns" => Some((Bg::Off, true)),
        "low-turns" => Some((Bg::Low, true)),
        _ => None,
    }
}

fn bg() -> Option<(Bg, bool)> {
    static ON: OnceLock<Option<(Bg, bool)>> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("LARP_SIXTY_BG").ok().and_then(|t| bg_parse(&t)))
}

/// The lines of a turn of `LARP_SIXTY_BG=*-turns`: four, 20 s.
const BG_TURN_LINES: u64 = 4;

// C3SIXTY round 4: cuts in larp's recording, each a bit of `LARP_SIXTY_CUTS`.
/// A state of cuts, or one cut's bit (C4NATIVE: 128 bits, the first 64 being taken).
pub type Cuts = u128;

/// A marker only when the program changes (`HostList::note_program`).
pub const CUT_MARKS: Cuts = 1;
/// The fed heap's announcement copies its bytes with the feed's lock let
/// go (`crate::heapfeed::written`).
pub const CUT_FEED: Cuts = 2;
/// C3SIXTY round 11: the title's job workers run below normal priority
/// (lowered only; [`jobs_priorities`]). On a full machine (c3bench13/14:
/// 12.5-13 of 16 processors busy) the recording items stand off their
/// processors ~35 % of their wall while 15 job workers, two of them at the
/// title's priority 2 (core 2's C2REC), take the processors; the recording
/// threads run at the title's normal (c3bench15's census: 13 workers at 2,
/// one at 15, one at -2; the eight recording threads at 0). c3bench15 A B B
/// A: -3.35 ms avg a frame, all 9 warm segments faster (noise floor +1.25),
/// `rec_off` -57 ms. On by default (round 11); works without `LARP_SIXTY`
/// ([`jobs_install`]).
pub const CUT_JOBS: Cuts = 4;
/// C3DEFER: the title's list calls are translated on companion threads
/// of larp's, not on the title's recording threads (`crate::defer`). Off by
/// default: alone it doubles the frames over 100 ms on the 8-core bench PC
/// (c3help2, c3trim1); with [`CUT_CLOSE`] it gains under the noise (c3trim2).
pub const CUT_DEFER: Cuts = 8;
/// C3RUNS: the copy queue's runs are worked out by a sort of the
/// copies' destinations (`crate::host::copy_runs_sorted`, the same runs as
/// `copy_runs`; c3merge2: `copy_runs` 5.4-6.0 ms of the submit thread a
/// frame for ~11,000 heap copies). On by default: c3runs1 A B B A, `runs`
/// 5.4-5.8 -> 1.7 ms, submit busy -3.7 ms, the frame unchanged.
pub const CUT_RUNS: Cuts = 16;
/// C3HELP, C3TRIM: with [`CUT_DEFER`], a title thread that closes a
/// list runs the list's queued calls past a kept tail itself then
/// (`crate::defer::trim`), so long tails run on the eight recording threads
/// at once, not one list after another in the submission (c3help1:
/// submission drains of 30-90 ms with ~5,000 calls left). c3help2 (the
/// whole tail, no kept part): frames over 100 ms 3 against the off passes'
/// 8 and `defer` alone's 30, avg -2.2 ms against `defer`'s -6.9. c3trim1 (a
/// kept tail of 512 calls): 18 against off's 4 and `defer`'s 25, avg -4.9:
/// what the companions still run competes for a full processor (15.3-15.6
/// of 16 busy). Keeping none is the default tail (C3TRIM); off by default
/// with [`CUT_DEFER`] (c3trim2: avg -0.75 ms, inside the noise).
pub const CUT_CLOSE: Cuts = 32;
/// C3LONG: [`CUT_DEFER`] for the recording items that run long only
/// (the frame's critical item, c3paths1: the spans' longest item 17.8 ms a
/// frame, of it larp's bind 10.9): an item of [`LONG_US`] or more marks its
/// draw list's key, and the item with a marked key queues its list calls on
/// its thread's companion ([`defer_item`]); every other list records on the
/// title's thread as before, so one or two companions run, not eight on a
/// full processor (C3TRIM). c3long2: avg -6.86 ms, but the title's presents
/// alternate short/long as with `defer` alone (`runlog.py pacing`); on by
/// default with [`CUT_PACE`] (C3BEAT, c3beat1; docs/topics/core3-sixty.md
/// "Translation off the title's threads").
pub const CUT_LONG: Cuts = 64;
/// C3BEAT: the title's flip wait held on an even beat (`crate::pace`,
/// docs/topics/display.md "Even pacing"): the frames' pairs that deferral
/// makes uneven (C3LONG) shown at their mean. On by default with
/// [`CUT_LONG`] (c3beat1, [`CUTS_DEFAULT`]).
pub const CUT_PACE: Cuts = 128;
/// C3PICTURE: the beat held at the picture (`crate::picpace`): the present queue waits
/// before each picture's present until the even beat of the card's own arrivals (core 2's pacer
/// at the picture). What is shown follows the card: c3pm2 (PresentMon) showed `long+pace`'s real
/// frames changing 5.8-8.5 ms on screen against 3.3-4.4 without `long`, while the presents
/// reached the host evenly (c3even1); docs/topics/display.md "Even pacing". On by default
/// (c3pic3, on the present queue: avg -1.7 %, let-go change 0.7-2.9 ms against 4.4-14.4).
pub const CUT_PICTURE: Cuts = 256;
// The ports from DropItLikeItsHot (docs/topics/dropit-ports.md "What is in"): on by default but for
// `objplace`, `lean`, `sweep` and `waits` ([`CUTS_DEFAULT`]); `place` since C3BV, `rtwaits` since C4RTJOIN.
/// C3DROPIT: the heap pass made ahead of the frame on a thread of its own (`LARP_VIEW_PASS_AHEAD`, with its catch-up).
pub const CUT_PASS_AHEAD: Cuts = 1 << 9;
/// C3DROPIT: the heap pass's refreshes under one lock, held copies as one shared set (`LARP_FAST_HEAP_PASS`, `LARP_HEAP_HELD_SNAP`).
pub const CUT_QUICK: Cuts = 1 << 10;
/// C3DROPIT: small host copies from standing heaps, one maker a copy (`LARP_COPY_SLABS`, `LARP_ONE_MAKER`).
pub const CUT_SLABS: Cuts = 1 << 11;
/// C3DROPIT: buffer copies and heaps made before they are needed (`LARP_BUFFER_AHEAD`, `LARP_HEAP_AHEAD`).
pub const CUT_AHEAD: Cuts = 1 << 12;
/// C3DROPIT, C3BV: the fed heap written in place in card memory, with none of the feed's lock (`LARP_HEAP_DIRECT`,
/// bandaid's `LARP_REBAR_FED_HEAP`; buffer objects: [`CUT_OBJ_PLACE`]; docs/topics/bv-ports.md "The fed heap written in
/// place").
pub const CUT_PLACE: Cuts = 1 << 13;
/// C3DROPIT: the heaviest recording items that wait on nothing taken first (`LARP_SUBRENDER_LPT`).
pub const CUT_ORDER: Cuts = 1 << 14;
/// C3DROPIT: the title's render and recording threads, and their companions, at the job pools' priority (`LARP_RECORD_SIDE`).
pub const CUT_SIDE: Cuts = 1 << 15;
/// C3DROPIT: Windows' priority boost for waking threads kept on (`LARP_PRIORITY_BOOST=keep`).
pub const CUT_WAKE: Cuts = 1 << 16;
/// C3DROPIT: title threads flush denormal floats (`LARP_DENORMALS=flush`).
pub const CUT_DENORM: Cuts = 1 << 17;
/// C3DROPIT: a title join wakes job workers for work queued (`LARP_JOIN_WAKE`).
pub const CUT_JOIN: Cuts = 1 << 18;
/// C3DROPIT: binds and draw state not said twice (`LARP_BIND_FAST`, `LARP_DRAW_DEDUP`, `LARP_COPY_MEMO`).
pub const CUT_BIND: Cuts = 1 << 19;
/// C3DROPIT: lookups on the bind path without a shared lock (`LARP_CELL_CACHE`, `LARP_TEXTURE_AT_CACHE`, `LARP_OWNED_LOCKFREE` and others).
pub const CUT_LOCKS: Cuts = 1 << 20;
/// C3DROPIT: the feed's and the submission's bookkeeping made cheaper (`LARP_SUBMIT_LEAN`, `LARP_LAZY_TOUCH`, `LARP_HEAPFEED_WAIT`, `LARP_TRIM`).
pub const CUT_LEAN: Cuts = 1 << 21;
/// C3DROPIT: streamed data read, inflated, unpacked and detiled faster (`LARP_INFLATE`, `LARP_DSTORAGE_READERS`, `LARP_BCPACK_BC7`, `LARP_DETILE_LUT`).
pub const CUT_STREAM: Cuts = 1 << 22;
/// C3DROPIT: audio work made cheaper or moved off the title's audio thread (`LARP_DSP_REAL_FFT`, `LARP_DSP_THREAD`, `LARP_APU_WORKERS`, `LARP_XMA_POOL`).
pub const CUT_AUDIO: Cuts = 1 << 23;
/// C3DROPIT: streamed textures made ahead of their upload, their sizes remembered (`LARP_TEX_EARLY`, `LARP_TEXHEAP_FAST`).
pub const CUT_TEX: Cuts = 1 << 24;
/// C3DROPIT: idle copies let go behind the flights, no settle (`LARP_SWEEP_BEHIND`).
pub const CUT_SWEEP: Cuts = 1 << 25;
/// C3DROPIT: barriers between compute passes wait for compute only (`LARP_COMPUTE_CHAIN_TEX`, `LARP_SYNC_AFTER_COMPUTE`).
pub const CUT_WAITS: Cuts = 1 << 26;
/// C3DROPIT: ray-tracing builds wait for the stages involved only (`LARP_RT_ENHANCED_BARRIERS`, `LARP_RT_TOP_BATCH`).
pub const CUT_RTWAITS: Cuts = 1 << 27;
/// C3DROPIT: buffer objects written in place in card memory (`LARP_OBJECT_DIRECT`); their copies then take no slab.
pub const CUT_OBJ_PLACE: Cuts = 1 << 28;
/// C3READY: with [`CUT_JOBS`], the title's job workers run at normal priority, not below it (as
/// LarpCeption has them, docs/topics/dropit-ports.md "From LarpCeption"): still under the title's own.
pub const CUT_LEVEL: Cuts = 1 << 29;
/// C3READY: a recording thread passes over an item that still waits, and takes the heaviest one
/// that does not (`crate::itemorder::pop`; LarpCeption's `LARP_LPT_DYNAMIC_POP`).
pub const CUT_READY: Cuts = 1 << 30;
/// C3LMB: the parts after larp-more-better's processor work, and textures for the output's size
/// (`larp_hle::lmb`, docs/topics/lmb-ports.md).
pub const CUT_LMB: Cuts = 1 << 31;
/// C3BV: with [`CUT_LONG`], the marks go to the heaviest items and stay with them (`crate::weigh`): by age the
/// frame's first long item, lighting, lost its mark to later ones (c3lmb31: 30 % of the lines).
pub const CUT_WEIGH: Cuts = 1 << 32;
/// C3BV: the thread that runs lighting or the ray-tracing instances' item stands above the others while it
/// does (`crate::weigh`; bandaid's `LARP_LPT_BOOST`): time critical, the one level over [`CUT_SIDE`]'s.
pub const CUT_BOOST: Cuts = 1 << 33;
/// C3BV: a ray-tracing build's description read in whole windows, its sizes kept by its shape
/// (`crate::rt`; bandaid's `rt/opt.rs`).
pub const CUT_RTREAD: Cuts = 1 << 34;
/// C3BV: the clean gap between two taken buffers kept by the thread that asked (`crate::regions`; vodka's
/// `TakenGap`).
pub const CUT_GAP: Cuts = 1 << 35;
/// C3BV: a buffer's view of the title's binder written from its address, its shape's number kept by the
/// thread (`crate::descriptor`; bandaid's `placed_buffer`).
pub const CUT_BINDER: Cuts = 1 << 36;
/// C3BV: a table entry whose view needs nothing of the list but its slot is answered from one read of the
/// record (`crate::descriptor::stage`; bandaid's `LARP_PLAIN_VIEWS`).
pub const CUT_PLAIN: Cuts = 1 << 37;
/// C3BV: a list's answers for fed memory kept by span, not by address alone (`crate::draw`; vodka's memo).
pub const CUT_SPANS: Cuts = 1 << 38;
/// C3BV: only the changed blocks of a buffer object go up at its unlock (`crate::shadow`; bandaid's
/// `LARP_BUFOBJ_DIFF`).
pub const CUT_DIFF: Cuts = 1 << 39;
/// C3BV: a slot that never showed a registered texture does not take the registry's lock
/// (`crate::texevents`; vodka's `shown`).
pub const CUT_SLOTS: Cuts = 1 << 40;
/// C3BV: a queue's held work is let go without standing at another thread's pass (`crate::queue`; bandaid's
/// `LARP_OPT_RELEASE_HELD`).
pub const CUT_HELD: Cuts = 1 << 41;
/// C3BV: XMA sound: samples turned and copied in vectors, the packets walked once (`larp_formats::xma`;
/// vodka).
pub const CUT_XMA: Cuts = 1 << 42;
/// C3BV: the reverb's partitions summed four at a time (`larp_hle` `dsp`; vodka's `group`).
pub const CUT_REVERB: Cuts = 1 << 43;
/// C3BV: Opus packets that come again answered from what they gave (`larp_hle` `apu`; bandaid's
/// `LARP_OPUS_CACHE`).
pub const CUT_OPUS: Cuts = 1 << 44;
/// C3BV: the storage workers' source and intermediate buffers kept, not made and zeroed for each request
/// (`larp_hle` `dstorage`; both).
pub const CUT_SCRATCH: Cuts = 1 << 45;
/// C3BV: the driver compiles no shader again in the background (`crate::background`; bandaid's default).
pub const CUT_STILL: Cuts = 1 << 46;
/// C3BV: a lock for each of the title's global tables, not one for all (`apps/larp` `hooks`; bandaid's
/// `LARP_LOCK_SHARD`).
pub const CUT_BLOCKS: Cuts = 1 << 47;
/// C3BV: what a bind reads of a stage's translation is read beside the stage (`crate::pipeline::host::Near`;
/// after bandaid's `LARP_BIND_PLAN`).
pub const CUT_NEAR: Cuts = 1 << 48;
/// C3BV: the buffers a ray-tracing build uses once are used again (`crate::rt::spares`; bandaid's
/// `LARP_RT_TRANSIENT_POOL`).
pub const CUT_RTPOOL: Cuts = 1 << 49;
/// C3BV: the ports of bandaid's and vodka's that gain together, a part of
/// [`CUTS_DEFAULT`] (the word `bv`; `base` is the default without them), and
/// [`CUT_PLACE`], written in place without the feed's lock after bandaid.
/// Not [`CUT_BOOST`] and [`CUT_STILL`] (no gain: c3bv2, c3bv4).
pub const CUTS_BV: Cuts = CUT_PLACE
    | CUT_WEIGH
    | CUT_RTREAD
    | CUT_GAP
    | CUT_BINDER
    | CUT_PLAIN
    | CUT_SPANS
    | CUT_DIFF
    | CUT_SLOTS
    | CUT_HELD
    | CUT_XMA
    | CUT_REVERB
    | CUT_OPUS
    | CUT_SCRATCH
    | CUT_BLOCKS
    | CUT_NEAR
    | CUT_RTPOOL;
/// C3V9: the title's loop that writes a fed range's cache lines back is left out (`apps/larp` `heap_events`;
/// vodka 0.9's `LARP_SKIP_TITLE_CLWB`).
pub const CUT_CLWB: Cuts = 1 << 50;
/// C3V9: a streamed buffer's system copy read where it lies, not through the kernel (`crate::pieces`; vodka
/// 0.9's `LARP_PIECES_READ_IN_PLACE`).
pub const CUT_PIECES: Cuts = 1 << 51;
/// C3V9: a freed block of streamed memory stays committed for the next one of its size (`crate::pager`; after
/// vodka's `LARP_STREAM_KEEP_COMMIT`).
pub const CUT_WARM: Cuts = 1 << 52;
/// C3V9: a table entry's record is read once for all that ask it, and the staged entries ahead are fetched
/// (`crate::draw`; after vodka's `LARP_BIND_UNIFIED` and `LARP_STAND_PREFETCH`).
pub const CUT_ONCE: Cuts = 1 << 53;
/// C3V9: a depth texture that shaders read stays ready until a texture of the list is written (`crate::draw`;
/// vodka's `LARP_DEPTH_READ_STICKY`).
pub const CUT_DEPTH: Cuts = 1 << 54;
/// C3V9: a list keeps the command signature of its last indirect call and names the argument buffer without a
/// count of its own (`crate::draw`; vodka).
pub const CUT_SIG: Cuts = 1 << 55;
/// C3V9: at most [`crate::v09::readers`] storage workers at once (`larp_hle` `dstorage`; after vodka's
/// `LARP_DSTORAGE_TOPOLOGY_V2`).
pub const CUT_READERS: Cuts = 1 << 56;
/// C3V9: scratch chunks past the pool's room wait 90 frames for a taker, then go on a thread of their own
/// (`crate::host`; vodka's `Surplus`).
pub const CUT_SURPLUS: Cuts = 1 << 57;
/// C3CPU: a table entry of a buffer whose copy a list only holds is named in one place (`crate::draw`'s `plain`).
pub const CUT_HOLDS: Cuts = 1 << 58;
/// C3CPU: an announcement written in place waits for another only where their bytes meet, and for the bus not at
/// all (`crate::heapfeed`'s `place`).
pub const CUT_APART: Cuts = 1 << 59;
/// C3CPU: every table's words lie in one memory of the card's, written once a fill from the table's records alone, and
/// shaders read them there by their place (`crate::draw`'s `native`).
pub const CUT_NATIVE: Cuts = 1 << 60;
/// C4NATIVE: the counts of what is written in place are each thread's own, added up without a locked instruction
/// (`crate::heapfeed`'s `place`).
pub const CUT_TALLIES: Cuts = 1 << 61;
/// C4NATIVE: with [`CUT_NATIVE`], the words of the title's persistent tables too are found from their records alone and
/// stand until the title writes the table again (`crate::draw`'s `native`).
pub const CUT_PERSIST: Cuts = 1 << 62;
/// C4NATIVE: with [`CUT_NATIVE`], two kinds of entries that were left to the list are named without it: the null
/// constants, and constants outside the heap once a list (`crate::draw`'s `native`).
pub const CUT_REST: Cuts = 1 << 63;
/// C4STEPS: what a bind of a pipeline has to set lies in one run of memory, laid out once (`crate::draw`'s `steps`). Off:
/// no gain on eight cores (c4steps1).
pub const CUT_STEPS: Cuts = 1 << 64;
/// C4STEPS: the root arguments of the title's draws are taken from its recording context at once (`crate::titleroots`).
/// Off: no gain on eight cores (c4steps2).
pub const CUT_ROOTS: Cuts = 1 << 65;
/// C4STEPS: the frame's threads by role on the two halves of a processor with two third-level caches, by an ideal
/// processor each, or bound to their half (`crate::threadsides`). Off: they are for a processor not measured yet.
pub const CUT_SIDES: Cuts = 1 << 66;
pub const CUT_HALVES: Cuts = 1 << 67;
/// C4STEPS: what a dispatch of the title's needs taken from its context at once, as `roots` does for draws
/// (`crate::titleroots`). Off: no gain on eight cores (c4steps2).
pub const CUT_COMPUTE: Cuts = 1 << 68;
/// C4CARD: a recording thread stands at highest while it records a heavy list, and only then (`crate::weigh`): for
/// states without [`CUT_SIDE`], which holds all of them there. On by default in its place (c4group1).
pub const CUT_HEAVY: Cuts = 1 << 69;
/// C4SECOND: draws and dispatches run the second form of the title's programs where the run asks for one
/// (`LARP_SECOND_FORM`, `crate::pipeline::make::second`). Off: a run's comparison alone.
pub const CUT_SECOND: Cuts = 1 << 70;
/// C4ASYNC: with the title's compute lists on a host queue of their own, what the title's commands do on both
/// queues is ordered by its fences alone, and binds need not note what they read (`crate::queues::by_name`). Off: not
/// measured yet.
pub const CUT_BYTITLE: Cuts = 1 << 71;
/// C4RTJOIN: the bottom levels of the title's build calls that follow one another are built side by side, with one
/// wait behind the last (`crate::rt::join`).
pub const CUT_RTJOIN: Cuts = 1 << 72;
/// C3EHOOK: the camera's whole turn between two pictures in the title's motion data, past its limit of 220 degrees a second
/// too (`larp-hle` `fullturn.rs`; run c3ehook4: 22 % more of the finest detail at 500 degrees a second).
pub const CUT_FULLTURN: Cuts = 1 << 73;
/// C3EHOOK, as the next five: the top levels of a build call have their instance descriptions in one buffer (`crate::rt::record_call`).
pub const CUT_RTTOPS: Cuts = 1 << 74;
/// A bottom level that is updated keeps its decoded indices from its build (`crate::rt::kept`; needs `rtwaits`).
pub const CUT_RTKEEP: Cuts = 1 << 75;
/// An update that differs from the last one in its vertices' address alone takes the rest from it (`crate::rt::kept`;
/// needs `rtread`).
pub const CUT_RTSAME: Cuts = 1 << 76;
/// Counts the updates whose corners no program reads, and changes nothing (`crate::rt::kept`).
pub const CUT_RTSUNCOPY: Cuts = 1 << 77;
/// Of a prebuilt bottom level the title reads the header alone: no more is inflated (`larp-hle` `dstorage/bvhhead.rs`).
pub const CUT_BVHHEAD: Cuts = 1 << 78;
/// The heaviest item of a group goes first though its body once waited (`crate::itemorder`); [`CUT_READY`] takes such a one for ready.
pub const CUT_GROUPONCE: Cuts = 1 << 79;
/// C3HUNT: all heavy items of a group go first, heaviest first, not the heaviest alone (`crate::itemorder`; as [`CUT_GROUPONCE`] only while
/// [`CUT_ORDER`] and [`CUT_LMB`] with its part `group` are on). In a dev build with objects at twice the console's distance the scene of the
/// rays is not the heaviest of the picture's own group, was left at its place, the fifteenth, and ended the recording alone; in the release
/// runs on record it is the heaviest there too. `docs/topics/enginehook-ports.md` "The order of recording".
pub const CUT_GROUPALL: Cuts = 1 << 80;
/// C3V9: the speedups of vodka 0.9 (the word `v9`), a part of [`CUTS_DEFAULT`] but for [`CUT_SURPLUS`]: no chunk
/// was turned away in c3v9a, so it had nothing to do.
pub const CUTS_V9: Cuts =
    CUT_CLWB | CUT_PIECES | CUT_WARM | CUT_ONCE | CUT_DEPTH | CUT_SIG | CUT_READERS | CUT_SURPLUS;
/// Every cut there is.
const CUT_ALL: Cuts = (1 << CUT_WORDS.len()) - 1;
/// The cuts' words, in their bits' order.
const CUT_WORDS: [(&str, Cuts); 81] = [
    ("marks", CUT_MARKS),
    ("feed", CUT_FEED),
    ("jobs", CUT_JOBS),
    ("defer", CUT_DEFER),
    ("runs", CUT_RUNS),
    ("close", CUT_CLOSE),
    ("long", CUT_LONG),
    ("pace", CUT_PACE),
    ("picture", CUT_PICTURE),
    ("pass", CUT_PASS_AHEAD),
    ("quick", CUT_QUICK),
    ("slabs", CUT_SLABS),
    ("ahead", CUT_AHEAD),
    ("place", CUT_PLACE),
    ("order", CUT_ORDER),
    ("side", CUT_SIDE),
    ("wake", CUT_WAKE),
    ("denorm", CUT_DENORM),
    ("join", CUT_JOIN),
    ("bind", CUT_BIND),
    ("locks", CUT_LOCKS),
    ("lean", CUT_LEAN),
    ("stream", CUT_STREAM),
    ("audio", CUT_AUDIO),
    ("tex", CUT_TEX),
    ("sweep", CUT_SWEEP),
    ("waits", CUT_WAITS),
    ("rtwaits", CUT_RTWAITS),
    ("objplace", CUT_OBJ_PLACE),
    ("level", CUT_LEVEL),
    ("ready", CUT_READY),
    ("lmb", CUT_LMB),
    ("weigh", CUT_WEIGH),
    ("boost", CUT_BOOST),
    ("rtread", CUT_RTREAD),
    ("gap", CUT_GAP),
    ("binder", CUT_BINDER),
    ("plain", CUT_PLAIN),
    ("spans", CUT_SPANS),
    ("diff", CUT_DIFF),
    ("slots", CUT_SLOTS),
    ("held", CUT_HELD),
    ("xma", CUT_XMA),
    ("reverb", CUT_REVERB),
    ("opus", CUT_OPUS),
    ("scratch", CUT_SCRATCH),
    ("still", CUT_STILL),
    ("blocks", CUT_BLOCKS),
    ("near", CUT_NEAR),
    ("rtpool", CUT_RTPOOL),
    ("clwb", CUT_CLWB),
    ("pieces", CUT_PIECES),
    ("warm", CUT_WARM),
    ("once", CUT_ONCE),
    ("depth", CUT_DEPTH),
    ("sig", CUT_SIG),
    ("readers", CUT_READERS),
    ("surplus", CUT_SURPLUS),
    ("holds", CUT_HOLDS),
    ("apart", CUT_APART),
    ("native", CUT_NATIVE),
    ("tallies", CUT_TALLIES),
    ("persist", CUT_PERSIST),
    ("rest", CUT_REST),
    ("steps", CUT_STEPS),
    ("roots", CUT_ROOTS),
    ("sides", CUT_SIDES),
    ("halves", CUT_HALVES),
    ("compute", CUT_COMPUTE),
    ("heavy", CUT_HEAVY),
    ("second", CUT_SECOND),
    ("bytitle", CUT_BYTITLE),
    ("rtjoin", CUT_RTJOIN),
    ("fullturn", CUT_FULLTURN),
    ("rttops", CUT_RTTOPS),
    ("rtkeep", CUT_RTKEEP),
    ("rtsame", CUT_RTSAME),
    ("rtsuncopy", CUT_RTSUNCOPY),
    ("bvhhead", CUT_BVHHEAD),
    ("grouponce", CUT_GROUPONCE),
    ("groupall", CUT_GROUPALL),
];

/// A state of cuts by name: its words joined by `+` in [`CUT_WORDS`]'s
/// order, or `none`.
fn cut_name(bits: Cuts) -> &'static str {
    // (Each state named once and kept: a run names a few.)
    static NAMES: Mutex<BTreeMap<Cuts, &'static str>> = Mutex::new(BTreeMap::new());
    let bits = bits & CUT_ALL;
    NAMES.lock().unwrap_or_else(|e| e.into_inner()).entry(bits).or_insert_with(|| {
        let words: Vec<&str> = CUT_WORDS.iter().filter(|w| bits & w.1 != 0).map(|w| w.0).collect();
        if words.is_empty() { "none" } else { words.join("+").leak() }
    })
}

/// The bit of one cut's word (`none`: no bit).
fn cut_word(word: &str) -> Option<Cuts> {
    match word {
        "none" => return Some(0),
        // C3BV: a state reads `base` for the cuts on before the ports of C3BV, `bv` for those ports, and
        // `-word` takes one away ([`cut_bits`]).
        "base" => return Some(CUTS_DEFAULT & !CUTS_BV & !CUTS_V9),
        "bv" => return Some(CUTS_BV),
        // C3V9: `now` is the default, `v9` the ports of vodka 0.9.
        "now" => return Some(CUTS_DEFAULT),
        "v9" => return Some(CUTS_V9),
        _ => {}
    }
    CUT_WORDS.iter().find(|w| w.0 == word).map(|w| w.1)
}

/// What `LARP_SIXTY_CUTS` asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
enum CutsAsked {
    /// The same cuts for the whole run.
    Fixed(Cuts),
    /// None, marks, feed, both, four lines each, in turn (round 4; c3bench8:
    /// the turns fell on different spots, so they cannot be compared).
    Turns,
    /// C3SIXTY round 5: one state a bench pass, in the list's order (and
    /// again from its start past its end), switched at the pass's first
    /// segment mark ([`bench_pass`]): the same path flown under each.
    Passes(Vec<Cuts>),
    /// C3READY: one state a line (5 s) in a bench, the turn moved on by
    /// one each pass ([`window_state`]), so each stretch of the path is flown
    /// under every state: two like passes differ by 1.8 ms, the same two with
    /// their 5 s swapped by 0.6 (c3dropit2-4). Needs `LARP_SIXTY`.
    Windows(Vec<Cuts>),
}

/// One state of cuts: `none`, or `marks`, `feed`, `jobs` joined by `+`.
fn cut_bits(text: &str) -> Option<Cuts> {
    text.split('+').map(str::trim).try_fold(0, |bits, word| match word.strip_prefix('-') {
        Some(word) => Some(bits & !cut_word(word)?),
        None => Some(bits | cut_word(word)?),
    })
}

/// The default before the ports ([`CUTS_DEFAULT`]), since C3SIXTY round 6. c3bench9's
/// warm passes: the fourth (none) took 1.4 ms of avg frame more than the
/// mean of the second and third (marks+feed), 7 of 9 segments; 2.5 ms more
/// than the third in all 9. Round 11: with [`CUT_JOBS`] (c3bench15); C3RUNS:
/// with [`CUT_RUNS`] (c3runs1). Not [`CUT_DEFER`] (C3TRIM: c3trim2,
/// `defer+close` against these, three passes each: frames over 100 ms 10
/// against 11, avg -0.75 ms inside the noise -7.4..+1.5). C3BEAT: with
/// [`CUT_LONG`] and [`CUT_PACE`] together (c3beat1, two passes each against
/// these: avg -7.03 ms on all 3 segments, frames over 50 ms 319 against 551,
/// over 100 ms 5 against 3; the presents' change as even as without them,
/// where `long` alone alternates; shots clean). C3PICTURE: with [`CUT_PICTURE`]
/// (c3pic3, A B B A: avg 44.22 against 44.99 ms; c3pic2's shown change halved).
/// C3CPU: no more [`CUT_LONG`]: since the ports the tick's jobs set the frame and not the recording, and the companions
/// take processors from them (c3cpu4, states every 5 s: -1.91 +- 0.89 ms a frame without, p99 61.3 to 56.0, the median
/// change from frame to frame 3.25 to 2.23 ms). `docs/topics/core3-cpu.md`.
pub const CUTS_BASE: Cuts = CUT_MARKS | CUT_FEED | CUT_JOBS | CUT_RUNS | CUT_PACE | CUT_PICTURE;

/// The cuts without `LARP_SIXTY_CUTS`: [`CUTS_BASE`] and, C3DROPIT, the
/// ports that gain together: c3dropit4 (no frame generation, three passes
/// each) avg 45.99 against 54.01 ms, frames over 100 ms 5.0 against 18.4 a
/// minute; c3dropit3 (with it) the same way. Not [`CUT_SWEEP`] and [`CUT_WAITS`]
/// (no gain seen: c3dropit1-2), [`CUT_LEAN`] and
/// [`CUT_OBJ_PLACE`] (less to gain than a run can show). C3READY: [`CUT_LEVEL`], the job workers at
/// normal (c3ready1, states every 5 s: -1.75 ms a frame, all 6 passes); not
/// [`CUT_READY`] (+0.12 on top). C3BV: [`CUTS_BV`] (c3bv5, states every 5 s:
/// -3.13 ms a frame, 1.73 of it [`CUT_PLACE`], and p99 85.1 to 75.4). C3V9: [`CUTS_V9`] but [`CUT_SURPLUS`] (c3v9a,
/// states every 5 s: -1.09 +- 1.03 ms a frame, p99 72.0 to 66.3). C3CH3: not [`CUT_OPUS`]: it spares 3.5 % of one core
/// and pays with up to 32 packets decoded at once inside one mix (about 1 ms of its 5.3), in a play whose sound crackled.
/// C3CPU: [`CUT_HOLDS`] and [`CUT_APART`], and [`CUT_LONG`] no more (c3cpu15, states every 5 s, the three together:
/// -2.66 +- 1.31 ms a frame, p99 65.9 to 57.8). C4NATIVE: [`CUT_NATIVE`] with [`CUT_TALLIES`] (c4tables2, states every
/// 5 s: -1.28 +- 0.68 ms a frame, frames over 50 ms 59 to 24 a minute), and [`CUT_PERSIST`] with [`CUT_REST`] for the work
/// they spare (c4tables3: the table work of all threads 46.0 to 32.6 ms a frame; of the frame itself -0.77 +- 0.98, not shown).
/// C4CARD: [`CUT_HEAVY`] and no longer [`CUT_SIDE`] (c4group1, states every 5 s: -0.87 +- 0.43 ms a frame, p99 58.4 to 52.9).
/// C4RTJOIN: [`CUT_RTJOIN`] with [`CUT_RTWAITS`] (c4steps1, a state a pass: the card's ray-tracing builds 0.82 to 0.54 ms a
/// frame, -0.28 +- 0.02; of the frame itself +0.13 +- 0.49, not shown: the processor sets it).
/// C3EHOOK: [`CUT_GROUPONCE`] (c3ehook3, states every 5 s, night: -1.27 +- 0.63 ms a frame) and with it [`CUT_RTTOPS`],
/// [`CUT_RTKEEP`], [`CUT_RTSAME`] and [`CUT_BVHHEAD`] (all five -1.68 +- 0.60; by day, c3ehook2, -4.62 +- 1.39 downtown and
/// +0.23 +- 0.89 at suburbs-south; the four alone: not shown in the frame), and [`CUT_FULLTURN`] for the picture.
/// C3HUNT: [`CUT_GROUPALL`], for the dev build of run c3hunt25 (58.3 ms with objects at twice the distance, 42.7 at the console's); what
/// it gains is not measured, and not known at all for a release build.
pub const CUTS_DEFAULT: Cuts = CUTS_BASE
    | (CUTS_BV & !CUT_OPUS)
    | (CUTS_V9 & !CUT_SURPLUS)
    | CUT_LEVEL
    | CUT_LMB
    | CUT_PASS_AHEAD
    | CUT_QUICK
    | CUT_SLABS
    | CUT_AHEAD
    | CUT_ORDER
    | CUT_HEAVY
    | CUT_WAKE
    | CUT_HOLDS
    | CUT_APART
    | CUT_NATIVE
    | CUT_TALLIES
    | CUT_PERSIST
    | CUT_REST
    | CUT_RTWAITS
    | CUT_RTJOIN
    | CUT_DENORM
    | CUT_JOIN
    | CUT_BIND
    | CUT_LOCKS
    | CUT_STREAM
    | CUT_AUDIO
    | CUT_TEX
    | CUT_GROUPONCE
    | CUT_GROUPALL
    | CUT_RTTOPS
    | CUT_RTKEEP
    | CUT_RTSAME
    | CUT_BVHHEAD
    | CUT_FULLTURN;

/// `LARP_SIXTY_CUTS`: `none`, `marks`, `feed`, `marks,feed` (on for the
/// run), `turns`, or `passes:<state>,<state>,...` (each state `none`,
/// `marks`, `feed` or `marks+feed`). `None` for text it does not read.
fn cuts_parse(text: &str) -> Option<CutsAsked> {
    let text = text.trim();
    if text == "turns" {
        return Some(CutsAsked::Turns);
    }
    for (form, asked) in [("passes:", CutsAsked::Passes as fn(Vec<Cuts>) -> CutsAsked), ("windows:", CutsAsked::Windows)] {
        if let Some(list) = text.strip_prefix(form) {
            let states: Option<Vec<Cuts>> = list.split(',').map(str::trim).filter(|w| !w.is_empty()).map(cut_bits).collect();
            return states.filter(|s| !s.is_empty()).map(asked);
        }
    }
    let mut bits = 0;
    let mut words = 0;
    for word in text.split([',', '+', ' ']).map(str::trim).filter(|w| !w.is_empty()) {
        words += 1;
        bits = match word.strip_prefix('-') {
            Some(word) => bits & !cut_word(word)?,
            None => bits | cut_word(word)?,
        };
    }
    (words > 0).then_some(CutsAsked::Fixed(bits))
}

/// The cuts asked for: `LARP_SIXTY_CUTS`, else [`CUTS_DEFAULT`] for the run
/// (also for text it does not read, said by [`cuts_init`]).
fn cuts_asked() -> &'static CutsAsked {
    static ON: OnceLock<CutsAsked> = OnceLock::new();
    ON.get_or_init(|| {
        std::env::var("LARP_SIXTY_CUTS")
            .ok()
            .and_then(|t| cuts_parse(&t))
            .unwrap_or(CutsAsked::Fixed(CUTS_DEFAULT))
    })
}

/// C3DROPIT: whether the run has cut `bit` on in any pass: what a cut
/// needs that cannot go in while the title runs is made ready then, and its
/// line is written in every pass.
pub fn cut_asked(bit: Cuts) -> bool {
    match cuts_asked() {
        CutsAsked::Fixed(bits) => bits & bit != 0,
        CutsAsked::Turns => bit & (CUT_MARKS | CUT_FEED) != 0,
        CutsAsked::Passes(list) | CutsAsked::Windows(list) => list.iter().any(|bits| bits & bit != 0),
    }
}

/// C3SIXTY round 6: puts the cuts asked for on before the title runs
/// and says once which hold (`sixty: larp's recording cuts: ...`), with or
/// without `LARP_SIXTY` (`apps/larp`'s `sixty::install`).
pub fn cuts_init() {
    static SAID: std::sync::Once = std::sync::Once::new();
    SAID.call_once(|| {
        let asked = cuts_asked();
        CUTS_NOW.set(cuts_state(0, asked));
        crate::threadset::cuts_known(); // C3DROPIT
        crate::weigh::placed(); // C3BV
        crate::v09::placed(); // C3V9
        let set = std::env::var("LARP_SIXTY_CUTS").ok();
        let how = match (asked, &set) {
            (_, Some(t)) if cuts_parse(t).is_none() => format!("the default; LARP_SIXTY_CUTS={t:?} not read"),
            (_, None) => format!(
                "the default; LARP_SIXTY_CUTS=none for none, =base without those from bandaid and vodka, ={} without any port",
                cut_name(CUTS_BASE)
            ),
            (CutsAsked::Fixed(_), Some(_)) => "LARP_SIXTY_CUTS".to_owned(),
            (CutsAsked::Turns, Some(_)) => "LARP_SIXTY_CUTS=turns: none, marks, feed, both, 20 s each".to_owned(),
            (CutsAsked::Windows(list), Some(_)) => format!(
                "LARP_SIXTY_CUTS=windows: {} a line, in turns through a bench",
                list.iter().map(|&b| cut_name(b)).collect::<Vec<_>>().join(",")
            ),
            (CutsAsked::Passes(list), Some(_)) => format!(
                "LARP_SIXTY_CUTS=passes: {} a bench pass",
                list.iter().map(|&b| cut_name(b)).collect::<Vec<_>>().join(",")
            ),
        };
        tracing::info!("sixty: larp's recording cuts: {} ({how})", cut_name(CUTS_NOW.all()));
    });
}

/// The cuts for line `n` (from 0): fixed; with turns none, marks, feed,
/// both, each for [`BG_TURN_LINES`] lines (by passes: set by the passes,
/// [`bench_pass`]; the list's first here).
fn cuts_state(n: u64, asked: &CutsAsked) -> Cuts {
    match asked {
        CutsAsked::Fixed(bits) => *bits,
        CutsAsked::Turns => Cuts::from(n / BG_TURN_LINES % 4) & (CUT_MARKS | CUT_FEED),
        CutsAsked::Passes(list) | CutsAsked::Windows(list) => list[0],
    }
}

/// The cuts of bench pass `pass` (from 1) under `list`.
fn pass_state(list: &[Cuts], pass: u32) -> Cuts {
    list[(pass.max(1) as usize - 1) % list.len()]
}

/// The cuts of line `line` (from 0) of bench pass `pass` (from 1) under
/// `list`: in turn, each pass beginning one further on.
fn window_state(list: &[Cuts], pass: u32, line: u32) -> Cuts {
    list[(pass.max(1) as usize - 1 + line as usize) % list.len()]
}

/// The lines since the bench pass began ([`CutsAsked::Windows`]).
static CUT_WINDOW: AtomicU32 = AtomicU32::new(0);

/// The cuts on now as their bits (a bench's frame table).
pub(crate) fn cuts_now() -> Cuts {
    CUTS_NOW.all()
}

/// C3LIVE: the cuts changed while the title runs: `+word -word` those alone, `word,word` (as `LARP_SIXTY_CUTS`, one state)
/// these and no others; empty: as they are. The state after it. (One that is made ready at the start only when asked for
/// there, [`cut_asked`], does nothing here.) A dev build's alone.
#[cfg(feature = "monitors")]
pub fn live_cuts(text: &str) -> Result<String, String> {
    if !text.trim().is_empty() {
        let words = || text.split_whitespace();
        let bits = if words().all(|w| w.starts_with(['+', '-'])) {
            words().try_fold(cuts_now(), |all, w| {
                let bit = cut_word(&w[1..]).ok_or(format!("{w}: no such cut"))?;
                Ok::<Cuts, String>(if w.starts_with('+') { all | bit } else { all & !bit })
            })?
        } else {
            let Some(CutsAsked::Fixed(bits)) = cuts_parse(text) else { return Err(format!("{text}: not one state of cuts")) };
            bits
        };
        if CUTS_NOW.set(bits) != bits {
            CUTS_MIXED.store(true, Relaxed);
            crate::threadset::switched();
        }
        tracing::info!("sixty: cuts asked for live: {}", cut_name(bits));
    }
    Ok(cut_name(cuts_now()).to_owned())
}

/// Whether the cuts change at each line, and then whether the window under
/// way held another state too (a pass began in it).
pub(crate) fn cuts_by_window() -> Option<bool> {
    matches!(cuts_asked(), CutsAsked::Windows(_)).then(|| CUTS_MIXED.load(Relaxed))
}

/// The cuts on through the window under way ([`CUTS_DEFAULT`] until
/// [`cuts_init`] reads `LARP_SIXTY_CUTS`).
static CUTS_NOW: crate::apart::Apart<Now> = crate::apart::Apart(Now([
    AtomicU64::new(CUTS_DEFAULT as u64),
    AtomicU64::new((CUTS_DEFAULT >> 64) as u64),
]));

/// C4NATIVE: a state of cuts that every thread reads: its low and its high half. (A reader between the two stores of a
/// change sees half of it for that moment, as one that reads two cuts one after the other always could.)
struct Now([AtomicU64; 2]);

impl Now {
    /// Whether any cut of `bits` is on. (For a constant one load.)
    #[inline]
    fn has(&self, bits: Cuts) -> bool {
        let (low, high) = (bits as u64, (bits >> 64) as u64);
        low != 0 && self.0[0].load(Relaxed) & low != 0 || high != 0 && self.0[1].load(Relaxed) & high != 0
    }

    fn all(&self) -> Cuts {
        Cuts::from(self.0[0].load(Relaxed)) | Cuts::from(self.0[1].load(Relaxed)) << 64
    }

    /// `bits` from here on; the state before.
    fn set(&self, bits: Cuts) -> Cuts {
        let low = self.0[0].swap(bits as u64, Relaxed);
        Cuts::from(low) | Cuts::from(self.0[1].swap((bits >> 64) as u64, Relaxed)) << 64
    }

    /// `bits` where the state is `held` still.
    fn change(&self, held: Cuts, bits: Cuts) {
        for (k, half) in self.0.iter().enumerate() {
            let of = |bits: Cuts| (bits >> (64 * k)) as u64;
            let _ = half.compare_exchange(of(held), of(bits), Relaxed, Relaxed);
        }
    }
}
static CUT_LINES: AtomicU64 = AtomicU64::new(0);
/// The cuts changed inside the window under way (a pass began in it).
static CUTS_MIXED: AtomicBool = AtomicBool::new(false);
/// The bench pass whose cuts are on (0 before the first).
static CUT_PASS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// Tests: the cuts `bits` on too from now (never off again: the other tests
/// of the process run beside this one).
#[cfg(test)]
pub(crate) fn test_cuts(bits: Cuts) {
    test_asked();
    CUTS_NOW.0.0[0].fetch_or(bits as u64, Relaxed);
    CUTS_NOW.0.0[1].fetch_or((bits >> 64) as u64, Relaxed);
}

/// C3V9: tests run under the cuts `LARP_SIXTY_CUTS` names, so that the whole suite can be run with a port on and off.
#[cfg(test)]
fn test_asked() {
    static ASKED: std::sync::Once = std::sync::Once::new();
    ASKED.call_once(|| {
        if let Some(CutsAsked::Fixed(bits)) = std::env::var("LARP_SIXTY_CUTS").ok().and_then(|t| cuts_parse(&t)) {
            CUTS_NOW.set(bits);
        }
    });
}

/// Whether cut `bit` is on now (read on the recording path: one load).
#[inline]
pub fn cut(bit: Cuts) -> bool {
    #[cfg(test)]
    test_asked();
    CUTS_NOW.has(bit)
}

/// C3EHOOK: where a cut's state stands, for code of ours that the title runs: the byte, and the cut's bit in it.
pub fn cut_byte(bit: Cuts) -> (usize, u8) {
    let at = bit.trailing_zeros() as usize;
    (CUTS_NOW.0.0[at / 64].as_ptr() as usize + at % 64 / 8, 1 << (at % 8))
}

/// C3CPU: the bench's pass under way (0: none, or the benchmark is over), for `LARP_PCS_PASS`.
static BENCH_PASS: AtomicU32 = AtomicU32::new(0);

/// C4NATIVE: the bench's pass under way; 0 outside one.
pub(crate) fn bench_pass_now() -> u32 {
    BENCH_PASS.load(Relaxed)
}

/// C3CPU: a bench segment of pass `pass` begins that is flown (`flown`; a travel is not), or with pass 0 the
/// benchmark is over: the jobs' events are taken in one pass's flight ([`jobs::pass`]).
pub(crate) fn bench_flight(pass: u32, flown: bool) {
    if pass == 0 {
        BENCH_PASS.store(0, Relaxed);
    }
    jobs::pass(pass, flown);
}

/// C3SIXTY round 5: a bench segment of pass `pass` begins
/// (`crate::benchrun`, the trainer's `bench: segment <seq> <pass> ...`
/// mark). With `LARP_SIXTY_CUTS=passes:...` the pass's cuts go on at its
/// first mark (its travel), said in one line (`sixty: cuts for bench pass
/// <n>: <state>`, which runlog's `sixty-passes` reads).
pub fn bench_pass(pass: u32) {
    BENCH_PASS.store(pass, Relaxed); // C3CPU
    let asked = cuts_asked();
    let (CutsAsked::Passes(list) | CutsAsked::Windows(list)) = asked else { return };
    if CUT_PASS.swap(pass, Relaxed) == pass {
        return;
    }
    CUT_WINDOW.store(0, Relaxed);
    let bits = if matches!(asked, CutsAsked::Windows(_)) { window_state(list, pass, 0) } else { pass_state(list, pass) };
    if CUTS_NOW.set(bits) != bits {
        CUTS_MIXED.store(true, Relaxed);
    }
    let (jobs_low, _) = jobs_priorities(jobs_at(bits));
    crate::threadset::switched(); // C3DROPIT
    tracing::info!(
        "sixty: cuts for bench pass {pass}: {} (job workers lowered {jobs_low}{})",
        cut_name(bits),
        jobs_at(bits).map_or_else(String::new, |at| format!(" to {at}"))
    );
}

// Program markers of the draws set and passed over (`CUT_MARKS`), since
/// the last line.
static MARKS: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

/// A draw's program marker was set (or passed over by `CUT_MARKS`).
pub fn marked(skipped: bool) {
    if on() > 0 {
        MARKS[usize::from(skipped)].fetch_add(1, Relaxed);
    }
}

/// The fed heap's announcements since the last line: how many took the
/// feed's lock, the microseconds they held it, and the bytes they copied
/// (`crate::heapfeed::written`).
static FEED: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];

/// An announcement held the feed's lock `held_us` and copied `bytes`.
pub(crate) fn fed(held_us: u64, bytes: u64) {
    if on() > 0 {
        FEED[0].fetch_add(1, Relaxed);
        FEED[1].fetch_add(held_us, Relaxed);
        FEED[2].fetch_add(bytes, Relaxed);
    }
}

/// C3SIXTY round 7: the heap passes since the last line, summed
/// ([`HeapPass`]'s fields in its order, the pass count first).
static HEAP_PASS: [AtomicU64; HEAP_PASS_N] = [const { AtomicU64::new(0) }; HEAP_PASS_N];
const HEAP_PASS_N: usize = 26;
/// C3SIXTY round 9: the longest one heap pass since the last line (us).
static HEAP_PASS_MAX: AtomicU64 = AtomicU64::new(0);
/// C3SIXTY round 9: the TSC's cycles a second at the last line (a
/// heap pass turns its thread's cycles into time with it).
static HZ: crate::apart::Apart<AtomicU64> = crate::apart::Apart(AtomicU64::new(0));
/// C3SIXTY round 9: the whole machine's processor times at the last
/// line (`GetSystemTimes`, 100 ns: idle, kernel with idle, user).
static SYSTEM: Mutex<Option<[u64; 3]>> = Mutex::new(None);
/// C3SIXTY round 8: microseconds of heap passes outside any recording
/// item, by the item a pass ran in, and in the spans' longest items.
static HEAP_PASS_OUT: AtomicU64 = AtomicU64::new(0);
static HEAP_PASS_BY: Mutex<Option<HashMap<ItemKey, u64>>> = Mutex::new(None);
static HEAP_PASS_LONG: AtomicU64 = AtomicU64::new(0);

thread_local! {
    /// C3SIXTY round 8: the recording item this thread runs now, and
    /// the heap pass microseconds in it so far ([`rec_item`]).
    static ITEM_NOW: Cell<Option<ItemKey>> = const { Cell::new(None) };
    static PASS_IN_ITEM: Cell<u64> = const { Cell::new(0) };
    /// C3PATHS: the cycles of larp's binds (`crate::draw`'s `bind`)
    /// in the item this thread runs now.
    static BIND_IN_ITEM: Cell<u64> = const { Cell::new(0) };
}

/// C3PATHS: the bind's cycles in the spans' longest items, in
/// microseconds (`rec_long_bind`).
static LONG_BIND: AtomicU64 = AtomicU64::new(0);

/// C3PATHS: `cycles` of a bind (`crate::draw`) on this thread, counted
/// to the recording item it runs in (none outside one).
pub(crate) fn bind_cycles(cycles: u64) {
    if ITEM_NOW.get().is_some() {
        BIND_IN_ITEM.set(BIND_IN_ITEM.get() + cycles);
    }
}

/// C3SIXTY round 8: one heap pass (`crate::draw`'s `heap_buffers`),
/// microseconds unless named: the whole; naming its slots; looking at them
/// (of it: making the host slots, `mirror`, and finding their copies,
/// `find`); asking the copies' refreshes (`ask`); the thread's cycles over
/// the whole; slots looked at, copies asked; the slots named by why
/// (written, released, changed, all, swept); slots whose look found what was
/// kept (`same`); host slots the look made anew (`made`); copies only held
/// (the card's own); bytes asked. Round 9: of `mirror`, the looks that made
/// a host slot (`mirror_made_us`); makings of the view the slot was last
/// made of (`made_same`) and of a view the pass before made in any slot
/// (`made_seen`); of the look, the time its thread did not run (`off_us`:
/// per 32 slots the wall less the thread's cycles), the 32-slot blocks that
/// lost 200 us or more (`slices`), its moves between processors, and its
/// waits for a heap's lock over its slots' makings that another thread
/// held (`wait_us`, release builds).
#[derive(Default)]
pub(crate) struct HeapPass {
    pub us: u64,
    pub named_us: u64,
    pub look_us: u64,
    pub mirror_us: u64,
    pub find_us: u64,
    pub ask_us: u64,
    pub cycles: u64,
    pub slots: u64,
    pub copies: u64,
    pub why: [u64; 5],
    pub same: u64,
    pub made: u64,
    pub held: u64,
    pub bytes: u64,
    pub mirror_made_us: u64,
    pub made_same: u64,
    pub made_seen: u64,
    pub off_us: u64,
    pub slices: u64,
    pub moves: u64,
    pub wait_us: u64,
}

/// C3SIXTY round 9: the TSC's cycles a microsecond at the last line
/// (0 before the second).
pub(crate) fn cycles_per_us() -> f64 {
    HZ.load(Relaxed) as f64 / 1e6
}

/// C3SIXTY round 9: the processor this thread runs on now.
pub(crate) fn processor() -> u32 {
    // SAFETY: plain query.
    unsafe { windows_sys::Win32::System::Threading::GetCurrentProcessorNumber() }
}

/// The whole machine's processor time so far, 100 ns: idle, kernel (with idle), user.
pub(crate) fn system_times() -> Option<[u64; 3]> {
    use windows_sys::Win32::Foundation::FILETIME;
    let zero = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
    let (mut idle, mut kernel, mut user) = (zero, zero, zero);
    // SAFETY: three out values.
    let ok = unsafe { windows_sys::Win32::System::Threading::GetSystemTimes(&mut idle, &mut kernel, &mut user) } != 0;
    ok.then(|| [idle, kernel, user].map(|f| u64::from(f.dwHighDateTime) << 32 | u64::from(f.dwLowDateTime)))
}

/// C3SIXTY round 9: the whole machine's busy processors on average
/// since the last call (`GetSystemTimes`: kernel with idle plus user, less
/// idle, over the window), and how many processors there are; `None` at
/// the first call.
fn system_busy(window_s: f64) -> Option<(f64, u32)> {
    let now = system_times()?;
    let before = SYSTEM.lock().unwrap_or_else(|e| e.into_inner()).replace(now)?;
    let [idle, kernel, user] = [0, 1, 2].map(|i| now[i].saturating_sub(before[i]));
    let busy = (kernel + user).saturating_sub(idle) as f64 / 1e7;
    let processors = std::thread::available_parallelism().map_or(0, |n| n.get() as u32);
    (window_s > 0.0).then(|| (busy / window_s, processors))
}

/// This thread's cycles so far (a heap pass's processor time).
pub(crate) fn thread_cycles() -> u64 {
    my_cycles()
}

/// A heap pass, measured ([`HeapPass`]): summed for the line, by the
/// recording item it ran in (none: outside every item).
pub(crate) fn heap_pass(p: &HeapPass) {
    if on() == 0 {
        return;
    }
    let w = p.why;
    let values = [
        1, p.us, p.named_us, p.slots, p.copies, p.look_us, p.mirror_us, p.find_us, p.ask_us, p.cycles, w[0], w[1], w[2], w[3], w[4],
        p.same, p.made, p.held, p.bytes, p.mirror_made_us, p.made_same, p.made_seen, p.off_us, p.slices, p.moves, p.wait_us,
    ];
    HEAP_PASS_MAX.fetch_max(p.us, Relaxed);
    // C3DEFER hitches: a long pass, with its parts (which grew: the
    // look's processor time, its time off the processor, a heap lock).
    if p.us >= 15_000 {
        let per_us = cycles_per_us();
        let ms = |us: u64| us as f64 / 1e3;
        tracing::info!(
            "sixty: long heap pass ms={:.1} named={:.1} look={:.1} mirror={:.1} mirror_made={:.1} find={:.1} ask={:.1} cpu={} off={:.1} slices={} moves={} wait={:.1} slots={} copies={} made={} thread={}",
            ms(p.us),
            ms(p.named_us),
            ms(p.look_us),
            ms(p.mirror_us),
            ms(p.mirror_made_us),
            ms(p.find_us),
            ms(p.ask_us),
            if per_us > 0.0 { format!("{:.1}", p.cycles as f64 / per_us / 1e3) } else { "-".to_owned() },
            ms(p.off_us),
            p.slices,
            p.moves,
            ms(p.wait_us),
            p.slots,
            p.copies,
            p.made,
            std::thread::current().name().unwrap_or("title"),
        );
    }
    for (n, v) in HEAP_PASS.iter().zip(values) {
        n.fetch_add(v, Relaxed);
    }
    match ITEM_NOW.get() {
        Some(key) => {
            PASS_IN_ITEM.set(PASS_IN_ITEM.get() + p.us);
            add_by(HEAP_PASS_BY.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new), key, p.us);
        }
        None => {
            HEAP_PASS_OUT.fetch_add(p.us, Relaxed);
        }
    }
}

/// C3SIXTY round 8: where the heap passes ran since the last line:
/// outside items, by item, in the spans' longest items (us).
fn take_heap_where() -> (u64, HashMap<ItemKey, u64>, u64) {
    let by = HEAP_PASS_BY.lock().unwrap_or_else(|e| e.into_inner()).take().unwrap_or_default();
    (HEAP_PASS_OUT.swap(0, Relaxed), by, HEAP_PASS_LONG.swap(0, Relaxed))
}

/// At a line: the cuts the window just ended had, and the next window's set.
fn cuts_step() -> &'static str {
    let asked = cuts_asked();
    let held = CUTS_NOW.all();
    let n = CUT_LINES.fetch_add(1, Relaxed);
    // A pass's cuts went on inside the window: it held two states.
    let mixed = CUTS_MIXED.swap(false, Relaxed);
    match asked {
        // Set by the passes ([`bench_pass`]); the list's first before any
        // (exchanged, so a pass that began meanwhile keeps its own).
        CutsAsked::Passes(list) => {
            if CUT_PASS.load(Relaxed) == 0 {
                CUTS_NOW.change(held, list[0]);
            }
        }
        // C3READY: the pass's next turn.
        CutsAsked::Windows(list) if CUT_PASS.load(Relaxed) != 0 => {
            let line = CUT_WINDOW.fetch_add(1, Relaxed) + 1;
            CUTS_NOW.set(window_state(list, CUT_PASS.load(Relaxed), line));
        }
        // C3EHOOK: on since the start ([`cuts_init`]); what [`live_cuts`] changed since stays, which lasted a line at most.
        CutsAsked::Fixed(_) => {}
        _ => {
            CUTS_NOW.set(cuts_state(n, asked));
        }
    }
    if mixed { "mixed" } else { cut_name(held) }
}

/// The state for line `n` (counted from 0): with turns, the first four
/// lines as they are, the next four switched, and so on.
fn bg_state(n: u64, asked: (Bg, bool)) -> Bg {
    if !asked.1 || n / BG_TURN_LINES % 2 == 1 { asked.0 } else { Bg::Normal }
}

/// A thread's role.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(usize)]
pub enum Role {
    Unknown = 0,
    Render,
    Recording,
    Submit,
    Update,
    Jobs,
    TitleOther,
    Relay,
    Land,
    Pipelines,
    LarpOther,
    /// The D3D12 runtime's background threads.
    D3dBg,
    Host,
}
const ROLES: usize = 13;

/// The title's thread functions by their offset in its image (the title's
/// code, `docs/topics/title.md` "Threads and the frame"): the trampoline
/// every thread of `FUN_141ad0fd0` starts at, whose parameter's first word
/// is the function it runs.
const TRAMPOLINE: usize = 0x221_5ea0;
const ENTRIES: [(usize, Role); 4] = [
    // FUN_1423cefb0, made by FUN_1423ceed0: the render thread.
    (0x23c_efb0, Role::Render),
    // FUN_1443c4140, made by FUN_1443c38a0 (mask 0x1f00): the recording
    // threads (`Subrender:%02u`), the layer's added ones too.
    (0x43c_4140, Role::Recording),
    // FUN_14221c1f0: the job system's workers.
    (0x221_c1f0, Role::Jobs),
    // FUN_142481e90: the submit thread (lists, signals, presents).
    (0x248_1e90, Role::Submit),
];

/// The title's thin wrappers of `WaitForSingleObject` (the title's code):
/// a wait's place is the first title frame outside them.
/// FUN_1400569f0 (a semaphore's count of waits), FUN_144e7f340 (a pooled
/// semaphore's wait), FUN_140006180 (the job counter's wait),
/// FUN_1401784d0 (a tail jump).
const WAIT_WRAPPERS: [(u32, u32); 4] =
    [(0x5_69f0, 0x5_6a18), (0x4e7_f340, 0x4e7_f367), (0x6180, 0x62c0), (0x17_84d0, 0x17_84db)];

/// The title's image: base and length.
static TITLE: [AtomicUsize; 2] = [const { AtomicUsize::new(0) }; 2];

/// Threads whose role the layer was told: thread id to role and the title
/// function it runs (0: none).
static REGISTRY: Mutex<Option<HashMap<u32, (Role, usize)>>> = Mutex::new(None);
/// Changes of [`REGISTRY`], for the threads' cached roles.
static GENERATION: AtomicU64 = AtomicU64::new(1);

fn register(tid: u32, role: Role, entry: usize) {
    REGISTRY.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new).insert(tid, (role, entry));
    GENERATION.fetch_add(1, Relaxed);
}

fn registered(tid: u32) -> Option<(Role, usize)> {
    REGISTRY.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|r| r.get(&tid).copied())
}

/// C3DROPIT: every thread of the registry with its role (some may have
/// ended), for `crate::threadset`.
pub(crate) fn role_threads() -> Vec<(u32, Role)> {
    let registry = REGISTRY.lock().unwrap_or_else(|e| e.into_inner());
    registry.as_ref().map(|r| r.iter().map(|(&tid, r)| (tid, r.0)).collect()).unwrap_or_default()
}

/// C3ERRORS: thread `tid`'s role and title function, for a stall's
/// report (`crate::stall`).
pub(crate) fn role_of(tid: u32) -> Option<(Role, usize)> {
    registered(tid)
}

/// C3MAP: thread `tid`'s role as the lines name it (`comp` for a
/// `crate::defer` companion), for `crate::apitime`.
pub(crate) fn role_label(tid: u32) -> &'static str {
    if COMPANION_TIDS.lock().unwrap_or_else(|e| e.into_inner()).contains(&tid) {
        return "comp";
    }
    registered(tid).map_or("unknown", |r| role_name(r.0 as usize))
}

/// The length of the PE image at `base` (its optional header's size).
fn image_len(base: usize) -> usize {
    if base == 0 {
        return 0;
    }
    // SAFETY: a mapped PE image's headers.
    unsafe {
        let e_lfanew = (base as *const u8).add(0x3c).cast::<u32>().read_unaligned() as usize;
        (base as *const u8).add(e_lfanew + 0x50).cast::<u32>().read_unaligned() as usize
    }
}

/// The functions of the PE image at `base`: its exception directory's
/// (begin, end) offsets, sorted.
fn functions(base: usize) -> Vec<(u32, u32)> {
    if base == 0 {
        return Vec::new();
    }
    // SAFETY: a mapped PE32+ image's headers and its exception directory.
    unsafe {
        let at = |o: usize| (base as *const u8).add(o).cast::<u32>().read_unaligned();
        let pe = at(0x3c) as usize;
        // The optional header's data directories, entry 3 (exceptions).
        let (table, size) = (at(pe + 24 + 112 + 24) as usize, at(pe + 24 + 112 + 28) as usize);
        let mut out: Vec<(u32, u32)> =
            (0..size / 12).map(|i| (at(table + 12 * i), at(table + 12 * i + 4))).filter(|&(b, e)| b < e).collect();
        out.sort_unstable();
        out
    }
}

/// The function of `functions` that holds `rva`; for code outside every
/// entry (a leaf function) its 256-byte block, marked by bit 31.
fn function_of(functions: &[(u32, u32)], rva: u32) -> u32 {
    let i = functions.partition_point(|&(begin, _)| begin <= rva);
    match i.checked_sub(1).map(|i| functions[i]) {
        Some((begin, end)) if rva < end => begin,
        _ => (rva & !0xFF) | 0x8000_0000,
    }
}

/// The `line_rec` block of `rva` in function `function` ([`function_of`]):
/// its 32 bytes, but not before the function's start. C3SIXTY round 6:
/// c3bench9's "`write_fmt<Stderr>` 0.9-1.2 ms" was the block 0x509e20, whose
/// last 5 bytes are `larp_read_in_place`'s `rep movsb` (`safecopy.rs`,
/// 0x509e3b): runlog names a block by its first byte, which lay in the
/// function before. Nothing wrote to stderr.
fn block_of(rva: u32, function: u32) -> u32 {
    let block = rva & !0x1F;
    if function & 0x8000_0000 == 0 { block.max(function) } else { block }
}

/// C3SIXTY round 6: of `blocks` (cycles by (function, block)), the
/// `functions` functions with the most cycles (not those outside every
/// function, [`function_of`]), heaviest first, and each one's `each`
/// heaviest blocks: (function, block, cycles).
fn heaviest_blocks(blocks: &HashMap<(u32, u32), u64>, functions: usize, each: usize) -> Vec<(u32, u32, u64)> {
    let mut sums: HashMap<u32, u64> = HashMap::new();
    for (&(function, _), &c) in blocks {
        if function & 0x8000_0000 == 0 {
            *sums.entry(function).or_default() += c;
        }
    }
    let mut order: Vec<(u32, u64)> = sums.into_iter().collect();
    order.sort_unstable_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let mut out = Vec::new();
    for &(function, _) in order.iter().take(functions) {
        let mut mine: Vec<(u32, u32, u64)> =
            blocks.iter().filter(|(k, _)| k.0 == function).map(|(&(f, b), &c)| (f, b, c)).collect();
        mine.sort_unstable_by(|a, b| b.2.cmp(&a.2).then(a.1.cmp(&b.1)));
        out.extend(mine.into_iter().take(each));
    }
    out
}

/// The title's image is at `base` (before the title runs).
pub fn install(base: usize) {
    if on() == 0 {
        return;
    }
    TITLE[0].store(base, Relaxed);
    TITLE[1].store(image_len(base), Relaxed);
    if on() >= 2 {
        let _ = std::thread::Builder::new().name("larp-sixty-sampler".into()).spawn(sampler);
    }
    places::begin(); // C3LMB
}

/// The title's `CreateThread` made `thread` to run `start(parameter)`.
pub fn title_thread(thread: *mut c_void, start: usize, parameter: usize) {
    // C3SIXTY round 11: with or without `LARP_SIXTY` (`CUT_JOBS` finds
    // the job workers here), once the image's place is known.
    let base = TITLE[0].load(Relaxed);
    if base == 0 || thread.is_null() {
        return;
    }
    let Some(mut rva) = start.checked_sub(base) else { return };
    if rva == TRAMPOLINE && parameter != 0 {
        // SAFETY: FUN_141ad0fd0's block: the function first, then its argument.
        let entry = unsafe { (parameter as *const usize).read() };
        rva = entry.wrapping_sub(base);
    }
    let role = ENTRIES.iter().find(|e| e.0 == rva).map_or(Role::TitleOther, |e| e.1);
    // SAFETY: a thread handle the caller just made.
    let tid = unsafe { GetThreadId(thread) };
    register(tid, role, rva);
}

thread_local! {
    /// This thread's role as last looked up, and the registry's generation then.
    static ROLE: Cell<(u64, Role)> = const { Cell::new((0, Role::Unknown)) };
    /// A call timed on this thread ([`timed`]): nested ones count once.
    static INSIDE: Cell<bool> = const { Cell::new(false) };
    /// When this thread's last `Sleep` returned (loop gaps).
    static SLEPT: Cell<Option<Instant>> = const { Cell::new(None) };
    /// When this thread's game tick began.
    static TICK: Cell<Option<Instant>> = const { Cell::new(None) };
    /// The submission places and stages this thread is in
    /// ([`zone_enter`]): place index and since when the top one counts.
    static ZONES: RefCell<Vec<(u8, Instant)>> = const { RefCell::new(Vec::new()) };
}

/// This thread's role ([`REGISTRY`]).
fn my_role() -> Role {
    let generation = GENERATION.load(Relaxed);
    let (seen, role) = ROLE.get();
    if seen == generation {
        return role;
    }
    // SAFETY: plain query.
    let role = registered(unsafe { GetCurrentThreadId() }).map_or(Role::Unknown, |r| r.0);
    ROLE.set((generation, role));
    role
}

/// Sums since the last line, in microseconds unless named: per role, the
/// title's `Sleep` loops and its blocking waits; the throttle per role and
/// its calls; Reflex's sleep; the game tick; the title's
/// `ExecuteCommandLists` and present calls; the frame line's preparing and
/// waits for the card and the span of its seconds; the card's clock
/// (nothing queued, of it behind our working thread, our thread standing
/// for the card).
static SLEEPS: [AtomicU64; ROLES] = [const { AtomicU64::new(0) }; ROLES];
static WAITS: [AtomicU64; ROLES] = [const { AtomicU64::new(0) }; ROLES];
static THROTTLE: [AtomicU64; ROLES] = [const { AtomicU64::new(0) }; ROLES];
static THROTTLE_CALLS: AtomicU64 = AtomicU64::new(0);
static REFLEX: AtomicU64 = AtomicU64::new(0);
static TICKS: AtomicU64 = AtomicU64::new(0);
static CALLS: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
static SECONDS: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];
static CARD: [AtomicU64; 7] = [const { AtomicU64::new(0) }; 7];

/// The recording threads' work items since the last line: count, wall
/// microseconds, processor cycles, microseconds with at least one running.
static REC: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];
/// The recording items' spans (a stretch with at least one item running):
/// items running now, the span's start, items started in it, its longest
/// item so far (wall, its order in the span, its start), and since when one
/// item alone has run (C3SIXTY round 4: what holds the span's tail).
struct Span {
    running: u32,
    since: Option<Instant>,
    started: u32,
    /// (C3SIXTY round 8: with the heap pass microseconds in it.)
    longest: Option<(u64, u32, Instant, ItemKey, u64, u64)>,
    solo: Option<Instant>,
}

static ACTIVE: Mutex<Span> = Mutex::new(Span { running: 0, since: None, started: 0, longest: None, solo: None });

/// C3SIXTY round 5: which draw list a recording item records. The ring's
/// item (`FUN_1443c4370`'s first argument, a slot of `DAT_149c3be60` filled
/// by `FUN_1455cc030` in the render thread's `FUN_1443c38a0`) holds the
/// list first; the list holds its dependency counter (+0), the function
/// that records it (+8, called by `FUN_1443c3890` with +0x10 and +0x18) and
/// its slot (+0x1c, the render thread's index into its per-list counters at
/// `+0x530`). The key: that function as a title offset (`u32::MAX` outside
/// the image), the int at +0x18 and the slot (both `u32::MAX` once a
/// window's table is full).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ItemKey(u32, u32, u32);

/// The key of the ring item at `item` (read as the title reads it, at the
/// item's start).
fn item_key(item: usize) -> ItemKey {
    item_key_in(item, TITLE[0].load(Relaxed), TITLE[1].load(Relaxed))
}

/// [`item_key`] for the image at `base`, `len` bytes.
fn item_key_in(item: usize, base: usize, len: usize) -> ItemKey {
    if item == 0 || base == 0 {
        return ItemKey(u32::MAX, 0, 0);
    }
    // SAFETY: the title's ring item and its draw list, which
    // `FUN_1443c4370` reads at once in the same way (`*item`, list+8,
    // list+0x18, list+0x1c); read unaligned, never written.
    unsafe {
        let list = std::ptr::read_unaligned(item as *const usize);
        if list == 0 {
            return ItemKey(u32::MAX, 0, 0);
        }
        let f = std::ptr::read_unaligned((list + 8) as *const usize);
        let a = std::ptr::read_unaligned((list + 0x18) as *const u32);
        let b = std::ptr::read_unaligned((list + 0x1c) as *const u32);
        ItemKey(if f >= base && f < base + len { (f - base) as u32 } else { u32::MAX }, a, b)
    }
}

/// Per window, by item key (us): the wall of every item, the wall of the
/// spans' longest items, and the spans' lone tails by the item that ended
/// them.
#[derive(Default)]
struct ByItem {
    items: HashMap<ItemKey, u64>,
    long: HashMap<ItemKey, u64>,
    last: HashMap<ItemKey, u64>,
    /// C3PATHS: larp's binds in each item.
    bind: HashMap<ItemKey, u64>,
}

static BY_ITEM: Mutex<Option<ByItem>> = Mutex::new(None);

/// At most this many keys a table and window; past it a new key goes in
/// under its function alone (`/*/*`).
const BY_ITEM_KEYS: usize = 256;

fn add_by(map: &mut HashMap<ItemKey, u64>, key: ItemKey, us: u64) {
    let key = if map.len() >= BY_ITEM_KEYS && !map.contains_key(&key) { ItemKey(key.0, u32::MAX, u32::MAX) } else { key };
    *map.entry(key).or_default() += us;
}

/// A key as the line names it: `title@0x14.../<+0x18>/<slot>`.
fn key_name(k: ItemKey) -> String {
    let f = if k.0 == u32::MAX { "other".to_owned() } else { format!("title@{:#x}", 0x1_4000_0000u64 + u64::from(k.0)) };
    if k.1 == u32::MAX && k.2 == u32::MAX { format!("{f}/*/*") } else { format!("{f}/{}/{}", k.1, k.2) }
}

/// The `n` heaviest keys of `map` as `name:ms` (ms a frame by `per`), and
/// the sum of all of them (us).
fn top_keys(map: &HashMap<ItemKey, u64>, n: usize, per: impl Fn(u64) -> f64) -> (String, u64) {
    let mut v: Vec<(ItemKey, u64)> = map.iter().map(|(&k, &us)| (k, us)).collect();
    v.sort_unstable_by(|a, b| b.1.cmp(&a.1));
    let parts: Vec<String> = v.iter().take(n).map(|&(k, us)| format!("{}:{:.1}", key_name(k), per(us))).collect();
    (if parts.is_empty() { "-".into() } else { parts.join(",") }, v.iter().map(|x| x.1).sum())
}

/// Per window: spans, their longest items' wall (us), the longest item's
/// order in its span over the span's items (per mille, summed), its start
/// over the span's length (per mille, summed), the time one item ran alone
/// (us), the spans' last stretch with one item alone (us), items in spans.
static SPANS: [AtomicU64; 7] = [const { AtomicU64::new(0) }; 7];
/// The threads inside a recording item now (thread ids; 0 free), for the
/// sampler's parked samples (`park_*`: inside an item or between items).
static IN_ITEM: [std::sync::atomic::AtomicU32; 64] = [const { std::sync::atomic::AtomicU32::new(0) }; 64];

/// C3LMB: the draw list of each of [`IN_ITEM`]'s: function, int, slot.
static ITEM_OF: [AtomicU64; 64] = [const { AtomicU64::new(0) }; 64];
fn item_of(tid: u32) -> Option<ItemKey> {
    let i = IN_ITEM.iter().position(|f| f.load(Relaxed) == tid)?;
    let k = ITEM_OF[i].load(Relaxed);
    Some(ItemKey((k & 0xFFFF_FFFF) as _, (k >> 32 & 0xFFFF) as _, (k >> 48) as _))
}

fn in_item(tid: u32) -> bool {
    IN_ITEM.iter().any(|f| f.load(Relaxed) == tid)
}

/// The submission's places and stages ([`crate::submitzones`]) by role and
/// place index, exclusive microseconds; of them, the time inside the
/// title's `ExecuteCommandLists` (place `Queue`) by role; the layer's own
/// D3D12 calls in them by role.
const ZONE_PLACES: usize = 32;
static ZONE_US: [[AtomicU64; ZONE_PLACES]; ROLES] = [const { [const { AtomicU64::new(0) }; ZONE_PLACES] }; ROLES];
static ZONE_QUEUE: [AtomicU64; ROLES] = [const { AtomicU64::new(0) }; ROLES];
static HOST_CALLS: [AtomicU64; ROLES] = [const { AtomicU64::new(0) }; ROLES];

/// Where the title's frame threads wait and sleep: (0 wait / 1 sleep, role,
/// place in the title's image) to microseconds since the last line.
/// C3HUNT: under one lock, which passes no priority on: the sound's two
/// time-critical threads never come here (`larp-hle` `ch3fix.rs`
/// `sound_sleep` makes their sleeps; their waits are of no frame thread).
static PLACES: Mutex<Option<HashMap<(u8, u8, u32), u64>>> = Mutex::new(None);

fn place_add(kind: u8, role: Role, place: u32, us: u64) {
    *PLACES.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new).entry((kind, role as u8, place)).or_default() +=
        us;
}

/// A call of the title's into the layer, timed ([`timed`]).
#[derive(Clone, Copy)]
pub enum Call {
    Execute = 0,
    Present = 1,
}

/// Times the call until the guard goes.
pub struct Timed(Option<(Call, Instant)>);

pub fn timed(what: Call) -> Timed {
    if on() == 0 || INSIDE.replace(true) {
        return Timed(None);
    }
    Timed(Some((what, Instant::now())))
}

impl Drop for Timed {
    fn drop(&mut self) {
        if let Some((what, since)) = self.0 {
            INSIDE.set(false);
            CALLS[what as usize].fetch_add(since.elapsed().as_micros() as u64, Relaxed);
        }
    }
}

/// The title's `Sleep` from `at` (its offset in the title's image)
/// (`crate::framewaits::title_sleep`): `sleep` makes it; its time, and the
/// gap since the same thread's last one where that is a poll loop's, go to
/// the thread's role and the place.
pub fn title_sleep(at: usize, sleep: impl FnOnce()) {
    if on() == 0 {
        return sleep();
    }
    let began = Instant::now();
    sleep();
    let us = slept(began, Instant::now());
    place_add(1, my_role(), at as u32, us);
}

/// A `Sleep` of the title's ran from `began` to `returned` on this thread;
/// the microseconds counted.
pub fn slept(began: Instant, returned: Instant) -> u64 {
    if on() == 0 {
        return 0;
    }
    let mut ns = returned.duration_since(began).as_nanos() as u64;
    if let Some(last) = SLEPT.replace(Some(returned)) {
        let gap = began.duration_since(last);
        if gap.as_micros() < 100 {
            ns += gap.as_nanos() as u64;
        }
    }
    SLEEPS[my_role() as usize].fetch_add(ns / 1000, Relaxed);
    ns / 1000
}

/// A blocking wait of the title's (`WaitForSingleObject(Ex)`,
/// `WaitForMultipleObjects`; `larp-hle` `waits.rs`): `wait` makes it; its
/// time goes to the thread's role and, for a frame thread's wait that
/// blocked, to its place (the first title frame outside the wrappers).
/// C3DROPIT: and to the recording item it is made in, with [`CUT_ORDER`]
/// (`crate::itemorder`).
/// C3CPU: `handle` is what it waits for (the first of several), for the jobs' events.
pub fn title_wait<R>(handle: usize, wait: impl FnOnce() -> R) -> R {
    crate::itemorder::inside(|| title_wait_timed(handle, wait))
}

#[inline(always)]
fn title_wait_timed<R>(handle: usize, wait: impl FnOnce() -> R) -> R {
    // C3MAP: the title's blocking wait on the timeline, with its place.
    let zone = larp_tracy::zone!("title wait");
    if zone.on() {
        zone.text(format_args!("{:#x}", 0x1_4000_0000u64 + u64::from(wait_place())));
    }
    if on() == 0 {
        return wait();
    }
    let role = my_role();
    let chain = items::waits(role); // C3LMB
    let event = jobs::waits(); // C3CPU
    let began = Instant::now();
    let result = wait();
    jobs::waited(event, handle);
    let us = began.elapsed().as_micros() as u64;
    items::waited(chain, role, began, us);
    WAITS[role as usize].fetch_add(us, Relaxed);
    if us >= 20 && matches!(role, Role::Render | Role::Recording | Role::Submit | Role::Update) {
        place_add(0, role, wait_place(), us);
    }
    result
}

/// C3HUNT: the same title offset as the frame sampler for the render thread's longest reset wait.
#[cfg(feature = "monitors")]
pub fn reset_wait_place() -> u32 {
    wait_place()
}

/// The first return address in the title's image outside its wait
/// wrappers, as an offset in the image (0: none).
#[inline(never)]
fn wait_place() -> u32 {
    use windows_sys::Win32::System::Diagnostics::Debug::RtlCaptureStackBackTrace;
    let (base, len) = (TITLE[0].load(Relaxed), TITLE[1].load(Relaxed));
    let mut frames = [std::ptr::null_mut::<c_void>(); 16];
    // SAFETY: room for the frames asked for.
    let n = unsafe { RtlCaptureStackBackTrace(1, frames.len() as u32, frames.as_mut_ptr(), std::ptr::null_mut()) } as usize;
    frames[..n.min(frames.len())]
        .iter()
        .map(|&f| f as usize)
        .filter(|&f| f >= base && f < base + len)
        .map(|f| (f - base) as u32)
        .find(|&rva| !WAIT_WRAPPERS.iter().any(|w| rva >= w.0 && rva < w.1))
        .unwrap_or(0)
}

/// Whether a wait just made on this thread was for a segment of the command
/// memory the recording items share (`FUN_1400049b0` and its one caller in a
/// recording thread, `FUN_144d9f450`).
pub(crate) fn waits_for_memory() -> bool {
    matches!(wait_place(), 0x49B0..0x4B31 | 0x4D9_F450..0x4D9_F4E2)
}

/// This thread's processor cycles so far.
pub(crate) fn my_cycles() -> u64 {
    let mut c = 0;
    // SAFETY: this thread's pseudo handle.
    unsafe { QueryThreadCycleTime(GetCurrentThread(), &mut c) };
    c
}

/// A recording thread's work item (`FUN_1443c4370`) on the ring's item at
/// `ring_item` (its first argument), made by `item`. C3LONG: with
/// [`CUT_LONG`], an item whose draw list ran long queues its list calls
/// ([`defer_item`]).
pub fn rec_item<R>(ring_item: usize, item: impl FnOnce() -> R) -> R {
    // C3DROPIT: or with [`CUT_ORDER`] (C3READY: [`CUT_READY`]), which weighs each item.
    if !cut(CUT_LONG | CUT_ORDER | CUT_READY | CUT_HEAVY) {
        return rec_item_timed(ring_item, item);
    }
    let watch = crate::itemorder::Watch::begin(); // C3DROPIT
    let long = cut(CUT_LONG);
    let key = item_word(ring_item);
    let seq = ITEM_SEQ.fetch_add(1, Relaxed);
    // C3BV: marked by weight (`crate::weigh`), and its thread over the others if the frame waits for it.
    let weigh = long && cut(CUT_WEIGH);
    let deferred = long && key != 0 && if weigh { crate::weigh::marked(key, seq) } else { long_marked(key, seq) };
    let outer = DEFER_ITEM.replace(deferred);
    let above = crate::weigh::above(key);
    let (t0, c0) = (Instant::now(), my_cycles());
    let result = rec_item_timed(ring_item, item);
    let wall = t0.elapsed().as_micros() as u64;
    // (Its wall until the counter's rate is known.)
    let own = Some(crate::itemorder::us_of(my_cycles().saturating_sub(c0))).filter(|&us| us > 0).unwrap_or(wall);
    drop(above);
    crate::weigh::note(key, deferred, wall, own);
    DEFER_ITEM.set(outer);
    if deferred {
        LONG_DEFERRED.fetch_add(1, Relaxed);
    }
    if weigh {
        if key != 0 {
            crate::weigh::ran(key, own, deferred, seq);
        }
    } else if long && key != 0 && wall >= if deferred { LONG_KEEP_US } else { LONG_US } {
        long_mark(key, seq);
    }
    // C3DROPIT: by this thread's processor time, not the wall `long` marks by.
    if let Some(watch) = watch {
        watch.end(key);
    }
    result
}

/// C3READY: the items the recording threads have begun since the start
/// (with any of the cuts of [`rec_item`]).
pub(crate) fn items_begun() -> u64 {
    ITEM_SEQ.load(Relaxed)
}

/// C3LONG: an item of this long (us) on the title's thread marks its
/// draw list's key; a marked item queued keeps the mark from half of it
/// (its wall without larp's work).
const LONG_US: u64 = 8_000;
const LONG_KEEP_US: u64 = 4_000;
/// Items (of all threads) a mark holds for without being renewed.
const LONG_FOR: u64 = 16_384;
/// The marked keys ([`long_key`]; 0 none) and the item count at their marks:
/// eight (c3long1 had two: five draw lists over 8 ms took them in turn, so
/// a list's mark was gone by its next item and 0-1.5 items a frame queued).
static LONG_KEYS: [AtomicU64; 8] = [const { AtomicU64::new(0) }; 8];
static LONG_SEEN: [AtomicU64; 8] = [const { AtomicU64::new(0) }; 8];
static ITEM_SEQ: AtomicU64 = AtomicU64::new(0);
/// Items run with their list calls queued since the last line.
static LONG_DEFERRED: AtomicU64 = AtomicU64::new(0);

thread_local! {
    /// C3LONG: the item this thread runs now has its list calls queued.
    static DEFER_ITEM: Cell<bool> = const { Cell::new(false) };
}

/// Whether the item this thread runs now queues its list calls
/// ([`CUT_LONG`]; `crate::defer::on`).
pub(crate) fn defer_item() -> bool {
    DEFER_ITEM.get()
}

/// `key` as one word, never 0; 0 for an item outside the image.
fn long_key(key: ItemKey) -> u64 {
    if key.0 == u32::MAX {
        return 0;
    }
    u64::from(key.0) | u64::from(key.1 & 0x7FFF) << 32 | u64::from(key.2 & 0xFFFF) << 47 | 1 << 63
}

/// C3DROPIT: the ring item at `item` as one word ([`long_key`]: the
/// function's offset its low 32 bits), and a word's name in the lines.
pub(crate) fn item_word(item: usize) -> u64 {
    long_key(item_key(item))
}

pub(crate) fn word_name(word: u64) -> String {
    key_name(long_unkey(word))
}

fn long_unkey(word: u64) -> ItemKey {
    ItemKey(word as u32, (word >> 32) as u32 & 0x7FFF, (word >> 47) as u32 & 0xFFFF)
}

/// Whether `key` holds a mark renewed within [`LONG_FOR`] items of `seq`.
fn long_marked(key: u64, seq: u64) -> bool {
    (0..LONG_KEYS.len()).any(|i| LONG_KEYS[i].load(Relaxed) == key && seq.saturating_sub(LONG_SEEN[i].load(Relaxed)) < LONG_FOR)
}

/// Marks `key` at `seq`: its slot renewed, else the oldest slot taken.
fn long_mark(key: u64, seq: u64) {
    let i = (0..LONG_KEYS.len())
        .find(|&i| LONG_KEYS[i].load(Relaxed) == key)
        .unwrap_or_else(|| (0..LONG_KEYS.len()).min_by_key(|&i| LONG_SEEN[i].load(Relaxed)).unwrap_or(0));
    LONG_KEYS[i].store(key, Relaxed);
    LONG_SEEN[i].store(seq, Relaxed);
}

/// C3LONG: for the `defer:` line, the items queued since the last line
/// and the marked keys.
pub(crate) fn long_line() -> (u64, String) {
    let seq = ITEM_SEQ.load(Relaxed);
    let marked = if cut(CUT_WEIGH) {
        crate::weigh::keys(seq)
    } else {
        (0..LONG_KEYS.len())
            .filter(|&i| seq.saturating_sub(LONG_SEEN[i].load(Relaxed)) < LONG_FOR)
            .map(|i| LONG_KEYS[i].load(Relaxed))
            .filter(|&key| key != 0)
            .collect()
    };
    let keys: Vec<String> = marked.into_iter().map(word_name).collect();
    (LONG_DEFERRED.swap(0, Relaxed), if keys.is_empty() { "none".to_owned() } else { keys.join(",") })
}

fn rec_item_timed<R>(ring_item: usize, item: impl FnOnce() -> R) -> R {
    // C3MAP: the item on the timeline, named by its draw list.
    let _zone = if larp_tracy::connected() { larp_tracy::Zone::named(&key_name(item_key(ring_item))) } else { larp_tracy::Zone::off() };
    if on() == 0 {
        return item();
    }
    let key = item_key(ring_item);
    let (c0, t0) = (my_cycles(), Instant::now());
    let order = {
        let mut a = ACTIVE.lock().unwrap_or_else(|e| e.into_inner());
        if a.running == 0 {
            (a.since, a.started, a.longest) = (Some(t0), 0, None);
        }
        a.running += 1;
        if a.running == 2
            && let Some(solo) = a.solo.take()
        {
            SPANS[4].fetch_add(t0.duration_since(solo).as_micros() as u64, Relaxed);
        }
        if a.running == 1 {
            a.solo = Some(t0);
        }
        a.started += 1;
        a.started
    };
    // SAFETY: no arguments.
    let tid = unsafe { GetCurrentThreadId() };
    let flag = IN_ITEM.iter().position(|f| f.compare_exchange(0, tid, Relaxed, Relaxed).is_ok()).map(|i| {
        ITEM_OF[i].store(key.0 as u64 | (key.1 as u64 & 0xFFFF) << 32 | (key.2 as u64) << 48, Relaxed);
        &IN_ITEM[i]
    });
    // C3SIXTY round 8: the item a heap pass runs in ([`heap_pass`]).
    let outer = (ITEM_NOW.replace(Some(key)), PASS_IN_ITEM.replace(0), BIND_IN_ITEM.replace(0));
    let drawn = items::begins(); // C3LMB
    let result = item();
    let pass_us = PASS_IN_ITEM.replace(outer.1);
    // C3PATHS: larp's binds in this item.
    let bind_us = (BIND_IN_ITEM.replace(outer.2) as f64 / cycles_per_us().max(1.0)) as u64;
    ITEM_NOW.set(outer.0);
    if let Some(f) = flag {
        f.store(0, Relaxed);
    }
    let t1 = Instant::now();
    let c1 = my_cycles();
    items::ended(drawn, key, t0, t1); // C3LMB
    jobs::recorded(t1.duration_since(t0).as_micros() as u64, c1.saturating_sub(c0), key); // C3CPU
    {
        let mut a = ACTIVE.lock().unwrap_or_else(|e| e.into_inner());
        let wall = t1.duration_since(t0).as_micros() as u64;
        if a.longest.is_none_or(|l| wall > l.0) {
            a.longest = Some((wall, order, t0, key, pass_us, bind_us));
        }
        a.running = a.running.saturating_sub(1);
        // C3SIXTY round 5: by draw list (under the span's lock: the lock
        // order is ACTIVE, then BY_ITEM).
        let mut by = BY_ITEM.lock().unwrap_or_else(|e| e.into_inner());
        let by = by.get_or_insert_with(ByItem::default);
        add_by(&mut by.items, key, wall);
        add_by(&mut by.bind, key, bind_us);
        match a.running {
            1 => a.solo = Some(t1),
            0 => {
                if let Some(since) = a.since.take() {
                    let span = t1.duration_since(since).as_micros() as u64;
                    REC[3].fetch_add(span, Relaxed);
                    let solo = a.solo.take().map_or(0, |s| t1.duration_since(s).as_micros() as u64);
                    SPANS[4].fetch_add(solo, Relaxed);
                    SPANS[5].fetch_add(solo, Relaxed);
                    // The item that ended the span held its lone tail.
                    add_by(&mut by.last, key, solo);
                    if let Some((long, rank, start, long_key, pass_us, long_bind)) = a.longest {
                        HEAP_PASS_LONG.fetch_add(pass_us, Relaxed);
                        LONG_BIND.fetch_add(long_bind, Relaxed);
                        let items = u64::from(a.started.max(1));
                        SPANS[0].fetch_add(1, Relaxed);
                        SPANS[1].fetch_add(long, Relaxed);
                        SPANS[2].fetch_add(u64::from(rank) * 1000 / items, Relaxed);
                        SPANS[3].fetch_add(start.duration_since(since).as_micros() as u64 * 1000 / span.max(1), Relaxed);
                        SPANS[6].fetch_add(items, Relaxed);
                        add_by(&mut by.long, long_key, long);
                    }
                }
            }
            _ => {}
        }
    }
    REC[0].fetch_add(1, Relaxed);
    REC[1].fetch_add(t1.duration_since(t0).as_micros() as u64, Relaxed);
    REC[2].fetch_add(c1.saturating_sub(c0), Relaxed);
    result
}

// Gives the top zone of `zones` its time up to `now`.
fn credit(zones: &mut [(u8, Instant)], now: Instant) {
    let queue = crate::submitzones::Place::Queue as u8;
    let inside_queue = zones.iter().any(|z| z.0 == queue);
    if let Some(top) = zones.last_mut() {
        let us = now.duration_since(top.1).as_micros() as u64;
        top.1 = now;
        let role = my_role() as usize;
        ZONE_US[role][(top.0 as usize).min(ZONE_PLACES - 1)].fetch_add(us, Relaxed);
        if inside_queue {
            ZONE_QUEUE[role].fetch_add(us, Relaxed);
        }
    }
}

/// This thread enters submission place `place` (`crate::submitzones`);
/// whether it is followed (then [`zone_leave`] when it ends).
pub(crate) fn zone_enter(place: usize) -> bool {
    if on() == 0 {
        return false;
    }
    push_zone(place);
    true
}

fn push_zone(place: usize) {
    ZONES.with(|z| {
        let mut z = z.borrow_mut();
        let now = Instant::now();
        credit(&mut z, now);
        z.push((place as u8, now));
    });
}

/// The submission this thread is in goes on to stage `place`.
pub(crate) fn zone_to(place: usize) {
    if on() != 0 {
        to_zone(place);
    }
}

fn to_zone(place: usize) {
    ZONES.with(|z| {
        let mut z = z.borrow_mut();
        if z.is_empty() {
            return;
        }
        credit(&mut z, Instant::now());
        if let Some(top) = z.last_mut() {
            top.0 = place as u8;
        }
    });
}

/// The place [`zone_enter`] followed ends.
pub(crate) fn zone_leave() {
    ZONES.with(|z| {
        let mut z = z.borrow_mut();
        let now = Instant::now();
        credit(&mut z, now);
        z.pop();
        if let Some(top) = z.last_mut() {
            top.1 = now;
        }
    });
}

/// A D3D12 call of the layer's own inside a submission took `us`.
pub(crate) fn host_call(us: u64) {
    HOST_CALLS[my_role() as usize].fetch_add(us, Relaxed);
}

/// The update thread begins a game tick (`crate::reflex::tick_begin`).
pub fn tick_begin() {
    if on() == 0 {
        return;
    }
    if my_role() != Role::Update {
        // SAFETY: plain query.
        register(unsafe { GetCurrentThreadId() }, Role::Update, 0);
    }
    TICK.set(Some(Instant::now()));
}

/// Reflex's sleep before the tick took `us`.
pub fn reflex_slept(us: u64) {
    if on() != 0 {
        REFLEX.fetch_add(us, Relaxed);
    }
}

/// The game tick [`tick_begin`] opened has returned.
pub fn tick_end() {
    if let Some(since) = TICK.take() {
        TICKS.fetch_add(since.elapsed().as_micros() as u64, Relaxed);
        items::ticked(since); // C3LMB
        jobs::ticked(since.elapsed().as_micros() as u64); // C3CPU
    }
}

/// The throttle's call took `us` on this thread.
pub fn throttled(us: u64) {
    THROTTLE[my_role() as usize].fetch_add(us, Relaxed);
    THROTTLE_CALLS.fetch_add(1, Relaxed);
}

/// With [`flights`]: the token the throttle is given in place of `token`,
/// the one of the call before (the first call none, -1, which it skips), so
/// that it waits for the frame two before.
pub fn throttle_token(token: u64) -> u64 {
    static LAST: AtomicU64 = AtomicU64::new(u64::MAX);
    if flights() == "1" {
        return token;
    }
    // Kept at every call, so that a turn to two flights gives the frame
    // before's token at once (and a turn back the frame's own).
    let before = delayed(&LAST, token);
    if two_flights_now() {
        TWO_FLIGHTS.fetch_add(1, Relaxed);
        before
    } else {
        token
    }
}

/// Throttle calls given the token before since the last line.
static TWO_FLIGHTS: AtomicU64 = AtomicU64::new(0);

/// `token` kept in `last`, and the one kept before given back.
fn delayed(last: &AtomicU64, token: u64) -> u64 {
    last.swap(token, Relaxed)
}

/// The frame line's second (`crate::host`'s meter): its length, the
/// preparing and the waits for the card in it, all in milliseconds.
pub(crate) fn second(span_ms: f64, preparing_ms: f64, card_waits_ms: f64) {
    if on() == 0 {
        return;
    }
    for (sum, ms) in SECONDS.iter().zip([span_ms, preparing_ms, card_waits_ms]) {
        sum.fetch_add((ms * 1000.0) as u64, Relaxed);
    }
}

/// The card's clock over that second, in milliseconds: nothing of ours
/// queued, of it while our submitting thread worked, and our thread
/// standing waiting for the card; then (C4ASYNC) the compute queue running, both queues running, and the graphics and
/// the compute queue standing at a wait for the other.
pub(crate) fn card_clock(ms: [f64; 7]) {
    if on() == 0 {
        return;
    }
    for (sum, ms) in CARD.iter().zip(ms) {
        sum.fetch_add((ms * 1000.0) as u64, Relaxed);
    }
}

/// Times between the title's presents since the last line, in microseconds.
static PRESENTS: Mutex<(Option<Instant>, Vec<u32>)> = Mutex::new((None, Vec::new()));

/// A title frame was presented (`crate::host`'s meter).
pub(crate) fn present() {
    if on() == 0 {
        return;
    }
    let now = Instant::now();
    let mut p = PRESENTS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(before) = p.0.replace(now) {
        let us = (now - before).as_micros().min(u128::from(u32::MAX)) as u32;
        p.1.push(us);
        drop(p);
        #[cfg(feature = "monitors")]
        crate::resetspan::present(before, now); // C3HUNT
        tail::frame(us, now); // C3LMB
        items::present(us);
        jobs::presented(u64::from(us)); // C3CPU
    }
}

/// A thread followed by the census.
struct Seen {
    handle: usize,
    role: Role,
    entry: usize,
    name: String,
    cycles: u64,
}

struct Census {
    threads: HashMap<u32, Seen>,
    process: u64,
    tsc: u64,
    at: Instant,
}

static CENSUS: Mutex<Option<Census>> = Mutex::new(None);

pub(crate) fn tsc() -> u64 {
    // SAFETY: rdtsc has no preconditions.
    unsafe { core::arch::x86_64::_rdtsc() }
}

/// A thread's name (`SetThreadDescription`), empty if none.
pub(crate) fn description(handle: HANDLE) -> String {
    let mut text: *mut u16 = std::ptr::null_mut();
    // SAFETY: a thread handle with query rights; the text is freed below.
    unsafe {
        if GetThreadDescription(handle, &mut text) < 0 || text.is_null() {
            return String::new();
        }
        let mut n = 0;
        while *text.add(n) != 0 && n < 256 {
            n += 1;
        }
        let name = String::from_utf16_lossy(std::slice::from_raw_parts(text, n));
        LocalFree(text.cast());
        name
    }
}

/// The D3D12 runtime names its background threads so
/// (`D3D12Core.dll`'s "D3D Background Thread %d").
const D3D_BACKGROUND: &str = "D3D Background Thread";

/// The role of a thread the registry does not name, by its name.
pub(crate) fn by_name(name: &str) -> Role {
    if name == "larp-relay" {
        Role::Relay
    } else if name == "larp-land" {
        Role::Land
    } else if name.starts_with("larp-pipeline") {
        Role::Pipelines
    } else if name.starts_with("larp-") {
        Role::LarpOther
    } else if name.starts_with(D3D_BACKGROUND) {
        Role::D3dBg
    } else {
        Role::Host
    }
}

/// The process's threads now.
pub(crate) fn snapshot() -> Vec<u32> {
    let mut out = Vec::new();
    // SAFETY: plain snapshot calls with a sized entry.
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0);
        if snap == INVALID_HANDLE_VALUE {
            return out;
        }
        let pid = GetCurrentProcessId();
        let mut entry: THREADENTRY32 = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<THREADENTRY32>() as u32;
        let mut more = Thread32First(snap, &mut entry) != 0;
        while more {
            if entry.th32OwnerProcessID == pid {
                out.push(entry.th32ThreadID);
            }
            more = Thread32Next(snap, &mut entry) != 0;
        }
        CloseHandle(snap);
    }
    out
}

fn cycles_of(handle: usize) -> u64 {
    let mut c = 0;
    // SAFETY: a thread handle with query rights.
    unsafe { QueryThreadCycleTime(handle as HANDLE, &mut c) };
    c
}

/// Per role since the last line: the cycles, the threads that ran, the
/// most one of them ran; the heaviest title thread of another role (its
/// function) and host thread (its name).
#[derive(Default)]
struct Busy {
    cycles: [u64; ROLES],
    threads: [u32; ROLES],
    most: [u64; ROLES],
    seen: u64,
    other_top: (u64, usize),
    host_top: (u64, String),
    /// C3SIXTY round 10: the host and D3D12 background threads' cycles
    /// by thread name (`host_by`: c3bench13's host took 39 ms a frame, its
    /// heaviest thread the XMA decoder, with no figure of its own).
    host_by: HashMap<String, u64>,
    /// C3CPU: every thread that ran, by its group ([`places::kind`]): cycles and threads.
    groups: HashMap<String, (u64, u32)>,
    /// C3SIXTY round 11: the title's threads by (role, priority): how
    /// many (`prio`).
    prio: std::collections::BTreeMap<(usize, i32), u32>,
}

/// The roles of the title's own threads (`prio`).
fn live_title_role(role: Role) -> bool {
    matches!(role, Role::Render | Role::Recording | Role::Submit | Role::Update | Role::Jobs | Role::TitleOther)
}

/// A role's short name in the line.
pub(crate) fn role_name(role: usize) -> &'static str {
    ["unknown", "render", "rec", "submit", "update", "jobs", "other", "relay", "land", "pipelines", "larp", "d3dbg", "host"]
        .get(role)
        .copied()
        .unwrap_or("?")
}

/// The census: every thread's cycles since the last line, by role. `None`
/// at the first (the baseline).
fn census() -> Option<(Busy, u64, f64, f64)> {
    let mut guard = CENSUS.lock().unwrap_or_else(|e| e.into_inner());
    let now = Instant::now();
    let tsc_now = tsc();
    let mut process = 0;
    // SAFETY: the process's own pseudo handle.
    unsafe { QueryProcessCycleTime(GetCurrentProcess(), &mut process) };
    let first = guard.is_none();
    let c = guard.get_or_insert_with(|| Census { threads: HashMap::new(), process, tsc: tsc_now, at: now });
    let mut busy = Busy::default();
    let comps = COMPANION_TIDS.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let add = |tid: u32, seen: &Seen, d: u64, busy: &mut Busy| {
        let r = seen.role as usize;
        busy.cycles[r] += d;
        busy.seen += d;
        if d > 0 {
            let g = busy.groups.entry(places::kind(comps.contains(&tid), seen.role, seen.entry, &seen.name)).or_default();
            *g = (g.0 + d, g.1 + 1);
        }
        if d > 0 {
            busy.threads[r] += 1;
        }
        busy.most[r] = busy.most[r].max(d);
        if seen.role == Role::TitleOther && d > busy.other_top.0 {
            busy.other_top = (d, seen.entry);
        }
        if matches!(seen.role, Role::Host | Role::D3dBg) && d > busy.host_top.0 {
            busy.host_top = (d, if seen.name.is_empty() { "unnamed".to_owned() } else { seen.name.clone() });
        }
        if matches!(seen.role, Role::Host | Role::D3dBg) && d > 0 {
            *busy.host_by.entry(if seen.name.is_empty() { "unnamed".to_owned() } else { seen.name.clone() }).or_default() += d;
        }
    };
    let alive = snapshot();
    let mut live: HashSet<u32> = HashSet::with_capacity(alive.len());
    for tid in alive {
        live.insert(tid);
        let known = registered(tid);
        match c.threads.get_mut(&tid) {
            Some(seen) => {
                if let Some((role, entry)) = known {
                    (seen.role, seen.entry) = (role, entry);
                }
                let now_c = cycles_of(seen.handle);
                let d = now_c.saturating_sub(seen.cycles);
                seen.cycles = now_c;
                add(tid, seen, d, &mut busy);
            }
            None => {
                // SAFETY: plain open of a thread of this process.
                let handle = unsafe { OpenThread(THREAD_QUERY_LIMITED_INFORMATION, 0, tid) };
                if handle.is_null() {
                    continue;
                }
                let name = description(handle);
                let (role, entry) = known.unwrap_or((by_name(&name), 0));
                let seen = Seen { handle: handle as usize, role, entry, name, cycles: cycles_of(handle as usize) };
                // Born in this window: all its cycles are in it.
                if !first {
                    add(tid, &seen, seen.cycles, &mut busy);
                }
                c.threads.insert(tid, seen);
            }
        }
    }
    // C3SIXTY round 11: the title's threads by role and priority.
    {
        use windows_sys::Win32::System::Threading::GetThreadPriority;
        for seen in c.threads.values().filter(|s| live_title_role(s.role)) {
            // SAFETY: our handle with query rights.
            let p = unsafe { GetThreadPriority(seen.handle as HANDLE) };
            *busy.prio.entry((seen.role as usize, p)).or_default() += 1;
        }
    }
    // Threads that ended: their last cycles, read through the handle kept.
    let gone: Vec<u32> = c.threads.keys().filter(|t| !live.contains(t)).copied().collect();
    for tid in gone {
        if let Some(seen) = c.threads.remove(&tid) {
            let d = cycles_of(seen.handle).saturating_sub(seen.cycles);
            add(tid, &seen, d, &mut busy);
            // SAFETY: our own handle.
            unsafe { CloseHandle(seen.handle as HANDLE) };
        }
    }
    let window = now.duration_since(c.at).as_secs_f64();
    let hz = if window > 0.0 { tsc_now.wrapping_sub(c.tsc) as f64 / window } else { 0.0 };
    let process_d = process.saturating_sub(c.process);
    (c.process, c.tsc, c.at) = (process, tsc_now, now);
    if first || window <= 0.0 || hz <= 0.0 {
        return None;
    }
    Some((busy, process_d, hz, window))
}

/// The sampler's threads by slot: render, recording, submit, update, the
/// D3D12 runtime's background threads, the title's job workers
/// (C3SIXTY round 10: c3bench13's jobs took 197 ms of processor a frame,
/// the most of any role, on a machine 13 of 16 processors busy; whose code
/// they run, the title's or larp's, was not measured).
/// C3DEFER: and larp's companions (`crate::defer`, `larp-rec-<n>`),
/// followed as the frame threads are (where they stand: `parks_comp`),
/// counted in the census with larp's other threads.
const SLOTS: usize = 7;
const SLOT_NAMES: [&str; SLOTS] = ["render", "rec", "submit", "update", "d3dbg", "jobs", "comp"];
const SLOT_ROLES: [Role; SLOTS] =
    [Role::Render, Role::Recording, Role::Submit, Role::Update, Role::D3dBg, Role::Jobs, Role::LarpOther];
/// How many of a slot's heaviest functions the line names (`hot_*`).
const HOT_SHOWN: [usize; SLOTS] = [6, 6, 6, 6, 6, 12, 8];
/// The companions' slot.
const COMP_SLOT: usize = 6;
/// The companions' thread ids ([`companion_started`]).
static COMPANION_TIDS: Mutex<Vec<u32>> = Mutex::new(Vec::new());

/// C3DEFER: a companion thread of `crate::defer` starts: the sampler
/// follows it in its own slot.
pub(crate) fn companion_started() {
    // SAFETY: plain query.
    let tid = unsafe { windows_sys::Win32::System::Threading::GetCurrentThreadId() };
    COMPANION_TIDS.lock().unwrap_or_else(|e| e.into_inner()).push(tid);
    GENERATION.fetch_add(1, Relaxed);
}
/// Where a sample ran: the title, the layer's executable, the system's
/// DLLs, `D3D12Core`/`d3d12`, NVIDIA's driver, NVIDIA's shader compiler,
/// Streamline and NGX, other; and parked: a thread found parked in a
/// system call (its instruction pointer right after `syscall`), whose
/// processor time since the last look ran before it parked, its place
/// unknown (C3SIXTY round 3: c3bench4 charged 27 ms a frame of the
/// recording threads to the return of `NtWaitForSingleObject`).
const CLASSES: usize = 9;
const PARKED: usize = 8;

/// The sampler's processor time per slot by class (cycles).
static SPLIT: [[AtomicU64; CLASSES]; SLOTS] = [const { [const { AtomicU64::new(0) }; CLASSES] }; SLOTS];
/// The sampler's processor time per (slot, module, function) (cycles).
static HOT: Mutex<Option<HashMap<(u8, u16, u32), u64>>> = Mutex::new(None);
/// Where the frame threads stand (render, recording, submit, update): per
/// (slot, inside a recording item, the stub's module and function, the
/// first three title or larp frames that called it), the wall microseconds
/// of the looks that found a thread there. A frame is `tag << 32 | rva`
/// (tag 1 the title, outside its wait wrappers; 2 larp); a thread that
/// did not run since the last look and is not in a system call stands
/// ready (preempted): stub module [`READY`].
type ParkKey = (u8, bool, u16, u32, [u64; 3]);
static PARK: Mutex<Option<HashMap<ParkKey, u64>>> = Mutex::new(None);
/// The recording threads' processor time in system DLLs (not parked) by
/// (module, function, its first three title or larp callers), cycles: who
/// calls the heap's allocations and frees (`sysc_rec`, C3SIXTY round 4).
static SYSC: Mutex<Option<HashMap<(u16, u32, [u64; 3]), u64>>> = Mutex::new(None);
const READY: u16 = u16::MAX;
/// The frame threads' kernel and user time per slot (100 ns,
/// `GetThreadTimes`, read every 50 ms).
static KERN: [[AtomicU64; 2]; SLOTS] = [const { [const { AtomicU64::new(0) }; 2] }; SLOTS];
/// The recording threads' processor time in larp by 32-byte block of
/// code (rva), for the lines of larp's heaviest functions (`line_rec`).
/// C3SIXTY round 6: by (function, block), for `line_fn` (the blocks of
/// the heaviest functions).
static BLOCKS: Mutex<Option<HashMap<(u32, u32), u64>>> = Mutex::new(None);
/// The modules the sampler met, by index: short name (0: the title).
static MODULE_NAMES: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn split_slot(role: Role) -> Option<usize> {
    SLOT_ROLES.iter().position(|&r| r == role)
}

/// The class of a module by its file name (lower case).
fn class_of(name: &str) -> usize {
    match name {
        "ntdll.dll" | "kernelbase.dll" | "kernel32.dll" | "win32u.dll" | "user32.dll" => 2,
        "d3d12core.dll" | "d3d12.dll" | "d3d12sdklayers.dll" | "dxgi.dll" => 3,
        "nvwgf2umx.dll" => 4,
        "nvgpucomp64.dll" => 5,
        n if n.starts_with("sl.") || n.starts_with("nvngx") => 6,
        _ => 7,
    }
}

/// A module the sampler met.
struct Module {
    begin: usize,
    end: usize,
    class: usize,
    index: u16,
    functions: Vec<(u32, u32)>,
}

/// The modules the sampler met, sorted by address.
struct Modules(Vec<Module>);

impl Modules {
    fn insert(&mut self, begin: usize, class: usize, name: String) -> usize {
        let mut names = MODULE_NAMES.lock().unwrap_or_else(|e| e.into_inner());
        let index = names.len() as u16;
        names.push(name);
        let module = Module { begin, end: begin + image_len(begin), class, index, functions: functions(begin) };
        let at = self.0.partition_point(|m| m.begin < begin);
        self.0.insert(at, module);
        at
    }

    /// The module holding `rip` if the sampler met it before: no look-up,
    /// so no loader lock (asked while a thread is stopped).
    fn cached(&self, rip: usize) -> Option<&Module> {
        let i = self.0.partition_point(|m| m.begin <= rip).checked_sub(1)?;
        (rip < self.0[i].end).then(|| &self.0[i])
    }

    /// The module holding `rip`, met before or looked up now.
    fn at(&mut self, rip: usize, own: usize) -> Option<&Module> {
        use windows_sys::Win32::System::LibraryLoader::{
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT, GetModuleFileNameW,
            GetModuleHandleExW,
        };
        let i = self.0.partition_point(|m| m.begin <= rip);
        if let Some(i) = i.checked_sub(1)
            && rip < self.0[i].end
        {
            return Some(&self.0[i]);
        }
        let mut handle = std::ptr::null_mut();
        // SAFETY: a lookup by address that takes no reference.
        let found = unsafe {
            GetModuleHandleExW(
                GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
                rip as *const u16,
                &mut handle,
            )
        };
        if found == 0 || handle.is_null() {
            return None;
        }
        let base = handle as usize;
        let mut text = [0u16; 260];
        // SAFETY: room for the name.
        let n = unsafe { GetModuleFileNameW(handle, text.as_mut_ptr(), text.len() as u32) } as usize;
        let path = String::from_utf16_lossy(&text[..n.min(text.len())]);
        let file = path.rsplit(['\\', '/']).next().unwrap_or("").to_ascii_lowercase();
        let class = if base == own { 1 } else { class_of(&file) };
        let short = if base == own { "larp".to_owned() } else { file.trim_end_matches(".dll").to_owned() };
        let at = self.insert(base, class, short);
        (rip < self.0[at].end).then(|| &self.0[at])
    }
}

/// A thread the sampler follows: its handle, slot, cycles at the last
/// look, the top of its stack (0: not asked yet) and its kernel and user
/// time at the last read.
struct Followed {
    handle: usize,
    slot: usize,
    cycles: u64,
    top: usize,
    times: [u64; 2],
}

impl Followed {
    fn new(handle: usize, slot: usize) -> Followed {
        Followed { handle, slot, cycles: cycles_of(handle), top: 0, times: times_of(handle) }
    }
}

/// A thread's kernel and user time so far (100 ns).
fn times_of(handle: usize) -> [u64; 2] {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::Threading::GetThreadTimes;
    let zero = || FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
    let (mut created, mut exited, mut kernel, mut user) = (zero(), zero(), zero(), zero());
    // SAFETY: a thread handle with query rights; room for the four times.
    unsafe { GetThreadTimes(handle as HANDLE, &mut created, &mut exited, &mut kernel, &mut user) };
    let v = |f: &FILETIME| u64::from(f.dwHighDateTime) << 32 | u64::from(f.dwLowDateTime);
    [v(&kernel), v(&user)]
}

/// The top of the committed stack holding `rsp` (its region's end).
fn stack_top(rsp: usize) -> usize {
    use windows_sys::Win32::System::Memory::{MEMORY_BASIC_INFORMATION, VirtualQuery};
    // SAFETY: a query of this process's memory into a local.
    unsafe {
        let mut info: MEMORY_BASIC_INFORMATION = std::mem::zeroed();
        if VirtualQuery(rsp as *const c_void, &mut info, std::mem::size_of::<MEMORY_BASIC_INFORMATION>()) == 0 {
            return 0;
        }
        info.BaseAddress as usize + info.RegionSize
    }
}

/// Whether the two bytes before `rip` are `syscall` (`0F 05`): a thread
/// parked in a system call. Read through `ReadProcessMemory`, which fails
/// where nothing is mapped: c3bench6 ended at 54 s on a plain read of
/// `rip - 2` for a thread whose `rip` was the first byte of a region (the
/// page before it unmapped, read 0x7ff9e382fffe). No allocation: it runs
/// while the thread is suspended.
fn after_syscall(rip: usize) -> bool {
    use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    if rip <= 2 {
        return false;
    }
    let mut bytes = [0u8; 2];
    let mut read = 0usize;
    // SAFETY: a read of this process's memory into a local; a failed read
    // returns 0 and reads nothing.
    let ok = unsafe {
        ReadProcessMemory(GetCurrentProcess(), (rip - 2) as *const c_void, bytes.as_mut_ptr().cast(), 2, &mut read)
    } != 0;
    ok && read == 2 && bytes == [0x0F, 0x05]
}

/// How many bytes of a parked thread's stack the sampler copies.
const STACK_COPY: usize = 8192;
/// C3LOOSE: and how many [`stack_text`] does: a frame of the title's alone may be longer than the sampler's copy
/// (FUN_141e10090: 0x2c48 bytes of locals), and the walk ended in it.
const STACK_TEXT_COPY: usize = 65_536;

/// A copy of a thread's stack from `at` (its stack pointer when stopped),
/// read by its own addresses.
struct StackCopy<'a> {
    at: usize,
    bytes: &'a [u8],
}

impl StackCopy<'_> {
    fn word(&self, address: u64) -> Option<u64> {
        let o = usize::try_from(address).ok()?.checked_sub(self.at)?;
        Some(u64::from_le_bytes(self.bytes.get(o..o + 8)?.try_into().ok()?))
    }
}

/// One frame's unwind (x64 `UNWIND_INFO` at `info` of the image at
/// `image`): `regs` (rax..r15, rsp 4) become the caller's; its return
/// address, or None if the copy ends or the codes are not understood.
/// `prolog_at`: the instruction pointer's offset in the function when it
/// may stand in the prolog (a sampled frame: codes of later offsets have
/// not run), `u32::MAX` for a return address. Chained infos are followed
/// (`bytes`: the image's bytes at an rva, a closure for tests).
fn unwind_frame(
    regs: &mut [u64; 16],
    stack: &StackCopy<'_>,
    mut info: u32,
    prolog_at: u32,
    bytes: &dyn Fn(u32, usize) -> Option<Vec<u8>>,
) -> Option<u64> {
    let mut established = None;
    for level in 0..8 {
        let head = bytes(info, 4)?;
        let (flags, count, frame) = (head[0] >> 3, usize::from(head[2]), head[3]);
        let codes = bytes(info + 4, 2 * count)?;
        let code = |i: usize| codes.get(2 * i..2 * i + 2).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]));
        // A code has run if its offset is at or before the pointer's (the
        // primary info's; a chained one's prolog has run whole).
        let ran = |c: u16| level > 0 || u32::from(c & 0xFF) <= prolog_at;
        let (frame_reg, frame_off) = (usize::from(frame & 0xF), u64::from(frame >> 4) * 16);
        let fp_set = frame_reg != 0 && (0..count).map(code).any(|c| (c >> 8) & 0xF == 3 && ran(c));
        let base = *established.get_or_insert(if fp_set { regs[frame_reg].wrapping_sub(frame_off) } else { regs[4] });
        let mut i = 0;
        while i < count {
            let c = code(i);
            let (op, op_info) = ((c >> 8) & 0xF, usize::from(c >> 12));
            if !ran(c) {
                i += match op {
                    1 if op_info == 0 => 2,
                    1 | 5 | 9 => 3,
                    4 | 6 | 7 | 8 => 2,
                    _ => 1,
                };
                continue;
            }
            match op {
                0 => {
                    regs[op_info] = stack.word(regs[4])?;
                    regs[4] = regs[4].wrapping_add(8);
                }
                1 => {
                    let size = if op_info == 0 {
                        i += 1;
                        u64::from(code(i)) * 8
                    } else {
                        i += 2;
                        u64::from(code(i - 1)) | u64::from(code(i)) << 16
                    };
                    regs[4] = regs[4].wrapping_add(size);
                }
                2 => regs[4] = regs[4].wrapping_add(op_info as u64 * 8 + 8),
                3 => regs[4] = regs[frame_reg].wrapping_sub(frame_off),
                4 => {
                    i += 1;
                    regs[op_info] = stack.word(base.wrapping_add(u64::from(code(i)) * 8))?;
                }
                5 => {
                    i += 2;
                    regs[op_info] = stack.word(base.wrapping_add(u64::from(code(i - 1)) | u64::from(code(i)) << 16))?;
                }
                6 | 7 => i += 1,
                8 => i += 1,
                9 => i += 2,
                _ => return None,
            }
            i += 1;
        }
        if flags & 0x4 == 0 {
            break;
        }
        // UNW_FLAG_CHAININFO: a RUNTIME_FUNCTION after the codes (aligned to two).
        let chained = bytes(info + 4 + 2 * count.next_multiple_of(2) as u32, 12)?;
        info = u32::from_le_bytes(chained[8..12].try_into().ok()?);
    }
    let rip = stack.word(regs[4])?;
    regs[4] = regs[4].wrapping_add(8);
    Some(rip)
}

/// The first three title or larp frames (`tag << 32 | rva`, see
/// [`ParkKey`]) that called a parked thread's system call, unwound from
/// `context` over the copy of its stack (the thread runs again: nothing
/// here reads its live stack).
fn callers(context: &windows_sys::Win32::System::Diagnostics::Debug::CONTEXT, stack: &StackCopy<'_>, modules: &mut Modules, own: usize) -> [u64; 3] {
    use windows_sys::Win32::System::Diagnostics::Debug::RtlLookupFunctionEntry;
    let c = context;
    let mut regs = [c.Rax, c.Rcx, c.Rdx, c.Rbx, c.Rsp, c.Rbp, c.Rsi, c.Rdi, c.R8, c.R9, c.R10, c.R11, c.R12, c.R13, c.R14, c.R15];
    let mut rip = c.Rip;
    let mut out = [0u64; 3];
    let mut k = 0;
    for step in 0..24 {
        if step > 0 {
            let Some(m) = modules.at(rip as usize, own) else { break };
            let rva = (rip as usize - m.begin) as u32;
            let tag = match m.class {
                0 => 1u64,
                1 => 2,
                _ => 0,
            };
            let wrapper = tag == 1 && WAIT_WRAPPERS.iter().any(|w| rva >= w.0 && rva < w.1);
            if tag != 0 && !wrapper {
                out[k] = tag << 32 | u64::from(rva);
                k += 1;
                if k == out.len() {
                    break;
                }
            }
        }
        let mut image = 0u64;
        // SAFETY: a look-up of loaded code's function table; no thread is
        // stopped now.
        let entry = unsafe { RtlLookupFunctionEntry(rip, &mut image, std::ptr::null_mut()) };
        let next = if entry.is_null() {
            let r = stack.word(regs[4]);
            regs[4] = regs[4].wrapping_add(8);
            r
        } else {
            // SAFETY: the entry the look-up gave, of a mapped image.
            let (info, begin) = unsafe { ((*entry).Anonymous.UnwindData, (*entry).BeginAddress) };
            let image = image as usize;
            let bytes = |rva: u32, n: usize| -> Option<Vec<u8>> {
                // SAFETY: the image's own unwind data, mapped with it.
                Some(unsafe { std::slice::from_raw_parts((image + rva as usize) as *const u8, n) }.to_vec())
            };
            // The sampled frame may stand in its prolog; a caller's is past it.
            let at = if step == 0 { (rip as usize).wrapping_sub(image + begin as usize) as u32 } else { u32::MAX };
            unwind_frame(&mut regs, stack, info, at, &bytes)
        };
        match next {
            Some(r) if r != 0 => rip = r,
            _ => break,
        }
    }
    out
}

/// C3LOOSE: the 8 bytes at `offset` in the title's image, a word its threads change with interlocked operations;
/// `None` before the image's place is known, or past its end.
pub(crate) fn title_word(offset: usize) -> Option<u64> {
    let (base, len) = (TITLE[0].load(Relaxed), TITLE[1].load(Relaxed));
    // SAFETY: inside the loaded image, aligned.
    (base != 0 && offset.is_multiple_of(8) && offset + 8 <= len).then(|| unsafe { &*((base + offset) as *const AtomicU64) }.load(Relaxed))
}

/// C3NORT round 3 (`crate::windowwatch`): thread `tid`'s stack, at most `frames` frames from
/// its instruction pointer, each `module+0xrva` (`title` for the title's image, `larp` for ours,
/// `?0x...` outside any module), joined by ` <- `. The thread is stopped only to read its registers
/// and copy its stack (as [`sampler`] does: nothing else runs while it is stopped, no allocation,
/// no lock); the copy is unwound after it runs again. `None` if it cannot be opened or read.
pub(crate) fn stack_text(tid: u32, frames: usize) -> Option<String> {
    use windows_sys::Win32::System::Diagnostics::Debug::{
        CONTEXT, CONTEXT_CONTROL_AMD64, CONTEXT_INTEGER_AMD64, GetThreadContext, RtlLookupFunctionEntry,
    };
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::System::Threading::{ResumeThread, SuspendThread};
    #[repr(C, align(16))]
    struct Aligned(CONTEXT);
    // SAFETY: a plain query.
    if tid == 0 || tid == unsafe { GetCurrentThreadId() } {
        return None;
    }
    let mut copy = vec![0u8; STACK_TEXT_COPY];
    // SAFETY: a thread of this process, stopped only for the read of its registers and the copy of
    // its stack from its stack pointer up (committed memory, to the top of its region); our handle.
    let (context, copied) = unsafe {
        let handle = OpenThread(THREAD_SUSPEND_RESUME | THREAD_GET_CONTEXT | THREAD_QUERY_LIMITED_INFORMATION, 0, tid);
        if handle.is_null() {
            return None;
        }
        let mut context: Aligned = std::mem::zeroed();
        context.0.ContextFlags = CONTEXT_CONTROL_AMD64 | CONTEXT_INTEGER_AMD64;
        if SuspendThread(handle) == u32::MAX {
            CloseHandle(handle);
            return None;
        }
        let ok = GetThreadContext(handle, &mut context.0) != 0;
        let mut copied = 0;
        if ok {
            let rsp = context.0.Rsp as usize;
            copied = stack_top(rsp).saturating_sub(rsp).min(STACK_TEXT_COPY);
            std::ptr::copy_nonoverlapping(rsp as *const u8, copy.as_mut_ptr(), copied);
        }
        ResumeThread(handle);
        CloseHandle(handle);
        if !ok {
            return None;
        }
        (context, copied)
    };
    let c = &context.0;
    let stack = StackCopy { at: c.Rsp as usize, bytes: &copy[..copied] };
    // SAFETY: the process's own module.
    let own = unsafe { GetModuleHandleW(std::ptr::null()) } as usize;
    let mut modules = Modules(Vec::new());
    let title = TITLE[0].load(Relaxed);
    if title != 0 {
        modules.insert(title, 0, "title".to_owned());
    }
    let mut regs = [c.Rax, c.Rcx, c.Rdx, c.Rbx, c.Rsp, c.Rbp, c.Rsi, c.Rdi, c.R8, c.R9, c.R10, c.R11, c.R12, c.R13, c.R14, c.R15];
    let mut rip = c.Rip;
    let mut out: Vec<String> = Vec::new();
    for step in 0..frames {
        let name = match modules.at(rip as usize, own) {
            Some(m) => {
                let index = usize::from(m.index);
                let begin = m.begin;
                let names = MODULE_NAMES.lock().unwrap_or_else(|e| e.into_inner());
                format!("{}+{:#x}", names.get(index).map_or("?", String::as_str), rip as usize - begin)
            }
            None => format!("?{rip:#x}"),
        };
        out.push(name);
        let mut image = 0u64;
        // SAFETY: a look-up of loaded code's function table; no thread is stopped now.
        let entry = unsafe { RtlLookupFunctionEntry(rip, &mut image, std::ptr::null_mut()) };
        let next = if entry.is_null() {
            let r = stack.word(regs[4]);
            regs[4] = regs[4].wrapping_add(8);
            r
        } else {
            // SAFETY: the entry the look-up gave, of a mapped image.
            let (info, begin) = unsafe { ((*entry).Anonymous.UnwindData, (*entry).BeginAddress) };
            let image = image as usize;
            let bytes = |rva: u32, n: usize| -> Option<Vec<u8>> {
                // SAFETY: the image's own unwind data, mapped with it.
                Some(unsafe { std::slice::from_raw_parts((image + rva as usize) as *const u8, n) }.to_vec())
            };
            let at = if step == 0 { (rip as usize).wrapping_sub(image + begin as usize) as u32 } else { u32::MAX };
            unwind_frame(&mut regs, &stack, info, at, &bytes)
        };
        match next {
            Some(r) if r != 0 => rip = r,
            _ => break,
        }
    }
    Some(out.join(" <- "))
}

/// C3CPU: a thread over all others while it is stopped and read. `GetThreadContext` runs in the thread it asks about
/// (a kernel call queued to it), so a sampler that stops a thread waits until that thread gets a processor; with the
/// title's workers on all sixteen that took longer than the 2 ms between looks: 13,500 looks a line in place of 60,000
/// (runs c3v9b, c3d5d), and most of what the threads did went to no place. Its own priority is given back once it runs
/// again, unless someone else has set one meanwhile.
struct Raised {
    handle: HANDLE,
    own: i32,
}
const OVER_ALL: i32 = windows_sys::Win32::System::Threading::THREAD_PRIORITY_TIME_CRITICAL;
impl Raised {
    fn new(handle: HANDLE) -> Raised {
        use windows_sys::Win32::System::Threading::{GetThreadPriority, SetThreadPriority};
        // SAFETY: our handle with query and set rights.
        let own = unsafe { GetThreadPriority(handle) };
        // (Over it already, or not to be asked, says 0x7FFFFFFF: left as it is.)
        let raised = own < OVER_ALL && unsafe { SetThreadPriority(handle, OVER_ALL) } != 0;
        Raised { handle, own: if raised { own } else { OVER_ALL } }
    }
}
impl Drop for Raised {
    fn drop(&mut self) {
        use windows_sys::Win32::System::Threading::{GetThreadPriority, SetThreadPriority};
        // SAFETY: as above.
        unsafe {
            if self.own != OVER_ALL && GetThreadPriority(self.handle) == OVER_ALL {
                SetThreadPriority(self.handle, self.own);
            }
        }
    }
}

/// C3CPU: a sampler's own thread stands over all others too: it sleeps between looks, and one that has to wait for
/// a processor looks when the processor is free, not when it is busy.
fn over_all() {
    // SAFETY: this thread's own priority.
    unsafe { windows_sys::Win32::System::Threading::SetThreadPriority(GetCurrentThread(), OVER_ALL) };
}

/// C3CPU: the looks of the two samplers since the last line, and the time they took off the clock (us).
static LOOKS: [[AtomicU64; 2]; 2] = [const { [const { AtomicU64::new(0) }; 2] }; 2];
fn looked(sampler: usize, began: Instant) {
    LOOKS[sampler][0].fetch_add(1, Relaxed);
    LOOKS[sampler][1].fetch_add(began.elapsed().as_micros() as u64, Relaxed);
}

/// `LARP_SIXTY=2`: every 2 ms, the frame threads and the D3D12 runtime's
/// background threads that ran since the last look, stopped for their
/// instruction pointer (nothing else is done while one is stopped: no
/// allocation, no lock; a frame thread parked in a system call has its
/// stack copied, and is unwound once it runs again). The frame threads are
/// looked at also when they did not run, for where they stand (`park_*`).
fn sampler() {
    use windows_sys::Win32::System::Diagnostics::Debug::{
        CONTEXT, CONTEXT_CONTROL_AMD64, CONTEXT_INTEGER_AMD64, GetThreadContext,
    };
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::System::Threading::{ResumeThread, SuspendThread};
    #[repr(C, align(16))]
    struct Aligned(CONTEXT);
    over_all(); // C3CPU
    // SAFETY: the process's own module.
    let own = unsafe { GetModuleHandleW(std::ptr::null()) } as usize;
    let mut modules = Modules(Vec::new());
    let title = TITLE[0].load(Relaxed);
    if title != 0 {
        modules.insert(title, 0, "title".to_owned());
    }
    let mut threads: HashMap<u32, Followed> = HashMap::new();
    // Threads looked at by name and not followed.
    let mut passed: HashSet<u32> = HashSet::new();
    let open = |tid: u32| {
        // SAFETY: plain open of a thread of this process.
        unsafe { OpenThread(THREAD_SUSPEND_RESUME | THREAD_GET_CONTEXT | THREAD_QUERY_LIMITED_INFORMATION | THREAD_SET_LIMITED_INFORMATION, 0, tid) }
    };
    let mut generation = 0;
    let mut ticks: u64 = 0;
    let mut copy = vec![0u8; STACK_COPY];
    let mut last_look = Instant::now();
    loop {
        std::thread::sleep(std::time::Duration::from_millis(2));
        let now_look = Instant::now();
        let wall = now_look.duration_since(last_look).as_micros() as u64;
        last_look = now_look;
        let now = GENERATION.load(Relaxed);
        if now != generation {
            generation = now;
            let mut roles: Vec<(u32, usize)> = REGISTRY
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .as_ref()
                .map(|r| r.iter().filter_map(|(&t, &(role, _))| Some((t, split_slot(role)?))).collect())
                .unwrap_or_default();
            roles.extend(COMPANION_TIDS.lock().unwrap_or_else(|e| e.into_inner()).iter().map(|&t| (t, COMP_SLOT)));
            for (tid, slot) in roles {
                if let Some(t) = threads.get_mut(&tid) {
                    t.slot = slot;
                    continue;
                }
                let handle = open(tid);
                if !handle.is_null() {
                    threads.insert(tid, Followed::new(handle as usize, slot));
                }
            }
        }
        // Once a second: the runtime's background threads by their names.
        if ticks.is_multiple_of(500) {
            for tid in snapshot() {
                if threads.contains_key(&tid) || passed.contains(&tid) {
                    continue;
                }
                let handle = open(tid);
                if handle.is_null() {
                    continue;
                }
                if description(handle).starts_with(D3D_BACKGROUND) {
                    threads.insert(tid, Followed::new(handle as usize, 4));
                } else {
                    // SAFETY: our own handle.
                    unsafe { CloseHandle(handle) };
                    passed.insert(tid);
                }
            }
        }
        // Every 50 ms: kernel and user time.
        if ticks.is_multiple_of(25) {
            for t in threads.values_mut() {
                let now = times_of(t.handle);
                for k in 0..2 {
                    KERN[t.slot][k].fetch_add(now[k].saturating_sub(t.times[k]), Relaxed);
                }
                t.times = now;
            }
        }
        ticks += 1;
        for (&tid, t) in threads.iter_mut() {
            let c = cycles_of(t.handle);
            let d = c.saturating_sub(t.cycles);
            t.cycles = c;
            let frame_thread = t.slot < 4 || t.slot == COMP_SLOT;
            if d == 0 && !frame_thread {
                continue;
            }
            // SAFETY: a thread of this process, stopped only for the read of
            // its registers and, parked in a system call or (a recording
            // thread) running in a system DLL the sampler met before, the
            // copy of its stack from its stack pointer up (committed memory,
            // to the top of its region). Whether it was running when stopped:
            // its cycles grew between the read above and the stop (C3SIXTY
            // round 4; a thread neither running nor in a system call stands
            // ready: preempted, or a page in).
            let over = Raised::new(t.handle as HANDLE); // C3CPU
            let (context, parked, running, copied) = unsafe {
                let mut context: Aligned = std::mem::zeroed();
                context.0.ContextFlags = CONTEXT_CONTROL_AMD64 | CONTEXT_INTEGER_AMD64;
                if SuspendThread(t.handle as HANDLE) == u32::MAX {
                    continue;
                }
                let ok = GetThreadContext(t.handle as HANDLE, &mut context.0) != 0;
                let running = cycles_of(t.handle) > c;
                let rip = context.0.Rip as usize;
                // C3CPU: of every slot: the job workers' waits were counted as work of the system's DLLs before.
                let parked = ok && after_syscall(rip);
                let in_sys = ok && t.slot == 1 && !parked && modules.cached(rip).is_some_and(|m| m.class == 2);
                let mut copied = 0;
                if parked && frame_thread || in_sys {
                    let rsp = context.0.Rsp as usize;
                    if t.top == 0 || rsp >= t.top {
                        t.top = stack_top(rsp);
                    }
                    copied = t.top.saturating_sub(rsp).min(STACK_COPY);
                    std::ptr::copy_nonoverlapping(rsp as *const u8, copy.as_mut_ptr(), copied);
                }
                ResumeThread(t.handle as HANDLE);
                if !ok {
                    continue;
                }
                (context, parked, running, copied)
            };
            drop(over);
            let rip = context.0.Rip as usize;
            let found = modules.at(rip, own).map(|m| (m.class, m.index, m.begin, function_of(&m.functions, (rip - m.begin) as u32)));
            let stack = StackCopy { at: context.0.Rsp as usize, bytes: &copy[..copied] };
            if frame_thread && (parked || !running) {
                let (stub_module, stub) = match found {
                    Some((_, index, _, function)) if parked => (index, function),
                    _ => (READY, 0),
                };
                let frames = if parked { callers(&context.0, &stack, &mut modules, own) } else { [0; 3] };
                let key = (t.slot as u8, t.slot == 1 && in_item(tid), stub_module, stub, frames);
                *PARK.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new).entry(key).or_default() += wall;
            }
            if d == 0 {
                continue;
            }
            let (class, key) = match found {
                Some((class, index, begin, function)) => {
                    let rva = (rip - begin) as u32;
                    if class == 1 && t.slot == 1 {
                        *BLOCKS.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new).entry((function, block_of(rva, function))).or_default() += d;
                    }
                    // A recording thread running in a system DLL: who called
                    // it (`sysc_rec`: the heap's allocations, c3bench7's 4.0
                    // ms in `RtlAllocateHeap`).
                    if class == 2 && t.slot == 1 && !parked && copied > 0 {
                        let frames = callers(&context.0, &stack, &mut modules, own);
                        *SYSC.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new).entry((index, function, frames)).or_default() += d;
                    }
                    (if parked { PARKED } else { class }, Some((index, function)))
                }
                None => (7, None),
            };
            SPLIT[t.slot][class].fetch_add(d, Relaxed);
            tail::sampled(t.slot as u8, if parked { None } else { key }, d); // C3LMB
            // C3BV: the items the frame waits for, by themselves.
            if t.slot == 1 {
                critical::sampled(tid, class, key, d);
            }
            // (A parked sample's time is not its stub's: `park_*` names
            // the stub and its callers.)
            if let Some((module, function)) = key.filter(|_| !parked) {
                *HOT.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new).entry((t.slot as u8, module, function)).or_default() += d;
            }
        }
        looked(0, now_look);
    }
}

/// The D3D12 runtime's background threads lowered by `LARP_SIXTY_BG=low`:
/// thread id to its handle and its own priority.
static LOWERED: Mutex<Option<HashMap<u32, (usize, i32)>>> = Mutex::new(None);

/// Lowers every background thread not lowered yet (`Bg::Low`), or gives
/// every lowered one its own priority back. Never raises one above its own.
fn bg_priorities(low: bool) -> usize {
    use windows_sys::Win32::System::Threading::{
        GetThreadPriority, SetThreadPriority, THREAD_PRIORITY_LOWEST, THREAD_QUERY_INFORMATION, THREAD_SET_INFORMATION,
    };
    let mut lowered = LOWERED.lock().unwrap_or_else(|e| e.into_inner());
    let lowered = lowered.get_or_insert_with(HashMap::new);
    if !low {
        for (_, (handle, own)) in lowered.drain() {
            // SAFETY: our own handle with set rights; its own priority.
            unsafe {
                SetThreadPriority(handle as HANDLE, own);
                CloseHandle(handle as HANDLE);
            }
        }
        return 0;
    }
    let ids: Vec<u32> = CENSUS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .map(|c| c.threads.iter().filter(|(_, s)| s.role == Role::D3dBg).map(|(&t, _)| t).collect())
        .unwrap_or_default();
    for tid in ids {
        if lowered.contains_key(&tid) {
            continue;
        }
        // SAFETY: plain open of a thread of this process.
        let handle = unsafe { OpenThread(THREAD_SET_INFORMATION | THREAD_QUERY_INFORMATION, 0, tid) };
        if handle.is_null() {
            continue;
        }
        // SAFETY: our own handle with query and set rights.
        unsafe {
            let own = GetThreadPriority(handle);
            if own > THREAD_PRIORITY_LOWEST && SetThreadPriority(handle, THREAD_PRIORITY_LOWEST) != 0 {
                lowered.insert(tid, (handle as usize, own));
            } else {
                CloseHandle(handle);
            }
        }
    }
    lowered.len()
}

/// The title's job workers lowered by [`CUT_JOBS`]: thread id to its handle
/// and the priority the title gave it.
static JOBS_LOWERED: Mutex<Option<HashMap<u32, (usize, i32)>>> = Mutex::new(None);

/// The priority the cuts `bits` keep the title's job workers at: none (the
/// title's own), below normal, or with [`CUT_LEVEL`] normal.
fn jobs_at(bits: Cuts) -> Option<i32> {
    use windows_sys::Win32::System::Threading::{THREAD_PRIORITY_BELOW_NORMAL, THREAD_PRIORITY_NORMAL};
    (bits & CUT_JOBS != 0)
        .then_some(if bits & CUT_LEVEL != 0 { THREAD_PRIORITY_NORMAL } else { THREAD_PRIORITY_BELOW_NORMAL })
}

/// [`CUT_JOBS`]: with a priority `at` ([`jobs_at`]), every job worker of the
/// registry at a priority of the normal band above
/// `THREAD_PRIORITY_BELOW_NORMAL` (0 to 2) runs at it (one under it is left,
/// and so is the one the title runs time critical, 15: what it does is not
/// known; one found above it again, the title having set its own since, is
/// lowered again, and one the other state of [`CUT_LEVEL`] lowered goes to
/// this one's);
/// without, each lowered one gets the title's priority back. Never above the
/// title's own. Returns the workers kept and those lowered again now.
fn jobs_priorities(at: Option<i32>) -> (usize, usize) {
    use windows_sys::Win32::System::Threading::{
        GetThreadPriority, SetThreadPriority, THREAD_QUERY_INFORMATION, THREAD_SET_INFORMATION,
    };
    let mut lowered = JOBS_LOWERED.lock().unwrap_or_else(|e| e.into_inner());
    let lowered = lowered.get_or_insert_with(HashMap::new);
    let Some(at) = at else {
        lowered.retain(|&tid, &mut (handle, own)| {
            // (One at normal for a making has its lowered priority back after
            // it: the next call's. C3DROPIT.)
            if crate::onemaking::at_normal(tid) {
                return true;
            }
            // SAFETY: our own handle with set rights; the title's priority.
            unsafe {
                SetThreadPriority(handle as HANDLE, own);
                CloseHandle(handle as HANDLE);
            }
            false
        });
        return (0, 0);
    };
    let ids: Vec<u32> = REGISTRY
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .map(|r| r.iter().filter(|(_, r)| r.0 == Role::Jobs).map(|(&t, _)| t).collect())
        .unwrap_or_default();
    let mut again = 0;
    for tid in ids {
        if crate::onemaking::at_normal(tid) {
            continue;
        }
        if let Some(&(handle, own)) = lowered.get(&tid) {
            // SAFETY: our own handle with query and set rights.
            unsafe {
                let now = GetThreadPriority(handle as HANDLE);
                if let Some(to) = kept_at(now, own, at)
                    && SetThreadPriority(handle as HANDLE, to) != 0
                    && now > to
                {
                    again += 1;
                }
            }
            continue;
        }
        // SAFETY: plain open of a thread of this process.
        let handle = unsafe { OpenThread(THREAD_SET_INFORMATION | THREAD_QUERY_INFORMATION, 0, tid) };
        if handle.is_null() {
            continue;
        }
        // SAFETY: our own handle with query and set rights.
        unsafe {
            let own = GetThreadPriority(handle);
            if keeper_lowers(&description(handle), own) && SetThreadPriority(handle, own.min(at)) != 0 {
                lowered.insert(tid, (handle as usize, own));
            } else {
                CloseHandle(handle);
            }
        }
    }
    (lowered.len(), again)
}

/// What a job worker kept already, at `now`, is set to: the lower of the
/// title's `own` and `at`, if it is in the band the keeper sets (-1 to 2) and
/// not there.
fn kept_at(now: i32, own: i32, at: i32) -> Option<i32> {
    let to = own.min(at);
    ((-1..=2).contains(&now) && now != to).then_some(to)
}

/// Whether [`CUT_JOBS`] lowers a job worker at `priority`: normal to
/// highest (0 to 2), not time critical (15) or anything under normal.
fn lowered_from(priority: i32) -> bool {
    (0..=2).contains(&priority)
}

/// C3VRAM: whether [`CUT_JOBS`] lowers a thread the registry names a job
/// worker, of thread name `name`, at `priority`: never one of the layer's
/// (`larp-*`: the relay that drops retired objects, the lander, the
/// texture thread; a thread id the registry kept may be one of theirs once
/// the title's thread is gone), else as [`lowered_from`].
fn keeper_lowers(name: &str, priority: i32) -> bool {
    !name.starts_with("larp") && lowered_from(priority)
}

/// C3SIXTY round 11: [`CUT_JOBS`] without `LARP_SIXTY`: the image's
/// place for the registry of the title's threads ([`title_thread`]) and a
/// thread that keeps the job workers' priorities as the cuts say every 5 s
/// (the title sets them once at its start, FUN_142240da0 by its config's
/// `%i_%i` entries; with `LARP_SIXTY` the line does it). Before the title runs.
pub fn jobs_install(base: usize) {
    TITLE[0].store(base, Relaxed);
    TITLE[1].store(image_len(base), Relaxed);
    if on() > 0 {
        return;
    }
    let _ = std::thread::Builder::new().name("larp-jobs-priority".into()).spawn(|| {
        let mut said = false;
        loop {
            std::thread::sleep(std::time::Duration::from_secs(5));
            let bits = CUTS_NOW.all();
            let (low, again) = jobs_priorities(jobs_at(bits));
            crate::threadset::switched(); // C3DROPIT
            crate::threadset::step();
            if low > 0 && !said {
                said = true;
                tracing::info!(
                    low,
                    again,
                    "sixty: the title's job workers run {} priority (CUT_JOBS; LARP_SIXTY_CUTS=marks+feed leaves them as the title has them)",
                    if bits & CUT_LEVEL != 0 { "at normal" } else { "below normal" }
                );
            }
        }
    });
}

/// The runtime's background processing allowed, or not.
fn bg_processing(allowed: bool) {
    use windows::Win32::Graphics::Direct3D12::{
        D3D12_BACKGROUND_PROCESSING_MODE_ALLOWED, D3D12_BACKGROUND_PROCESSING_MODE_DISABLE_BACKGROUND_WORK,
        D3D12_MEASUREMENTS_ACTION_KEEP_ALL, ID3D12Device6,
    };
    use windows::core::Interface;
    let Some(host) = crate::host::host() else { return };
    let mode = if allowed { D3D12_BACKGROUND_PROCESSING_MODE_ALLOWED } else { D3D12_BACKGROUND_PROCESSING_MODE_DISABLE_BACKGROUND_WORK };
    // SAFETY: a method of the layer's own device.
    let result = host.device.cast::<ID3D12Device6>().and_then(|d| unsafe { d.SetBackgroundProcessingMode(mode, D3D12_MEASUREMENTS_ACTION_KEEP_ALL, None, None) });
    match result {
        Ok(()) => tracing::info!("sixty: the D3D12 runtime's background processing {} (LARP_SIXTY_BG)", if allowed { "allowed" } else { "off" }),
        Err(e) => tracing::info!("sixty: the D3D12 runtime's background processing not changed (LARP_SIXTY_BG): {e}"),
    }
}

/// The background threads' state through the window under way.
static BG_NOW: AtomicU8 = AtomicU8::new(Bg::Normal as u8);
/// Lines (and the baseline) since the start.
static BG_LINES: AtomicU64 = AtomicU64::new(0);

/// At a line: the state the window just ended had (`none` without the
/// switch), and the next window's made.
fn bg_step() -> &'static str {
    let Some(asked) = bg() else { return "none" };
    let n = BG_LINES.fetch_add(1, Relaxed);
    let held = BG_NOW.load(Relaxed);
    let next = bg_state(n, asked) as u8;
    if next != held {
        if held == Bg::Off as u8 {
            bg_processing(true);
        }
        if held == Bg::Low as u8 {
            bg_priorities(false);
        }
        if next == Bg::Off as u8 {
            bg_processing(false);
        }
    }
    if next == Bg::Low as u8 {
        // At every line: threads made since are lowered too.
        bg_priorities(true);
    }
    BG_NOW.store(next, Relaxed);
    match held {
        1 => "off",
        2 => "low",
        _ => "normal",
    }
}

/// The `n` heaviest of `places` (kind, role) as `0x14...:ms` (the title's
/// addresses as Ghidra numbers them).
fn top_places(places: &HashMap<(u8, u8, u32), u64>, kind: u8, role: Option<Role>, n: usize, per: impl Fn(u64) -> f64) -> String {
    let mut by: HashMap<u32, u64> = HashMap::new();
    for (&(k, r, place), &us) in places {
        if k == kind && role.is_none_or(|role| role as u8 == r) {
            *by.entry(place).or_default() += us;
        }
    }
    let mut v: Vec<(u32, u64)> = by.into_iter().collect();
    v.sort_unstable_by(|a, b| b.1.cmp(&a.1));
    let parts: Vec<String> =
        v.iter().take(n).map(|&(place, us)| format!("{:#x}:{:.1}", 0x1_4000_0000u64 + u64::from(place), per(us))).collect();
    if parts.is_empty() { "-".into() } else { parts.join(",") }
}

/// The name of function `function` of module `module` for the line.
fn function_name(names: &[String], module: u16, function: u32) -> String {
    let name = names.get(module as usize).map_or("?", String::as_str);
    let (rva, leaf) = (function & 0x7FFF_FFFF, function & 0x8000_0000 != 0);
    let leaf = if leaf { "~" } else { "" };
    if module == 0 && name == "title" {
        format!("title@{:#x}{leaf}", 0x1_4000_0000u64 + u64::from(rva))
    } else {
        format!("{name}+{rva:#x}{leaf}")
    }
}

/// Behind the frame line's five-second point: the line.
pub(crate) fn report() {
    if on() == 0 {
        return;
    }
    crate::threadset::step(); // C3DROPIT
    tail::line(); // C3LMB
    items::write();
    let Some((busy, process, hz, window)) = census() else {
        // The baseline: the sums so far are dropped with it.
        let _ = take_sums();
        let _ = take_round4();
        HEAP_PASS.iter().for_each(|x| _ = x.swap(0, Relaxed));
        HEAP_PASS_MAX.store(0, Relaxed);
        let _ = take_heap_where();
        let _ = system_busy(0.0);
        let _ = bg_step();
        let _ = cuts_step();
        crate::threadset::switched(); // C3CPU
        return;
    };
    let (intervals, s) = take_sums();
    let (spans, marks, feed, by_item) = take_round4();
    let bg_held = bg_step();
    let cuts_held = cuts_step();
    // C3SIXTY round 11: the job workers' priorities kept as the cuts say.
    let (jobs_low, jobs_again) = jobs_priorities(jobs_at(CUTS_NOW.all()));
    crate::threadset::switched(); // C3CPU: after the cuts' change, as the job workers'.
    let frames = intervals.len().max(1) as f64;
    let ms_of = |cycles: u64| cycles as f64 / hz * 1e3 / frames;
    let per = |us: u64| us as f64 / 1e3 / frames;
    let mut sorted = intervals.clone();
    sorted.sort_unstable();
    let at = |share: f64| {
        if sorted.is_empty() { 0.0 } else { f64::from(sorted[((sorted.len() - 1) as f64 * share).round() as usize]) / 1e3 }
    };
    let pres_sum = intervals.iter().map(|&u| f64::from(u)).sum::<f64>() / 1e6;
    let frame_ms = window * 1e3 / frames;
    let pres_check = (pres_sum - window).abs() <= (0.02 * window).max(2.0 * frame_ms / 1e3);
    let role = |r: Role| ms_of(busy.cycles[r as usize]);
    let throttle_render = per(s.throttle[Role::Render as usize]);
    let throttle_all = per(s.throttle.iter().sum());
    let render = role(Role::Render);
    let render_work = (render - throttle_render).max(0.0);
    let process_ms = ms_of(process);
    // C3SIXTY round 9: for the heap pass's own time off its processor.
    HZ.store(hz as u64, Relaxed);
    let seen_ms = ms_of(busy.seen);
    let unseen_pct = if process > 0 { (process as f64 - busy.seen as f64) * 100.0 / process as f64 } else { 0.0 };
    // C3CPU: every thread by its group, and the jobs by function: lines of their own, before the big one.
    {
        let mut groups: Vec<(&String, &(u64, u32))> = busy.groups.iter().collect();
        groups.sort_unstable_by(|a, b| b.1.0.cmp(&a.1.0).then(a.0.cmp(b.0)));
        let text: Vec<String> = groups.iter().map(|(name, (c, n))| format!("{name}:{:.2}x{n}", ms_of(*c))).collect();
        let sum: u64 = groups.iter().map(|g| g.1.0).sum();
        let looks = LOOKS.each_ref().map(|l| l.each_ref().map(|x| x.swap(0, Relaxed)));
        let looks: Vec<String> = looks.iter().map(|[n, us]| format!("{:.0}/s:{:.0}us", *n as f64 / window, *us as f64 / (*n).max(1) as f64)).collect();
        tracing::info!(
            "sixty threads: process={process_ms:.1} groups={:.1} left={:.1} check={} frame_ms={frame_ms:.1} looks={} by_cpu={}",
            ms_of(sum),
            process_ms - ms_of(sum),
            if unseen_pct.abs() <= 3.0 && sum == busy.seen { "ok" } else { "off" },
            looks.join(","),
            text.join(",")
        );
        jobs::line(frames, role(Role::Jobs), ms_of);
    }
    let card_span = s.seconds[0] as f64 / 1e6;
    let card_idle = per(s.card[0]);
    let card_check = (card_span - window).abs() <= 0.05 * window + 1.1 && card_idle <= frame_ms * 1.02;
    let card_busy = if card_span > 0.0 { frame_ms * (1.0 - s.card[0] as f64 / 1e6 / card_span).clamp(0.0, 1.0) } else { 0.0 };
    let [_, _, _, q_compute, q_both, q_wait_graphics, q_wait_compute] = s.card.map(per);
    let [why_graphics, why_compute] = [crate::queues::GRAPHICS, crate::queues::COMPUTE].map(|q| crate::queues::stood_at(q, frames));
    let update = role(Role::Update);
    let submit = role(Role::Submit);
    let rec_max = ms_of(busy.most[Role::Recording as usize]);
    let candidates = [
        ("render", render_work),
        ("update", update),
        ("submit", submit),
        ("recording", rec_max),
        ("card", card_busy),
    ];
    let (largest_part, largest) = candidates.iter().fold(("none", 0.0), |a, &(n, v)| if v > a.1 { (n, v) } else { a });
    let share = largest / frame_ms;
    // C3SIXTY round 3: a part holds the frame only at 0.85 of it or more;
    // under that the frame is a chain of waits between the parts, and the
    // largest is only named (c3bench4 printed `bound=card` at share 0.53
    // with the card idle 22.7 of 47.7 ms: idle waiting for the title's
    // lists 13.5 of it, `card_title`).
    let bound = if share >= 0.85 { largest_part } else { "chain" };
    // The card idle while larp was not preparing either: waiting for the
    // title to hand it lists (its recording and submission).
    let card_title = (card_idle - per(s.card[1])).max(0.0);
    // The pipelines created in the window (`crate::pipeline::sixty_counts`),
    // a frame: the title's creations, host pipelines from their blob, made
    // without one (the driver compiles on the asking thread), made by a
    // title thread, and the ms their creation took.
    let pso = {
        static LAST: Mutex<Option<[u64; 5]>> = Mutex::new(None);
        let now = crate::pipeline::sixty_counts();
        let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
        let before = last.replace(now).unwrap_or(now);
        let d: Vec<u64> = now.iter().zip(before).map(|(a, b)| a.saturating_sub(b)).collect();
        format!(
            "pso_title={:.2} pso_loaded={:.2} pso_made={:.2} pso_here={:.2} pso_ms={:.2}",
            d[0] as f64 / frames,
            d[1] as f64 / frames,
            d[2] as f64 / frames,
            d[3] as f64 / frames,
            per(d[4]),
        )
    };

    // The frame threads' windows: work, the title's waits and sleeps, the
    // layer's frame event waits; the rest is neither (ready but not
    // running, or blocked inside the layer). The parts of a one-thread
    // role cannot pass its window (a check).
    let frame_wait_place = crate::submitzones::Place::FrameWait as usize;
    let mut wait_check = true;
    let mut rest = |r: Role| {
        let i = r as usize;
        let parts = role(r) + per(s.waits[i]) + per(s.sleeps[i]) + per(s.zones[i][frame_wait_place]);
        wait_check &= parts <= frame_ms * 1.05 + 0.5;
        (frame_ms - parts).max(0.0)
    };
    let (render_rest, update_rest, submit_rest) = (rest(Role::Render), rest(Role::Update), rest(Role::Submit));
    let places = s.places.unwrap_or_default();
    let tops = [Role::Render, Role::Update, Role::Submit, Role::Recording]
        .map(|r| top_places(&places, 0, Some(r), 3, per));
    let top_sleep = top_places(&places, 1, None, 3, per);

    // The recording threads' items. Their processor time cannot pass the
    // threads' own (a check, with a sampler's margin).
    let rec_items = s.rec[0] as f64 / frames;
    let rec_wall = per(s.rec[1]);
    let rec_cpu = ms_of(s.rec[2]);
    let rec_active = per(s.rec[3]);
    // The recording's span as a share of the frame: near 1, the title's
    // lists come no faster than its recording threads make them.
    let rec_span_share = rec_active / frame_ms;
    let rec_check = rec_cpu <= role(Role::Recording) * 1.02 + 0.5 && rec_active <= frame_ms * 1.05 + 0.5;
    // C3SIXTY round 4: what holds the span. Its longest item a frame and
    // that item's share of the span; its order among the span's items and
    // its start in the span (0 first, 1 last); the time one item ran alone
    // and the span's last such stretch (its tail); the span if its items'
    // wall spread evenly over the recording threads. The spans' items are
    // the window's items and the longest and lone times lie inside the span
    // (a check, with a margin for spans across the line).
    let n_spans = spans[0].max(1) as f64;
    let rec_long = per(spans[1]);
    let rec_solo = per(spans[4]);
    let rec_tail = per(spans[5]);
    let span_items = spans[6] as f64 / frames;
    let span_check = rec_long <= rec_active * 1.02 + 0.1
        && rec_solo <= rec_active * 1.02 + 0.1
        && rec_tail <= rec_solo + 0.01
        && (span_items - rec_items).abs() <= 0.05 * rec_items + 1.0;
    let round4 = format!(
        "cuts={cuts_held} rec_spans={:.2} rec_span_items={:.1} rec_long={rec_long:.1} rec_long_share={:.2} rec_long_rank={:.2} \
         rec_long_start={:.2} rec_solo={rec_solo:.1} rec_tail={rec_tail:.1} rec_even={:.1} span_check={} marks={:.0} \
         marks_skipped={:.0} feed_n={:.0} feed_held={:.2} feed_mb={:.2}",
        spans[0] as f64 / frames,
        spans[6] as f64 / n_spans,
        if rec_active > 0.0 { rec_long / rec_active } else { 0.0 },
        spans[2] as f64 / n_spans / 1e3,
        spans[3] as f64 / n_spans / 1e3,
        rec_wall / f64::from(busy.threads[Role::Recording as usize].max(1)),
        if span_check { "ok" } else { "off" },
        marks[0] as f64 / frames,
        marks[1] as f64 / frames,
        feed[0] as f64 / frames,
        per(feed[1]),
        feed[2] as f64 / frames / 1e6,
    );
    // C3SIXTY round 5: by draw list (`ItemKey`): the spans' longest items,
    // the items that ended a span alone (its tail), every item's wall. Each
    // table sums to its own figure (a check: the longest to `rec_long`, the
    // tails to `rec_tail`, all items to `rec_item_wall`; ±1 % and 0.1 ms).
    let (long_by, long_sum) = top_keys(&by_item.long, 4, per);
    let (last_by, last_sum) = top_keys(&by_item.last, 4, per);
    let (items_by, items_sum) = top_keys(&by_item.items, 6, per);
    let near = |a: f64, b: f64| (a - b).abs() <= 0.01 * b.abs() + 0.1;
    let by_check = near(per(long_sum), rec_long) && near(per(last_sum), rec_tail) && near(per(items_sum), rec_wall);
    // C3PATHS: larp's binds by item (ms a frame, the heaviest six),
    // their sum, and their part of the spans' longest items.
    let (bind_by, bind_sum) = top_keys(&by_item.bind, 6, per);
    let round4 = format!(
        "{round4} rec_long_by={long_by} rec_last_by={last_by} rec_items_by={items_by} rec_keys={} by_check={} \
         rec_bind_by={bind_by} rec_bind={:.2} rec_long_bind={:.2}",
        by_item.items.len(),
        if by_check { "ok" } else { "off" },
        per(bind_sum),
        per(LONG_BIND.swap(0, Relaxed)),
    );
    // C3SIXTY round 7: the heap pass of the buffer views shaders pick
    // by index (`draw::State::heap_buffers`, once a frame on a recording
    // thread): passes a frame, its ms and the ms of naming the slots to look
    // at, the slots it looked at and the host copies it refreshed (a frame).
    // Round 8 ([`HeapPass`]): its parts, processor time, slots by why, where
    // it ran (`heap_pass_by`: by item, `none` outside items; `heap_pass_long`:
    // in the spans' longest items). The check (`heap_pass_check`): the parts
    // fit in the whole (+2 %, 0.1 ms), its processor time too, and the slots
    // by why are at least the slots looked at (a slot named twice counts
    // twice there).
    let hp = HEAP_PASS.each_ref().map(|x| x.swap(0, Relaxed));
    let (pass_out, pass_by, pass_long) = take_heap_where();
    let (pass_by, pass_by_sum) = top_keys(&pass_by, 2, per);
    let pass_by = if pass_out > 0 { format!("{pass_by},none:{:.1}", per(pass_out)) } else { pass_by };
    let fits = |part: f64, whole: f64| part <= whole * 1.02 + 0.1;
    let heap_check = fits(per(hp[2]) + per(hp[5]) + per(hp[8]), per(hp[1]))
        && fits(per(hp[6]) + per(hp[7]), per(hp[5]))
        && fits(ms_of(hp[9]), per(hp[1]))
        && fits(per(pass_by_sum + pass_out), per(hp[1]))
        && fits(per(pass_long), per(hp[1]))
        && hp[10..15].iter().sum::<u64>() >= hp[3]
        // Round 9: the makings' mirrors within the mirrors, the time off the
        // processor within the look, the makings of a view seen within the
        // makings.
        && fits(per(hp[19]), per(hp[6]))
        && fits(per(hp[22]), per(hp[5]))
        && fits(per(hp[25]), per(hp[5]))
        && hp[20] <= hp[16]
        && hp[21] <= hp[16];
    // C3SIXTY round 9: the longest pass, and the whole machine's busy
    // processors on average (`sys_busy`, every process) less this
    // process's (`sys_other`), of `sys_cpus`.
    let pass_max = HEAP_PASS_MAX.swap(0, Relaxed) as f64 / 1e3;
    let (sys_busy, sys_cpus) = system_busy(window).unwrap_or((0.0, 0));
    let sys_other = (sys_busy - process_ms * frames / 1e3 / window).max(0.0);
    let round4 = format!(
        "{round4} heap_pass_n={:.2} heap_pass={:.2} heap_pass_named={:.2} heap_pass_slots={:.0} heap_pass_copies={:.0} \
         heap_pass_look={:.2} heap_pass_mirror={:.2} heap_pass_find={:.2} heap_pass_ask={:.2} heap_pass_cpu={:.2} \
         heap_pass_written={:.0} heap_pass_released={:.0} heap_pass_changed={:.0} heap_pass_all={:.0} heap_pass_swept={:.0} \
         heap_pass_same={:.0} heap_pass_made={:.0} heap_pass_held={:.0} heap_pass_mb={:.1} heap_pass_long={:.2} \
         heap_pass_by={pass_by} heap_pass_mirror_made={:.2} heap_pass_made_same={:.0} heap_pass_made_seen={:.0} \
         heap_pass_off={:.2} heap_pass_slices={:.2} heap_pass_moves={:.2} heap_pass_wait={:.2} heap_pass_max={pass_max:.1} \
         sys_busy={sys_busy:.2} sys_other={sys_other:.2} sys_cpus={sys_cpus} heap_pass_check={}",
        hp[0] as f64 / frames,
        per(hp[1]),
        per(hp[2]),
        hp[3] as f64 / frames,
        hp[4] as f64 / frames,
        per(hp[5]),
        per(hp[6]),
        per(hp[7]),
        per(hp[8]),
        ms_of(hp[9]),
        hp[10] as f64 / frames,
        hp[11] as f64 / frames,
        hp[12] as f64 / frames,
        hp[13] as f64 / frames,
        hp[14] as f64 / frames,
        hp[15] as f64 / frames,
        hp[16] as f64 / frames,
        hp[17] as f64 / frames,
        hp[18] as f64 / frames / 1e6,
        per(pass_long),
        per(hp[19]),
        hp[20] as f64 / frames,
        hp[21] as f64 / frames,
        per(hp[22]),
        hp[23] as f64 / frames,
        hp[24] as f64 / frames,
        per(hp[25]),
        if heap_check { "ok" } else { "off" }
    );

    // The submission by place, on the title's submit thread; what of it was
    // inside the title's `ExecuteCommandLists` against that call's own time
    // (a check: ±3 % and 0.3 ms).
    let submit_zones = &s.zones[Role::Submit as usize];
    let mut sub: Vec<(usize, u64)> = submit_zones.iter().copied().enumerate().filter(|&(_, us)| per(us) >= 0.05).collect();
    sub.sort_unstable_by(|a, b| b.1.cmp(&a.1));
    let sub_text: Vec<String> =
        sub.iter().map(|&(i, us)| format!("{}:{:.1}", crate::submitzones::NAMES.get(i).copied().unwrap_or("?"), per(us))).collect();
    let sub_sum = per(submit_zones.iter().sum());
    let execute = per(s.calls[Call::Execute as usize]);
    let sub_queue = per(s.zone_queue[Role::Submit as usize]);
    let sub_check = (sub_queue - execute).abs() <= 0.03 * execute + 0.3;
    let sub_host = per(s.host_calls[Role::Submit as usize]);
    let sub_other = per(
        s.zones.iter().enumerate().filter(|&(r, _)| r != Role::Submit as usize).map(|(_, z)| z.iter().sum::<u64>()).sum(),
    );

    // The five heaviest host thread names (ms a frame; same-named threads
    // summed). The names drop spaces, commas and colons, the line's own marks.
    let host_by = {
        let mut by: Vec<(&String, &u64)> = busy.host_by.iter().collect();
        by.sort_unstable_by(|a, b| b.1.cmp(a.1));
        let top: Vec<String> = by
            .iter()
            .take(5)
            .map(|&(name, &c)| format!("{}:{:.1}", name.replace([' ', ',', ':'], "_"), ms_of(c)))
            .collect();
        if top.is_empty() { "-".to_owned() } else { top.join(",") }
    };
    // C3SIXTY round 11: `<role>@<priority>x<threads>`.
    let prio_text = {
        let v: Vec<String> = busy.prio.iter().map(|(&(r, p), &n)| format!("{}@{p}x{n}", role_name(r))).collect();
        if v.is_empty() { "-".to_owned() } else { v.join(",") }
    };
    let split = if on() >= 2 {
        let mut hot = HOT.lock().unwrap_or_else(|e| e.into_inner()).take().unwrap_or_default();
        let names = MODULE_NAMES.lock().unwrap_or_else(|e| e.into_inner()).clone();
        critical::line(&names, ms_of); // C3BV
        let (mut sampled, mut parts, mut hots) = (0u64, Vec::new(), Vec::new());
        for (i, slot) in SPLIT.iter().enumerate() {
            let c: [u64; CLASSES] = slot.each_ref().map(|x| x.swap(0, Relaxed));
            let all: u64 = c.iter().sum();
            sampled += all;
            let busy_ms = role(SLOT_ROLES[i]);
            let f = |k: usize| if all == 0 { 0.0 } else { busy_ms * c[k] as f64 / all as f64 };
            let classes: Vec<String> = (0..CLASSES).map(|k| format!("{:.1}", f(k))).collect();
            parts.push(format!("split_{}={}", SLOT_NAMES[i], classes.join("/")));
            let mut mine: Vec<((u16, u32), u64)> =
                hot.iter().filter(|(k, _)| k.0 as usize == i).map(|(k, &v)| ((k.1, k.2), v)).collect();
            mine.sort_unstable_by(|a, b| b.1.cmp(&a.1));
            let top: Vec<String> = mine
                .iter()
                .take(HOT_SHOWN[i])
                .map(|&((m, func), v)| format!("{}:{:.1}", function_name(&names, m, func), if all == 0 { 0.0 } else { busy_ms * v as f64 / all as f64 }))
                .collect();
            hots.push(format!("hot_{}={}", SLOT_NAMES[i], if top.is_empty() { "-".into() } else { top.join(",") }));
        }
        hot.clear();
        let census: u64 = SLOT_ROLES.iter().map(|&r| busy.cycles[r as usize]).sum();
        // Where the frame threads stand, by slot: the six places with the
        // most wall time (ms a frame, summed over the slot's threads), named
        // `i/` inside a recording item or `o/` outside, the stub, then its
        // callers (`<`). The standing of a slot cannot pass its threads'
        // windows (a check).
        let park = PARK.lock().unwrap_or_else(|e| e.into_inner()).take().unwrap_or_default();
        let frame_name = |f: u64| match f >> 32 {
            1 => format!("title@{:#x}", 0x1_4000_0000u64 + (f & 0xFFFF_FFFF)),
            2 => format!("larp+{:#x}", f & 0xFFFF_FFFF),
            _ => "-".to_owned(),
        };
        let mut park_check = true;
        let mut parks = Vec::new();
        for (i, name) in SLOT_NAMES.iter().enumerate().filter(|&(i, _)| i < 4 || i == COMP_SLOT) {
            let mut mine: Vec<(&ParkKey, u64)> = park.iter().filter(|(k, _)| k.0 as usize == i).map(|(k, &v)| (k, v)).collect();
            let all: u64 = mine.iter().map(|m| m.1).sum();
            let threads = f64::from(busy.threads[SLOT_ROLES[i] as usize].max(1));
            park_check &= per(all) <= threads * frame_ms * 1.05 + 1.0;
            mine.sort_unstable_by(|a, b| b.1.cmp(&a.1));
            let top: Vec<String> = mine
                .iter()
                .take(6)
                .map(|(k, us)| {
                    let stub = if k.2 == READY { "ready".to_owned() } else { function_name(&names, k.2, k.3) };
                    let callers: Vec<String> = k.4.iter().filter(|&&f| f != 0).map(|&f| frame_name(f)).collect();
                    let callers = if callers.is_empty() { String::new() } else { format!("<{}", callers.join("<")) };
                    format!("{}/{stub}{callers}:{:.1}", if k.1 { "i" } else { "o" }, per(*us))
                })
                .collect();
            parts.push(format!("park_{name}={:.1}", per(all)));
            parks.push(format!("parks_{name}={}", if top.is_empty() { "-".into() } else { top.join(",") }));
        }
        // Kernel time per slot, of its busy time (ms a frame).
        let kern: Vec<String> = (0..SLOTS)
            .map(|i| {
                let [k, u] = [0, 1].map(|j| KERN[i][j].swap(0, Relaxed));
                let busy_ms = role(SLOT_ROLES[i]);
                format!("{:.1}", if k + u == 0 { 0.0 } else { busy_ms * k as f64 / (k + u) as f64 })
            })
            .collect();
        // The recording threads' heaviest 32-byte blocks of larp's code.
        let blocks = BLOCKS.lock().unwrap_or_else(|e| e.into_inner()).take().unwrap_or_default();
        let mut lines: Vec<(u32, u64)> = blocks.iter().map(|(&(_, block), &c)| (block, c)).collect();
        lines.sort_unstable_by(|a, b| b.1.cmp(&a.1));
        let rec_cycles = busy.cycles[Role::Recording as usize].max(1);
        let rec_busy = role(Role::Recording);
        let lines: Vec<String> =
            lines.iter().take(10).map(|&(rva, c)| format!("larp+{rva:#x}:{:.1}", rec_busy * c as f64 / rec_cycles as f64)).collect();
        // C3SIXTY round 6: the blocks of larp's two heaviest functions
        // on the recording threads (`State::stage_lists`, `State::bind` in
        // c3bench9: 9.6 and 7.1 ms, no block of theirs over 0.4 in
        // `line_rec`), each function's first eight, as
        // `larp+<function>/larp+<block>:<ms>`. Round 7: three functions (the third, `list_entry` 2.3-2.6 ms in c3bench10, was unnamed).
        let line_fn: Vec<String> = heaviest_blocks(&blocks, 3, 8)
            .into_iter()
            .map(|(function, block, c)| format!("larp+{function:#x}/larp+{block:#x}:{:.2}", rec_busy * c as f64 / rec_cycles as f64))
            .collect();
        // C3SIXTY round 4: the recording threads' time in system DLLs by
        // function and its callers (`<`): who calls the heap's allocations.
        let sysc = SYSC.lock().unwrap_or_else(|e| e.into_inner()).take().unwrap_or_default();
        let mut sysc: Vec<(&(u16, u32, [u64; 3]), u64)> = sysc.iter().map(|(k, &v)| (k, v)).collect();
        sysc.sort_unstable_by(|a, b| b.1.cmp(&a.1));
        let sysc: Vec<String> = sysc
            .iter()
            .take(6)
            .map(|((m, func, frames), c)| {
                let callers: Vec<String> = frames.iter().filter(|&&f| f != 0).map(|&f| frame_name(f)).collect();
                let callers = if callers.is_empty() { String::new() } else { format!("<{}", callers.join("<")) };
                format!("{}{callers}:{:.1}", function_name(&names, *m, *func), rec_busy * *c as f64 / rec_cycles as f64)
            })
            .collect();
        format!(
            " | {} split_cov={:.2} kern={} park_check={} | {} | {} line_rec={} line_fn={} sysc_rec={}",
            parts.join(" "),
            if census == 0 { 0.0 } else { sampled as f64 / census as f64 },
            kern.join("/"),
            if park_check { "ok" } else { "off" },
            hots.join(" "),
            parks.join(" "),
            if lines.is_empty() { "-".into() } else { lines.join(",") },
            if line_fn.is_empty() { "-".into() } else { line_fn.join(",") },
            if sysc.is_empty() { "-".into() } else { sysc.join(",") }
        )
    } else {
        String::new()
    };
    tracing::info!(
        "sixty: window_s={window:.2} frames={} frame_ms={frame_ms:.1} pres_p50={:.1} pres_p95={:.1} pres_p99={:.1} \
         pres_max={:.1} pres_sum_s={pres_sum:.2} pres_check={} | render={render:.1} render_work={render_work:.1} \
         throttle={throttle_all:.1} throttle_render={throttle_render:.1} throttle_n={:.2} update={update:.1} tick={:.1} \
         reflex_sleep={:.1} submit={submit:.1} execute={execute:.1} present_call={:.1} rec_n={} rec_sum={:.1} rec_max={rec_max:.1} \
         jobs_n={} jobs_sum={:.1} jobs_max={:.1} title_other={:.1} title_other_top=+{:#x} sleep_render={:.1} \
         sleep_rec={:.1} sleep_update={:.1} sleep_submit={:.1} sleep_jobs={:.1} sleep_other={:.1} top_sleep={top_sleep} | \
         wait_render={:.1} wait_rec={:.1} wait_submit={:.1} wait_update={:.1} wait_jobs={:.1} wait_other={:.1} \
         frame_wait={:.1} render_rest={render_rest:.1} update_rest={update_rest:.1} submit_rest={submit_rest:.1} wait_check={} \
         top_render={} top_update={} top_submit={} top_rec={} | rec_items={rec_items:.1} rec_item_wall={rec_wall:.1} \
         rec_item_cpu={rec_cpu:.1} rec_off={:.1} rec_active={rec_active:.1} rec_par={:.2} rec_check={} {round4} | sub={} \
         sub_sum={sub_sum:.1} sub_queue={sub_queue:.1} sub_check={} sub_host={sub_host:.1} sub_other={sub_other:.1} | \
         prep={:.1} card_waits={:.1} relay={:.1} land={:.1} pipelines={:.1} larp_other={:.1} host={:.1} host_top={} host_by={host_by} prio={prio_text} jobs_low={jobs_low} jobs_again={jobs_again} \
         d3dbg={:.1} d3dbg_n={} bg={bg_held} | process={process_ms:.1} seen={seen_ms:.1} unseen_pct={unseen_pct:.1} \
         cpu_check={} hw_threads={:.2} | card_idle={card_idle:.1} card_busy={card_busy:.1} card_behind={:.1} \
         card_stood={:.1} card_span_s={card_span:.2} card_check={} card_title={card_title:.1} \
         q_compute={q_compute:.2} q_both={q_both:.2} q_wait_graphics={q_wait_graphics:.2} q_wait_compute={q_wait_compute:.2} \
         q_why_graphics={why_graphics} q_why_compute={why_compute} \
         rec_span_share={rec_span_share:.2} | {pso}{split} | bound={bound} largest={largest_part} bound_share={share:.2} \
         flights={} flights2_share={:.2}",
        intervals.len(),
        at(0.5),
        at(0.95),
        at(0.99),
        at(1.0),
        if pres_check { "ok" } else { "off" },
        s.throttle_calls as f64 / frames,
        per(s.ticks),
        per(s.reflex),
        per(s.calls[Call::Present as usize]),
        busy.threads[Role::Recording as usize],
        role(Role::Recording),
        busy.threads[Role::Jobs as usize],
        role(Role::Jobs),
        ms_of(busy.most[Role::Jobs as usize]),
        role(Role::TitleOther),
        busy.other_top.1,
        per(s.sleeps[Role::Render as usize]),
        per(s.sleeps[Role::Recording as usize]),
        per(s.sleeps[Role::Update as usize]),
        per(s.sleeps[Role::Submit as usize]),
        per(s.sleeps[Role::Jobs as usize]),
        per(s.sleeps.iter().sum::<u64>()
            - [Role::Render, Role::Recording, Role::Update, Role::Submit, Role::Jobs]
                .iter()
                .map(|&r| s.sleeps[r as usize])
                .sum::<u64>()),
        per(s.waits[Role::Render as usize]),
        per(s.waits[Role::Recording as usize]),
        per(s.waits[Role::Submit as usize]),
        per(s.waits[Role::Update as usize]),
        per(s.waits[Role::Jobs as usize]),
        per(s.waits.iter().sum::<u64>()
            - [Role::Render, Role::Recording, Role::Update, Role::Submit, Role::Jobs]
                .iter()
                .map(|&r| s.waits[r as usize])
                .sum::<u64>()),
        per(s.zones.iter().map(|z| z[frame_wait_place]).sum()),
        if wait_check { "ok" } else { "off" },
        tops[0],
        tops[1],
        tops[2],
        tops[3],
        (rec_wall - rec_cpu).max(0.0),
        if rec_active > 0.0 { rec_wall / rec_active } else { 0.0 },
        if rec_check { "ok" } else { "off" },
        if sub_text.is_empty() { "-".into() } else { sub_text.join(",") },
        if sub_check { "ok" } else { "off" },
        per(s.seconds[1]),
        per(s.seconds[2]),
        role(Role::Relay),
        role(Role::Land),
        role(Role::Pipelines),
        role(Role::LarpOther),
        role(Role::Host) + role(Role::D3dBg),
        busy.host_top.1.replace(' ', "_"),
        role(Role::D3dBg),
        busy.threads[Role::D3dBg as usize],
        if unseen_pct.abs() <= 3.0 { "ok" } else { "off" },
        process_ms / frame_ms,
        per(s.card[1]),
        per(s.card[2]),
        if card_check { "ok" } else { "off" },
        flights(),
        TWO_FLIGHTS.swap(0, Relaxed) as f64 / s.throttle_calls.max(1) as f64,
    );
}

/// Round 4's sums since the last line, zeroed: the spans ([`SPANS`]), the
/// program markers ([`MARKS`]) and the fed heap's announcements ([`FEED`]).
fn take_round4() -> ([u64; 7], [u64; 2], [u64; 3], ByItem) {
    // The span's lock first, as `rec_item` takes them.
    let _span = ACTIVE.lock().unwrap_or_else(|e| e.into_inner());
    let by = BY_ITEM.lock().unwrap_or_else(|e| e.into_inner()).take().unwrap_or_default();
    (
        SPANS.each_ref().map(|x| x.swap(0, Relaxed)),
        MARKS.each_ref().map(|x| x.swap(0, Relaxed)),
        FEED.each_ref().map(|x| x.swap(0, Relaxed)),
        by,
    )
}

/// The sums since the last line, zeroed.
struct Sums {
    sleeps: [u64; ROLES],
    waits: [u64; ROLES],
    throttle: [u64; ROLES],
    throttle_calls: u64,
    reflex: u64,
    ticks: u64,
    calls: [u64; 2],
    seconds: [u64; 3],
    card: [u64; 7],
    rec: [u64; 4],
    zones: [[u64; ZONE_PLACES]; ROLES],
    zone_queue: [u64; ROLES],
    host_calls: [u64; ROLES],
    places: Option<HashMap<(u8, u8, u32), u64>>,
}

fn take_sums() -> (Vec<u32>, Sums) {
    let take = |a: &AtomicU64| a.swap(0, Relaxed);
    let intervals = std::mem::take(&mut PRESENTS.lock().unwrap_or_else(|e| e.into_inner()).1);
    let sums = Sums {
        sleeps: SLEEPS.each_ref().map(take),
        waits: WAITS.each_ref().map(take),
        throttle: THROTTLE.each_ref().map(take),
        throttle_calls: take(&THROTTLE_CALLS),
        reflex: take(&REFLEX),
        ticks: take(&TICKS),
        calls: CALLS.each_ref().map(take),
        seconds: SECONDS.each_ref().map(take),
        card: CARD.each_ref().map(take),
        rec: REC.each_ref().map(take),
        zones: ZONE_US.each_ref().map(|z| z.each_ref().map(take)),
        zone_queue: ZONE_QUEUE.each_ref().map(take),
        host_calls: HOST_CALLS.each_ref().map(take),
        places: PLACES.lock().unwrap_or_else(|e| e.into_inner()).take(),
    };
    (intervals, sums)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Roles by thread name: the layer's threads, the runtime's background
    /// threads, the host's.
    /// C3LONG: a key marked holds for [`LONG_FOR`] items unless renewed;
    /// as many keys as slots are held, one more takes the oldest's slot;
    /// keys are never 0 and read back.
    #[test]
    fn long_items_are_marked_and_forgotten() {
        let a = long_key(ItemKey(0x15b_4aa0, 0, 1));
        let b = long_key(ItemKey(0x135_3d40, 0, 65));
        assert!(a != 0 && b != 0 && a != b);
        assert_eq!(long_key(ItemKey(u32::MAX, 0, 0)), 0);
        assert_eq!(long_unkey(b), ItemKey(0x135_3d40, 0, 65));
        let base = 1 << 40;
        long_mark(a, base);
        assert!(long_marked(a, base + 10) && !long_marked(b, base + 10));
        assert!(!long_marked(a, base + LONG_FOR));
        // Every slot taken: `b` first (the oldest), `a` renewed after it.
        let n = LONG_KEYS.len() as u64;
        long_mark(b, base + 20);
        long_mark(a, base + 30);
        for i in 0..n - 2 {
            long_mark(long_key(ItemKey(0x100 + i as u32, 0, 0)), base + 40 + i);
        }
        assert!(long_marked(a, base + 100) && long_marked(b, base + 100));
        let c = long_key(ItemKey(0x93_cd10, 1, 78));
        long_mark(c, base + 200);
        assert!(long_marked(a, base + 300) && long_marked(c, base + 300) && !long_marked(b, base + 300));
    }

    #[test]
    fn threads_are_classed_by_their_names() {
        assert_eq!(by_name("larp-relay"), Role::Relay);
        assert_eq!(by_name("larp-land"), Role::Land);
        assert_eq!(by_name("larp-pipelines-3"), Role::Pipelines);
        assert_eq!(by_name("larp-pipeline-blobs"), Role::Pipelines);
        assert_eq!(by_name("larp-late-wait"), Role::LarpOther);
        assert_eq!(by_name("D3D Background Thread 4"), Role::D3dBg);
        assert_eq!(by_name("D3D12 Background Thread"), Role::Host);
        assert_eq!(by_name(""), Role::Host);
    }

    /// The census sees this process's threads, and a busy one's cycles are those the clock counts. In slices of 1 ms:
    /// one in which the system ran something else counts fewer, never more, so the fullest is the one to look at
    /// (against 50 ms of the clock as a whole this failed beside other tests, 17 to 33 ms counted).
    #[test]
    fn the_census_counts_a_busy_thread() {
        let ids = snapshot();
        // SAFETY: plain query.
        assert!(ids.contains(&unsafe { GetCurrentThreadId() }));
        let mut x = 0u64;
        let mut slice = || {
            let (cycles, clock, t) = (my_cycles(), tsc(), Instant::now());
            while t.elapsed().as_micros() < 1000 {
                x = x.wrapping_mul(6364136223846793005).wrapping_add(1);
            }
            (my_cycles() - cycles) as f64 / (tsc() - clock) as f64
        };
        let shares: Vec<f64> = (0..50).map(|_| slice()).collect();
        std::hint::black_box(x);
        let fullest = shares.iter().copied().fold(0.0, f64::max);
        assert!((0.7..1.6).contains(&fullest), "the fullest of 50 busy slices counted {fullest:.2} of its cycles: {shares:.2?}");
        // Asleep it counts next to none.
        let (cycles, clock) = (my_cycles(), tsc());
        std::thread::sleep(std::time::Duration::from_millis(50));
        let asleep = (my_cycles() - cycles) as f64 / (tsc() - clock) as f64;
        assert!(asleep < 0.1, "asleep it counted {asleep:.2}");
    }

    /// With two flights the throttle is given the token before.
    #[test]
    fn the_flights_token_is_the_one_before() {
        static LAST: AtomicU64 = AtomicU64::new(u64::MAX);
        let delay = |t: u64| delayed(&LAST, t);
        assert_eq!(delay(10), u64::MAX);
        assert_eq!(delay(11), 10);
        assert_eq!(delay(12), 11);
    }

    /// C3VRAM: the job keeper lowers the title's job workers at 0..2 and
    /// never a thread of the layer's, whatever the registry says.
    #[test]
    fn the_job_keeper_never_lowers_the_layers_threads() {
        for name in ["larp-relay", "larp-land", "larp-textures", "larp XMA decoder"] {
            assert!((-2..=15).all(|p| !keeper_lowers(name, p)), "{name}");
        }
        assert!(keeper_lowers("", 2) && keeper_lowers("", 0));
        assert!(!keeper_lowers("", -1) && !keeper_lowers("", 15));
    }

    /// C3READY: the job workers at normal with `level`, below it without;
    /// from either to the other, never over the title's own.
    #[test]
    fn the_job_workers_go_from_one_level_to_the_other() {
        assert_eq!(jobs_at(0), None);
        assert_eq!(jobs_at(CUT_LEVEL), None);
        assert_eq!(jobs_at(CUT_JOBS), Some(-1));
        assert_eq!(jobs_at(CUT_JOBS | CUT_LEVEL), Some(0));
        // One of the title's at 2: to 0 or -1, and back down when found up again.
        assert_eq!((kept_at(-1, 2, 0), kept_at(0, 2, -1), kept_at(2, 2, 0)), (Some(0), Some(-1), Some(0)));
        assert_eq!((kept_at(0, 2, 0), kept_at(-1, 2, -1)), (None, None));
        // Left alone outside the band, whatever set them there.
        assert!([-15, -2, 15].iter().all(|&now| kept_at(now, 2, 0).is_none()));
        assert_eq!(cuts_parse("jobs+level"), Some(CutsAsked::Fixed(CUT_JOBS | CUT_LEVEL)));
        assert_eq!(cut_name(CUT_ORDER | CUT_READY), "order+ready");
        // One state a line, each pass beginning one further on.
        assert_eq!(cuts_parse("windows:jobs,jobs+level,none"), Some(CutsAsked::Windows(vec![CUT_JOBS, CUT_JOBS | CUT_LEVEL, 0])));
        let turns = |pass| (0..4).map(|line| window_state(&[7, 8, 9], pass, line)).collect::<Vec<_>>();
        assert_eq!([turns(1), turns(2), turns(3), turns(4)], [[7, 8, 9, 7], [8, 9, 7, 8], [9, 7, 8, 9], [7, 8, 9, 7]]);
        assert_eq!(CUT_WORDS.iter().fold(0, |all, w| all | w.1), CUT_ALL);
    }

    /// `LARP_SIXTY_BG`: its values, and its turns of four lines.
    #[test]
    fn the_background_switch_reads_and_turns() {
        assert_eq!(bg_parse("off"), Some((Bg::Off, false)));
        assert_eq!(bg_parse(" low-turns "), Some((Bg::Low, true)));
        assert_eq!(bg_parse("1"), None);
        let turns: Vec<Bg> = (0..10).map(|n| bg_state(n, (Bg::Off, true))).collect();
        assert_eq!(turns[..4], [Bg::Normal; 4]);
        assert_eq!(turns[4..8], [Bg::Off; 4]);
        assert_eq!(turns[8..], [Bg::Normal; 2]);
        assert!((0..10).all(|n| bg_state(n, (Bg::Low, false)) == Bg::Low));
    }

    /// C3EHOOK: a line of `LARP_SIXTY` put the cuts back that the live line had changed.
    #[cfg(feature = "monitors")]
    #[test]
    fn a_line_leaves_what_was_changed_live() {
        // (A cut that no test asks for.)
        let named = |now: &str| now.split('+').any(|w| w == "bytitle");
        assert!(!named(&live_cuts("").unwrap()));
        assert!(named(&live_cuts("+bytitle").unwrap()));
        cuts_step();
        assert!(named(&live_cuts("").unwrap()));
        assert!(!named(&live_cuts("-bytitle").unwrap()));
    }

    /// C3SIXTY round 4: `LARP_SIXTY_CUTS` reads its words, and `turns` goes
    /// none, marks, feed, both, four lines each, then again.
    #[test]
    fn the_cuts_switch_reads_and_turns() {
        use CutsAsked::{Fixed, Passes, Turns};
        assert_eq!(cuts_parse("marks"), Some(Fixed(CUT_MARKS)));
        assert_eq!(cuts_parse(" feed "), Some(Fixed(CUT_FEED)));
        assert_eq!(cuts_parse("marks,feed"), Some(Fixed(CUT_MARKS | CUT_FEED)));
        assert_eq!(cuts_parse("turns"), Some(Turns));
        assert_eq!(cuts_parse("1"), None);
        assert_eq!(cuts_parse(""), None);
        // C3SIXTY round 6: both are the default; `none` switches them off.
        assert_eq!(cuts_parse("none"), Some(Fixed(0)));
        assert_eq!(cuts_parse("none,marks"), Some(Fixed(CUT_MARKS)));
        assert_eq!(CUTS_BASE & !(CUT_PACE | CUT_PICTURE), CUT_MARKS | CUT_FEED | CUT_JOBS | CUT_RUNS);
        assert!([0, 1, 2].iter().all(|&p| lowered_from(p)) && [-2, -1, 15].iter().all(|&p| !lowered_from(p)));
        let turns: Vec<Cuts> = (0..18).map(|n| cuts_state(n, &Turns)).collect();
        assert_eq!(turns[..4], [0; 4]);
        assert_eq!(turns[4..8], [CUT_MARKS; 4]);
        assert_eq!(turns[8..12], [CUT_FEED; 4]);
        assert_eq!(turns[12..16], [CUT_MARKS | CUT_FEED; 4]);
        assert_eq!(turns[16..], [0; 2]);
        assert!((0..9).all(|n| cuts_state(n, &Fixed(CUT_FEED)) == CUT_FEED));
        assert_eq!(cut_name(CUT_MARKS | CUT_FEED), "marks+feed");
        // C3SIXTY round 5: one state a bench pass, the list again past its end.
        let both = CUT_MARKS | CUT_FEED;
        assert_eq!(cuts_parse("passes:none,marks+feed,marks+feed,none"), Some(Passes(vec![0, both, both, 0])));
        assert_eq!(cuts_parse("passes: feed , none"), Some(Passes(vec![CUT_FEED, 0])));
        // C3SIXTY round 11: the job workers' cut.
        let all = CUT_MARKS | CUT_FEED | CUT_JOBS;
        assert_eq!(
            cuts_parse("passes:marks+feed,marks+feed+jobs,marks+feed+jobs,marks+feed"),
            Some(Passes(vec![both, all, all, both]))
        );
        assert_eq!(cuts_parse("jobs"), Some(Fixed(CUT_JOBS)));
        assert_eq!(cut_name(all), "marks+feed+jobs");
        assert_eq!(cut_name(CUT_JOBS), "jobs");
        // C3DEFER: off by default (C3TRIM: c3trim2), read by name.
        assert_eq!(CUTS_DEFAULT & (CUT_DEFER | CUT_CLOSE), 0);
        assert_eq!(cuts_parse("marks+feed+jobs+defer"), Some(Fixed(all | CUT_DEFER)));
        assert_eq!(cut_name(all | CUT_DEFER), "marks+feed+jobs+defer");
        assert_eq!(CUTS_DEFAULT & CUT_RUNS, CUT_RUNS);
        assert_eq!(cuts_parse("passes:marks+feed+jobs+runs"), Some(Passes(vec![all | CUT_RUNS])));
        assert_eq!(cut_name(all | CUT_RUNS), "marks+feed+jobs+runs");
        let nine = (1 << 9) - 1;
        assert_eq!(cut_name(nine & !CUT_CLOSE & !CUT_LONG & !CUT_PACE & !CUT_PICTURE), "marks+feed+jobs+defer+runs");
        // C3HELP: the drain at close, read by name.
        let six = nine & !CUT_LONG & !CUT_PACE & !CUT_PICTURE;
        assert_eq!(cuts_parse("passes:marks+feed+jobs+defer+runs+close"), Some(Passes(vec![six])));
        assert_eq!(cut_name(six), "marks+feed+jobs+defer+runs+close");
        // C3LONG and C3BEAT: `pace` on by default, `long` until C3CPU, read by name;
        // every state named.
        let before = all | CUT_RUNS;
        assert_eq!(CUTS_BASE, before | CUT_PACE | CUT_PICTURE);
        assert_eq!(cuts_parse("passes:marks+feed+jobs+runs+long"), Some(Passes(vec![before | CUT_LONG])));
        assert_eq!(cut_name(before | CUT_LONG), "marks+feed+jobs+runs+long");
        assert_eq!(cut_name(nine), "marks+feed+jobs+defer+runs+close+long+pace+picture");
        // C3PICTURE: the beat at the picture, on by default (c3pic3), read by name.
        assert_eq!(cuts_parse("passes:marks+feed+jobs+runs+pace+picture"), Some(Passes(vec![CUTS_BASE])));
        assert_eq!(cut_name(CUT_LONG | CUT_PICTURE), "long+picture");
        assert_eq!(cuts_parse("passes:marks+feed+jobs+runs+pace"), Some(Passes(vec![CUTS_BASE & !CUT_PICTURE])));
        assert_eq!(cut_name(CUTS_BASE), "marks+feed+jobs+runs+pace+picture");
        // C3DROPIT: the ports on by default (c3dropit3-4), and those that are not.
        let off = CUT_DEFER | CUT_CLOSE | CUT_OBJ_PLACE | CUT_LEAN | CUT_SWEEP | CUT_WAITS
            | CUT_READY
            // C3BV: no gain in a run.
            | CUT_BOOST
            | CUT_STILL
            // C3V9: nothing to do in a run.
            | CUT_SURPLUS
            // C3CH3: bursts of decoding inside the sound's mix.
            | CUT_OPUS
            // C3CPU: the companions take processors from the jobs that set the frame.
            | CUT_LONG
            // C4STEPS: no gain (c4steps1, c4steps2).
            | CUT_STEPS
            | CUT_ROOTS
            // C4STEPS: for a processor of two halves.
            | CUT_SIDES
            | CUT_HALVES
            // C4STEPS: no gain (c4steps2).
            | CUT_COMPUTE
            // C4CARD: `heavy` in its place.
            | CUT_SIDE
            // C4SECOND: nothing without `LARP_SECOND_FORM`.
            | CUT_SECOND
            // C4ASYNC: nothing without the title's async compute.
            | CUT_BYTITLE
            // C3EHOOK: counts, and changes nothing.
            | CUT_RTSUNCOPY;
        assert_eq!(jobs_at(CUTS_DEFAULT), Some(0));
        assert_eq!((CUTS_DEFAULT & CUTS_BASE, CUTS_DEFAULT), (CUTS_BASE, CUT_ALL & !off));
        assert_eq!(cut_name(0), "none");
        assert!((0..=nine).all(|b| cut_bits(cut_name(b)) == Some(b)));
        // Every word has a bit of its own, and each reads back beside the default cuts.
        assert_eq!(CUT_WORDS.iter().fold(0, |a, w| a ^ w.1), CUT_ALL);
        assert!(CUT_WORDS.iter().all(|w| cut_bits(cut_name(CUTS_DEFAULT | w.1)) == Some(CUTS_DEFAULT | w.1)));
        assert_eq!(cut_bits("marks+nothing"), None);
        // C3BV: `base`, `bv` and a word taken away.
        assert_eq!(cut_bits("base"), Some(CUTS_DEFAULT & !CUTS_BV & !CUTS_V9));
        assert_eq!(cut_bits("base+bv"), Some((CUTS_DEFAULT & !CUTS_V9) | CUT_OPUS));
        assert_eq!(cut_bits("base+bv+-weigh+-opus"), Some(CUTS_DEFAULT & !CUTS_V9 & !CUT_WEIGH));
        assert_eq!(cut_bits("base+-nothing"), None);
        // C3V9: `now` and the ports of vodka 0.9.
        assert_eq!((CUTS_V9 & CUTS_BV, CUTS_V9.count_ones()), (0, 8));
        assert_eq!(cut_bits("now"), Some(CUTS_DEFAULT));
        assert_eq!(cut_bits("now+-v9"), cut_bits("base+bv+-opus"));
        assert_eq!(cut_bits("now+v9"), Some(CUTS_DEFAULT | CUT_SURPLUS));
        assert_eq!(cut_bits("now+v9+-warm"), Some((CUTS_DEFAULT | CUTS_V9) & !CUT_WARM));
        assert_eq!(cut_bits("now+-pace"), Some(CUTS_DEFAULT & !CUT_PACE));
        assert_eq!(cuts_parse("now+-weigh"), Some(Fixed(CUTS_DEFAULT & !CUT_WEIGH)));
        // C3RECALL (removed: c3recall1, 1.4 % of builds): the word is not read.
        assert_eq!(cuts_parse("recall"), None);
        assert_eq!(cuts_parse("passes:"), None);
        assert_eq!(cuts_parse("passes:none,fast"), None);
        let list = [0, both];
        assert_eq!((1..=5).map(|p| pass_state(&list, p)).collect::<Vec<_>>(), [0, both, 0, both, 0]);
        assert_eq!(pass_state(&list, 0), 0);
        assert_eq!(cuts_state(7, &Passes(vec![CUT_FEED, 0])), CUT_FEED);
    }

    /// C3SIXTY round 5: a ring item names its draw list's function (as a
    /// title offset), its int and its slot; a function outside the image is
    /// `other`; a full table takes new keys under their function alone.
    #[test]
    fn a_ring_item_is_named_by_its_draw_list() {
        let image = vec![0u8; 0x1000];
        let (base, len) = (image.as_ptr() as usize, image.len());
        let mut list = [0u8; 0x20];
        list[8..16].copy_from_slice(&(base + 0x123).to_le_bytes());
        list[0x18..0x1c].copy_from_slice(&7u32.to_le_bytes());
        list[0x1c..0x20].copy_from_slice(&42u32.to_le_bytes());
        let item = [list.as_ptr() as usize, 0, 0, 0];
        let key = item_key_in(item.as_ptr() as usize, base, len);
        assert_eq!(key, ItemKey(0x123, 7, 42));
        assert_eq!(key_name(key), "title@0x140000123/7/42");
        list[8..16].copy_from_slice(&0x10usize.to_le_bytes());
        let item = [list.as_ptr() as usize, 0, 0, 0];
        assert_eq!(item_key_in(item.as_ptr() as usize, base, len).0, u32::MAX);
        assert_eq!(item_key_in(0, base, len), ItemKey(u32::MAX, 0, 0));
        let mut map = HashMap::new();
        for i in 0..BY_ITEM_KEYS as u32 + 3 {
            add_by(&mut map, ItemKey(5, i, 0), 10);
        }
        assert_eq!(map.len(), BY_ITEM_KEYS + 1);
        assert_eq!(map[&ItemKey(5, u32::MAX, u32::MAX)], 30);
        let (top, sum) = top_keys(&map, 1, |us| us as f64 / 1e3);
        assert_eq!(top, "title@0x140000005/*/*:0.0");
        assert_eq!(sum, 10 * (BY_ITEM_KEYS as u64 + 3));
    }

    /// The functions of this test's own executable: the address of a
    /// function of it lies in an entry, and code outside every entry goes
    /// to its 256-byte block.
    #[test]
    fn a_function_is_found_by_its_table() {
        use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
        // SAFETY: the process's own module.
        let base = unsafe { GetModuleHandleW(std::ptr::null()) } as usize;
        let table = functions(base);
        assert!(table.len() > 100, "{} functions", table.len());
        assert!(table.windows(2).all(|w| w[0].0 <= w[1].0));
        let (begin, end) = table[table.len() / 2];
        assert_eq!(function_of(&table, begin + (end - begin) / 2), begin);
        assert_eq!(function_of(&[(0x100, 0x200)], 0x345), 0x8000_0300);
        assert_eq!(function_of(&[(0x100, 0x200)], 0x150), 0x100);
    }

    /// C3SIXTY round 6: a block is named by its first byte, but not before
    /// its function's start (c3bench9's `write_fmt<Stderr>` block 0x509e20
    /// was `larp_read_in_place` at 0x509e30); `line_fn` takes the heaviest
    /// functions' heaviest blocks, and none of code outside every function.
    #[test]
    fn a_block_stays_in_its_function_and_the_heaviest_lead() {
        assert_eq!(block_of(0x509e3b, 0x509e30), 0x509e30);
        assert_eq!(block_of(0x509e4b, 0x509e30), 0x509e40);
        assert_eq!(block_of(0x509e2b, 0x509d60), 0x509e20);
        assert_eq!(block_of(0x345, 0x8000_0300), 0x340);
        let blocks: HashMap<(u32, u32), u64> = [
            ((0x100, 0x100), 5),
            ((0x100, 0x120), 9),
            ((0x200, 0x200), 3),
            ((0x200, 0x220), 3),
            ((0x200, 0x240), 3),
            ((0x300, 0x300), 1),
            ((0x8000_0400, 0x400), 50),
        ]
        .into_iter()
        .collect();
        assert_eq!(heaviest_blocks(&blocks, 2, 2), [(0x100, 0x120, 9), (0x100, 0x100, 5), (0x200, 0x200, 3), (0x200, 0x220, 3)]);
        assert_eq!(heaviest_blocks(&blocks, 1, 8).len(), 2);
        assert!(heaviest_blocks(&HashMap::new(), 2, 8).is_empty());
    }

    /// A submission's places: a stage stops while a place inside it runs,
    /// and the time inside the title's `ExecuteCommandLists` is counted
    /// apart. (The cores of `zone_enter`/`zone_to`, which `LARP_SIXTY`
    /// gates.) Counted for this thread's role, which no other test of
    /// this module's has.
    #[test]
    fn the_submission_places_are_timed_exclusively() {
        use crate::submitzones::Place;
        // SAFETY: plain query.
        register(unsafe { GetCurrentThreadId() }, Role::Submit, 0);
        let role = Role::Submit as usize;
        let take = |p: Place| ZONE_US[role][p as usize].swap(0, Relaxed);
        ZONE_QUEUE[role].swap(0, Relaxed);
        for p in [Place::Queue, Place::Lock, Place::Steps, Place::Land] {
            take(p);
        }
        // Spins, not sleeps: a sleep's length is the timer's.
        let spin = |ms: u64| {
            let t = Instant::now();
            while t.elapsed().as_millis() < u128::from(ms) {
                std::hint::spin_loop();
            }
        };
        push_zone(Place::Queue as usize);
        spin(5);
        push_zone(Place::Lock as usize);
        to_zone(Place::Steps as usize);
        spin(10);
        push_zone(Place::Land as usize);
        spin(5);
        zone_leave();
        spin(5);
        zone_leave();
        zone_leave();
        let (queue, lock, steps, land) = (take(Place::Queue), take(Place::Lock), take(Place::Steps), take(Place::Land));
        assert!((5_000..7_000).contains(&queue), "queue {queue} us");
        assert!(lock < 500, "lock {lock} us");
        assert!((15_000..18_000).contains(&steps), "steps {steps} us");
        assert!((5_000..7_000).contains(&land), "land {land} us");
        let inside = ZONE_QUEUE[role].swap(0, Relaxed);
        assert_eq!(inside, queue + lock + steps + land, "inside the queue: every part");
        ZONES.with(|z| assert!(z.borrow().is_empty()));
    }

    /// One frame's unwind from its codes: `push rbx`, `push rbp`, `sub
    /// rsp, 0x28` (codes in reverse), then an info chained to one that
    /// saved rsi at 0x10 of the frame.
    #[test]
    fn a_frame_unwinds_by_its_codes() {
        let at = 0x1000usize;
        let mut stack = vec![0u8; 0x80];
        let put = |s: &mut Vec<u8>, o: usize, v: u64| s[o..o + 8].copy_from_slice(&v.to_le_bytes());
        put(&mut stack, 0x10, 0x5151); // rsi saved by the chained info
        put(&mut stack, 0x28, 0xBEEF); // rbp
        put(&mut stack, 0x30, 0xB0B0); // rbx
        put(&mut stack, 0x38, 0x1_4000_1234); // return address
        // Info at 0: version 1, chained (flag 4 << 3); three codes; no frame register.
        // Codes: alloc small 0x28 (op 2, info 4) at 8, push rbp (op 0, info 5) at 4,
        // push rbx (op 0, info 3) at 1; then the chained entry (begin, end, info 0x40).
        let mut image = vec![0u8; 0x60];
        image[0..4].copy_from_slice(&[1 | 4 << 3, 8, 3, 0]);
        image[4..10].copy_from_slice(&[8, 2 | 4 << 4, 4, 5 << 4, 1, 3 << 4]);
        image[0x0C..0x18].copy_from_slice(&[0, 0, 0, 0, 0, 0, 0, 0, 0x40, 0, 0, 0]);
        // Chained info at 0x40: save rsi (op 4, info 6) at slot 2 (0x10).
        image[0x40..0x48].copy_from_slice(&[1, 0, 2, 0, 0, 4 | 6 << 4, 2, 0]);
        let bytes = |rva: u32, n: usize| image.get(rva as usize..rva as usize + n).map(<[u8]>::to_vec);
        let mut regs = [0u64; 16];
        regs[4] = at as u64;
        let copy = StackCopy { at, bytes: &stack };
        let ret = unwind_frame(&mut regs, &copy, 0, u32::MAX, &bytes);
        assert_eq!(ret, Some(0x1_4000_1234));
        assert_eq!((regs[5], regs[3], regs[6]), (0xBEEF, 0xB0B0, 0x5151));
        assert_eq!(regs[4], at as u64 + 0x40);
        // A stack that ends early: no return address.
        let short = StackCopy { at, bytes: &stack[..0x30] };
        regs[4] = at as u64;
        assert_eq!(unwind_frame(&mut regs, &short, 0, u32::MAX, &bytes), None);
        // Stopped in the prolog at offset 4 (both pushes ran, not the
        // allocation): rbp at the pointer, rbx after it, then the return.
        let mut early = vec![0u8; 0x20];
        put(&mut early, 0, 0xBEEF);
        put(&mut early, 8, 0xB0B0);
        put(&mut early, 0x10, 0x1_4000_5678);
        let mut regs = [0u64; 16];
        regs[4] = at as u64;
        let ret = unwind_frame(&mut regs, &StackCopy { at, bytes: &early }, 0, 4, &bytes);
        assert_eq!(ret, Some(0x1_4000_5678));
        assert_eq!((regs[5], regs[3], regs[4]), (0xBEEF, 0xB0B0, at as u64 + 0x18));
    }

    #[inline(never)]
    fn parked_here(event: usize) {
        use windows_sys::Win32::System::Threading::{INFINITE, WaitForSingleObject};
        // SAFETY: an event handle the test owns.
        unsafe { WaitForSingleObject(event as HANDLE, INFINITE) };
        std::hint::black_box(event);
    }

    /// C3NORT round 3: a parked thread's stack as the window watch says it: its system call
    /// first, and the test's own code (`larp`) among the frames, the thread running on after.
    #[test]
    fn a_parked_threads_stack_is_said_by_module() {
        use windows_sys::Win32::System::Threading::{CreateEventW, SetEvent};
        // SAFETY: plain calls; the handles are the test's own.
        unsafe {
            let event = CreateEventW(std::ptr::null(), 1, 0, std::ptr::null()) as usize;
            let (tx, rx) = std::sync::mpsc::channel();
            let waiter = std::thread::spawn(move || {
                tx.send(GetCurrentThreadId()).unwrap();
                parked_here(event);
            });
            let tid = rx.recv().unwrap();
            std::thread::sleep(std::time::Duration::from_millis(100));
            let text = stack_text(tid, 16).expect("a stack");
            assert!(text.contains(" <- ") && text.contains("larp+0x"), "{text}");
            assert!(stack_text(GetCurrentThreadId(), 16).is_none(), "not its own thread");
            SetEvent(event as HANDLE);
            waiter.join().unwrap();
            CloseHandle(event as HANDLE);
        }
    }

    /// A thread parked in `WaitForSingleObject` is found after `syscall`,
    /// and its copied stack unwinds to the function that waits (this test
    /// executable is "larp", tag 2).
    #[test]
    fn a_parked_thread_is_unwound_to_its_waiter() {
        use windows_sys::Win32::System::Diagnostics::Debug::{
            CONTEXT, CONTEXT_CONTROL_AMD64, CONTEXT_INTEGER_AMD64, GetThreadContext,
        };
        use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
        use windows_sys::Win32::System::Threading::{CreateEventW, ResumeThread, SetEvent, SuspendThread};
        #[repr(C, align(16))]
        struct Aligned(CONTEXT);
        // SAFETY: plain calls; the handles are the test's own.
        unsafe {
            let event = CreateEventW(std::ptr::null(), 1, 0, std::ptr::null()) as usize;
            let (tx, rx) = std::sync::mpsc::channel();
            let waiter = std::thread::spawn(move || {
                tx.send(GetCurrentThreadId()).unwrap();
                parked_here(event);
            });
            let tid = rx.recv().unwrap();
            std::thread::sleep(std::time::Duration::from_millis(100));
            let handle = OpenThread(THREAD_SUSPEND_RESUME | THREAD_GET_CONTEXT | THREAD_QUERY_LIMITED_INFORMATION, 0, tid);
            assert!(!handle.is_null());
            let mut context: Aligned = std::mem::zeroed();
            context.0.ContextFlags = CONTEXT_CONTROL_AMD64 | CONTEXT_INTEGER_AMD64;
            assert_ne!(SuspendThread(handle), u32::MAX);
            assert_ne!(GetThreadContext(handle, &mut context.0), 0);
            let rip = context.0.Rip as usize;
            let parked = ((rip - 2) as *const [u8; 2]).read_unaligned() == [0x0F, 0x05];
            let rsp = context.0.Rsp as usize;
            let top = stack_top(rsp);
            let n = top.saturating_sub(rsp).min(STACK_COPY);
            let mut copy = vec![0u8; STACK_COPY];
            std::ptr::copy_nonoverlapping(rsp as *const u8, copy.as_mut_ptr(), n);
            ResumeThread(handle);
            assert!(parked, "the waiter's rip {rip:#x} is not after a syscall");
            assert!(n > 256, "{n} bytes of stack copied");
            let own = GetModuleHandleW(std::ptr::null()) as usize;
            let mut modules = Modules(Vec::new());
            let frames = callers(&context.0, &StackCopy { at: rsp, bytes: &copy[..n] }, &mut modules, own);
            let f = parked_here as *const () as usize - own;
            assert!(
                frames.iter().any(|&fr| fr >> 32 == 2 && ((fr & 0xFFFF_FFFF) as usize).wrapping_sub(f) < 0x100),
                "the callers {frames:x?} do not hold parked_here at +{f:#x}"
            );
            SetEvent(event as HANDLE);
            waiter.join().unwrap();
            CloseHandle(handle);
            CloseHandle(event as HANDLE);
        }
    }
}
