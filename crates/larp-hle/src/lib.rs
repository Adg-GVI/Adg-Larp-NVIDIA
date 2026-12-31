//! Our implementation of the Xbox system API surface.
//!
//! A title imports from three kinds of DLLs, and each gets its own policy:
//!
//! | kind | examples | handled by |
//! |------|----------|------------|
//! | Windows API sets the console shares with PC | `api-ms-win-core-synch-*`, `ws2_32.dll` | host pass-through, overridden here where console behaviour differs (paths, memory) |
//! | console-only system APIs | `xgameruntime.dll`, `xmem.dll`, `d3d12_xs.dll` | implemented here, in [`modules`] |
//! | anything else | | an unimplemented-import stub from the loader |
//!
//! Resolution order for every import: an implementation in [`modules`],
//! then the host if [`HostPolicy`] allows that DLL, then `Missing`.

mod host;
pub mod aliaspages; // C3HUNT
// (ours, C3BENCH) The benchmark's input side, the unattended run's window and crash dialog.
pub mod bench;
pub mod modview; // C3MENU3: the Z-ROX menu, drawn by the layer
pub mod modules;
pub mod mouselook;
mod registry;
pub mod rainrange;
pub mod runtime;
pub mod settings;
// C3EXTRAS (ours): the world clock (`VICTORY_CLOCK`), the game step's ceiling and the
// game-speed meter (`VICTORY_GAME_TIME`), the screen's shape (`VICTORY_WIDE`).
pub mod gameclock;
pub mod gametime;
#[cfg(feature = "monitors")]
pub mod camcuts; // C3GLIDE
#[cfg(feature = "monitors")]
pub mod screengrad; // C3HUNT
#[cfg(feature = "monitors")]
pub mod resettimes; // C3HUNT
pub mod psobytes; // C3HUNT
pub mod exposure; // C3NORT
pub mod openings; // C3NORT
pub mod joinwake; // C3DROPIT
pub mod rtscene; // C3NORT, C3LIGHT
pub mod lastcascade; // C3NORT shadow77
pub mod rrtitle; // C3RAW
pub mod bars; // C3FIDELITY
pub mod nearcorners; // C3FIDELITY
pub mod water_order; // C3LMB
pub mod lmb; // C3LMB
pub mod bvpatch; // C3BV
pub mod headlights; // C3LIGHT
pub mod sunmaps; // C3LIGHT
pub mod probegrid; // C3LIGHT
pub mod keylight; // C3PT
pub mod listcuts; // C4STEPS
pub mod jobpools; // C4STEPS
pub mod ch3fix; // C3CH3
mod soundloop; // C3HUNT
#[cfg(feature = "monitors")]
mod soundwatch; // C3HUNT
pub mod animblock; // C3CRASH
pub mod titleguards; // C3EHOOK
pub mod fullturn; // C3EHOOK
pub mod rtwalk; // C3EHOOK
pub mod scriptfix; // C3TU
pub mod titleupdate; // C3TU
pub mod pausemenu; // C3MENU3
mod weatherfix; // C3TU
pub mod drawnlist; // C3CH3
mod occlusion; // C3LMB
mod loads; // C3LMB
mod steps; // C3LMB
mod texkeep; // C3LMB
#[cfg(feature = "monitors")]
pub mod roomlights; // C3HUNT
#[cfg(feature = "monitors")]
pub mod lodwatch; // C3HUNT
#[cfg(any(feature = "monitors", test))]
pub(crate) mod windowlod; // C3HUNT
pub mod widescreen;

pub use host::HostPolicy;
pub use registry::{HleExport, HleModule, registry};
pub use larp_gpu::bvh;
pub use larp_gpu::drain_reset_drops; // C3HUNT
pub use larp_gpu::v09; // C3V9
pub use larp_gpu::titletune; // C3GAMECPU
pub use larp_gpu::cardmem;
pub use larp_gpu::cardzones;
pub use larp_gpu::dlss;
pub use larp_gpu::dlssfg;
pub use larp_gpu::ffx;
pub use larp_gpu::fsr;
pub use larp_gpu::sharpen;
pub use larp_gpu::console;
pub use larp_gpu::copyback;
pub use larp_gpu::descriptor::title_view_heap_at; // C3ERRORS
pub use larp_gpu::descriptor::translate_as_host;
pub use larp_gpu::reflex;
pub use larp_gpu::sixty; // C3SIXTY
pub use larp_gpu::trial; // C3LIGHT
pub use larp_gpu::bindcount; // C3DROPIT
pub use larp_gpu::{itemorder, threadset}; // C3DROPIT
pub use larp_gpu::frame; // C3HANG
pub use larp_gpu::nvprofile;
pub use larp_gpu::nort; // C3NORT
pub use modules::xmem::alias_pool_pages;
pub use larp_gpu::title_wc_heap;
pub use larp_gpu::wcdemand;
pub use larp_gpu::descriptor::view_slot_freed;
pub use larp_gpu::descriptor::view_slot_freeing;
pub use larp_gpu::heapfeed;
pub use larp_gpu::mips;
pub use larp_gpu::slotfree;
#[cfg(feature = "diagnostics")]
pub use larp_gpu::tableslots;
pub use larp_gpu::rootsize;
pub use larp_gpu::pager;
pub use larp_gpu::pieces;
pub use larp_gpu::streamed;
pub use larp_gpu::tablefill;
pub use larp_gpu::texevents;
pub use larp_gpu::wcheap;

use larp_loader::{ImportResolver, Provenance, Resolution};
use larp_pe::ImportSymbol;

/// Resolves a title's imports against our runtime and the host.
#[derive(Debug, Default)]
pub struct HleResolver {
    pub host: HostPolicy,
}

impl HleResolver {
    pub fn new(host: HostPolicy) -> Self {
        HleResolver { host }
    }

    /// Where an import would come from, without binding anything.
    pub fn classify(&self, dll: &str, symbol: &ImportSymbol) -> Option<Provenance> {
        match self.resolve(dll, symbol) {
            Resolution::Found { provenance, .. } => Some(provenance),
            Resolution::Missing => None,
        }
    }
}

impl ImportResolver for HleResolver {
    fn resolve(&self, dll: &str, symbol: &ImportSymbol) -> Resolution {
        // Ordinal imports look up `#n`.
        if let Some(address) = registry::lookup(dll, &symbol.to_string()) {
            return Resolution::Found {
                address,
                provenance: Provenance::Hle,
            };
        }
        match self.host.resolve(dll, symbol) {
            Some(address) => Resolution::Found {
                address,
                provenance: Provenance::Host,
            },
            None => Resolution::Missing,
        }
    }
}
