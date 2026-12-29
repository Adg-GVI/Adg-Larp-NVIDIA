# Trainer features: heat, money and the title's commands behind them

The Z-ROX menu's rows that act on the title's state. Menu and launcher: [zrox.md](zrox.md); on core 3: [core3-additions.md](core3-additions.md) "Mod menu (C3MENU)".
Addresses are the image's (base `0x140000000`, build 1.0.2.1), found from the title's code (read
them with the ghidra tools, [title.md](title.md)). Verify a menu command in a run before trusting
it; every command is verified by the patcher (`zrox-layout`).

## Heat

- **What heat is.** Not a number on the player: each ped that holds heat keeps a map entity ->
  map faction (hash) -> list of incidents. An incident's type is at `+0xd0`; its level comes from
  a sorted table of 0xa0-byte entries (`0x141140040` searches it: base `[0x14a9e8b28]`, count
  `[0x14a9e8b30]`, level at entry `+0xc`). A faction's heat on the player = the highest level of its
  incidents. Vehicle heat: incidents whose recorded vehicle (model, colour and three words,
  compared by `0x14113fee0`, incident `+0x10..+0x2c`) matches the player's vehicle. (unverified)
- Both maps are Swiss tables: header `{u32 groups, _, ptr data}`, groups of 0x110 bytes (16
  control bytes, 16 entries `{u32 key, _, ptr value}`); lookup `0x1451ad320`. The map is at the
  holding component's `+0x58`; component `0x140c7ff90(ped id)`. Global lock `0x1492c73e8`
  (`0x140004b40` take, `0x144d9dab0` give) around every use. (unverified)
- Found via telemetry names `PlHeatFac`, `PlHeatLvl`, `VehHeatFac`, `VehHeatLvl` (`0x142634990`,
  caller `0x142634af0`; record `+0xe0` wanted level, `+0xe4` up to 20 `{faction, level, vehicle
  faction, vehicle level}`, `+0x224` count; vtable `0x146203dd0` filled in `0x14113f620`).
  `PlHeatFac` is the faction. (unverified)

| Command hash | Handler | Arguments | Effect |
|---|---|---|---|
| `0x18C604751D80CE34` (`CLEAR_ENTITY_HEAT`) | `0x143c04150` | entity, faction, flag | faction 0: every holder (pool `[0x1499ab288]`, owner types 2-4) forgets the entity (`0x142aefcc0` erases, timer at map `+0x20` to 0, `0x141e25070` posts the change); with a faction, per faction (flag adds sub-factions, info `0x140c5f790`) (unverified) |
| `0x26641DC33E7A3E2C` | `0x143c1b3a0` | ped, faction | the ped's map drops the faction (`0x142af59c0`) (unverified) |
| `0xD2E370F78B14A944` | `0x143c06460` | ped, faction, entity | the ped forgets the entity for that faction (unverified) |
| `0xBB220F6518A9D70E` | `0x143c15210` | perpetrator, faction, other entity, incident type, bool, bool, f32 s, bool | reports an incident (adds heat); needs the second entity (unverified) |
| `0x034AA91DFBAF133D` | `0x143c1b330` | script struct | the same report from a struct (unverified) |
| `0x1B177E3B8759EB29`, `0x5637C66490F80792`, `0x6FA1A1E83DD2C8BE` | `0x143c1af30`, `0x143c1acd0`, `0x143c1ae40` | ped, faction, ... | queries into a script list (unverified) |

- **Menu** (*Player* > *Wanted level*): **Clear heat** = `CLEAR_ENTITY_HEAT(player, 0, false)`
  (`engine::clear_heat`, `Player::clear_heat`); vehicle heat goes with it. **Clear wanted level
  and heat** = `WANTED_CLEAR_FOR_PLAYER`, then the above. Wanted rows (clear, never wanted, 0-6
  stars) are not heat. (code engine.rs) **Never wanted** (C3WANTEDPROMPTS) only clears stars each
  frame; the highest level and crimes-ignored flag stay the game's (setting them hid ENTER CODE).
- Unverified in a run: that the player's component is among owner types 2-4. If heat stays,
  look there first.
- **Not built: add and remove heat.** Add needs `0xBB220F6518A9D70E` with a faction hash and an
  incident type, both from tables loaded from game data (log them once in a run). Remove one
  level: no title command found; either drop the faction (`0x26641DC33E7A3E2C`, coarse) or remove
  incidents ourselves under the title's lock. (unverified)

## Money

- **How it is held.** Money is an item, `CURRENCY_CASH` (`0x7C407083`), in the player's
  inventory, over accounts. Telemetry (`0x1404e4280`, filled by `0x142ecad00` with
  `0x140b1ef00(inventory, 0x7C407083, account)`): `CashBal` = account `0x96F2DE61`; `AccBal`
  (bank) = `0x545AA73A` + `0x060676CB`; `StashBal` = `0xA1768710` (when `0x140b7cb20` holds,
  `CashBal` is 0 and `AccBal` the cash account alone). Local-player readers: `0x140b7c9e0` (cash),
  `0x140b7c990` (stash), `0x140b7ca30` (all). (unverified)
- `0x140b1ef00` finds the account's definition (`0x143338d40`) and sums the item over its slots
  (`0x142eb7360`, `0x142ecb9f0`). An item definition may name its own account (`0x143339ed0`, tag
  `0xE4DF46D5`); counting (`0x140b1ee10`), `INV_ADD_ITEMS` and `INV_REMOVE_ITEMS` (via
  `0x142ec22c0`) fall back to it. Which account `CURRENCY_CASH` names comes from game data
  (unverified). (unverified)
- **Commands** (inventory commands, ~60, handlers `0x143e84000`-`0x143e8c000`, script lock
  `0x14aad44e0`; take an inventory id, manager `[0x14a922bd8]`, lookup `0x140b44d50`): (unverified)

| Hash | Handler | Arguments | Effect |
|---|---|---|---|
| `0x5C09919CEC2DCB5D` `GET_ENTITY_INVENTORY_ID` | `0x143e8a2d0` | entity handle | the entity's inventory id, `-1` without one (unverified) |
| `0xF130826A5222E183` `GET_INVENTORY_ITEM_COUNT_IN_ACCOUNT` | `0x143e8a700` | inventory, item, account | count in the account (0: the item's own), i64 (unverified) |
| `0x0368842118780FA2` | `0x143e8a820` | inventory, item, bool | count in its own account, or in every account (unverified) |
| `0x33A0BCDC3D828DE9`, `0xC9EDCC5CD8AED9FD`, `0xFE42D314AE5BFD32`, `0x805257DB900F3DE4` | `0x143e899a0`, `0x143e898e0`, `0x143e89820`, `0x143e89760` | inventory, typed script struct | transactions (fragile from outside a script: not used) (unverified) |
| `0xB5861D31A27F7772`, `0x700BF7CCD29D042B` | `0x143e87610`, `0x143e849d0` | inventory, item, account, count, array | instance queries (unverified) |
| `0x3804B0766C7C3C45` `GET_INVENTORY_ACCOUNT_CONTAINERS` | `0x143e8b730` | inventory, account, kind, array | whether the inventory holds a container of the account (writes only inside a script: `0x1420a0ad0`) (unverified) |

- **Bank account test:** `GET_INVENTORY_ACCOUNT_CONTAINERS` with `0x545AA73A` is true exactly when
  the inventory has a container for bank money. The title's payments (`0x143d5e030`,
  `0x143d62e90`, `0x144a62220`, `0x142b038d0`) compare cash and bank with the price and take from
  the bank (`0x142ee6090`) when cash is short. (unverified)
- **The title's add** `INV_ADD_ITEMS` (`0x142ec47e0`): `INV_BEGIN_TXN`, placements via
  `0x1408f8c70(obj, item, count, &list, account, 0)` with a null account, per placement (0x38
  bytes) an add op (`0x142eba520`, 0x1e8 bytes, key `[0x14abb6900]`) copied into the transaction
  (`0x1415a4f20`), local op destroyed (`0x140bfe920`), `INV_SUBMIT_TXN`. Given an account, the
  placement walks its containers (`0x142eb7690`, callback `0x142eb8120`).
  `engine::give_items_to_account` is this sequence with the bank as the account. (test the_bank_add_mirrors_the_titles_add)
- **Menu** (Z-ROX plus5's *Money & police* page since 2026-12-06: Give cash, Fill the wallet, Keep
  it full, No wallet limit, Show wallet and bank, Bank balance are theirs). Ours on it
  (`mods/trainer/src/money_more.rs`): *Set cash*, an amount typed into the page's search field, up
  to $10,000,000 (`Player::set_cash`: the difference added with `INV_ADD_ITEMS_CHECKED` or taken
  with `INV_REMOVE_ITEMS`, `ITEM_REMOVE_REASON`; refused if the item's own account is not the cash
  account; the bank never touched); *Clear cash*. Changes land a moment later; the trainer waits up
  to 3 s and reports what the game kept. `Player::money`, `give_money` (the bank by the title's own
  add, refused by `check_money_target` without a bank account) stay in the SDK. (code game.rs,
  money_more.rs)
- Tests (zrox-rt, with `ZROX_GAME_EXE`): `money_commands_take_what_the_wrappers_pass`,
  `the_bank_add_mirrors_the_titles_add`.
- Unverified in a run: *Cash* matches the HUD; a give lands in cash (not another account); the
  bank rises; saves keep it.

## Free camera and teleports

Since Z-ROX plus5 (2026-12-06) the menu's free camera is theirs (`mods/trainer/src/freecam.rs`:
Camera & screen > Free camera, the `free_camera` hotkey, off on core 3 until set in their Key
bindings page; the sticks, or T F G H to fly, I J K L to look, PageUp/PageDown up and down; close-up
shots, speed, zoom, follow, hold). The camera described here is the **test tour's**
(`mods/trainer/src/benchcam.rs`, our free camera of 2026-12-01), flown by `tour.rs` only. The benchmark is
not the trainer's since 2026-12-10 ([benchmark-flight.md](benchmark-flight.md)). The menu's **Teleport >
Benchmark spots** (`spots.rs` `rows`, `selected`) goes to each of its places, whose list it takes from
`Addons/benchmark/src/spots.rs`: on foot by the fixed landing, in a vehicle as Saved places does
(`more::go`). (test the_menu_page_lists_every_spot_and_its_texts_fit; not yet used in a run)

- **The tour's camera** (`mods/trainer/src/benchcam.rs`; until 2026-12-06 the menu's free camera):
  a script camera (`Game::create_camera`) at the gameplay camera's view, shown at once
  (`render_cameras`, no blend). A timer on every hook call moves it: movement controls
  (`INPUT_MOVE_UD`/`_LR`) along where it looks and level to its right, jump up, crouch down,
  12 m/s, 60 m/s with sprint. It turns per axis with the gameplay camera's turn since the last
  step; an axis the gameplay camera leaves still (its pitch limit, or a gameplay camera the game
  does not update under a script camera) turns by the look stick instead (dead zone 0.15,
  2 rad/s), so the two never add up. Pitch held within 1.5 rad. (test benchcam::tests)
- The player (or the vehicle they are in) is put back at where they stood and stopped every step,
  and is invincible while the camera is out (put back after). No controls are disabled: the
  camera reads them, and `DISABLE_CONTROL_ACTION` at the hook's rate may clear the very values it
  reads (the title has no disabled-control read in our command table). (code benchcam.rs)
- Over 150 m from the player the streaming focus follows the camera (`set_streaming_focus`,
  renewed every 3 s or 40 m, held 5 s); back within 150 m it is given back. Unverified how far
  the focus can go before the area around the player streams out (the SDK calls it experimental).
- Back on the player: by its switch, a teleport, Unload, or by itself when the game removed the
  camera (a cutscene, a death, a load; logged: `free camera: out at ...`, `... back on the player`).
  (code benchcam.rs)

- **Free camera collision:** the camera never enters geometry. Each move is probed with the title's
  line probe (`START_SHAPE_TEST_LOS_PROBE_SYNC`, map and objects for the player's flying, the map
  only for a script's) 0.6 m beyond its end; into a surface it slides along it, else it stays.
  Where no collision has loaded below it, it is kept 2 m over the height map's top
  (`HEIGHTMAP_HEIGHT`, roofs included, known everywhere). Each stopped move counts as a bump
  (`benchcam::take_bumps`). (code benchcam.rs `clear_step`; run tour1d flew through the ground to
  z -52 before it)
- **Spots** (the table: [benchmark-flight.md](benchmark-flight.md) "The spots"): ten, heaviest first. Each is a **fixed
  landing** (x, y, the player's z, a heading), so a teleport there puts the player in the same
  place facing the same way every time (`Player::teleport_exact`): the player is held above the
  height map (+10 m) while the collision streams in, then put at exactly that point once the
  ground under it has loaded; after `TELEPORT_WAIT_MS` (15 s) they stay at the waiting height. In
  a vehicle: refused. The landing rule (below) is still worked out there, only as a check: the log
  says `teleport: fixed landing at ...; the landing rule: open ground, as it should be` or `CHECK
  THE POINT: <why> at (x, y, z)`, the point the rule would take instead. (code game.rs; test
  spots::tests)
- **The landing rule** (`Player::teleport_to_ground`, the waypoint's and *To the free camera*): the
  first ground from above (`GROUND_Z`, the map only) can be a roof, a sea bed, or under a vehicle
  or a truck's box. The ground is probed on rings of 8, 16 and 30 m in eight directions (waiting up
  to 4 s for 20 of the 24 to load); a point is dry above the sea's level with no water over it
  (`GET_WATER_HEIGHT` answers only where water lies over the ground) and clear with no vehicle
  within 6 m and nothing (vehicle or object) hit by a probe from 4 m above down to it. A roof: at
  least six directions known and the 16-30 m ground in all of them over 1.5 m lower (a raised road
  is level along itself). Off a roof: the lowest free point (nearer wins ties, 0.02 m a metre);
  out of water or from under something: the nearest free point. (test
  a_teleport_steps_off_roofs_out_of_water_and_away_from_vehicles_but_stays_on_raised_roads)

- **Test tour** (`VICTORY_TELEPORT_TOUR=<seconds per spot>`, 16 unless set; `mods/trainer/src/tour.rs`):
  once play has settled (10 s after the trainer's start, the player still 5 s), the free camera
  goes out by its switch (`benchcam::toggle`), its position logged each second (`tour:
  camera at ...`); scripted keys fly it (`VICTORY_KEYS`: `W` the left stick forward, `J`/`L` the
  right stick); once it has flown 20 m and stood 4 s (or after 120 s) the same switch puts it back
  and the player's distance from where they stood is logged; then each spot by the menu's
  teleport (`teleport_to_spot`, the fixed landing), `tour: spot k <name>: player at (...), d m from the spot` at the end of
  each. The player is invincible throughout. (test tour::tests)
- *To the free camera*: the camera back on the player, the player onto the ground under where it
  was. *Save this spot*: the free camera's position (or the player's) into `store.txt` (`spot.0`
  to `spot.9`, round; `spot.next`), listed below as *Saved spot n*. *Show my position*: the
  player's and the camera's, on screen and in `zrox.log`. (test teleport_rows_list_the_spots_then_camera_save_show_and_saved)

## Probe views (C2PROBE)

Every run shows the same view, so a picture fault is recorded where it is, not hunted by counting
frames (`mods/trainer/src/probe.rs`; the GPU side: [core2-textures.md](core2-textures.md)
"Recording a probe view").

- `VICTORY_PROBE_VIEW=<x,y,z,yaw,pitch>[/<x,y,z,yaw,pitch>...][@<s>]`: metres and degrees, views
  split by `/` (or `;`, which the run scripts' `-Extra` splits on), each shown `s` seconds (30
  unless set), the last kept. Yaw is the SDK's heading (`look_direction`): 0 north (+y), 90 west
  (-x), 180 south, 270 east; pitch up, -89 to 89. (test probe::tests) The trainer reads at most
  1023 characters of it (`zrox-rt` `env_var`): a longer value is dropped without a line (about
  36 views). A view inside a house does not load its rooms reliably (C3NORT round 77: the same
  point drew the living room in one run and the yard in the next).
- Once play has begun (10 s after the trainer's start, the player within 0.3 m for 5 s): the player
  is put near the first view (`teleport_to_ground`; `VICTORY_PROBE_PLAYER=x,y` on the ground there,
  `x,y,z` exactly there), held there each hook call and invincible. On the ground he counts as there once he has
  stayed within 2 m of his landing for 5 s (`landing N kept`); one that comes undone is made again after 1.5 s
  (`landing N undone`), for 120 s at most; then the views come all the same, and `placement NOT reached` says how far
  off he is. After a landing something of the title's draws him back in a straight line towards where the save put
  him; what it is is not known. So he is sent on with the title's own warp as well (`warp_entity`, SET_ENTITY_COORDS
  with its second BOOL true): the second landing held, 15 to 17 s after play began (c3loose2, 4 to 7); without the
  warp the fourteenth, after 40 s (c3loose3), and with one teleport every 20 s none (fidlast1). (test probe::tests)
  The clock stopped (`freeze_clock`; `VICTORY_PROBE_WEATHER=clear|sunny|...|0x<hash>` holds a weather);
  a script camera at FOV 60, no blend, moved at once to each next view. (code probe.rs)
- `VICTORY_PROBE_CAR=<x>,<y>` (C3FPV, on its own): once play has begun the player is put on the ground
  there and, once a landing is kept (as above), in a new car, free to drive by `VICTORY_KEYS`. (code probe.rs `register_car`)
- `VICTORY_PROBE_DO=<s>:<step>[/<s>:<step>...]` (C3XELL, on its own or with the views): the test hook's
  steps (`mods/trainer/src/testhook.rs`) at seconds after the trainer's start, the save's load; no file
  is read or written, and like the views it leaves the player's saved switches alone. `70:boom 0 0 5` is an
  explosion at the player's feet, `70:vitals` says his health, `100:select 7 1` plays Lucia,
  `40:toggle 49 4 on` is Freeze time, `90:car` a new car on the ground with the player in it, `100:radio spotify`
  leaves only the station of that name on the wheel, so that the car's radio is on it. Two such explosions in the house, at 30 s and 70 s, killed Jason both times
  (c3xell2, c3xell3). (test testhook::tests)
- A scripted run (these, the views or `VICTORY_BENCH`) writes nothing in the game's folder: neither `store.txt` nor, since
  C3OPEN, `Z-ROX settings.txt`. `VICTORY_PROBE_RESTORE=1` puts the saved switches back in one all the same, to test that.
- `VICTORY_PROBE_WALK=<x1,y1,z1>/<x2,y2,z2>@<s>` (C3NORT round 78): the player is placed exactly at
  point 1 (z as given, the ped's root as `position()` reads it, about 1 m over his feet: indoors
  in the house he stood at z 7.0 in run freecam1; `VICTORY_PROBE_PLAYER` is then not used), and from the
  first view on the held point goes 1 to 2 and back, linearly, `s` seconds each way: each hook call
  a move (`move_to`, not a warp), the walk's velocity, the heading along it; still invincible, the
  clock still stopped. Logged at the start (`probe: walk from ... m/s`) and at each leg (`probe walk
  leg n from (...) toward (...)`: leg n starts n*s after the first view). A bad value is logged and
  not used. (test probe::tests) The held point gives no walk animation (run c3nort78ab: he hung in a
  falling pose).
- An exact place (`VICTORY_PROBE_PLAYER=x,y,z`) is reached on foot (C3NORT round 79): his tasks
  are cleared (the save's scenario, such as washing at the sink) and the title's walk task
  (TASK_NAV_TO_COORD, running) takes him there through the doors. Once he stops within 1 m he is
  set on the place; else the walk is given again, up to 4 walks in 45 s (`probe: placement ...`
  lines say each step and the distance). A teleport does not do: in a scenario it does not take
  (c3nort79walk, c3nort79trail), and out of another room (c3nort79trail2, from the bathroom) it left
  him at the place by his position but drawn in none of the fixed views there.
- `VICTORY_PROBE_GAIT=walk|run|<blend 0.1-3>` (C3NORT round 79), with `VICTORY_PROBE_WALK`: he walks
  each leg himself, animated, with the title's walk task (`TASK_NAV_TO_COORD`, `Ped::go_to`) given
  once at the leg's start, and stands at the point until the next leg; he is placed facing the first
  leg. Each leg's line says where he began it and how far that was from the leg's start point, and
  whether the task was given (`walk task given|REFUSED`).
- A view written `follow` (C3NORT round 79) hands the screen to the gameplay camera behind the player
  for its seconds (`probe view k in place at the gameplay camera (follow)`); the next fixed view
  takes it back. `.../follow/follow/...` holds it for two views' time.
- Log (`title: zrox:`): `probe view k in place at (x, y, z) yaw pitch; marker written`, then
  `probe view k drawn from (...)` (`GET_FINAL_RENDERED_CAM_*`), `probe: the last view stays`.
  Marker `probe-view-<k>` in `VICTORY_RUN_DIR` (else the working folder), through kernel32; an
  earlier run's markers are deleted at the start.
- Known spots (Jason's house): balcony (-2355.6, -5522.5, 7.0), indoors (-2347.3, -5534.0, 7.0);
  the water lies west.
- **Calming the waves** (none found in the title): the wave sim (FUN_142e66800) steps by a frame
  time, with no scale or script command; core 2 froze the waves (`VICTORY_CORE2_SKIP_PROGRAMS`).

## Freeze time (`freeze.rs`)
- **The hold.** While the switch is on, a look about twice a second (0.65 s apart in the user's play) puts the clock
  back to the held hour and sets the title's stop byte again (`0x1492e0031`). The byte stops only the clock's own minute
  step: whatever sets an hour (scenes, missions, a save's record) goes through the setter `0x141ab9b20` all the same.
- **Which hour.** The clock's when the switch goes on, then the last one set from the menu. At a start the saved one:
  the restore replays the switch while the clock still reads the title's 12:00, sets the saved hour and tells the hold
  (`clock_set`), which keeps it through the save's load.
- **It gives way to the story** (C3OPEN). A move of 3 game minutes or more in one look (more with Fast clock on:
  `lab_world::minutes_in`) is the game's: an hour set, or a clock run fast. The hold then stands aside and writes nothing.
  A cutscene or the mission flag (byte `0x1498f84a8`) keeps it aside, but does not send it there. After 20 looks (10 to
  13 s) without a scene, a mission or another such move it is back at the held hour. (test freeze::tests)
- **Put back as ever:** a clock that only runs on and a cleared stop, in a mission too, and any hour set in the first 20
  looks after the start, a load or a change in the menu (a save's own hour comes there). A mission that sets no hour
  plays at the held one.
- **What it costs.** The hold cannot tell a story from any other far set (a time skip, a script's hour with no mission
  flag): such an hour now shows for 10 to 13 s before the held one returns, where it was gone within a second, and the
  sun jumps twice. The same between two phases of a mission, should its flag be 0 there. A flag left at 1 keeps the hold
  aside until it clears.
- **The stop byte.** The game looks at bit 0 alone (`0x143013890`). Our stop is 3: bit 1 marks it as ours. Standing aside
  takes off only a stop with the mark (`Game::let_go_of_clock`), so one the story set stays. Freeze time off, Reset
  everything and Unload write 0, whoever set it. A script that asks (command `0xe140157f368c1995`) gets the byte as it is.
- **The benchmark** sets its own hour and writes 0 or 1 to the same byte. While `VICTORY_BENCH` is set (read at every
  look) the hold stands aside without a write, so the benchmark finds, and puts back, the held hour and the stop. larp
  clears the variable when a run ends or is stopped (`larp-gpu` `benchrun.rs` `note_line`); the hold is back 20 looks on.
- *Save current settings* stores the held hour, and the switch as on, also while the hold stands aside. The menu's row
  stays on then and says that the game has set its own time.
- **Log:** `freeze time: on, held at HH:MM ...`; `stands aside: the game set HH:MM (moved N min in one look)` or `stands
  aside: a benchmark has the clock`; `back at HH:MM after N s (the clock was HH:MM)`; each with `cutscene yes|no, mission
  flag 0|1|unknown, time programs N` (the last, the entries of the map at `[0x14856e340]`, decides nothing). Once a
  minute `held at ..., put back N time(s), stood aside N time(s), N s`. There are as many `stands aside` as `back at`
  lines, or one more, which a later `on` or `off` line then names (`it stood aside`).
- **Why.** In the user's play of 2026-12-23 the hold put the clock back 119 times in 12 minutes, about 60 of them a clock
  that ran on, the others after 07:00, 09:00, 10:00, 16:00 to 19:00 or 22:00: scenes made for those hours stood in the
  noon sun. It also held 12:00 though 13:48 was saved. Flown with the test steps below: 18:00 and 16:00 stayed until the
  hold was back 40 and 12 s on, put back 0 (c3open7); the saved 13:48 held from the restore on (c3open9). Not yet seen in
  a run: a real scene with the hold aside, and the mission flag's value in a play.
- **To drive it hands-off** (on a copy of the data, without `VICTORY_CLOCK`, whose hook refuses far moves for 30 s after
  a load): the test steps `clock <h> <m>` and `mission 0|1`, the title's own commands, by `VICTORY_PROBE_DO` (above).

## Story state (C3STORY, C3NOGUARD)
- `VICTORY_STORY_DUMP=<folder>`: statics at 30/60 s. Saves keep the played model; story000 +0x8e9c
  follows it (title FUN_142a97770). The trainer never switches the character by itself: a load
  starts as the save's ped (the story guard of C3LUCIA/C3JASON was removed, history C3NOGUARD).
