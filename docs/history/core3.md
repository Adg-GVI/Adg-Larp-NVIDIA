# History: core 3 (larp)

Newest first. One entry per item. Grep before trying something.

## 2026-12-10 C3DLSS5: DLSS 5 on the picture; native (DLAA) whole at any size
- The user: DLSS 5 "seems not applied". It was not: Streamline starts NGX first and was not given the
  folder of `nvngx_dlssnr.dll`. Now given; what it changes is metered (core3-additions.md "DLSS 5").
- Asked to try RHI (rankftw/rhi): a GPL installer of ReShade add-ons; nothing of it fits or is used.
- Native was broken (dlss5fix1: white road, black tiles). Two causes: indirect dispatches ran in two
  parts at most, so the final gather stopped at 8,191 tiles once it asked over 131,070 groups
  (218,008 at 4096x1712, 154,800 at 3440x1440), now as many parts as the size needs; and the title's
  8-bit tile columns end at 4096 pixels, so no side renders past that (display.md).
- Runs dlss5fix2, dlss5fix3: white area 25 % to 0, every group runs. DLAA, Quality, Balanced: preset K.
- `Run-Bench -Shots` hid the benchmark's panel; only `-NoPanel` does now.

## 2026-12-10 C3PCINFO: the F3 panel names the build, GPU, CPU and RAM
- Asked by the user, who saw it in another build: those four at the top, in that order, read from
  whatever PC it runs on (core3.md "The F3 panel's first rows"). The build's day stands beside its
  name: the crates' version is 0.1.0 in every build.
- The panel is five rows higher: one that did not fit the output was not drawn at all; now smaller.

## 2026-12-10 C3OWNED: the GTA+ boosts on
- Asked: the toggleable boosts on by default with GTA+. One switch, on by the title's own default; but the
  first version missed the record's fourth reader (0x1457fa5e0), without which the GTA+ licence reads
  "unknown" (ultimate.md "GTA+"; from the code, not measured before the fix). Now answered.
- Run c3owned3: switch on=true, unlock unlocked=true; the title's menu shows "GTA+ Boosts On".

## 2026-12-10 C3OWNED: GTA+ for a user who subscribes
- Asked by the user, who has GTA+; the build is offline. No store licence: a membership record Rockstar's
  service fills (ultimate.md "GTA+"). `gtaplus` in `owned_addons` (asked at the first start, default no)
  answers the record's three readers (`gtaplus.rs`); without the word nothing is hooked.
- Run c3owned2: all three asked and answered. The Elegy it gives was not looked for.

## 2026-12-10 C3OWNED: the add-ons the user owns, natively; the trainer's stand-in removed
- Asked by the user, who owns both add-ons. `owned_addons` in `settings.ini` (`[game]`; `LARP_OWNED`
  wins) names the store ids whose durable licences are valid: the title then gives the content itself
  (ghidra image+0x3db57a0: it takes the store's answer). Default none; the first start asks, No
  unless the user says yes.
- Not done: both owned by default in the repository: it would give paid content to who has not bought it.
- Removed: the trainer's "Ultimate Edition" switch and page (`lab_ultimate.rs`: three base weapons at
  each start, five vehicles by name).
- Run c3owned1 (a copy of the user's save): both licences owned=true. The content was not looked for.

## 2026-12-10 C3BENCHEMPTY: the deterministic world is empty, and everything comes back after it
- The user: "the remaining trucks look very low quality": the game's flat far models of parked vehicles it
  has not made. The people left: scenes'. Both now gone (benchmark-world.md "Real and clean").
- Tried, no use: the game's own full clear (c3benchclear1: trucks stay). Removing the far models crashed the
  game (c3benchclear3: its pool for their parts ran out); hiding them does it (c3benchclear4).
- The user: "after the benchmark everything is retoggled to spawn": 293 people and 464 vehicles 10 s
  after the end (c3benchclear7), also after Esc and a fault of its own (by the code, not run).
- Seen on the way: 969 far models still hidden after the end (c3benchclear4: a freed place keeps its
  reason), a container in the air (c3benchclear5: loads are apart), 0.4-0.8 % sweeps (c3benchclear6).

## 2026-12-10 C3BENCHMOD: the benchmark a module of its own, without the mod menu
- Asked by the user: detached from the mod menu, baked into the build, not under `zrox`, "ideally no zrox
  dependency". New `mods/` folder: `mods/zrox` (moved from `zrox/`) and `mods/benchmark`, a std crate in
  every larp.exe with its own hook and its own game calls (ported from Z-ROX). `VICTORY_BENCH` no longer
  links the mod menu; its Teleport page compiles the benchmark's list of spots in.
- Mended on the way: after an F10 benchmark the player stayed invincible and never wanted.
- Test flights (probe views, teleport tour, story dump) stayed with the mod menu.

## 2026-12-10 C3BENCHEND: the benchmark's end screen says more
- Asked by the user. `benchend.rs`: world and settings, the frame rate in large, the share of time under
  30, 30-60 and over 60, a graph of the flight, spots and phases, the change against the last run of the
  same plan and settings (`bench-history.txt` beside the run's files; only runs that went as planned).
- Seen in run c3benchend1, the first in that history, so its change column is not yet seen in the game.

## 2026-12-10 C3BENCHDET: a deterministic world for the benchmark, from F10
- Asked by the user: people and traffic the same in each run, none if not possible. None: F10 > Benchmark >
  *Deterministic world* (`VICTORY_BENCH_WORLD`) holds the five densities at 0 and removes who comes.
- Density 0 alone does not stop them (run c3benchhud1: 225-346 people, 7-178 vehicles a segment). The
  game's own two switches do (people 0x14926abec, vehicles 0x146ab4ce5), found from its population-off
  routine 0x142643280: run c3benchend1 at most 25 and 2, sweeps 0.003-0.006 % of a segment.
- The low-detail trucks and the 25 people it left: C3BENCHEMPTY.

## 2026-12-10 C3BENCHHUD: the benchmark's progress on the picture
- Asked by the user ("show the progress of benchmark 1/x spots, display something when switching spots").
  A strip in flight, a card during travel, the waiting before the start. Two overlay places more (`Low`,
  `Card`). "Super compact": the strip is a line and a bar, the card three rows, the result about eight
  (spots in two columns from new `summary spot=` lines, phases in one line); the table is in the CSV.
- A panel in the middle that does not fit the output at scale 1 is drawn smaller; before, it did not show.
- Its cost a frame (one more copy into the back buffer) is not measured. Seen in runs c3benchhud1 and c3benchend1.

## 2026-12-10 C3BENCHSETUP: no benchmark from the F10 menu before the game's first-time setup
- The user: at a first launch the benchmark gets stuck in the game's setup (agreements, settings): its
  A presses cannot pass them and it holds the input. The menu now refuses and says why, on both pages.
- Signal: a story save and the settings profile on disk, or play begun in this session. The title's own
  record of accepted agreements was not found (profile fields are joaat of case-sensitive names; the
  group `general` 0x6b34fe60 has three unnamed 1s and a 2 that could be versions).
- Also: a benchmark stopped with Esc and asked for again gets its own 150 s of A presses.
- Not yet seen in a run with fresh data.

## 2026-12-10 C3SPOTS: the benchmark's spots in the Z-ROX Teleport menu
- Asked by the user. New page Teleport > Benchmark spots: all ten entries of the trainer's `SPOTS`,
  appended after *Go back to where I was* (no row moves, so key bindings stay).
- On foot the benchmark's fixed landing, in a vehicle the move of Saved places. Not yet used in a run.

## 2026-12-10 C3COLD: every pipeline on the first launch; the menu waits for compiles only
- The seed (hashes and states of 84,035 creations; programs read from the player's game) queues all
  102,843 at the menu of a first launch. c3cold2, empty cache: hold 38 min 13 s, none compiled after.
- Warm: an index of what is on disk, loads behind the loading screen. Input after 3.8 s (c3warm4)
  against 19.4 (c3nort14); the world at 42.0 s against 45.0: the title's own start and its 25.4 s
  of loading are what is left.
- Tried and left: `ID3D12ApplicationIdentity` (does not share the driver's cache between programs);
  a part of the list queued at the loading screen (the user: all at the menu).
- WARNs of c3warm3/4: Streamline frame-rate notice 11x/10x, window watch 1x/1x, long frame 1x/0.

## 2026-12-10 C3NORT: ray tracing off by itself on a card without it
- The launch reads the card's ray-tracing tier from `larp rt-tier` (a process of its own); below 1.1
  it writes `ray_tracing = off` and runs off. The F10 menu refuses On there with a warning.
- Asked by the user: "if NOT, then raytracing = off automatically in settings".
- Run c3nort14 (5090, no LARP_RAY_TRACING): `card rt tier 1.2` in 525 ms, ray tracing on, host ray
  tracing on, settings file not written; WARNs Streamline frame-rate notice 14x, window watch 1x.

## 2026-12-10 C3NORT: runs c3nort13a/b: the card's time by program, ray tracing on and off
- Graphics queue 25.84 (on) against 26.02 ms a frame (off): the marches (b48d48f8304e5bd3 2.18 ms)
  replace the structures' builds (0.90) and trace programs (about 0.8); net +0.18 ms.
- c3nort12's 4-7 ms read as ray tracing's cost was the world step's drift (42.4 / 58.5 / 51.3 ms
  in c3nort12a/b/c), not the card's work.

## 2026-12-10 C3NORT: runs c3nort12a/b/c: frame time with ray tracing on, off, on (suburbs-south)
- p50 over settle, look and route: 42.4 / 48.7 / 44.5 ms (23.6 / 20.6 / 22.5 fps); route 47.6 / 55.1 / 47.8.
- Off costs 4-7 ms on the 5090 against both on runs (they differ by 0.2-2 ms). c3nort12c-on's 1.9 s
  frame at 126 s was three pipeline loads (5.7 s), not ray tracing.

## 2026-12-10 C3NORT: run c3nort11: bounce light and reflections without ray tracing, shade lit
- Counters: CS_ScreenProbe_RayMiss threads_with_ray 216.7 M of 216.7 M, marched 207 M, hits 9.3 M;
  CS_RayMiss 18.0 M of 18.0 M, hits 3.6 M; both checks passed (c3nort10: 0 with a ray).
- Dark 0-4.9 % per window (c3nort7 without the passes: 0.1-4.7 %; c3nort4-10: about 13 %).
- Settle p50 42.8 ms against c3nort7's 39.1 ms: within run-to-run drift, not a measured cost.

## 2026-12-10 C3NORT: run c3nort10; the miss passes' heap view at slot 1
- c3nort10 (`views as the translation`): both passes logged the mode; still about 13 % dark,
  `threads_with_ray 0`: that was not the cause (the line stays: right for translation-made files).
- Cause found by comparing with the run's own translation (the cache entry with the same PSV0): the
  offline translation had the heap view at slot 1 and no clamps; the run's at 606783, clamps 606782
  and 999999. Ported site by site (676 and 528 heap sites paired) into both files and `gi.hlsli`.

## 2026-12-10 C3NORT: run c3nort9: the replacement path darkened the miss passes
- c3nort9: the translation's own containers as the two files: about 13 % dark, as c3nort8.
- Cause read from the code: `apply` shows a replacement every table entry as a view; the translation
  reads the entries it does not name raw by place. `views as the translation` in `.inputs` keeps
  the translation's slots, bytes and twins; the two miss passes declare it. Unconfirmed until a run.

## 2026-12-10 C3NORT: runs c3nort7/8: the dark shade is the restored miss passes
- c3nort7 (set without b48d48f8304e5bd3/06bb6e728c7c99bf): dark 0.1-4.7 %, shade lit; window
  borderless at once (the title's window chosen).
- c3nort8 (the two as the plain restored translation, `GI_PLAIN`): about 13 % dark again, blotches:
  the restoration itself darkens, not the march, inputs or counters.
- c3nort3's dark was the title's no-RT path (`rtscene`, on in that run only).

## 2026-12-09 C3NORT: run c3nort6: no ray reaches the miss passes; the inputs are not the dark; the picture's window
- Counters: CS_ScreenProbe_RayMiss 165 M threads, CS_RayMiss 19 M, threads_with_ray 0 in both: the
  set's traces give every ray its miss light, so the march in the miss passes never runs.
- LARP_REPLACE_INPUTS=alternate:20: dark % per 5 s window 0.2-13.3 with the inputs on, 13.0-49.5 off:
  no pattern. The ~13 % dark since c3nort3 (c3nort1/2 ~1 %) is not this line's march or inputs.
- The window watch named two visible windows (the title's and a PseudoConsoleWindow); `title_window`
  took the first; it now takes the title's (the hook's mark), the white window of c3nort5.

## 2026-12-09 C3NORT round 3: measurements for run c3nort6 (no launch: the user stopped them)
- c3nort5: counters bound, every sum 0 (no thread reached the miss passes' store); dark ~13 % as in
  c3nort3/4; the title's window answered no message all run.
- The miss passes count `threads` and `threads_with_ray` at their top (06bb's block now at 0x80),
  the counters line names `binds`; `LARP_REPLACE_INPUTS=0|alternate:<s>` switches the inputs by
  window for an in-run A/B; the window watch (`windowwatch.rs`) names the swap chain's window and
  says when its thread stops answering, with its stack (topics/ray-tracing-off.md "The window watch").

## 2026-12-09 C3NORT: counters for replacements (`counts` in `.inputs`, u252 space1)
- For the miss passes' march: a `counts byte <hex> u64 <names>` line and `check` lines in `.inputs`;
  the build defines `LARP_COUNTS`, the layer binds a 4 KiB mapped buffer of its own at u252 (with or
  without host ray tracing) and logs the sums by name every 30 s with each check passed/FAILED
  (topics/ray-tracing-off.md "Counters"). Card test: 64-bit wave adds land in the sums. Not yet run.

## 2026-12-09 C3NORT: the title's own paths without rays tried; a screen-space march in the miss passes
- `rt_scene_ready` (0x144fd8550) patched to false (`LARP_TITLE_NO_RT=1`, opt-in): run c3nort3 ran the
  title's ScreenProbes_TraceRays_Fallback, but shade went nearly black (dark 13.8 % against 0.9 %).
- CS_ScreenProbe_RayMiss and CS_RayMiss restored from their translations (dxil-spirv, SPIRV-Cross) and
  given a 16-step screen-space march over the radiance cache and the depth (`.inputs`): run c3nort4
  as dark (14.0 %) with blocks on glass; cause open.

## 2026-12-09 C3NORT: replacement inputs, views another program bound (`.inputs`, t240..t243)
- For the miss passes' screen march (the radiance cache, the depth): `<hash>.<stage>.inputs` names a
  source program's table place; each source bind keeps the view's record, each reader dispatch
  makes a shader view of it (an unordered view's texture as a shader view) in a single slot of its
  list, held until the list ran; null 2D view otherwise (topics/ray-tracing-off.md "Inputs from
  other programs").
- Counted every 30 s (`replacement inputs since the start`); a known non-read layout in the
  reader's list gives null. Not yet run in the game.

## 2026-12-09 C3NORT: the F10 switch for ray tracing, the replacement set without rays
- The user, 2026-12-09: ray tracing off in the F10 menu, every trace replaced by shaders that trace
  no rays (not software ray tracing), for cards without RT cores (topics/ray-tracing-off.md).
- `ray_tracing` (Picture page, `LARP_RAY_TRACING`): off takes the path of a card without DXR 1.1;
  `shaders/replace-nort` is read before the first set and its files lose the structure views.
- First file: laser shadows as a miss. Not yet run in the game.

## 2026-12-08 C3RELEASE: the release package; larp.exe with no arguments plays
- The user, 2026-12-08: a release package, "if possible only the exe", the tooling in it or
  linked, the data and cache folders chosen at the first start. `probes\Package.ps1`; ours (the
  replacement shaders, the trainer) inside larp.exe; Microsoft's and NVIDIA's DLLs beside it as
  their licences allow; DLSS 5, FSR and the VC++ runtime linked (topics/release.md).
- Run c3release1 (the package in a fresh folder, no LARP_ variables, folders file written, 90 s):
  replacements unpacked (usable=85), the Agility runtime's device (device15=true), Streamline on,
  DLSS's model from `streamline\`, frame generation available; warnings and errors none. Not seen:
  the folder pickers (interactive) and play past the first pipeline load. Tests play 3/3.

## 2026-12-08 C3CONSOLE: the console profile in the F10 menu
- The user, 2026-12-08: "add an option in f10 menu to select XBOX Series X or S profile". The
  Picture page's **Console profile** (`console` in settings.ini: series-x, the default, or
  series-s; `LARP_CONSOLE` wins over the file, `larp run --console` over both) picks what
  `larp_hle::console` tells the title (device type, memory, texture layouts) at the next start.
  settings.ini is now read before the console is set (`apps/larp` `run`).
- Run c3cons1 (Series S) trapped at the start in the title's back-buffer block check
  (FUN_14247ad10, int3 at +0x247af2d): its block is 0x5200000 on Series S (FUN_140075140,
  ConsoleMode 0x60, 1080p with a 4K UI plane), and larp patched the budget only when it
  differed from X's 0x4000000, so the 4296x1800 output left 18 MiB over. Every console's site
  whose stock differs is now patched (`widescreen::block_for`; test 1/1).

## 2026-12-08 C3WANTEDPROMPTS: Never wanted leaves the game's limits alone
- The user, 2026-12-08 (screenshot at the lab door): with Never wanted on, prompts such as ENTER
  CODE went away. Never wanted set the highest wanted level to 0 and the crimes-ignored flag. In
  the title the highest level is read only by its script command (FUN_140e6b1b0 via 0x143eb0d10)
  and the crime checks (FUN_140e6b0e0); no prompt code reads either: inferred, a mission script
  reads them for scripted moments of its own. Not confirmed from the script.
- Fix: the trainer's Never wanted only clears stars (now, and every frame they come back);
  *Ignored by police* alone sets the flag. Trainer test `never_wanted_leaves_the_games_limits_alone`.
- Next play must show the lab's ENTER CODE with Never wanted on.

## 2026-12-08 C3WALLGUNS: mip level sets that come back, named (measurement)
- The user: the gun store's wall guns "glitch periodically over few seconds" (`play`, 1812-1885 s).
- `play` 1867 s: 9107 changes in 30 s answered from kept textures (a level set left and taken
  back), ~300 a second in a still view; alike outside. No run line named the textures or period.
- New INFO line "mip level returns (C3WALLGUNS)" every 5 s (`mipreturns.rs`, `LARP_MIP_RETURNS=0`
  off): returns A > B > A within 30 s, periods, the top 8 by key, path, index, size, firsts.
- Unconfirmed: the next run at the wall must show `mipret_returns` with a few-second period on
  weapon-sized textures, or rule mips out (near 0).

## 2026-12-08 C3NOGUARD: the story guard removed (the user)
- The user, 2026-12-08: "remove the Lucia autoswitch to Jason using trainer". `storyguard.rs`
  (C3LUCIA, C3JASON) is gone: the trainer never switches the character by itself; a load starts
  as the save's ped. The play of 00:33 had switched a Lucia load to Jason (the game kept Lucia: "a
  mission or the player needs it"). The user's save is now Chapter 1 - Jason's House.
- Next run must show no `story guard:` line.

## 2026-12-08 C3REGIONS round 2: a take judged by the asks that met it, and when
- The user's play run (2026-12-07, with round 1): 12 WARNs. 10: the buffer lay between the
  window's asks (span 0x15ce47be0..0x15cec8e42), none on it. nth=1: ask 0x15ceb18f0+0x8e frame 6311
  = a mirrored buffer let go that frame; the take (0x15ceb1740+548) in frame 6350. nth=5: 6795/6918.
- Now: asks by range (512 a window) with frame and submission; at a take, none met = INFO beside,
  all met ones ran (> 8 frames, a later submission finished) = INFO `taken_after_window_asks`, else
  WARN. Tests `c3errors_tests` (beside, between asks, before/in flight, dropped records).
- Unconfirmed until a run: regions WARN 12 -> 0 in a run like the play run; INFOs instead.

## 2026-12-07 C3STALL: the hitch every ~1.5 s was the trainer's body shape keeper
- play (mod menu on, Lucia's shape remembered): 64 world frames of 300-545 ms (the cap), about
  every 20 frames. Stacks of frames 2-4 (73-76 s): main thread in a phase sync's job-group wait
  (FUN_1406c3940, `DAT_1493f3648`); one worker in `VirtualQueryEx` under the trainer's `bodyshape`
  `store_of` inside the cheat-input job. Frame 1: six workers in title jobs, no trainer frame.
- Fix: zrox-rt `sys::readable` asks the working set (`K32QueryWorkingSetEx`), region query only
  for pages not resident; bodyshape, heightcap, lab_jiggle use it; a `memory checks` line a minute.
  Stall watch: stacks also of every 16th long frame. docs/topics/zrox.md "Memory checks under larp".
- Next play must show: `long frame:` WARNs far under 64, `memory checks` with region-query ms small.

## 2026-12-07 C3JASON: a load as Lucia becomes Jason whatever story000 says
- The user's play (tag `play`) 61 s: `story guard: ... model 0x6b13..., story000's character lucia
  (2fe5af54)`: C3LUCIA's rule (switch only while +0x8e9c is "jason") said Fine; the user swapped
  by hand at 173 s. +0x8e9c follows the loaded ped (jason on every Jason load, lucia here); the
  title names the character from the ped's model (FUN_142a97770, FUN_140e8d610).
- `storyguard.rs`: the first own story ped of each story000 thread that is Lucia is switched to a
  dressed Jason and adopted (`VICTORY_STORY_START=saved` keeps Lucia). Host tests 4 of 4.
- Next run must show, within 35 s of the load's first `story guard:` line, `switching to Jason`
  then `Jason is the player's own ped now`; and after a save, the next load's guard line names
  model 0xfbf1dae41545b75d with no switch.

## 2026-12-07 C3REGIONS: the take under an asked window, measured first
- c3pic4 211 s WARN (said once, at/len only) "windows ... already asked for a buffer's bytes":
  buffer 0x15e3344e0+72; INFO at 209 s: window 0x15e000000+4 MiB made in frame 7800 for a view of
  96 B at 0x15e3344e0 (`buffer_srv`, a draw's fill: FUN_14325b4f0 < FUN_1402ec470), no buffer there.
- Not named by the run: the buffer the view was of (released before?) and the take's caller. Added:
  per-event WARN with the window's meeting asks (frame, asker), `released=` (buffers let go there,
  frames, taken), frame, chain; `released=` on the window lines. Tests in `c3errors_tests`.
- Next run decides: `released=` naming a taken buffer let go before frame 7800-like asks = a view
  read after release (fix: answer from its copy); "none let go" = reuse (prove, then INFO).
  c3reg1 (4 passes): no regions line at all; merged so every run and play carries it.

## 2026-12-07 C3PICTURE: the picture on the card's beat, on a present queue (on by default)
- C3SHOWN: `Run.ps1 -PresentMon` (PresentMon 2.6.1, one admin prompt), `runlog.py presentmon`.
  c3pm2: `long+pace`'s real frames change 5.8-8.5 ms on screen against 3.3-4.4 without.
- `picpace.rs` (cut `picture`): core 2's pacer at the picture. c3pic2 held the graphics queue:
  shown change halved (settle/look 2.4-3.1 against 3.7-4.8 ms), but avg +8.3 % and route frames
  over 100 ms 10-11 against 2-3, the next frame behind the hold.
- The swap chain now presents from a queue of its own: the present waits for the copy and the
  beat; the graphics queue goes on (waits only for the last present before the next buffer).
  c3pic3: avg -1.7 %, `out_chg` 0.7-2.9 against 4.4-14.4. Default `...+long+pace+picture`;
  `LARP_PRESENT_QUEUE=0` presents from the graphics queue. c3pic4 (PresentMon): shown change
  1.8-2.7 ms against 3.6-6.5 (route 2.5-2.7 against 6.2-6.5), avg -0.3 %: confirmed.

## 2026-12-07 C3LUCIA: the story guard (a load as Lucia while the story is Jason's)
- The user's play 2026-12-07 loaded as Lucia (6b13..., 3 s), "Play as Jason" at 43 s kept her
  aside, the bus ride switched back to her at 4387 s (no trainer restore), story000 then stored
  through null (title +0x3de5f4f, field 0x28). Saves record the controlled ped's model (C3STORY).
- `storyguard.rs`: on each new own player ped of Jason or Lucia, logs story000 +0x8e9c; Lucia
  while it is "jason" -> a dressed Jason made the player's own, the Lucia ped removed
  (`Game::adopt_player_model`). `VICTORY_STORY_GUARD=0` logs only.
- c3lucia1 (a copy of the 16:25 data): loaded as Jason, guard line `jason (257e5bac)`, nothing
  switched; error section only 12 long frames. Not shown: a Lucia load (the marker's value there).

## 2026-12-07 C3EVEN: the present held to its flip (refuted, cut `present` off)
- Hypothesis: `PresentX`'s held submissions and companions' wait after the flip wait make the
  host's presents uneven (play: change 4.0 ms against play-prev 2.6). Cuts widened to u16; cut
  `present` holds the present to its flip plus the 80th percentile delay; line `pace present:`.
- c3even1 (off, long+pace, +present, +present, long+pace): presents reach `Host::present` as even
  as the flips (in_chg 1.3-4.6, flips 1.3-5.0), delay ~0, held 0. The unevenness is inside
  `Host::present` (frame generation) / the card's picture: core 2's pacer at the picture.

## 2026-12-07 C3BEAT: the flip wait on an even beat; `long+pace` on by default
- `pace.rs` (cut `pace`): core 2's flip pacer, the title's flip wait (kind 2, title+0x142482405,
  checked in Ghidra) held to the last let-go plus the median natural pair cost; `pace:` line.
- c3beat1 (off, long+pace, long, long+pace, off, long; off/off noise +2.5, -6.7..+4.6):
  long+pace -7.03 ms avg against off (all 3 segments), `long` -8.86; presents' change 3.9-8.9 ms
  (off 2.7-7.4, `long` 7.7-16.1); over 50 ms 319 / 551 / 420, over 100 ms 5 / 3 / 16. 60 % of
  waits held, 5-10 ms a wait. Streamline's frame-timer resets 8 / 8 / 37. Shots 18/18 clean.
- Default cuts now `...+runs+long+pace`; the item detour installs without `LARP_SIXTY`. c3beat2
  (play path; old, new, new, old): avg -6.1/-5.6/-6.7 ms settle/look/route (same state within
  2.8), over 100 ms 9 against 15, over 50 ms 269 against 423, change 3.8-9.2 against 2.6-6.4,
  7.7 items deferred a frame, Streamline resets 11 against 33; shots 12/12 clean.

## 2026-12-07 C3LONG: defer only the long items: -6.86 ms, but the frames alternate; off
- Cut `long` (`sixty::rec_item`): an item of 8 ms+ marks its key; marked items' list calls are
  queued. c3long1 invalid: 2 slots thrashed among 5+ long keys (0-1.5 items deferred a frame);
  8 slots in c3long2.
- c3long2 (default / `+long`, 3 passes each, window in front): avg -6.86 ms on all segments
  (noise +0.13), p99 +6.7, frames over 100 ms 7 against 10, `submit` +10.4, shots 18/18 clean.
- The bench's `chg` rose 3-8 -> 9-16 ms: presents alternate short/long (lag-1 -0.1..-0.4,
  reversals 30-48 %; new `runlog.py pacing`), as with `defer` alone in c3help2; `defer+close`
  (c3trim2) does not alternate and does not gain. Off by default until larp has a beat at the
  picture (core3-sixty.md "Translation off the title's threads").

## 2026-12-07 c3bglow1: the D3D12 background threads at the lowest priority: worse
- `LARP_SIXTY_BG=low-turns` (default cuts, 4 passes, window in front): sixty medians normal / low:
  frame 46.5 / 49.9 ms, pres_p99 71.8 / 82.4, `d3dbg` 5.8 / 36.4 ms a frame, sys_busy 13.5 /
  13.8. Lowered, the driver's compiler drags on through the frame; with c3bench4's `off` (no
  gain) the background work is not a lever. Shots clean; 2 long frames at 173 s: pipeline loads.

## 2026-12-07 C3TRIM: a close runs its queue down to a kept tail; `defer` stays off
- `defer::trim` (cut `close`): the title thread closing a list runs its queue until no more than
  `LARP_DEFER_CLOSE_KEEP` of the list's calls are left; `closes=` counts closes by calls queued.
- c3trim1 (keep 512; off, close, defer, close, defer, off): submission waits 2.4 ms a frame (defer
  13.6), long drains gone; but frames over 100 ms close 5/13, defer 13/12, off 1/3; avg close
  -4.9, defer -5.8 (noise -1.95). Closes a frame: 156 under 64 calls, 17 <256, 12 <1k, 14 <4k, 3
  more; 22 trims, ~50k calls helped. 15.3-15.6 of 16 processors busy with defer (off 14.5).
- Keep 0 (c3help2's state, the only one with off's hitches) is the default tail. c3trim2 (off,
  on, on, off, off, on with `defer+close`): frames over 100 ms 10 against 11, avg -0.75 ms inside
  the noise (-7.4..+1.5; window behind others again, FG's sync-present mutex warning 361x, as in
  c3help2 only): `defer` stays off by default.

## 2026-12-07 C3HELP: drains run the companion's queue; cut `close` (the whole tail at close)
- A drain past its spins takes the companion's queue (`Consumer` lock) and runs it in order until
  its list has none left, with `tablefill`'s note (`note_swap`). c3help1 (off, defer, defer, off):
  `defer` avg -5.33 ms (noise +1.04), drains ran 10-13k calls a frame; frames over 100 ms 10/18 a
  pass against off's 10/5 (c3defer3: 33-43). Left: submission drains of ~5,000 calls, 30-90 ms.
- Cut `close`, the whole tail at close: c3help2 (off, close, defer, defer, close, off): frames over
  100 ms close 2/1, defer 11/19, off 2/6; avg close -2.2, defer -6.9 (noise +0.4). 50k calls a
  frame ran at the 208 closes: the title threads did most of the work again. Next: a kept tail.
- c3help2's window never came in front (another window held the foreground): every shot white,
  the in-host meters normal (white 0 %, NaN 0). FG faults in passes 1-2: sync-present mutex 351x.

## 2026-12-07 C3PATHS: the bind inside items; the table entries by path
- The sixty line's `rec_bind`/`rec_long_bind`/`rec_bind_by`; the table line's `paths`.
- c3paths1: the spans' longest item 17.82 ms a frame, its bind 10.86 (61 %); draws' entries found
  10,777 / 5.37 ms, made 657 / 1.93 (2.94 µs each), constants 8,476 / 2.37, bytes 15,330 / 1.10;
  dispatches found 6,403 / 2.57. Lever: our translation off the critical item (cut `defer`).

## 2026-12-07 C3RECALL: kept table lists (cut `recall`): removed; the tables part split
- `recall`: each root slot kept its last 4 transient lists, a fill with every record of one built
  from it. c3recall1 A B B A: 226 of 16,080 draw builds a frame (1.4 %), its look 2.7 ms; avg
  +0.38 ms (noise floor -1.49). Removed; the `table lists per frame` line stays (`tables.py`).
- Draws, a frame (passes 1, 4): 40.8-44.3k tables, 14.8-16.1k built (5.9 entries: carried 2.3,
  found anew 2.2 by `list_entry`, 1.5 by `bytes_word`), 26-28k stood. Tables part 40 ms: build
  21-23 (found entries 14.4-15.7, 0.27 µs each), stood 6.0-6.6, own 4.5-4.8, place 1.6-1.7.
- Dispatches: 1,670-1,716 builds of 20 entries (16 by `list_entry`): build 7.6, entries 5.5 ms.
- Next: which of the two finders and which of `list_entry`'s paths the entries' 20 ms are.

## 2026-12-07 C3SKIP: binds that only change constants are not skipped; the bind's parts timed
- c3skip1: per frame ~2,380 dispatch binds (constants only 21 %, tables 13 %, pipeline or heaps
  65 %), ~10,200 draw binds (tables 67 %, pipeline or heaps 32 %); none unchanged. Skipping
  constants-only binds is unsafe (`memory_ready` reads constants: addresses); skip removed.
- c3parts1 (parts sum to the bind, both within 0.5 %): dispatches 26.0 ms, of it tables 10.2,
  views 9.8 (with the heap pass once a frame), sets 4.8; draws 54.2 ms, of it tables 34.1 (3.3 µs a
  bind), views 6.9, sets 6.0, user 4.9. The driver's own Dispatch: 2.0 ms. Next lever: the
  transient tables' lists built each bind (`table_lists`). Shots clean.

## 2026-12-07 C3RUNS: the copy queue's runs by a sort (cut `runs`, on by default)
- c3merge2 (lanes per thread + runs taken by source): calls 11,245 of 11,441 copies; by
  destination alone 10,995 of 11,052: the write-backs' ranges are scattered over the 174 MB heap,
  no staging layout joins them. Lanes and joins removed. ~12,300 of the copies queued a frame are
  cache write-backs (~1.6 KB), ~1,800 left out as written again later.
- The send's parts (copy line `send ms`, sum = the `feed` place): `copy_runs` 5.4-6.0 ms, 11,000
  `CopyBufferRegion` 6.0-6.5, execute 0.75, the rest under 0.7.
- `copy_runs_sorted` (cut `runs`): the same runs (test: 3,000 random queues against `copy_runs`).
- c3runs1 A B B A: `runs` 5.35/5.75 → 1.71/1.72 ms, `feed` 12.05/13.21 → 9.34/9.19, submit busy
  23.7/25.6 → 20.8/21.1; frame avg settle 47.4/47.9 → 46.2/46.6, look 42.8/42.9 → 44.5/44.7, route
  50.6/54.0 → 53.5/53.0: no frame gain; the submit thread is not what holds the frame. Shots clean.

## 2026-12-07 C3MERGE: contiguous feed copies as one call (cut `merge`): does not merge
- Cut `merge` (`host::merge_run`): copies of one copy-queue run whose source and destination both
  follow on from the call before become one `CopyBufferRegion`. Submit place `small` split into
  `small` / `feed` / `sparse`; the copy-queue line is at info with its calls.
- c3merge1 (suburbs-south, A B B A): heap copies ~10,300-11,000 a frame (32-33 MB); calls with
  the cut 11,214 / 11,181 against 11,376 / 11,343 copies (-1.4 %). The announcements' ranges do
  not follow on in the heap: not a lever as written. Frame avg A 49.3/49.3 settle, B 47.0/47.8;
  route A 52.0/55.7, B 56.5/56.8 (drift; no effect shown).
- Measured: the submit's former `small` 12-14 ms is the feed send (`feed` 12.4-13.6 ms; `small`
  0.6, `sparse` 0.1): ~1.2 us of the submit thread per heap copy. Shots 12 of 12 clean.

## 2026-12-07 C3DEFER: list calls translated on companion threads (cut `defer`, off by default)
- Each title thread that records has a companion (`larp-rec-N`); list calls are queued to it in
  order (`defer.rs`). Arguments, view records, root sizes and the value write's memory note are
  read at the call. Lists drain at submission, release, reset, ray tracing, upscaler, value
  waits and resolves.
- c3defer1: value writes and copies drained (63-77 ms a frame of title waits), frame -0.9 ms.
  c3defer2: those queued, queries left (17 ms), -2.7 ms. c3defer3: queries queued, avg -5.23 ms
  on all 9 segments (noise -1.78), span -14.6 ms; the pictures match the off passes.
- Frames over 100 ms x2.5 with the cut on in all three runs (p99 +11 ms); cause not yet in the log
  (inferred: a companion falling behind on a full processor). Off by default until it is found.

## 2026-12-07 C3VRAM: kept mips capped, alias pool shared on every card, retired objects measured
- Kept mip textures were bounded only by the budget's target (28.7 of 30.7 GB), never reached here;
  c3vram1 (measured): 22.1 GB entered the kept side in 140 s, 11.4 GB found again. Cap
  `LARP_KEPT_MIPS_MB` (768 MiB): 115,322 textures (9.9 GB) dropped for it, kept 767 MB, adds up.
- Alias sharing (until now only under a 10 GB budget; no fault in the history): on by default.
  c3vram1: 640 objects, 2835 MB as a copy each against 1001 MB of heaps, 1833 MB saved, 0 on their own.
- No reaper thread: `bury` drops on `larp-relay`, at priority 0 (c3vram1: all 7.4 M objects, the
  longest wait 318 ms, the counts add up). The keeper never lowers a `larp*` thread.
- c3vram1 vs c3bench16 pass 1: VRAM 9.3-10.3 GB, flat, against 11.5-16.6 GB. c3vram2 A B B A in one run (`LARP_KEPT_MIPS_MB=passes:768,none,none,768`): uncapped less capped median
  -0.13 ms a segment (noise 2.7-3.0), VRAM 14.1-14.7 against 9.0-10.4 GB; c3vram3/4 sharing off/on +0.87 %. Neither
  is the 8-10 % to c3bench16 (the only bench with its window behind others).

## 2026-12-07 C3HDR and C3ULTIMATE: HDR10 output (off by default); the Ultimate benefits named
- HDR: the title asks `XDisplayTryEnableHdrMode` once (image+0x5a38910); on Enabled its frame end
  gives colour space 12 (PQ, BT.2020). larp answers Enabled only with `hdr` on (F10 Picture,
  `LARP_HDR`) and Windows' HDR on, and sets the plane's colour space on the swap chain
  (docs/topics/hdr.md). Card test: a 10-bit swap chain takes HDR10 and presents.
- Runs: c3hdr-off (no change, error section empty), c3hdr-on (the display not in HDR: SDR).
  The title under HDR is not seen yet. The settings block's HDR fields matched settings.xml.
- Ultimate: the title's licences 9PN4LLBR8RCH and 9PLVSSH8849X stay with `LARP_OWNED` (not
  granted). The trainer's start gives failed silently ("inventory did not take the weapon" at 0.2 s);
  they are retried every 2 s now: c3hdr-off3 3 of 3 on the first retry, 5 of 5 vehicles named.

## 2026-12-07 C3STORY: the saves follow the trainer's "Play as" body
- The user's 23:05 play (probe-play) loaded as Lucia (model 6b13..., 3.75 s): the saves were written
  in play-prev after the trainer's "Playing as Lucia" (3973 s). Missions failed in a trainer Jason.
- Then saved at 00:10 and 00:47 in a trainer Jason. story-lucia (those saves, copied): the game
  itself spawns Jason (fbf1..., no trainer switch); story-jason (the Dec 6 saves): Jason too.
- storydump (VICTORY_STORY_DUMP, docs/topics/trainer.md "Story-state dump"): 6 scripts; the only
  character marker, script 0x5b5eeffe +0x8e9c = joaat("jason"), in both runs.
- Not shown: that missions complete now (no mission played in a 2-minute run).

## 2026-12-06 C3MAPRING: the map's white ring is a UI prefab on a 3840x2160 canvas
- 14:55 play, C3MAPDEST: destination = cursor (2691, 1212 of 3440x1440) to 1e-5; the ring drawn at
  (2245, 808) = pixels x 2/3 + (440, 0). The mouse and pick were right: the ring was drawn wrong.
- The ring is `map_scripted/controls/map_cursor`: a stretched Viewbox over a 3840x2160 canvas, the
  panel's Left/Top bound to the cursor's view pixels; at 21:9 the canvas is fitted by height, centred.
- C3MAPCANVAS (patch the prefab as it is read) never ran: hooked in DirectStorage's inflate (15:18
  play: ring 2109,868 for 2494,1307), then the title's zlib inflate (later plays: same miss).
- C3MAPRING: the title's five readers of the pixels read our slot; the observables get the canvas
  place. Confirmed: the user's play 2026-12-06 (16 openings, the line each time): the ring on the cursor.
## 2026-12-06 C3MAPRETICLE: the map's white reticle came from a GPU pick against a 4K texture
- The user's third report: destinations land down-right of the reticle, blips hover only with it
  far up-left. The play log had camera size = device (3440x1440), so C3MAPCUR never scaled.
- Title: pick, blip test and icons agree (all pixels / 3440x1440); the reticle is the renderer's
  depth pick (image+0x2a69120), uv = pixels / the depth texture (display mode 3840x2160). Shot:
  reticle (1938, 826) = destination (~2239, 1233) x (3440/3840, 1440/2160). Fix: the pick's pixels
  x texture/view. Run check `reticle_off_*_px` on map close; unconfirmed until a play shows it.
- Refuted by the 20:15 play: texture 3440x1440 (= view, no scaling), reticle on the cursor (21
  checks, 0.0 px), destination still off for the user. C3MAPDEST logs each destination set.

## 2026-12-06 The cleanup: core 3 only, everything under E:\CGBJ
- Cores 1-2 left the tree (git history keeps them); larp moved from `core3\` to the root. Play
  cache `Cache\`, data `Data\`, logs `Logs\`, scratch and run copies `Work\`, play build `target\`
  (all gitignored); `larp_core::ensure_outside_repo` allows those four folders (`OUTPUT_FOLDERS`).
- After the move cargo reused build scripts compiled with the old `CARGO_MANIFEST_DIR` (no
  shader-replace output): `cargo clean --release -p <our crates>` once fixed it.
- Check run cleanup1 (new exe path, `Work\cache-bench`): our blobs all loaded (4933, made without 0),
  but the listed pipelines took 102 s against c3bench16's 14 s: the NVIDIA driver's own cache is
  per exe path, so a new path is cold once. The run sat at larp's start menu (no auto-start), and its
  window answered no messages from 9 s (the window mode was never applied; white, "Not Responding");
  cause not found. The user's next start of `GTA6_Larp.bat` on the same exe was fine.

## 2026-12-06 C3SIXTY round 11: the job workers below the recording threads
- c3bench15 census (`prio=`, measured): rec 0 x8, jobs 2 x13 (one 15, one -2): the title's job
  workers preempt its recording threads on PC (the console gives those their own cores).
- Cut `jobs` (on by default): a keeper lowers job workers at 0..2 to below normal every 5 s; never
  raises. c3bench15 A B B A: avg -3.35 ms on all 9 warm segments (noise floor +1.25), `rec_off` -57.
- c3bench16 (default path, no `LARP_SIXTY`): 13 lowered; all phases avg 39.39 ms (c3bench14 with
  the sampler 41.63); window behind others the whole run (`front_pct` 0, DLSS-FG WARN x3); one
  577 ms frame at world entry (69 s): no pipeline creation, D3D background threads in D3DSCache
  and the driver's compiler, job workers on their wait stubs: not explained (open).

## 2026-12-06 C3SIXTY round 10: the processor is full; the XMA decoder cut; jobs and host sampled
- c3bench13 (measured): `sys_busy` 13.0 of 16, process 427 ms a frame (jobs 197, items 145, host
  39 with the XMA decoder its heaviest thread); `rec_off` 81 of 225: the chain is preempted.
- Code: the decoder walked and locked every context each pass (woken by each read command); now
  the enabled ones only (bitset under the voice lock, unit test). Transform twiddles computed once
  (unit test: same bits). Sampler slot `jobs`; `host_by` (host threads by name).
- c3bench14 (16:00, 2 passes, cuts on): warm pass 2 against c3bench13's (same cuts) -7 to -15 %
  avg on all 12 segments; process 427 -> 401, `rec_item_cpu` 145 -> 132, host 38.8 -> 36.6, XMA
  7.7 (no figure before). Not ours alone: C3VIEWS and C3HITCH merged between the runs (inferred).
- Jobs: 142 of 187 ms land on the wait stub (bursts under 2 ms); placed: title 31.6, larp 10.8.

## 2026-12-06 C3MAPKEYS: W/S zoomed the map in a car
- The user: on the map W and S zoomed. The keys kept the player's map (CAR: W/S = triggers,
  which zoom the map; the 14:37 crash log: in a Chavos XS). On the map the keys and glyphs are now
  the on-foot map's (left stick: pans).

## 2026-12-06 C3MAPHOVER: the mouse's map pick took a blip ~180 px away
- The user (18:58, two shots): the destination went to an Ammu-Nation down-right of the cursor.
  The play log: camera viewport = device (3440x1440), so C3MAPCUR's scale was not it. Title: the
  blip test hovers the nearest blip within a tuning radius (px) and Set Destination takes it; a
  pad's cursor snaps there, the mouse's (no snap) not. Mouse radius now 3 % of the view height.

## 2026-12-06 C3HITCH 2: misses load their siblings; long frames named from 150 ms
- The 14:37 play (kept drawn pipelines on): 2 world frames ≥ 500 ms (title threads loading 2 in
  534 ms, 59 in 908 ms), against 50 at 13:06; 100-456 ms present gaps in 19 more windows, unnamed.
- Census of the user's lists (`created::sibling_census`): by vertex/mesh shader 51 % of first
  draws had a drawn sibling before them (13,645 in their groups), by pixel shader 31 %. A miss now
  queues its group on the workers, kept. Line every 30 s "siblings of misses (C3HITCH 2)":
  `in_time` against `late`, `title_thread_makes`. The long-frame WARN from 150 ms. Unconfirmed.
- 14:59 play (255 s of world): 2 long frames, both mesh pipeline loads (2 in 1,679 ms; 4 in 391);
  siblings 1,237 queued, 4 in time. Blob counts by kind now INFO every 30 s.

## 2026-12-06 C3MAPCRASH: opening the map crashed the game (our C3MAPCUR call)
- The user's play (14:37-14:45) crashed at the map's first frame: the title's minidump
  (larp-data\7952987A\temp) reads 0x70 at image+0x4f21d03 (a parent walk, `[rcx+0x70]`), called
  from the size function image+0x22da840 with rcx 0. C3MAPCUR called it with 0, wrongly read as
  unused. Now it gets the set-cursor path's argument (scene getter image+0x23243c0), none if null.

## 2026-12-06 C3FRONT: the game's window comes to the front at every start
- The user: the game started out of focus. The bench's `VICTORY_WINDOW_FRONT=1` (bench.rs
  `to_front`, once the window shows) now runs at every start; `=0` leaves it (Run-Core3 -NoFront).

## 2026-12-06 C3FPS: the validated frame gains of cores 1-2 against larp; root signature sets counted
- Audit (code, c3bench13's sixty line): of ~14 gains a core 1-2 run measured, most are already
  in larp (masks dropped, DLSS-G retain/hold, settle, kept pipelines, DXR), or work on a thread
  not on larp's chain (core 1's submission cuts: submit busy 16.6 of 46.3 ms, throttle 0.0), or
  core 2's arena (table: topics/core3-lessons.md "Frame time (C3FPS)").
- Core 2's shared roots: a share-by-bytes cache was built, then dropped: the card test showed the
  runtime already gives identical bytes one object. Kept: line `root signatures (C3FPS)` (root
  sets against pipeline sets at binds, layouts made); it decides core 2's layouts made alike.
- Applies, not ported here: core 1's early heap mirroring, for the heap pass (C3SIXTY's line).

## 2026-12-06 C3VIEWS: placed views' junk words zeroed (shapes kept for the run)
- Reported in larp by others: views of placed memory kept forever, ~250 MB a minute. Ours had it:
  `shape_of` keyed the shape by all 14 resource and 14 view words; shapes are never freed and,
  past 4,194,304, each view became a view table entry, never freed either.
- Title (FUN_144d9f200, constant buffers' raw views): resource words 1, 13 and view words 3, 9
  never written (stack junk). Junk per kind and dimension from `d3d12_xs.h`; now zeroed at the
  view's making and in `shape_of` (`without_junk`). Tests `c3views_tests`.
- Line "placed views (C3VIEWS)" every 30 s: `shapes` must flatten, `new` near 0, `reused_pct`
  near 100. Not yet run. (core3-views.md)

## 2026-12-06 C3HANG, C3HITCH: the play's crash and its 500 ms frames
- The user's play (13:06-13:52) ended in the title's watchdog write (0x142215c35), as c3bench5 did.
  `stalls.log` frame 56423, two dumps 19.5 s apart: a job thread at 0x1450eb826 in `FUN_1450eb750`,
  an entity-map lookup with no exit but the key; main waits for that job (measured). Fix: our hook
  stops at a missing key and WARNs its key and the map's state (cause of the miss: open).
- 50 world frames ≥ 500 ms in that play: 41 with title threads loading pipelines from blobs (450-600
  ms), 6 more with a make. Kept drawn pipelines (C3ERRORS r9's candidate) on by default.
- Play sessions now write `probes\probe-play.log`. Unconfirmed: needs a run.

## 2026-12-06 C3MAPCUR: map waypoints under the cursor at a render size under the output
- The user's play: a waypoint set on the map landed ~1 km away. Code (ghidra): SetCursorNorm's
  pixels are the device's size; the pick divides them by the map camera's viewport. Settings had
  `upscaler_mode = 0.75` at 3440x1440. The hook now scales the fractions by camera over device and
  restores them; logs both sizes. Not yet confirmed in a run (no log of the user's play).

## 2026-12-06 The menu right of the F3 panel; benchmark picks after a run; rumble, Exit game
- The user's play (3440x1440): the menu over the F3 panel. zrox.log: `screen canvas None, first
  view Some((3440.0, 1440.0))`: no 16:9 view at 21:9, no UI size, so no span on page v5.
  zrox-rt now takes the first view when screen-shaped (mouse and ESP had 1920x1080 there too).
- The panel 16 % down (under the HUD row); the menu moves right of it (page v3 edges, filled by
  core 3 for the first time; `clear_panel`), the mouse's hit tests with it.
- F10 Benchmark: after a run only Run took a press (`menu_act` asked for no result); fixed.
- F10 Game: Controller rumble 0-100 % (C3RUMBLE, kept in `settings.ini`), Exit game (C3EXIT).

## 2026-12-06 Z-ROX plus5 taken in; benchmark parts and repeats; the panel beside the menu
- Z-ROX plus5 (their free camera, Key bindings page, settings file, pages) over 0.2.7; ours kept:
  the Xbox button count, heat and money by account, Set cash/Clear cash, the benchmark (its own
  camera `benchcam.rs`, not restoring saved switches in a benchmark run). Our menu placement went.
- C3OVERLAP: page v5 has the menu's span; the F3 panel goes beside it at every display size.
- Trainer hotkeys off by default (set in its own Key bindings); page v6 carries our key map's keys,
  its clash check names what the key does in our F10 map.
- C3BENCHPICK: F10 picks spots, phases and passes; any number of runs a session
  (`VICTORY_BENCH_RUN`). Tests only: not yet seen in a game run.

## 2026-12-06 C3SIXTY round 9: the heap pass's echo; makings and its time off the processor
- c3bench12 (measured): `heap_pass` 10-19.5 ms, in item 65 (on the chain); mirror 4.5-9.1 ms for
  536-782 makings; `same` 612-807 a frame; processor 0.57 of the wall (window fit).
- Code: the pass's own makings named their slots again (`note_buffer` -> `changed`), so the next
  pass looked at them for nothing: an echo. Cut (`PassLook`, `LARP_HEAP_ECHO=1` keeps it); card test.
- 260 s window of c3bench12: pres_max 2027 ms; the pass was in item 65, not item 11 (31.9 of
  `rec_long_by`); `pso_ms` 83 a frame there (inferred: pipelines built in that window).
- Measured next: `heap_pass_mirror_made`, `made_same`/`made_seen`, `off`/`slices`/`moves`/`wait`,
  `heap_pass_max`, `sys_busy`/`sys_other`/`sys_cpus`.

## 2026-12-06 C3DISPLAY: display resolution, window mode and native render in the F10 menu
- The user: no resolution choice in the menu, windowed only. Display resolution (every
  widescreen size whose buffers fit the 64 MiB block; read at start by `widescreen::patch`),
  Window mode (borderless by default, switched live like Alt+Enter), Render resolution native (DLAA).

## 2026-12-06 C3MENU2: F10 changes wait for Apply; the menu opens at the start screen
- The user asked for core 2's Apply / Apply and restart buttons and a menu that opens at the start
  screen once the pipelines are made, with A, Space or Enter entering the game.
- larp's F10 menu: a Game page first (Enter game at the start screen, Run benchmark, Restart);
  values wait, marked `*`, for Apply, Apply and restart or Discard (F, pad X); Space confirms.
- Opens once when larp's pipeline hold lets go; Enter game gives the title A after the keys are let go.
- C3BENCH with it: Run benchmark from the menu at the main screen presses A (after 2 s) until the
  trainer is in play; Esc before the flight withdraws the request and gives the input back.

## 2026-12-06 c3bench12: the queue WARNs gone; the heap pass on the chain; a 2 s world frame
- main d53ba5e (C3ERRORS r8, C3SIXTY r8); the c3bench9 plan. Avg 45.53, p99 87.8, hitch100 35;
  warm cuts +2.69 ms median, 8 of 9. The only WARN kind left: Streamline frame over 100 ms (65).
- Queue WARNs 2+1 -> 0; the present waited 3 times for the title's CPU gate store (3-10 ms).
- heap_pass 12.0/10.0 ms (c3bench11 13.6/12.4); in item 65 (heap_pass_by), so on the chain; its
  mirror ~5 ms (~540 views made a frame); processor time about half its wall.
- One frame of 2027 ms at ~257 s (pass 2 downtown route): title waits on jobs, streaming focus
  moved; not named (C3ERRORS r9). Shots clean.

## 2026-12-06 C3ERRORS round 9: long world frames named; drawn pipelines kept (switch)
- Sixty windows (measured): `pso_ms × frames` ≈ the window's longest frame in c3bench12 260 s (5.3 s
  of blob loads on title threads, ~10, beside 2026.6 ms), 623 s (0.37 s / 381.8), c3bench9 272 s
  (0.93 s / 960), 410 s (0.68 / 658), 452 s (0.47 / 448). Not per frame: inferred.
- Ghidra: top_sleep 0x143da3da9, 0x142215b0b (watchdog, `Sleep(1000)`), 0x1425a595c (audio frame
  timer) are background sleeps, not frame waits. The trainer's focus is a state write (zrox `streaming.rs`).
- New: `stall` long-frame watch (WARN at its end with pipelines created meanwhile), INFO slow title-thread
  creations (`blobs::slow`), drawn list + `LARP_PIPELINES_KEEP_DRAWN`. Tests: stall, created (4).

## 2026-12-06 C3SIXTY round 8: the heap pass measured by part and place; kept looks and span ends
- c3bench11 (measured): `heap_pass` 12-14 ms a frame, named 0.2-0.4, 1,319-2,560 slots, ~6,400 copies.
  By window (114) about 4.3 ms + 5.4 us a slot (inferred fit); `rec_long` and `frame_ms` follow it:
  in the span's longest item (title@0x141353d40/0/65), on the chain (inferred).
- Equal changes: a look that finds what `Picks` kept skips take and put (`Picked::same`; card
  test against take-and-put over a recorded sequence); `Span::lo`/`hi` kept; asks without a
  vector of copies. The asks stay at their place in the list (steps run in order).
- Measured next: `heap_pass_look/mirror/find/ask/cpu`, slots by why, `same`, `made`, `held`,
  `mb`, `heap_pass_by` (item, `none`), `heap_pass_long`, `heap_pass_check`.
## 2026-12-06 C3ERRORS round 8: a present waits for the title's CPU gate store
- c3bench2/3/5/11 (measured): the queue WARNs come in the first world second (10 draws/frame
  before), direct queue, `>=`, 64-bit, memory one below the reference (378/379, 384/385; c3bench5 13
  frames at 64-65 s), address 0x100000000 (c3bench2 0x85c800000).
- Ghidra: the gate word [0x1475e75d0] (8 bytes taken at start); FUN_140624cb0 counts [0x146891a00]
  up and starts job FUN_142678250 (write-backs, then the store); FUN_14031a6f0 records the wait.
- Now: the present waits ≤ 50 ms for values no list writes (`list::list_writes`) and no held
  signal sets; forced passes force fence waits first. Tests `queue::cpu_store_tests` (5).
- Unconfirmed until a run: the two queue WARN kinds 3 -> 0, new INFO "waited for ... it came".

## 2026-12-06 c3bench11: the regions WARN gone; the heap pass measured at 12-14 ms a frame
- main 5998555 (C3ERRORS r7, C3SIXTY r7); the c3bench9 plan. All phases avg 45.85, p99 89.4,
  hitch100 44 (c3bench10 45.78/88.1/32); warm cuts +2.01 ms median, 9 of 9.
- Regions "already over a buffer" WARN 1 -> 0; the beside case came 32 times at 505 s as INFO.
- heap_pass 12.4-13.6 ms a frame (~6400 copies), naming 0.2 (index works); line 4968 gone;
  rec_item_cpu -3 to -4 against c3bench10, frame unchanged. Next: the copies (C3SIXTY r8).
- Queue WARNs at 60 s ("a wait for a memory value was not met at a present", "a queue still held
  a submission"), also in c3bench2, 3, 5: C3ERRORS r8. Shots clean.

## 2026-12-06 C3SIXTY round 7: bind's heap pass names watches by index; stage_lists' viewed scratch
- c3bench10 `line_fn` (measured): bind draw.rs:3104 ~2 ms, stage_lists 4956 ~1.6, 4894 0.6-0.7, 4968 0.5.
- llvm-objdump of the run's exe (inferred): 3104 = `heap_buffers`' once-a-frame pass (inlined): the
  full `by_watch` scan with `meets` (~0.6-1.1) and the span refresh (~0.8-1.0, kept); 4956 = `stand`.
- `Picks::watches` (`Watches`: ranges by start, longest ever held) tests only watches that can meet
  a change: the same slots (unit test against the full scan). `Scratch::viewed` replaces a vector
  per table in `stage_lists` (`from_iter` 0.1-1.6 in `hot_rec`). 3154/3037/3065: roots, already compared.
- New fields `heap_pass_n heap_pass heap_pass_named heap_pass_slots heap_pass_copies`; `line_fn`
  takes three functions (next: `list_entry` 2.3-2.6, `stage::quick` 2.1-2.4).
- Unconfirmed until a bench: `heap_pass_named` and 3104 down ~0.6-1 ms, 4968 gone, `rec_item_cpu` down 1-2.
## 2026-12-06 C3ERRORS round 7: a buffer taken under a window judged by the window's asks
- c3bench10 313 s: INFO "made beside a buffer the GPU owns" (window 0x15e400000+4 MiB for 104
  bytes at 0x15e40fda0, frame 8579), then WARN "windows of title memory already over a buffer
  when it was taken" at 0x15e404720+388: the take counted every 4 MiB window over the buffer.
- Now judged by the window's asked range, as at a window's making: WARN only if it met the
  buffer, else INFO (`TAKEN_BESIDE_WINDOWS`). Test `a_window_over_a_taken_buffer_is_judged_by_its_asks`.
  Unconfirmed until a run: WARN 1 -> 0.

## 2026-12-06 c3bench10: cuts on by default confirmed, the heap WARN gone
- main 8c346e5 (C3SIXTY r6, C3ERRORS r6); the c3bench9 plan (3 spots x 4 passes, A B B A).
- Warm: pass 4 (none) - mean(passes 2,3) +2.13 ms median, 9 of 9 segments; pass 4 - pass 1 -0.73.
- Against c3bench9 (run to run): avg 50.2 -> 45.8, p99 99.2 -> 88.1, hitch100 88 -> 32, max 960
  -> 145. Marker allocations gone from sysc_rec. Shots clean.
- Heap: "indexed=360448 end=606782 ring=884736"; the null-slot WARN 1 -> 0.
- New WARN once at 313 s: regions "windows of title memory already over a buffer" (C3ERRORS r7).
- line_fn: bind draw.rs:3104 ~2 ms a frame, stage_lists 4956 ~1.6, 4894 0.7 (C3SIXTY r7).

## 2026-12-06 C3SIXTY round 6: the cuts on by default; markers made once; line_rec's stderr named
- c3bench9 (A B B A): warm p4 - mean(p2, p3) +1.39 ms avg (7 of 9 segments), p4 - p3 > 0 in all
  9: `marks`+`feed` on by default (`LARP_SIXTY_CUTS=none` for none), said once at start.
- A set marker allocated `format!` + `encode_utf16` per draw (sysc_rec 1.1-2.2 ms): now a `Mark`
  made once per pipeline and kind. Card test of the same text and UTF-16.
- `line_rec`'s `write_fmt<Stderr>` 0.9-1.2 ms was `larp_read_in_place`'s `rep movsb` (block
  named by its first byte, in the function before); blocks now start at their function.
- Long item: render phase 0x41 (FUN_141353d50), bucket 0x23 into three views; tail: the frame's
  last list (phases 0x3e-0x53). `line_fn` added to name stage_lists/bind's own blocks.

## 2026-12-06 C3ERRORS round 6: the title's view heap split; the null-slot WARN judged on it
- c3bench1-9 warned "title slots past 606782 read a null slot" (count=1245184) at 8 s, from the
  whole heap's count. The title's code: heap = pool and blocks (bump allocator; every view a
  device call makes, indexed as `(record - start) >> 5`) then a transient ring the bump never
  reaches (tables bound as tables, frame data by ring offset), read here through lists.
- The split is read from the title's globals (0x1475df188/190/168, checked to add up to the
  heap): WARN only if the indexed slots pass the end. No device-call view past 606,782 in any run
  (measured). Card tests `a_title_heap_split_must_make_the_whole_heap`,
  `the_titles_indexed_slots_fit_the_cards_heap`. Unconfirmed until a run: WARN 1 -> 0.

## 2026-12-06 c3bench9: DLSS-G skips gone, the cuts measured warm, the long item named
- main c96d3c7; downtown, suburbs-north, suburbs-south x 4 passes, cuts none, marks+feed x2, none.
- "Out of order frame" 2 -> 0, held_over=1, off_yet_generated=0: C3ERRORS r5 confirmed.
- Pass 1 is cold: pass 4 - pass 1 (both none) -5.2 ms avg, so the A B B A means flatter the cut.
  Warm: pass 4 (none) - mean(passes 2,3) +1.39 ms median (7 of 9 segments); pass 4 > pass 3 in
  all 9, although the run gets faster (pass 3 - pass 2 -2.1). Hitch100 by pass 47/31/26/25.
- rec_long_by title@0x141353d40 list 65 15-18 ms a frame; tail 0x1415b4aa0 list 1 4-5.6;
  by_check ok 125/125. Marker allocations still in sysc_rec with marks on; stderr writes
  (write_fmt) 0.9-1.2 ms on the recording threads. Shots clean in all passes.

## 2026-12-06 C3SIXTY round 5: cuts per bench pass; the long item named by draw list
- c3bench8's `turns` fell on different spots per state (route 35-54 ms by spot): no verdict on
  the cuts, though both worked (markers skipped about half, `feed_held` 7.05 → 1.7 ms).
- `Run-Bench -Passes N -Cuts a,b,..` (`LARP_SIXTY_CUTS=passes:..`) switches at each pass's first
  mark; `runlog.py sixty-passes` pairs segments across passes. Fly A B B A: pass 1 is cold.
- c3bench8: a span's longest item ~0.6 of it, starting early; the lone tail is another item.
  Ghidra: a span is one batch of FUN_1443c38a0. `rec_long_by`/`rec_last_by`/`rec_items_by` key
  each item by its list's function, int and slot. No new cut.

## 2026-12-06 C3ERRORS round 5: a present without inputs while DLSS-G is on keeps it fed
- c3bench8's skip lines (74 s, 2 s into bench segment 1, its teleport): "4154 on, reset", then
  "4155 off: no inputs" (no upscaler dispatch since the last present: the title showed a record
  again). `dlssg(false)` was set on the present thread before Present, yet DLSS-G presented in
  on mode and skipped both presents. Truly off did not hold, so the fix feeds it instead: the
  last inputs (our copies, unchanged since) with reset, constants and tags for its own frame.
- Unconfirmed until a run: "Out of order frame" 2 -> 0, `held_over` > 0 on "DLSS frame
  generation: running"; `off_yet_generated` counts presents told off at which DLSS-G still
  showed 2+ frames. Card test `a_present_without_inputs_while_on_takes_the_last_reset`.

## 2026-12-06 c3bench8: the camera out of vehicles, the cuts' turns confounded, the skip named
- C3BENCH r2 confirmed: in_vehicle starts and checks 0; the hamlet van removed (probes 14/15); 30
  shots out of vehicles. p50 37.6 ms, p99 83.4.
- `LARP_SIXTY_CUTS=turns`: per-cut medians do not add up (feed -5, marks -4, both 0); the 80 s
  cycle lands on different spots (route 35-54 ms by spot). Mechanically: markers skipped 48-61 %,
  feed lock held 7.05 -> 1.7 ms. C3SIXTY r5 pairs cuts per bench pass.
- Out-of-order skips (2): each right after a present told "off: no inputs" (after a reset). Fix: C3ERRORS r5.

## 2026-12-06 C3BENCH round 2: the bench camera kept out of parked vehicles
- c3bench7's 5 shots inside a truck, a van's cab and an RV (c3bench4 3): the game parks where
  the fixed camera stands. The trainer now measures each vehicle near the camera's path with the
  title's line probe (15 probes, a box on its axes) and removes, through the game's own removal,
  the ones whose box holds a planned point (0.5 m, roof 0.15) now or 2.5 s on; poses stay the plan's.
- Counted: `bench: inside` per segment (drawn camera inside a box at the first check, at how many
  checks; cleared, kept), larp's result/CSV `in_vehicle_*`, `vehicles_*`, the summary's totals.
- Unit tests only; the next real run must show in_vehicle_starts=0 (benchmark-world.md "Out of vehicles").

## 2026-12-06 C3SIXTY round 4: what holds the recording span; cuts marks and feed (unconfirmed)
- c3bench7: span 38.8 ms against 24.7 if the items' 197.9 spread over 8 threads; `line_rec` flat.
- Title (Ghidra): items wait for their dependency before FUN_1443c4370 (0x1443c433c, 24.1 `o/`);
  0x140527bd2 inside items is FUN_140527b80 taking per-object locks other items' draws free.
- New span counters (`rec_long*`, `rec_solo`, `rec_tail`, `span_check`), `sysc_rec` (callers of
  system DLL time), `ready` by cycles, prolog-aware unwinding.
- `LARP_SIXTY_CUTS=turns`: `marks` (DRED program marker only on a program change) and `feed`
  (heap feed copies outside its lock). Counters in core3-sixty.md; no run yet.

## 2026-12-06 C3ERRORS round 4: DLSS-G's skips and its frame-timer resets read against c3bench7
- The renumbering ran (800+ at 51-64 s, before DLSS-G on at 69 s) and stopped; the 2 skips came
  at 73.9 s anyway. DLSS-G's frame-below-last check (0x180048b28) logged nothing, so it saw one
  frame number twice (inferred). Each skip now logs our last 16 presents and the Reflex numbers.
- "Frame rate over 100 ms": 70 of 73 within 0.6 s of a bench frame over 100 ms, 2 before the
  bench (frames.csv): long frames, not a gap of ours. The WARN stays a symptom.

## 2026-12-06 c3bench6-7: the sampler's fault, then the first full run with both lines' round 3
- c3bench6 ended at 54 s in `sixty::sampler`: it read `rip - 2` of a thread on a region's first
  byte. Now read through `ReadProcessMemory` (b97cf19).
- c3bench7: flight done, no hang (the stall stacks did not fire). p50 40.2 ms, p99 84.6, hitch100
  39. `bound=chain` 92 of 93: the card is fed at the recording's pace (rec_span_share 0.83).
- Reflex renumbered 26 presents, yet "Out of order frame" stayed at 2: the fix is unconfirmed.
- 5 of 30 shots have the camera inside a parked vehicle (real world): C3BENCH round 2.

## 2026-12-06 C3ERRORS round 3: c3bench5's hang names itself; DLSS-G's out-of-order presents
- c3bench5 stopped after a teleport (357 s) until the title's watchdog (386 s); the stall's
  stacks came at 60 s, after it. Now at the first report (20 s): every thread's stack in the log
  and `stalls.log`, the title's waits under way with handle and role, the sixty line on 5 s.
- "Out of order frame" (2 at 74 s): sl.dlss_g skips a present whose frame number is not new
  (0x180048a9f); our present numbers could go back (a record shown again takes a new number
  before a tick's). A present not above the last now takes a new number (INFO line, counted).
- Round 2's Streamline changes: same frame number as the present's markers, load-time folder; no
  path to a hang found in code. DLSS-G was on from 72 s and never switched off.

## 2026-12-06 C3SIXTY round 3: c3bench4 read; bound=chain; parked samples named
- c3bench4 confirmed round 2 (rec_n 8, rec_max 27.2 → 18.7). Its `bound=card` (share 0.53) was
  a fault of the line: under 0.85 it is now `bound=chain` with `largest=`, `card_title` (idle
  with nothing of the title's handed over, ~13.5 of 22.7) and `rec_span_share` (0.82).
- `LARP_SIXTY_BG=off`: D3D background threads 115 → 0 ms, frame 47.7 → 49.4: no gain. Their
  `nvgpucomp64` is the driver's own background work (no frame thread compiles; `pso_*` added).
- ntdll+0x161dc0 = `NtWaitForSingleObject` after `syscall`: work before a park charged to the
  stub. Parked samples are now a class; `park_*`/`parks_*` name the stub and its callers from a
  copied stack; `kern`, `line_rec`. No `table_lists`/`bind` cut until `line_rec` names lines.

## 2026-12-06 c3bench5: a hang after a bench teleport, ended by the title's watchdog
- Main 5fa430b (C3ERRORS r2 in). Before the hang C3ERRORS r2's lines held: no plugin, state-query
  or back-buffer WARN; the clone note and the empty UAV INFO. New: 2x "Out of order frame".
- 357 s teleport to hamlet; from 361 s 0 fps; 378 s stall line (no larp thread waiting); 386 s
  null write at title+0x2215c35, FUN_142215a60, the title's watchdog (30 s without a heartbeat).
- Crash log: Paused, 3097 streaming requests, camera still at key-lento. Breakpad's dump has the
  main thread at its update wait but unreadable stacks for render, submit and Streamline threads.
- Cause open: C3ERRORS r3 makes a stall name every thread's stack first. 18 shots clean.

## 2026-12-06 C3ERRORS round 2: the bench runs' WARN kinds
- Streamline: a plugin folder of its own (the four asked for: no "Ignoring plugin"), DLSS-G's
  state asked on the present thread only, the back buffer's extent tagged each present, the clone
  alignment note INFO (card test: D3D12 reports 65536 for any texture made with alignment 0).
- "Frame rate over 100 ms": 82 of c3bench3's 188 followed the 5 s report, whose `sixty` census
  ran 90 ms on the present thread; the report now runs on a thread of its own.
- Empty unordered views (the title's count 0, FUN_14025ecc0) INFO. View heap: the 5090 says and
  makes 1,000,000 (options 19, card test): no larger heap, the WARN stays.
- Queue waits passed at a present say kind and value; the stall watch skips our render-phase hold
  and says pipelines made meanwhile (c3bench2's 28.8 s world start).

## 2026-12-06 c3bench4: the bench's 8 recording threads, and the D3D12 background work turned off
- "recording threads: 8" at start, no arrays WARN (C3SIXTY r2's `.zrox` skip): rec_max 27.2 ->
  18.7 ms; p50 42.1 ms (46.4 in c3bench3), p99 111.8 (135); runs differ by drift, so only the
  thread count and rec_max are the fix's own figures.
- `LARP_SIXTY_BG=off-turns`: the background threads' CPU went 115 -> 0 ms a frame (106 of it
  `nvgpucomp64`, the driver's compiler) and the frame did not gain (47.7 normal, 49.4 off): off
  is not a lever, background processing stays allowed.
- Now `bound=card` 92 of 93 lines with the card busy only 24.9 ms of 47.7: next is C3SIXTY r3.

## 2026-12-06 C3SIXTY round 2: the bench ran 5 recording threads; the sixty line names waits and stages
- c3bench1-3 logged "the title's arrays not moved: the operand at title+0xb0ef00f ...": a field
  in the Z-ROX trainer's `.zrox` section (at +0xb06d000) refused larp's array move, so every bench
  ran the title's 5 recording threads (rec_n=5) where play runs 8. The move's search now skips
  `.zrox` (`larp-loader` `relocate.rs`, 2 tests). c3bench3: no part holds the frame alone (bound
  share 0.54); the D3D12 runtime's "D3D Background Thread"s took 191 ms of CPU a frame.
- `sixty` line: the title's waits by role and place, frame threads' `rest`, recording items
  (FUN_1443c4370), the submit thread by `submitzones` stage, sampler by module and hot function
  (D3D background threads too); `runlog.py sixty`. Candidate `LARP_SIXTY_BG=off|low[-turns]`.
  Built and tested; not yet run.

## 2026-12-06 The first core 3 benches (c3bench1-3): auto-start, and the mesh clamp's cost
- c3bench1: no flight. The auto-start's 150 s of A presses started at the first poll and ran out
  during larp's 9 min pre-launch pipeline load; now its clock restarts while pipelines hold.
- c3bench2 (count path): flight done, p50 93.8 ms; `sixty` bound=card 90 of 94 windows, card
  busy 108 ms; 0 of 19.1M mesh records of the form `(X, 0, 0)`.
- c3bench3 (`LARP_MESH_ROWS=0`, larp's path): p50 46.4 ms, p99 135 (620), card busy 27.2 ms,
  frames over 100 ms 140 (1,683). The clamp path cost ~80 ms of card a frame: off by default.
- Now the bound is split, recording 45 windows and the card 44 (frame 52.8, rec_max 27, submit
  20.5, card idle 26): C3SIXTY round 2's lever. Shots clean in all three runs.

## 2026-12-06 C3MENU: the mod menu and the Keys page on core 3
- The mod menu is the trainer's own, drawn by the title's Scaleform, keys from the title's table,
  pad through our shared page: all on core 3 already, so not ported to F10 (code). Linking is a
  setting now: `mod_menu` in settings.ini (F10 page Mods), `VICTORY_ZROX` wins; default off
  (linking hooks the cheat-input handler and the trainer runs title commands every 5 s).
- F10 gets Mods and Keys pages (`larp-hle` `modmenu.rs`); C3BENCH's Benchmark page indexed
  larp's two-page cursor past its end on Left/Right from an options page (a panic): fixed.
- Trainer keys moved: Shift+F6 opened the F10 menu (our key map ignores Shift), Shift+F7 fired
  larp's capture; now Shift+F5 and Shift+F2, checked against keymap.example.txt. Not yet run.

## 2026-12-06 C3ERRORS round 1: larpplay3's errors from code
- regions ERRORs: both asks lay outside the taken buffers their lines listed (measured from the
  lines); the check now asks the ask's bytes, at every ask of a window; a window beside a taken
  buffer is INFO. Next run: no `regions` ERROR unless an ask meets a taken buffer.
- Stride-12 view left null: views in the fed heap's first 128 KiB had no line to start from
  (inferred). Fix: 2 front lines (`LARP_FED_FRONT_LINES`); INFO "made on a line of its front".
- Format-39 count-0 UAV and the stride-12 WARN now name copy, address and the title's frames.
- "title slots past 606782" making line to INFO: no title slot written past it in 3 runs.
- rpcrt4.dll served (crash handler's `UuidCreate`). Unconfirmed until a run.

## 2026-12-06 C3PORT 1: cores 1-2 lessons ported to larp, behind switches, with counters
- Mesh records: larp ran the title's indirect mesh records as made, so `(X, 0, 0)` ran nothing.
  They now go through the clamp as `(x, 1, 1)` (`LARP_MESH_ROWS=1`), counted by program. Default `0` since c3bench3: no such record in 19.1M (c3bench2), and the clamp path cost the card ~80 ms a frame.
- XOR textures (`R_X`, `Z_X`, `S_X`, `D_X`): victory's `XorPattern` in `larp-formats`, tests
  hold XG's offsets; `LARP_XOR_TEXTURES=1` (off), counted by mode.
- Tile mappings: a 5 s line by class, a journal of sends in the removal report, a floor
  (`LARP_TILE_FLOOR=1`, off).
- Not ported, measured: mesh programs past 32 KiB (no refusal in 3 larp logs, 151,195
  pipelines) and the NVIDIA LDS-subtract assertion (no line). No run yet: topics/core3-lessons.md
  "Ported" says what each line must show.

## 2026-12-06 C3EXTRAS round 1: clock, game time, widescreen, meters on core 3

- Brought as new modules: `larp-hle` `gameclock.rs` (`VICTORY_CLOCK`), `gametime.rs` (the 1/15 s
  ceiling, `VICTORY_GAME_TIME`, and the game-speed meter), `widescreen.rs` (`VICTORY_WIDE`,
  `screen` by default), `larp-gpu` `meters.rs` (`VICTORY_METERS`).
- Kept larp's: its `frame_rate` (the title's interval, floor and front-end budget) in place of
  `VICTORY_UNLOCKED`; its `upscaler_mode` in place of `VICTORY_RENDER`.
- Why widescreen: larpplay3 ran a 3840x2160 output stretched onto the 3440x1440 screen.
- Left: the pixel watch and the frame recorder/replay (both written on core 1/2's recorder).
- Unit tests and the meters' card test; no game run yet.

## 2026-12-06 DLSS 5 (DLSSNR through NGX) and the frame generation steady-frames gate (C3DLSS5)
- Runtime: NVIDIA's signed `nvngx_dlssnr.dll` 310.9.16.0 from RTX Remix's public package (`E:\CGBJ-deps\ngx-sdk-dlnr-2`, SOURCE.txt); the official DLSS 5 SDK is not public.
- Card test `dlss5_answers_and_runs_on_the_card` (RTX 5090, measured): "DLSS 5: available true" (FeatureInitResult 0x1, driver at least 615.0); 3840x2160 from 1920x1080, preset B: model 5.35 ms (median of 12), model with our encode/decode passes 4.83 ms (median of 12; clocks differ between the two loops); 5546 of 5546 texels finite, mean change 0.0070.
- Not run in the game yet. Not known: whether the title's exposure and motion-vector scale are what DLSSNR wants.
- `fgsettle.rs`: frame generation switches on only after 2 s of presents under 100 ms apart, with no pipeline being made, at start and after each of the layer's switch-offs (larpplay3 had it on 1 s in, during the pipeline load).

## 2026-12-06 C3INPUT: our input on core 3, the default
- The main tree's input modules came over unchanged but for paths into `larp-hle`
  `modules/vinput/` (gameinput hub, sony, kbm, camlook, mapcursor, vehicle, keyglyphs) and
  `larp-formats` `keyglyphs`; a small `glue.rs` stands in for victory-core/gpu (F10 menu keys,
  perf panel on F3, larp's frame count, input switches from `settings.toml`).
- larp's input stays compiled; five marked `CGBJ (C3INPUT)` edits choose ours unless
  `VICTORY_INPUT=larp`. Our hooks go through larp's `detour`; every hook head checked in Ghidra.
- Key glyphs are on by default on core 3 (`VICTORY_KEY_GLYPHS=0` turns them off).
- Not a game run yet: what the first run checks is in controls.md "Core 3: our input is the default".

## 2026-12-06 C3SIXTY round 1: the frame model and a measurement line toward 60 fps
- larpplay3 (release, INFO only): 22.7 fps in the world; preparing 9.4 ms of 43 ms; the submit
  thread never waited for the card; frame time ~ draws r 0.04. The card clock, Reflex and the
  present times are debug-level and absent from play runs. Nothing names the bound yet.
- Added `LARP_SIXTY` (off by default; `=2` with an instruction-pointer sampler): one "sixty" line
  per 5 s, title threads by role (registered at the title's `CreateThread`), the throttle
  FUN_142474740 hooked, card busy/idle, three self-checks, `bound=`. Candidate lever
  `LARP_SIXTY_FLIGHTS=2|turns` (two frames in flight). Built; not yet run. topics/core3-sixty.md.
