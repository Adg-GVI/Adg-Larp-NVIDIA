# The live line: playing and watching the running game (C3LIVE)

`python probes\live.py` sits at the game while it runs: it sees each picture as the title makes it, knows where everything stood in it, holds
the pad before the next one, and can put the player, a car or the camera anywhere. For finding a fault, holding it still, and fixing it.
The game's side is the add-on "Live line" (`Addons/live`), **in dev builds alone**: a release or play build has nothing of it ("The dev build").

## How to use it

```
python probes\live.py start --tag c3x1 --exe Work\target-c3x\quick\larp.exe --worktree <yours>     returns once in play
python probes\live.py do "tp -1067 140; car banshee; time 22:00" --tag c3x1      commands of the trainer
python probes\live.py run my.py --tag c3x1                                         Python beside the game, with `g`
python probes\live.py stop --tag c3x1                                              ends the game, lets the lock go
```

- The same as MCP tools, with the pictures in the answer: `live_start`, `live_join`, `live_run`, `live_stop`, and `live_film` for films
  (server `live` in `.mcp.json`, there for every session). They remember the session's run.
- `run`, `do` and `state` go to a worker that stays (Python's libraries take seconds to load beside the game): 0.2 s an answer. What a
  piece leaves in variables the next one finds.
- A piece of code should do a whole step (go there, wait, look, drive, measure, show): **it** runs at the game's rate. Let it watch
  every picture and stop at the fault (`g.when`), rather than asking for a picture and thinking.
- Between two pieces the world is held (its speed at 0.001) and the pad let go, so nothing drives on. `--free` leaves it.
- **The run holds the build lock** until `stop`, ten minutes without a request, or `--minutes` (20; it says when five are left).
- `Run.ps1` starts it: its own cache and a copy of the data, never the user's. `--data-base` picks another save.
- While the PC is taken, `start` says so after some minutes and goes on waiting: `wait <tag>` (`live_join`) joins it.
- A dev build started by hand: `LARP_LIVE` naming `Work\live\run-<tag>.json`, then by that tag; on `Data\` F10, Addons, Live line, restart, then `--play`. Never held.

`g.help()` lists everything `g` has, `g.help("pin")` all of one.

## Finding a fault by yourself

With nobody at the game, each step one call:

| Step | Call | What comes back |
|---|---|---|
| Hunt | `g.patrol()` | goes round the named places at noon and at night, looks four ways from each with the world held and with the camera gliding, looks **again** where the monitors see something, and keeps what is seen both times. Works 85 s at a time: call it again until it says it is over |
| Look | `g.board()`, `g.event(e)` | the faults' pictures, their places framed. **Look at them**: a monitor sees that something is odd, not that it is wrong (a black car, a neon sign) |
| Go back | `g.goto("dark-003")` | the same hour, weather, place and view, loaded, the world held |
| Prove it is there | `g.check("dark-003")` | "there", "gone" or "unclear", with its number then and now; kept on its card |
| Pin | `g.pin("dark-003")` or `g.pin(part, "flicker")` | the programs that work in this view left out by groups, those that matter by halves down to the single one: which change that part, and without which the fault's number falls. One among 1,200 takes some 40 tries |
| Pin a setting | `g.sweep(["set:a=b", "cuts:-x", "trial:y=0"], part, "grain")` | the same for any switches |
| Read it | `g.source(hash)` | the program's code as HLSL, ready to be changed |
| Try a fix | `g.shader(hash, "my.hlsl")`, then `g.check` | the shader in its place, no build; it waits until the driver has made it (up to 3 s, the frame goes on) and says how often it is set, or why not |
| Compare | `g.ab("none", "put:compute <hash> my.hlsl", "flicker", part)` | the figure by turns with the noise, whether the difference is sure, and both pictures |
| Prove the fix | build, start, `g.recheck()` | every fault kept, gone to and measured again in the new build |

- Faults are kept in `Work\live\faults\<name>\` (`fault.json`: place, view, hour, weather, numbers, every check with its build; the
  pictures round it) across runs and sessions: `g.faults()`. Delete those that turn out to be nothing.
- A fault seen on a glide keeps the camera's way, and `g.check` goes it again. Others that need motion: `g.unstable()` while driving; `g.when(lambda s: s.blocks > 2)`; the events come while anything goes on.
- Frame times: `g.perf()` says what holds the frame up; then `g.card()`, `g.cpu()` or `g.hitches()`. Compare by `g.ab(a, b, "ms")`
  with the world going, never with one figure against an earlier one.
- `g.errors()` after each step: what the log complained of since. The rules on causes hold ([CLAUDE.md](../../CLAUDE.md)): a program that makes the fault go by being left out **takes part** in it. What is
  wrong in it is read from its code (`g.source`), and what it reads by `g.dump()`.

## The dev build

`powershell -File probes\Build.ps1 -Dev -TargetDir Work\target-<line>` makes `Work\target-<line>\quick\larp.exe`; `-Test larp-gpu:<filter>` runs a crate's tests in the same turn at the lock.

| After a change in | `-Dev` | a release build |
|---|---|---|
| `larp-gpu` | 10 s | 95 s |
| the add-on | 3 s | |
| nothing yet (cold) | 126 s | |

- Optimised per crate, not across crates: the same picture, the frame time some percent longer. Compare frame times within a run, or with
  `-Dev -Full`: a release build's speed (and its 95 s), in `devrel\`; `Run-Bench.ps1 -Live` takes it.
- **A release or play build has none of the live line** (the user, 2026-12-29: "release should be clean"): no add-on in F10, no port, no hook. All of it
  is behind the feature `dev` of `larp` (`monitors` of `larp-gpu` and `larp-hle`, `live` of `victory-zrox`), and so is what you add. `Build.ps1` and
  `Package.ps1` look into the finished exe and refuse one that has it.

## The monitors

`Addons/live/src/monitors.rs`: measured in every picture of the feed, on a thread of ours, beside light, change and flicker. Each is a
column of `g.log()` and a field of a state that has its picture.

| Monitor | Fields | |
|---|---|---|
| `tone` | `l5 l50 l95 contrast` | the light a 20th, half and 19 of 20 of the picture lie under; the mean spread in blocks of 8 |
| `detail` | `detail` | sharpness |
| `grain` | `grain` | fine unrest in the smooth darker places, percent of their light |
| `specks` | `specks sparks` | pixels far lighter than what is round them, of 10,000; those there for one picture |
| `colour` | `colour` | places of a colour that nothing round them has, percent |
| `areas` | `dark_area white_area` | the largest black and the largest white area, percent |
| `blocks` | `blocks` | tiles far darker or lighter than all round them |
| `steps` | `flash pop` | tiles that were something else for one picture; tiles that changed at once while nothing moved |
| `frozen` | `same` | pictures in a row that are the same to the last bit |

An **event** is a figure that leaves its usual value (the middle of the last 90 pictures since the camera was last moved elsewhere):
`broken dark white blocks colour specks sparks grain flash pop flicker light blur frozen hitch draws`. It has its place in the
picture, three pictures before, two after, and how many pipelines were being made (then draws are missing by right). The log beside it says each camera cut the title marks (`camera cut`, `larp-hle` `camcuts.rs`: who led, who leads) and each fresh start of the upscaler (`upscaler: history`).

- `g.monitors()` shows how all stand; `g.monitors("all off; grain on floor=2")`, `"mask 0 0.7 0.2 1"` (left top right bottom: not looked
  at there), `"forget"`. An event needs `value >= floor` and `value >= usual x times + plus`, `run` pictures long.
- `g.events(after)` lists them, `g.event(e)` shows one, `g.fault(e)` keeps it.
- Hunt with the interface off (`g.feed(hud=False)`; the hunts do it).

## Switches while it runs

`undo = g.switch(text)` and `undo()`. The same words serve `g.ab` and `g.sweep`. See [visual debugging](visual-debugging.md) for the gradient, exposure and reset trials.

| | |
|---|---|
| `skip:<hash>,<hash>` | these programs' draws, dispatches and indirect calls are left out (`larp-gpu` `pipeline/live.rs`) |
| `put:<stage> <hash> <file>` | compiled HLSL in a program's place, with the bindings of the one the build has |
| `set:<option>=<value>` | an option for this run alone, the file untouched; `g.settings()` lists them with their choices |
| `cuts:+word -word` | larp's recording cuts |
| `do:<commands> undo:<commands>` | the trainer's |

- A program that writes buffers may feed indirect arguments to the card: `g.pin` leaves those out of its sweep unless told `everything=True`,
  and a run that did so may lose the device.
- `g.programs()` says what each program met can write; `g.run_here()` which work in this view and their time.
- `g.dump()` writes one frame's operations and every target as a picture.

**A program's code** (`g.source(hash)`, `probes/liveshader.py`): our replacement's file where the build has one; else HLSL made from what the
card runs (dxil-spirv, SPIRV-Cross, then the heap's views, the wave size and the tables between stages put back), in `Work\live\programs`.
Names are numbers, bindings and behaviour the program's own: change a line, `g.shader(hash, file)`, look. It is compiled again and held
against the program at once: 149 of 160 of all kinds come back whole, the others say in their second line why they are to be read only. Put
back unchanged, the picture stayed within what the view does by itself (c3live13); for a small effect compare with the unchanged file, not
with `none`. The title's mesh programs mostly run as vertex programs here, and come as such.
A fix that is proven becomes a replacement in `shaders\replace` ([shaders.md](shaders.md)). The title's own bytes lie beside it (`.cdxil`:
`dxc_xs -dumpbin`). Without a game: `python probes\liveshader.py <file.dxil>`.

## Films

Every present of a stretch, saved bit for bit, to go through frame by frame: flicker, crawling edges, pop-in, a flash of one frame.

- `g.film(4)`: the whole picture, 1280 wide (`width=` up to 2560); `part=(left, top, right, bottom)`: that part **pixel for pixel**;
  `during=lambda: g.drive((x, y))` ends with the drive. Use `g.film(4, during=lambda: g.setting("upscaler", "dlss"), minimum=True)` to cover the reset. `hud=True` includes the title's interface. The world stays held or going.
- **No present is missing**: where the card or the disk is behind, the game waits (`larp-gpu` `livefilm.rs`, dev builds). `missed` says so if ever. One of another size: `film.others`.
- `g.film_past(4)`: what was just seen, from the feed's pictures still in memory (some 10 s at 640 wide).
- `g.film_ab("none", "skip:<hash>")`: the same view under two switches, and one video with both beside each other.
- **Every fault kept has one** (`live.Film("flicker-003")`), and `g.check(fault, film=True)` films it again: before and after a fix.

`film.tell()` reports where and when flicker repeats and shows the worst moment with changes magnified eight times.

| | |
|---|---|
| `film.flicker(part)` | for each frame `mean`, `most`, `where`; `worst` frames, `places`, `period`. With a moving camera beside the motion |
| `film.flashes(part=None, step=32, percent=1)` | source frames with at least that percent of pixels brighter or darker than both neighbours by `step` grey levels. Counts skipped triples across gaps. Check candidates at a fixed camera. |
| `film.look(frame, part, n, times)` | `n` frames round one and the change to each |
| `film.sheet(first, n, part)`, `film[i]`, `film.pictures(first, n, part)` | frames beside each other; one; an array |
| `film.trace(part)` | a part's light in each frame as a line |
| `film.rows["ms"]` | each present's figures: times, camera, light, the monitors |
| `film.watch(fps, part)`, `film.beside(other)` | videos for people (`watch.mp4`): 10 frames a second (0: true speed), each frame's number, time and flicker, and beside it where it flickers |

They lie in `Work\live\films\<name>` (`film.mkv` H.264 without loss, `frames.csv`, `film.json`), some 0.5 MB a frame at 1280 wide.
After `live_stop`, use `live_film` or `python probes\live.py film <name> ["code"]` without the game or lock. Films exclude generated frames.
The source can include a frame withheld from display. Delete films you no longer need.

## Where the time and the memory go

- `h = g.heap()` gives the write-combined heap in bytes. Check `h["valid"]` first. Compare `large` (counts by size ≥250 MiB), `used` (title charge), `allocated` (requested) and `gap256` (largest aligned hole) across settings changes.
- `g.perf()`: frame time, the card's and its idle part, the processor by thread, and which holds the frame up.
- `g.card()`: the card's time by program (timestamps round each stretch of work; they cost some themselves).
- `g.cpu()` samples thread and function times at 1 kHz. Look up title addresses with `mcp__ghidra__decompile`. Use `waits=["render"]` for render waits.
- With `LARP_TEXTURE_HOLDS=1`, `g.texture_holds()` lists texture charges by creation ID in one dev run. Check `valid` first. Compare `objects` by ID, use `bytes` for charges and `holders` for possible owners. Busy or changing scans can miss owners.
- `g.memory()` prints changes. `g.memory_bytes()` returns exact counters without moving that baseline. Layer totals include free space. `g.hitches(20)` lists long frames. `g.lights(x, y, m)` and `g.power("fadf760e")` cover lights and power grids ([lmb-ports.md](lmb-ports.md) "Far windows at night").

## When it cannot do what you need: extend it

**Any session may, and should** (the user, 2026-12-28): what your question needs and these tools cannot do is added to them, in your own
branch, rather than written as a script of your own. The next session then has it too.

| What | Where | Needs |
|---|---|---|
| A figure of a part of the picture (`g.meter`, `g.ab`, `g.sweep`) | `METERS` in `probes/livetools.py` | nothing |
| A tool made of what is there (`g.…`) | a method of `Tools` in `probes/livetools.py`; for films `probes/livefilm.py` | nothing |
| A monitor that watches every picture | `Addons/live/src/monitors.rs`: `values!`, `GROUPS`, `RULES`, `figures`, a test beside the others | `-Dev`, 3 s |
| A request to the host (a counter, a switch) | `Addons/live/src/tools.rs`, and `larp-gpu` `ask.rs` for what lies there | `-Dev`, 10 s |
| A command of the game (a car, a place, a camera) | `Addons/zrox/game/mods/trainer/src/live.rs` | the trainer's build |

- **Add, do not change**: what is there keeps its name, its arguments and its answer; new arguments come last and have a default; a new
  column goes to the end of its list. Others' code and the faults kept rely on them.
- `python probes\test_live.py` (1 to 2 minutes; no game, card or lock) plays the client against a stand-in of the game: it has to pass, and a new tool gets a case there. `-Test larp-live` for the monitors.
- The first line of its docstring is what `g.help()` shows: what it answers. Its row goes into the table here.
- What only a dev build may have stays behind the feature `monitors`; the pipeline index's own files are never touched for it ([pipelines.md](pipelines.md)).

## In your own runs

Every session's runs, by their tag (`Work\live\run-<tag>.json`), so that none plays another's by mistake:

| | |
|---|---|
| Your own build, played live | `start` with `--exe` and `--worktree`: your worktree's `Run.ps1` and its `target\shader-replace`, where replacement shaders you changed lie. Without it the main checkout's |
| A run you script (`VICTORY_*` switches) | `Run.ps1 -Live`, then `wait <tag>`: everything `g` can do, but the script goes on beside it |
| A benchmark | `Run-Bench.ps1 -Live`, then `wait <tag>`: watch and measure only, its flight takes no input. The feed costs it 0.3 to 0.9 ms a present: no `-Live` where the figures count |

- The build has to have main of 2026-12-28 or later merged in; `start` refuses one without the line before it takes the lock.
- `wait` (`live_join`) returns as soon as there is a player: a script or a benchmark may still be on its way to its place. A run that
  `start` did not begin is never held between two pieces of code and ends when it would have ended.
- One game at a time: whoever comes second waits for the lock. Another session's run is not yours to join, hold or stop.

## What `g` can do

| | |
|---|---|
| Look | `g.see()` now, `g.see(screen=True)` with larp's own F10 menu and F3 stats; `g.zoom(u, v)` pixel for pixel; `g.strip(2)` the last seconds; `g.burst(8)` pictures one after another; `g.heat(2)` where it flickers; `g.sheet(states)` |
| Watch | `for s in g.each(5):` each present's state; `picture=True` with its picture (`s.picture`); `g.when(lambda s: s.flicker_most > 30)` stops the world there and shows what led to it |
| Measure | `g.measure(5)` frame times, light, dark, flicker; `g.log()` every present of the last ten minutes as arrays; `g.past(3, 20)` pictures already gone by |
| Go | `g.tp(x, y)`, `g.do("car banshee")`, `g.walk((x, y), ..., run=True)`, `g.drive((x, y), ..., speed=20)`, `g.settle()` until the place has loaded |
| Camera | `g.look_at(x, y, z)` the game's own by the stick; `g.cam(x, y, z, yaw, pitch, fov, ms)` ours; `g.cam_here()` holds it where it is; `g.do("cam off")` |
| Hands | `g.pad(ms, "a+rb", lx=, ly=, rx=, ry=, lt=, rt=)`, `g.tap("x")`, `g.key("F10")`, `g.pointer("mouse 0.5 0.4 left")`, `g.release()` |
| Point | `g.pick(u, v)`: what of the game stands at that place of the picture, and where (never the player); `g.project(x, y, z)`: where a place stands in the picture |
| Switch | `g.cuts("+word -word")` larp's recording cuts while it runs; `g.do("weather off")`, `slow`, `time`, `traffic`, `rain 1 1`, `wet 1` ([rain.md](rain.md)) |
| Note | `g.mark("text")` a line in the run's log with the present's number |

`s` has `x y z heading vx vy vz speed health in_car car car_health car_up cam_x cam_y cam_z cam_yaw cam_pitch cam_fov clock
weather_to rain rain_heavy wet soaked lightning strikes slow wanted cutscene menu peds cars ms making drawn` and what was measured (below); `menu` is the mod menu's. After
`g.state()`, `g.about` has `paused` (the title's own menu), `f10`, `rate`, `missed` and the picture's size.

What was measured comes a present or two later: `g.each(picture=True)` and `g.when` have it, a plain `g.each()` may not (`None`).

## What is measured

In each picture of the feed (`Addons/live/src/watch.rs`), 640 wide unless `g.feed(width)` says otherwise:

| | |
|---|---|
| `light` | the mean, of 255 |
| `dark`, `white` | the share of pixels under 5 and over 250, of 100 |
| `broken` | pixels that were no number (magenta in the picture) |
| `change` | the mean difference to the picture before |
| `flicker` | the mean of abs(this - 2 x the one before + the one before that): what comes and goes counts, an even change does not |
| `flicker_most`, `flicker_at` | the largest mean of 16 x 9 tiles, and which (row by row) |

**The camera must stand still** for `flicker` to mean a fault, and the world should be held (`g.hold()`) to leave out what moves by itself. `g.heat()` sums it for each pixel.

`ms` is the time between two presents at our Present, not at the screen. For frame times that are compared, `g.feed(320, 8)` first (the feed costs some), and judge by pairs in the same run.

## The picture

`crates/larp-gpu/src/livefeed.rs`, called at the title's present beside the meters.
- The title's picture (with its interface or not) is made smaller by a compute program into a buffer of ours, on a list of its own; six are on their way at once. One that finds none free is left out and counted (`missed`).
- A still (any part, up to 3840 x 2160, pixel for pixel or smaller) is the picture the title handed over: before larp's own menu, stats and gauges, frame generation and Windows. A still of
  the finished screen (`screen=True`) has the first three; what the last two do is in none. (While FSR generates, that one frame goes out without a generated one before it.)

## The hands

`larp_hle::modules::vinput::live`: a pad and keys held for so many milliseconds, joined to what the player holds, at the
title's next poll. What is held runs out by itself: a loop that stops lets go. The title's right stick turns its camera by nothing below
0.4, by 7 degrees a second at 0.5, 42 at 0.75 and 160 at 1; `g.turn` goes by that.

## How fast it is

c3live1, 2026-12-28, 26 to 40 presents a second in the city, 4296 x 1800:

| | |
|---|---|
| Presents seen by a loop with pictures | every one, none missed |
| Age of a picture when the loop has it | 26 ms |
| A request and its answer | 0.14 ms; a command of the trainer some 50 ms (its step) |
| From the stick to a changed picture in the loop's hands | 95 to 157 ms (the state says so after 45 to 93) |
| A place across the map | on its ground after 0.6 to 2 s, loaded after 4 to 8 (`g.settle`); a car after 0.4 s |
| What the feed costs | 0.3 to 0.9 ms of a 42 ms present, three pairs |

## The start

`start` leaves out what a look at the picture does not need: Streamline (`LARP_STREAMLINE_DIR=none`: some 7 s; it is set up when `--env` names
`FRAME_GENERATION` or `STREAMLINE`, and in every scripted run), presses the menu's button every 1.5 s, and lets the title's clock run up to
0.1 s a frame while it loads (`clock`, `larp_hle::gametime::least_step`), whose waits are counted on that clock. In play it is its own again.
In play after 75 s (c3live11, 12), 111 to 129 s where the build's pipelines have to be looked through first (c3live10, 13).

## The page

`Addons/live/src/page.rs`: a page of memory the host and the trainer share, its address in `LARP_LIVE_PAGE`. The host puts a
command there and the trainer its answer; the trainer writes the state at each of its steps, some 30 a second, so a
present's state is up to 33 ms old (`step` says which).

## Commands

The trainer's half (`Addons/zrox/game/mods/trainer/src/live.rs`), one a line or between `;`, in order, each followed to its end; one
that fails ends the rest. `g.do("help")` lists them. What it does not know goes to the menu's own test steps (`testhook.rs`).

- `tp` lands on loaded ground, in the car if there is one, and watches for ten seconds that the game does not draw him back.
- `car name` makes one and sits him in it. `drive` and `cruise` are the game's own driver; `g.drive` is ours, by the pad.
- `cam` is a camera of ours (`cam on`: one that hangs on the player), the world loaded around it. Over 5 m or 30 degrees at once is a cut to the title, also with `ms=0`.
  The jump of the title's own camera after `tp`, `put` and `cam on` is one by us (`camcuts.rs`, "by us" in the log's `camera cut`; the trial `jumpcut=0`: none).
- `slow 0.001` all but holds the world; 0 is not taken. After keys (F10's too) the pad does not move him, `g.key("W")` does (c3gtap3).
- `ray` is the game's own line through its collision. Angles are degrees: 0 looks north (+y), 90 west (-x); pitch is up.
- `native 0xhash [values]` asks a command of the title's scripts: bits, a number and a fraction come back. `me` says cash and bank too.

## The line

`Addons/live/src/serve.rs`: a socket on 127.0.0.1, on a port Windows picks. The port and a key made at each start stand in the
info file (`LARP_LIVE=<file>`; switched on in F10, `live\live.json` in the data folder), and a connection whose first line is not `hello <key>` is
closed. A request is a line; the answer is `ok <text bytes> <bytes>` or `error <text bytes> 0`, then those.

- **Big answers do not go over the socket** (`shared.rs`): after `shared on` one of more than 16 KB is `ok 0 0 <text bytes> <bytes> <name>`, and lies, text first, in memory of that name, made
  for this connection and this user alone, which grows as needed and goes with it. Windows hands on what a loopback socket is given in one put-off call on one
  processor: up to 75 ms for a still, and the sound stood (c3hunt25, [chapter3-play.md](chapter3-play.md)). `live.py` asks for it; an older exe refuses, and it stays with the socket.
- To compare: `g.shared(False)`, `g.shared()`. Counted in `g.about` (`big_shared`, `big_socket`, `..._mb`) and said every 6 s: `live: big answers in the last seconds`. Without a game:
  `-Test 'larp-live:big_answers_measured --ignored --nocapture'`: of 60 answers of 18 MB 11 or 12 made a time-critical thread's sleep up to 69 ms late by the socket, none by memory over 2 ms, in 18 ms each for 51 to 61.

`state next pad key pointer release do feed still frame frames log flicker cuts mark idle quit shared`, and in `tools.rs`
`watch events event leave put programs code card sample threads memory film dump setting clock lights`

## What it says

- Start: `live           ready (port n, this PC alone)`, or `not available: <why>`; `live: the line is open`.
- `live: mark: <text>` where `g.mark` was called; `live: the game took him n m from where he was put` after a landing undone.
