# Keep the radio station: the player's pick in every vehicle they drive next (C3LIGHT)

`Addons/keep-station` (`larp-keep-station`). F10, Addons, "Keep the radio station"; on by default, and its switch counts at once.

## What the title does

- Every vehicle has a radio of its own. Which station it is on comes from chance and the vehicle's kind, from a stored record (a car
  of the garage) or from a mission. The player's last station never goes along: in the user's play of 2026-12-28 they left a car on
  station 35, the next one was on 31, and it took 21 presses to get back.
- The title can carry it over (`FUN_140ad8590`, `0x140ad87a5`), but only while its audio flag 5, `ForceSeamlessRadioSwitch`, is set.
  No script sets it, and it would not do: the station it carries (`+0xF60` of the radio manager) is written anew each frame and is
  gone after one frame on foot. So this is the title's own behaviour, on the console too.

## What the add-on does

- **Learns the pick.** Once a frame, while the player drives, it reads who asked for the station and the on/off that count now. The
  player's own (the wheel, next and previous, which go through the wheel) come in a name the manager keeps for them, `+0xF54`.
  Nothing else is learned: the title's own switching off as they get out comes in nobody's name, a mission's in one of its own.
  One exception: a podcast that is over is switched off by the title with the player's own request (script `gamemodes`), so "off"
  while a podcast plays counts as nothing picked, and the next vehicle has its own station.
- **Asks for it in the next vehicle**, in the frame the player becomes its driver and its radio is there: with the very request the
  wheel makes, and once. Straight from car to car, after a walk, in one that was driven before, and in the first one of the next session.
  "Radio off" goes along in the same way.
- **Leaves alone**: a vehicle whose station somebody else holds with a pick's weight or more (a mission); a radio that a mission
  has switched off stays off and only gets the station; taxis and the passenger's seat; vehicles without a radio; and all of them while
  nothing was picked. A mission that asks later wins, as it does over the wheel.
- **A station that is not there** this time (Spotify's, switched off or signed out) is not asked for and stays chosen. F10 looks each
  frame and says "... is not there now" for as long, on foot too, in place of "Next car: ...".
- **While the engine is off** the title holds the radio off with more weight than any pick. The request waits behind that.
- One choice for both characters. A podcast goes along as its station, not at the place it was at. A car of the garage gets the
  player's pick too, not the station it was left on.
- **The switch.** Off: from that moment the title is asked for nothing; the vehicle the player sits in stays as it is, the next one has
  its own station. On again: the vehicle they sit in is left alone, what they picked in it counts, the next one gets it.

## What is kept

`keep-station.ini` beside `settings.ini`: `station` (the hash of its name, the same in every session), `name` (for the menu, before the
title has its texts), `radio` (`on`, `off`), `wheel` (the wheel showed it when it was picked). A thread of the add-on's own writes it,
a second after the last pick and never from the hook. A file that makes no sense is as if there were none.

## In the title's code

Offsets in 1.0.2.1; `src/title.rs` has the first bytes of each, and other bytes keep the add-on out.

| Where | What |
|---|---|
| `+0xad8590` `(manager)`, hooked | the radio manager's update, the first call of the audio's update; the radios' own comes later in it, so a request made after it counts in the same frame |
| `+0x643e10` `(vehicle, drives, make)` | the vehicle's radio, only for its driver |
| `+0x5123680` `(vehicle)` | whether it has one |
| `+0x9c9040` `(manager, name)` | the station of a name; Spotify's hook stands in it, for its own |
| `+0x14e4fc0` `(radio, request)` | what the wheel's request ends in: 0x40 bytes, priority 8 |
| `+0x10fbf80` `(id, empty if missing)` | the title's text of a station's name, asked for once a station |
| `+0xabbef40` | the title's game clock in milliseconds ([display.md](display.md)), which every request is stamped with |

- **Manager**: `+0xF90` the vehicle, `+0xFFF` the player drives it, `+0xF54` the name of the player's picks, `+0xF68` a second stored
  station, which a request to a radio that is off gives way to once. Nothing was found that sets it; the log counts it.
- **Radio**: `+0x1C0` its station, `+0x3D7` on. Of all who ask, the one with the highest priority counts, among equals the newest:
  the station's at `+0x1D0`, its time, owner and priority after it, the switch's at `+0x200`; everyone's at `+0x298` and `+0x2B8`.
- **Memory** is read through the system (`larp_controls` `read_memory`), so a vehicle that is gone costs a frame and not the game.

## In the log

```text
keep-station: chosen 31 "<name>"
keep-station: car d3e3cce2: own 12 "<name>", chosen 31 "<name>": sent
keep-station: car d3e3cce2: plays 31 "<name>", on: kept
keep-station: on, 300 frames, picks 1, chosen "<name>"; cars 4: carried 2, left to a mission 1, nothing chosen 1, station gone 0,
  alternate 0, switched on in it 0; of the carried: kept 2, not kept 0, changed 0, unchecked 0, waiting 0; stored first 0;
  last car: before 12 "<name>", now 31 "<name>", on; check ok
```

- `left (<why>)` in place of `sent`: `nothing chosen`, `a mission has it`, `that station is not there this time`, `alternate`,
  `switched on in it`.
- Two seconds after a request the radio is looked at: `kept` is the same station by name and the radio on (or off, if that was
  picked). `not kept` says who asked for another since; with nobody it is a WARN, a fault of ours. A radio that is held off is waited for.
- The last line comes every 5 s while the title updates its radios and the switch is on. `check ok`: the vehicles add up to those
  carried and left, and those carried to what became of them.

## In a test run

- `LARP_KEEP_STATION=0` or `1` for one run. `LARP_KEEP_STATION_ALTERNATE=1`: every second vehicle that would get the station is left
  as the title has it (`left (alternate)`), so that one run shows the fault and the fix by turns.
- A pick made in a run is written to the data folder of that run, and the first car gets what the file has. For "nothing chosen" in
  the first car, a run needs a data folder without `keep-station.ini`.
- Tests: `cargo test -p larp-keep-station`. They play on a made-up title (`src/made_up.rs`) whose memory is laid out as the title's;
  one compares every place with the executable.
