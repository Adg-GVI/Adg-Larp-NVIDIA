//! Cutscenes: whether one is playing, and skipping it the way the player's skip button does.

use zrox_rt::engine;

use crate::{Game, Result};

/// A cutscene the game is playing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cutscene {
    /// The scene's id while it runs (for [`Game::skip_cutscene_id`]).
    pub id: u32,
    /// The scene's name hash.
    pub name_hash: u32,
    /// Seconds played, and the scene's length.
    pub time: f32,
    pub duration: f32,
    /// Whether it can be skipped now (the game lets the player skip most cutscenes after a moment).
    pub skippable: bool,
    /// It was skipped already (it may run on for a moment).
    pub skipped: bool,
}

impl Game<'_> {
    /// Whether a cutscene is playing: a cutscene camera shows the picture, or a skippable scene runs.
    pub fn cutscene_active(&self) -> bool {
        engine::cutscene_camera_active() || engine::anim_scenes().iter().any(engine::is_cutscene)
    }

    /// The cutscenes playing now (usually none or one).
    pub fn cutscenes(&self) -> alloc::vec::Vec<Cutscene> {
        engine::anim_scenes()
            .iter()
            .filter(|s| engine::is_cutscene(s))
            .map(|s| Cutscene {
                id: s.id,
                name_hash: s.name_hash,
                time: s.time,
                duration: s.duration,
                skippable: s.can_skip,
                skipped: s.was_skipped,
            })
            .collect()
    }

    /// Skips the cutscene playing, as holding the skip button does; the mission carries on as after
    /// a skip. Returns `false` if no cutscene could be skipped now (none playing, or the game doesn't
    /// allow skipping it yet).
    pub fn skip_cutscene(&self) -> Result<bool> {
        let n = engine::skip_cutscenes(false);
        if n > 0 {
            crate::log!("skipped {n} cutscene(s)");
        }
        Ok(n > 0)
    }

    /// Skips one cutscene (by [`Cutscene::id`]) as holding the skip button does, if it still plays,
    /// was not skipped yet and the game allows skipping it now. Never makes a scene skippable.
    pub fn skip_cutscene_id(&self, id: u32) -> bool {
        engine::skip_cutscene_id(id)
    }

    /// The game's own fast-forward switch for its opening scenes (its start argument for skipping to
    /// the game): while on, the scenes marked for it play at 100 times speed. `None` when this build's
    /// code around it is not the expected one.
    pub fn opening_fast_forward(&self) -> Option<bool> {
        engine::skip_to_opening()
    }

    /// Switches the opening scenes' fast-forward on or off. Writes nothing, and fails, when this
    /// build's code around the switch is not the expected one.
    pub fn set_opening_fast_forward(&self, on: bool) -> Result<()> {
        if engine::set_skip_to_opening(on) {
            Ok(())
        } else {
            Err(crate::Error::Unsupported("the game's code around the opening switch is not the expected one"))
        }
    }
}
