# The benchmark's flight: the built-in module, its spots and its path

The benchmark ([benchmark.md](benchmark.md): running one, what the host times, comparing runs;
[benchmark-world.md](benchmark-world.md): its traffic and people) is a module of its own,
`Addons/benchmark`, in every larp.exe. It needs no mod menu and nothing of Z-ROX at build or run time (the
user, 2026-12-10). It flies the same path through chosen spots every run (`VICTORY_BENCH=<plan>`, set at
launch or by F10), with no user input reaching the game. Plan: `all` or spots by slug or number, then
`/phases`, then `*passes` (`downtown,beach/circle*2`).

## The module

- **An add-on** ([addons.md](addons.md); `addon.rs`, its page `page.rs`), put in last, before the title runs:
  `benchmark      ready` at the start, or `not available: <why>` (another build of the title: its addresses are for the build
  with the PE time 0x6af783d4 only). `probes\Run.ps1 -Bench` ends a run that says `not available`.
- **Where it runs:** one hook on the title's pad-cheat handler (0x141bae8b0, `void()`), a job its worker
  threads run about 30 times a second in all. One thread does the benchmark's step: the one that did the
  last, or whichever comes when that one has stayed away 33 ms. Then the handler goes on. With the mod
  menu linked its own hook is on the same entry (a jump): ours takes the jump over and passes on to it
  (`larp_loader::chain::attach_linked`).
- **Its own game calls** (`game.rs`, `command.rs`, `camera.rs`, `math.rs`): pools, the player, clock,
  weather, streaming focus, line probes, script cameras, by the addresses in `addresses.rs`. Ported from
  Z-ROX's findings (GPL-3.0-or-later; each file says whom to credit).
- **What it says** goes to `larp_hle::bench::benchmark_says` line by line: the log and the host's marks.
- A panic in it is caught: `bench: aborted by a fault of its own`, and no benchmark until the next start.
- `spots.rs` is also the mod menu's list (Teleport > Benchmark spots compiles the same file in). The
  fixed probe views, the teleport tour and the story dump are the mod menu's ([trainer.md](trainer.md)).

## The flight

- **Start.** As soon as the host says go (`VICTORY_BENCH_GO=1`: the benchmark said `in play` and
  no pipeline has been building for 2 s; `bench: go ...` in the host's log) and the player has
  stood still 1 s (`bench: starting ... s after it was asked for: the host's go`; without the
  go, 180 s after that), the world is held (`bench: the world before: date ...,
  clock ...` and `bench: the player at the setup: at (...), interior N` log what it was), and
  2 s later the first teleport (history: controls.md).
- **Held:** clock stopped at `VICTORY_BENCH_CLOCK` (13:00) on 2026-06-15, weather
  `VICTORY_BENCH_WEATHER` (clear), nobody wanted, the player invincible, no slow motion; all
  put back at the end (invincible and never wanted only since 2026-12-10: before, an F10 benchmark
  left the player so). `VICTORY_BENCH_WORLD` ([benchmark-world.md](benchmark-world.md)): `real` (default)
  resets both density caps (`RESET_RANDOM_VEHICLE_DENSITY_MULTIPLIER`, the parked one), clears
  nothing; `clean` (deterministic) switches the game's population off and removes its own people and
  vehicles as they come. The clock: the
  run's loaded save is applied at the same time (Run-Bench passes it as `VICTORY_CLOCK`): the
  host holds far moves of the clock for 30 s after a load (it held 13:00 off in run benchs1).
- **Landing.** Per spot the fixed landing (a `travel` segment). The player must stay within
  2 m of the point for 5 s, looked at every call, else the player's tasks are cleared and it
  lands again, at most 40 times and 1.5 s apart (`landing again (n of 40)`). The run's first landing, from the
  save's house, comes undone: the player is drawn back to the house, and landings in that time
  are undone too, the interior 0 throughout; the cause is not known (the probe views' landings stop it sooner with the
  title's own warp, [trainer.md](trainer.md) "Probe views"; the benchmark does not use it). How long depends on how
  soon after the load the benchmark starts: about 11 s with the old 90 s start (runs benchs5-6,
  benchab2: the fourth or fifth try held), about 48 s with the go 3 s after play began (runs
  benchab3-4: the 16th and 14th try). A single look 2 s after the landing missed it in run
  benchab1 (back at the house, 3769 m off, when the settle began). Later landings hold at once.
- **The flight.** The camera out at a 50° field of view, waiting (at most 3 s) until the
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
- **How the camera moves.** The benchmark's steps come unevenly (inside the mod menu, until 2026-12-10, about every
  0.45-0.7 s); setting the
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
  runs benchab1, 2 and 4, as the collision around it had loaded or not).
- **Two cameras in turn, and no cut in flight (C3GLIDE).** A glide starts from the camera that leads now and goes to the
  other. The title marks a cut where the camera with the most weight changes and the new one does not blend from it
  (0x140F603F0, once a frame from 0x140C6CAFB; the marks are 0xC at the final frame + 0xA4). With a start camera of its own
  a glide's first moment was such a change: 12 cuts in the route downtown and 5 in the climb, each a fresh start of Ray
  Reconstruction, DLSS and frame generation, and at night the lights far off smeared for 0.2 s (run glide1: 0 and 0 since).
  Real jumps, at a segment's start, ask for the cut.
- **A glide turns as the title turns it** (`math::blend`): round one axis, a slerp of quaternions (0x140C74080), rotation order 2
  being roll, then pitch, then yaw (0x141B3AEA0); both were run on test angles outside the game, and the test holds their answers.
  Until 2026-12-30 the plan took pitch and yaw each evenly, so the climb's joints jumped by up to 2 degrees and tilted by up to
  3.6. The view now tilts by up to 5.3 degrees on the way down in the climb, evenly; the route and the circle stay level.
- **The world follows the camera.** At every step the title's streaming focus is put where the glide has the camera now,
  with its speed (`camera::follow`, `FOCUS_SET_POS` 0x14275FF60; the point lies at title + 0xAB56F20, the final camera matrix at 0x14A02CF70), as the title does for a player who moves: it loads
  ahead by that speed. Until run c3lmb30 the focus stayed at the parked player for the first 150 m, then hopped 40 m and
  more to the next glide's end at a speed of 0. Run c3lmb31 flew both by turns of a pass, suburbs-south's route
  (`probes/steps.py`): the focus 30 to 32 m from the camera on average and 133 m at most, still in 98 % of the frames,
  against 0.0 to 0.2 m, 0.7 m and none; objects came in twice as unevenly (variance over mean per 10 m 111 to 159 against 50
  to 72), textures 195 to 209 against 161 to 177. **Runs from before are not comparable on route, circle and dash.**
- **Marks** in the run's log (target `title`): `bench: play has begun`, `bench: start ...`, `bench: in play`,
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
  the path, high up too; the lag search. larp-gpu `benchrun::tests`: the go waits until no
  pipeline has been building for 2 s.

## The spots

Fixed landings ([trainer.md](trainer.md) "Free camera and teleports" for the landing rule they come from).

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

- **Where the positions come from:** the game's own data, read with vicerpf (an RPF9 reader,
  `<deps>\tools\vicerpf`, also the `vicerpf` MCP server in `.mcp.json`) from `levels.rpf` >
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
