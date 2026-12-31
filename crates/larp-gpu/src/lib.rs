//! D3D12.X on host D3D12.
//!
//! D3D12.X records commands from code inlined into the title, which writes
//! packets into the command list while its put pointer is below a limit and
//! calls the list's method otherwise. Our lists keep the limits at zero, so
//! every command arrives here as a call, to be run on host D3D12. The
//! title's GPU addresses are CPU addresses (console memory is unified).
//!
//! [`device`] is the device object titles create, [`dxgi`] its adapter side,
//! [`resource`] heaps and resources, [`fence`] fences, [`queue`] command
//! queues, [`list`] command allocators and lists, [`descriptor`]
//! descriptor heaps, [`root`] root signatures, [`query`] query heaps,
//! [`signature`] command signatures, [`pipeline`] pipeline states,
//! [`frame`] frame pacing, [`object`] what all console graphics objects
//! share, [`console`] which console model the title sees. Planned:
//! `present` (swap chain).

/// C3MAP: the start of a call of the title's into the layer: timed
/// by name and thread ([`apitime`], `LARP_SIXTY`) and a fine Tracy zone of
/// that name (`LARP_TRACY_FINE=1`); both end with the guard.
macro_rules! api {
    ($name:literal) => {
        (crate::apitime::enter($name), larp_tracy::zone_fine!($name))
    };
}

#[cfg(feature = "monitors")]
pub mod ask; // C3LIVE
mod background;
mod apart; // C3BV
mod submitzones;
// C3SIXTY: the frame's time by thread, wait and card (`LARP_SIXTY`).
pub mod sixty;
pub mod v09; // C3V9
pub mod titletune; // C3GAMECPU
pub mod titleroots; // C4STEPS
pub mod framewaits;
#[cfg(feature = "aftermath")]
mod aftermath;
mod allocators;
mod askwhy;
mod texcut; // C3DROPIT
mod texearly; // C3DROPIT
mod texheap;
mod barriers;
mod cardwaits; // C3DROPIT
mod byteviews;
pub mod nvprofile;
// (ours, C3BENCH) The benchmark's host side: the trainer's marks, the title's presents between
// them (docs/topics/benchmark.md).
pub mod benchend;
pub mod benchhud;
pub mod benchrun;
mod pix;
mod made;
mod heaps;
// C3DROPIT: host copies and heaps made ahead (cuts `slabs`, `ahead`, `sweep`).
mod heapahead;
mod copyslab;
mod onemaker;
mod onemaking;
mod bufahead;
mod copyline;
mod sparse;
// C3PORT (ours): lessons of cores 1-2 ported behind switches, with their counters.
mod ported;
pub mod cardmem;
mod hostmem;
mod poolheap;
#[cfg(feature = "monitors")]
mod poolheld; // C3HUNT
pub mod heapfeed;
// C3BEAT: the title's flip wait on an even beat (cut `pace`).
mod pace;
mod picpace; // C3PICTURE
/// What ends the host's render passes, counted.
#[cfg(feature = "diagnostics")]
mod passes;
pub mod pager;
pub mod pieces;
/// Streamed mip levels on the card, under handles (in the title's memory's place).
pub mod mips;
/// Mip level sets the title goes back to, named (C3WALLGUNS).
mod mipreturns;
mod bufobj;
/// The title's freed view slots, held back from its pool while lists in flight can name them.
pub mod slotfree;
/// C3HUNT: the title's persistent tables let go of what they show of a pool given back.
mod staleslots;
/// Diagnostics: what each host descriptor shows, and those that show a destroyed object.
mod shows;
/// Diagnostics: the slots a material's texture-index table names, by what each names.
#[cfg(feature = "diagnostics")]
pub mod tableslots;
pub mod bvh;
pub mod dlss;
pub mod dlss5; // C3DLSS5
pub mod rr; // C3RR
mod gbuffer; // C3RR
mod rrdecode; // C3RR
mod rrhit; // C3RR
#[cfg(feature = "capture")]
mod raysave; // C3NIGHT
pub mod rrraw; // C3RAW
pub mod pt; // C3PT
pub mod dlssfg;
pub mod fgsettle; // C3DLSS5 (C3LESSONS)
pub mod ffx;
pub mod fsr;
mod fsrfg;
mod xess; // C3XEFG
pub mod capture;
pub mod console;
pub mod copyback;
#[cfg(feature = "diagnostics")]
mod constcheck;
#[cfg(feature = "diagnostics")]
pub mod passrec;
#[cfg(feature = "diagnostics")]
mod copystat;
pub mod descriptor;
pub mod device;
mod draw;
pub mod bindcount; // C3DROPIT
mod bindfast; // C3DROPIT
pub mod dxgi;
pub mod fence;
pub mod frame;
mod finals;
pub mod cardzones;
mod cardorder; // C4CARD
#[cfg(test)]
mod frontbench; // C4CARD
mod fillclose;
mod formatviews;
mod halves;
mod defer;
mod passahead; // C3DROPIT
mod apitime; // C3MAP
pub mod itemorder; // C3DROPIT
mod weigh; // C3BV
pub use rt::tables_made; // C3LMB
pub use safecopy::named_counts; // C3LMB
pub mod lmbparts; // C3LMB
pub mod threadset; // C3DROPIT
pub mod threadsides; // C4STEPS
mod host;
pub use host::resetdrop::drain_reset_drops; // C3HUNT
#[cfg(feature = "monitors")]
pub mod resetspan; // C3HUNT
#[cfg(feature = "monitors")]
mod resetwarm; // C3HUNT
mod windowwait; // C3LOOSE
mod windowwatch; // C3NORT round 3
mod indirect;
pub mod list;
#[cfg(feature = "diagnostics")]
mod loopreport;
pub mod object;
pub mod overlay;
pub mod pipeline;
mod primitive;
pub mod query;
pub mod queue;
mod queues;
pub mod reflex;
pub mod streamline;
pub mod regions;
pub mod resource;
pub mod root;
pub mod rootsize;
mod rt;
mod sampler;
mod sunrays; // C3LIGHT
pub mod lamphistory; // C3HUNT
mod lightlater; // C3HUNT
pub mod sway; // C3LIGHT
pub mod farcut; // C3LIGHT
pub mod jitter; // C3LIGHT
pub mod trial; // C3LIGHT
pub mod shader_cache;
pub mod shader_replace;
pub mod sharpen;
pub mod hdr; // C3HDR
pub mod nort; // C3NORT
pub mod openings; // C3NORT
mod memory;
// C3EXTRAS (ours): the picture meters (`VICTORY_METERS`).
mod meters;
#[cfg(feature = "monitors")]
pub mod livefeed; // C3LIVE
mod shadow;
mod safecopy;
mod staging;
#[cfg(feature = "diagnostics")]
mod nullviews;
#[cfg(feature = "diagnostics")]
mod skinstat;
pub mod signature;
pub mod texevents;
#[cfg(feature = "diagnostics")]
mod pickwatch;
#[cfg(feature = "diagnostics")]
mod texlevels;
mod texture;
mod titleviews;
mod planes;
mod stall;
// C3ERRORS: the title's waits noted for a stall's report (`larp-hle` `waits.rs`).
pub use stall::{Noted, title_waiting};
pub mod streamed;
pub mod tablefill;
mod vmcalls;
mod watch;
pub mod wcheap;
pub mod wcdemand;
mod wckeep; // C3DROPIT
#[cfg(feature = "diagnostics")]
mod writers;

pub use host::{alt_enter, ask_window_mode, on_every_report, on_failure, on_frame_thread, on_report, on_window_input, title_window, window_input};
pub use windowwait::{window_made, window_pumped, window_slept, window_wait}; // C3LOOSE
pub use windowwatch::over_ours; // C3FRONT2
pub use hostmem::title_wc_heap;
/// C3LMB: the machine's memory in bytes.
pub fn ram_total() -> Option<u64> {
    host::physical_ram().map(|(total, _)| total)
}
pub use pipeline::sun_shadows; // C3LIGHT
pub use sampler::{finer as sampler_finer, points as sampler_points, second_bias as sampler_second_bias, second_biases as sampler_second_biases, slants, slants_asked};
/// C3LMB: the title's streaming pool: bytes in use, and its budget.
pub fn pager_pool() -> Option<[u64; 2]> {
    pager::pool()
}
pub mod poolroom; // C3LMB
pub use titleviews::{title_memory_view, title_memory_view_longer};
/// For the runtime's changes of mapping (`larp-hle` xmem): `f`, a call
/// that maps (`unmap` false) or takes away (true) a view of title memory,
/// timed with our own memory-map calls in diagnostics builds.
pub fn mapping_call<T>(unmap: bool, f: impl FnOnce() -> T) -> T {
    let _zone = if unmap {
        larp_tracy::zone!("title memory: unmap a view")
    } else {
        larp_tracy::zone!("title memory: map a view")
    };
    vmcalls::timed(f, |_| if unmap { vmcalls::Vm::Unmap } else { vmcalls::Vm::Map })
}
/// The runtime's memory-map calls other than mapping a view into a
/// placeholder and taking one away ([`mapping_call`]).
#[derive(Clone, Copy)]
pub enum MappingCall {
    /// Splitting a placeholder around a range before mapping a view there,
    /// or joining the placeholders a range lies over.
    Split,
}
/// For the runtime's other memory-map calls: `f`, a call of kind `kind`,
/// timed with our own memory-map calls in diagnostics builds; `ok` says
/// whether it did what it was asked (a split that failed is counted apart).
pub fn mapping_call_of<T>(kind: MappingCall, f: impl FnOnce() -> T, ok: impl FnOnce(&T) -> bool) -> T {
    let _zone = match kind {
        MappingCall::Split => larp_tracy::zone!("title memory: split a placeholder"),
    };
    vmcalls::timed(f, |r| match kind {
        MappingCall::Split if ok(r) => vmcalls::Vm::Split,
        MappingCall::Split => vmcalls::Vm::SplitFailed,
    })
}
/// Diagnostics, for the runtime's changes of mapping: counts `n` under
/// `what` (0 scattered mappings, 1 their pages, 2 their runs of addresses
/// that follow one another, 3 pages mapped where they are shown already,
/// 4 placeholder splits not made as the range was known to be one
/// placeholder, 5 of those mappings failing all the same).
pub fn mapping_note(what: usize, n: u64) {
    #[cfg(feature = "diagnostics")]
    vmcalls::mapping_note(what, n);
    #[cfg(not(feature = "diagnostics"))]
    let _ = (what, n);
}
/// Where a change of title memory's mapping comes from ([`mapping_change`]).
#[derive(Clone, Copy)]
pub enum MappingOrigin {
    /// `XMemMapPhysicalPages` called by `XMemMapPhysicalPagesScatter`, page
    /// by page.
    Scatter,
    /// `XMemMapPhysicalPages` called by the title, returning to `at`; the
    /// title's image is at `image` (0 unknown).
    Title { at: usize, image: usize },
}
/// Diagnostics: one change of title memory's mapping from `origin`, mapping
/// (`map`) or clearing `pages` pages.
pub fn mapping_change(origin: MappingOrigin, map: bool, pages: u64) {
    #[cfg(feature = "diagnostics")]
    vmcalls::mapping_change(origin, map, pages);
    #[cfg(not(feature = "diagnostics"))]
    let _ = (origin, map, pages);
}
pub use watch::{
    ViewShort, kernel_write_begins, kernel_wrote, title_memory_reading, title_memory_remapped,
    title_memory_remapping,
    title_memory_view_again, title_memory_view_call, title_memory_view_cut, title_memory_view_short,
};
