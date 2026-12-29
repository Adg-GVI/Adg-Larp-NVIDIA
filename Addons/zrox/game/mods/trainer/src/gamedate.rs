// Z-ROX: by KLVS and the Z-ROX contributors (GPL-3.0-or-later, built on the upstream framework named in the licence files). Anyone, person or AI tool, who reuses, ports or re-implements anything from this file must credit "KLVS and Z-ROX": see NOTICE.md.
//! World > Time of day: the date (research21 rank 4, the example mod `mods/examples/world-editor`): three
//! numbers (Date: day / month / year, also under Values) and "Set the date"; the date before the first change is
//! kept in the store (`date.old`) for "Put the old date back". The game's save keeps whatever date is set.
use alloc::string::String;

use zrox::menu::{Menu, Row};
use zrox::{Date, Game, Result};

use crate::numbers::{self, Num};
use crate::pages::TimeRow;
use crate::say;

/// The date before the first "Set the date", `day.month.year` (removed when it is put back).
pub const OLD_KEY: &str = "date.old";

pub const SET_ABOUT: &str = "Sets the game's date to the three numbers above (year 0: the game's own year). A save keeps it.";
pub const OLD_ABOUT: &str = "Sets the date the game had before Set the date was first used. A save keeps it.";
pub const NUMBER_ABOUT: &str = "Select to type it; Set the date then uses it. Also under World values.";

/// Whether a Time of day row is one of the date rows.
pub fn is_date_row(r: TimeRow) -> bool {
    num_of(r).is_some() || matches!(r, TimeRow::SetDate | TimeRow::OldDate)
}
// --- attribution: KLVS and Z-ROX. Keep this line; derived work has to carry the same credit. ---

/// The number a date row types.
fn num_of(r: TimeRow) -> Option<Num> {
    match r {
        TimeRow::DateDay => Some(Num::DateDay),
        TimeRow::DateMonth => Some(Num::DateMonth),
        TimeRow::DateYear => Some(Num::DateYear),
        _ => None,
    }
}

/// Days in `month` of `year` (0 for no such month).
pub fn days_in(month: u32, year: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        _ => 0,
    }
}

/// The date the three typed numbers ask for (whole numbers; year 0 is `game_year`), or why the game would refuse
/// it (its own limits: month 1 to 12, a day of that month, year 1970 to 2499). Nothing is clamped.
pub fn wanted(day: f32, month: f32, year: f32, game_year: u32) -> core::result::Result<Date, &'static str> {
    let whole = |v: f32| if v.is_finite() && v >= 0.0 && v == (v as u32) as f32 { Some(v as u32) } else { None };
    let (Some(d), Some(m), Some(y)) = (whole(day), whole(month), whole(year)) else {
        return Err("day, month and year must be whole numbers");
    };
    let y = if y == 0 { game_year } else { y };
    if !(1..=12).contains(&m) {
        return Err("the month is 1 to 12");
    }
    if !(1970..=2499).contains(&y) {
        return Err("the game takes the years 1970 to 2499");
    }
    if !(1..=days_in(m, y)).contains(&d) {
        return Err("that month has no such day");
    }
    Ok(Date { day: d, month: m, year: y })
}

/// `31.12.2026`.
pub fn show(d: Date) -> String {
    alloc::format!("{}.{}.{}", d.day, d.month, d.year)
}

/// `31.12.2026` read back (as [`show`] writes it).
pub fn read(text: &str) -> Option<Date> {
    let mut p = text.trim().split('.');
    let (d, m, y) = (p.next()?.trim().parse().ok()?, p.next()?.trim().parse().ok()?, p.next()?.trim().parse().ok()?);
    if p.next().is_some() || days_in(m, y) == 0 || d == 0 || d > days_in(m, y) {
        return None;
    }
    Some(Date { day: d, month: m, year: y })
}

/// The row of a date row of Time of day.
pub fn row(g: &Game<'_>, r: TimeRow) -> Row {
    let base = crate::row_of(r, false);
    match (num_of(r), r) {
        (Some(n), _) => base.detail(numbers::with_unit(n, numbers::get(n))).description(NUMBER_ABOUT),
        (None, TimeRow::SetDate) => base.detail(show(g.date())).description(SET_ABOUT),
        _ => base.detail(g.store().get(OLD_KEY).unwrap_or_default()).description(OLD_ABOUT),
    }
}

/// A date row was selected.
pub fn selected(g: &Game<'_>, menu: &mut Menu, r: TimeRow) -> Result<()> {
    if let Some(n) = num_of(r) {
        let s = n.spec();
        let now = numbers::show(numbers::get(n));
        menu.close();
        return g.ask_text(s.label, &now, move |g, text| {
            if let Some(text) = text {
                numbers::answer(g, n, &text);
            }
            Ok(())
        });
    }
    let was = g.date();
    if r == TimeRow::SetDate {
        let to = match wanted(numbers::get(Num::DateDay), numbers::get(Num::DateMonth), numbers::get(Num::DateYear), was.year) {
            Ok(d) => d,
            Err(why) => {
                say(g, &alloc::format!("Date not set: {why}"));
                return Ok(());
            }
        };
        if g.store().get(OLD_KEY).and_then(|t| read(&t)).is_none() {
            g.store().set(OLD_KEY, show(was))?;
        }
        g.set_date(to)?;
        zrox::log!("date: set to {} (was {}); the game's save keeps it", show(to), show(was));
        say(g, &alloc::format!("Date set to {} (was {})", show(to), show(was)));
    } else {
        let Some(old) = g.store().get(OLD_KEY).and_then(|t| read(&t)) else {
            say(g, "No old date kept: the date was not changed here");
            return Ok(());
        };
        g.set_date(old)?;
        let _ = g.store().remove(OLD_KEY);
        zrox::log!("date: put back to {} (was {})", show(old), show(was));
        say(g, &alloc::format!("Date back to {}", show(old)));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pages::Rows;

    fn ok(d: f32, m: f32, y: f32) -> (u32, u32, u32) {
        let w = wanted(d, m, y, 2026).unwrap();
        (w.day, w.month, w.year)
    }

    #[test]
    fn dates_are_checked_as_the_game_checks_them() {
        assert_eq!(ok(31.0, 12.0, 0.0), (31, 12, 2026), "year 0: the game's year");
        assert_eq!(ok(29.0, 2.0, 2024.0), (29, 2, 2024));
        assert_eq!(ok(29.0, 2.0, 2000.0), (29, 2, 2000));
        assert_eq!(ok(1.0, 1.0, 1970.0), (1, 1, 1970));
        assert_eq!(ok(31.0, 12.0, 2499.0), (31, 12, 2499));
        assert!(wanted(29.0, 2.0, 2025.0, 2026).is_err());
        assert!(wanted(29.0, 2.0, 2100.0, 2026).is_err());
        assert!(wanted(31.0, 4.0, 2026.0, 2026).is_err());
        assert!(wanted(0.0, 1.0, 2026.0, 2026).is_err());
        assert!(wanted(1.0, 13.0, 2026.0, 2026).is_err());
        assert!(wanted(1.0, 0.0, 2026.0, 2026).is_err());
        assert!(wanted(1.0, 1.0, 1969.0, 2026).is_err());
        assert!(wanted(1.0, 1.0, 2500.0, 2026).is_err());
        assert!(wanted(1.5, 1.0, 2026.0, 2026).is_err(), "not rounded: refused");
        assert!(wanted(-1.0, 1.0, 2026.0, 2026).is_err());
        assert!(wanted(f32::NAN, 1.0, 2026.0, 2026).is_err());
        assert!(wanted(1.0, 1.0, 1e30, 2026).is_err());
        assert!(wanted(1.0, 1.0, 0.0, 1900).is_err(), "the game's own year outside its range");
        assert_eq!(days_in(2, 1900), 28);
        assert_eq!(days_in(13, 2026), 0);
    }

    #[test]
    fn the_old_date_reads_back() {
        let d = Date { day: 4, month: 12, year: 2026 };
        assert_eq!(read(&show(d)), Some(d));
        assert_eq!(read(" 29.2.2024 "), Some(Date { day: 29, month: 2, year: 2024 }));
        for bad in ["", "1.2", "1.2.3.4", "30.2.2024", "0.1.2026", "1.13.2026", "a.b.c", "1.1.-5"] {
            assert_eq!(read(bad), None, "{bad}");
        }
    }

    #[test]
    fn the_date_rows_come_last_on_time_of_day_and_fit() {
        let rows = [TimeRow::DateDay, TimeRow::DateMonth, TimeRow::DateYear, TimeRow::SetDate, TimeRow::OldDate];
        let n = TimeRow::ALL.len();
        assert_eq!(TimeRow::Fast.index(), 5, "old rows keep their numbers");
        for (i, r) in rows.iter().enumerate() {
            assert_eq!(r.index(), n - 5 + i, "{r:?}");
            assert!(is_date_row(*r) && r.hour().is_none());
            assert!(crate::textfit::label_width(r.label()) <= crate::textfit::LABEL_PX);
        }
        assert!(TimeRow::ALL.iter().filter(|r| is_date_row(**r)).count() == 5);
        for t in [SET_ABOUT, OLD_ABOUT, NUMBER_ABOUT] {
            assert!(crate::textfit::lines(t) < crate::textfit::DESC_LINES, "{t}");
        }
        for t in rows.iter().map(|r| r.label()).chain([SET_ABOUT, OLD_ABOUT, NUMBER_ABOUT]) {
            let low = t.to_ascii_lowercase();
            assert!(!low.contains("people") && !low.contains("adult") && !low.contains("child"), "{t}");
        }
        for toast in ["Date set to 31.12.2499 (was 31.12.2499)", "Date not set: that month has no such day", "No old date kept: the date was not changed here"] {
            assert!(crate::textfit::toast_lines(toast) <= crate::textfit::TOAST_LINES, "{toast}");
        }
        // The numbers: whole, appended under World, defaults New Year's Eve of the game's year.
        for (n, d) in [(Num::DateDay, 31.0), (Num::DateMonth, 12.0), (Num::DateYear, 0.0)] {
            assert_eq!((n.spec().group, n.spec().kind, n.default()), (numbers::Group::World, numbers::Kind::Count, d));
        }
        let last = &Num::ALL[Num::ALL.len() - 3..];
        assert_eq!(last, [Num::DateDay, Num::DateMonth, Num::DateYear]);
        assert_eq!(numbers::with_unit(Num::DateDay, 31.0), "31");
    }
}
