# Status (edited in place by the orchestrating session; last 2026-12-31)

What is true now. History of how it got here: `docs/history/`. Runs: [runs.md](runs.md).
Decisions in force: [decisions.md](decisions.md). Agents put status text in their reports; the
orchestrating session folds it in here. Figures name their run; anything else is marked.

## Core 3 (larp) is the base since 2026-12-06 (the user; [core3.md](topics/core3.md))

- The only system since the cleanup of 2026-12-06 (cores 1-2 in git history only); every cache,
  data, log and build in the main checkout ([workflow.md](topics/workflow.md) "Where things live").
  Upstream branch `larp-upstream`. Its device losses (larpplay1, larpplay2) ended with the author's NVIDIA shader heap profile (matched by file name: every `larp.exe` has it):
  larpplay3 17 min, no loss; the title's frames 23 fps median (present median 43.1 ms), frame
  generation 2x through Streamline.
- **The real-world bench runs on core 3** (runs c3bench1-7 in runs.md; widescreen, traffic,
  people). The mesh clamp path cost ~80 ms of card a frame (c3bench2): off. Play: `GTA6_Larp.bat` or `probes\Play.ps1` (the play build `target\release\larp.exe`, the cache `Cache`).
- **Round 1 of the C3 lines is merged into main (2026-12-06), built and tested; in the bench runs
  so far** ([core3-additions.md](topics/core3-additions.md)): clock, game time ceiling, widescreen
  4296x1800, meters; the bench (real world, its page in F10 > Addons, Run-Bench); larpplay3's errors
  fixed from causes; DLSS 5 through NGX DLSSNR (off by default; in the game since dlss5fix2), frame generation after steady frames; C3PORT, `LARP_SIXTY` (off). Topics core3*.md.
- The frame is a chain at the recording's pace, the processor full. On: cut `jobs` (c3bench15 -3.35 ms),
  C3RUNS, `long+pace` (c3beat2 -5.6..-6.7 ms a phase), C3DROPIT's ports (c3dropit4 54.0 -> 46.0 ms,
  no frame generation), job workers at normal (`level`, c3ready1 -1.75 ms); `defer`, `ready` off; crash
  recorder off ([dropit-ports.md](topics/dropit-ports.md)). Next: Streamline's frame-timer resets, frame generation's switch-offs.
- **C4NATIVE (2026-12-27, [core3-card.md](topics/core3-card.md), [core3-cpu.md](topics/core3-cpu.md)), on main and in the play build of 22:14, not
  released; the line is closed (the user):** the title's renderer calls straight on the host's lists, longer lists, its mesh programs as vertex programs, builds
  joined. The play build (c4play1, frame generation off): 26 fps at suburbs-south, 33 to 42 at three other places; the 5800X3D sets the frame, the card
  about 18 ms (before 21): no 50 fps on it. Next: `probes\New-Cpu.ps1` on the 9950X3D2. New profile: c4pgo2. Not seen: night, indoors.
- **DLSS: Quality with model M by default (c3dlss2-3, [lmb-ports.md](topics/lmb-ports.md));** native (DLAA) whole, at most 4096 a side, on the tensor cores (C3DLAA, [dlaa.md](topics/dlaa.md), on main, not in the play build of 04:43; with Ray Reconstruction too, c3dlaa2: card +10 ms, frame +1 to 2 ms). Ray Reconstruction is a choice in F10, with raw reflections (C3RR, C3RAW, 2026-12-25, in the play build of 16:59, c3rawplay, [ray-reconstruction.md](topics/ray-reconstruction.md)). Open: raw reflections on wet roads not seen.
- **C3LMB (2026-12-21, [lmb-ports.md](topics/lmb-ports.md)):** larp-more-better's ports and ours; the benchmark's world follows its
  camera; lod_scale 2; the fast build from a profile. Against main (c3lmb37): the same
  frame (17.9 and 17.5 fps moving, lows within each other), detail 46-72 % up, nothing turning sharp along the way; at main's
  settings 22.5 fps. Open: the frame (16,300 draws a frame with lod 2), blocky sun shadows of thin poles near the camera (at both
  sizes), the 2 s after a camera jump, the title's reset of 2 to 3.6 s at a changed size, WARN windowwatch (at the start).
- **C3BV (2026-12-22, [bv-ports.md](topics/bv-ports.md)), on main:** bandaid's and vodka's frame time; -3.1 to -4.2 ms of 52.5, p99
  85-91 -> 75-81 (c3bv5, c3bv7), c3bvmain1 clean. Released: v2026.12.22. **C3V9
  ([v9-ports.md](topics/v9-ports.md)), on main:** vodka 0.9's, about -1 ms of 45 and fewer long frames (c3v9a, c3v9b); the play build has its profile again.
- Mod menu: Z-ROX plus5 (their free camera, Key bindings; ours the money rows, the benchmark's spots, the Xbox button); hotkeys off but F4, its clash
  check names our F10 keys; the menu stands right of the F3 stats. F10 > Addons > Benchmark: parts or all, any number of runs. Menu and benchmark used in c3menu2.
- **C3SHAD (2026-12-23), on main, in the play build:** the play's freeze fixed (C3FREEZE), lamp shadows held at Low (c3shad11, 12); **C3LAMP and C3D5 too (780c4f6):** they work at every level ([lamp-shadows.md](topics/lamp-shadows.md)), DLSS 5 behind the tone mapping (c3playcheck2). The start-up helper no longer freezes runs from a terminal (C3FRONT2, c3front4). XeLL's refused frames after a death are gone (C3XELL). Not released.
- **C3OPEN (2026-12-24, [history](history/core3.md)), on main, in the play build; released with all since v2026.12.22 as v2026.12.24 (c3release4):** no dropped draws, no freezes or caught mouse by a console of larp's own, no long frame of XeSS's at the
  start (c3open3), Freeze time gives way to the story (c3open7, 9; a real scene not seen yet), no ERROR regions (c3open11), no first draw of new programs over 100 ms once the pass has made them (c3open8: 0 of 168, before 320 of 691). Open: the title's own 0.5 and 0.8 s frames at a respawn (c3open4), the world's first frame (0.3-1.8 s in c3open8, 9, c3release4).
- **C3SPOTIFY (2026-12-25, [spotify.md](topics/spotify.md)), committed (66adab3, c284cb9, fda4879, 57ef57f), in the play build:** the user's Spotify on the car's radio (c3spot10, 11; a station of its own since 2026-12-27 22:14: C3MENU3 below) and in an app on the phone with search, library and queue, by keyboard and by pad (c3spotfinal, that very exe), played for real on the user's account. Search, the user's own playlists and Discover Weekly work with their Client ID (c3spotreal). Round 3 (every function tried, 18 faults fixed: c3spotkeys, c3spotpad2, c3spotcar, c3spotback) works in the play build of 18:38 (c3spotplay). A list that was shuffled once no longer comes on shuffled with the button off (live test). Open: a call over the app. **C3CH3 (2026-12-25, [chapter3-play.md](topics/chapter3-play.md)), in the play build:** the crash of the user's chapter 3 play (the title's instance pool: 20,000 -> 40,000; 21,930 in use in c3ch3run8 at the user's settings), a second one behind it (the title's list of all it draws written past its end: 47,500 -> 64,000 with an end; 47,632 in c3ch3run7), the crackling sound (a ring of 4 blocks -> 8: no silent period in seven runs, 51 with the title's in c3ch3run8). Its short freezes were first draws of new effects, all made now. Open: chapter 3 itself not played since, nobody has listened; the stop of 18.5 s was the whole PC's, cause unknown; one ray-tracing structure without a record (the next line of it says why). **C3XE2X:** with XeSS the menu offers only off and 2x, all that Intel makes on this card (c3xe2xb). All of these and Ray Reconstruction are released as v2026.12.25 (c3release5).
- The hang (c3bench5): a title lookup with no exit (C3HANG guard in; it caught the lookup 16 times in run c3lmb14, which went on). Open: pixel watch; frame recorder.
- **Input (C3TRUEKEYS, 2026-12-10, [controls.md](topics/controls.md)):** truekeys' native keys and mouse, its keybinds, F10 > Controls (truekeys3-6); driving, shooting and a real pad not seen in a run.
- **C3NIGHT (2026-12-28, [bounced-light.md](topics/bounced-light.md)), on main, in the play build of 2026-12-28 04:43, not released:** walls that flashed at night and
  openings that crawled in grains, gone in runs of the user's own building (c3night16, 17, that very exe c3night26); frosted panes are frosted (no console picture compared); the title's best level of bounced light was our default until C3LIGHT put its own `medium` back;
  raw reflections on car paint keep 91-93 % of their light (80-83 before). Esc closes the car's radio menu, Spotify plays as loud as the stations: both for the user to try.
- **C3EHOOK (2026-12-30, [enginehook-ports.md](topics/enginehook-ports.md)), on main, in the play build of 2026-12-30 09:38, not released:** EngineHook 3.2's useful parts and the scene item begun at once: -2.15 +- 1.18 ms by day, -1.68 +- 0.60 by night (c3ehook2, 3), fast turns sharper (c3ehook4), sixteen guards, none seen acting. Not seen: HDR, a long play.
- **C3THIRDS (2026-12-30, [ray-reconstruction.md](topics/ray-reconstruction.md)), on main, released with v2026.12.30, in the play build:** reflections no longer yellow-green at native 3840x2160 with raw reflections (c3rec2).
- **C3GLIDE (2026-12-30, [grain.md](topics/grain.md), [benchmark-flight.md](topics/benchmark-flight.md)), on main, in the play build of 2026-12-30 09:55 (that exe not run yet), not released:** far lights no longer smear or blink in the benchmark's flight (blink5, glide4). Open: small white roof lamps that come and go as they rise from behind a nearer roof.
- **C3LIGHT (2026-12-29, [grain.md](topics/grain.md), [lamp-shadows.md](topics/lamp-shadows.md), [bounced-light.md](topics/bounced-light.md), [smoove-ports.md](topics/smoove-ports.md)), on main, in the play build of 2026-12-29, released with all since v2026.12.25 as v2026.12.29 (c3release6):** the user's list of grain, boiling and shadow faults, each cause named by switching in live runs (c3light1 to 49). Fixed: the net over the whole picture, the grain on lit walls at night, the dots in far nets and fences, lit openings, lamps on water (their light held by the title's own rule), green and red glass, lamp and sun shadow edges (both by rays by default, with people's hair in them; the lamps' cost the card 2.6 ms), headlight shadows' blocks, far shadows of small things, leaves' motion. Presets and all quality rows stand on F10's Quality tab; the car's radio keeps its station from car to car (F10 > Addons). Open: thin leaves and railings against the sky still move at their edges (a fifth less than the title's own cut), relief half a metre from the camera is faintly grainy ([grain.md](topics/grain.md) "What is left").
- **What C3LIGHT costs (measured, frame generation off, suburbs-south and downtown):** by day 27.1 fps for the 29.9 of the play build of 2026-12-28 (36.93 for 33.40 ms), by night 27.7 for 32.5 (36.15 for 30.75). It was 23.9 by day before far lists of plants left the ray-tracing scene (c3fpsnewday, c3fpsnewday2, c3fpsnewnight). What is left is mostly the processor's work for structures that change: 178 to 666 a frame for 36 to 56, 2.5 to 5.5 ms for 1. Next, none written: index buffers kept, no copies of positions for the sun's structures, the work on several threads, one ExecuteIndirect for all, a short way for updates of nothing new (some 3 ms together, estimated from the code); trees bending within 64 m for 128: 2.5 ms (c3fpsturn3), far tree shadows stand still.
- **C3CRASH (2026-12-29, [chapter3-play.md](topics/chapter3-play.md)), on main, in the play build:** a fault of the title's own that ended six of the flights of 2026-12-29, two of them with the build of 2026-12-28: a character's animation records outgrow a 16-bit size and are written over other memory. A guard ends the block in time (c3crash3, c3crash4: 80 jumps, no crash; in the second 694 times past the size). Not known: which character it is.
- **C3PT (2026-12-29, [path-tracing.md](topics/path-tracing.md)), on main, in the play build:** path tracing for the bounced light after Tequila, an option, off by default.
- **C3LIVE (2026-12-28, [live.md](topics/live.md)), on main, in dev builds alone: no release or play build has any of it (2026-12-29):** `probes\live.py` plays and watches the running game in real time (`Build.ps1 -Dev`, 10 s a change), finds, pins, films and proves faults by itself: `g.patrol`, `g.check`, `g.pin`, `g.source`, `g.shader`, `g.ab`, `g.recheck`, `g.film`, `g.cpu`, `g.card`, `g.memory` (c3live10 to 13). Use it before a scripted run. Open: rain, indoors and missions not hunted through yet.
- **C3TU (2026-12-27, [title-update.md](topics/title-update.md)), on main, in the play build (c3tuplay; it has C3FIDELITY too), not released:**
  the title's own faults that Rockstar's later updates name, fixed from 1.0.2.1's code. Four ways a script's weather stays: gone in a run with
  ours on, there with it off (c3tu4). Twenty changes of its scripts (a hub's stopped clock, black screens, Power Play, stores and bars that
  missions keep): loaded and playing, none seen to act yet; the line `title update acted` names each that does.
- **C3MENU3 (2026-12-27, [ui.md](topics/ui.md), [addons.md](topics/addons.md)), on main, in the play build of 22:14, not released:** F10, F3 and the
  Z-ROX and first-person menus in one style ([design.md](topics/design.md)); Enter game goes on into the game; two entries of ours in the title's
  pause menu (c3menu2, c3menu6); every add-on in `Addons/<name>/` with its switch in F10 > Addons; F3 costs nothing to be seen (c3menu3); GTA+
  and the editions' bonuses on and off in the running game (c3menu4). Spotify is a station of its own now, no longer on WKTT (c3menu7).
  Not seen in a run: the station on the user's account, WKTT with its own songs, the menus in HDR, the mouse in the first-person menu.
- **RT off (C3NORT, merged to main 2026-12-15 (a1b83e3), [ray-tracing-off.md](topics/ray-tracing-off.md)):** F10 switch, off by
  itself below tier 1.1. Default fixes `LARP_NORT_FLAGS` 0xeba9. The play exe does not have this merge until it is rebuilt.
  - Fixed, each shown by switching in one run: the glass, mirror and stove window flashing and the squares in the picture frame
    (c3nortroom91); ghosts and specks in the door's glass at night, lamp shadows washed out (c3nortnight96); the deck door's
    reflection on the floor, the living room's light by day after a night load (c3nortr97d, c3nortr97n); Jason's trail at the
    doorway 3.7 -> 1.5 %, RT 1.2 (c3nort98walkc, c3nort98walke).
  - Open: the bathroom far too dark by day (bits 10 + 12 fix it, off: with the living room's fixes they bring the trail back, why
    is not known); 0xeba9 itself run at noon only; the glow on the gloves, the blocks on the bathroom window and the far
    treeline's flicker not reproduced; the window's reveal dark, the rug at the sill, the kitchen darker and pinker than RT's;
    long frames of 0.2-0.7 s (c3nortnight96, c3nort98walk, c3nort98walke), cause not traced; outdoors not looked at since round 77.
- **Pipelines (C3COLD, [pipelines.md](topics/pipelines.md)):** all 102,843 at a first launch's menu (38 min);
  warm: input after 3.8 s, world at 42.0 (before 19.4, 45.0). Next: the title's own 25.4 s of loading.

## Core 2 when paused (2026-12-06; agents C2PIPE, C2FRAME, C2PIC)

- **Warnings**: rb9 none (C2WARN 6 in). **rb9 lost the HUD and minimap** in all shots (v20 suspected, C2PIPE). Wedges: rb9's census named far
  wider mesh calls with unreadable p4 root views (C2PIC 3). `VICTORY_CORE2_EARLY_SPLIT` gave nothing (rb9 on/off windows): stays off.
- **Picture faults** (check24-39) left open with core 2: the Key Lento tree and road patch, stretched draws, flying
  cables; the details are in this file's git history before 2026-12-15 and topics/picture-faults.md.

## Goal

The title (`game_scarlett_master.exe`) on this PC (RTX 5090, 16 hardware threads) at native 60 fps in real play (traffic, driving, 15-40 min sessions; the user, 2026-12-06), with the
console's picture and no faults, ray tracing on the RT cores. Core 3 (larp) is the road there since 2026-12-06; core 2's design: [core2-sixty.md](topics/core2-sixty.md).

## Numbers now (the user's save, release builds)

| Build | fps in the world | Frame | Run, notes |
|---|---|---|---|
| Core 1, RT off | 17.9-19.1 | 51-53 ms | rel-base; the CPU is the wall |
| Core 1, RT on (launcher; stages 1-2 trace with ray queries) | 8.3 | ~122 ms | c1rt1: GPU busy 50.4, idle behind CPU 71.5; halo (below) |
| **Core 2, RT on (shader walks of the console BVH: release runs use `-RtQuery 0`; RT cores only in the `-RtQuery all` diag runs), world 17:50, workers lever, 256 segments, shared roots by turns: the baseline** | 16.9 | median 52.9 | core2rec7: sharing turns 51.8, own 57.2; chain 78; `R` 31.4; card 47.1, idle 9.9 |

- Frame ≈ (chain + `R`) / 2 with one flight; the card's time is on the chain. Never judge frame times in a `VICTORY_CORE2_PAGE_CHECK=1` run or with `VICTORY_CORE2_WATCH`
  (core2rt4: ~700 ms a frame).

## What works and what is broken

- **Picture, core 2 with RT on: worse since the walks trace** (all measured from shots unless
  marked):
- **Halo**: a bright rim ~10 px wide on the sky side of every silhouette against the sunset sky (trees, far islands, Jason) in core2rt4 and c1rt1;
    none in core2sp1 or core2rt1 (walks read a texture record, traced nothing). Core 1 traces with ray queries (stage 2), core 2 with the emulated
    walks: both show it, so the way of tracing is not the cause; what both share is (structures, the title's RT programs as translated, the
    builder). The indirect-light stand-in is not it (`VICTORY_AMBIENT` unset in the probe scripts, no stand-in line in the logs).
    ([topics/ray-tracing.md](topics/ray-tracing.md) "The picture with the walks tracing")
  - **core2sp2's gray area**: in shots 1-2 a flat gray area with a straight diagonal edge where
    the dusk sky should be, the palm crown jagged in front of it. Cause unknown. Ruled out by the
    run's counts: C2V5's dimension-11 rule (5 structure views in the run, all of no resource).
    C2RS's pipeline cache reads sound in code (`fits` asks the title pipeline and formats; the
    index is kept whole). Shots 3-9 caught the desktop.
  - **Jason's head**: a flat card over it in core2c3 (4 of 11) and core2rt3 (9 of 9); right in
    core2rt1, rt2, c3off, mm1-mm3, sp1, rt4, sp2. Cause unknown; the compute queue is not it.
- **RT walks trace the title's structures** under core 2 since ef7b07a (core2rt4: found 195 of
  225, a texture record 0; core2sp2: found 1,247 of 1,724, programs not named 477). Top levels
  with absurd bounds: 12 of 24 sampled (core2sp2), 5 of 20 (core2rt3): unexplained.
- **PC controls** (menuap1, controls.md): menu Apply/Restart, native DS4 confirmed; vehicle mouse, map not.

## Open problems, ranked

-1. **The player's core 2 sessions end** (play1203a-c, runs.md): the title's watchdog at 86 min
   (barrier 0x779747d8 unsignalled 30 s), removed devices at 12 and 20 min (no Xid, no TDR); no
   log, no cause. Since 2026-12-04 logs, DRED `faults` and core 2's held waits are kept
   (workflow.md "Debugging a removed device or a hang"): read the next ending before any fix.
0. **The picture with the walks tracing**: the halo, core2sp2's gray area, Jason's head. Each
   needs its cause from code (the title's in Ghidra, ours, core 1's) and a measurement that names
   the program or draw, before any run.
1. **The card's tracing time**: card exec 35.4 ms (core2sp2), over the 33 ms goal on its own;
   no split by program yet with the walks tracing.
2. **List calls**: D3D12 on ExecuteIndirect 16.9 ms (joining executions needs a census first:
   runs with the same pipeline, signature and root words over contiguous records); lookup ~4.5;
   ray-tracing gives 2.69 (`VICTORY_CORE2_RT_RECENT` aimed under 1 ms: not met).
3. **The read set with the walks tracing**: a page-check run after ef7b07a.
4. **RT under core 2, soundness**: stages 1 and 2 off under core 2 in code (decisions.md).

Parked: C2C's queue hazard, stale buffer records, the 166 ms streaming hitch, DLSS. No PIX.
Core 2's unconfirmed assumptions: each core2 topic's "Unconfirmed" section (paused with core 2).

## Active branches and agents

[C3HUNT visual checks](topics/visual-debugging.md) branch off 919619e2. Run 103 stalled at the experimental b48d dispatch. That path is removed and the retired binaries rejected (b9f9081f). [Crash diagnostics](topics/workflow.md#debugging-a-removed-device-or-a-hang) are opt-in. Run 68 checked rainy sky and night shadows, 80 removed the bathroom starburst and pulses, 88 verified the guide guard and 116 reduced daytime clipping. Open issues include the night mirror, mat flicker, the club floor pulse, distant rooms on first approach and the wet tank rim. Run 127 averaged 32.96 fps versus 33.10 in play. The southern suburbs route accounts for 25 of 35 frames over 50 ms. The user set aside the pause while changing settings.

## Next steps

1. Evenness: C3PICTURE on (c3pic4); DLSS-G one-frame switch-offs; WindowBefore (C3TAKES: asker).
   Core 3's next play: map opens (C3MAPCRASH); C3HITCH 2's `in_time` vs `late`, long frames >= 150 ms named; C3VIEWS `shapes` flat.
2. Sizes: output 3440x1440, render 2288x960 by default (DLSS Quality, M); why 0.75 pops more than 0.667 and native is open.
