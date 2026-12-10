# Ultimate Edition, pre-order content and GTA+ (C3ULTIMATE, C3OWNED)

What gates the content of the title's two add-ons, and how a user who owns them gets it. Code:
`larp-hle` `modules/xstore.rs` (`owned_ids`), `settings.rs` (`load`, `set_owned_addons`),
`apps/larp` `play.rs` (`ask_owned`), `gtaplus.rs`.

## What gates it

- The title asks the store for two durable licences at the start of play:
  `XStoreAcquireLicenseForDurablesAsync` with store ids `9PN4LLBR8RCH` and `9PLVSSH8849X`. The ids
  are not in the executable: they come from data, through the title's store task
  (image+0x3db5980 asks, wrapper image+0x55e2658; image+0x3db57a0 takes the result, wrapper
  image+0x55e26e8).
- The task keeps the licence only when the result is a success, the handle is not null and
  `XStoreIsLicenseValid` says true (ghidra, image+0x3db57a0). So the store's answer is all it
  takes: nothing in the title is patched.
- Which is which: the Ultimate Edition Upgrade is `9PN4LLBR8RCH`, the Vintage Vice City Pack
  (pre-order) `9PLVSSH8849X`. From the user and other builds' users (2026-12-10), not from the
  store's catalog.
- With the licence, the title's own compiled scripts give the content, much of it as the story
  goes on.

## Naming what you own

- `owned_addons` in `settings.ini`, section `[game]`: store ids separated by commas, small or
  capital letters. `LARP_OWNED` wins over it. Read once, at the start; not in the F10 menu.

      [game]
      owned_addons = 9pn4llbr8rch, 9plvssh8849x, gtaplus

- `larp.exe` with no arguments asks for each add-on at the first start and writes the line
  ([release.md](release.md) "No arguments"); No is the answer until the user says yes.
- It is for add-ons the user bought on their console account. `default`, also in a new file:
  none. larp grants nothing by pattern or to every id asked; a word that
  is neither a store id (12 letters and digits) nor `gtaplus` is warned about and ignored.

## GTA+

- `gtaplus` (or `gta+`) in the same line, for a subscription that runs on the user's own account:
  take it out when it ends.
- The title keeps a membership record a user (title 0x149890fa0, 0x88 bytes): +0x30 the state (2:
  known), +0x10 it runs, +0x18 and +0x20 since and until when, +0x28 it was received. Rockstar's
  service fills it; the build is offline, so it stays unknown.
- Four functions read it for everyone else (ghidra): 0x1419cf6b0 (does it run), 0x145903020 (the
  state), 0x143dd5ab0 (the period), 0x1457fa5e0 (was it received). `gtaplus.rs` answers these, only
  with the word given: running, known, until 30 days from now, received. No record is written and
  nothing is sent.
- The title's GTA+ licence 0x24fbbfb7 comes of it: its provider 0x1419cf670 says "unknown" until the
  record was received, then "held" if the membership runs.
- The boosts have one switch, "GTA+ Boosts" (the title's Settings, Account), profile setting 0x4b0. The
  title puts it on when the profile has none (0x141b16440), so it is on until the player turns it off;
  larp leaves it alone. They work while the switch is on and the story has item 0x1bad7d5 unlocked
  (0x1415a7cf0, 0x1415a7d20).
- The title then writes the end into the save's profile (0x1440ec4b0, setting 0x4b1), and takes it out
  again once it knows the membership ended.
- What the single-player game gives for it: at least the Annis Venturas BLVD Elegy, in the Scooter
  Bros app (text `ft_gta_plus_garage`). GTA Online's benefits are the service's: not covered.

## The log

- "store: add-ons the user owns owned=[..] from=owned_addons" at the first licence asked;
- "store: durable licence asked store_id=.. owned=true|false", once an id;
- "gta+: the user's membership .." when placed, then "gta+: the title asked .." once a question;
- "gta+: the title's switch "GTA+ Boosts" on=.." and "gta+: the boosts' unlock in the story
  unlocked=..", first and at each change: both true, the boosts work.

## The trainer

The trainer's "Ultimate Edition" switch and content page (three base weapons given at each start,
five vehicles matched by name) were removed on 2026-12-10: the title gives the real content.
Weapons it gave before stay in the saves. Its other pages still spawn any vehicle or weapon.
