# Faults that the title's later updates fixed (C3TU)

The title here is 1.0.2.1. Rockstar's notes for the updates after it (930.087.001 and the one before, on their support site) name
faults this build still has. Their files are not known to us, so each change here is ours: the fault is found in the title's own
scripts or code, and only what the code shows is changed. `larp-hle` `titleupdate.rs` (the table of script changes), `scriptfix.rs`
(how a script is changed), `weatherfix.rs` (the weather).

- `LARP_TITLE_UPDATE=0`: none of it. Another build of the title: none of it, with a WARN.
- A note names a symptom, never a cause. That ours is the fault behind the note is inferred each time; that the title has the fault is
  read from its code, and where a run shows it, that is said.

## How a script is changed

- The title's scripts are bytecode, loaded by `FUN_143e091c0(program, reader)`; its one call (title+0x2994acf) is hooked. Once a program
  is in memory, a program of the table (its hash and its code's length) has the checksum of each site compared, then the sites are
  written. One site that differs: nothing of that fix is written, with a WARN. The first load says `<what>: <program> changed at N places`.
- An instruction is a word (its number, scrambled) and its operands (scrambled by their place in the instruction, not in the
  program). A native's call holds the handler's offset in the image, so a script can call a function of ours: `Ins::Ours` goes
  through a jump placed near the title.
- New code is shorter than its site or as long: the rest is jumped over. It may move the title's own instructions (`Ins::Title`: a place in
  the same program), so that none of the title's code stands in the source.
- A field of a script's object is read at the reference + its place + 8.

## The weather

A script asks for a weather with `SET_WEATHER_TYPE` (at once or by a fade), `SET_WEATHER_TYPE_OVERTIME` (with a return) and gives it back with
`CLEAR_WEATHER_OVERRIDE`. The title keeps one forced weather, one pending fade, whether the pending one is forced at its end, and whether a
return follows. Three states have no way out or go round for ever (read from the code):

| State | What the title does | Now |
|---|---|---|
| A clear while the weather still fades in | returns at once, as nothing is forced yet; the fade then ends and forces it for good. `voiceinfield`, `discoverables`: set on entering, cleared on leaving, fades of 5 and 7 s | the fade gets a return |
| A return ends after the region has changed | it joins the old region's cycle, which the new one does not have: nothing happens, the weather stays forced | it joins the region's cycle from what the sky shows, as the title's clear does |
| Clears repeated while a weather outside the region's cycle is forced | each draws a new weather and starts the 45 s fade again: the weather changes all the time | the first one's return goes on |

- A fourth, a script that ends without giving its weather back (17 programs set one and never clear it): the mission's environment
  usually does it (`FUN_143346330`). Where nothing did after 120 s and no environment is in use, ours gives it back in the same way.
- **Measured** (run c3tu4, 2026-12-27, the user's save copy, each state made with the title's own natives):

| State | Ours off | Ours on |
|---|---|---|
| Cleared 2 s into a fade of 5 s | weather 21 forced, still so 15 s later | on its way back 5 s later, nothing forced 15 s later |
| Left by its script | still forced 21 s later | nothing forced 21 s later |
| Region changed on the way back | still forced 55 s later | in the new region's cycle, nothing forced 55 s later |
| Cleared five times, a second apart | fading to 52, 49, 49, 48, 48 | fading to 59 all five times |

- Not shown: that these are what the notes mean, and how often a play meets them. The counters of the line below tell.
- Line `title update weather`: `cleared_in_fade`, `region_changed`, `cleared_again`, `left_by_scripts` (each the times ours acted), and the state.
- `LARP_WEATHER_STUCK=0`: the title's own. `LARP_WEATHER_TRIAL=<seconds after the world stands>` makes the four states with the title's
  own natives, first with ours off, then on (`title update weather trial`, about 4 minutes); it changes the weather of the run it is in.
- The pending weather's step (`FUN_142371b40`) is called only while a weather is pending. What must run each frame hangs on the call of
  `FUN_1405dd900` beside it (run c3tu3: the trial waited for the step and never got it).

## The time of day

- The title's clock (`FUN_1415120b0`) stops for a script's pause (title+0x92e0031), a pause menu, the metadata's `fixed` time and a mission
  environment that holds an hour; also for three states of the title's own that were not followed (title+0xabbe2e0, `FUN_144f7b6a0`,
  `FUN_143013890`). A script's pause ends with its thread, so of the scripts only one that goes on running can leave the clock stopped.
- `storyhubs` does: `5EFA5` stops it two minutes after a partner's scene stands and something keeps the partner there, also before the
  hub opens (state 2). It is given back around the open state (5), when the partner's stage changes, when the hub ends and at a few events.
  A hub that closes from state 2 loses its partner (`104F3B`) and meets none of these.
- Now each update of the scene gives the clock back, with the title's own native, once what it was stopped for is gone
  (`LARP_FIX_HUB_CLOCK=0`: the title's); not while the hub holds the clock itself for an activity (bit 22 of its flags).
- Line `title update clock`: a script has held the time for five minutes.

## The scripts

Twenty changes in 19 programs, each with its switch (`=0`: the title's own) and its counter. The line `title update acted: <counter>=<times> ..`
comes when one moves. **None has been seen to act in a run**: each fault is read from the script, and the changed code was run in an
emulator of the script machine beside the title's, with models in place of the functions of ours that it calls (those have unit tests).

What a counter shows: those marked * move only where the title's code would have left the fault. The others count each pass of the changed
place (an end of the mission, a closing): that ours ran there, not that something was wrong.

**Screens, clock, phone, missions**

| Switch `LARP_FIX_` | The fault | Now | Counter |
|---|---|---|---|
| `HUB_CLOCK` | above | above | `hub_clock`: times the scene gave the clock back, also where the hub itself would have a little later |
| `HUB_FADE` | After an arcade or console game a hub (`storyhubs`) fades the screen out to place the partner. Each of its fades in first asks for one tag that all hubs and `gamemodes` share. If another script clears it before that hub has faded in, the screen stays black | a hub whose fade is out and whose tag is gone fades in | `hub_fade`* |
| `STORE_FADE` | A clothing store (`shared` `8A48C9`) fades in only if its leaving scene reached its end; a session that ends sooner leaves the screen black | it goes to the function's own plain fade in | `store_fade`* |
| `POWER_PLAY` | Power Play: five lines that break in (two of them: a death, a lost wanted level) pause the remark that Raul is saying, and the mission keeps only one paused remark in mind (`117E7`). If another remark starts between, or most other conversations end, the paused one is forgotten. It never ends, so the photographed item never counts and takes no second photo, or the whiteboard never gets its prompt | a remark that stays paused 2 s with nothing to wait for goes on, and the title's own code does the rest | `power_play`* |
| `CARTEL_VAN` | Hidden Charges: one bag brought and two lost make a count of -1; the rule "always one bag" asks for exactly 0 | 0 or less | `cartel_van`* |
| `POOL` | 'Prepping the Explosives' switches the pool game at Skeeter's bar off when the player comes near, and on again only if they walk in on that visit | it stays on | `pool`: switches off that became on |
| `PHONE_LOCK` | The talk about the family's savings locks the phone to one app and frees it only at its own end; ended early, every other app reads "Unavailable" | every end frees both phones | `phone_lock`: ends of the talk (a normal one counts twice) |

**Stores and places that a mission takes and does not give back.** A mission closes a place or holds it open for a reason, and the place
stays so until that reason is taken back.

| Switch `LARP_FIX_` | The fault | Now | Counter |
|---|---|---|---|
| `PRECINCT_SHOPS` | Protective Custody closes all Mod Shops and Pay 'n' Sprays and takes its reason back from another list | from all lists | `precinct_shops`: ends of the mission |
| `KEYS_SHOPS` | Unwanted Attention closes three shops (later it holds one of them open) and gives back one | all three | `keys_shops`: the same |
| `ANTIQUE_STALLS` | Dubious Provenance takes back a reason that no script gives; four stalls stay closed | its own reason | `antique_stalls`: the same |
| `PARTY_BARS` | Headliners closes every bar of the map in five of its phases; failed or left in one of them, they stay closed | the end gives them back | `party_bars`: ends in those phases, one before a retry included |
| `TUTORIAL_SHOP` | Just a Scratch shuts Joey's Mod Shop as it fails and while the player drives another vehicle; after a failure it opens it only when it starts again | the end does | `tutorial_shop`: ends with the shop shut, one before a retry included |
| `RECRUIT_BAR` | Team Building holds a bar open for a reason that nothing takes back: it has no hours any more and no other script can close it | for the mission's own reason, which its end takes back | `recruit_bar`: claims |
| `MOTEL_STORE` | The same in Afternoon Delight with a clothing store | the end gives it back, but not when a retry from a checkpoint follows: the next phase plays in that store | `motel_store`* |
| `COOKOUT_STORE` | The same in Recalibration with a liquor store | the end gives it back | `cookout_store`: ends of the mission |
| `HIGH_CASHIER` | The same in the event of the high clerk, with its store | two of its three ends give it back; for the third see below | `high_cashier`: those two ends |
| `PAWN_SHOP` | The robbery of the pawn shop closes it for 0 minutes, which is for good | 720 minutes of the game (inferred, below) | `pawn_shop`: closings |
| `GATOR_STORE` | The same with the alligator in the store, at two places | the same | `gator_store`, `gator_store_2`: closings |
| `PANIC_CLERK` | The event of the panicking clerk keeps the clerk from serving and never ends that | its end does | `panic_clerk`: ends of the event |
| `QUIT_CLERK` | The same with the clerk who quits | the same | `quit_clerk`: ends of the event |

**Four that EngineHook 3.2 found** (C3EHOOK; GPL-3.0-or-later; each read again in the title's scripts; no note names the last three):

| Switch `LARP_FIX_` | The fault | Now | Counter |
|---|---|---|---|
| `STUNT_JUMPS` | `robbergetawaydriver` keeps stunt jumps from starting while the player sits in the mission's car, at each step; a phase that ends there leaves them off | its end lets them start | `stunt_jumps`: ends that found them off |
| `TRAINS` | The end of `moneypartyhard` turns the trains off, where all others turn them on | on | `trains`: ends that found them off |
| `PARTNER` | A partner called by phone waits for two assets of their ride; after 40 tries one of two callers waits for good | both go on without them, as the title's other caller does | `partner`: rides that did not load |
| `TWIN_STICK` | The arcade's survivor game reads one axis of the stick for both directions: no straight up or down | the other axis for the second | `twin_stick`: 1 once the game was played |

- EngineHook has the partner's function answer "loaded" after the 40 tries. That also sends the caller that knows of the time-out to the
  search for the ride's place, which it leaves out by itself; ours sets the state both want.
- Whether loading a save ends the first two was not looked at. None of the four has been met in a play yet.

- How sure: every change was read a second time by another reader to refute it, and the bytes that the Rust test writes were run beside the
  title's. Of `HUB_CLOCK` only the question for its flags ran there; its condition was read. Leads, where the code allows the fault but no
  way of playing into it is shown: `HUB_FADE` and `STORE_FADE` (a tag lost at that moment, a session that ends within the second of the
  fade). `POWER_PLAY`'s way in is shown with the title's own scripts in the emulator, its conversations modelled: of 96 random plays the title's
  code waited for good in 16, ours in none, and the other 80 ran the same.
- The places are not saved, as far as the title's code shows: nothing found writes that table (title+0xab7eae8) to a save or fills it from
  one, so loading a save ended those faults. Whether the pool game's switch outlasts a load was not settled.
- Inferred, not read: that 720 minutes was meant (one other program, `94454f7093653ce9`, closes stores for that long; two others say 360
  and 60), that the clerk who quit is meant to be replaced, and that the Mod Shop is meant to be open between two tries of Just a Scratch.
- **Left as the title has it**, since nothing shows whether it is meant: the high clerk's third end, taken while the player can see the clerk,
  sends the clerk off and closes the store with no time (`highcashier` `F3A1`); the event of the panicking clerk does the same
  (`e2da123d34acc3ba` `18654`), and so do `oldfriendclothes` with a bar and `criminalfail` with two jewelry stores, under a flag.
- **Looked for and not found in the scripts**: Fully Catered twice or crashing, the swap in Missing Tourists, the blip of It's a Date, being
  stuck inside Joey's Mod Shop, the photo gallery, first person after the phone, autosave. The notes on vehicles, clipping and interest are
  native code or data; without the newer files there is nothing to compare. (The note on stunt jumps may be `STUNT_JUMPS`: the scripts have
  that one way into it.)
- Open: a bar in `introprison` (one reason for all its claims, taken back in many places; not every end was followed); a tattoo shop in
  `discoverables`, given back as its scene ends (`3FDD1`) but not if the whole script stops in another state (`5552A`), which was not seen to
  be possible; a person who stays beside the whiteboard in Power Play takes its prompt away for as long as they stay.

## Guards

Sixteen places where the title itself ends the game or stops for good (C3EHOOK, `larp-hle` `titleguards.rs`: its table has each fault, its
place and what happens instead). EngineHook 3.2 names them (GPL-3.0-or-later; it credits Darner, Kestrel Next, Polka, Shiraz, Suspect, Visix and
the Hustler project); each was read again in the title's code, and its bytes are compared before the change.

- Sound: `mixer` (left with its lock held), `listeners`. Memory: `buffers` (freed twice by two threads), `pool`, `frames`, `start`. Files: `types`.
  World: `halves`, `parts`, `tests`, `points`. Pictures: `passes`, `shadow`. Scripts: `events` (a mask of 32 bits for 40), `requests`, `scripts`.
- `c3ehook guards:` counts what each answered, where something new came: a warning, since without the guard it was a crash or a freeze.
  `pool`, `tests` and the lock of `buffers` have no count.
- `LARP_GUARDS=0`: none; `LARP_GUARDS=-mixer,-points`: all but those.
- That the title has the faults is read from its code. None was seen in a run of ours: which of the crashes met in play they are is not known.

## Checks

- `cargo test -p larp-hle --lib titleupdate scriptfix titleguards`: every site fits, none overlap, the answers of our functions.
- The sites against the title's programs: `LARP_SCRIPTS=<folder with <hash>.code>`, `-- --ignored the_titles_programs`: writes `<hash>.new` and
  `ours.txt` (which function of ours stands where) for a disassembler. The programs come from `script_story000_master.rpf`; they stay out of the tree.
- To read, patch or emulate the scripts: `Work\title-scripts` ([workflow.md](workflow.md) "The title's scripts").
