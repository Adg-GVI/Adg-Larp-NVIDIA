//! The last pick, for the next session: `keep-station.ini` beside `settings.ini`.

use std::path::Path;

use crate::keep::Choice;
use crate::title;

pub const FILE: &str = "keep-station.ini";

/// The choice a file's text holds; what is missing or cannot be read is as if nothing had been picked.
pub fn read(text: &str) -> Choice {
    let value = |key: &str| larp_addon::value_in(text, key).unwrap_or("");
    let is = |key: &str| larp_addon::switch(value(key)).ok().flatten();
    let name = u32::from_str_radix(value("station"), 16).ok().filter(|name| *name != title::ANY).unwrap_or(0);
    let words = if name == 0 { String::new() } else { value("name").chars().filter(|c| !c.is_control()).collect() };
    Choice { name, on: is("radio").unwrap_or(true), wheel: name != 0 && is("wheel").unwrap_or(false), words }
}

pub fn text(choice: &Choice) -> String {
    let word = |is: bool, yes: &'static str, no: &'static str| if is { yes } else { no };
    // (What `value_in` takes for the start of a remark.)
    let words = choice.words.replace([';', '#'], " ");
    format!(
        "; The radio station you picked last, for the next vehicle you drive (F10, Addons, Keep the radio station).\n\
         station = {:08x}\nname = {}\nradio = {}\nwheel = {}\n",
        choice.name,
        words.trim(),
        word(choice.on, "on", "off"),
        word(choice.wheel, "yes", "no"),
    )
}

/// Writes it whole or not at all.
pub fn write(file: &Path, choice: &Choice) -> std::io::Result<()> {
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let part = file.with_extension("part");
    std::fs::write(&part, text(choice))?;
    std::fs::rename(&part, file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_choice_comes_back_as_it_was() {
        let choice = |name, on, wheel, words: &str| Choice { name, on, wheel, words: words.into() };
        for c in [
            choice(0x0BE3_AF73, true, true, "Made-up FM 1.5"),
            choice(0xFFFF_FFFF, false, false, ""),
            choice(0, false, false, ""),
            Choice::none(),
        ] {
            assert_eq!(read(&text(&c)), c);
        }
        let odd = read(&text(&choice(5, true, true, "Made; up # 1")));
        assert_eq!((odd.name, odd.on, odd.wheel, odd.words.as_str()), (5, true, true, "Made  up   1"));
    }

    #[test]
    fn a_file_that_makes_no_sense_is_no_choice() {
        let senseless = [
            "",
            "station =\n",
            "station = made\nname = up\nwheel = yes\n",
            "station = 1234567890\n",
            "station = ebe23568\nname = Any\n",
            "\u{0}\u{1}",
        ];
        for text in senseless {
            assert_eq!(read(text), Choice::none(), "{text:?}");
        }
        assert_eq!(read("station = 12\nradio = maybe\nwheel = perhaps\n"), Choice { name: 0x12, ..Choice::none() });
    }

    #[test]
    fn it_is_written_whole_and_over_the_old_one() {
        let folder = larp_testkit::root().join("Work").join("tmp").join(format!("keep-station-{}", std::process::id()));
        let file = folder.join("data").join(FILE);
        let (one, two) = (Choice { name: 1, ..Choice::none() }, Choice { name: 2, on: false, ..Choice::none() });
        write(&file, &one).unwrap();
        write(&file, &two).unwrap();
        let there = std::fs::read_to_string(&file).map(|t| read(&t));
        let files = std::fs::read_dir(folder.join("data")).unwrap().count();
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!((there.unwrap(), files), (two, 1));
    }
}
