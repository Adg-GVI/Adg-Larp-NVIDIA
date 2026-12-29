//! C3MENU3, C3OWNED: what the player bought on their console account, switched in the F10 menu's Addons tab
//! (docs/topics/ultimate.md): the Ultimate Edition, the pre-order pack and GTA+, each an add-on of its own.
//!
//! The title's code is asked, not changed: the store's answer ([`larp_hle::modules::xstore`]) and the membership's
//! ([`gtaplus`]) follow the switches, and [`content`] has the title ask again, so a switch counts at once. What the title
//! leaves out as a pack comes back, [`again`] has it give.

mod addon;
mod again;
mod benefits;
mod content;
mod gtaplus;

pub use addon::{Bonus, GTA_PLUS, ULTIMATE, VINTAGE};
