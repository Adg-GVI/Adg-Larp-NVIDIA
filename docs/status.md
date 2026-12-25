# Status (edited in place by the orchestrating session; last 2026-12-25)

What is true now. History of how it got here: `docs/history/`. Runs: [runs.md](runs.md).
Decisions in force: [decisions.md](decisions.md). Agents put status text in their reports; the
orchestrating session folds it in here. Figures name their run; anything else is marked.

## Core 3 (larp) is the base since 2026-12-06 (the user; [core3.md](topics/core3.md))

- The only system since the cleanup of 2026-12-06 (cores 1-2 in git history only); every cache,
  data, log and build under `E:\CGBJ` ([workflow.md](topics/workflow.md) "Where things live").
  Upstream branch `larp-upstream`. Its device losses (larpplay1, larpplay2) ended with the author's NVIDIA shader heap profile (matched by file name: every `larp.exe` has it):
  larpplay3 17 min, no loss; the title's frames 23 fps median (present median 43.1 ms), frame
  generation 2x through Streamline.
- **The real-world bench runs on core 3** (runs c3bench1-7 in runs.md; widescreen, traffic,
  people). The mesh clamp path cost ~80 ms of card a frame (c3bench2): off. Play: `GTA6_Larp.bat` or `probes\Play.ps1` (the play build `E:\CGBJ\target\release\larp.exe`, the cache `E:\CGBJ\Cache`).
- **Round 1 of the C3 lines is merged into main (2026-12-06), built and tested; in the bench runs
  so far** ([core3-additions.md](topics/core3-additions.md)): clock, game time ceiling, widescreen
  4296x1800, meters; the bench (real world, F10 Benchmark page, Run-Bench `-Core 3`); larpplay3's errors
  fixed from causes; DLSS 5 through NGX DLSSNR (off by default; in the game since dlss5fix2), frame generation after steady frames; C3PORT, `LARP_SIXTY` (off). Topics core3*.md.
- The frame is a chain at the recording's pace, the processor full. On: cut `jobs` (c3bench15 -3.35 ms),
  C3RUNS, `long+pace` (c3beat2 -5.6..-6.7 ms a phase), C3DROPIT's ports (c3dropit4 54.0 -> 46.0 ms,
  no frame generation), job workers at normal (`level`, c3ready1 -1.75 ms); `defer`, `ready` off; crash
  recorder off ([dropit-ports.md](topics/dropit-ports.md)). Next: Streamline's frame-timer resets,
  frame generation's switch-offs.
- **DLSS: Quality with model M by default (c3dlss2-3, [lmb-ports.md](topics/lmb-ports.md));** native (DLAA) whole, at most 4096 a side. Ray Reconstruction is a choice in F10, with raw reflections (C3RR, C3RAW, 2026-12-25, in the play build of 16:59, c3rawplay, [ray-reconstruction.md](topics/ray-reconstruction.md)). Open: raw reflections on wet roads not seen; global illumination `ultra` without them probably has the stripes of c3raw5 (from the code, not flown).
- **C3LMB (2026-12-21, [lmb-ports.md](topics/lmb-ports.md)):** larp-more-better's ports and ours; the benchmark's world follows its
  camera; lod_scale 2; the fast build from a profile. Against main (c3lmb37): the same
  frame (17.9 and 17.5 fps moving, lows within each other), detail 46-72 % up, nothing turning sharp along the way; at main's
  settings 22.5 fps. Open: the frame (16,300 draws a frame with lod 2), blocky sun shadows of thin poles near the camera (at both
  sizes), the 2 s after a camera jump, the title's reset of 2 to 3.6 s at a changed size, WARN windowwatch (at the start).
- **C3BV (2026-12-22, [bv-ports.md](topics/bv-ports.md)), on main:** bandaid's and vodka's frame time; -3.1 to -4.2 ms of 52.5, p99
  85-91 -> 75-81 (c3bv5, c3bv7), c3bvmain1 clean. Released: v2026.12.22. **C3V9
  ([v9-ports.md](topics/v9-ports.md)), on main:** vodka 0.9's, about -1 ms of 45 and fewer long frames (c3v9a, c3v9b); the play build has its profile again.
- Mod menu: Z-ROX plus5 (their free camera, Key bindings; ours the money rows, the benchmark, the Xbox button); hotkeys off but F4, its clash
  check names our F10 keys (page v6); the F3 panel goes beside it (v5). F10 Benchmark: parts or all, any number of runs. Tests only.
- **C3SHAD (2026-12-23), on main, in the play build:** the play's freeze fixed (C3FREEZE), lamp shadows held at Low (c3shad11, 12); **C3LAMP and C3D5 too (780c4f6):** they work at every level ([lamp-shadows.md](topics/lamp-shadows.md)), DLSS 5 behind the tone mapping (c3playcheck2). The start-up helper no longer freezes runs from a terminal (C3FRONT2, c3front4). XeLL's refused frames after a death are gone (C3XELL). Not released.
- **C3OPEN (2026-12-24, [history](history/core3.md)), on main, in the play build; released with all since v2026.12.22 as v2026.12.24 (c3release4):** no dropped draws, no freezes or caught mouse by a console of larp's own, no long frame of XeSS's at the
  start (c3open3), Freeze time gives way to the story (c3open7, 9; a real scene not seen yet), no ERROR regions (c3open11), no first draw of new programs over 100 ms once the pass has made them (c3open8: 0 of 168, before 320 of 691). Open: the title's own 0.5 and 0.8 s frames at a respawn (c3open4), the world's first frame (0.3-1.8 s in c3open8, 9, c3release4).
- **C3SPOTIFY (2026-12-25, [spotify.md](topics/spotify.md)), committed (66adab3, c284cb9, fda4879, 57ef57f), in the play build of 19:15:** the user's Spotify on WKTT (c3spot10, 11) and in an app on the phone with search, library and queue, by keyboard and by pad (c3spotfinal, that very exe), played for real on the user's account. Search, the user's own playlists and Discover Weekly work with their Client ID (c3spotreal). Round 3 (every function tried, 18 faults fixed: c3spotkeys, c3spotpad2, c3spotcar, c3spotback) works in the play build of 18:38 (c3spotplay). A list that was shuffled once no longer comes on shuffled with the button off (live test): in the one of 19:15, which has not been run yet. Open: the launcher's own question for it, not seen in a window; a call over the app. **C3CH3 (2026-12-25, [chapter3-play.md](topics/chapter3-play.md)), in the play build:** the crash of the user's chapter 3 play (the title's instance pool: 20,000 -> 40,000; 21,930 in use in c3ch3run8 at the user's settings), a second one behind it (the title's list of all it draws written past its end: 47,500 -> 64,000 with an end; 47,632 in c3ch3run7), the crackling sound (a ring of 4 blocks -> 8: no silent period in seven runs, 51 with the title's in c3ch3run8). Its short freezes were first draws of new effects, all made now. Open: chapter 3 itself not played since, nobody has listened; the stop of 18.5 s was the whole PC's, cause unknown; one ray-tracing structure without a record (the next line of it says why). **C3XE2X:** with XeSS the menu offers only off and 2x, all that Intel makes on this card (c3xe2xb).
- The hang (c3bench5): a title lookup with no exit (C3HANG guard in; it caught the lookup 16 times in run c3lmb14, which went on). Open: pixel watch; frame recorder.
- **Input (C3TRUEKEYS, 2026-12-10, [controls.md](topics/controls.md)):** truekeys' native keys and mouse, its keybinds, F10 > Keys (truekeys3-6); driving, shooting and a real pad not seen in a run.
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

- **Warnings**: rb9 none (C2WARN 6 in). **rb9 lost the HUD and minimap** in all shots (v20
  suspected, C2PIPE). Wedges: rb9's census named far wider mesh calls with unreadable p4 root
  views (C2PIC 3). `VICTORY_CORE2_EARLY_SPLIT` gave nothing (rb9 on/off windows): stays off.
- **Picture faults** (check24-39) left open with core 2: the Key Lento tree and road patch, stretched draws, flying
  cables; the details are in this file's git history before 2026-12-15 and topics/picture-faults.md.

## Goal

The title (`game_scarlett_master.exe`) on this PC (RTX 5090, 16 hardware threads) at native 60
fps in real play (traffic, driving, 15-40 min sessions; the user, 2026-12-06), with the
console's picture and no faults, ray tracing on the RT cores. Core 3 (larp) is the road there
since 2026-12-06; core 2's design: [core2-sixty.md](topics/core2-sixty.md).

## Numbers now (the user's save, release builds)

| Build | fps in the world | Frame | Run, notes |
|---|---|---|---|
| Core 1, RT off | 17.9-19.1 | 51-53 ms | rel-base; the CPU is the wall |
| Core 1, RT on (launcher; stages 1-2 trace with ray queries) | 8.3 | ~122 ms | c1rt1: GPU busy 50.4, idle behind CPU 71.5; halo (below) |
| Core 2, RT off, read set + mid pass 50 % + compute queue | 25.2 | median 37.55 | core2cq (older; RT off is not chased) |
| **Core 2, RT on (shader walks of the console BVH: release runs use `-RtQuery 0`; RT cores only in the `-RtQuery all` diag runs), world 17:50, workers lever, 256 segments, shared roots by turns: the baseline** | 16.9 | median 52.9 | core2rec7: sharing turns 51.8, own 57.2; chain 78; `R` 31.4; card 47.1, idle 9.9 |
| Core 2 as core2rec7, shared roots `1` (now the default) | 15.9-16.3 | median 57.7-58.7 | core2sr2, core2ch5: chain 85-86, card+fin 63-69, card busy 51-56, `R` 31-32 (across runs: drift) |
| Core 2, RT on (walks), world 20:31-20:52 (night) | 19.3 | median 49 | clk2: chain 60.8, card 34.1, `R` 32.1 |
| Core 2, RT on, walks tracing the title's structures (main 90ef58e) | 18.9 | median 52.6 | core2sp2: chain 60.5, `R` 37, card exec 35.4, idle 16.9 |

- Frame ≈ (chain + `R`) / 2 with one flight; the card's time is on the chain. Never judge frame times in a `VICTORY_CORE2_PAGE_CHECK=1` run or with `VICTORY_CORE2_WATCH`
  (core2rt4: ~700 ms a frame).

## What works and what is broken

- **Picture, core 2 with RT on: worse since the walks trace** (all measured from shots unless
  marked):
  - **Halo**: a bright rim ~10 px wide on the sky side of every silhouette against the sunset sky
    (trees, far islands, Jason) in core2rt4 and c1rt1; none in core2sp1 or core2rt1 (walks read a
    texture record, traced nothing). Core 1 traces with ray queries (stage 2), core 2 with the
    emulated walks: both show it, so the way of tracing is not the cause; what both share is
    (structures, the title's RT programs as translated, the builder). The indirect-light stand-in
    is not it (`VICTORY_AMBIENT` unset in the probe scripts, no stand-in line in the logs).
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
- **The card-read set with RT on**: applied, misses 0 (core2mm3, page check). But core2mm3 ran
  before the walks traced: whether the set holds with them tracing is unchecked.
- **Memory outside the arena**: fixed (C2V5d; drops 0 in core2v5d, core2rt1).
- **Recorder pipelines** (C2RS f44c146): 256 a recorder found by index; core2sp2 still replaces
  ~1,928 a frame (all taken) against 2,506 found.
- **Card time**: the host compute queue off by default (C2C); SRV loads cost what UAV ones do.
- **PC controls** (menuap1, controls.md): menu Apply/Restart, native DS4 confirmed; vehicle mouse, map not.
- **Translation:** 480 of 8,357 pipelines have no host pipeline (a shader does not translate);
  none dropped in core2rt1's frames. Compute 7f61193d2c0e5f22 refused with E_OUTOFMEMORY in every
  run.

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

Core 3 lines ([core3.md](topics/core3.md) "Lines of work"): round 1 of C3BENCH, C3DLSS5, C3INPUT,
C3EXTRAS, C3ERRORS, C3SIXTY, C3PORT, C3LESSONS and C3MENU merged 2026-12-06. Rounds 2-5 of
C3SIXTY and C3ERRORS merged through r9 (c3bench13 read). After the play's crash (2026-12-06):
C3VIEWS and C3FPS merged; C3NORT merged 2026-12-10. Core 2's unmerged WIP stays on branches
(C2PIPE, C2FRAME, C2PIC); its worktrees went with the cleanup. Older agents: docs/history/.

## Next steps

1. Evenness: C3PICTURE on (c3pic4); DLSS-G one-frame switch-offs; WindowBefore (C3TAKES: asker).
   Core 3's next play (f3bffb8): map opens (C3MAPCRASH); C3HITCH 2's "siblings of misses" `in_time`
   vs `late`, long frames >= 150 ms named (14:37 play: 2 >= 500 ms); C3VIEWS `shapes` flat.
2. Sizes: output 3440x1440, render 2288x960 by default (DLSS Quality, M); why 0.75 pops more than 0.667 and native is open.
