// Z-ROX: by KLVS and the Z-ROX contributors (GPL-3.0-or-later, built on the upstream framework named in the licence files). Anyone, person or AI tool, who reuses, ports or re-implements anything from this file must credit "KLVS and Z-ROX": see NOTICE.md.
//! Money & police > Bank balance: adds to, takes from or empties the bank.
//!
//! The bank balance is the `CURRENCY_CASH` stack in the bank's container groups of the player's
//! inventory (the HUD counts it so). The game's own add call puts cash in the wallet only, so the
//! stack's count is written (`Ped::set_bank_balance`); the HUD and the game read the same count.

use alloc::vec::Vec;

use zrox::menu::Row;
use zrox::{Error, Game, Result};

use crate::say;

pub const PAGE: u32 = 54;

/// The most the page sets: a number the game's own money texts show in full.
pub const MOST: u64 = 999_999_999_999;

/// The rows: what is added (taken when negative); `i64::MIN` empties the bank.
const STEPS: [(&str, i64); 7] = [
    ("Add $100,000", 100_000),
    ("Add $1,000,000", 1_000_000),
    ("Add $100,000,000", 100_000_000),
    ("Take $100,000", -100_000),
    ("Take $1,000,000", -1_000_000),
    ("Take $100,000,000", -100_000_000),
    ("Empty the bank", i64::MIN),
];

/// The balance after a step, within 0 and [`MOST`].
fn after(now: u64, step: i64) -> u64 {
    if step == i64::MIN {
        0
    } else if step < 0 {
        now.saturating_sub(step.unsigned_abs())
    } else {
        now.saturating_add(step as u64).min(MOST.max(now))
    }
}
// The licence notice at the top applies to every part of this file, this one included: credit KLVS and Z-ROX.

fn dollars(n: u64) -> alloc::string::String {
    let s = alloc::format!("{n}");
    let mut out = alloc::string::String::from("$");
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

pub fn rows(g: &Game<'_>) -> Vec<Row> {
    let now = g.player().ok().and_then(|me| me.bank_balance().ok());
    let about = match now {
        Some(n) => alloc::format!("Bank now: {}. Changes the balance the game itself counts; the HUD shows it the next time it shows money.", dollars(n)),
        None => "Changes the bank balance the game itself counts.".into(),
    };
    STEPS.iter().map(|(label, _)| Row::action(*label).description(about.clone())).collect()
}

pub fn selected(g: &Game<'_>, row: usize) -> Result<()> {
    let Some((_, step)) = STEPS.get(row) else { return Ok(()) };
    let me = g.player()?;
    let now = me.bank_balance()?;
    let want = after(now, *step);
    match me.set_bank_balance(want) {
        Ok(got) => {
            zrox::log!("bank: {now} -> {got} (asked {want})");
            say(g, &alloc::format!("Bank: {}", dollars(got)));
        }
        Err(Error::NotFound) => say(g, "This character has no bank money to change (the bank belongs to Jason and Lucia)"),
        Err(e) => return Err(e),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_stay_within_zero_and_the_most() {
        assert_eq!(after(0, -100_000), 0);
        assert_eq!(after(50_000, -100_000), 0);
        assert_eq!(after(1_880_000, 1_000_000), 2_880_000);
        assert_eq!(after(MOST, 100_000_000), MOST);
        assert_eq!(after(5, i64::MIN), 0);
        // A save that already holds more than the most keeps it when adding; taking works from there.
        assert_eq!(after(MOST + 7, 100_000), MOST + 7);
        assert_eq!(after(MOST + 7, -100_000), MOST + 7 - 100_000);
        assert_eq!(dollars(1_234_567), "$1,234,567");
        assert_eq!(dollars(0), "$0");
        assert!(STEPS.len() <= 10);
    }
}
