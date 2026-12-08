//! The player's focus: the special ability meter (the third bar of the HUD, top left), which combat
//! focus drains and which refills over time.
//!
//! ```ignore
//! let me = g.player()?;
//! if let Some((now, max)) = me.focus()? { me.set_focus(max)?; } // a full bar
//! ```

use zrox_rt::engine;

use crate::{Error, Player, Result};

impl Player<'_> {
    /// The focus energy and the most it holds now, as `(energy, max)`; `None` if the player's ped
    /// has no focus ability (a ped made with [`crate::Game::set_player_model`] may have none).
    pub fn focus(&self) -> Result<Option<(f32, f32)>> {
        let ped = self.live()?;
        // SAFETY: `live` checked the ped; the ability is used at once.
        Ok(unsafe { engine::focus_ability(ped).map(|a| engine::focus_energy(a)) })
    }

    /// Sets the focus energy (clamped to what the bar holds). [`Error::NotFound`] if the player's
    /// ped has no focus ability.
    pub fn set_focus(&self, energy: f32) -> Result<()> {
        if !energy.is_finite() {
            return Err(Error::InvalidArgument("the focus must be finite"));
        }
        let ped = self.live()?;
        // SAFETY: `live` checked the ped; the ability is used at once.
        unsafe {
            let a = engine::focus_ability(ped).ok_or(Error::NotFound)?;
            engine::set_focus_energy(a, energy);
        }
        Ok(())
    }
}
