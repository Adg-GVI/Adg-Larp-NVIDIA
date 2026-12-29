//! The three switches (docs/topics/ultimate.md "The switches").

use std::sync::atomic::{AtomicU8, Ordering};
use std::time::{Duration, Instant};

use larp_addon::{Addon, BUILD_1_0_2_1, Icon, Info, Title, Tone};
use larp_hle::modules::xstore;

use crate::{content, gtaplus};

/// The line older versions kept what is owned in: store ids and `gtaplus`, between commas.
const OLD_KEY: &str = "owned_addons";
/// How long the title may take to follow a switch. It asks within a frame or two; its answer comes a few frames on.
const FOLLOWS_IN: Duration = Duration::from_secs(10);
/// How long after it was asked, and no answer came, the title is asked again.
const AGAIN_AFTER: Duration = Duration::from_millis(500);
/// How what is owned was said for one run before there were switches.
const OLD_ENV: &str = "LARP_OWNED";

/// What a switch stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum What {
    /// A durable of the store, by its id there.
    Store(&'static str),
    GtaPlus,
}

/// How the title stands to a switch: it has it as it is, it is taking it over, or it did not within [`FOLLOWS_IN`]: it still
/// may, and will at the next start.
const HAS: u8 = 0;
const TAKES: u8 = 1;
const LATER: u8 = 2;
static STANDS: [AtomicU8; 3] = [const { AtomicU8::new(HAS) }; 3];

/// One thing the player may own.
#[derive(Clone, Copy)]
pub struct Bonus {
    info: &'static Info,
    what: What,
    stands: &'static AtomicU8,
}

const fn info(id: &'static str, name: &'static str, line: &'static str, about: &'static str, icon: Icon, env: &'static str) -> Info {
    Info { id, name, line, about, icon, on: false, env: Some(env), live: true, builds: &[BUILD_1_0_2_1] }
}

pub static ULTIMATE: Bonus = Bonus {
    what: What::Store("9PN4LLBR8RCH"),
    stands: &STANDS[0],
    info: &info(
        "ultimate-edition",
        "Ultimate Edition",
        "Its vehicles, weapons and outfits",
        "Switch it on if you own the Ultimate Edition on your console account, bought as such or as the upgrade. The game then \
         gives what it holds, much of it as the story goes on. Switched off, the game takes it out of your story again, also \
         out of a save it loads. Switched on again, it comes back.",
        Icon::Star,
        "LARP_ULTIMATE_EDITION",
    ),
};

pub static VINTAGE: Bonus = Bonus {
    what: What::Store("9PLVSSH8849X"),
    stands: &STANDS[1],
    info: &info(
        "vintage-vice-city",
        "Vintage Vice City Pack",
        "The pre-order bonus",
        "Switch it on if you have the Vintage Vice City Pack on your console account: the bonus for buying the game before it \
         came out. Switched off, the game takes it out of your story again, also out of a save it loads. Switched on again, \
         it comes back, the pack's garage too.",
        Icon::Palm,
        "LARP_VINTAGE_VICE_CITY",
    ),
};

pub static GTA_PLUS: Bonus = Bonus {
    what: What::GtaPlus,
    stands: &STANDS[2],
    info: &info(
        "gta-plus",
        "GTA+",
        "The membership's benefits in the story",
        "Switch it on while a GTA+ membership runs on your account, and off when it ends. The game then gives what the story \
         has for members. The boosts have a switch of the game's own: Settings, Account, GTA+ Boosts. Nothing of GTA Online \
         is in it.",
        Icon::Plus,
        "LARP_GTA_PLUS",
    ),
};

impl Bonus {
    /// Has the title take the switch over, and says when it did. `another`: GTA+ is answered another way than before.
    fn follow(self, on: bool, another: bool) {
        let since = Instant::now();
        let asked = match self.what {
            What::Store(_) => content::ask_store(),
            What::GtaPlus => another && content::begun(),
        };
        // Before there is a manager, the title's first question gets the new answer by itself.
        if !asked {
            return;
        }
        if self.what == What::GtaPlus {
            gtaplus::tell(on);
        }
        self.stands.store(TAKES, Ordering::Relaxed);
        let name = self.info.name;
        let watch = move || {
            let (mut asked, mut late) = (since, false);
            loop {
                let there = match self.what {
                    What::Store(id) => content::held(id) == Some(on),
                    What::GtaPlus => gtaplus::told() && content::compared(),
                };
                // Switched again meanwhile: that one's thread tells the rest.
                if larp_addon::choice(self.info.id).is_some_and(|c| c.on != on) {
                    return;
                }
                if there {
                    self.stands.store(HAS, Ordering::Relaxed);
                    tracing::info!("owned: {name} switched {}: the title took it over after {} ms", word(on), since.elapsed().as_millis());
                    return;
                }
                // (One asked while the title was at the question before is lost.)
                if matches!(self.what, What::Store(_)) && asked.elapsed() > AGAIN_AFTER && !content::asking() {
                    content::ask_store();
                    asked = Instant::now();
                }
                if !late && since.elapsed() > FOLLOWS_IN {
                    late = true;
                    self.stands.store(LATER, Ordering::Relaxed);
                    tracing::warn!("owned: {name} switched {}: the title has not taken it over yet; it will at the next start at the latest", word(on));
                }
                std::thread::sleep(Duration::from_millis(if late { 1000 } else { 20 }));
            }
        };
        if let Err(e) = std::thread::Builder::new().name("owned".into()).spawn(watch) {
            tracing::warn!("owned: no thread to watch the title take {name} over: {e}");
        }
    }
}

fn word(on: bool) -> &'static str {
    if on { "on" } else { "off" }
}

/// Whether the old line's `list` names `what`; the subscription has two spellings.
fn named(list: &str, what: &What) -> bool {
    list.split(',').map(str::trim).any(|w| match what {
        What::Store(id) => w.eq_ignore_ascii_case(id),
        What::GtaPlus => w.eq_ignore_ascii_case("gtaplus") || w.eq_ignore_ascii_case("gta+"),
    })
}

impl Addon for Bonus {
    fn info(&self) -> &'static Info {
        self.info
    }

    fn section(&self) -> &'static str {
        "What you own"
    }

    fn folder(&self) -> &'static str {
        "owned"
    }

    /// The answers given at a first start, or written by hand, before there were switches.
    fn before(&self, settings: &str, _data: &std::path::Path) -> Option<bool> {
        larp_addon::value_in(settings, OLD_KEY).is_some_and(|list| named(list, &self.what)).then_some(true)
    }

    unsafe fn install(&self, title: &Title<'_>) -> Result<(), String> {
        if self.what == ULTIMATE.what && std::env::var_os(OLD_ENV).is_some() {
            tracing::warn!("owned: {OLD_ENV} is not read any more: LARP_ULTIMATE_EDITION, LARP_VINTAGE_VICE_CITY and LARP_GTA_PLUS are");
        }
        // SAFETY: the caller's promise.
        unsafe {
            content::found(title.base)?;
            if self.what == What::GtaPlus { gtaplus::install(title.base, self.info.id) } else { Ok(()) }
        }
    }

    fn set(&self, on: bool) {
        let another = match self.what {
            What::Store(id) => {
                xstore::set_owned(id, on);
                true
            }
            What::GtaPlus => gtaplus::set(on),
        };
        self.follow(on, another);
    }

    fn status(&self) -> Option<(String, Tone)> {
        let on = larp_addon::runs(self.info.id);
        match self.stands.load(Ordering::Relaxed) {
            TAKES => return Some(("The game is taking it over".into(), Tone::Wait)),
            LATER => return Some(("Not taken over yet: at the game's next start at the latest".into(), Tone::Wait)),
            _ if !on => return None,
            _ => {}
        }
        let has = match self.what {
            What::Store(id) => content::held(id) == Some(true),
            What::GtaPlus => gtaplus::answers() != 0,
        };
        Some(if has { ("The game has it".into(), Tone::Good) } else { ("Given once the game asks for it".into(), Tone::Wait) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    const ALL: [&Bonus; 3] = [&ULTIMATE, &VINTAGE, &GTA_PLUS];

    fn on(settings: &str) -> [bool; 3] {
        ALL.map(|b| larp_addon::look(b, settings, Path::new(".")).0.on)
    }

    /// Nothing is taken as owned until the player says so.
    #[test]
    fn none_is_owned_by_default() {
        assert_eq!(on(""), [false; 3]);
        assert_eq!(on("[game]\nowned_addons = default\n"), [false; 3]);
        assert_eq!(on("owned_addons = all, *, 9PN4-LBR8RCH, 9ABCDEFGHIJK\n"), [false; 3], "by no pattern");
        assert!(ALL.iter().all(|b| !b.info.on));
    }

    /// The line of older versions counts, as users wrote it, until a switch is used.
    #[test]
    fn the_old_answers_carry_over() {
        assert_eq!(on("owned_addons = 9pn4llbr8rch, 9plvssh8849x   , "), [true, true, false]);
        assert_eq!(on("owned_addons = GTA+ ; mine\n"), [false, false, true]);
        assert_eq!(on("owned_addons = 9PLVSSH8849X,gtaplus"), [false, true, true]);
        assert_eq!(on("owned_addons = 9PN4LLBR8RCH, gtaplus\naddon_gta_plus = off\naddon_vintage_vice_city = on\n"), [true, true, false]);
    }

    #[test]
    fn each_is_its_own() {
        for b in ALL {
            assert_eq!((b.folder(), b.info().live, b.info().on), ("owned", true, false), "{}", b.info.id);
            assert_eq!(ALL.iter().filter(|o| o.what == b.what || std::ptr::eq(o.stands, b.stands)).count(), 1);
        }
    }

    /// Every address is where the title's file has the code it is for.
    #[test]
    fn the_title_has_the_code_at_every_place() {
        let Some(exe) = larp_testkit::title() else {
            println!("skipped: no title here");
            return;
        };
        let exe = std::fs::read(exe).unwrap();
        let u32_at = |at: usize| u32::from_le_bytes(exe[at..at + 4].try_into().unwrap()) as usize;
        let pe = u32_at(0x3c);
        let (count, first) = (u32_at(pe + 4) >> 16, pe + 24 + (u32_at(pe + 20) & 0xffff));
        let file = |rva: usize| {
            let section = (0..count).map(|i| first + 40 * i).find(|s| (u32_at(s + 12)..u32_at(s + 12) + u32_at(s + 16)).contains(&rva));
            section.map(|s| u32_at(s + 20) + rva - u32_at(s + 12)).expect("in a section")
        };
        for (rva, code) in content::PLACES.into_iter().chain(gtaplus::PLACES).chain(crate::benefits::PLACES).chain(crate::again::PLACES) {
            let at = file(rva);
            assert_eq!(&exe[at..at + code.len()], code, "title+{rva:#x}");
        }
    }
}
