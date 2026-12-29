//! C3LIGHT: the radio station the player picked, in every vehicle they drive next (docs/topics/keep-station.md).
//!
//! The title gives each vehicle a radio of its own and never carries a station over. Once a frame, after the title's own
//! update of its radios ([`addon`]'s hook), [`keep`] reads what the player picked, and in the next vehicle asks for it with
//! the request the radio wheel itself makes ([`title`]). [`file`](mod@file) has the choice for the next session.

mod addon;
mod file;
mod keep;
#[cfg(test)]
mod made_up;
mod title;

pub use addon::KeepStation;
