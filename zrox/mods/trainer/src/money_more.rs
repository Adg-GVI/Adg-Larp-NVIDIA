//! CGBJ (ours, 2026-12-01, ported onto Z-ROX plus5 on 2026-12-06): Money & police > Set cash and
//! Clear cash, the two money rows the page had not (its Give cash, Fill the wallet, No wallet limit,
//! Show wallet and bank and Bank balance are Z-ROX's own and stay as they are).
//!
//! Cash is the item `CURRENCY_CASH` in the player's inventory. Set cash adds what is missing the way
//! a cash pickup goes in, or takes the excess through the inventory's own removal, in the item's own
//! account only (the bank is never touched); Clear cash takes it all (`Player::set_cash`,
//! `Player::clear_cash`). A change lands a moment later; the game keeps at most its wallet limit
//! ($20,000 unless No wallet limit is on), and the message says what it kept.

use alloc::string::String;
use alloc::vec::Vec;

use zrox::items::MAX_CASH_AMOUNT;
use zrox::menu::{Menu, Page, Row};
use zrox::{Game, Result};

use crate::say;

/// The Set cash page (a page of its own: the amount is typed into its search field).
pub const SET_CASH: u32 = 901;

pub const SET_ABOUT: &str = "Type an amount; you end up carrying exactly that (up to the wallet limit unless No wallet limit is on).";
pub const CLEAR_ABOUT: &str = "Takes all the cash you carry. The bank stays.";

/// How long to wait for a change to land before saying what the game kept: the inventory applies
/// its transactions a moment after they are queued.
const WAIT_MS: u64 = 3_000;

fn dollars(n: i64) -> String {
    let digits = alloc::format!("{}", n.unsigned_abs());
    let mut out = String::from(if n < 0 { "-$" } else { "$" });
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// A typed cash amount: digits, with `,`, `.`, `_` or spaces between groups and an optional
/// leading `$`; at most [`MAX_CASH_AMOUNT`].
pub fn parse_cash(text: &str) -> Option<u32> {
    let t = text.trim();
    let t = t.strip_prefix('$').unwrap_or(t);
    if t.is_empty() || !t.chars().next()?.is_ascii_digit() {
        return None;
    }
    let mut n: u64 = 0;
    for c in t.chars() {
        match c {
            '0'..='9' => n = n.checked_mul(10)?.checked_add(c as u64 - '0' as u64)?,
            ',' | '.' | '_' | ' ' => {}
            _ => return None,
        }
        if n > u64::from(MAX_CASH_AMOUNT) {
            return None;
        }
    }
    u32::try_from(n).ok()
}

/// The Set cash page's one row, for what has been typed so far.
fn rows(text: &str) -> Vec<Row> {
    alloc::vec![match parse_cash(text) {
        Some(n) => Row::action(alloc::format!("Set cash to {}", dollars(n.into())))
            .description("You end up carrying exactly this, a moment later."),
        None => Row::action("Type an amount")
            .description(alloc::format!("Digits, up to {}. Enter sets it.", dollars(MAX_CASH_AMOUNT.into()))),
    }]
}

pub fn set_cash_page() -> Page {
    Page::new(SET_CASH, "Set cash", rows("")).with_search()
}

/// The amount typed so far, on the Set cash page.
pub fn typed(menu: &mut Menu, text: &str) {
    if let Some(page) = menu.page_mut() {
        page.set_rows(rows(text));
    }
}

/// Selected on the Set cash page: sets the typed amount and goes back (`true`), or says what to type.
pub fn set_cash(g: &Game<'_>, menu: &mut Menu) -> Result<bool> {
    let typed = menu.page().and_then(|p| p.search.clone()).unwrap_or_default();
    let Some(amount) = parse_cash(&typed) else {
        say(g, &alloc::format!("Type an amount up to {}", dollars(MAX_CASH_AMOUNT.into())));
        return Ok(false);
    };
    g.player()?.set_cash(amount)?;
    menu.pop();
    say(g, &alloc::format!("Setting your cash to {}", dollars(amount.into())));
    report(g, amount.into());
    Ok(true)
}

pub fn clear_cash(g: &Game<'_>) -> Result<()> {
    g.player()?.clear_cash()?;
    say(g, "Clearing your cash");
    report(g, 0);
    Ok(())
}

/// Once the cash is `want` (or [`WAIT_MS`] passed), says what the player carries now.
fn report(g: &Game<'_>, want: i64) {
    let read = |g: &Game<'_>| g.player().and_then(|p| p.money()).map(|m| m.cash);
    g.when(WAIT_MS, move |g| read(g).is_ok_and(|c| c == want), move |g, landed| {
        let now = read(g)?;
        if landed {
            say(g, &alloc::format!("Cash: {}", dollars(now)));
        } else {
            say(g, &alloc::format!("Cash: {} (asked for {}; the game kept it)", dollars(now), dollars(want)));
        }
        Ok(())
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_amounts() {
        assert_eq!(parse_cash("1,500"), Some(1500));
        assert_eq!(parse_cash("$ 20 000"), None, "a space before the first digit");
        assert_eq!(parse_cash("$20 000"), Some(20_000));
        assert_eq!(parse_cash("10000000"), Some(MAX_CASH_AMOUNT));
        assert_eq!(parse_cash("10000001"), None);
        assert_eq!(parse_cash("12a"), None);
        assert_eq!(parse_cash(""), None);
        assert_eq!(dollars(1_234_567), "$1,234,567");
    }
}
