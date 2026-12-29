# What the player owns: Ultimate Edition, pre-order pack, GTA+ (C3ULTIMATE, C3OWNED, C3MENU3)

What gates the content of the title's two add-ons and of GTA+, how a player who owns them gets it, and how a switch counts
while the game runs. Code: `Addons/owned/` (`addon.rs` the switches, `content.rs` the title's content manager, `gtaplus.rs`
the membership), `larp-hle` `modules/xstore.rs` (`set_owned`, the store's answer). Addresses are 1.0.2.1's.

## The switches

- F10, tab Addons, under "What you own": Ultimate Edition, Vintage Vice City Pack, GTA+. Each is an add-on like the others
  ([addons.md](addons.md)): `addon_ultimate_edition`, `addon_vintage_vice_city` and `addon_gta_plus` in `settings.ini`, or for
  one run `LARP_ULTIMATE_EDITION`, `LARP_VINTAGE_VICE_CITY` and `LARP_GTA_PLUS` (`0`, `1`).
- **Off until the player switches them on, for what they have on their own console account.** larp grants nothing by pattern
  or to every id asked, and asks no service.
- `owned_addons`, the line older versions asked for at the first start (store ids and `gtaplus` between commas), counts until
  a switch is used, and is not written any more.
- **Switched off, the title takes a pack's content out of the story again**, in the running game and out of a save it loads
  ("What a switch gives and takes"). GTA+ off takes only the boosts' unlock.

## What gates the two packs

- The title asks the store for two durable licences as play begins: `XStoreAcquireLicenseForDurablesAsync` with
  `9PN4LLBR8RCH` and `9PLVSSH8849X`. The ids come from data, through the title's store task (image+0x3db5980 asks, wrapper
  image+0x55e2658; image+0x3db57a0 takes the result, wrapper image+0x55e26e8).
- The task keeps the licence only when the result is a success, the handle is not null and `XStoreIsLicenseValid` says true
  (image+0x3db57a0). The store's answer is all it takes: nothing in the title is patched.
- The Ultimate Edition Upgrade is `9PN4LLBR8RCH`, the Vintage Vice City Pack (pre-order) `9PLVSSH8849X`: from the user and
  other builds' users (2026-12-10), not from the store's catalog.
- With the licence, the title's own compiled scripts give the content, much of it as the story goes on.

## What a switch gives and takes

- The title's table `levels.rpf/levels/americas/licenseawards/licenseawards.zmt` ties a licence to an unlock and two awards. One gives
  as the licence comes, the other takes all it names away as it goes: each of its entries says "off".

| Licence | Unlock | Awards (items): gives, takes |
|---|---|---|
| GTA+ 0x03db484e | 0x01bad7d5 | 0xdb95df16, 0x9a14ea5d |
| Vintage Vice City 0x2451f726 | 0x8afa2756 | 0x612037f0 (20), 0x90ee1cd2 (18) |
| Ultimate Edition 0x69e0b8df | 0xb8b5876a | 0x001414a1 (324), 0x370622cb (319) |

- Measured on one save, by the title's own answers for every item (unlocked, owned; runs c3gtap1 to c3gtap5):

| | Ultimate, of 324 | Vintage, of 20 |
|---|---|---|
| started with the switch on | 296 | 3 |
| switched off, or started with it off | 4 | 0 |
| switched on again, by the title alone (after 5 s and after 45 s) | 295 | 1 |
| switched on again, with `again.rs` | 296 | 3 |

- **What the title leaves out as a pack comes back:** the Vintage pack's garage 0x58aa0cbe with its mark 0x82398b06, and item
  0x31747345. The taking award names them too, but another award gave them: the garage's is 0x0ac23631, a step of the story for each
  of the two characters; the item came back by 0xe3a29974, which names 25,015 things (what gave that to the save is not known).
  The giving award has them under conditions that do not hold then.
- **`again.rs` gives them back.** A save counts the awards each character was given (inventory +0x500 groups, +0x504 how many,
  +0x508 the table; the title asks it at 0x1401e8110). Sixty frames after a pack came on, or after that number changed (a step of
  the story, another save loaded), each thing the taking award names that is locked, and that another given award unlocks, is given
  again by the title's own steps for an award (0x142ece1f0): 0x140609a20 makes the change, under the title's conditions,
  0x14093e830 sets it without a word on the screen. The pack's own giving award is left out: what waits for its place in the
  story still does. No other award of the title takes a pack's thing away (all 2,388 read), so this never works against one.
  A save without such an award gets nothing: read in the code, no such save was tried.
- Missing with the switches on: of the Vintage pack 17, of which 15 are in award 0xef8feb56, which the scripts give once 0x688d55f4
  is unlocked; the others are its car (0x381809f8) and 0x25f58e12. Of the Ultimate 28, of which 14 are in 0x45e4a74f, given once
  0xd0107523 is. Neither was unlocked in that save; that they come later in the story is read in the scripts, not seen.

## While the game runs

- **The content manager** is at `*(title+0x99aa6b8) + 0x20` (0x1403744e0): how many providers at +4, the providers at +8 (GTA+,
  another, the store's, whose table of functions is title+0x6301060). It is updated each frame (0x1409dd860).
- **The store's provider** asks for both durables again when its byte +0x6e0 is 1 (0x140dcb910); the title sets it itself after a
  sign-in and when the console wakes (0x142929ac0). Each answer goes to 0x14292ad60, in both directions: content gained or
  lost is announced, and the manager's +0xe4 is set to 1.
- **+0xe4 at 1** has the next update compare every pack with what it was allowed before (0x1409ddaf0, 0x14292c560). It
  announces what came, never what went.
- **GTA+'s provider** says to 0x14292ad60 that its licence came (3) or went (2) when the record changes (0x14292ab90): what
  went is unmounted, and the owned flags are made again. The record never changes here, so `gtaplus.rs` hooks the manager's
  update and says it there, on the title's own thread, after a switch.
- For the store, `content.rs` sets +0x6e0 as the title does, again every half second until the answer is the switch's. The
  code at 0x14292c530 (which holds the manager's address), 0x142929ac0, 0x14292ad60 and at each hook is compared first; on
  another build the add-ons stay out.
- The provider keeps what the store said in a table (+0x1b0 how many groups of 16, +0x1c0 where; each entry 0x50 bytes, the id
  at +0x10, 1 held or 2 not at +0x4d). From it comes the state in the menu: "The game has it", "Given once the game asks for
  it" (before play begins), "The game is taking it over", and "Not taken over yet" (with a WARN) after 10 s; it still counts
  when the title takes it, and at the next start at the latest.

## GTA+

- For a membership that runs on the user's own account: to be switched off when it ends.
- The title keeps a membership record a user (title 0x149890fa0, 0x88 bytes): +0x30 the state (2: known), +0x10 it runs, +0x18 and
  +0x20 since and until when, +0x28 it was received. Rockstar's service fills it; the build is offline, so it stays unknown.
- Four functions read it for everyone else: 0x1419cf6b0 (does it run), 0x145903020 (the state), 0x143dd5ab0 (the period),
  0x1457fa5e0 (was it received). `gtaplus.rs` hooks them, on or off, and answers by the switch:

| The switch | Answered |
|---|---|
| never on in this run | the title's own functions |
| on | known, received, runs, until 30 days from now |
| off after it was on | known, received, ended |

  No record is written and nothing is sent.
- The title's GTA+ licence 0x24fbbfb7 comes of it: its provider 0x1419cf670 says "unknown" until the record was received, then
  "held" if the membership runs.
- The boosts have one switch, "GTA+ Boosts" (the title's Settings, Account), profile setting 0x4b0. The title puts it on when
  the profile has none (0x141b16440), so it is on until the player turns it off; larp leaves it alone. They work while the
  switch is on and the story has item 0x1bad7d5 unlocked (0x1415a7cf0, 0x1415a7d20).
- The title writes the end into the save's profile (0x1440ec4b0, setting 0x4b1), and takes it out again, with one message, at
  the story's next load in a run in which the membership ended. Ended and quit, it stays; only that function and 0x141c09640
  read it.
- What the single-player game gives for it, all by the unlocks 0x01bad7d5 (the membership) and 0x4746fc61 (the title's own switch):
  - **Prices**, measured with the title's own pricing over its whole list (25,038 prices, c3gtap1): 22,949 are a tenth lower with
    GTA+ on, three rentals cost nothing (0x18e65c3d, 0xa7c66b2d, 0xf1674ce8), the rest are as listed.
  - **Car sales** +10 % (tunable 0x4957006f, 0.1), free public transport and the RydeMe tier: read in the scripts, not seen in play.
  - **The garage** 0xfdc63d86 with the Elegy: available in that save with GTA+ on and off, so by the story, not the membership. Its
    door at -670.5, 1385.5 stayed shut on foot and by car: the claim is not seen yet.
  - GTA Online's benefits are the service's: not covered.

## The log

- `addon          Ultimate Edition: on, ...`, one line each at the start, as for every add-on;
- `store: durable licence asked store_id=.. owned=true|false`, first for each id and when the answer is another;
- `owned: <name> switched on|off: the title took it over after N ms`; a WARN if it has not after 10 s;
- `gta+: the title asked ..: answered as a membership that runs|ended`, first for each question and at a change;
- `gta+: the title's switch "GTA+ Boosts" on=..` and `gta+: the boosts' unlock in the story unlocked=..`, first and at each
  change: both true, the boosts work;
- `owned: <pack>: N things that this save was given before are back: <thing> of award <award>, ..`, a second or two after a pack
  came on, if there were any;
- `gta+: the story's benefits are on|off` with both unlocks, at each change. With `LARP_GTA_PLUS_CHECK=1` (a check, it costs a long
  frame at each switch) also `gta+ prices, benefits on|off: ..`, the whole price list by dealing and rule, and `gta+ rentals: ..`.

## The trainer

The trainer's "Ultimate Edition" switch and content page were removed on 2026-12-10: the title gives the real content. Weapons it
gave before stay in the saves. Its other pages still spawn any vehicle or weapon.
