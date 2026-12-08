# Ultimate Edition benefits (C3ULTIMATE)

What "Ultimate" means for this title and the trainer, what gates each benefit, and what a run's
log names. Code: `zrox/mods/trainer/src/lab_ultimate.rs`, `larp-hle` `modules/xstore.rs`.

## What gates the title's benefits

- The title asks the store for two durable licences at the start of play:
  `XStoreAcquireLicenseForDurablesAsync` with store ids `9PN4LLBR8RCH` and `9PLVSSH8849X`
  (run play: "store: durable licence asked ... owned=false" at 77 s). The ids are not in the
  executable. They come from data, through the title's store task (image+0x3db5980 and
  image+0x3db57a0, wrappers image+0x55e2658 and image+0x55e26e8).
- `xstore.rs` names `9PN4LLBR8RCH` as the Ultimate Edition Upgrade (unverified).
  `9PLVSSH8849X` is not identified.
- The title's reward script (compiled, in script.rpf) grants the Ultimate rewards when the
  licence is valid. The text tables name them (`lab_ultimate.rs`): three weapons, five vehicles,
  and salon hairstyles and tattoos.
- larp answers a durable licence as valid only for an id in `LARP_OWNED` (ids separated by commas,
  for add-ons the user owns on their console account). Unset, nothing is owned. larp does not
  grant licences the user has not bought: unlocking the add-on itself means setting
  `LARP_OWNED=9PN4LLBR8RCH` for an account that owns it.

## What the trainer gives (on by default)

- The "Ultimate Edition" switch (Skip page, remembered as `sw.ultimate_edition`, on unless the
  player turned it off) gives the three weapons at each start, with 500 rounds each. They are
  resolved by name from the title's own weapon list, first match: "pistol" (Pistol),
  "magnum" then "revolver" (Duke Mustang .357; this build has no weapon named magnum, so the .44
  is a stand-in), "smg" (AdB PD-90). The special finishes are the base weapons' skins and are
  not applied.
- The give lifts the carry limit first, as the menu's F6 give does (`make_room`: "Carry every
  weapon" goes on). At the start the inventory refuses every give ("the game refused: the
  inventory did not take the weapon", 0.2 s after the trainer is in play, run c3hdr-off3). Each
  refused weapon is given again every 2 s, for a minute at most. In c3hdr-off3 the first retry
  (2.2 s) gave all three. Before this, the start's gives failed silently, and the log still said
  "weapons given".
- The five vehicles can be spawned from Skip > Ultimate Edition content (one row each, or Spawn
  all). The '72 Schyster Deviant is the confirmed model (name label 0x4C3FFF49). The others are
  the best match by name: kit car, phoenix, coquette, journey.
- The trainer does not give the salon hairstyles and tattoos. Only the title's reward script
  gives them, with the licence.

## The log

At the start, with the switch on, `restore`:
- "ultimate: weapon given: <row> = <weapon> (500 rounds)" for each weapon, or "not given: <row> =
  <weapon>: <the game's error>", or "not found in this build"; then from the retries "N more
  weapon(s) given on retry K", and "every weapon found is given (3 of 3)" or "still not given";
- "ultimate: vehicle available (Skip > Ultimate Edition content): <row> = <model>" for each
  vehicle ("not found in this build" otherwise);
- one line on the salon items and the licence;
- "ultimate: weapons given (on by default): N of 3 weapons given, M of 5 vehicles available" (N
  counts the first try; the retries follow).

With the switch off: "ultimate: off (the player turned it off); nothing given".

Run c3hdr-off3: 3 of 3 weapons given on the first retry; 5 of 5 vehicles resolved (Schyster '72
Deviant, Reynolds Kit Car, Imponte '77 Phoenix, Invetero Coquette, Osprey '78 Journey). Not
checked in that run: spawning each vehicle from the menu.
