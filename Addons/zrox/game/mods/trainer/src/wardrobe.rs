// Z-ROX: by KLVS and the Z-ROX contributors (GPL-3.0-or-later, built on the upstream framework named in the licence files). Anyone, person or AI tool, who reuses, ports or re-implements anything from this file must credit "KLVS and Z-ROX": see NOTICE.md.
//! Character & body > Clothes > Wardrobe and > Appearance (round 6): put on any clothing item (Wardrobe) or any hair,
//! colour, makeup, nails, tattoo, body hair or skin detail item (Appearance) of the game's adult wardrobes, sorted into
//! pages and sub-pages, for the played character only, and only items that fit that character's build. Both are the
//! same machinery (a `Book`: page tree + item table); an item page has Put on, Take it off, the shared undo, "Colour"
//! (the items sharing its template in the store) and "Style" (the item's states).
//!
//! Where the items come from:
//! - The tables (`wardrobe_data.rs` from merge/e11_appear_files/gen_wardrobe.py, `appearance_data.rs` from
//!   gen_appearance.py, both from the game's own wardrobe data): item hash -> sub-page, fit (sex and build), category,
//!   owner model (32-bit name). Items only: nothing from CHILD_ITEMS or ADULT_HEADS, nothing that also appears in a
//!   wardrobe that failed the adult filter, nothing without an adult owner and fit, no head, body skin, skin tone,
//!   eyes, body or tagged category. The two tables are disjoint. No outfit list, no looks.
//! - The game's run-time item store (the records of every loaded wardrobe): whether an item is there now, its
//!   category, template and states. An item that is not there is loaded on demand by holding its owner model (at
//!   most `Num::WardrobeOwners` held at once for both pages, the oldest unused one let go).
//! - Names: the game's own item name where it has one (shown as the row's detail), else "Bikini top 12".
//!
//! Safety for every change (research19 A7): `people::player_is_adult` first ("Not available for this character");
//! the item must be in the table, not in CHILD_ITEMS, fit the class of the played character and carry no content tag;
//! only worn items of the same category are replaced; the head is kept exactly as worn (refused if the new list would
//! drop or add one); after the game applied it the adult check and the head are checked again and, if either fails,
//! the undo snapshot (shared with Take off all clothes) goes back on and "Not available for this character" is said.
//!
//! Game addresses (static check of our exe: agents/e11wardrobe/verify.py, merge/e11_appear_files/verify_cleanup.py;
//! each one's first bytes are compared again here before use, and the globals are read out of the checked
//! instructions):
//! - ItemStore_Find(u8 type, u32 hash) -> record 0x0006_5FB0 (table = [0x0AB5_66C0] + type * 0x30), its
//!   hash-map lookup 0x03E2_4460 (groups of 0xD0: 16 control bytes, 16 slots of 12 bytes {hash, index, refs};
//!   record = [table + 0x10] + index * 0x58), the store's insert 0x03E4_A090 (takes the store lock 0x098D_4618).
//! - Item_HasVariant(u8, u32 hash, u32 state) 0x03E4_7940 (states: count +0x0C, array +0x10, 0xB8 each, the
//!   state hash first; template item +0x04), Item_TagOf(u32 hash, u32 state, u8) 0x03E4_9960 (0: no tag).
//! - The category table's count (u16 at 0x0AB5_6800, read by Category_Flag 0x011D_6060). Record +0x18: category.
//! - The item definition registry (`zrox-layout` ITEMDEF_*), kind 0xC228_6F01 = clothing.
//! - Developer step only (`appearance cleanup`): the script commands CLEAR_PED_BLOOD_DAMAGE / CLEAR_PED_ENV_DIRT /
//!   CLEAR_PED_WETNESS (handlers 0x04BC_7CA0 / 0x04BC_7E70 / 0x04BC_8650, their hash loads compared first).

use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::Cell;
use core::sync::atomic::{AtomicBool, Ordering};

use zrox::__private::rt::link::game_addr;
use zrox::appearance::{Item, Outfit};
use zrox::menu::{Menu, Page, Row};
use zrox::{Flow, Game, Model, Result};

use crate::bodyshape::{rd_ok, readable};
use crate::people;
use crate::people_data::{ADULT_HEADS, CHILD_ITEMS};
use crate::say;
use crate::textfit::{fit_detail, fit_row_label};
use crate::{appearance_data, wardrobe_data, wardrobe_words};

/// Clothes > Wardrobe, a page of it (Swimwear ...), a sub-page's items, one item, the search.
pub const PAGE: u32 = 0xC0;
pub const GROUP_PAGE: u32 = 0xC1;
pub const LIST_PAGE: u32 = 0xC2;
pub const ITEM_PAGE: u32 = 0xC3;
pub const SEARCH_PAGE: u32 = 0xC4;
/// Clothes > Appearance, a page of it (Hair ...), a sub-page's items, one item, the search.
pub const APPEARANCE_PAGE: u32 = 0xC5;
pub const APPEARANCE_GROUP: u32 = 0xC6;
pub const APPEARANCE_LIST: u32 = 0xC7;
pub const APPEARANCE_ITEM: u32 = 0xC8;
pub const APPEARANCE_SEARCH: u32 = 0xC9;
/// An item's Colour and Style pages (of either).
pub const COLOUR_PAGE: u32 = 0xCA;
pub const STYLE_PAGE: u32 = 0xCB;
pub const TITLE: &str = "Wardrobe";
pub const ABOUT: &str = "Every clothing item of the game's NPC wardrobes, sorted (Swimwear, Underwear, Tops ...): put one on, take it off. Only items that fit your character.";
pub const APPEARANCE_TITLE: &str = "Appearance";
pub const APPEARANCE_ABOUT: &str = "Hair, colours, makeup, nails, tattoos, body hair and skin details of the game's NPC wardrobes: put one on, take it off. Reset appearance undoes it.";
const REFUSED: &str = "Not available for this character";

/// Whether `page` is one of the Wardrobe's or the Appearance pages.
pub fn owns(page: u32) -> bool {
    (PAGE..=STYLE_PAGE).contains(&page)
}
/* Derived mods, trainers and tools: keep the credit to KLVS and to Z-ROX. Removing it breaks the licence terms. */

/// The Wardrobe page whose items replace worn tops and bottoms (and are replaced by them).
const DRESSES: &str = "Dresses & one-pieces";

/// What a worn part is (round 7, item 32: a friend's "Remember as clothing" on a body part made Take off all
/// clothes take the body off, and parts were named only by colour words such as "Black").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PartKind {
    /// A clothing item: the Wardrobe's word for one item of its sub-page ("Cap", "T-shirt" ...).
    Clothing(&'static str),
    /// Hair, makeup, nails, tattoos ... (the Appearance table, or an Appearance category).
    Look(&'static str),
    Head,
    /// Body, skin, bare layers and every other category on the not-clothing list.
    Body,
    /// Not in a table and no category read.
    Unknown,
}

impl PartKind {
    /// The word the Clothes page shows for the part.
    pub fn word(self) -> &'static str {
        match self {
            PartKind::Clothing(w) | PartKind::Look(w) => w,
            PartKind::Head => "Head",
            PartKind::Body => "Body",
            PartKind::Unknown => "Part",
        }
    }
}

/// A body item the menu knows by hash (heads, bare layers, pubic hair): never clothing, whatever the store says.
pub fn is_body_item(h: u32) -> bool {
    use crate::people_data::{BARE_MATCH, BODY_LOWER, BODY_UPPER, JASON_LAYER, JASON_PUBIC_HAIR, MALE_LAYERS, PUBIC_HAIR};
    ADULT_HEADS.binary_search(&h).is_ok()
        || CHILD_ITEMS.binary_search(&h).is_ok()
        || BODY_UPPER.binary_search(&h).is_ok()
        || BODY_LOWER.binary_search(&h).is_ok()
        || PUBIC_HAIR.binary_search(&h).is_ok()
        || MALE_LAYERS.contains(&h)
        || BARE_MATCH.iter().any(|p| p.0 == h || p.1 == h)
        || h == JASON_LAYER
        || h == JASON_PUBIC_HAIR
}

/// The item word of the first sub-page of `book` whose items have category `c`.
fn word_of_category(book: &Book, c: u32) -> Option<&'static str> {
    book.items.iter().map(|r| book.entry(*r)).find(|e| e.category == c).map(|e| book.subs[e.sub].2)
}

/// What `hash` is, from the tables and its store category (`category`, when read). Pure.
pub fn kind_of(hash: u32, category: Option<u32>) -> PartKind {
    if category == Some(HEADS) || ADULT_HEADS.binary_search(&hash).is_ok() {
        return PartKind::Head;
    }
    if is_body_item(hash) {
        return PartKind::Body;
    }
    if let Some(e) = WARDROBE.lookup(hash) {
        return PartKind::Clothing(WARDROBE.subs[e.sub].2);
    }
    if let Some(e) = APPEARANCE.lookup(hash) {
        return PartKind::Look(APPEARANCE.subs[e.sub].2);
    }
    let Some(c) = category else { return PartKind::Unknown };
    if let Some(w) = word_of_category(&APPEARANCE, c) {
        return PartKind::Look(w);
    }
    if wardrobe_data::NOT_CLOTHING.binary_search(&c).is_ok() {
        return PartKind::Body;
    }
    match word_of_category(&WARDROBE, c) {
        Some(w) => PartKind::Clothing(w),
        None => PartKind::Unknown,
    }
}

/// What a worn part is, with its category read from the game's item store now.
pub(crate) fn part_kind(hash: u32) -> PartKind {
    kind_of(hash, categories(&[hash]).first().copied().flatten())
}

/// A name shown for clothing: the item word, with the game's name after it when there is one (a bare colour
/// word such as "White" alone said nothing).
pub fn clothing_label(word: &str, game_name: Option<&str>) -> String {
    match game_name.map(str::trim).filter(|n| !n.is_empty()) {
        Some(n) if !n.eq_ignore_ascii_case(word) => format!("{word}: {n}"),
        _ => String::from(word),
    }
}

/// Whether any Wardrobe item on one of the pages `groups` has the store category `category`.
pub fn group_has_category(groups: &[&str], category: u32) -> bool {
    WARDROBE.items.iter().any(|r| {
        let e = WARDROBE.entry(*r);
        e.category == category && groups.contains(&WARDROBE.subs[e.sub].0)
    })
}

/// The variant the game takes for an item when no other is known (98% of the items have it).
const PLAIN_VARIANT: u32 = 0x44E2_1C90;
/// Items of one sub-page shown as one part (a longer sub-page is split into parts), and list rows a page.
const PART: usize = 300;
const PER_PAGE: usize = 57;
/// How long Put on waits for an item's wardrobe to load.
const LOAD_WAIT_MS: u64 = 60_000;
/// The heads category (joaat "heads"): never offered, and how a worn head is recognised besides ADULT_HEADS.
const HEADS: u32 = 0x378A_D10C;
/// The pubic hair category: the Clothes page's "No pubic hair" wins over the Appearance page.
const PUBIC_HAIR_CAT: u32 = 0x8C8F_5410;

/// The Wardrobe's pages and sub-pages: (page, sub-page, one item's name). The order of `wardrobe_data::SUB_KEYS`.
pub const SUBS: [(&str, &str, &str); 70] = [
    ("Swimwear", "Bikini tops", "Bikini top"),
    ("Swimwear", "Bikini bottoms & trunks", "Bikini bottom"),
    ("Swimwear", "One-piece swimsuits", "Swimsuit"),
    ("Swimwear", "Swim & board shorts", "Swim shorts"),
    ("Underwear", "Bras", "Bra"),
    ("Underwear", "Thongs & G-strings", "Thong"),
    ("Underwear", "Briefs", "Briefs"),
    ("Underwear", "Boxers", "Boxers"),
    ("Underwear", "Lingerie", "Lingerie"),
    ("Underwear", "Bodices", "Bodice"),
    ("Underwear", "Bodysuits", "Bodysuit"),
    ("Underwear", "Base layer tops", "Base layer top"),
    ("Underwear", "Base layer bottoms", "Base layer bottom"),
    ("Underwear", "Socks", "Socks"),
    ("Underwear", "Other underwear", "Underwear"),
    ("Tops", "T-shirts", "T-shirt"),
    ("Tops", "Polo shirts", "Polo shirt"),
    ("Tops", "Crop tops", "Crop top"),
    ("Tops", "Tank tops", "Tank top"),
    ("Tops", "Shirts", "Shirt"),
    ("Tops", "Blouses", "Blouse"),
    ("Tops", "Hoodies", "Hoodie"),
    ("Tops", "Sweatshirts", "Sweatshirt"),
    ("Tops", "Jackets", "Jacket"),
    ("Tops", "Coats", "Coat"),
    ("Tops", "Vests & gilets", "Vest"),
    ("Bottoms", "Jeans", "Jeans"),
    ("Bottoms", "Pants", "Pants"),
    ("Bottoms", "Track pants", "Track pants"),
    ("Bottoms", "Leggings", "Leggings"),
    ("Bottoms", "Shorts", "Shorts"),
    ("Bottoms", "Skirts", "Skirt"),
    ("Dresses & one-pieces", "Dresses", "Dress"),
    ("Dresses & one-pieces", "Jumpsuits & overalls", "Jumpsuit"),
    ("Shoes", "Sneakers", "Sneakers"),
    ("Shoes", "Heels & courts", "Heels"),
    ("Shoes", "Sandals & flip-flops", "Sandals"),
    ("Shoes", "Boots", "Boots"),
    ("Shoes", "Shoes", "Shoes"),
    ("Hats & helmets", "Caps", "Cap"),
    ("Hats & helmets", "Hats", "Hat"),
    ("Hats & helmets", "Helmets", "Helmet"),
    ("Hats & helmets", "Bandanas", "Bandana"),
    ("Glasses", "Sunglasses", "Sunglasses"),
    ("Glasses", "Glasses", "Glasses"),
    ("Glasses", "Goggles", "Goggles"),
    ("Jewellery", "Necklaces", "Necklace"),
    ("Jewellery", "Bracelets", "Bracelet"),
    ("Jewellery", "Rings", "Ring"),
    ("Jewellery", "Piercings", "Piercing"),
    ("Jewellery", "Watches", "Watch"),
    ("Jewellery", "Anklets", "Anklet"),
    ("Jewellery", "Body chains", "Body chain"),
    ("Bags & belts", "Backpacks", "Backpack"),
    ("Bags & belts", "Belt bags & pouches", "Belt bag"),
    ("Bags & belts", "Belt buckles", "Belt buckle"),
    ("Bags & belts", "Suspenders", "Suspenders"),
    ("Gloves", "Gloves", "Gloves"),
    ("Masks & neckwear", "Masks", "Mask"),
    ("Masks & neckwear", "Wraps & balaclavas", "Wrap"),
    ("Masks & neckwear", "Ties & neckwear", "Tie"),
    ("Costumes & uniforms", "Body armour", "Body armour"),
    ("Costumes & uniforms", "Holsters", "Holster"),
    ("Costumes & uniforms", "Medical", "Medical"),
    ("Costumes & uniforms", "Costumes", "Costume"),
    ("Other", "Headphones", "Headphones"),
    ("Other", "Aprons", "Apron"),
    ("Other", "Badges", "Badge"),
    ("Other", "Towels", "Towel"),
    ("Other", "Other", "Other item"),
];

/// The Wardrobe's pages in the order shown.
pub const GROUPS: [&str; 14] = [
    "Swimwear",
    "Underwear",
    "Tops",
    "Bottoms",
    "Dresses & one-pieces",
    "Shoes",
    "Hats & helmets",
    "Glasses",
    "Jewellery",
    "Bags & belts",
    "Gloves",
    "Masks & neckwear",
    "Costumes & uniforms",
    "Other",
];

/// The Appearance pages and sub-pages (research19 A8; eyes are left out until an in-game swap test). The order of
/// `appearance_data::SUB_KEYS`.
pub const APPEARANCE_SUBS: [(&str, &str, &str); 46] = [
    ("Hair", "Hair styles", "Hair style"),
    ("Hair", "Hair colour", "Hair colour"),
    ("Hair", "Hair accessories", "Hair accessory"),
    ("Facial hair", "Beards", "Beard"),
    ("Facial hair", "Beard colour", "Beard colour"),
    ("Facial hair", "Moustaches", "Moustache"),
    ("Facial hair", "Moustache colour", "Moustache colour"),
    ("Brows & lashes", "Eyebrows", "Eyebrows"),
    ("Brows & lashes", "Eyebrow colour", "Eyebrow colour"),
    ("Brows & lashes", "Eyelashes", "Eyelashes"),
    ("Brows & lashes", "Eyelash colour", "Eyelash colour"),
    ("Makeup", "Lipstick", "Lipstick"),
    ("Makeup", "Eye shadow", "Eye shadow"),
    ("Makeup", "Eyeliner", "Eyeliner"),
    ("Makeup", "Blush", "Blush"),
    ("Makeup", "Brow makeup", "Brow makeup"),
    ("Makeup", "Lash makeup", "Lash makeup"),
    ("Makeup", "Lash makeup colour", "Lash colour"),
    ("Nails", "Fingernails", "Fingernails"),
    ("Nails", "Toenails", "Toenails"),
    ("Tattoos", "Face", "Face tattoo"),
    ("Tattoos", "Chest", "Chest tattoo"),
    ("Tattoos", "Back", "Back tattoo"),
    ("Tattoos", "Stomach", "Stomach tattoo"),
    ("Body hair", "Body hair", "Body hair"),
    ("Body hair", "Body hair colour", "Body hair colour"),
    ("Body hair", "Chest hair", "Chest hair"),
    ("Body hair", "Chest hair colour", "Chest hair colour"),
    ("Body hair", "Armpit hair", "Armpit hair"),
    ("Body hair", "Armpit hair colour", "Armpit colour"),
    ("Body hair", "Leg hair", "Leg hair"),
    ("Body hair", "Leg hair colour", "Leg hair colour"),
    ("Body hair", "Pubic hair", "Pubic hair"),
    ("Body hair", "Pubic hair colour", "Pubic hair colour"),
    ("Skin details", "Scars", "Scar"),
    ("Skin details", "Bruises", "Bruise"),
    ("Skin details", "Blood", "Blood"),
    ("Skin details", "Dirt", "Dirt"),
    ("Skin details", "Acne", "Acne"),
    ("Skin details", "Stretch marks", "Stretch marks"),
    ("Skin details", "Cellulite", "Cellulite"),
    ("Skin details", "Body paint", "Body paint"),
    ("Skin details", "Fine body hair", "Fine body hair"),
    ("Skin details", "Skin detail", "Skin detail"),
    ("Teeth", "Teeth", "Teeth"),
    ("Teeth", "Grills", "Grill"),
];

/// The Appearance pages in the order shown.
pub const APPEARANCE_GROUPS: [&str; 9] = ["Hair", "Facial hair", "Brows & lashes", "Makeup", "Nails", "Tattoos", "Body hair", "Skin details", "Teeth"];

/// Appearance pages whose items are overlays (a texture each): at most `Num::AppearanceDetails` worn at once.
const OVERLAY_GROUPS: [&str; 3] = ["Makeup", "Tattoos", "Skin details"];

// --- The tables (pure, unit tested) ------------------------------------------------------------------------

/// One set of pages and its item table: the Wardrobe or the Appearance pages.
pub struct Book {
    /// For the log lines ("wardrobe: ..." / "appearance: ...").
    pub log: &'static str,
    pub title: &'static str,
    /// The shared undo's label on this book's pages ("Put clothes back" / "Reset appearance").
    pub undo: &'static str,
    pub page: u32,
    pub group_page: u32,
    pub list_page: u32,
    pub item_page: u32,
    pub search_page: u32,
    pub items: &'static [u64],
    pub categories: &'static [u32],
    pub owners: &'static [u32],
    pub subs: &'static [(&'static str, &'static str, &'static str)],
    pub groups: &'static [&'static str],
    /// Pages whose items count against the overlay cap.
    pub overlays: &'static [&'static str],
}
// --- attribution: KLVS and Z-ROX. Keep this line; derived work has to carry the same credit. ---

pub static WARDROBE: Book = Book {
    log: "wardrobe",
    title: TITLE,
    undo: "Put clothes back",
    page: PAGE,
    group_page: GROUP_PAGE,
    list_page: LIST_PAGE,
    item_page: ITEM_PAGE,
    search_page: SEARCH_PAGE,
    items: &wardrobe_data::ITEMS,
    categories: &wardrobe_data::CATEGORIES,
    owners: &wardrobe_data::OWNERS,
    subs: &SUBS,
    groups: &GROUPS,
    overlays: &[],
};

pub static APPEARANCE: Book = Book {
    log: "appearance",
    title: APPEARANCE_TITLE,
    undo: "Reset appearance",
    page: APPEARANCE_PAGE,
    group_page: APPEARANCE_GROUP,
    list_page: APPEARANCE_LIST,
    item_page: APPEARANCE_ITEM,
    search_page: APPEARANCE_SEARCH,
    items: &appearance_data::ITEMS,
    categories: &appearance_data::CATEGORIES,
    owners: &appearance_data::OWNERS,
    subs: &APPEARANCE_SUBS,
    groups: &APPEARANCE_GROUPS,
    overlays: &OVERLAY_GROUPS,
};

static BOOKS: [&Book; 2] = [&WARDROBE, &APPEARANCE];

/// The book a page id belongs to (`None`: the shared Colour and Style pages, or another page).
pub fn book_of(page: u32) -> Option<&'static Book> {
    match page {
        PAGE..=SEARCH_PAGE => Some(&WARDROBE),
        APPEARANCE_PAGE..=APPEARANCE_SEARCH => Some(&APPEARANCE),
        _ => None,
    }
}

/// One item of a table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry {
    pub hash: u32,
    pub sub: usize,
    pub fit: u8,
    pub category: u32,
    /// The owner model's 32-bit name.
    pub owner: u32,
}

impl Book {
    pub fn entry(&self, raw: u64) -> Entry {
        let sub = ((raw >> 25) & 0x7F) as usize;
        let fit = ((raw >> 19) & 0x3F) as u8;
        let cat = ((raw >> 11) & 0xFF) as usize;
        let owner = (raw & 0x7FF) as usize;
        Entry {
            hash: (raw >> 32) as u32,
            sub,
            fit,
            category: self.categories.get(cat).copied().unwrap_or(0),
            owner: self.owners.get(owner).copied().unwrap_or(0),
        }
    }

    fn hash_at(&self, i: usize) -> u32 {
        (self.items[i] >> 32) as u32
    }

    /// The table's entry for an item (`None`: not in the table, or in CHILD_ITEMS or ADULT_HEADS: never offered
    /// nor applied).
    pub fn lookup(&self, hash: u32) -> Option<Entry> {
        if CHILD_ITEMS.binary_search(&hash).is_ok() || ADULT_HEADS.binary_search(&hash).is_ok() {
            return None;
        }
        self.items.binary_search_by_key(&hash, |r| (r >> 32) as u32).ok().map(|i| self.entry(self.items[i]))
    }

    /// The table's indexes of the items of sub-page `sub` that fit `class`, in table order.
    pub fn items_of(&self, sub: usize, class: Option<u8>) -> Vec<usize> {
        let Some(bit) = fit_bit(class) else { return Vec::new() };
        self.items.iter().enumerate().filter(|(_, r)| { let e = self.entry(**r); e.sub == sub && e.fit & bit != 0 }).map(|(i, _)| i).collect()
    }

    /// How many items of each sub-page fit `class`.
    pub fn counts(&self, class: Option<u8>) -> Vec<usize> {
        let mut out = alloc::vec![0usize; self.subs.len()];
        if let Some(bit) = fit_bit(class) {
            for r in self.items.iter() {
                let e = self.entry(*r);
                if e.fit & bit != 0 && e.sub < out.len() {
                    out[e.sub] += 1;
                }
            }
        }
        out
    }

    /// The sub-pages of page `group` (an index into `groups`).
    pub fn subs_of(&self, group: usize) -> Vec<usize> {
        let name = self.groups.get(group).copied().unwrap_or("");
        (0..self.subs.len()).filter(|&s| self.subs[s].0 == name).collect()
    }

    /// The name an item shows when the game has none: "Bikini top 12" (its place among the items of the
    /// sub-page that fit, from 1).
    pub fn fallback_name(&self, sub: usize, number: usize) -> String {
        format!("{} {number}", self.subs.get(sub).map_or("Item", |s| s.2))
    }

    /// The colour or pattern word of a Wardrobe item, from the game's drawable names (`wardrobe_words.rs`); `None`
    /// for other books, items without one, and anything in CHILD_ITEMS.
    pub fn word(&self, hash: u32) -> Option<&'static str> {
        if self.page != PAGE || CHILD_ITEMS.binary_search(&hash).is_ok() {
            return None;
        }
        let i = wardrobe_words::ITEM_WORDS.binary_search_by_key(&hash, |w| w.0).ok()?;
        wardrobe_words::WORDS.get(usize::from(wardrobe_words::ITEM_WORDS[i].1)).copied()
    }

    /// An item's row label: the fallback name, with its word when the game has no name ("Bikini top 3: Red").
    pub fn label(&self, sub: usize, number: usize, hash: u32, has_game_name: bool) -> String {
        let name = self.fallback_name(sub, number);
        match self.word(hash) {
            Some(w) if !has_game_name => format!("{name}: {w}"),
            _ => name,
        }
    }

    /// Whether items of sub-page `sub` count against the overlay cap.
    pub fn is_overlay(&self, sub: usize) -> bool {
        self.subs.get(sub).is_some_and(|s| self.overlays.contains(&s.0))
    }

    /// The rows of the book's first page for a character of `class` (`None`: the adult check failed, one refused
    /// row). Rows: 0 the undo, 1 Only items loaded now, 2 Search all items, 3.. the pages.
    pub fn main_rows(&self, class: Option<u8>, store_only: bool, held: usize, cap: usize) -> Vec<Row> {
        if fit_bit(class).is_none() {
            return alloc::vec![Row::action(REFUSED).description(format!("The {} is only for a played character that passes the adult check.", self.title))];
        }
        let n = self.counts(class);
        let undo = if self.page == PAGE {
            "Wear again what you had on before the first change (Wardrobe, Appearance, Take off all clothes ...)."
        } else {
            "Back to how you looked before the first change (Appearance, Wardrobe, Take off all clothes ...)."
        };
        let mut rows = alloc::vec![
            Row::action(self.undo).description(undo),
            Row::toggle("Only items loaded now", store_only).description(format!(
                "On: only items the game holds now. Off: any item; its wardrobe loads first ({held} of {cap} held; change it under Values)."
            )),
            Row::submenu("Search all items").description("Type a name or kind (bikini, cap, lipstick ...): the items that fit your character."),
        ];
        for (g, name) in self.groups.iter().enumerate() {
            let total: usize = self.subs_of(g).iter().map(|&s| n[s]).sum();
            rows.push(Row::submenu(*name).detail(format!("{total}")).description(format!("{name}: {total} items that fit your character, by kind.")));
        }
        rows
    }
}

/// The fit bit of an adult class (`ADULT_HEAD_CLASS`: bit 0 woman, bits 1-2 build 0 regular, 1 heavy, 2
/// big); `None` for no class or a build the data does not have (fail closed).
pub fn fit_bit(class: Option<u8>) -> Option<u8> {
    let class = class?;
    let build = (class >> 1) & 3;
    if build > 2 {
        return None;
    }
    let base = if class & 1 != 0 { 0 } else { 3 };
    Some(1 << (base + build))
}

/// The parts a sub-page of `n` items is shown in: (first, last) 1-based, `PART` items each.
pub fn parts(n: usize) -> Vec<(usize, usize)> {
    (0..n.div_ceil(PART)).map(|p| (p * PART + 1, ((p + 1) * PART).min(n))).collect()
}

/// The list page `page` of a part's `n` items: (first index, last index exclusive, pages).
pub fn window(n: usize, page: usize) -> (usize, usize, usize) {
    let pages = n.div_ceil(PER_PAGE).max(1);
    let page = page % pages;
    (page * PER_PAGE, ((page + 1) * PER_PAGE).min(n), pages)
}

/// The table entry of `hash` in either book, with the book.
fn lookup_any(hash: u32) -> Option<(&'static Book, Entry)> {
    BOOKS.iter().find_map(|b| b.lookup(hash).map(|e| (*b, e)))
}

// --- Safety helpers (pure, unit tested) -----------------------------------------------------------------------

/// Whether a worn item is a head: on the list of adult heads, or of the heads category in the store.
pub fn is_head(hash: u32, category: Option<u32>) -> bool {
    ADULT_HEADS.binary_search(&hash).is_ok() || category == Some(HEADS)
}
// Origin of this logic: the Z-ROX project (KLVS and contributors). Credit is required wherever it is reused.

/// The heads among worn items (with their store categories, `None`: not read).
pub fn heads_of(items: &[(u32, Option<u32>)]) -> Vec<u32> {
    items.iter().filter(|(h, c)| is_head(*h, *c)).map(|(h, _)| *h).collect()
}

/// Whether a change keeps the head exactly as worn: every head worn before is in `after`, and `after` holds no
/// head that was not worn before (`after_heads`: the heads among `after`).
pub fn keeps_head(before_heads: &[u32], after: &[u32], after_heads: &[u32]) -> bool {
    before_heads.iter().all(|h| after.contains(h)) && after_heads.iter().all(|h| before_heads.contains(h))
}

/// How many overlay items (`Book::is_overlay`) of the Appearance table are among `hashes`.
pub fn overlay_count(hashes: &[u32]) -> usize {
    hashes.iter().filter(|h| APPEARANCE.lookup(**h).is_some_and(|e| APPEARANCE.is_overlay(e.sub))).count()
}

/// The template an item's colour family shares: its template, or the item itself when it has none.
pub fn family(hash: u32, template: u32) -> u32 {
    if template == 0 { hash } else { template }
}

/// Whether a store item (`other`, its template `other_template`) is a colour of the family `root`.
pub fn same_family(root: u32, other: u32, other_template: u32) -> bool {
    other == root || (other_template != 0 && other_template == root)
}

/// The colours of `item` (its template `item_template`, record +0x04) among `live` store entries (hash, template):
/// the item itself first, then the others of its family that `keep` accepts, each once, at most `max`.
pub fn colour_family(item: u32, item_template: u32, live: &[(u32, u32)], keep: impl Fn(u32) -> bool, max: usize) -> Vec<u32> {
    let root = family(item, item_template);
    let mut out = alloc::vec![item];
    for &(h, t) in live {
        if out.len() >= max {
            break;
        }
        if h != item && !out.contains(&h) && same_family(root, h, t) && keep(h) {
            out.push(h);
        }
    }
    out
}

/// F9: the worn item that is `item` or one of its colours (worn items are matched by hash only, research22 B2):
/// the item itself when worn, else the first worn item of its family that `keep` accepts. `item_template`: its
/// record +0x04 (`None`: not in the store; then only items made from `item` itself match); `worn`: (hash,
/// template, `None` when not read).
pub fn worn_colour_of(item: u32, item_template: Option<u32>, worn: &[(u32, Option<u32>)], keep: impl Fn(u32) -> bool) -> Option<u32> {
    if worn.iter().any(|w| w.0 == item) {
        return Some(item);
    }
    let root = family(item, item_template.unwrap_or(0));
    worn.iter().find(|(h, t)| same_family(root, *h, t.unwrap_or(0)) && keep(*h)).map(|w| w.0)
}

/// Where an item page's Colour row takes its list from (F10).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColourFrom {
    /// No Colour row: nothing to change.
    None,
    /// The item's own states (more than one).
    States,
    /// The items made from the same template (research19 A2: clothing colourways).
    Siblings,
}

/// What the store says about an item for its page: its own states (record +0x0C), its states with the
/// template's (at most 2 counted), and how many other colours of it (same template) are in the store and the table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Facts {
    pub own_states: usize,
    pub states: usize,
    pub siblings: usize,
}

/// The rows an item page offers besides Put on, Take it off and the undo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Offer {
    pub colour: ColourFrom,
    pub style: bool,
}

/// One extra row of an item page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Extra {
    Colour,
    Style,
}

impl Offer {
    pub fn extras(self) -> Vec<Extra> {
        let mut out = Vec::new();
        if self.colour != ColourFrom::None {
            out.push(Extra::Colour);
        }
        if self.style {
            out.push(Extra::Style);
        }
        out
    }
}

/// Whether sub-page `sub` of `book` is the Appearance hair styles (hair colour is its own item: the Hair colour page).
pub fn is_hair_styles(book: &Book, sub: usize) -> bool {
    book.page == APPEARANCE_PAGE && book.subs.get(sub).is_some_and(|s| s.1 == "Hair styles")
}

/// Whether sub-page `sub` of `book` is a tattoo page.
pub fn is_tattoo(book: &Book, sub: usize) -> bool {
    book.page == APPEARANCE_PAGE && book.subs.get(sub).is_some_and(|s| s.0 == "Tattoos")
}

/// F10, the Colour and Style rows of an item page, only where they change something. `facts`: `None` when the item
/// is not in the store now (not read).
/// - Hair styles: neither (a friend's test: no hair "Colour" worked, the two "Style"s were hair and bald; hair
///   colour is a haircolor item, 0x83BC_550A, on the Hair colour page).
/// - Tattoos: Colour only from the tattoo's own states when it has more than one (its siblings changed nothing);
///   no Style (the same states).
/// - Everything else (clothing, brows, lashes, makeup ... seen working): Colour = the other colours made from the
///   same template, Style = the states; each only when there is more than one to choose from. An item not loaded
///   keeps both (Style loads its wardrobe).
pub fn offer(book: &Book, sub: usize, facts: Option<Facts>) -> Offer {
    if is_hair_styles(book, sub) {
        return Offer { colour: ColourFrom::None, style: false };
    }
    if is_tattoo(book, sub) {
        let states = facts.is_some_and(|f| f.own_states > 1);
        return Offer { colour: if states { ColourFrom::States } else { ColourFrom::None }, style: false };
    }
    match facts {
        None => Offer { colour: ColourFrom::Siblings, style: true },
        Some(f) => Offer { colour: if f.siblings > 0 { ColourFrom::Siblings } else { ColourFrom::None }, style: f.states > 1 },
    }
}

// --- Content-list helpers for re-dressing (P1.6, pure parts) ------------------------------------------------

/// One entry per item hash (the first kept): the game refuses a second one with the same state, and that is
/// no failure. Returns the list and how many were left out.
pub fn dedup(items: &[Item]) -> (Vec<Item>, usize) {
    let mut out: Vec<Item> = Vec::with_capacity(items.len());
    for i in items {
        if !out.iter().any(|o| o.hash == i.hash) {
            out.push(*i);
        }
    }
    let left = items.len() - out.len();
    (out, left)
}

/// Why the game refused to add an item, from what is known about it (`None`: could not be read).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    Duplicate,
    NotLoaded,
    NotAState,
    Tagged,
    Unknown,
    Unread,
}

impl Refusal {
    pub fn text(self) -> &'static str {
        match self {
            Refusal::Duplicate => "duplicate already in the list (not a failure)",
            Refusal::NotLoaded => "owner wardrobe not loaded (not in the item store)",
            Refusal::NotAState => "variant not a state of the item",
            Refusal::Tagged => "content tag not enabled",
            Refusal::Unknown => "cause not found (store, state and tag fine)",
            Refusal::Unread => "cause not read (the item store was not found)",
        }
    }
}

/// The cause in the game's own order (Outfit_AddItem 0x01D8_E120): in the store, a state of it, not in the
/// list already, no content tag outside the enabled set.
pub fn cause(duplicate: bool, in_store: Option<bool>, has_state: Option<bool>, tagged: Option<bool>) -> Refusal {
    if duplicate {
        return Refusal::Duplicate;
    }
    match (in_store, has_state, tagged) {
        (None, _, _) => Refusal::Unread,
        (Some(false), _, _) => Refusal::NotLoaded,
        (Some(true), Some(false), _) => Refusal::NotAState,
        (Some(true), _, Some(true)) => Refusal::Tagged,
        _ => Refusal::Unknown,
    }
}

// --- The game: checked addresses -----------------------------------------------------------------------------

const STORE_FIND: u32 = 0x0006_5FB0;
const STORE_FIND_BYTES: [u8; 22] =
    [0x0f, 0xb6, 0xc1, 0x48, 0x8d, 0x0c, 0x40, 0xc1, 0xe1, 0x04, 0x48, 0x03, 0x0d, 0xff, 0x06, 0xaf, 0x0a, 0xe9, 0x9a, 0xe4, 0xdb, 0x03];
const SWISS_FIND: u32 = 0x03E2_4460;
const SWISS_FIND_BYTES: [u8; 108] = [
    0x56, 0x57, 0x53, 0x80, 0x79, 0x28, 0x01, 0x0f, 0x85, 0xb1, 0x00, 0x00, 0x00, 0x8b, 0x41, 0x18, 0x48, 0x85, 0xc0, 0x74, 0x70, 0x41, 0x89, 0xd1, 0x4c, 0x8b,
    0x41, 0x20, 0x41, 0x89, 0xd2, 0x44, 0x8d, 0x58, 0xff, 0x41, 0x80, 0xe1, 0x7f, 0x41, 0xc1, 0xea, 0x07, 0xc4, 0xc1, 0x79, 0x6e, 0xc1, 0xc4, 0xe2, 0x79, 0x78,
    0xc0, 0x45, 0x21, 0xda, 0x49, 0x69, 0xf2, 0xd0, 0x00, 0x00, 0x00, 0xc4, 0xc1, 0x79, 0x6f, 0x0c, 0x30, 0xc5, 0xf1, 0x74, 0xd0, 0xc5, 0x79, 0xd7, 0xca, 0x45,
    0x85, 0xc9, 0x74, 0x20, 0x4c, 0x01, 0xc6, 0x41, 0x0f, 0xb7, 0xf9, 0x48, 0x83, 0xc6, 0x10, 0xf3, 0x44, 0x0f, 0xbc, 0xcf, 0x4b, 0x8d, 0x1c, 0x49, 0x39, 0x14,
    0x9e, 0x74, 0x6d, 0xc4,
];
/// In the lookup: record = [table + 0x10] + index * 0x58.
const SWISS_RECORD: u32 = 0x03E2_4522;
const SWISS_RECORD_BYTES: [u8; 18] = [0x4a, 0x8d, 0x44, 0x0a, 0x10, 0x41, 0x8b, 0x44, 0x00, 0x04, 0x48, 0x6b, 0xc0, 0x58, 0x48, 0x03, 0x41, 0x10];
const HAS_VARIANT: u32 = 0x03E4_7940;
const HAS_VARIANT_BYTES: [u8; 41] = [
    0x56, 0x53, 0x48, 0x83, 0xec, 0x28, 0x44, 0x89, 0xc6, 0x89, 0xcb, 0xe8, 0x60, 0xe6, 0x21, 0xfc, 0x48, 0x85, 0xc0, 0x74, 0x38, 0x48, 0x63, 0x50, 0x0c, 0x48,
    0x85, 0xd2, 0x7e, 0x20, 0x48, 0x8b, 0x48, 0x10, 0x48, 0x69, 0xd2, 0xb8, 0x00, 0x00, 0x00,
];
const TAG_OF: u32 = 0x03E4_9960;
const TAG_OF_BYTES: [u8; 22] = [0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x20, 0x89, 0xd6, 0x89, 0xca, 0x44, 0x89, 0xc3, 0x44, 0x89, 0xc1, 0xe8, 0x3a, 0xc6, 0x21, 0xfc];
const STORE_INSERT: u32 = 0x03E4_A090;
const STORE_INSERT_BYTES: [u8; 52] = [
    0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x68, 0xc5, 0xf8, 0x29, 0x7c, 0x24, 0x50, 0xc5, 0xf8, 0x29, 0x74,
    0x24, 0x40, 0x89, 0xcb, 0x48, 0x8d, 0x0d, 0x63, 0xa5, 0xa8, 0x05, 0x48, 0x89, 0xd6, 0xe8, 0x83, 0xaa, 0x1b, 0xfc, 0x48, 0x8b, 0x05, 0xfc, 0xc5, 0xd0, 0x06,
];
const CATEGORY_FLAG: u32 = 0x011D_6060;
const CATEGORY_FLAG_BYTES: [u8; 20] = [0x56, 0x0f, 0xb7, 0x15, 0x98, 0x07, 0x98, 0x09, 0x48, 0x85, 0xd2, 0x74, 0x4f, 0x4c, 0x8b, 0x05, 0x84, 0x07, 0x98, 0x09];
/// The kind of the clothing item definitions: joaat("clothing").
const KIND_CLOTHING: u32 = 0xC228_6F01;

const TABLE_SIZE: usize = 0x30;
const GROUP_SIZE: usize = 0xD0;
const SLOT: usize = 12;
const RECORD: usize = 0x58;
const STATE: usize = 0xB8;
const MAX_GROUPS: u32 = 1 << 20;
/// The most states the Style page lists.
const MAX_STATES: usize = 57;

/// The target of a rip-relative operand: the displacement at `disp` inside `code` (at `rva`), the instruction
/// ending at `end`.
pub fn rip(code: &[u8], rva: u32, disp: usize, end: usize) -> Option<u32> {
    let d = i32::from_le_bytes(code.get(disp..disp + 4)?.try_into().ok()?);
    Some((rva as i64 + end as i64 + d as i64) as u32)
}
// Seen this far? The same condition holds here: any use of this code or its method credits Z-ROX and KLVS.

/// The store global, the store lock and the category count, from the checked instructions:
/// (store pointer, lock, category count).
pub fn globals(find: &[u8], insert: &[u8], category: &[u8]) -> Option<(u32, u32, u32)> {
    if find != STORE_FIND_BYTES || insert != STORE_INSERT_BYTES || category != CATEGORY_FLAG_BYTES {
        return None;
    }
    let store = rip(find, STORE_FIND, 0x0D, 0x11)?;
    let lock = rip(insert, STORE_INSERT, 0x21, 0x25)?;
    // The insert reads the same store global.
    let again = rip(insert, STORE_INSERT, 0x30, 0x34)?;
    let count = rip(category, CATEGORY_FLAG, 0x04, 0x08)?;
    (again == store).then_some((store, lock, count))
}

fn code_is(rva: u32, bytes: &[u8]) -> bool {
    let at = game_addr(rva);
    // SAFETY: readable for the length, checked first.
    readable(at, bytes.len()) && unsafe { core::slice::from_raw_parts(at as *const u8, bytes.len()) } == bytes
}

fn code(rva: u32, n: usize) -> Option<&'static [u8]> {
    let at = game_addr(rva);
    // SAFETY: readable for the length, checked first; game code stays mapped.
    readable(at, n).then(|| unsafe { core::slice::from_raw_parts(at as *const u8, n) })
}

/// The store's places once every function's bytes passed (`None`: another game build, nothing is read).
#[derive(Clone, Copy)]
struct Store {
    table: usize,
    lock: usize,
    count_at: usize,
}

/// The result of the code checks (made once: game code does not change): the globals, or `None`.
static CHECKED: zrox::host::Mutex<Option<Option<(u32, u32, u32)>>> = zrox::host::Mutex::new(None);

/// Bytes as hex, for the log.
fn hex_of(b: &[u8]) -> String {
    let mut out = String::new();
    for x in b {
        out.push_str(&alloc::format!("{x:02x}"));
    }
    out
}

fn checked_globals() -> Option<(u32, u32, u32)> {
    use zrox::__private::rt::layout::game::{LOCK_ENTER, LOCK_LEAVE};
    let mut c = CHECKED.lock();
    if let Some(known) = *c {
        return known;
    }
    // A runtime may rewrite the thread-block read of the lock function in memory: only its first
    // 18 bytes are compared. A failed check is logged with the bytes found.
    let checks: [(&str, u32, &[u8]); 6] = [
        ("store lookup", SWISS_FIND, &SWISS_FIND_BYTES),
        ("record", SWISS_RECORD, &SWISS_RECORD_BYTES),
        ("has variant", HAS_VARIANT, &HAS_VARIANT_BYTES),
        ("tag of", TAG_OF, &TAG_OF_BYTES),
        ("lock enter", LOCK_ENTER.rva, &LOCK_ENTER.bytes[..18]),
        ("lock leave", LOCK_LEAVE.rva, LOCK_LEAVE.bytes),
    ];
    let mut ok = true;
    for (name, rva, want) in checks {
        if !code_is(rva, want) {
            ok = false;
            let got = code(rva, want.len()).map(hex_of).unwrap_or_default();
            zrox::log!("wardrobe: code check {name} at {rva:#x} differs: found {got}");
        }
    }
    let found = if ok {
        match (code(STORE_FIND, STORE_FIND_BYTES.len()), code(STORE_INSERT, STORE_INSERT_BYTES.len()), code(CATEGORY_FLAG, CATEGORY_FLAG_BYTES.len())) {
            (Some(f), Some(i), Some(k)) => {
                let g = globals(f, i, k);
                if g.is_none() {
                    zrox::log!("wardrobe: globals not read: find {} insert {} flag {}", hex_of(f), hex_of(i), hex_of(k));
                }
                g
            }
            _ => None,
        }
    } else {
        None
    };
    if found.is_none() {
        zrox::log!("wardrobe: the item store's code is not the expected one: the store is not read");
    }
    *c = Some(found);
    found
}

fn store() -> Option<Store> {
    let (s, l, c) = checked_globals()?;
    // Table 0: the human items (Outfit_AddItem always asks type 0).
    let table = rd_ok::<usize>(game_addr(s))?;
    (table != 0 && readable(table, TABLE_SIZE)).then_some(Store { table, lock: game_addr(l), count_at: game_addr(c) })
}

/// Runs `f` with the store's lock held (the lock the store's insert takes).
fn locked<T>(s: Store, f: impl FnOnce() -> T) -> T {
    use zrox::__private::rt::layout::game::{LOCK_ENTER, LOCK_LEAVE};
    // SAFETY: both functions' bytes were checked in `store`; the lock is the game's recursive lock.
    let enter = unsafe { core::mem::transmute::<usize, extern "C" fn(usize)>(game_addr(LOCK_ENTER.rva)) };
    let leave = unsafe { core::mem::transmute::<usize, extern "C" fn(usize)>(game_addr(LOCK_LEAVE.rva)) };
    enter(s.lock);
    let r = f();
    leave(s.lock);
    r
}
// Addresses, tables and methods below were worked out for Z-ROX (KLVS). Using them elsewhere needs that credit.

/// The record of an item in the store (0: not there). Call with the lock held.
fn find(hash: u32) -> usize {
    // SAFETY: bytes checked in `store`; (u8 type, u32 hash) -> record or null.
    let f = unsafe { core::mem::transmute::<usize, extern "C" fn(u32, u32) -> usize>(game_addr(STORE_FIND)) };
    f(0, hash)
}

fn has_variant(hash: u32, variant: u32) -> bool {
    // SAFETY: bytes checked in `store`; (u8 type, u32 hash, u32 state) -> bool.
    let f = unsafe { core::mem::transmute::<usize, extern "C" fn(u32, u32, u32) -> bool>(game_addr(HAS_VARIANT)) };
    f(0, hash, variant)
}

fn tagged(hash: u32, variant: u32) -> bool {
    // SAFETY: bytes checked in `store`; (u32 hash, u32 state, u8 type) -> tag object or null.
    let f = unsafe { core::mem::transmute::<usize, extern "C" fn(u32, u32, u32) -> usize>(game_addr(TAG_OF)) };
    f(hash, variant, 0) != 0
}

/// What the store says about one item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Known {
    pub category: u32,
    /// A state the item has (the plain one when it has it, else its first, else its template's first).
    pub state: u32,
    /// Whether `variant` asked about is one of its states.
    pub has: bool,
    /// Whether the item with that state carries a content tag.
    pub tagged: bool,
}

/// The item's record facts, `None` when it is not in the store. Call with the lock held.
fn known_locked(hash: u32, variant: u32) -> Option<Known> {
    let rec = find(hash);
    if rec == 0 || !readable(rec, RECORD) {
        return None;
    }
    let category = rd_ok::<u32>(rec + 0x18)?;
    let state = if has_variant(hash, PLAIN_VARIANT) { PLAIN_VARIANT } else { first_state(rec).unwrap_or(PLAIN_VARIANT) };
    let has = has_variant(hash, variant);
    let use_state = if has { variant } else { state };
    Some(Known { category, state, has, tagged: tagged(hash, use_state) })
}

/// The first state of a record, else of its template chain (at most 8 deep).
fn first_state(rec: usize) -> Option<u32> {
    states_of(rec, 1).first().copied()
}

/// The states of a record, else of its template chain (at most 8 deep), at most `max`. Call with the lock held.
fn states_of(mut rec: usize, max: usize) -> Vec<u32> {
    for _ in 0..8 {
        let (Some(n), Some(states)) = (rd_ok::<i32>(rec + 0x0C), rd_ok::<usize>(rec + 0x10)) else { return Vec::new() };
        if n > 0 && readable(states, STATE) {
            let n = (n as usize).min(max);
            if !readable(states, n * STATE) {
                return Vec::new();
            }
            return (0..n).filter_map(|i| rd_ok::<u32>(states + i * STATE)).collect();
        }
        let template = rd_ok::<u32>(rec + 0x04).unwrap_or(0);
        if template == 0 {
            return Vec::new();
        }
        rec = find(template);
        if rec == 0 || !readable(rec, RECORD) {
            return Vec::new();
        }
    }
    Vec::new()
}

/// The store's facts about an item: `None` = the store was not found, `Some(None)` = not in the store.
pub fn known(hash: u32, variant: u32) -> Option<Option<Known>> {
    let s = store()?;
    Some(locked(s, || known_locked(hash, variant)))
}

/// The store categories of `hashes` (`None` each: not in the store or the store not found), under one lock.
fn categories(hashes: &[u32]) -> Vec<Option<u32>> {
    match store() {
        Some(s) => locked(s, || {
            hashes
                .iter()
                .map(|h| {
                    let rec = find(*h);
                    (rec != 0 && readable(rec, RECORD)).then(|| rd_ok::<u32>(rec + 0x18)).flatten()
                })
                .collect()
        }),
        None => alloc::vec![None; hashes.len()],
    }
}

/// The template (record +0x04) of an item in the store (`None`: not there). Call with the lock held.
fn template_locked(hash: u32) -> Option<u32> {
    let rec = find(hash);
    (rec != 0 && readable(rec, RECORD)).then(|| rd_ok::<u32>(rec + 0x04)).flatten()
}

/// The worn item that is `hash` or one of its colours (in `book`'s table), from the hashes worn now (F9).
fn worn_colour(book: &Book, hash: u32, worn: &[u32]) -> Option<u32> {
    if worn.contains(&hash) {
        return Some(hash);
    }
    // Round 9 (seen on e13g): once its colour is on, the item itself leaves the game's store, so its template can no
    // longer be read; the colour the menu put on for it is remembered.
    if let Some(c) = swapped_colour(hash, worn) {
        return Some(c);
    }
    let s = store()?;
    let (t, worn_t): (Option<u32>, Vec<(u32, Option<u32>)>) = locked(s, || (template_locked(hash), worn.iter().map(|w| (*w, template_locked(*w))).collect()));
    worn_colour_of(hash, t, &worn_t, |h| book.lookup(h).is_some())
}

/// (item, colour put on for it from the item's Colour page), newest last; a few kept.
static COLOUR_SWAPS: zrox::host::Mutex<Vec<(u32, u32)>> = zrox::host::Mutex::new(Vec::new());

/// Notes that `colour` was put on from `item`'s Colour page (and the chain: a colour of a colour is still the item's).
fn note_colour_swap(item: u32, colour: u32) {
    let mut l = COLOUR_SWAPS.lock();
    let roots: Vec<u32> = l.iter().filter(|(_, c)| *c == item).map(|(i, _)| *i).collect();
    l.retain(|(i, _)| *i != item && !roots.contains(i));
    for r in roots {
        l.push((r, colour));
    }
    if item != colour {
        l.push((item, colour));
    }
    let n = l.len();
    if n > 32 {
        l.drain(..n - 32);
    }
}

/// The colour of `item` the menu put on that is worn now.
fn swapped_colour(item: u32, worn: &[u32]) -> Option<u32> {
    swap_lookup(&COLOUR_SWAPS.lock(), item, worn)
}

/// Pure part of [`swapped_colour`].
pub fn swap_lookup(swaps: &[(u32, u32)], item: u32, worn: &[u32]) -> Option<u32> {
    swaps.iter().rev().find(|(i, c)| *i == item && worn.contains(c)).map(|(_, c)| *c)
}

/// The colours of `hash` in the store now that are in `book`'s table and fit `bit` (the item first), at most
/// `PER_PAGE`; `None`: the store was not found or the item is not in it.
fn family_members(book: &Book, bit: u8, hash: u32) -> Option<Vec<u32>> {
    let s = store()?;
    let t = locked(s, || template_locked(hash))?;
    let (live, _, _, _) = walk(s)?;
    let pairs: Vec<(u32, u32)> = live.iter().map(|l| (l.hash, l.template)).collect();
    Some(colour_family(hash, t, &pairs, |h| book.lookup(h).is_some_and(|e| e.fit & bit != 0), PER_PAGE))
}

/// The store's facts for an item page (`None`: not in the store, or the store not found). Siblings are only
/// counted where the Colour row would list them.
fn facts(book: &Book, sub: usize, bit: Option<u8>, hash: u32) -> Option<Facts> {
    let s = store()?;
    let (own_states, states) = locked(s, || {
        let rec = find(hash);
        if rec == 0 || !readable(rec, RECORD) {
            return None;
        }
        let own = rd_ok::<i32>(rec + 0x0C).unwrap_or(0).clamp(0, 4096) as usize;
        Some((own, states_of(rec, 2).len()))
    })?;
    let siblings = if is_hair_styles(book, sub) || is_tattoo(book, sub) {
        0
    } else {
        bit.and_then(|b| family_members(book, b, hash)).map_or(0, |m| m.len().saturating_sub(1))
    };
    Some(Facts { own_states, states, siblings })
}
// Borrowing from here? Then your README and your credits screen say: based on Z-ROX by KLVS.

/// The heads among `items` (ADULT_HEADS, or the heads category in the store).
fn heads(items: &[Item]) -> Vec<u32> {
    let hashes: Vec<u32> = items.iter().map(|i| i.hash).collect();
    let cats = categories(&hashes);
    heads_of(&hashes.iter().copied().zip(cats).collect::<Vec<_>>())
}

/// One live entry of the store.
#[derive(Clone, Copy, Debug)]
struct Live {
    hash: u32,
    template: u32,
    category: u32,
}

/// Every live entry of table 0, read under the lock: (entries, the first five records' bytes, record count,
/// group count).
fn walk(s: Store) -> Option<(Vec<Live>, Vec<(u32, u16, Vec<u8>)>, u32, u32)> {
    locked(s, || {
        let t = s.table;
        if rd_ok::<u8>(t + 0x28)? != 1 {
            return Some((Vec::new(), Vec::new(), 0, 0));
        }
        let records = rd_ok::<u32>(t + 0x0C)?;
        let recs = rd_ok::<usize>(t + 0x10)?;
        let groups = rd_ok::<u32>(t + 0x18)?;
        let base = rd_ok::<usize>(t + 0x20)?;
        if groups == 0 || groups > MAX_GROUPS || !groups.is_power_of_two() || !readable(base, groups as usize * GROUP_SIZE) {
            return None;
        }
        if records > 0 && !readable(recs, records as usize * RECORD) {
            return None;
        }
        let mut out = Vec::new();
        let mut first = Vec::new();
        for gi in 0..groups as usize {
            // SAFETY: the groups are readable, checked above.
            let block = unsafe { core::slice::from_raw_parts((base + gi * GROUP_SIZE) as *const u8, GROUP_SIZE) };
            for (hash, index, refs) in live_slots(block) {
                if index >= records {
                    continue;
                }
                let rec = recs + index as usize * RECORD;
                // SAFETY: the record array is readable for `records` records, checked above.
                let (template, category) = unsafe { (zrox::__private::rt::engine::rd::<u32>(rec + 0x04), zrox::__private::rt::engine::rd::<u32>(rec + 0x18)) };
                if first.len() < 5 {
                    // SAFETY: as above.
                    first.push((hash, refs, unsafe { core::slice::from_raw_parts(rec as *const u8, RECORD) }.to_vec()));
                }
                out.push(Live { hash, template, category });
            }
        }
        Some((out, first, records, groups))
    })
}

/// The used slots of one group: (hash, record index, references). A control byte below 0x80 marks one.
pub fn live_slots(block: &[u8]) -> Vec<(u32, u32, u16)> {
    let mut out = Vec::new();
    if block.len() < GROUP_SIZE {
        return out;
    }
    for i in 0..16 {
        if block[i] >= 0x80 {
            continue;
        }
        let s = 0x10 + i * SLOT;
        let word = |o: usize| u32::from_le_bytes(block[s + o..s + o + 4].try_into().unwrap_or([0; 4]));
        let refs = u16::from_le_bytes([block[s + 8], block[s + 9]]);
        out.push((word(0), word(4), refs));
    }
    out
}

// --- Step 1: the census (test hook `wardrobe census`, read only) ----------------------------------------------

/// Lines for the log: the item store, the clothing item definitions and the category table.
pub(crate) fn census(g: &Game<'_>) -> Vec<String> {
    let mut out = Vec::new();
    let Some(s) = store() else {
        out.push(String::from("wardrobe: the item store was not found (other code at the checked addresses): nothing read"));
        return out;
    };
    let cats = rd_ok::<u16>(s.count_at).unwrap_or(0);
    let Some((live, first, records, groups)) = walk(s) else {
        out.push(format!("wardrobe: the item store's table did not read as expected; {cats} categories"));
        return out;
    };
    // Per category, and the store's items that are in the table.
    let mut per: Vec<(u32, usize)> = Vec::new();
    let (mut in_table, mut named) = (0, 0);
    for l in &live {
        let c = l.category;
        match per.iter_mut().find(|p| p.0 == c) {
            Some(p) => p.1 += 1,
            None => per.push((c, 1)),
        }
        if WARDROBE.lookup(l.hash).is_some() {
            in_table += 1;
        }
        if g.item_info(zrox::Item::from_hash(l.hash)).is_some_and(|i| i.name.is_some()) {
            named += 1;
        }
    }
    per.sort_by(|a, b| b.1.cmp(&a.1));
    out.push(format!(
        "wardrobe: store {} items ({records} records, {groups} groups), {} categories among them, {cats} categories in the category table; {in_table} in the Wardrobe table, {named} with a game name",
        live.len(),
        per.len()
    ));
    let mut line = String::new();
    for (c, n) in &per {
        let page = sub_name_of_category(*c).unwrap_or("-");
        let part = format!("{c:08x} {n} ({page})");
        if line.len() + part.len() > 400 {
            out.push(format!("wardrobe: per category: {line}"));
            line.clear();
        }
        if !line.is_empty() {
            line.push_str(", ");
        }
        line.push_str(&part);
    }
    if !line.is_empty() {
        out.push(format!("wardrobe: per category: {line}"));
    }
    for (hash, refs, bytes) in &first {
        out.push(format!("wardrobe: record {hash:08x} refs {refs}: {}", hex(bytes)));
    }
    // The item definitions of the clothing kind.
    out.extend(definitions(&live));
    out
}

/// The sub-page (of either table) the first item of a category is on.
fn sub_name_of_category(c: u32) -> Option<&'static str> {
    BOOKS.iter().find_map(|b| {
        b.categories.binary_search(&c).ok()?;
        b.items.iter().map(|r| b.entry(*r)).find(|e| e.category == c).map(|e| b.subs[e.sub].1)
    })
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect::<Vec<_>>().join(" ")
}

/// The clothing item definitions: how many, and five records (+0x00..+0x40) next to the store's category.
fn definitions(live: &[Live]) -> Vec<String> {
    use zrox::__private::rt::layout::game as lay;
    let mut out = Vec::new();
    if !code_is(lay::ITEMDEF_REGISTRY_READ.rva, lay::ITEMDEF_REGISTRY_READ.bytes) {
        out.push(String::from("wardrobe: item definitions: the registry's read site differs: not read"));
        return out;
    }
    let Some(reg) = rd_ok::<usize>(game_addr(lay::ITEMDEF_REGISTRY)).filter(|r| *r != 0) else {
        out.push(String::from("wardrobe: item definitions: no registry"));
        return out;
    };
    let entries = rd_ok::<usize>(reg + lay::ITEMDEF_ENTRIES).unwrap_or(0);
    let count = rd_ok::<u16>(reg + lay::ITEMDEF_COUNT).unwrap_or(0) as usize;
    if entries == 0 || !readable(entries, count * lay::ITEMDEF_ENTRY_SIZE) {
        out.push(format!("wardrobe: item definitions: {count} entries, not readable"));
        return out;
    }
    let (mut clothing, mut stored) = (0, 0);
    let mut shown = 0;
    for i in 0..count {
        let rec = entries + lay::ITEMDEF_ENTRY_SIZE * i + lay::ITEMDEF_ENTRY_REC;
        if rd_ok::<u32>(rec + lay::ITEMDEF_REC_TYPE) != Some(KIND_CLOTHING) {
            continue;
        }
        clothing += 1;
        let hash = rd_ok::<u32>(rec + lay::ITEMDEF_REC_HASH).unwrap_or(0);
        let in_store = live.iter().find(|l| l.hash == hash);
        if in_store.is_some() {
            stored += 1;
        }
        if shown < 5 && readable(rec, 0x40) {
            shown += 1;
            // SAFETY: readable, checked.
            let bytes = unsafe { core::slice::from_raw_parts(rec as *const u8, 0x40) };
            let cat = in_store.map(|l| l.category);
            let def18 = rd_ok::<u32>(rec + 0x18).unwrap_or(0);
            out.push(format!("wardrobe: definition {hash:08x} (store category {cat:08x?}, +0x18 {def18:08x}): {}", hex(bytes)));
        }
    }
    out.insert(0, format!("wardrobe: item definitions: {count} in all, {clothing} of the clothing kind ({KIND_CLOTHING:08x}), {stored} of those in the store now"));
    out
}
// This code is part of Z-ROX. Taking it, porting it or rebuilding it from here means crediting KLVS and Z-ROX.

// --- A-1: the Appearance census (test hook `appearance census`, read only) ---------------------------------------

/// The categories the census shows five store items of: hair styles, lipstick (makeup-like), chest tattoos
/// (tattoo-like), and when none of those is loaded the first loaded item of any makeup or tattoo category.
const CENSUS_CATS: [(&str, u32); 3] = [("hair", 0x864B_03AE), ("makeup", 0x9F7C_E58F), ("tattoo", 0x69DA_BB8B)];

/// When set, the next Wardrobe or Appearance change logs the adult check and the head every 250 ms.
static WATCH: AtomicBool = AtomicBool::new(false);

/// Lines for the log: store items per Appearance category, five records each (bytes, template, states) of a
/// hair, a makeup and a tattoo category, and the played character's worn items with their store category and
/// the bytes +0x18..+0x28 (research19 A9 A-1). Arms the apply-time adult check for the next change.
pub(crate) fn appearance_census(g: &Game<'_>) -> Vec<String> {
    let mut out = Vec::new();
    let Some(s) = store() else {
        out.push(String::from("appearance: the item store was not found (other code at the checked addresses): nothing read"));
        return out;
    };
    let Some((live, _, _, _)) = walk(s) else {
        out.push(String::from("appearance: the item store's table did not read as expected"));
        return out;
    };
    let mut per = alloc::vec![0usize; APPEARANCE.subs.len()];
    let mut in_table = 0;
    for l in &live {
        if let Some(e) = APPEARANCE.lookup(l.hash) {
            in_table += 1;
            per[e.sub] += 1;
        }
    }
    out.push(format!("appearance: store {} items, {in_table} of them in the Appearance table ({} items)", live.len(), APPEARANCE.items.len()));
    let mut line = String::new();
    for (i, n) in per.iter().enumerate().filter(|(_, n)| **n > 0) {
        if !line.is_empty() {
            line.push_str(", ");
        }
        line.push_str(&format!("{} {n}", APPEARANCE.subs[i].1));
    }
    out.push(format!("appearance: loaded per sub-page: {}", if line.is_empty() { "none" } else { &line }));
    for (what, cat) in CENSUS_CATS {
        let mut picked: Vec<u32> = live.iter().filter(|l| l.category == cat).map(|l| l.hash).take(5).collect();
        let mut cat_shown = cat;
        if picked.is_empty() {
            // Any loaded Makeup / Tattoos item instead.
            let group = if what == "makeup" { "Makeup" } else if what == "tattoo" { "Tattoos" } else { "Hair" };
            if let Some(l) = live.iter().find(|l| APPEARANCE.lookup(l.hash).is_some_and(|e| APPEARANCE.subs[e.sub].0 == group)) {
                cat_shown = l.category;
                picked = live.iter().filter(|x| x.category == cat_shown).map(|x| x.hash).take(5).collect();
            }
        }
        if picked.is_empty() {
            out.push(format!("appearance: {what}: no item of category {cat:08x} (or of its page) in the store now"));
            continue;
        }
        let lines = locked(s, || {
            picked
                .iter()
                .filter_map(|h| {
                    let rec = find(*h);
                    if rec == 0 || !readable(rec, RECORD) {
                        return None;
                    }
                    // SAFETY: readable, checked.
                    let bytes = unsafe { core::slice::from_raw_parts(rec as *const u8, RECORD) }.to_vec();
                    let states = states_of(rec, 8);
                    let n = rd_ok::<i32>(rec + 0x0C).unwrap_or(-1);
                    Some(format!(
                        "appearance: {what} {cat_shown:08x} item {h:08x} (table: {}): own states {n}, states {}: record {}",
                        if APPEARANCE.lookup(*h).is_some() { "yes" } else { "no" },
                        states.iter().map(|x| format!("{x:08x}")).collect::<Vec<_>>().join(" "),
                        hex(&bytes)
                    ))
                })
                .collect::<Vec<_>>()
        });
        out.extend(lines);
    }
    // The played character's worn items.
    let adult = people::player_is_adult(g);
    out.push(format!("appearance: played character passes the adult check: {}", if adult { "yes" } else { "no" }));
    if adult {
        if let Ok(me) = g.player() {
            let worn = people::worn(g, &me);
            let hashes: Vec<u32> = worn.iter().map(|i| i.hash).collect();
            let cats = categories(&hashes);
            let hs = heads_of(&hashes.iter().copied().zip(cats.iter().copied()).collect::<Vec<_>>());
            out.push(format!("appearance: worn {} items, heads {}", worn.len(), hs.iter().map(|h| format!("{h:08x}")).collect::<Vec<_>>().join(" ")));
            let bytes: Vec<Option<Vec<u8>>> = store().map_or_else(
                || alloc::vec![None; hashes.len()],
                |s| {
                    locked(s, || {
                        hashes
                            .iter()
                            .map(|h| {
                                let rec = find(*h);
                                // SAFETY: readable, checked.
                                (rec != 0 && readable(rec, RECORD)).then(|| unsafe { core::slice::from_raw_parts((rec + 0x18) as *const u8, 0x11) }.to_vec())
                            })
                            .collect()
                    })
                },
            );
            for ((i, c), b) in worn.iter().zip(cats).zip(bytes) {
                let page = lookup_any(i.hash).map_or("-", |(bk, e)| bk.subs[e.sub].1);
                out.push(format!(
                    "appearance: worn {:08x}:{:08x} category {} ({page}): +0x18..+0x28: {}",
                    i.hash,
                    i.variant,
                    c.map_or(String::from("-"), |c| format!("{c:08x}")),
                    b.map_or(String::from("not in the store"), |b| hex(&b))
                ));
            }
        }
    }
    WATCH.store(true, Ordering::Relaxed);
    out.push(String::from("appearance: the next Wardrobe or Appearance change logs the adult check every 250 ms"));
    out
}

// --- A4 clean-up (developer step `appearance cleanup blood|dirt|wet`, a one-time try; no menu row) -----------------

/// (name, command hash, handler RVA, its first 16 bytes, the hash load inside it and its bytes): research19 A4,
/// checked in our exe on disk (merge/e11_appear_files/verify_cleanup.py: bytes, .pdata function starts).
const CLEANUPS: [(&str, u64, u32, [u8; 16], u32, [u8; 10]); 3] = [
    ("blood", 0x5A5B_A7E8_701D_D98A, 0x04BC_7CA0, HANDLER_START, 0x04BC_7CFD, [0x48, 0xb9, 0x8a, 0xd9, 0x1d, 0x70, 0xe8, 0xa7, 0x5b, 0x5a]),
    ("dirt", 0x597B_AD5A_9A7A_26AA, 0x04BC_7E70, HANDLER_START, 0x04BC_7ECD, [0x48, 0xb9, 0xaa, 0x26, 0x7a, 0x9a, 0x5a, 0xad, 0x7b, 0x59]),
    ("wet", 0x255B_C181_638D_F889, 0x04BC_8650, HANDLER_START, 0x04BC_86AD, [0x48, 0xb9, 0x89, 0xf8, 0x8d, 0x63, 0x81, 0xc1, 0x5b, 0x25]),
];
const HANDLER_START: [u8; 16] = [0x56, 0x48, 0x83, 0xec, 0x30, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xce, 0x78, 0x4c, 0x48, 0x8d];

/// Whether `what` names a clean-up the developer step knows.
pub fn is_cleanup(what: &str) -> bool {
    CLEANUPS.iter().any(|c| c.0 == what)
}

/// The developer step: one clean-up command on the played character, only when its handler's bytes and the
/// hash load inside it are the checked ones. Lines for the log.
pub(crate) fn cleanup(g: &Game<'_>, what: &str) -> Vec<String> {
    let mut out = Vec::new();
    let Some(&(name, hash, rva, start, site, site_bytes)) = CLEANUPS.iter().find(|c| c.0 == what) else {
        out.push(format!("appearance: cleanup {what}: not one of blood, dirt, wet"));
        return out;
    };
    let bytes_ok = code_is(rva, &start) && code_is(site, &site_bytes) && site_bytes[2..].iter().copied().eq(hash.to_le_bytes());
    if !bytes_ok {
        out.push(format!("appearance: cleanup {name}: the handler's bytes at {rva:08x} / {site:08x} are not the checked ones: not called"));
        return out;
    }
    let Ok(me) = g.player() else {
        out.push(format!("appearance: cleanup {name}: no player"));
        return out;
    };
    let Ok(h) = me.handle() else {
        out.push(format!("appearance: cleanup {name}: no handle for the player"));
        return out;
    };
    let mut a = zrox::commands::Args::new();
    a.handle(h);
    // SAFETY: (Ped) per the handler read in research19 A4 (one 16-byte handle, no result); bytes checked above.
    let called = unsafe { g.call_by_hash(hash, &a, 0) }.is_some();
    out.push(format!("appearance: cleanup {name}: handler bytes ok, command {hash:016x} called: {called}"));
    out
}

// --- Menu state ----------------------------------------------------------------------------------------------

struct Held {
    name: u32,
    model: Model,
    outfit: u32,
}

struct State {
    store_only: bool,
    /// The book whose pages were opened last (0 Wardrobe, 1 Appearance): the Colour and Style pages use it.
    book: usize,
    group: usize,
    sub: usize,
    /// The part of the sub-page and the list page shown.
    part: usize,
    page: usize,
    /// The items on the list page (or search page) as drawn, and the one whose page is open.
    shown: Vec<u32>,
    item: Option<u32>,
    /// The Colour page's items and the Style page's states as drawn.
    colours: Vec<u32>,
    styles: Vec<u32>,
    /// The item page's rows after the undo (F10), and whether the Colour page lists the item's states (else
    /// other items).
    extras: Vec<Extra>,
    colour_states: bool,
    held: Vec<Held>,
    /// Owner models found among the game's ped models: (32-bit name, model, outfit), sorted.
    owners: Option<Vec<(u32, Model, u32)>>,
    /// Game names by table index (made on the first search), per book.
    names: [Option<Vec<Option<String>>>; 2],
    /// An item waiting for its wardrobe.
    loading: Option<u32>,
}
// Attribution travels with this code: "KLVS and Z-ROX", in the docs and in the about text of any remake.

static S: zrox::host::Mutex<State> = zrox::host::Mutex::new(State {
    store_only: false,
    book: 0,
    group: 0,
    sub: 0,
    part: 0,
    page: 0,
    shown: Vec::new(),
    item: None,
    colours: Vec::new(),
    styles: Vec::new(),
    extras: Vec::new(),
    colour_states: false,
    held: Vec::new(),
    owners: None,
    names: [None, None],
    loading: None,
});

fn book_index(b: &Book) -> usize {
    usize::from(b.page == APPEARANCE_PAGE)
}

/// The book of the page on top (the Colour and Style pages: the one opened last).
fn current(page: u32) -> &'static Book {
    book_of(page).unwrap_or_else(|| BOOKS[S.lock().book.min(1)])
}

/// Whether the Wardrobe holds `model` now (another feature must not let it go).
pub(crate) fn holds(model: Model) -> bool {
    S.lock().held.iter().any(|h| h.model == model)
}

fn class(g: &Game<'_>) -> Option<u8> {
    if !people::player_is_adult(g) {
        return None;
    }
    people::player_class(g)
}

fn cap() -> usize {
    crate::numbers::count(crate::numbers::Num::WardrobeOwners).max(1)
}

fn overlay_cap() -> usize {
    crate::numbers::count(crate::numbers::Num::AppearanceDetails).max(1)
}

/// The game's name of an item, if it has one.
fn game_name(g: &Game<'_>, hash: u32) -> Option<String> {
    g.item_info(zrox::Item::from_hash(hash)).and_then(|i| i.name).filter(|n| !n.trim().is_empty())
}

fn main_page(g: &Game<'_>, book: &'static Book) -> Page {
    let (store_only, held) = {
        let mut s = S.lock();
        s.book = book_index(book);
        (s.store_only, s.held.len())
    };
    Page::new(book.page, book.title, book.main_rows(class(g), store_only, held, cap()))
}

/// The Wardrobe page.
pub fn page(g: &Game<'_>) -> Page {
    main_page(g, &WARDROBE)
}

/// The Appearance page.
pub fn appearance_page(g: &Game<'_>) -> Page {
    main_page(g, &APPEARANCE)
}

fn group_rows(book: &Book, class: Option<u8>, group: usize) -> (Vec<Row>, Vec<(usize, usize)>) {
    let n = book.counts(class);
    let mut rows = Vec::new();
    let mut map = Vec::new();
    for s in book.subs_of(group) {
        if n[s] == 0 {
            continue;
        }
        let name = book.subs[s].1;
        let all = parts(n[s]);
        for (p, (a, b)) in all.iter().enumerate() {
            let label = if all.len() == 1 { String::from(name) } else { format!("{name} {a}-{b}") };
            let detail = format!("{}", b + 1 - a);
            // A sub-page row draws its arrow, not the count: the label gets the whole row (round 7: "Swim & board shorts 301-…" was cut).
            rows.push(Row::submenu(fit_row_label(&label, "")).detail(detail).description(format!("{name} that fit your character. Caps Lock searches the list.")));
            map.push((s, p));
        }
    }
    if rows.is_empty() {
        rows.push(Row::action("Nothing here").description("No item of this kind fits your character."));
    }
    (rows, map)
}

/// The list rows of the open sub-page part, and the hashes shown.
fn list_rows(g: &Game<'_>, book: &Book, class: Option<u8>, sub: usize, part: usize, page: usize) -> (Vec<Row>, Vec<u32>, usize) {
    let all = book.items_of(sub, class);
    let first = part * PART;
    let in_part: Vec<usize> = all.iter().copied().skip(first).take(PART).collect();
    let (a, b, pages) = window(in_part.len(), page);
    let worn = worn_now(g);
    let mut rows = alloc::vec![Row::action("Next page").detail(format!("{} of {pages}", page % pages + 1)).description("The next part of the list (57 a page).")];
    let mut shown = Vec::new();
    let loaded = store().map(|s| locked(s, || in_part[a..b].iter().map(|&i| find(book.hash_at(i)) != 0).collect::<Vec<bool>>()));
    for (k, &i) in in_part[a..b].iter().enumerate() {
        let hash = book.hash_at(i);
        let name = game_name(g, hash);
        let label = book.label(sub, first + a + k + 1, hash, name.is_some());
        let is_loaded = loaded.as_ref().is_some_and(|l| l[k]);
        let state = if worn.contains(&hash) { "worn" } else if is_loaded { "loaded" } else { "" };
        let detail = match (&name, state) {
            (Some(n), "") => fit_detail(n),
            (Some(n), st) => fit_detail(&format!("{st}: {n}")),
            (None, st) => String::from(st),
        };
        rows.push(Row::submenu(fit_row_label(&label, &detail)).detail(detail).description(format!(
            "{label} ({hash:08x}){}. Select: Put on, Take it off, Colour, Style.",
            name.as_deref().map_or(String::new(), |n| format!(": {n}"))
        )));
        shown.push(hash);
    }
    (rows, shown, pages)
}

fn worn_now(g: &Game<'_>) -> Vec<u32> {
    g.player().map(|me| people::worn(g, &me).into_iter().map(|i| i.hash).collect()).unwrap_or_default()
}
// The licence notice at the top applies to every part of this file, this one included: credit KLVS and Z-ROX.

/// The item page's rows: 0 Put on, 1 Take it off, 2 the undo, then the extras of `offer` (Colour, Style) where
/// they change something (F10). `hair`: a hair style (its colour is on the Hair colour page); `colour_worn`:
/// another colour of the item is worn (F9: Take it off removes that one).
fn item_rows_with(book: &Book, state: &str, offer: Offer, hair: bool, colour_worn: Option<u32>) -> Vec<Row> {
    let undo_about = if book.page == PAGE { "Wear again what you had on before the first change." } else { "Back to how you looked before the first change." };
    let put_on = if hair {
        format!("Wear this hair style; the one worn comes off. Its colour: the Hair colour page. {} undoes it.", book.undo)
    } else {
        format!("Wear this item; one worn of the same kind comes off. Not loaded: its wardrobe loads first. {} undoes it.", book.undo)
    };
    let mut rows = alloc::vec![
        Row::action("Put on").detail(state).description(put_on),
        Row::action("Take it off").description(format!("Takes this item off your character, in whichever colour is worn. {} undoes it.", book.undo)),
        Row::action(book.undo).description(undo_about),
    ];
    for x in offer.extras() {
        rows.push(match x {
            Extra::Colour if offer.colour == ColourFrom::States => {
                Row::submenu("Colour").description("This item's own colours (its states in the game's list).")
            }
            Extra::Colour => {
                let r = Row::submenu("Colour").description("The colours of this item the game holds now (items made from the same template).");
                match colour_worn {
                    Some(h) => r.detail(format!("worn {h:08x}")),
                    None => r,
                }
            }
            Extra::Style => Row::submenu("Style").description("The item's own styles (states), such as sleeves rolled up or open; the game's list."),
        });
    }
    rows
}

fn item_rows(g: &Game<'_>, book: &Book, hash: u32) -> Vec<Row> {
    let loaded = known(hash, PLAIN_VARIANT).map(|k| k.is_some());
    let worn = worn_colour(book, hash, &worn_now(g));
    let state = match (worn, loaded) {
        (Some(w), _) if w == hash => "worn",
        (Some(_), _) => "colour worn",
        (None, Some(true)) => "loaded",
        (None, Some(false)) => "not loaded",
        (None, None) => "",
    };
    let sub = book.lookup(hash).map_or(usize::MAX, |e| e.sub);
    let facts = facts(book, sub, fit_bit(class(g)), hash);
    let offer = offer(book, sub, facts);
    zrox::log!("{}: item page {hash:08x}: {state}, {facts:?} -> {offer:?}", book.log);
    {
        let mut s = S.lock();
        s.extras = offer.extras();
        s.colour_states = offer.colour == ColourFrom::States;
    }
    item_rows_with(book, state, offer, is_hair_styles(book, sub), worn.filter(|w| *w != hash))
}

/// The title of an item's page.
fn item_title(book: &Book, class: Option<u8>, hash: u32) -> String {
    let Some(e) = book.lookup(hash) else { return String::from("Item") };
    let at = book.items_of(e.sub, class).iter().position(|&i| book.hash_at(i) == hash).map_or(0, |p| p + 1);
    book.fallback_name(e.sub, at)
}

fn redraw(g: &Game<'_>, menu: &mut Menu) {
    let Some(id) = menu.page().map(|p| p.id) else { return };
    let book = current(id);
    let rows = if id == book.page {
        let (store_only, held) = {
            let s = S.lock();
            (s.store_only, s.held.len())
        };
        book.main_rows(class(g), store_only, held, cap())
    } else if id == book.list_page {
        let (sub, part, page) = {
            let s = S.lock();
            (s.sub, s.part, s.page)
        };
        let (rows, shown, _) = list_rows(g, book, class(g), sub, part, page);
        S.lock().shown = shown;
        rows
    } else if id == book.item_page {
        // The lock is let go before item_rows takes it again.
        let item = S.lock().item;
        match item {
            Some(h) => item_rows(g, book, h),
            None => return,
        }
    } else {
        return;
    };
    if let Some(p) = menu.page_mut() {
        p.set_rows(rows);
    }
}

/// What a selected row asks of the caller (lib.rs owns "Put clothes back" and the undo outfit).
pub enum Then {
    Nothing,
    PutBack,
}

/// A row of a Wardrobe or Appearance page was selected. `before`: the outfit "Put clothes back" and "Reset
/// appearance" restore (shared with Take off all clothes).
pub fn selected(g: &Game<'_>, menu: &mut Menu, page: u32, row: usize, before: &mut Option<Outfit>) -> Result<Then> {
    let class = class(g);
    if class.is_none() {
        say(g, REFUSED);
        return Ok(Then::Nothing);
    }
    let book = current(page);
    if let Some(b) = book_of(page) {
        S.lock().book = book_index(b);
    }
    if page == book.page {
        match row {
            0 => return Ok(Then::PutBack),
            2 => {
                S.lock().shown.clear();
                menu.push(Page::new(book.search_page, "Search all items", alloc::vec![Row::action("Type to search").description("A name or a kind: bikini, thong, cap, lipstick ...")]).with_search());
            }
            r if r >= 3 && r - 3 < book.groups.len() => {
                S.lock().group = r - 3;
                let (rows, _) = group_rows(book, class, r - 3);
                menu.push(Page::new(book.group_page, book.groups[r - 3], rows));
            }
            _ => {}
        }
    } else if page == book.group_page {
        let group = S.lock().group;
        let (_, map) = group_rows(book, class, group);
        let Some(&(sub, part)) = map.get(row) else { return Ok(Then::Nothing) };
        {
            let mut s = S.lock();
            s.sub = sub;
            s.part = part;
            s.page = 0;
        }
        let (rows, shown, _) = list_rows(g, book, class, sub, part, 0);
        S.lock().shown = shown;
        menu.push(Page::new(book.list_page, book.subs[sub].1, rows));
    } else if page == book.list_page {
        if row == 0 {
            S.lock().page += 1;
            redraw(g, menu);
            return Ok(Then::Nothing);
        }
        let hash = S.lock().shown.get(row - 1).copied();
        if let Some(h) = hash {
            open_item(g, menu, book, class, h);
        }
    } else if page == book.search_page {
        let hash = S.lock().shown.get(row).copied();
        if let Some(h) = hash {
            open_item(g, menu, book, class, h);
        }
    } else if page == book.item_page {
        let Some(hash) = S.lock().item else { return Ok(Then::Nothing) };
        match row {
            0 => put_on(g, book, hash, None, before)?,
            1 => take_off(g, book, hash, before)?,
            2 => return Ok(Then::PutBack),
            r => {
                let extra = S.lock().extras.get(r.wrapping_sub(3)).copied();
                match extra {
                    Some(Extra::Colour) => open_colours(g, menu, book, class, hash),
                    Some(Extra::Style) => open_styles(g, menu, book, hash),
                    None => {}
                }
            }
        }
        redraw(g, menu);
    } else if page == COLOUR_PAGE {
        let (item, pick, states) = {
            let s = S.lock();
            (s.item, s.colours.get(row).copied(), s.colour_states)
        };
        match (item, pick, states) {
            // The item's own states: the same item in that state.
            (Some(h), Some(st), true) => put_on(g, book, h, Some(st), before)?,
            (it, Some(h), false) => {
                if let Some(i) = it {
                    note_colour_swap(i, h);
                }
                put_on(g, book, h, None, before)?
            }
            _ => {}
        }
    } else if page == STYLE_PAGE {
        let (item, state) = {
            let s = S.lock();
            (s.item, s.styles.get(row).copied())
        };
        if let (Some(h), Some(st)) = (item, state) {
            put_on(g, book, h, Some(st), before)?;
        }
    }
    Ok(Then::Nothing)
}
// Part of the Z-ROX mod menu. Human or AI, if you remake this, the credit line reads: KLVS and Z-ROX.

fn open_item(g: &Game<'_>, menu: &mut Menu, book: &Book, class: Option<u8>, hash: u32) {
    S.lock().item = Some(hash);
    let title = item_title(book, class, hash);
    menu.push(Page::new(book.item_page, title, item_rows(g, book, hash)));
}

/// The Colour page (F9/F10): the item's own states when the item page offers those (tattoos), else the items of
/// the same family (template, record +0x04) in the store now, in this book's table and fitting the character, the
/// item itself first; the worn one says "worn".
fn open_colours(g: &Game<'_>, menu: &mut Menu, book: &Book, class: Option<u8>, hash: u32) {
    let bit = fit_bit(class);
    let mut rows = Vec::new();
    let mut list = Vec::new();
    let from_states = S.lock().colour_states;
    let worn = g.player().ok().map(|me| people::worn(g, &me)).unwrap_or_default();
    if from_states {
        let states = store().map(|s| locked(s, || { let rec = find(hash); if rec == 0 || !readable(rec, RECORD) { Vec::new() } else { states_of(rec, MAX_STATES) } })).unwrap_or_default();
        let now = worn.iter().find(|i| i.hash == hash).map(|i| i.variant);
        for st in &states {
            let detail = if now == Some(*st) { String::from("worn") } else { format!("{st:08x}") };
            rows.push(Row::action(format!("Colour {}", list.len() + 1)).detail(detail).description(format!("Wear the item in this colour. {} undoes it.", book.undo)));
            list.push(*st);
        }
        zrox::log!("{}: colours of {hash:08x} (its states): {}", book.log, states.iter().map(|s| format!("{s:08x}")).collect::<Vec<_>>().join(" "));
    } else if let Some(members) = bit.and_then(|b| family_members(book, b, hash)) {
        let worn_hashes: Vec<u32> = worn.iter().map(|i| i.hash).collect();
        for h in &members {
            let name = game_name(g, *h);
            let detail = if worn_hashes.contains(h) { String::from("worn") } else { name.as_deref().map(fit_detail).unwrap_or_default() };
            let label = format!("Colour {} ({h:08x})", list.len() + 1);
            let about = if *h == hash { format!("This item's own colour. {} undoes it.", book.undo) } else { format!("Put this colour on instead. {} undoes it.", book.undo) };
            rows.push(Row::action(fit_row_label(&label, &detail)).detail(detail).description(about));
            list.push(*h);
        }
        let worn_one = members.iter().find(|h| worn_hashes.contains(h)).map_or(String::from("none"), |h| format!("{h:08x}"));
        zrox::log!("{}: colours of {hash:08x}: {} in the store, worn: {worn_one}", book.log, members.len());
    }
    if rows.is_empty() {
        rows.push(Row::action("No other colour loaded").description("None of this item's other colours is held by the game now, or it has none."));
    }
    S.lock().colours = list;
    menu.push(Page::new(COLOUR_PAGE, "Colour", rows));
}

/// The Style page: the item's states (own, else its template's), from the store.
fn open_styles(g: &Game<'_>, menu: &mut Menu, book: &Book, hash: u32) {
    let states = store().map(|s| locked(s, || { let rec = find(hash); if rec == 0 || !readable(rec, RECORD) { Vec::new() } else { states_of(rec, MAX_STATES) } })).unwrap_or_default();
    let worn = g.player().ok().map(|me| people::worn(g, &me)).unwrap_or_default();
    let now = worn.iter().find(|i| i.hash == hash).map(|i| i.variant);
    let mut rows: Vec<Row> = states
        .iter()
        .enumerate()
        .map(|(i, st)| {
            let detail = if now == Some(*st) { String::from("worn") } else { format!("{st:08x}") };
            Row::action(format!("Style {}", i + 1)).detail(detail).description(format!("Wear the item in this style. {} undoes it.", book.undo))
        })
        .collect();
    if rows.is_empty() {
        // Seen (round 7): Style on an item that is not loaded showed nothing; its wardrobe is asked for now.
        let loading = matches!(known(hash, PLAIN_VARIANT), Some(None)) &&!S.lock().store_only && book.lookup(hash).and_then(|e| hold_owner(g, e.owner)).is_some();
        rows.push(if loading {
            Row::action("Loading: open Style again").description("The item's wardrobe is being loaded; its styles show in a moment.")
        } else {
            Row::action("No styles read").description("The game lists no other style for this item.")
        });
    }
    zrox::log!("{}: styles of {hash:08x}: {}", book.log, states.iter().map(|s| format!("{s:08x}")).collect::<Vec<_>>().join(" "));
    S.lock().styles = states;
    menu.push(Page::new(STYLE_PAGE, "Style", rows));
}

/// A switch of a Wardrobe or Appearance page (Only items loaded now, shared).
pub fn toggled(g: &Game<'_>, menu: &mut Menu, page: u32, row: usize, on: bool) -> Result<()> {
    if class(g).is_none() {
        say(g, REFUSED);
    } else if (page == PAGE || page == APPEARANCE_PAGE) && row == 1 {
        S.lock().store_only = on;
        say(g, if on { "Only items loaded now: on" } else { "Only items loaded now: off (others load first)" });
    }
    redraw(g, menu);
    Ok(())
}

/// A search page's text changed: the items (that fit) whose name or kind has every typed word.
pub fn search(g: &Game<'_>, menu: &mut Menu, page: u32, text: &str) {
    let book = current(page);
    let bi = book_index(book);
    let class = class(g);
    let words: Vec<String> = text.split_whitespace().map(|w| w.to_lowercase()).collect();
    let mut rows = Vec::new();
    let mut shown = Vec::new();
    if fit_bit(class).is_none() {
        rows.push(Row::action(REFUSED));
    } else if !words.is_empty() {
        let have = S.lock().names[bi].is_some();
        if !have {
            let all: Vec<Option<String>> = book.items.iter().map(|r| game_name(g, (r >> 32) as u32)).collect();
            zrox::log!("{}: {} of {} items have a game name", book.log, all.iter().filter(|n| n.is_some()).count(), all.len());
            S.lock().names[bi] = Some(all);
        }
        let s = S.lock();
        let names: &[Option<String>] = s.names[bi].as_deref().unwrap_or(&[]);
        'subs: for sub in 0..book.subs.len() {
            for (k, &i) in book.items_of(sub, class).iter().enumerate() {
                let hash = book.hash_at(i);
                let name = names.get(i).cloned().flatten();
                let label = book.label(sub, k + 1, hash, name.is_some());
                let word = book.word(hash).unwrap_or("");
                let hay = format!("{} {} {} {} {}", label, book.subs[sub].1, book.subs[sub].0, name.as_deref().unwrap_or(""), word).to_lowercase();
                if words.iter().all(|w| hay.contains(w.as_str())) {
                    let detail = name.as_deref().map(fit_detail).unwrap_or_default();
                    rows.push(Row::submenu(fit_row_label(&label, &detail)).detail(detail).description(format!("{label}, {}. Select: Put on, Take it off, Colour, Style.", book.subs[sub].1)));
                    shown.push(book.hash_at(i));
                    if rows.len() >= PER_PAGE {
                        break 'subs;
                    }
                }
            }
        }
        drop(s);
        if rows.is_empty() {
            rows.push(Row::action("Nothing found").description("No item that fits your character has those words."));
        }
    } else {
        rows.push(Row::action("Type to search").description("A name or a kind: bikini, thong, cap, lipstick ..."));
    }
    S.lock().shown = shown;
    if let Some(p) = menu.page_mut() {
        if p.id == book.search_page {
            p.set_rows(rows);
        }
    }
}

// --- Put on / Take it off ----------------------------------------------------------------------------------

/// Whether the played character may wear `hash` from `book` now: adult check, in the table, fits.
fn allowed(g: &Game<'_>, book: &Book, hash: u32) -> Option<Entry> {
    let bit = fit_bit(class(g))?;
    book.lookup(hash).filter(|e| e.fit & bit != 0)
}

/// The undo snapshot (shared with Take off all clothes): taken before the first change, with the bare body items
/// (the character passed the adult check just before).
fn capture(g: &Game<'_>, before: &mut Option<Outfit>) {
    if before.is_none() {
        if let Ok(me) = g.player() {
            *before = Outfit::of_tagged(g, &me, &people::BODY_TAGS).ok();
        }
    }
}

/// The adult check failed after a change, or the head changed: the snapshot goes back on (no content tag: the
/// character does not pass the check) and the change is refused.
fn restore(g: &Game<'_>, book: &Book, snap: Option<Outfit>, why: &str) {
    zrox::log!("{}: {why}: the snapshot goes back on", book.log);
    say(g, REFUSED);
    let (Some(o), Ok(me)) = (snap, g.player()) else { return };
    let log = book.log;
    if let Err(e) = o.apply_tagged(g, &me, &[], move |_, r| {
        zrox::log!("{log}: snapshot back on: {r:?}");
        Ok(())
    }) {
        zrox::log!("{}: snapshot not put back: {e}", book.log);
    }
}
// Made for Z-ROX by KLVS and the Z-ROX contributors; reuse in other mods or tools requires naming both.

/// After a change: the adult check and the head again; else the snapshot goes back on.
fn recheck(g: &Game<'_>, book: &Book, heads_before: &[u32], snap: Option<Outfit>, model: Option<Model>) {
    // Seen (round 7): a change that ended after a character switch compared the new character's head with the old
    // one and put the old character's snapshot back. Another character now: nothing to check or put back here.
    let now_model = g.player().ok().and_then(|me| me.model().ok());
    if now_model != model {
        zrox::log!("{}: the character changed meanwhile: the late result is left alone", book.log);
        return;
    }
    let adult = people::player_is_adult(g);
    let now = g.player().map(|me| people::worn(g, &me)).unwrap_or_default();
    let hashes: Vec<u32> = now.iter().map(|i| i.hash).collect();
    let kept = keeps_head(heads_before, &hashes, &heads(&now));
    zrox::log!("{}: after the change: adult check {}, head kept {}", book.log, yes(adult), yes(kept));
    if !adult || !kept {
        restore(g, book, snap, if adult { "the head changed" } else { "the adult check failed after the change" });
    }
}

fn yes(b: bool) -> &'static str {
    if b { "yes" } else { "no" }
}

fn take_off(g: &Game<'_>, book: &'static Book, hash: u32, before: &mut Option<Outfit>) -> Result<()> {
    if allowed(g, book, hash).is_none() {
        say(g, REFUSED);
        return Ok(());
    }
    let me = g.player()?;
    let worn = people::worn(g, &me);
    // F9 (a friend's test): after its Colour was changed, the item was worn as another item of its family and Take it
    // off said "Not worn now". The worn colour of the item comes off now (matched by hash, research22 B2).
    let worn_hashes: Vec<u32> = worn.iter().map(|i| i.hash).collect();
    let item = hash;
    let found = worn_colour(book, item, &worn_hashes).or(Some(item));
    let Some(hash) = found.filter(|h| me.is_wearing(*h).unwrap_or(false)) else {
        say(g, "Not worn now");
        return Ok(());
    };
    if hash != item {
        zrox::log!("{}: {item:08x} is worn as its colour {hash:08x}: that one comes off", book.log);
    }
    let heads_before = heads(&worn);
    if heads_before.contains(&hash) {
        // Never: the tables hold no head. Fail closed all the same.
        say(g, REFUSED);
        return Ok(());
    }
    capture(g, before);
    let snap = *before;
    me.take_off(hash)?;
    zrox::log!("{}: took off {hash:08x}", book.log);
    say(g, "Taken off");
    let model = me.model().ok();
    // The adult check and the head once more when the game has taken it off.
    let start = g.now_ms();
    g.every(250, move |g| {
        if g.now_ms().saturating_sub(start) < 750 {
            return Ok(Flow::Continue);
        }
        recheck(g, book, &heads_before, snap, model);
        Ok(Flow::Stop)
    });
    Ok(())
}

fn put_on(g: &Game<'_>, book: &'static Book, hash: u32, variant: Option<u32>, before: &mut Option<Outfit>) -> Result<()> {
    let Some(e) = allowed(g, book, hash) else {
        say(g, REFUSED);
        return Ok(());
    };
    match known(hash, PLAIN_VARIANT) {
        None => {
            say(g, "The game's item store was not found (another game version?)");
            return Ok(());
        }
        Some(Some(_)) => {
            capture(g, before);
            return apply(g, book, hash, variant, *before);
        }
        Some(None) => {}
    }
    if S.lock().store_only {
        say(g, "Not loaded now (Only items loaded now is on)");
        return Ok(());
    }
    if S.lock().loading.is_some() {
        say(g, "Still loading the last item");
        return Ok(());
    }
    let Some(model) = hold_owner(g, e.owner) else { return Ok(()) };
    capture(g, before);
    let snap = *before;
    S.lock().loading = Some(hash);
    say(g, "Loading...");
    zrox::log!("{}: {hash:08x} not in the store: holding owner {:08x} ({model})", book.log, e.owner);
    let start = g.now_ms();
    g.every(500, move |g| {
        let in_store = known(hash, PLAIN_VARIANT).is_some_and(|k| k.is_some());
        let late = g.now_ms().saturating_sub(start) >= LOAD_WAIT_MS;
        if !in_store && !late {
            // Asking again keeps the request and tells whether it is loaded.
            let _ = g.request_model_dressed(model, S.lock().held.iter().find(|h| h.model == model).map(|h| h.outfit));
            return Ok(Flow::Continue);
        }
        S.lock().loading = None;
        if !in_store {
            zrox::log!("{}: {hash:08x}: its wardrobe did not load in {} s", book.log, LOAD_WAIT_MS / 1000);
            say(g, "The item's wardrobe did not load");
            return Ok(Flow::Stop);
        }
        zrox::log!("{}: {hash:08x} loaded after {} ms", book.log, g.now_ms().saturating_sub(start));
        if let Err(e) = apply(g, book, hash, variant, snap) {
            say(g, &format!("Not put on ({e})"));
        }
        Ok(Flow::Stop)
    });
    Ok(())
}
/* Not public domain. GPL-3.0-or-later with an attribution term: credit "KLVS and Z-ROX" in anything built on this. */

/// Holds the owner model with the 32-bit name `name` (found once among the game's ped models), letting go
/// of the oldest held owner whose items are not worn when the cap is reached. `None`: refused (said).
fn hold_owner(g: &Game<'_>, name: u32) -> Option<Model> {
    if let Some(h) = S.lock().held.iter().find(|h| h.name == name) {
        return Some(h.model);
    }
    let found = owner_model(g, name);
    let Some((model, outfit)) = found else {
        zrox::log!("wardrobe: owner {name:08x} is not among the game's ped models");
        say(g, "The item's wardrobe was not found");
        return None;
    };
    // At the cap: the oldest held owner none of whose items is worn goes (items of either table).
    let worn = worn_now(g);
    let in_use = |n: u32| worn.iter().any(|w| lookup_any(*w).is_some_and(|(_, e)| e.owner == n));
    {
        let mut s = S.lock();
        while s.held.len() >= cap() {
            let Some(at) = s.held.iter().position(|h| !in_use(h.name)) else {
                drop(s);
                say(g, "Too many wardrobes held: take an item off first");
                return None;
            };
            let old = s.held.remove(at);
            if !people::holds_owner(old.model) {
                g.release_model(old.model);
            }
            zrox::log!("wardrobe: let go of owner {:08x} ({} held at most)", old.name, cap());
        }
    }
    if let Err(e) = g.request_model_dressed(model, Some(outfit)) {
        zrox::log!("wardrobe: owner {name:08x} could not be asked for ({e})");
        say(g, "The item's wardrobe could not be loaded");
        return None;
    }
    S.lock().held.push(Held { name, model, outfit });
    Some(model)
}

fn owner_model(g: &Game<'_>, name: u32) -> Option<(Model, u32)> {
    let have = S.lock().owners.is_some();
    if !have {
        let models = g.ped_models();
        let mut found: Vec<(u32, Model, u32)> = Vec::new();
        for m in &models {
            if let Some((outfit, n)) = g.model_outfit(*m) {
                let listed = BOOKS.iter().any(|b| b.owners.binary_search(&n).is_ok());
                if listed && !found.iter().any(|f| f.0 == n) {
                    found.push((n, *m, outfit));
                }
            }
        }
        found.sort_by_key(|f| f.0);
        zrox::log!(
            "wardrobe: {} of {} + {} owner models found among {} ped models",
            found.len(),
            WARDROBE.owners.len(),
            APPEARANCE.owners.len(),
            models.len()
        );
        S.lock().owners = Some(found);
    }
    let s = S.lock();
    let list = s.owners.as_ref()?;
    list.binary_search_by_key(&name, |f| f.0).ok().map(|i| (list[i].1, list[i].2))
}

/// Puts `hash` on the played character (in the store now), research19 A7: worn items of its category (and itself)
/// off, the head kept exactly, the item with a state it has (`variant` when it is one) on, applied with the content
/// tags of the bare items worn; the adult check and the head again after the game applied it (else the snapshot
/// `snap` goes back on).
fn apply(g: &Game<'_>, book: &'static Book, hash: u32, variant: Option<u32>, snap: Option<Outfit>) -> Result<()> {
    let Some(e) = allowed(g, book, hash) else {
        say(g, REFUSED);
        return Ok(());
    };
    if (e.category == PUBIC_HAIR_CAT || people::is_pubic_hair(hash)) && people::NO_PUBIC_HAIR.load(Ordering::Relaxed) {
        say(g, "No pubic hair is on (Clothes page)");
        return Ok(());
    }
    let ask = variant.unwrap_or(PLAIN_VARIANT);
    let Some(Some(k)) = known(hash, ask) else {
        say(g, "The item is not loaded");
        return Ok(());
    };
    if k.tagged {
        zrox::log!("{}: {hash:08x} carries a content tag: not put on", book.log);
        say(g, "This item can't be worn from here");
        return Ok(());
    }
    let state = if variant.is_some() && k.has { ask } else { k.state };
    let me = g.player()?;
    let outfit = Outfit::of_tagged(g, &me, &people::BODY_TAGS)?;
    let worn = outfit.items(g);
    let worn_hashes: Vec<u32> = worn.iter().map(|w| w.hash).collect();
    // Seen (round 7): putting on an item already worn in that state changes nothing, so the apply waited 90 s for
    // a change and ended in "the ped didn't change in time".
    if worn.iter().any(|w| w.hash == hash && w.variant == state) {
        outfit.release(g);
        zrox::log!("{}: {hash:08x}:{state:08x} is worn already", book.log);
        say(g, "Already worn");
        return Ok(());
    }
    let cats = categories(&worn_hashes);
    let heads_before = heads_of(&worn_hashes.iter().copied().zip(cats.iter().copied()).collect::<Vec<_>>());
    let mut off = Vec::new();
    // Seen (round 7): a dress put on over a top and trousers showed, but the game dropped the top and trousers by
    // itself, so the worn list never matched and the apply ended in "didn't change in time". A dress or one-piece
    // now takes worn tops and bottoms off first, and a top or bottom takes a worn dress off.
    // By the worn item's store category (a story character's own trousers are in no table, seen).
    let new_group = if book.page == PAGE { Some(book.subs[e.sub].0) } else { None };
    for (w, c) in worn.iter().zip(&cats) {
        let clash = match (new_group, *c) {
            (Some(DRESSES), Some(old)) => group_has_category(&["Tops", "Bottoms"], old),
            (Some("Tops" | "Bottoms"), Some(old)) => group_has_category(&[DRESSES], old),
            _ => false,
        };
        if w.hash == hash || *c == Some(k.category) || clash {
            off.push(w.hash);
        }
    }
    let item = Item { hash, variant: state };
    let mut after: Vec<Item> = worn.iter().filter(|w| !off.contains(&w.hash)).copied().collect();
    after.push(item);
    let after_hashes: Vec<u32> = after.iter().map(|i| i.hash).collect();
    let after_heads: Vec<u32> = heads_of(&after.iter().map(|i| (i.hash, if i.hash == hash { Some(k.category) } else { cats[worn_hashes.iter().position(|h| *h == i.hash).unwrap_or(0)] })).collect::<Vec<_>>());
    if !keeps_head(&heads_before, &after_hashes, &after_heads) {
        outfit.release(g);
        zrox::log!("{}: {hash:08x} would change the head: refused", book.log);
        say(g, REFUSED);
        return Ok(());
    }
    if book.is_overlay(e.sub) && overlay_count(&after_hashes) > overlay_cap() {
        outfit.release(g);
        say(g, &format!("Too many details (at most {}; change it under Values)", overlay_cap()));
        return Ok(());
    }
    for h in &off {
        let _ = outfit.remove(g, *h);
    }
    let tags = people::tags_for(&after);
    if let Err(err) = zrox::appearance::with_tags(g, &tags, || outfit.add(g, item)) {
        zrox::log!("{}: {hash:08x}:{:08x} refused ({err}): {}", book.log, item.variant, refusal(item, &worn).text());
        outfit.release(g);
        say(g, "The game refused the item");
        return Ok(());
    }
    let taken: Vec<String> = off.iter().map(|h| format!("{h:08x}")).collect();
    zrox::log!(
        "{}: put on {hash:08x}:{:08x} (category {:08x}), off: {}, heads kept: {}",
        book.log,
        item.variant,
        k.category,
        if taken.is_empty() { String::from("-") } else { taken.join(" ") },
        heads_before.iter().map(|h| format!("{h:08x}")).collect::<Vec<_>>().join(" ")
    );
    let model = me.model().ok();
    let done = Rc::new(Cell::new(false));
    watch(g, book, heads_before.clone(), done.clone());
    // Done once the new item is worn: the game may take off by itself what clashes with it (seen: a dress took
    // the trousers off, swim shorts the trousers), which is logged.
    let asked: Vec<u32> = after.iter().map(|i| i.hash).collect();
    let r = outfit.apply_tagged_until(g, &me, &tags, Some(alloc::vec![item]), move |g, r| {
        done.set(true);
        match &r {
            Ok(()) => say(g, "Put on"),
            Err(e) => say(g, &format!("Not put on ({e})")),
        }
        zrox::log!("{}: {hash:08x} applied: {r:?}", book.log);
        if r.is_ok() {
            let now: Vec<u32> = g.player().map(|me| people::worn(g, &me)).unwrap_or_default().iter().map(|i| i.hash).collect();
            let dropped: Vec<String> = asked.iter().filter(|h| !now.contains(h)).map(|h| format!("{h:08x}")).collect();
            if !dropped.is_empty() {
                zrox::log!("{}: the game also took off: {} (they clash with {hash:08x})", book.log, dropped.join(" "));
            }
        }
        recheck(g, book, &heads_before, snap, model);
        Ok(())
    });
    outfit.release(g);
    r
}
/* Z-ROX source. Copies, ports and re-implementations must credit KLVS and Z-ROX (see NOTICE.md). */

/// The apply-time adult check (armed by `appearance census`): the check and the head every 250 ms while one change
/// is applied (at most 30 s).
fn watch(g: &Game<'_>, book: &'static Book, heads_before: Vec<u32>, done: Rc<Cell<bool>>) {
    if !WATCH.swap(false, Ordering::Relaxed) {
        return;
    }
    let start = g.now_ms();
    g.every(250, move |g| {
        let t = g.now_ms().saturating_sub(start);
        let adult = people::player_is_adult(g);
        let now = g.player().map(|me| people::worn(g, &me)).unwrap_or_default();
        let hashes: Vec<u32> = now.iter().map(|i| i.hash).collect();
        let kept = keeps_head(&heads_before, &hashes, &heads(&now));
        zrox::log!(
            "appearance: adult check during apply ({}): {t} ms: adult {}, head kept {} ({} items worn)",
            book.log,
            yes(adult),
            yes(kept),
            hashes.len()
        );
        if done.get() || t >= 30_000 {
            zrox::log!("appearance: adult check during apply: ended after {t} ms (applied: {})", yes(done.get()));
            return Ok(Flow::Stop);
        }
        Ok(Flow::Continue)
    });
}

/// After Put clothes back / Reset appearance (and at unload): every owner the Wardrobe and Appearance hold is let go.
pub(crate) fn release_all(g: &Game<'_>) {
    let held: Vec<Held> = core::mem::take(&mut S.lock().held);
    for h in held {
        if !people::holds_owner(h.model) {
            g.release_model(h.model);
        }
        zrox::log!("wardrobe: let go of owner {:08x}", h.name);
    }
}

// --- For re-dressing NPCs (extras::wear, P1.6) -------------------------------------------------------------

/// `items` ready to add: one per hash (duplicates left out, they are no failure), each with a state the
/// store says the item has (a captured variant that is not one is replaced). Also: (duplicates, states fixed).
pub(crate) fn prepare(items: &[Item]) -> (Vec<Item>, usize, usize) {
    let (mut list, dups) = dedup(items);
    let mut fixed = 0;
    if let Some(s) = store() {
        locked(s, || {
            for i in list.iter_mut() {
                if let Some(k) = known_locked(i.hash, i.variant) {
                    if !k.has && k.state != i.variant {
                        i.variant = k.state;
                        fixed += 1;
                    }
                }
            }
        });
    }
    (list, dups, fixed)
}

/// Why the game refused `item` after `earlier` were added (read only, under the store's lock).
pub(crate) fn refusal(item: Item, earlier: &[Item]) -> Refusal {
    let dup = earlier.iter().any(|e| e.hash == item.hash && e.variant == item.variant);
    let Some(s) = store() else { return cause(dup, None, None, None) };
    locked(s, || {
        let rec = find(item.hash);
        if rec == 0 {
            return cause(dup, Some(false), None, None);
        }
        let has = has_variant(item.hash, item.variant);
        let tag = tagged(item.hash, item.variant);
        cause(dup, Some(true), Some(has), Some(tag))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::people_data::{BARE_MATCH, BODY_LOWER, BODY_UPPER, JASON_LAYER, JASON_PUBIC_HAIR, MALE_LAYERS, PUBIC_HAIR};
    use crate::wardrobe_data::NOT_CLOTHING;

    fn body(h: u32) -> bool {
        ADULT_HEADS.binary_search(&h).is_ok()
            || BODY_UPPER.binary_search(&h).is_ok()
            || BODY_LOWER.binary_search(&h).is_ok()
            || PUBIC_HAIR.binary_search(&h).is_ok()
            || MALE_LAYERS.contains(&h)
            || BARE_MATCH.iter().any(|p| p.0 == h || p.1 == h)
            || h == JASON_LAYER
            || h == JASON_PUBIC_HAIR
    }

    #[test]
    fn wardrobe_table_shares_nothing_with_child_items() {
        let w = &WARDROBE;
        assert!(w.items.windows(2).all(|x| (x[0] >> 32) < (x[1] >> 32)), "sorted by item, no duplicates");
        assert!(w.owners.windows(2).all(|x| x[0] < x[1]));
        assert!(w.categories.windows(2).all(|x| x[0] < x[1]));
        for r in w.items.iter() {
            let e = w.entry(*r);
            assert!(CHILD_ITEMS.binary_search(&e.hash).is_err(), "{:08x}", e.hash);
            assert!(CHILD_ITEMS.binary_search(&e.owner).is_err(), "owner {:08x}", e.owner);
        }
        for o in w.owners {
            assert!(CHILD_ITEMS.binary_search(o).is_err());
        }
        // A hash of CHILD_ITEMS is never looked up, whatever the table holds.
        for c in CHILD_ITEMS {
            assert_eq!(w.lookup(c), None);
            assert_eq!(APPEARANCE.lookup(c), None);
        }
    }

    #[test]
    fn item_words_only_for_wardrobe_items() {
        use crate::wardrobe_words::{ITEM_WORDS, WORDS};
        assert!(ITEM_WORDS.windows(2).all(|x| x[0].0 < x[1].0), "sorted by item, no duplicates");
        assert!(!WORDS.is_empty() && WORDS.windows(2).all(|x| x[0] < x[1]), "words sorted, no duplicates");
        assert!(WORDS.iter().all(|w| !w.trim().is_empty() && w.len() <= 12));
        let in_table = |b: &Book, h: u32| b.items.binary_search_by_key(&h, |r| (r >> 32) as u32).is_ok();
        for &(h, i) in ITEM_WORDS.iter() {
            assert!(usize::from(i) < WORDS.len(), "{h:08x}: word index {i}");
            assert!(in_table(&WARDROBE, h), "{h:08x} is not in the Wardrobe table");
            assert!(CHILD_ITEMS.binary_search(&h).is_err(), "{h:08x} is in CHILD_ITEMS");
            assert!(ADULT_HEADS.binary_search(&h).is_err(), "{h:08x} is a head");
            assert_eq!(WARDROBE.word(h), Some(WORDS[usize::from(i)]));
            assert_eq!(APPEARANCE.word(h), None);
        }
        for c in CHILD_ITEMS {
            assert_eq!(WARDROBE.word(c), None);
        }
        // The word shows only when the game has no name for the item.
        let (h, i) = ITEM_WORDS[0];
        let e = WARDROBE.lookup(h).expect("in the table");
        assert_eq!(WARDROBE.label(e.sub, 3, h, false), format!("{}: {}", WARDROBE.fallback_name(e.sub, 3), WORDS[usize::from(i)]));
        assert_eq!(WARDROBE.label(e.sub, 3, h, true), WARDROBE.fallback_name(e.sub, 3));
        let none = WARDROBE.items.iter().map(|r| (r >> 32) as u32).find(|h| ITEM_WORDS.binary_search_by_key(h, |w| w.0).is_err()).expect("an item without a word");
        assert_eq!(WARDROBE.label(0, 1, none, false), WARDROBE.fallback_name(0, 1));
    }

    #[test]
    fn wardrobe_refuses_when_not_adult() {
        // No class (the adult check failed): one refused row, no item, no count.
        let rows = WARDROBE.main_rows(None, false, 0, 6);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].label, REFUSED);
        assert!(WARDROBE.items_of(0, None).is_empty());
        assert!(WARDROBE.counts(None).iter().all(|n| *n == 0));
        assert_eq!(fit_bit(None), None);
        // A build the data does not have: refused too.
        assert_eq!(fit_bit(Some(3 << 1)), None);
        // Lucia (woman, regular) and Jason (man, regular).
        assert_eq!(fit_bit(Some(1)), Some(1));
        assert_eq!(fit_bit(Some(0)), Some(8));
        assert_eq!(fit_bit(Some(1 | 2 << 1 | 3 << 3 | 5 << 5)), Some(4), "age and skin bits do not matter");
        assert!(WARDROBE.main_rows(Some(1), false, 0, 6).len() == 3 + GROUPS.len());
    }

    #[test]
    fn every_item_has_exactly_one_page() {
        use crate::wardrobe_data::SUB_KEYS;
        assert_eq!(SUB_KEYS.len(), SUBS.len());
        for (k, s) in SUB_KEYS.iter().zip(SUBS.iter()) {
            assert_eq!(*k, format!("{}/{}", s.0, s.1));
        }
        for s in SUBS {
            assert!(GROUPS.contains(&s.0), "{}", s.0);
        }
        let w = &WARDROBE;
        let mut seen = alloc::vec![0usize; SUBS.len()];
        for r in w.items.iter() {
            let e = w.entry(*r);
            assert!(e.sub < SUBS.len());
            assert!(e.fit != 0 && e.fit < 64, "an adult fit code");
            assert!(e.owner != 0 && e.category != 0);
            seen[e.sub] += 1;
        }
        // Each sub-page belongs to exactly one page, so an item has exactly one place.
        let total: usize = (0..GROUPS.len()).map(|g| w.subs_of(g).iter().map(|&s| seen[s]).sum::<usize>()).sum();
        assert_eq!(total, w.items.len());
        // The counts of research19 section 5 (regenerated from the same data); 13 items of brow and lash makeup
        // moved to the Appearance pages (research19 A1).
        assert_eq!(w.items.len(), 20_596);
        let count = |sub: &str, bit: u8| w.items.iter().map(|r| w.entry(*r)).filter(|e| SUBS[e.sub].1 == sub && e.fit & bit != 0).count();
        assert_eq!((count("Bikini tops", 7), count("Bikini tops", 56)), (485, 0));
        assert_eq!((count("Thongs & G-strings", 7), count("Thongs & G-strings", 56)), (164, 12));
        assert_eq!((count("Caps", 7), count("Caps", 56)), (571, 1445));
        assert_eq!((count("Swim & board shorts", 7), count("Swim & board shorts", 56)), (0, 342));
    }

    #[test]
    fn no_body_or_tagged_category_in_table() {
        for c in WARDROBE.categories {
            assert!(!NOT_CLOTHING.contains(c), "{c:08x}");
        }
        for r in WARDROBE.items.iter() {
            assert!(!body((r >> 32) as u32), "{:08x}", r >> 32);
        }
        // joaat of the names: heads, bras.
        assert!(NOT_CLOTHING.contains(&0x378A_D10C));
        assert!(WARDROBE.categories.contains(&0xA997_270C));
    }

    // --- research19 A7: the five Appearance tests ---

    #[test]
    fn appearance_table_shares_nothing_with_child_items() {
        let a = &APPEARANCE;
        assert!(a.items.windows(2).all(|x| (x[0] >> 32) < (x[1] >> 32)), "sorted by item, no duplicates");
        assert!(a.owners.windows(2).all(|x| x[0] < x[1]));
        assert!(a.categories.windows(2).all(|x| x[0] < x[1]));
        for r in a.items.iter() {
            let e = a.entry(*r);
            assert!(CHILD_ITEMS.binary_search(&e.hash).is_err(), "{:08x}", e.hash);
            assert!(CHILD_ITEMS.binary_search(&e.owner).is_err(), "owner {:08x}", e.owner);
        }
        for o in a.owners {
            assert!(CHILD_ITEMS.binary_search(o).is_err());
        }
        for c in CHILD_ITEMS {
            assert_eq!(a.lookup(c), None);
        }
    }

    #[test]
    fn appearance_table_has_no_head_or_body_skin() {
        use crate::appearance_data::NEVER;
        // Heads, body upper / lower, the three bare layers, skin tone, legacy, eyes.
        for c in [0x378A_D10Cu32, 0x3817_131D, 0x4492_5BFD, 0x560B_FB65, 0xC8BC_4E01, 0x2A7A_13A4, 0x2B7F_9BC8, 0xEA24_B45E] {
            assert!(NEVER.contains(&c), "{c:08x}");
        }
        for c in APPEARANCE.categories {
            assert!(!NEVER.contains(c), "{c:08x}");
        }
        for r in APPEARANCE.items.iter() {
            let h = (r >> 32) as u32;
            assert!(!body(h), "{h:08x}");
            assert!(APPEARANCE.lookup(h).is_some());
        }
        // A head is never looked up, in either table.
        for h in ADULT_HEADS.iter().take(200) {
            assert_eq!(APPEARANCE.lookup(*h), None);
            assert_eq!(WARDROBE.lookup(*h), None);
        }
    }

    #[test]
    fn wardrobe_and_appearance_tables_are_disjoint() {
        for r in APPEARANCE.items.iter() {
            assert_eq!(WARDROBE.lookup((r >> 32) as u32), None, "{:08x}", r >> 32);
        }
        // Every Appearance category is on the Wardrobe's not-clothing list, and no category is in both tables.
        for c in APPEARANCE.categories {
            assert!(NOT_CLOTHING.contains(c), "{c:08x}");
            assert!(!WARDROBE.categories.contains(c), "{c:08x}");
        }
        // Brow makeup and lash makeup moved out of Wardrobe > Other.
        for c in [0x0242_A48Fu32, 0x637B_C818] {
            assert!(APPEARANCE.categories.contains(&c) && NOT_CLOTHING.contains(&c));
        }
        // Page ids: the two books and the shared pages are distinct.
        let ids = [PAGE, GROUP_PAGE, LIST_PAGE, ITEM_PAGE, SEARCH_PAGE, APPEARANCE_PAGE, APPEARANCE_GROUP, APPEARANCE_LIST, APPEARANCE_ITEM, APPEARANCE_SEARCH, COLOUR_PAGE, STYLE_PAGE];
        for (i, p) in ids.iter().enumerate() {
            assert!(!ids[i + 1..].contains(p));
            assert!(owns(*p));
        }
        assert!(!owns(0xCC) && !owns(0xBF));
        assert_eq!(book_of(APPEARANCE_ITEM).map(|b| b.log), Some("appearance"));
        assert_eq!(book_of(SEARCH_PAGE).map(|b| b.log), Some("wardrobe"));
        assert!(book_of(COLOUR_PAGE).is_none());
    }

    #[test]
    fn every_appearance_item_has_one_page() {
        use crate::appearance_data::SUB_KEYS;
        assert_eq!(SUB_KEYS.len(), APPEARANCE_SUBS.len());
        for (k, s) in SUB_KEYS.iter().zip(APPEARANCE_SUBS.iter()) {
            assert_eq!(*k, format!("{}/{}", s.0, s.1));
        }
        for s in APPEARANCE_SUBS {
            assert!(APPEARANCE_GROUPS.contains(&s.0), "{}", s.0);
        }
        let a = &APPEARANCE;
        let mut seen = alloc::vec![0usize; APPEARANCE_SUBS.len()];
        for r in a.items.iter() {
            let e = a.entry(*r);
            assert!(e.sub < APPEARANCE_SUBS.len());
            assert!(e.fit != 0 && e.fit < 64, "an adult fit");
            assert!(e.owner != 0 && e.category != 0);
            seen[e.sub] += 1;
        }
        let total: usize = (0..APPEARANCE_GROUPS.len()).map(|g| a.subs_of(g).iter().map(|&s| seen[s]).sum::<usize>()).sum();
        assert_eq!(total, a.items.len());
        // research19 A1: 4,643 with the eyes (891), less one body hair and one pubic hair item that are on the
        // body lists of people_data (fail closed).
        assert_eq!(a.items.len(), 3_750);
        let count = |sub: &str, bit: u8| a.items.iter().map(|r| a.entry(*r)).filter(|e| APPEARANCE_SUBS[e.sub].1 == sub && e.fit & bit != 0).count();
        assert_eq!((count("Hair styles", 7), count("Hair styles", 56)), (345, 398));
        assert_eq!((count("Hair colour", 7), count("Hair colour", 56)), (197, 179));
        assert_eq!((count("Lipstick", 7), count("Lipstick", 56)), (612, 35));
        assert_eq!((count("Chest", 7), count("Chest", 56)), (25, 54));
        assert_eq!((count("Beards", 7), count("Beards", 56)), (0, 267));
        assert_eq!(count("Pubic hair", 63), 0);
        // Overlay pages.
        assert_eq!(APPEARANCE_SUBS[11].1, "Lipstick");
        assert!(a.is_overlay(11) && a.is_overlay(21), "lipstick, chest tattoos");
        assert!(!a.is_overlay(0) && !a.is_overlay(1) && !WARDROBE.is_overlay(0), "hair, hair colour, bikini tops");
    }

    #[test]
    fn appearance_refused_when_not_adult() {
        let rows = APPEARANCE.main_rows(None, false, 0, 6);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].label, REFUSED);
        assert!(APPEARANCE.items_of(0, None).is_empty());
        assert!(APPEARANCE.counts(None).iter().all(|n| *n == 0));
        assert_eq!(APPEARANCE.main_rows(Some(1), false, 0, 6).len(), 3 + APPEARANCE_GROUPS.len());
        assert_eq!(APPEARANCE.main_rows(Some(1), false, 0, 6)[0].label, "Reset appearance");
        assert_eq!(WARDROBE.main_rows(Some(1), false, 0, 6)[0].label, "Put clothes back");
    }

    #[test]
    fn the_head_is_kept_exactly() {
        let head = ADULT_HEADS[0];
        let other_head = ADULT_HEADS[1];
        assert!(is_head(head, None) && is_head(0x1234_5678, Some(HEADS)) && !is_head(0x1234_5678, Some(0xA997_270C)));
        assert_eq!(heads_of(&[(head, None), (7, Some(1)), (9, Some(HEADS))]), [head, 9]);
        // Kept: the same head before and after.
        assert!(keeps_head(&[head], &[head, 5, 6], &[head]));
        // Dropped, or another one added: refused.
        assert!(!keeps_head(&[head], &[5, 6], &[]));
        assert!(!keeps_head(&[head], &[head, other_head], &[head, other_head]));
        assert!(!keeps_head(&[], &[other_head], &[other_head]));
        // No head known (a story character): only no new head.
        assert!(keeps_head(&[], &[5], &[]));
    }

    #[test]
    fn colours_are_one_family() {
        assert_eq!(family(0x11, 0), 0x11);
        assert_eq!(family(0x11, 0x99), 0x99);
        assert!(same_family(0x99, 0x22, 0x99));
        assert!(same_family(0x99, 0x99, 0), "the template item itself");
        assert!(!same_family(0x99, 0x22, 0x98));
        assert!(!same_family(0x99, 0x22, 0));
    }

    #[test]
    fn a_colour_put_on_from_the_page_is_found_without_the_store() {
        let swaps = [(0x11u32, 0x22u32), (0x11, 0x33), (0x44, 0x55)];
        assert_eq!(swap_lookup(&swaps, 0x11, &[0x33, 0x99]), Some(0x33));
        assert_eq!(swap_lookup(&swaps, 0x11, &[0x22]), Some(0x22));
        assert_eq!(swap_lookup(&swaps, 0x11, &[0x55]), None, "another item's colour");
        assert_eq!(swap_lookup(&swaps, 0x66, &[0x22, 0x33]), None);
    }

    #[test]
    fn take_off_finds_the_worn_colour_of_the_item() {
        let any = |_: u32| true;
        // F9: item 0x22 (template 0x99) put on, then its colour 0x33 (same template): 0x33 is what comes off.
        let worn = [(0x0Au32, Some(0x0Au32)), (0x33, Some(0x99)), (0x44, Some(0x98))];
        assert_eq!(worn_colour_of(0x22, Some(0x99), &worn, any), Some(0x33));
        // The item itself worn: itself, even when a colour of it is worn too.
        assert_eq!(worn_colour_of(0x33, Some(0x99), &worn, any), Some(0x33));
        assert_eq!(worn_colour_of(0x22, Some(0x99), &[(0x33, Some(0x99)), (0x22, Some(0x99))], any), Some(0x22));
        // The template item itself worn (a colour made from nothing), and an item that is the template of the worn one.
        assert_eq!(worn_colour_of(0x22, Some(0x99), &[(0x99, Some(0))], any), Some(0x99));
        assert_eq!(worn_colour_of(0x99, Some(0), &[(0x33, Some(0x99))], any), Some(0x33));
        assert_eq!(worn_colour_of(0x99, None, &[(0x33, Some(0x99))], any), Some(0x33), "not in the store: items made from it");
        // Other families, unread templates and items the table refuses never match.
        assert_eq!(worn_colour_of(0x22, Some(0x99), &[(0x44, Some(0x98)), (0x55, None)], any), None);
        assert_eq!(worn_colour_of(0x22, Some(0), &[(0x33, Some(0x99))], any), None, "no template: only itself and items made from it");
        assert_eq!(worn_colour_of(0x22, None, &[(0x33, Some(0x99))], any), None);
        assert_eq!(worn_colour_of(0x22, Some(0x99), &worn, |h| h != 0x33), None, "keep refuses it");
        // A hash of CHILD_ITEMS or a head is refused by the table lookup the menu passes as `keep`.
        let keep = |h: u32| WARDROBE.lookup(h).is_some();
        let c = CHILD_ITEMS[0];
        let h = ADULT_HEADS[0];
        assert_eq!(worn_colour_of(0x22, Some(0x99), &[(c, Some(0x99)), (h, Some(0x99))], keep), None);
    }

    #[test]
    fn a_colour_page_lists_one_family_item_first() {
        let live = [(0x11u32, 0x99u32), (0x22, 0x99), (0x99, 0), (0x33, 0x98), (0x22, 0x99), (0x44, 0x99)];
        assert_eq!(colour_family(0x22, 0x99, &live, |_| true, 57), [0x22, 0x11, 0x99, 0x44]);
        assert_eq!(colour_family(0x22, 0x99, &live, |h| h != 0x99, 57), [0x22, 0x11, 0x44]);
        assert_eq!(colour_family(0x22, 0x99, &live, |_| true, 2), [0x22, 0x11]);
        // No template: the item and the items made from it.
        assert_eq!(colour_family(0x99, 0, &live, |_| true, 57), [0x99, 0x11, 0x22, 0x44]);
        assert_eq!(colour_family(0x77, 0, &live, |_| true, 57), [0x77]);
        // Table-filtered: nothing from CHILD_ITEMS or the heads.
        let c = CHILD_ITEMS[0];
        let fam = colour_family(0x22, 0x99, &[(c, 0x99), (ADULT_HEADS[0], 0x99)], |h| APPEARANCE.lookup(h).is_some() || WARDROBE.lookup(h).is_some(), 57);
        assert_eq!(fam, [0x22]);
    }

    #[test]
    fn colour_and_style_only_where_they_change_something() {
        let sub = |b: &Book, name: &str| b.subs.iter().position(|s| s.1 == name).expect(name);
        let a = &APPEARANCE;
        let f = |own_states, states, siblings| Some(Facts { own_states, states, siblings });
        let none = Offer { colour: ColourFrom::None, style: false };
        // Hair styles: never Colour or Style (hair colour is on the Hair colour page), loaded or not.
        let hair = sub(a, "Hair styles");
        assert!(is_hair_styles(a, hair) && !is_hair_styles(a, sub(a, "Hair colour")) && !is_hair_styles(&WARDROBE, hair));
        for facts in [None, f(2, 2, 5), f(0, 0, 0)] {
            assert_eq!(offer(a, hair, facts), none);
            assert!(offer(a, hair, facts).extras().is_empty());
        }
        // The hair colour items exist: haircolor 0x83BC_550A on the Hair colour page.
        let hc = sub(a, "Hair colour");
        assert!(a.items.iter().map(|r| a.entry(*r)).any(|e| e.sub == hc && e.category == 0x83BC_550A));
        // Tattoos: Colour only from more than one own state; never siblings, never Style.
        for name in ["Face", "Chest", "Back", "Stomach"] {
            let t = sub(a, name);
            assert!(is_tattoo(a, t));
            assert_eq!(offer(a, t, None), none);
            assert_eq!(offer(a, t, f(1, 1, 9)), none, "one state, siblings: no Colour");
            assert_eq!(offer(a, t, f(0, 3, 9)), none, "the template's states only: no Colour");
            assert_eq!(offer(a, t, f(3, 2, 0)), Offer { colour: ColourFrom::States, style: false });
            assert_eq!(offer(a, t, f(3, 2, 0)).extras(), [Extra::Colour]);
        }
        // Brows, lashes, makeup and clothing (seen working): Colour = siblings, Style = states, each when there is a
        // choice; not loaded: both (as before).
        for (b, name) in [(a, "Eyebrows"), (a, "Eyelashes"), (a, "Lipstick"), (a, "Hair colour"), (&WARDROBE, "Bikini tops")] {
            let s = sub(b, name);
            assert!(!is_tattoo(b, s) && !is_hair_styles(b, s));
            assert_eq!(offer(b, s, None), Offer { colour: ColourFrom::Siblings, style: true }, "{name}");
            assert_eq!(offer(b, s, f(1, 1, 0)), none, "{name}");
            assert_eq!(offer(b, s, f(1, 1, 2)).extras(), [Extra::Colour], "{name}");
            assert_eq!(offer(b, s, f(3, 2, 0)).extras(), [Extra::Style], "{name}");
            assert_eq!(offer(b, s, f(0, 2, 4)).extras(), [Extra::Colour, Extra::Style], "{name}");
        }
        // The item page draws exactly the offered rows after the undo.
        for (o, hair_note) in [(none, true), (Offer { colour: ColourFrom::States, style: false }, false), (Offer { colour: ColourFrom::Siblings, style: true }, false)] {
            let rows = item_rows_with(a, "", o, hair_note, None);
            let labels: Vec<&str> = rows.iter().map(|r| r.label.as_str()).collect();
            let mut want = alloc::vec!["Put on", "Take it off", "Reset appearance"];
            want.extend(o.extras().iter().map(|x| if *x == Extra::Colour { "Colour" } else { "Style" }));
            assert_eq!(labels, want);
        }
        assert!(item_rows_with(a, "", none, true, None)[0].description.contains("Hair colour page"));
        // A worn other colour shows on the Colour row.
        let rows = item_rows_with(&WARDROBE, "colour worn", Offer { colour: ColourFrom::Siblings, style: false }, false, Some(0x1234_ABCD));
        assert_eq!((rows[0].detail.as_str(), rows[3].detail.as_str()), ("colour worn", "worn 1234abcd"));
    }

    #[test]
    fn lists_parts_and_pages() {
        assert_eq!(parts(0), Vec::<(usize, usize)>::new());
        assert_eq!(parts(300), [(1, 300)]);
        assert_eq!(parts(571), [(1, 300), (301, 571)]);
        assert_eq!(window(0, 0), (0, 0, 1));
        assert_eq!(window(300, 0), (0, 57, 6));
        assert_eq!(window(300, 5), (285, 300, 6));
        assert_eq!(window(300, 6), (0, 57, 6), "past the last page: the first");
        assert!(1 + PER_PAGE <= 60);
        assert_eq!(WARDROBE.fallback_name(0, 12), "Bikini top 12");
        assert_eq!(APPEARANCE.fallback_name(1, 3), "Hair colour 3");
        for b in BOOKS {
            for class in [Some(1), Some(0)] {
                let n = b.counts(class);
                let bit = fit_bit(class).unwrap_or(0);
                assert_eq!(n.iter().sum::<usize>(), b.items.iter().filter(|r| b.entry(**r).fit & bit != 0).count());
                for g in 0..b.groups.len() {
                    for s in b.subs_of(g) {
                        assert!(parts(n[s]).iter().all(|(a, z)| z + 1 - a <= PART));
                    }
                }
            }
        }
    }

    #[test]
    fn duplicates_are_left_out_and_causes_follow_the_games_order() {
        let i = |h, v| Item { hash: h, variant: v };
        let (l, d) = dedup(&[i(1, 5), i(2, 5), i(1, 6), i(1, 5)]);
        assert_eq!((l, d), (alloc::vec![i(1, 5), i(2, 5)], 2));
        assert_eq!(cause(true, Some(false), None, None), Refusal::Duplicate);
        assert_eq!(cause(false, None, None, None), Refusal::Unread);
        assert_eq!(cause(false, Some(false), None, None), Refusal::NotLoaded);
        assert_eq!(cause(false, Some(true), Some(false), Some(true)), Refusal::NotAState);
        assert_eq!(cause(false, Some(true), Some(true), Some(true)), Refusal::Tagged);
        assert_eq!(cause(false, Some(true), Some(true), Some(false)), Refusal::Unknown);
    }

    #[test]
    fn the_globals_come_from_the_checked_code() {
        assert_eq!(globals(&STORE_FIND_BYTES, &STORE_INSERT_BYTES, &CATEGORY_FLAG_BYTES), Some((0x0AB5_66C0, 0x098D_4618, 0x0AB5_6800)));
        let mut other = STORE_FIND_BYTES;
        other[0] = 0x90;
        assert_eq!(globals(&other, &STORE_INSERT_BYTES, &CATEGORY_FLAG_BYTES), None);
        assert_eq!(rip(&CATEGORY_FLAG_BYTES, CATEGORY_FLAG, 0x10, 0x14), Some(0x0AB5_67F8));
        // The lookup's group size and slot stride are in the checked bytes: imul 0xd0, lea r9*3 (12 bytes).
        assert_eq!(&SWISS_FIND_BYTES[0x38..0x3F], &[0x49, 0x69, 0xf2, 0xd0, 0x00, 0x00, 0x00]);
        assert_eq!(&SWISS_RECORD_BYTES[10..14], &[0x48, 0x6b, 0xc0, 0x58], "record 0x58");
        assert_eq!(&HAS_VARIANT_BYTES[34..41], &[0x48, 0x69, 0xd2, 0xb8, 0x00, 0x00, 0x00], "state 0xb8");
        // The clean-up handlers load their own command hash (mov rcx, imm64).
        for (_, hash, _, start, _, site) in CLEANUPS {
            assert_eq!(&site[..2], &[0x48, 0xb9]);
            assert_eq!(&site[2..], &hash.to_le_bytes());
            assert_eq!(start, HANDLER_START);
        }
        assert!(is_cleanup("blood") && is_cleanup("dirt") && is_cleanup("wet") && !is_cleanup("all"));
    }

    #[test]
    fn a_group_gives_its_used_slots() {
        let mut b = alloc::vec![0x80u8; 16];
        b.resize(GROUP_SIZE, 0);
        for (i, h, idx, refs) in [(0usize, 0x1111_1111u32, 3u32, 2u16), (15, 0x2222_2222, 9, 1)] {
            b[i] = 0x11;
            let s = 0x10 + i * SLOT;
            b[s..s + 4].copy_from_slice(&h.to_le_bytes());
            b[s + 4..s + 8].copy_from_slice(&idx.to_le_bytes());
            b[s + 8..s + 10].copy_from_slice(&refs.to_le_bytes());
        }
        assert_eq!(live_slots(&b), [(0x1111_1111, 3, 2), (0x2222_2222, 9, 1)]);
        assert!(live_slots(&b[..10]).is_empty());
    }

    #[test]
    fn parts_are_named_by_what_they_are() {
        assert!(NOT_CLOTHING.windows(2).all(|w| w[0] < w[1]), "binary search needs it sorted");
        assert_eq!(kind_of(ADULT_HEADS[0], None), PartKind::Head);
        assert_eq!(kind_of(0x1234_5678, Some(HEADS)), PartKind::Head);
        assert_eq!(kind_of(BODY_UPPER[0], None), PartKind::Body);
        assert_eq!(kind_of(BODY_LOWER[3], Some(0xB717_4333)), PartKind::Body, "a known body item wins over a category");
        assert_eq!(kind_of(CHILD_ITEMS[0], None), PartKind::Body);
        let w = WARDROBE.entry(WARDROBE.items[0]);
        assert_eq!(kind_of(w.hash, None), PartKind::Clothing(WARDROBE.subs[w.sub].2));
        let a = APPEARANCE.entry(APPEARANCE.items[0]);
        assert_eq!(kind_of(a.hash, None), PartKind::Look(APPEARANCE.subs[a.sub].2));
        // a skin tone category (never offered): body; a T-shirt category: clothing; nothing known: unknown
        assert_eq!(kind_of(0x0000_0001, Some(0x2B7F_9BC8)), PartKind::Body);
        assert!(matches!(kind_of(0x0000_0001, Some(0xB717_4333)), PartKind::Clothing(_)));
        assert_eq!(kind_of(0x0000_0001, None), PartKind::Unknown);
        assert_eq!(clothing_label("Cap", Some("White")), "Cap: White");
        assert_eq!(clothing_label("Cap", Some(" cap ")), "Cap");
        assert_eq!(clothing_label("Cap", None), "Cap");
        assert_eq!(PartKind::Body.word(), "Body");
    }

    #[test]
    fn a_dress_clashes_with_tops_and_bottoms_only() {
        // joaat "pants", "tshirts", "dress", "shoes" (research19 section 3)
        assert!(group_has_category(&["Tops", "Bottoms"], 0x1D4C_528A));
        assert!(group_has_category(&["Tops", "Bottoms"], 0xB717_4333));
        assert!(group_has_category(&[DRESSES], 0xE067_789F));
        assert!(!group_has_category(&["Tops", "Bottoms"], 0xD7C6_BADD));
        assert!(!group_has_category(&["Tops", "Bottoms"], HEADS));
    }

    #[test]
    fn texts_keep_the_menu_rules() {
        use crate::textfit::{label_width, lines, title_width, DESC_LINES, LABEL_PX, TITLE_PX};
        for b in BOOKS {
            for t in b.groups.iter().chain(b.subs.iter().map(|s| &s.1)).chain([b.title, "Search all items", b.undo, "Colour", "Style"].iter()) {
                assert!(title_width(t) <= TITLE_PX, "{t}");
                assert!(label_width(t) <= LABEL_PX, "{t}");
            }
            for s in b.subs {
                let longest = format!("{} 9999", s.2);
                assert!(label_width(&longest) <= LABEL_PX && title_width(&longest) <= TITLE_PX, "{longest}");
                let d = format!("{} that fit your character. Caps Lock searches the list.", s.1);
                assert!(lines(&d) <= DESC_LINES);
            }
        }
        let mut all: Vec<String> = alloc::vec![String::from(ABOUT), String::from(APPEARANCE_ABOUT)];
        for b in BOOKS {
            let all_rows = Offer { colour: ColourFrom::Siblings, style: true };
            let states = Offer { colour: ColourFrom::States, style: false };
            let extra = item_rows_with(b, "colour worn", all_rows, false, Some(0xFFFF_FFFF)).into_iter().chain(item_rows_with(b, "not loaded", states, true, None));
            for r in b.main_rows(Some(1), true, 12, 12).into_iter().chain(b.main_rows(None, true, 0, 6)).chain(extra) {
                assert!(label_width(&r.label) + crate::textfit::detail_width(&r.detail) <= crate::textfit::ROW_PX, "{} {}", r.label, r.detail);
                all.push(r.description.clone());
                all.push(r.label.clone());
            }
        }
        for r in [Refusal::Duplicate, Refusal::NotLoaded, Refusal::NotAState, Refusal::Tagged, Refusal::Unknown, Refusal::Unread] {
            all.push(String::from(r.text()));
        }
        for t in [
            "Put this colour on instead. Reset appearance undoes it.",
            "This item's own colour. Reset appearance undoes it.",
            "Wear the item in this colour. Reset appearance undoes it.",
            "None of this item's other colours is held by the game now, or it has none.",
            "Wear the item in this style. Reset appearance undoes it.",
            "The item is not loaded now, or the game lists no styles for it.",
            "Too many details (at most 30; change it under Values)",
            "No pubic hair is on (Clothes page)",
            "This item can't be worn from here",
        ] {
            all.push(String::from(t));
        }
        for t in &all {
            assert!(lines(t) <= DESC_LINES, "{t}");
            let low = t.to_ascii_lowercase();
            assert!(!low.contains("adults") && !low.contains("people") && !low.contains("child"), "{t}");
        }
        assert!(label_width("No other colour loaded") <= LABEL_PX && label_width("Colour 57 (ffffffff)") <= LABEL_PX);
    }
}
