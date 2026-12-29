# The benchmark's world: real or clean, and the camera out of vehicles

What the benchmark ([benchmark.md](benchmark.md)) does to the world's traffic, parked vehicles and
people, how to compare runs of the real world, and how the camera is kept out of vehicles. Code:
`Addons/benchmark/src/` `bench.rs` (`World`, `OutOfVehicles`), `population.rs`, `stand.rs`; the host's side
`crates/larp-gpu/src/benchrun.rs`.

## Real and clean

The user, 2026-12-06: the benchmark should be "like in the real world", traffic and people as
when playing. `VICTORY_BENCH_WORLD` (`World`; Run-Bench `-World`):
- **real** (the default): the game's own traffic, parked vehicles and people. The setup resets
  both density caps to the game's 1.0, nothing is cleared but a vehicle the camera would stand or
  fly in ("Out of vehicles" below), and a plan naming no phases flies the
  street-level ones (settle, look, route); `/all` or named phases fly those. Start mark:
  `world=real traffic=game parked=game`. In the title (ghidra MCP): SET (0x144a8e170 →
  0x143109200) writes a cap at 0x14a4a7d1c, RESET (0x144a7f920 → 0x144abbb10) 1.0 to 0x145fc6ed8,
  the parked pair likewise (RESET 0x144a7fb90 → 0x144abb880); the one reader 0x14513f300 takes
  the least of the multipliers and the cap; 0x144abb7a0 starts both at 1.0 (the game's own).
- **clean** (or `deterministic`; F10 > Addons > Benchmark > *Empty world*, the user, 2026-12-10: people
  and traffic the same in each run, none if that cannot be): none. The game's own cannot repeat: who
  appears follows streaming and frame times. All phases by default; `world=clean traffic=0 parked=0
  people=0`. `population.rs` `Held`, put back to 0 at every step, given back at the end:
  - the game's own population switches held at 0, the bytes its population-off routine (0x142643280;
    its twin 0x142642b20 turns it on) writes: people 0x14926abec (asked through 0x144ed5040 by what makes
    people), vehicles 0x146ab4ce5 (asked by the vehicle population 0x140a2ecf0 and by every vehicle's
    creation, 0x142363c40: scripts' too);
  - the five densities at 0 (what a script writes meanwhile is what the game gets back). Alone they do not do it: run
    c3benchhud1 had 225-346 people and 7-178 vehicles in its segments.
  - **People of scenes** come past the switch: removed, the game made new ones at once (338 in 25 s in run
    c3benchclear2). The list they come from (0x14aad3cd0) makes as many a step as its budget at +0x80 says
    (4, set at the game's start; read by 0x1421f1dc0): held at 0. The end writes the 4, never a number read:
    the game puts others there in passing.
  - **Flat trucks** are the far models (`am_veh_batchlod.rpf`) the game draws for a parked vehicle it has
    not made; with normal traffic the real one takes its place up close, with the switch off it never does.
    `population.rs` `stand_ins` hides them, once a second in the timed flight, through the game's own call
    (0x1401ddd40) for a reason the game's calls never name (4 of 0-8), and not those that are a real
    vehicle's. The table (0x148d7a9f8, a row a model) is walked under the game's lock (0x147f56698).
    **Never remove them:** the game makes them again and runs out of places for their parts (pool
    0x1498d79b0, trap at 0x140451ea1: run c3benchclear3 ended so).
  - **What they carry** (a trailer's container, else left hanging in the air: run c3benchclear5) are
    instances of ordinary objects' batches, so `loads` hides exactly those the parked vehicles' records
    name (pool 0x1498d79a8, lists at +0xd8 and, a towed vehicle's, at +0x118 of what +0x48 points to; lock
    0x14999e698), and at each look shows a place again that the game has given to another object since.
  - Those already there are removed wherever they are: in batches ten times a second outside the timed
    flight, in it at most one of each a step of the benchmark (`Sweep`; on the game's thread). Before each end
    mark `bench: population <seq> people_most= vehicles_most= removed=<people>/<vehicles> stand_ins_most=
    stand_ins_hidden= loads_most= loads_changed= sweeps= sweep_us= sweep_most_us= sweep_pct=`: the most there at one sweep, and the
    sweeps' own time. A mission's people and the player stay. Frame times still differ.
  - **Measured** (run c3benchclear7, downtown and suburbs-south): `people_most=1` (one the game keeps at
    (4000, 4000), 7-8 km off), `vehicles_most` 0 but for 3 on downtown's route, some 7100 far models and 5600
    loads hidden, no vehicle or person in the flight's pictures; the sweeps 0.11-0.21 % of a segment, the
    longest 3.4 ms, on a worker thread. `VICTORY_BENCH_WHO=1` names who is there (`bench: who`).
  - **Given back at every end** (done, Esc, a fault of its own: `Bench::finish`, people and traffic first),
    with the values read back in the log, then `bench: <s> s after the end: people= vehicles= stand_ins=
    hidden=` at 0, 10, 20 and 35 s: in c3benchclear7 6 people and 5 vehicles at 0 s, 293 and
    464 at 10 s, `hidden=0` throughout. The far models are shown again in places not in use too: the game
    leaves a freed place's reasons as they were, so in c3benchclear4 969 new ones came up hidden.
- Clean runs from before 2026-12-10 (no density held for people, 500 m cleared every 2 s) are not
  compared with later ones.
- Not done: driving a vehicle along the route (the camera flies it).
- **Never compare runs of the two worlds**, nor real runs with those before 2026-12-06 (clean),
  nor real runs from before C3BENCH round 2 with later ones (vehicles in the camera's path).

A real run varies more, since the ambient cars and people differ every time. Compare so:
- **Pool:** judge by the `summary phase=<p>` and `phase=all` lines (every as-planned segment
  pooled) and their percentiles, not single segments; `bench-compare`'s similarity is a spread.
- **More runs:** three or more of each build, alternated (A B A B A B), the median of their
  `phase=all` figures; a change counts when it exceeds the spread between runs of one build.
- **Longer segments:** `-Passes 2` or more; for one phase, `-Phases route -Passes 3`.

## Out of vehicles

The game parks vehicles where the fixed camera stands: run c3bench7 (real) had the camera inside
a parked vehicle in 5 of 30 shots (suburbs-north settle and look in a truck's body, hamlet look in
a van's cab, stone-hills settle and look in an RV), c3bench4 at hamlet look and stone-hills settle
and look. A frame drawn from inside a vehicle draws little, so those segments were not real play.
Since C3BENCH round 2 (code; not yet run) the benchmark keeps the camera out of vehicles, in both
worlds, without moving it off the plan (`stand.rs` the geometry, `bench.rs` `OutOfVehicles`):
- **A vehicle's box:** its axes (the entity's right, forward, up) and how far its body reaches
  along each from its origin, measured by the title's line probe (vehicles only,
  `START_SHAPE_TEST_LOS_PROBE_SYNC`, the hit naming its entity): 15 probes from 15 m out towards
  the origin, the four horizontal axes at three heights and the top at three points along its
  length; the farthest hit on that vehicle per axis, a car's reach where none hit; 1.5 m below the
  origin. Measured once a stop, only for vehicles whose origin (where it will be, at its velocity)
  comes within 8 m across and 6 m up or down of the camera's path.
- **Removed:** a vehicle whose box holds a point of the camera's planned path within 0.5 m (over
  its roof 0.15 m: the camera at 2 m passing over an SUV is not in it), from
  now to 2.5 s on, every 0.1 s (2 m at the route's 20 m/s): at the landing for the first 2.5 s of
  each of the plan's phases, at each phase's start, and at every 250 ms check of the flight. Only
  through the game's own vehicle removal (nothing a mission owns, no non-ambient occupant; else
  kept and counted). Traffic and people elsewhere are left alone; the camera's poses are the
  plan's, so `plan=` keeps its meaning.
- **Log:** `bench: clear <seq> <phase> t= vehicle <model> parked|moving <v> m/s at (..): its origin
  <d> m from the camera's point (..) <dt> s on, box LxWxH m (probes hit k/15): removed|kept`
  (12 a segment at most; the counts are complete), and before each end mark `bench: inside <seq>
  start=<0|1|-> checks=<k>/<n> cleared=<c> kept=<r> cleared_at_m=<d,..>`: whether the drawn camera
  was inside a vehicle's box (0 m margin) at the segment's first check (250 ms in) and at how many
  checks. A removed vehicle still in the pool a second later counts again.
- **Result line and CSV** (larp; after `plan`, so the earlier columns keep their places):
  `in_vehicle_start`, `in_vehicle_checks` (k/n), `vehicles_cleared`, `vehicles_kept` (`-` without
  the flight's line); the summary's run line `in_vehicle_starts= in_vehicle_checks=
  vehicles_cleared= vehicles_kept=`. runlog's `bench` flags such a segment `IN_VEHICLE` and
  `cleared=`. Core 2's host ignores the new lines.
- The next real run must show `in_vehicle_starts=0` and `in_vehicle_checks=0`, `bench: clear`
  lines at suburbs-north, hamlet and stone-hills, `probes hit` well above 0 (else the probes do
  not see vehicles and the default car box stood in), and no shot inside a vehicle.
- The counter uses the same boxes as the removal: the shots (`Run-Bench.ps1 -Shots`) are the
  independent check.
- Not handled: props and other objects (the title removes only objects a mod spawned), and the
  map (the bump check: "the line ... passes through the map").
