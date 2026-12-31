//! C3LIVE: the game played and watched from outside while it runs (docs/topics/live.md): a program on this PC connects
//! ([`serve`]), sees every picture the title makes with what was measured in it ([`watch`]) and where everything stood
//! then ([`page`]), holds a pad and keys (`larp_hle::modules::vinput::live`), and has the trainer do things in the world
//! (`Addons/zrox/game/mods/trainer/src/live.rs`). `probes/live.py` is that program.
//!
//! In a dev build alone (`larp`'s feature `dev`): no other build has this crate or any of its hooks elsewhere.

mod addon;
mod monitors;
#[allow(dead_code)]
mod page;
mod serve;
mod shared;
mod tools;
mod watch;

pub use addon::Live;
