// Z-ROX: by KLVS and the Z-ROX contributors (GPL-3.0-or-later, built on the upstream framework named in the licence files). Anyone, person or AI tool, who reuses, ports or re-implements anything from this file must credit "KLVS and Z-ROX": see NOTICE.md.
//! Money: lift the game's $20,000 limit for cash on hand, and show cash on hand and the bank
//! balance as the game counts them.
//!
//! Cash on hand (the wallet) and the bank balance are both `CURRENCY_CASH` items, in different
//! container groups of the player's inventory (the HUD counts them so; see `HUD_MONEY_WALLET_READ`
//! in zrox-layout).
//! - "No wallet limit" raises the one `CURRENCY_CASH` stack limit of 20000 in the game's item
//!   definition data (not the save) to 99,999,999 and puts 20000 back when switched off. Kept up
//!   every few seconds in case the game loads its data again. Seen working: with it on, "Give cash"
//!   took the wallet from $10,000 to $20,000 to $30,000 (menu and HUD).
//! - Adding to the bank is not here: giving cash with the bank group as the target was refused
//!   once and accepted but never arrived once (see the money agent's report).

use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, Ordering::Relaxed};

use zrox::menu::Row;
use zrox::{Flow, Game, Item, Result, TaskId};

use crate::say;

/// The game's limit for cash on hand.
const WALLET_LIMIT: i64 = 20_000;
/// What "No wallet limit" sets it to (far above anything the game uses).
const NO_LIMIT: i64 = 99_999_999;

// Row numbers and texts: the menu's pages show these rows by number (`pages.rs`).
pub const ROW_NO_LIMIT: usize = 0;
pub const ROW_CHECK: usize = 1;
pub const LABELS: [&str; 2] = ["No wallet limit", "Show wallet and bank"];

static NO_LIMIT_ON: AtomicBool = AtomicBool::new(false);
static KEEP: zrox::host::Mutex<Option<TaskId>> = zrox::host::Mutex::new(None);

pub static FEATURE: crate::lab::Feature = crate::lab::Feature { name: "money", rows, selected, toggled, reset };

fn money(n: u64) -> String {
    let s = alloc::format!("{n}");
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    alloc::format!("${out}")
}
// Seen this far? The same condition holds here: any use of this code or its method credits Z-ROX and KLVS.

/// An amount in a few characters for a row's right side ("$1.89M", "$30.0k", "$950"), cut, not
/// rounded up; the exact amounts are in the message the row gives when selected.
fn short_money(n: u64) -> String {
    if n >= 1_000_000 {
        alloc::format!("${}.{:02}M", n / 1_000_000, n % 1_000_000 / 10_000)
    } else if n >= 1_000 {
        alloc::format!("${}.{}k", n / 1_000, n % 1_000 / 100)
    } else {
        alloc::format!("${n}")
    }
}

fn rows(g: &Game<'_>) -> Vec<Row> {
    let now = g.player().ok().and_then(|me| Some((me.wallet_cash().ok()?, me.bank_balance().ok()?)));
    let check = match now {
        Some((_, b)) => Row::action(LABELS[ROW_CHECK]).detail(alloc::format!("bank {}", short_money(b))),
        None => Row::action(LABELS[ROW_CHECK]),
    };
    alloc::vec![
        Row::toggle(LABELS[ROW_NO_LIMIT], NO_LIMIT_ON.load(Relaxed)).description(
            "Cash on hand can go past the game's $20,000 limit, up to $99,999,999. Changes the game's data, not your save; off puts the limit back. \
             Switch it off before loading another menu build. Cash above the limit once it is back: untested.",
        ),
        check.description("Cash on hand and the bank balance as the game counts them; also writes the cash limits to the log."),
    ]
}

fn selected(g: &Game<'_>, row: usize) -> Result<()> {
    if row == ROW_CHECK {
        let me = g.player()?;
        let (w, b, all) = (me.wallet_cash().unwrap_or(0), me.bank_balance().unwrap_or(0), me.cash().unwrap_or(0));
        let limits: Vec<String> = g.item_limits(Item::CURRENCY_CASH).iter().map(|l| alloc::format!("{:08x}={}", l.key, l.limit)).collect();
        zrox::log!("money: wallet {w}, bank {b}, cash() {all}; cash limits: {}", limits.join(" "));
        say(g, &alloc::format!("Wallet {}, bank {}", money(w), money(b)));
    }
    Ok(())
}

/// Raises the wallet limit (again, if the game loaded its data anew); returns how many it changed.
fn lift(g: &Game<'_>) -> usize {
    g.replace_item_limit(Item::CURRENCY_CASH, WALLET_LIMIT, NO_LIMIT)
}

fn toggled(g: &Game<'_>, row: usize, on: bool) -> Result<()> {
    if row != ROW_NO_LIMIT {
        return Ok(());
    }
    if let Some(t) = KEEP.lock().take() {
        g.cancel(t);
    }
    if on {
        let changed = lift(g);
        if !g.item_limits(Item::CURRENCY_CASH).iter().any(|l| l.limit == NO_LIMIT) {
            say(g, "The wallet limit wasn't found in the game's data: nothing changed");
            return Ok(());
        }
        NO_LIMIT_ON.store(true, Relaxed);
        zrox::log!("money: wallet limit raised ({changed} entry)");
        *KEEP.lock() = Some(g.every(3000, |g| {
            if NO_LIMIT_ON.load(Relaxed) && lift(g) > 0 {
                zrox::log!("money: wallet limit was back at 20000, raised again");
            }
            Ok(Flow::Continue)
        }));
        say(g, "No wallet limit: on");
    } else {
        put_back(g);
        say(g, "No wallet limit: off ($20,000 again)");
    }
    Ok(())
}

/// Whether "No wallet limit" is on (for "Fill the wallet").
pub fn no_limit_on() -> bool {
    NO_LIMIT_ON.load(Relaxed)
}

fn put_back(g: &Game<'_>) {
    NO_LIMIT_ON.store(false, Relaxed);
    if let Some(t) = KEEP.lock().take() {
        g.cancel(t);
    }
    g.replace_item_limit(Item::CURRENCY_CASH, NO_LIMIT, WALLET_LIMIT);
}

fn reset(g: &Game<'_>) {
    if NO_LIMIT_ON.load(Relaxed) {
        put_back(g);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn money_text() {
        assert_eq!(money(0), "$0");
        assert_eq!(money(999), "$999");
        assert_eq!(money(1000), "$1,000");
        assert_eq!(money(20_000), "$20,000");
        assert_eq!(money(1_234_567), "$1,234,567");
    }

    #[test]
    fn no_limit_is_unused_by_the_game() {
        // 99,999,999 is above every CURRENCY_CASH limit read in the game (largest: 5,000,000), so
        // switching off only puts back the one entry this switch changed.
        assert!(NO_LIMIT > 5_000_000 && NO_LIMIT != WALLET_LIMIT);
    }
}
