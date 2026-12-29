//! C3MENU3: Spotify's page in the F10 menu: what is still missing and what to do about it, step by step, then the
//! station, the search, and how to set it up again. Which rows there are and what they say follows from [`Now`] alone;
//! `crate::addon` does what a press on one asks. docs/topics/spotify.md "Setting it up".

use larp_addon::{About, Control, Icon, Row, Tone};

use crate::player::Link;
use crate::soloist::Key;
use crate::web::{self, SignIn, Web};

/// Spotify's terms; the page has them before anything of Spotify's is fetched.
const TERMS: &str = "https://developer.spotify.com/terms";

/// What the page is made from.
#[derive(Clone, Debug, Default)]
pub struct Now {
    pub link: Link,
    pub key: Key,
    /// Spotify's player is on this PC.
    pub player: bool,
    /// The user has picked the game in their Spotify app, in this run or one before.
    pub paired: bool,
    /// The game waits for another account to do so.
    pub pairing: bool,
    /// What their Spotify app calls the game.
    pub device: String,
    /// Its station is to be on the radio wheel, and the game did not take it.
    pub station: bool,
    pub no_station: bool,
    pub web: Web,
    pub sign_in: SignIn,
    /// The browser did not open the last time.
    pub no_browser: bool,
    /// What came of the last press only after the menu had answered; empty: nothing.
    pub late: String,
}

/// The station's switch.
pub const ON_THE_WHEEL: &str = "Spotify on the radio wheel";

/// What a row is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum What {
    /// Only told.
    Told,
    OpenPage,
    PasteKey,
    /// Another account picks the game.
    Account,
    Station,
    CopyAddress,
    PasteId,
}

pub type Line = (What, Row, About);

impl Now {
    /// There is a key, and a sign-in worked, with it or with the one before.
    fn has_key(&self) -> bool {
        self.key.taken && (self.paired || !self.key.trial)
    }

    /// Nothing is left to do before the music.
    fn done(&self) -> bool {
        self.has_key()
            && match self.link {
                Link::Ready => true,
                Link::Unpaired => false,
                _ => self.paired,
            }
    }

    /// In a few words, for the add-on's row.
    pub fn status(&self) -> (String, Tone) {
        match &self.link {
            Link::NoKey if self.key.refused.is_some() => ("The key was not taken".into(), Tone::Bad),
            Link::NoKey => ("Not set up".into(), Tone::Wait),
            Link::Waiting | Link::Starting => ("Starting".into(), Tone::Dim),
            Link::Fetching(n) => (format!("Fetching Spotify's player, {n} %"), Tone::Wait),
            Link::Unpaired => (format!("Pick \"{}\" in your Spotify app", self.device), Tone::Wait),
            Link::Ready if self.station && !self.no_station => ("Signed in, on the radio and the phone".into(), Tone::Good),
            Link::Ready => ("Signed in, on the phone".into(), Tone::Good),
            Link::Failed(_) => ("Does not work now".into(), Tone::Bad),
        }
    }

    /// The page's rows, in their order.
    pub fn rows(&self) -> Vec<Line> {
        let mut all = Vec::new();
        if !self.done() {
            self.steps(&mut all);
        }
        if self.has_key() {
            self.music(&mut all);
        }
        self.search(&mut all);
        if self.has_key() {
            self.again(&mut all);
        }
        if !self.late.is_empty() {
            (all[0].1.sub, all[0].1.sub_tone) = (self.late.clone(), Tone::Wait);
        }
        all
    }

    /// The three steps to the music. One that is done is only its state.
    fn steps(&self, all: &mut Vec<Line>) {
        let (key, failed) = (&self.key, if let Link::Failed(why) = &self.link { Some(why.clone()) } else { None });
        let says = match key {
            _ if self.has_key() => ("Done", Tone::Good),
            Key { taken: true, .. } => ("Checked at step 3", Tone::Good),
            Key { waits: true, .. } => ("Pasted", Tone::Good),
            Key { refused: Some(_), .. } => ("Not taken", Tone::Bad),
            _ => ("Make one on Spotify's page", Tone::Wait),
        };
        let mut row = told("1. Your key", says);
        row.section = Some("Set up".into());
        row.icon = Some(Icon::Music);
        let mut text = about(
            "Your key",
            format!(
                "It takes Spotify Premium and a free \"Spotify Soloist API key\" of your own.\nOpen Spotify's page, sign in, make a \
                 key there and copy it. Back in the game press Paste. The key is not shown here, and only Spotify's own player gets \
                 it.\nThe game then fetches that player, Soloist, from Spotify (its terms: {TERMS}).\nA file spotify.key beside \
                 larp.exe with the key in it does the same."
            ),
        );
        let not_taken = |why| format!("The key does not work: {why}. Copy it once more on Spotify's page.");
        text.warning = key.refused.as_ref().map(not_taken);
        all.push((What::Told, row, text));
        if !self.has_key() {
            all.push(self.open_page(
                "Opens developer.spotify.com/dashboard in your browser. Sign in there with your Spotify account, make a \"Spotify \
                 Soloist API key\" and copy it. The game goes on behind the browser: Alt+Tab brings you back.",
            ));
            all.push(paste_key("Paste the key"));
        }

        let (says, why) = match (&self.link, self.player) {
            (Link::Fetching(n), _) => ((format!("{n} %"), Tone::Wait), None),
            (_, true) => (("Done".into(), Tone::Good), None),
            (Link::Failed(_), _) => (("Did not come".into(), Tone::Bad), failed.clone()),
            _ if key.waits => (("Comes now".into(), Tone::Wait), None),
            _ => (("Comes by itself".into(), Tone::Dim), None),
        };
        let mut row = told("2. Spotify's player", (&says.0, says.1));
        if !self.player {
            row.sub = "From Spotify. Its terms: developer.spotify.com/terms".into();
        }
        let mut text = about(
            "Spotify's player",
            format!(
                "Soloist, Spotify's own player, plays the music beside the game. Once there is a key the game fetches it from Spotify \
                 (10 MB), and a new one whenever Spotify asks for that. Its terms: {TERMS}"
            ),
        );
        text.warning = why;
        all.push((What::Told, row, text));

        let (says, why) = match &self.link {
            Link::Unpaired => (("Do this now", Tone::Wait), None),
            Link::Failed(_) if self.player && key.taken => (("Does not work now", Tone::Bad), failed),
            _ if key.taken => (("One moment", Tone::Dim), None),
            _ => (("After that", Tone::Dim), None),
        };
        let name = format!("3. Pick \"{}\" in your Spotify app", self.device);
        let mut text = about(
            &format!("Pick \"{}\"", self.device),
            format!(
                "Open Spotify on your phone or PC, on the same network as this game, tap the devices button and pick \"{}\". You do \
                 this once.\nIf Windows asks about its firewall, let Soloist use private networks. The question may stand behind the \
                 game.",
                self.device
            ),
        );
        text.warning = why;
        all.push((What::Told, told(&name, says), text));
    }

    fn music(&self, all: &mut Vec<Line>) {
        let from = all.len();
        if self.done() {
            let (says, tone) = self.status();
            let mut row = told("Your account", (&says, tone));
            row.icon = Some(Icon::Music);
            let mut text = about(
                "Your account",
                "Played by Soloist, Spotify's own player, beside the game. It needs Spotify Premium.".into(),
            );
            if let Link::Failed(why) = &self.link {
                text.warning = Some(why.clone());
                text.text += " If it stays so, paste a new key under \"Set up again\".";
            }
            all.push((What::Told, row, text));
        }
        let row = Row { label: ON_THE_WHEEL.into(), control: Control::Switch(self.station), ..Row::default() };
        let mut text = about(
            ON_THE_WHEEL,
            "A radio station of its own, after the game's last one: tuned in, your music plays, and it pauses when you leave the \
             station. The game's stations stay as they are. Off keeps the phone's app only."
                .into(),
        );
        text.facts.push(("Takes effect".into(), "at once".into(), Tone::Good));
        text.warning = self.no_station.then(|| "The game did not take the station in this run. The phone's app works.".into());
        all.push((What::Station, row, text));
        all.push((
            What::Told,
            told("Name in your Spotify app", (&self.device, Tone::Plain)),
            about(
                "Name in your Spotify app",
                "What your Spotify app calls the game in its list of devices. It is `device` in spotify.ini, in the data folder's \
                 spotify folder."
                    .into(),
            ),
        ));
        all[from].1.section = Some("Music".into());
    }

    /// Search and the user's own playlists: their own step, and not needed for the music.
    fn search(&self, all: &mut Vec<Line>) {
        let from = all.len();
        let (says, why) = match (&self.sign_in, &self.web) {
            _ if !self.has_key() => (("After your key", Tone::Dim), None),
            (SignIn::Waiting, _) => (("Say yes in your browser", Tone::Wait), None),
            (SignIn::Refused(why), Web::Out) => (("Not connected", Tone::Bad), Some(why.clone())),
            (SignIn::Refused(why), Web::Ready) => (("On, as before", Tone::Good), Some(why.clone())),
            (_, Web::Failed(why)) => (("Does not work now", Tone::Bad), Some(why.clone())),
            (_, Web::Ready) => (("On", Tone::Good), None),
            (_, Web::Out) => (("Not set up", Tone::Dim), None),
        };
        let mut text = about(
            "Search all of Spotify",
            "With this the phone's app searches all of Spotify and shows your own playlists. Without it the search finds what is in \
             the app's library. It takes a Client ID of your own, free and made once."
                .into(),
        );
        text.warning = why;
        all.push((What::Told, told("Search all of Spotify", says), text));
        if self.has_key() && self.web == Web::Out {
            all.push(self.open_page(&format!(
                "Opens developer.spotify.com/dashboard in your browser. There:\n1. Choose \"Create app\"; any name and description.\n2. \
                 As Redirect URI put exactly {}: the next row copies it. Press Add.\n3. Agree to Spotify's terms and save.\n4. Copy the \
                 app's \"Client ID\", not the secret.\nThen come back (Alt+Tab) and paste it here.",
                web::REDIRECT
            )));
            all.push((
                What::CopyAddress,
                button("Copy the address", "Copy", web::REDIRECT),
                about(
                    "Copy the address",
                    format!(
                        "Your app on Spotify's page asks for a Redirect URI, and it must be exactly this one: {}\nThis puts it on the \
                         clipboard. Paste it there and press Add.",
                        web::REDIRECT
                    ),
                ),
            ));
            all.push(paste_id("Paste the Client ID"));
        }
        all[from].1.section = Some("Search and your playlists".into());
    }

    /// What a key, an account or an ID is changed with.
    fn again(&self, all: &mut Vec<Line>) {
        let from = all.len();
        all.push(self.open_page("Opens developer.spotify.com/dashboard in your browser, where your key and your app's Client ID are."));
        let (what, mut row, mut text) = paste_key("Use another key");
        if let Some(why) = &self.key.refused {
            (row.sub, row.sub_tone) = ("Not taken: the key from before goes on".into(), Tone::Bad);
            text.warning = Some(format!("The new key does not work: {why}."));
        }
        all.push((what, row, text));
        if self.paired {
            let (word, sub) = if self.pairing { ("Stop", "It waits for the other account") } else { ("Connect", "") };
            all.push((
                What::Account,
                button("Connect another account", word, sub),
                about(
                    "Connect another account",
                    format!(
                        "The music stops and the game waits for the other account: open its Spotify app, on the same network as this \
                         game, tap the devices button and pick \"{}\". After 3 minutes without that, or when you press Stop, the account from \
                         before goes on.",
                        self.device
                    ),
                ),
            ));
        }
        if self.web != Web::Out {
            all.push(paste_id("Use another Client ID"));
        }
        all[from].1.section = Some("Set up again".into());
    }

    fn open_page(&self, text: &str) -> Line {
        let (sub, tone) = if self.no_browser {
            ("Your browser did not open: go to developer.spotify.com/dashboard", Tone::Bad)
        } else {
            ("developer.spotify.com/dashboard", Tone::Plain)
        };
        let row = Row { sub_tone: tone, ..button("Open Spotify's page", "Open", sub) };
        (What::OpenPage, row, about("Open Spotify's page", text.into()))
    }
}

fn told(label: &str, (text, tone): (&str, Tone)) -> Row {
    Row { label: label.into(), control: Control::Text(text.into(), tone), ..Row::default() }
}

fn button(label: &str, word: &str, sub: &str) -> Row {
    Row { label: label.into(), sub: sub.into(), control: Control::Button(word.into()), ..Row::default() }
}

fn about(title: &str, text: String) -> About {
    About { title: title.into(), text, ..About::default() }
}

fn paste_key(label: &str) -> Line {
    let text = format!(
        "Takes the key you copied on Spotify's page from the clipboard. It is not shown here, and only Spotify's own player gets \
         it.\nIf that player, Soloist, is not on this PC yet, the game then fetches it from Spotify. Its terms, which you agree to on \
         Spotify's page: {TERMS}"
    );
    (What::PasteKey, button(label, "Paste", "Copied on Spotify's page; it is not shown here"), about(label, text))
}

fn paste_id(label: &str) -> Line {
    let text = "Copy your app's \"Client ID\" on Spotify's page (32 letters and digits, not the secret), then press this. Your browser \
                shows a page of Spotify's: say yes there. The game waits 5 minutes for that, and you can play on meanwhile.";
    (What::PasteId, button(label, "Paste", "Your browser then asks you for a yes"), about(label, text.into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn now() -> Now {
        Now { link: Link::NoKey, device: "GTA VI".into(), station: true, ..Now::default() }
    }

    fn taken() -> Now {
        Now { link: Link::Ready, key: Key { taken: true, ..Key::default() }, player: true, paired: true, ..now() }
    }

    /// Each row as "section / label: what its control says".
    fn read(now: &Now) -> Vec<String> {
        let rows = now.rows();
        assert!(rows.iter().all(|(_, r, a)| !r.label.is_empty() && !a.title.is_empty() && !a.text.is_empty()));
        assert!(rows[0].1.section.is_some(), "the first row has a heading");
        let mut section = String::new();
        let say = |(_, r, _): &Line| {
            section = r.section.clone().unwrap_or(section.clone());
            let control = match &r.control {
                Control::Text(t, _) => t.clone(),
                Control::Button(word) => format!("[{word}]"),
                Control::Switch(on) => if *on { "on" } else { "off" }.into(),
                other => panic!("{other:?}"),
            };
            format!("{section} / {}: {control}", r.label)
        };
        rows.iter().map(say).collect()
    }

    const PICK: &str = "3. Pick \"GTA VI\" in your Spotify app";

    /// The three steps of the page.
    fn steps(now: &Now) -> [String; 3] {
        let all = read(now);
        let step = |i: usize| all.iter().find_map(|r| r.strip_prefix("Set up / ").filter(|r| r.starts_with(&format!("{}. ", i + 1))));
        std::array::from_fn(|i| step(i).unwrap_or("not a step").to_owned())
    }

    fn can_paste(now: &Now) -> bool {
        read(now).iter().any(|r| r == "Set up / Paste the key: [Paste]")
    }

    fn warning(now: &Now, label: &str) -> String {
        now.rows().into_iter().find(|(_, r, _)| r.label == label).and_then(|(.., a)| a.warning).unwrap_or_default()
    }

    #[test]
    fn without_a_key_the_page_says_the_steps_in_order() {
        let all = [
            "Set up / 1. Your key: Make one on Spotify's page",
            "Set up / Open Spotify's page: [Open]",
            "Set up / Paste the key: [Paste]",
            "Set up / 2. Spotify's player: Comes by itself",
            "Set up / 3. Pick \"GTA VI\" in your Spotify app: After that",
            "Search and your playlists / Search all of Spotify: After your key",
        ];
        assert_eq!(read(&now()), all);
        assert_eq!(now().status(), ("Not set up".into(), Tone::Wait));
        // Spotify's terms stand there before the paste: on the page itself, and beside every row up to it.
        let rows = now().rows();
        assert!(rows.iter().any(|(_, r, _)| r.sub.contains("terms: developer.spotify.com/terms")));
        assert!([0, 2, 3].iter().all(|&i| rows[i].2.text.contains("from Spotify") && rows[i].2.text.contains(TERMS)));
    }

    #[test]
    fn each_step_shrinks_to_its_state_once_it_is_done() {
        let mut n = Now { link: Link::Fetching(40), key: Key { waits: true, ..Key::default() }, ..now() };
        assert_eq!(steps(&n), ["1. Your key: Pasted", "2. Spotify's player: 40 %", &format!("{PICK}: After that")]);
        assert_eq!(n.status().0, "Fetching Spotify's player, 40 %");
        assert!(can_paste(&n), "another one can be given at any time");
        n = Now { link: Link::Unpaired, paired: false, ..taken() };
        assert_eq!(steps(&n), ["1. Your key: Done", "2. Spotify's player: Done", &format!("{PICK}: Do this now")]);
        assert_eq!(n.status().0, "Pick \"GTA VI\" in your Spotify app");
        // Whether a key is right shows at the first sign-in.
        n.key.trial = true;
        assert_eq!(steps(&n), ["1. Your key: Checked at step 3", "2. Spotify's player: Done", &format!("{PICK}: Do this now")]);
        assert!(can_paste(&n) && !read(&n).iter().any(|r| r.starts_with("Music") || r.starts_with("Set up again")));
        // One in place of a key that worked: the page stays as it is.
        n = Now { key: Key { taken: true, trial: true, ..Key::default() }, ..taken() };
        assert_eq!(read(&n), read(&taken()));
        // Who was signed in before sees no steps while it starts.
        n = Now { link: Link::Starting, ..taken() };
        assert_eq!(read(&n)[0], "Music / Your account: Starting");
    }

    #[test]
    fn once_it_plays_the_steps_are_gone_and_can_be_done_again() {
        let all = [
            "Music / Your account: Signed in, on the radio and the phone",
            "Music / Spotify on the radio wheel: on",
            "Music / Name in your Spotify app: GTA VI",
            "Search and your playlists / Search all of Spotify: Not set up",
            "Search and your playlists / Open Spotify's page: [Open]",
            "Search and your playlists / Copy the address: [Copy]",
            "Search and your playlists / Paste the Client ID: [Paste]",
            "Set up again / Open Spotify's page: [Open]",
            "Set up again / Use another key: [Paste]",
            "Set up again / Connect another account: [Connect]",
        ];
        assert_eq!(read(&taken()), all);
        for n in [Now { station: false, ..taken() }, Now { no_station: true, ..taken() }] {
            assert_eq!(n.status().0, "Signed in, on the phone");
        }
        assert!(warning(&Now { no_station: true, ..taken() }, ON_THE_WHEEL).contains("did not take the station"));
        let n = Now { web: Web::Ready, ..taken() };
        assert_eq!(read(&n)[3], "Search and your playlists / Search all of Spotify: On");
        assert_eq!(read(&n)[4..].iter().map(|r| r.split(": ").next().unwrap()).collect::<Vec<_>>(), [
            "Set up again / Open Spotify's page",
            "Set up again / Use another key",
            "Set up again / Connect another account",
            "Set up again / Use another Client ID"
        ]);
    }

    #[test]
    fn what_went_wrong_is_said_with_a_way_on() {
        let refused = Key { refused: Some("the key is not valid".into()), ..Key::default() };
        let n = Now { key: refused.clone(), ..now() };
        assert!(steps(&n)[0] == "1. Your key: Not taken" && can_paste(&n));
        assert!(warning(&n, "1. Your key").contains("the key is not valid"));
        assert_eq!(n.status(), ("The key was not taken".into(), Tone::Bad));
        // Another one that is not taken leaves the first in place.
        let n = Now { key: Key { taken: true, ..refused }, ..taken() };
        assert_eq!(read(&n)[0], "Music / Your account: Signed in, on the radio and the phone");
        assert!(n.rows().iter().any(|(w, r, _)| *w == What::PasteKey && r.sub.starts_with("Not taken")));
        assert!(warning(&n, "Use another key").contains("not valid"));
        // The network.
        let gone = || Link::Failed("It tries again in a moment. No network".into());
        let n = Now { link: gone(), key: Key { waits: true, ..Key::default() }, ..now() };
        assert_eq!(steps(&n)[1], "2. Spotify's player: Did not come");
        assert!(warning(&n, "2. Spotify's player").contains("No network"));
        let n = Now { link: gone(), paired: false, ..taken() };
        assert_eq!(steps(&n)[2], format!("{PICK}: Does not work now"));
        assert!(read(&n).iter().any(|r| r.ends_with("Use another key: [Paste]")) && !warning(&n, PICK).is_empty());
        let n = Now { link: gone(), ..taken() };
        assert_eq!((read(&n)[0].as_str(), n.status().1), ("Music / Your account: Does not work now", Tone::Bad));
        assert!(warning(&n, "Your account").contains("No network"));
        assert!(Now { no_browser: true, ..now() }.rows()[1].1.sub.contains("go to developer.spotify.com"));
    }

    #[test]
    fn the_searchs_own_sign_in_is_followed() {
        let label = "Search all of Spotify";
        let says = |sign_in: SignIn, web: Web| {
            let n = Now { sign_in, web, ..taken() };
            let row = read(&n).into_iter().find_map(|r| r.split(&format!("{label}: ")).nth(1).map(str::to_owned));
            (row.unwrap(), warning(&n, label))
        };
        assert_eq!(says(SignIn::Waiting, Web::Out), ("Say yes in your browser".into(), String::new()));
        assert_eq!(says(SignIn::Refused("said no".into()), Web::Out), ("Not connected".into(), "said no".into()));
        assert_eq!(says(SignIn::Refused("said no".into()), Web::Ready), ("On, as before".into(), "said no".into()));
        assert_eq!(says(SignIn::None, Web::Failed("a pause".into())), ("Does not work now".into(), "a pause".into()));
        assert_eq!(says(SignIn::Refused("said no".into()), Web::Failed("a pause".into())), ("Does not work now".into(), "a pause".into()));
    }

    /// The page as a person sees it (`LARP_UI_PICTURES`: the folder the pictures are written to), and that every row's
    /// text fits beside it.
    #[test]
    fn every_text_fits_beside_its_row() {
        use larp_ui::menu::{Scene, View};
        use larp_ui::text::wrap;
        let failed = Link::Failed("It tries again in a moment. Nothing came from Spotify's server".into());
        let pages = [
            ("new", now(), 0),
            ("fetching", Now { link: Link::Fetching(40), key: Key { waits: true, ..Key::default() }, ..now() }, 1),
            ("pick", Now { link: Link::Unpaired, paired: false, ..taken() }, 2),
            ("ready", taken(), 4),
            ("searching", Now { web: Web::Ready, ..taken() }, 5),
            ("failed", Now { link: failed, ..taken() }, 0),
        ];
        for (name, n, picked) in pages {
            let rows = n.rows();
            for (cursor, (_, row, about)) in rows.iter().enumerate() {
                let view = View {
                    title: "Spotify".into(),
                    subtitle: "Your own Spotify on the car radio and on the phone".into(),
                    crumb: Some("Addons".into()),
                    rows: rows.iter().map(|r| r.1.clone()).collect(),
                    cursor,
                    about: about.clone(),
                    ..View::default()
                };
                // As the panel lays it out in a picture of 1080 rows: 430 units wide, 20 lines at the most.
                let body = larp_ui::parts::letters::body(1.0);
                let warned = about.warning.as_ref().map_or(0, |w| wrap(w, &body, 368.0).len() + 1);
                let lines = wrap(&about.text, &body, 430.0).len() + warned;
                assert!(lines <= 19, "{}: {lines} lines", row.label);
                if cursor == picked {
                    let mut scene = Scene::default();
                    // (It fades in: the last of a few draws stands still.)
                    let drawn = (0..6).map(|_| scene.draw(&view, [1920, 1080], 0.5, None).scene).last();
                    larp_ui::soft::keep(&format!("spotify-{name}"), &drawn.unwrap());
                }
            }
        }
    }
}
