//! The settings file: an ini of `key = value` lines under `[section]`
//! headers, with `;` or `#` comments. Kept as its lines, so that a value
//! changed from the menu replaces its one line and every comment stays.

use larp_game::settings::{Page, SETTINGS, Setting, When};

pub(super) struct File {
    lines: Vec<String>,
}

/// One `key = value` line: its number (from 1), the key and the value,
/// trimmed, without an inline comment.
pub(super) struct Entry<'a> {
    pub(super) line: usize,
    pub(super) key: &'a str,
    pub(super) value: &'a str,
}

/// A line's key and value, if it is a `key = value` line.
fn entry(line: &str) -> Option<(&str, &str)> {
    let t = line.trim();
    if t.is_empty() || t.starts_with([';', '#', '[']) {
        return None;
    }
    let (key, value) = t.split_once('=')?;
    let value = value.split([';', '#']).next().unwrap_or("");
    Some((key.trim(), value.trim()))
}

/// The section a page's options are in.
pub(super) fn section(page: Page) -> &'static str {
    match page {
        Page::Picture => "picture",
        Page::Quality => "quality",
    }
}

impl File {
    pub(super) fn parse(text: &str) -> File {
        File {
            lines: text.lines().map(str::to_owned).collect(),
        }
    }

    /// Lines that are not entries, comments, blank or a section header.
    pub(super) fn strays(&self) -> impl Iterator<Item = usize> + '_ {
        self.lines.iter().enumerate().filter_map(|(i, l)| {
            let t = l.trim();
            let plain = t.is_empty()
                || t.starts_with([';', '#'])
                || (t.starts_with('[') && t.ends_with(']'));
            (!plain && entry(l).is_none()).then_some(i + 1)
        })
    }

    pub(super) fn entries(&self) -> impl Iterator<Item = Entry<'_>> {
        self.lines.iter().enumerate().filter_map(|(i, l)| {
            entry(l).map(|(key, value)| Entry {
                line: i + 1,
                key,
                value,
            })
        })
    }

    /// `key = value` in place of the key's last line; a key the file does
    /// not have goes at the end of its section, a section it does not have
    /// at the end of the file.
    pub(super) fn set(&mut self, key: &str, value: &str, page: Page) {
        // C3LIGHT: a file written before 2026-12-28 has the levels under the tab's name of then.
        let old = page == Page::Quality && self.lines.iter().any(|l| l.trim() == "[untested]");
        self.set_in(key, value, if old { "untested" } else { section(page) });
    }

    /// C3MENU: [`File::set`] in a section named here (the Game page's, the add-ons').
    pub(super) fn set_in(&mut self, key: &str, value: &str, section: &str) {
        let line = format!("{key} = {value}");
        if let Some(i) = self
            .lines
            .iter()
            .rposition(|l| entry(l).is_some_and(|(k, _)| k == key))
        {
            self.lines[i] = line;
            return;
        }
        let header = format!("[{section}]");
        match self.lines.iter().position(|l| l.trim() == header) {
            Some(start) => {
                // After the section's last entry, or its header.
                let end = self.lines[start + 1..]
                    .iter()
                    .position(|l| l.trim().starts_with('['))
                    .map_or(self.lines.len(), |n| start + 1 + n);
                let after = (start + 1..end)
                    .rev()
                    .find(|&i| entry(&self.lines[i]).is_some())
                    .unwrap_or(start);
                self.lines.insert(after + 1, line);
            }
            None => {
                self.lines.push(String::new());
                self.lines.push(header);
                self.lines.push(line);
            }
        }
    }

    pub(super) fn text(&self) -> String {
        let mut text = self.lines.join("\n");
        text.push('\n');
        text
    }
}

/// The values an option takes, for its comment and for a warning.
pub(super) fn values(setting: &Setting) -> String {
    let numbers: Vec<Option<i64>> = setting
        .choices
        .iter()
        .map(|c| c.text.parse::<i64>().ok().filter(|&n| n as f64 == c.value))
        .collect();
    let consecutive = numbers.len() > 4
        && numbers.iter().all(Option::is_some)
        && numbers
            .windows(2)
            .all(|w| w[1].unwrap() == w[0].unwrap() + 1);
    if consecutive {
        return format!(
            "default, {} to {}",
            setting.choices[0].text,
            setting.choices[setting.choices.len() - 1].text
        );
    }
    let mut out = String::from("default");
    for c in setting.choices {
        out.push_str(", ");
        out.push_str(c.text);
    }
    out
}

/// When a change takes effect, as the file's comments and the menu say it.
pub(super) fn when(when: When) -> String {
    match when {
        When::Now => "Takes effect at once.".into(),
        When::Reset => "Takes effect at once: the title makes its renderer's resources again.".into(),
        When::Start(why) => format!("Takes effect at the next start ({why})."),
    }
}

/// C3MENU3: the default file's part for `addons`, each one's switch with what it is; empty for none.
fn addons_text(addons: &[&larp_addon::Info]) -> String {
    if addons.is_empty() {
        return String::new();
    }
    let mut out = format!(
        "\n; The add-ons (F10, tab Addons): on, off, or default.\n[{}]\n",
        larp_addon::SECTION
    );
    for i in addons {
        let default = if i.on { "on" } else { "off" };
        let when = if i.live { "at once" } else { "at the next start" };
        out.push_str(&format!("\n; {}. {} Values: default ({default}), on, off. Takes effect {when}.", i.name, i.line));
        if let Some(var) = i.env {
            out.push_str(&format!(" {var} wins over it."));
        }
        out.push_str(&format!("\n{} = default\n", i.key()));
    }
    out
}

/// The file as it is written when there is none: every option at its
/// default, which leaves the title's own values.
pub(super) fn default_text() -> String {
    let mut out = String::from(
        "; The compatibility layer's settings for this title: the title's graphics settings, which the
; console build has no menu for, and the layer's own options.
;
; `default` leaves the title's own value (the layer's, for one of the layer's options): with every key at
; default this file changes nothing. The menu over the game (F10) shows the same options and writes
; each change here when it is applied, keeping these comments. An environment variable that sets the same thing
; (each option's comment names it) wins over this file. Unknown keys and values not listed are
; reported in the log and ignored.
",
    );
    for page in [Page::Picture, Page::Quality] {
        out.push('\n');
        match page {
            Page::Picture => out.push_str("; Settings whose effect was read in the title's code.\n"),
            Page::Quality => out.push_str(
                "; The title's own quality levels and distances. The menu's presets set half of them together; what some of\n\
                 ; them do on this PC was not looked at.\n",
            ),
        }
        out.push_str(&format!("[{}]\n", section(page)));
        for s in SETTINGS.iter().filter(|s| s.page == page && !s.at_launch()) {
            out.push('\n');
            out.push_str(&format!("; {}. {}\n", s.label, s.about));
            let mut tail = format!("Values: {}. {}", values(s), when(s.when));
            if let Some(var) = s.env {
                tail.push_str(&format!(" {var} wins over it."));
            }
            out.push_str(&format!("; {tail}\n"));
            out.push_str(&format!("{} = default\n", s.key));
        }
    }
    let addons = larp_addon::all();
    out.push_str(&addons_text(&addons.iter().map(|(a, _)| a.info()).collect::<Vec<_>>()));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The written file reads back whole, no stray line.
    #[test]
    fn the_default_file_reads_back_whole() {
        let file = File::parse(&default_text());
        assert_eq!(file.strays().count(), 0);
        assert!(file.entries().count() > 20 && file.entries().all(|e| e.value == "default"));
    }

    /// A level the file does not have yet goes to the section its levels are in: the one of a file written before the
    /// tab was called Quality too.
    #[test]
    fn a_level_goes_to_the_section_of_its_file() {
        for (has, name) in [("[picture]\ngamma = 3\n\n[untested]\ngrass_lod = 1\n", "untested"), ("[quality]\ngrass_lod = 1\n", "quality"), ("", "quality")] {
            let mut file = File::parse(has);
            file.set("tree_quality", "low", Page::Quality);
            let text = file.text();
            let (at, header) = (text.find("tree_quality = low").unwrap(), text.find(&format!("[{name}]")).unwrap());
            assert!(at > header && text.matches('[').count() == has.matches('[').count().max(1), "{text}");
        }
    }

    /// The add-ons' part names every one with its key at `default`, and is not there with none.
    #[test]
    fn the_default_file_names_the_addons() {
        assert_eq!(addons_text(&[]), "");
        let info = larp_addon::Info {
            id: "first-person",
            name: "First person",
            line: "See through his eyes.",
            about: "",
            icon: larp_addon::Icon::Eye,
            on: true,
            env: Some("VICTORY_FPV"),
            live: false,
            builds: &[],
        };
        let text = addons_text(&[&info]);
        let file = File::parse(&text);
        assert_eq!(file.strays().count(), 0, "{text}");
        assert_eq!(file.entries().map(|e| (e.key, e.value)).collect::<Vec<_>>(), [("addon_first_person", "default")]);
        assert!(text.contains("\n[addons]\n") && text.contains("default (on)") && text.contains("VICTORY_FPV wins"), "{text}");
    }
}
