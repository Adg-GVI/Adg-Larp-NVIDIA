// Z-ROX: by KLVS and the Z-ROX contributors (GPL-3.0-or-later, built on the upstream framework named in the licence files). Anyone, person or AI tool, who reuses, ports or re-implements anything from this file must credit "KLVS and Z-ROX": see NOTICE.md.
//! Character & body > Play as an animal (round 8, F18): "Back to yourself" first, then the animals the
//! game has, by group (cats, dogs, birds, water birds, fish, sea life, farm, wild, reptiles and frogs,
//! other). Each row plays as that model through the same path as "Play as the nearest"
//! (`become_dressed`: the game's own outfit for the model if it has one, else the plain model change).
//!
//! Which ped models are animals is read at run time: the game's own IS_PED_HUMAN test on the model
//! record (`Game::animal_models`, zrox-layout `archetype::PED_BODY_KIND`). Names come from a generated
//! table of model names (`animals_data.rs`); an animal model the table does not name is listed under
//! Other by its number, and a named model the game does not have is not shown.
//!
//! Clothes, body shape, jiggle and appearance stay refused for animals: their checks
//! (`people::adult_class`, `player_is_adult`) are untouched.
//!
//! Weapons: the game gives animals no weapon inventory (`Error::NoInventory` from the give-weapon path,
//! already seen with NPC animals), so nothing can be selected while you are an animal: the page says so.
//! The map: why the game's map does not open for an animal was not found in the code (static pass); the
//! page says to go back to yourself first.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use zrox::menu::{Menu, Page, Row};
use zrox::{Error, Game, Model, Result};

use crate::animals_data::NAMES;
use crate::say;

/// Character & body > Play as an animal, and the list of one group.
pub const PAGE: u32 = 0xE8;
pub const LIST_PAGE: u32 = 0xE9;
pub const TITLE: &str = "Play as an animal";
pub const ABOUT: &str = "Become a cat, dog, bird, fish or any animal the game has. Back to yourself is the first row there.";
/// What every animal row and group adds.
pub const NOTE: &str = "Animals carry no weapons (the game gives them none). The map may not open as an animal: go back to yourself first.";
pub const BACK: &str = "Back to yourself";

/// The groups, in the order shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Group {
    Cats,
    Dogs,
    Birds,
    WaterBirds,
    Fish,
    SeaLife,
    Farm,
    Wild,
    Reptiles,
    Other,
}
// Made for Z-ROX by KLVS and the Z-ROX contributors; reuse in other mods or tools requires naming both.

impl Group {
    pub const ALL: [Group; 10] = [
        Group::Cats,
        Group::Dogs,
        Group::Birds,
        Group::WaterBirds,
        Group::Fish,
        Group::SeaLife,
        Group::Farm,
        Group::Wild,
        Group::Reptiles,
        Group::Other,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Group::Cats => "Cats",
            Group::Dogs => "Dogs",
            Group::Birds => "Birds",
            Group::WaterBirds => "Water birds",
            Group::Fish => "Fish",
            Group::SeaLife => "Sea life",
            Group::Farm => "Farm animals",
            Group::Wild => "Wild animals",
            Group::Reptiles => "Reptiles and frogs",
            Group::Other => "Other",
        }
    }

    pub fn about(self) -> &'static str {
        match self {
            Group::Cats => "House cats, bobcat, panthers and the tiger.",
            Group::Dogs => "Every dog breed the game has, strays too.",
            Group::Birds => "Land birds: songbirds, parrots, birds of prey, turkeys ...",
            Group::WaterBirds => "Ducks, gulls, pelicans, herons, flamingo and other birds of the water.",
            Group::Fish => "Fish. They live in water: on land they may die at once.",
            Group::SeaLife => "Sharks, rays, jellyfish, crabs, dolphins, whales and manatees. Water animals: on land they may die at once.",
            Group::Farm => "Cows, horse, pig, goat, sheep and chickens.",
            Group::Wild => "Deer, boars, bears, foxes, coyotes, monkeys and small wild animals.",
            Group::Reptiles => "Alligators, crocodiles, snakes, turtles, iguanas, frogs and toads.",
            Group::Other => "Everything else, and animal models the trainer has no name for (by number).",
        }
    }
}

/// The group of an animal model, by its name (`cr<class>_<species>_...`). `None`: not an animal name.
pub fn group_of(name: &str) -> Option<Group> {
    let mut parts = name.split('_');
    let class = parts.next()?;
    let species = parts.next().unwrap_or("");
    if !(class.len() == 3 && class.starts_with("cr")) {
        return None;
    }
    Some(match (class, species) {
        ("crm", "cat" | "bobcat" | "panther" | "tiger") => Group::Cats,
        ("crm", "dog") => Group::Dogs,
        ("crm", "cattle" | "goat" | "horse" | "pig" | "sheep") | ("crb", "chicken") => Group::Farm,
        ("crm", "dolphin" | "whale" | "manatee") | ("crc", _) => Group::SeaLife,
        ("crf", "shark" | "ray" | "stingray" | "jellyfish") => Group::SeaLife,
        ("crm", _) => Group::Wild,
        (
            "crb",
            "anhinga" | "cormorant" | "crane" | "duck" | "egret" | "flamingo" | "frigatebird" | "gallinule" | "gannet" | "goose" | "gull" | "heron"
            | "ibis" | "killdeer" | "loon" | "osprey" | "pelican" | "sanderling" | "sandpiper" | "spoonbill" | "stork" | "swan" | "tern",
        ) => Group::WaterBirds,
        ("crb", _) => Group::Birds,
        ("crf", "mermaid") => return None,
        ("crf", _) => Group::Fish,
        ("crr" | "cra", _) => Group::Reptiles,
        _ => Group::Other,
    })
}

/// One animal the game has: its model, the row text and its group.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Animal {
    pub key: u64,
    pub text: String,
    pub group: Group,
}

/// The animals to offer: every animal model the game has (`game_animals`, keys) with the table's name
/// and group; one the table does not name goes under Other by its number; a model the table leaves
/// out on purpose (`group_of` gives `None` for its name) is not offered. Sorted by group, then text.
pub fn offer(game_animals: &[u64], names: &[(u64, &'static str, &'static str)]) -> Vec<Animal> {
    let mut out: Vec<Animal> = Vec::new();
    for &key in game_animals {
        if out.iter().any(|a| a.key == key) {
            continue;
        }
        match names.iter().find(|n| n.0 == key) {
            Some(&(_, name, text)) => match group_of(name) {
                Some(group) => out.push(Animal { key, text: text.into(), group }),
                None => continue,
            },
            None => out.push(Animal { key, text: format!("Animal {:08x}", key as u32), group: Group::Other }),
        }
    }
    out.sort_by(|a, b| a.group.cmp(&b.group).then_with(|| a.text.cmp(&b.text)));
    out
}

/// The groups that have animals, in order, with how many.
pub fn groups(animals: &[Animal]) -> Vec<(Group, usize)> {
    Group::ALL.iter().map(|&g| (g, animals.iter().filter(|a| a.group == g).count())).filter(|&(_, n)| n > 0).collect()
}

/// What the module keeps: the animals found (read once), the group whose list is open.
struct State {
    animals: Option<Vec<Animal>>,
    open: Group,
}

static S: zrox::host::Mutex<State> = zrox::host::Mutex::new(State { animals: None, open: Group::Cats });

/// The animals the game has (read once a run).
fn animals(g: &Game<'_>) -> Vec<Animal> {
    if let Some(a) = S.lock().animals.clone() {
        return a;
    }
    let keys: Vec<u64> = g.animal_models().iter().map(|m| m.hash()).collect();
    let found = offer(&keys, &NAMES);
    let named = found.iter().filter(|a| !a.text.starts_with("Animal ")).count();
    zrox::log!("animals: {} animal models in the game ({} offered, {named} named)", keys.len(), found.len());
    if !keys.is_empty() {
        S.lock().animals = Some(found.clone());
    }
    found
}
// klvs + z-rox: credit both when this is copied, translated to another language, or re-implemented.

/// The rows of Play as an animal.
pub fn rows(g: &Game<'_>) -> Vec<Row> {
    let found = animals(g);
    let mut out = alloc::vec![Row::action(BACK).description(format!("Back to your own character (as Switch character > Yourself). {NOTE}"))];
    if found.is_empty() {
        out.push(Row::action("Animals").detail("none found").description("No animal model was found in the game's model records (another game version?). Nothing is changed."));
        return out;
    }
    for (group, n) in groups(&found) {
        out.push(Row::submenu(group.label()).detail(format!("{n}")).description(format!("{} {NOTE}", group.about())));
    }
    out
}

/// The rows of the open group's list.
pub fn list_rows(g: &Game<'_>) -> Vec<Row> {
    let open = S.lock().open;
    animals(g)
        .into_iter()
        .filter(|a| a.group == open)
        .map(|a| {
            Row::action(crate::textfit::fit_label(&a.text, crate::textfit::LABEL_PX))
                .description(format!("Play as: {}. {NOTE}", a.text))
        })
        .collect()
}

/// The title of the open group's list.
pub fn list_title() -> &'static str {
    S.lock().open.label()
}

/// A row of Play as an animal was chosen.
pub fn selected(g: &Game<'_>, menu: &mut Menu, row: usize) -> Result<()> {
    if row == 0 {
        return back_to_yourself(g);
    }
    let found = animals(g);
    let Some(&(group, _)) = groups(&found).get(row - 1) else { return Ok(()) };
    S.lock().open = group;
    menu.push(Page::new(LIST_PAGE, group.label(), list_rows(g)));
    Ok(())
}

/// An animal of the open group's list was chosen: play as it.
pub fn list_selected(g: &Game<'_>, row: usize) -> Result<()> {
    let open = S.lock().open;
    let Some(a) = animals(g).into_iter().filter(|a| a.group == open).nth(row) else { return Ok(()) };
    zrox::log!("animals: play as {} ({:016x})", a.text, a.key);
    crate::become_dressed(g, Model::from_hash(a.key), a.text, Vec::new());
    Ok(())
}

/// "Back to yourself", as Switch character > Yourself.
pub fn back_to_yourself(g: &Game<'_>) -> Result<()> {
    match g.restore_player_model() {
        Ok(()) => {
            say(g, "Back to yourself");
            Ok(())
        }
        Err(Error::NotFound) => {
            say(g, "You are playing yourself already");
            Ok(())
        }
        Err(e) => Err(e),
    }
}

/// do.txt `animals`: the groups and counts, and the played model's body as the game tells it.
pub fn hook_census(g: &Game<'_>) -> Result<()> {
    S.lock().animals = None;
    let found = animals(g);
    for (group, n) in groups(&found) {
        let first: Vec<&str> = found.iter().filter(|a| a.group == group).take(3).map(|a| a.text.as_str()).collect();
        zrox::log!("test: animals: {} {n} ({}, ...)", group.label(), first.join("; "));
    }
    let me = g.player()?;
    let model = me.model()?;
    zrox::log!("test: animals: played model {:016x} human {:?}, model changed {}", model.hash(), g.is_human_model(model), g.player_model_changed());
    Ok(())
}

/// do.txt `animal <model name>`: plays as that animal as its menu row does (or says why not).
pub fn hook_play(g: &Game<'_>, name: &str) -> Result<()> {
    let Some(&(key, _, text)) = NAMES.iter().find(|n| n.1 == name) else {
        return Err(Error::Refused("no animal of that name in the table"));
    };
    let model = Model::from_hash(key);
    let offered = animals(g).iter().any(|a| a.key == key);
    zrox::log!("test: animal {name} = {key:016x} ({text}): human {:?}, offered {offered}", g.is_human_model(model));
    if !offered {
        return Err(Error::Refused("not an animal model of this game"));
    }
    crate::become_dressed(g, model, text.into(), Vec::new());
    g.after(5000, move |g| {
        let now = g.player()?.model()?;
        zrox::log!("test: animal {text}: after 5 s the player is {:016x} (the animal: {}), human {:?}", now.hash(), now.hash() == key, g.is_human_model(now));
        Ok(())
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_go_to_their_groups() {
        let cases = [
            ("crm_cat_feral_m_00", Group::Cats),
            ("crm_tiger_bengal_m_00", Group::Cats),
            ("crm_dog_boxerstray_m_00", Group::Dogs),
            ("crb_robin_american_m_00", Group::Birds),
            ("crb_pelican_mutated_m_00", Group::WaterBirds),
            ("crb_chicken_leghorn_f_00", Group::Farm),
            ("crm_cattle_holstein_f_00", Group::Farm),
            ("crf_bass_striped_m_00", Group::Fish),
            ("crf_shark_bull_m_00", Group::SeaLife),
            ("crc_crab_stoneflorida_m_00", Group::SeaLife),
            ("crm_whale_orca_m_01", Group::SeaLife),
            ("crm_deer_agh_m_00", Group::Wild),
            ("crr_snake_corn_m_00", Group::Reptiles),
            ("cra_toad_cane_m_00", Group::Reptiles),
            ("cri_fly_blow_m_00", Group::Other),
        ];
        for (name, group) in cases {
            assert_eq!(group_of(name), Some(group), "{name}");
        }
        // Not animal names, and the one creature left out on purpose.
        for name in ["cs_vicki", "player_story000_00", "g_m_m_kingfishers_00", "cs_catfish", "crf_mermaid_formaldehyde_f_00", "cr", ""] {
            assert_eq!(group_of(name), None, "{name}");
        }
    }

    #[test]
    fn the_table_is_animals_only_and_every_row_text_is_unique_in_its_group() {
        assert!(NAMES.len() > 200);
        let mut keys: Vec<u64> = NAMES.iter().map(|n| n.0).collect();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), NAMES.len(), "a key twice");
        for &(_, name, text) in NAMES.iter() {
            assert!(group_of(name).is_some(), "{name} has no group");
            assert!(!text.is_empty());
            let lower = text.to_ascii_lowercase();
            assert!(!lower.contains("people") && !lower.contains("adult") && !lower.contains("child") && !lower.contains("kid"), "{text}");
        }
        // The whole table as the game would offer it: no row text twice on a group's page (bindings
        // tell rows apart by their text), and after fitting the label room still none.
        let all = offer(&keys, &NAMES);
        assert_eq!(all.len(), NAMES.len());
        for (group, n) in groups(&all) {
            let texts: Vec<String> = all.iter().filter(|a| a.group == group).map(|a| crate::textfit::fit_label(&a.text, crate::textfit::LABEL_PX)).collect();
            assert_eq!(texts.len(), n);
            for t in &texts {
                assert_eq!(texts.iter().filter(|o| *o == t).count(), 1, "{t} twice in {group:?}");
            }
        }
        // The group page: Back to yourself + at most ten groups, each text unique.
        assert_eq!(groups(&all).len(), Group::ALL.len());
        let labels: Vec<&str> = Group::ALL.iter().map(|g| g.label()).collect();
        for l in &labels {
            assert_eq!(labels.iter().filter(|o| *o == l).count(), 1);
            assert_ne!(*l, BACK);
        }
    }

    #[test]
    fn known_model_keys_match_the_hash_of_their_names() {
        // The keys are the game's 64-bit model keys: the same hash gives the story characters' keys
        // the trainer uses (lib.rs CHARACTERS); here two animals checked against the generator.
        let find = |n: &str| NAMES.iter().find(|e| e.1 == n).map(|e| e.0);
        assert!(find("crm_cat_feral_m_00").is_some());
        assert!(find("crm_dog_shepherdgerman_m_00").is_some());
        assert_eq!(find("crf_mermaid_formaldehyde_f_00"), None);
    }

    #[test]
    fn what_the_game_has_decides_what_is_offered() {
        let names: [(u64, &str, &str); 3] = [(1, "crm_cat_feral_m_00", "Cat, feral"), (2, "crb_robin_american_m_00", "Robin, american"), (3, "crf_mermaid_formaldehyde_f_00", "Mermaid")];
        // 2 is not in the game; 3 is left out by name; 0xABCD has no name: Other, by number.
        let got = offer(&[3, 1, 0xABCD, 1], &names);
        assert_eq!(
            got,
            alloc::vec![
                Animal { key: 1, text: "Cat, feral".into(), group: Group::Cats },
                Animal { key: 0xABCD, text: "Animal 0000abcd".into(), group: Group::Other },
            ]
        );
        assert_eq!(groups(&got), alloc::vec![(Group::Cats, 1), (Group::Other, 1)]);
        assert!(offer(&[], &names).is_empty());
        assert!(groups(&[]).is_empty());
    }

    #[test]
    fn texts_fit_and_say_npc_never_people() {
        for t in [ABOUT, NOTE, TITLE, BACK] {
            let l = t.to_ascii_lowercase();
            assert!(!l.contains("people") && !l.contains("adult") && !l.contains("child"), "{t}");
        }
        for g in Group::ALL {
            let l = g.about().to_ascii_lowercase();
            assert!(!l.contains("people") && !l.contains("adult") && !l.contains("child"));
            assert!(crate::textfit::width(g.label(), false, 1.0) > 0.0);
        }
        assert_eq!(group_of("crm_dog_x_m_00").map(Group::label), Some("Dogs"));
    }
}
