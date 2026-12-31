//! Implementations, one module per area of the console API.
//!
//! Adding an API: write an `extern "system"` function named exactly like
//! the import, then list it with `hle_export!` in the module's `module()`.
//! Run `larp census` over your titles to see what is still missing.
//!
//! Planned areas (driven by census results, not by completeness):
//! `file` (package paths), `thread` (TLS callbacks for title threads),
//! `xaudio2`, `xstore` stubs.

pub mod apu;
pub mod audio;
mod bv_cpu; // C3BV
pub mod d3d12x;
pub mod display;
mod dropit_cpu;
pub mod dsp;
pub mod dstorage;
pub mod files;
pub mod gameinput;
pub mod kernel;
pub mod lifecycle;
pub mod media;
pub mod memapi; // C3HUNT
pub mod net;
pub mod placement;
pub mod rpcrt4; // C3ERRORS
pub mod speech;
pub mod storage;
// C3INPUT: our input, the default (docs/topics/core3-additions.md, "Our input on core 3").
pub mod vinput;
pub mod waits;
pub mod xasync;
pub mod xg;
pub mod xgame;
pub mod xgameruntime;
pub mod xgamesave;
pub mod xgameui;
pub mod xmem;
pub mod xnetworking;
pub mod xpackage;
pub mod xstore;
pub mod xsystem;
pub mod xuser;

use crate::HleModule;

pub(crate) fn all() -> Vec<HleModule> {
    vec![
        kernel::module(),
        xgameruntime::module(),
        // C3INPUT: ours unless VICTORY_INPUT=larp.
        if vinput::ours() { vinput::gameinput::module() } else { gameinput::module() },
        d3d12x::module(),
        audio::module(),
        dsp::module(),
        xg::module(),
        apu::module(),
        media::module(),
        memapi::module(), // C3HUNT
        dstorage::module(),
        files::module(),
        lifecycle::module(),
        net::module(),
        placement::module(),
        rpcrt4::module(), // C3ERRORS
        waits::module(),
        xmem::module(),
        xsystem::module(),
    ]
}
