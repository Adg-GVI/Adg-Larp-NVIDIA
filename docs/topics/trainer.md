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
shots, speed, zoom, follow, hold). The camera described here is the **benchmark's**
(`mods/trainer/src/benchcam.rs`, our free camera of 2026-12-01), flown by `bench.rs` and `tour.rs`
only; the Teleports page of ours went with their pages, its spots and fixed landings are the
benchmark's.

- **The benchmark's camera** (`mods/trainer/src/benchcam.rs`; until 2026-12-06 the menu's free camera):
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
- **Spots** (`mods/trainer/src/spots.rs`; the Teleports page until 2026-12-06): ten spots, heaviest first. Each is a **fixed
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

| Spot (slug) | Kind | x, y, z | From |
|---|---|---|---|
| Downtown (south) (`downtown`) | City | -1351.9, -1888.5, 3.8 | a roadside stop (vehicle scenarios) |
| Industrial (`industrial`) | City | -2455.2, 740.6, 3.6 | a roadside stop |
| Airport runway (middle) (`airport`) | Airport | -3017.0, -122.0, 4.8 | inferred: between the runway's end zones |
| Suburbs North (`suburbs-north`) | Suburbs | -869.0, 1427.2, 3.7 | a roadside stop |
| Suburbs South (`suburbs-south`) | Suburbs | -1067.6, 139.8, 2.9 | a node of the road network, on the street (the roadside stop 32 m east, used until runs benchab1-2, lies in a walled lot: the route's camera stuck at the wall) |
| Key Lento (Jason's street) (`key-lento`) | Suburbs | -2368.5, -5512.8, 2.3 | measured: run tour1c's landing 30 m off the house's roof |
| Hamlet (`hamlet`) | Town | -2808.5, -3540.7, 5.9 | a roadside stop |
| Marsh (highway) (`marsh`) | Wilderness | -2384.8, -2935.5, 16.4 | a roadside stop |
| Stone Hills (highway) (`stone-hills`) | Wilderness | -2344.0, 8023.2, 5.8 | a roadside stop |
| North Beach (sand) (`beach`) | Beach | 2165.0, 1600.0, 4.8 | inferred: North Beach's scenario outline |

The heights are where the landing rule put the player on open ground in run tour1d (tour1c for
Key Lento; Suburbs South's is its road node's height plus 1 m); the shots of tour1d show open
ground at all but Suburbs South (a walled lot, now moved) and Key Lento (the house's roof, now
moved). Roadside stops are where the game parks scenario vehicles by
a road (`scenario/vehicle_scenario_layouts_{trucks,highways_roadstop}_streamed_<area>.zmt`).

- **Benchmark** (`VICTORY_BENCH=<plan>`; `mods/trainer/src/bench.rs`; the host's side, the
  outputs and comparing runs: [benchmark.md](benchmark.md)): the same flight through chosen
  spots every run, with no user input reaching the game. Plan: `all` or spots by slug or number,
  then `/phases`, then `*passes` (`downtown,beach/circle*2`).
  - **Start.** As soon as the host says go (`VICTORY_BENCH_GO=1`: the trainer said `in play` and
    no pipeline has been building for 2 s; `bench: go ...` in the host's log) and the player has
    stood still 1 s (`bench: starting ... s after the trainer's start: the host's go`; without the
    go, 180 s after the trainer's start), the world is held (`bench: the world before: date ...,
    clock ...` and `bench: the player at the setup: at (...), interior N` log what it was), and
    2 s later the first teleport (history: controls.md).
  - **Held:** clock stopped at `VICTORY_BENCH_CLOCK` (13:00) on 2026-06-15, weather
    `VICTORY_BENCH_WEATHER` (clear), nobody wanted, the player invincible, no slow motion; all
    put back at the end. `VICTORY_BENCH_WORLD` (benchmark.md "Real and clean"): `real` (default)
    resets both density caps (`RESET_RANDOM_VEHICLE_DENSITY_MULTIPLIER`, the parked one), clears
    nothing; `clean` sets `SET_RANDOM_VEHICLE_DENSITY`/`SET_PARKED_VEHICLE_DENSITY` 0 and clears
    the ambient people and vehicles within 500 m at each landing and every 2 s. The clock: the
    run's loaded save is applied at the same time (Run-Bench passes it as `VICTORY_CLOCK`): the
    host holds far moves of the clock for 30 s after a load (it held 13:00 off in run benchs1).
  - **Landing.** Per spot the fixed landing (a `travel` segment). The player must stay within
    2 m of the point for 5 s, looked at every call, else the player's tasks are cleared and it
    lands again, at most 40 times (`landing again (n of 40)`). The run's first landing, from the
    save's house, comes undone: the player is drawn back to the house, and landings in that time
    are undone too, the interior 0 throughout; the cause is not known. How long depends on how
    soon after the load the benchmark starts: about 11 s with the old 90 s start (runs benchs5-6,
    benchab2: the fourth or fifth try held), about 48 s with the go 3 s after play began (runs
    benchab3-4: the 16th and 14th try). A single look 2 s after the landing missed it in run
    benchab1 (back at the house, 3769 m off, when the settle began). Later landings hold at once.
  - **The flight.** The free camera out at a 50° field of view, waiting (at most 3 s) until the
    game draws from it, then the phases, each pose a function of the spot's constants and the
    time into the phase only, 90 s a stop at most (the user's limit: 1-1.5 min a stop): *settle*
    5 s (4 m behind the player, 2 m up, looking at them), *look* 10 s (a full turn 2 m over the
    point), *route* (the spot's low route, `routes.rs`: points on the game's vehicle path network
    about 4 m over the road, or the shoreline at the beach, flown at 20 m/s looking 30 m ahead
    along it, its first 25 s at most: 374 to 500 m), *climb* 12 s (from the route's end up and out
    to the circle's start on one smooth curve: a quadratic Bézier through a point at the flight
    height over the route's end), *circle* 28 s (300 m round the point at the flight height,
    67 m/s, looking at it, from the heading towards the route's end), *dash* 10 s (700 m on out
    from the point along the same heading). The flight heights are constants (300 m downtown,
    150 m elsewhere); the travel's end mark logs their clearance over the height map along the
    whole high path, and the route's.
  - **How the camera moves.** The hook the trainer runs in (`Cheat_ProcessPadInput`) acts only on
    a thread that keeps changing, so its tasks run about every 0.45-0.7 s, unevenly; setting the
    camera's pose at each call made it jump (run benchs1). The camera instead flies on the game's
    own glide (`SET_CAM_ACTIVE_WITH_INTERP` between two cameras, linear), which moves it every
    frame. Each glide runs from where the previous one has the camera now (the phase's own pose
    for its first) to the path's pose up to 2.5 s on, shortened where its straight line would run
    over 1.5 m (plus 0.05 s of travel) from the path; high up (the circle, the dash, the climb
    40 m over the route's end) 1.5 m plus 0.25 s of travel, 8 m at most. The next glide starts only once less than 0.9 s is left, so the game's glide runs
    untouched in between. Glides restarted at every call, from the plan's pose while the camera
    sat on a chord, snapped it back and forth: the user saw the camera move choppily at good frame
    rates (runs benchs4-5). The time is the game's timer (`GET_GAME_TIMER`). The camera flies the
    plan whatever is in the way: a glide's line is only tried against the map (`Hits::MAP`) and
    counted. Stopping at the map made the runs differ (Key Lento's route bumped 2, 1 and 1 times in
    runs benchab1, 2 and 4, as the collision around it had loaded or not). The free camera flown by
    hand still stops at the map.
  - **Marks** in `zrox.log` (and the run's log): `bench: start ...`, `bench: in play`,
    `bench: segment <seq> <pass> <slug> <phase> <secs>`, `bench: end <seq> bumps=<n>
    off=<n>/<checks> far=<m> lag_s=<mean>/<most> glides=<n> rested=<n> ... as planned|DIFFERS
    from the plan`. Off: checks every 250 ms where the frame was
    drawn over 2 m plus 0.5 s of travel off the path, or over 0.75 s behind or ahead on it.
    `lag_s=`: the time behind on the path. `glides=`: glides started. `rested=`: calls that found
    the last glide over (the camera standing still). `bumps=`: glides whose line passed through
    the map. As planned: no bumps, none off, none rested. A segment's first bump is logged where it
    happened, for mending the route there: `bench: bump <seq> <phase> at <t> s: the line from (..)
    to (..) passes through the map`.
    Then `bench: done` / `bench: aborted <why>` (`VICTORY_BENCH_ABORT`, the host's).
  - Tests (`bench::tests`): the plan parser; poses identical on every call and continuous from
    phase to phase; the circle's geometry; no stretch over 100 m/s; glides from calls 0.2-0.8 s
    apart follow on without a jump, never run out, and stay within 2 m plus 0.5 s of travel of
    the path, high up too; the lag search. victory-gpu `benchrun::tests`: the go waits until no
    pipeline has been building for 2 s.

- **Where the positions come from:** the game's own data, read with vicerpf (an RPF9 reader,
  `E:\CGBJ-deps\tools\vicerpf`, also the `vicerpf` MCP server in `.mcp.json`) from `levels.rpf` >
  `levels/americas/gameshapes/americascommon.rpf` > `americascommon/default/stream_focus_<area>.zmt`:
  each map area's streaming focus shape, a polygon in world coordinates (`vicerpf convert` gives
  XML); a spot is its bounding box's centre. 18 of the 61 areas have one in that layout (the rest
  hold time-of-day schedules: airport, downtown_north, sb1 among them).
- **Check:** Key Lento's box (x -2330..-2310, y -5544..-5512) is 25 m from where the game put
  Jason in run freecam1 (-2347.3, -5534.0, 7.0; indoors in the house, shot 06). The areas lie as
  the names say: Virginia Key east of downtown, the beach strip (534 x 1081 m, north-south) to the
  north-east, the marsh and the Keys south-west, the airport (outline x -3765..-1622,
  y -1803..293) north-west. The fan map tried before (libertycity.net/map/gta6) is not in the
  game's numbers: its downtown came out 2 km off.
- **Runway (inferred, not seen in a run):** `airport_pedresponse_layer/all.zmt` (decoded with
  `vicerpf cat`; its XML shows only the first object) has two small zones 1265 m apart on one
  east-west line, around (-2400, -124) and (-3634, -121), 280 m inside the airport's north edge;
  taken as the ends of the northern runway, the spot is their middle. A parallel 1276 m strip at
  y 362 (scenario regions) lies outside the airport outline (a road). If the spot lands off the
  tarmac, *Show my position* on the runway gives the value to put in.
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
  (-x), 180 south, 270 east; pitch up, -89 to 89. (test probe::tests)
- Once play has begun (10 s after the trainer's start, the player within 0.3 m for 5 s): the player
  is put near the first view (`teleport_to_ground`; `VICTORY_PROBE_PLAYER=x,y` on the ground there,
  `x,y,z` exactly there), settled 2 s (at most 20 s), held there each hook call and invincible; the
  clock stopped (`freeze_clock`; `VICTORY_PROBE_WEATHER=clear|sunny|...|0x<hash>` holds a
  weather); a script camera at FOV 60, no blend, moved at once to each next view. (code probe.rs)
- Log (`title: zrox:`): `probe view k in place at (x, y, z) yaw pitch; marker written`, then
  `probe view k drawn from (...)` (`GET_FINAL_RENDERED_CAM_*`), `probe: the last view stays`.
  Marker `probe-view-<k>` in `VICTORY_RUN_DIR` (else the working folder), through kernel32; an
  earlier run's markers are deleted at the start.
- Known spots (Jason's house): balcony (-2355.6, -5522.5, 7.0), indoors (-2347.3, -5534.0, 7.0);
  the water lies west.
- **Calming the waves** (none found in the title): the wave sim (FUN_142e66800) steps by a frame
  time, with no scale or script command; core 2 froze the waves (`VICTORY_CORE2_SKIP_PROGRAMS`).

## Story state (C3STORY, C3NOGUARD)
- `VICTORY_STORY_DUMP=<folder>`: statics at 30/60 s. Saves keep the played model; story000 +0x8e9c
  follows it (title FUN_142a97770). The trainer never switches the character by itself: a load
  starts as the save's ped (the story guard of C3LUCIA/C3JASON was removed, history C3NOGUARD).
