//! C3HUNT: how much more a later frame weighs in a memory of the bounced light that still grows (`shaders/replace/34fb51b8a0312e82.compute.hlsl`
//! `MEM_LATER`, docs/topics/bounced-light.md "The light's memory").
//!
//! The resolve reads it in user data 0, which the title's program does not read: 1, every frame weighs alike, a plain mean; 4, ours. A trial's
//! `lightlater=` says another (`crate::trial`), so the two can be compared by turns in one run. The program's counters say what it did.

use larp_shader::RootType;
use larp_shader::emit::{HostShader, USER_LIGHT_LATER, UserData};

use crate::trial::{self, Name};

const PROGRAM: &str = "34fb51b8a0312e82";
const OURS: f32 = 4.0;

/// Declares the word in the resolve's interface; any other program stays as it is.
pub(crate) fn declare(hash: &str, host: &mut HostShader) -> Result<(), String> {
    if hash != PROGRAM {
        return Ok(());
    }
    if host.user_data.iter().any(|u| u.index == 0) {
        return Err("the title's program reads user data 0, which the replacement takes for its own".to_owned());
    }
    host.user_data.push(UserData { index: 0, slot: 0, root: RootType::Other(USER_LIGHT_LATER), dword: 0 });
    Ok(())
}

/// The value of this module's word; `None`: another's.
#[inline]
pub(crate) fn word(kind: u32) -> Option<u32> {
    (kind == USER_LIGHT_LATER).then(|| said(trial::value(Name::LightLater)).to_bits())
}

fn said(trial: Option<f32>) -> f32 {
    trial.map_or(OURS, |v| v.clamp(1.0, 16.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn later_frames_weigh_four_times_unless_a_trial_says_another() {
        assert_eq!([said(None), said(Some(1.0)), said(Some(2.5)), said(Some(0.0)), said(Some(99.0))], [4.0, 1.0, 2.5, 1.0, 16.0]);
        assert_eq!(word(USER_LIGHT_LATER), Some(OURS.to_bits()));
        assert_eq!(word(larp_shader::emit::USER_GROUP_BASE), None);
    }
}
