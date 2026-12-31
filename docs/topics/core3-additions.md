# Core 3: our additions on larp

What of ours runs on core 3 ([core3.md](core3.md)), how, and what the first run must show.
Each of our edits in larp's files is marked with its line of work (`C3...`).

## Our input on core 3

- Keyboard, mouse and prompts are `crates/larp-controls` (truekeys, native); pads (XInput, DualShock 4
  and DualSense over HID) and the Z-ROX menu's shared page are `crates/larp-hle/src/modules/vinput/`.
  It is the default; `VICTORY_INPUT=larp` takes larp's own (Darner's `mnk.rs`, `menumouse.rs`,
  `mouselook.rs`, SDL pads), which stays compiled. larp's files are switched at the places marked
  `C3INPUT`. Details: [controls.md](controls.md).

## Our additions on core 3 (C3EXTRAS)

Our modules are new files; larp's own files carry a few lines marked `C3EXTRAS`
(`larp-hle` `lib.rs`, `settings.rs` `ui_layout`; `larp-gpu` `lib.rs`, `host.rs` `present` and
`execute_flight`; `apps/larp` `run.rs`, `hooks.rs` `backbuffer_budget_for`).

- **World clock** (`larp-hle` `gameclock.rs`): `VICTORY_CLOCK=HH:MM` as in cores 1-2
  ([workflow.md](workflow.md) "A fixed game clock", with `VICTORY_CLOCK_STEPS`); the setter and move hooked by
  `larp_loader::detour`. larp sets no time of day.
- **Game time** (`larp-hle` `gametime.rs`). larp's `frame_rate` (`LARP_FRAME_RATE`, 30/40/60)
  is the title's `frameRateLimit`, from which the title makes its frame interval, the step's
  floor and the front end's budget: larp keeps that job (larpplay3: frame_rate 60, interval
  16.667 ms). Ours: `VICTORY_GAME_TIME` (on; `0` off) re-aims the 1/15 s ceiling at
  `VICTORY_GAME_DT_MAX` (0.25 s), so a frame over 66.7 ms no longer slows the world
  ([display.md](display.md) "Game time"); "game speed: ..." every 5 s. Not brought: `VICTORY_UNLOCKED`, `VICTORY_FPS_CAP` and the even
  pacer: larp's frame waits tick at the title's interval.
- **Widescreen** (`larp-hle` `widescreen.rs`). larp offers the title's five 16:9 modes and
  stretches the picture over the window: larpplay3 ran 3840x2160 onto the 3440x1440 screen
  ("ui layout output 3840x2160", "swap chain ... width=3840 height=2160").
  `VICTORY_WIDE` (default `screen` on core 3: 4296x1800 on 3440x1440; `native`, `WxH`, `off`;
  unset with `LARP_RESOLUTION` set: larp's size): the mode table's largest entry becomes that
  size (byte-checked); the settings block gets it at every apply, no UI plane (`ui_layout`);
  larp's back-buffer block holds two buffers of it (0x2A00000 for 3440x1440); the front end's
  viewports read the current resolution (display.md "Presentation and window"). Not brought: `VICTORY_RENDER` (larp's `upscaler_mode` sets the render size under DLSS and
  FSR) and our presenter's fit (larp stretches; 4296x1800 is the screen's shape within 0.1 %).
- **Picture meters** (`larp-gpu` `meters.rs`, [picture-meters.md](picture-meters.md)): sampled
  at larp's present in a list of our own sent as a flight, before the copy and before frame
  generation's present, so frame generation on or off. The picture's layout is bracketed by
  larp's `barriers::bracket`. An alarm is logged ("picture meters: alarm: ...").
- **Left, and why:**
  - the pixel watch: core 2's `core2/pixelwatch.rs` follows core 2's recorder (binds, passes,
    `Recorder::around`); larp records lists its own way. larp's `passrec` (diagnostics:
    chosen programs' textures before and after, with `LARP_RECORD_BUFFERS` their buffer views
    too, a ring with a flash trigger, F8; [replay.md](replay.md) "The pass recorder") does part of
    that job;
  - the frame recorder and replay (`victory-gpu` `replay`, `tcap`, `apps/victory` `replay.rs`,
    `tplay.rs`; ~20,000 lines on core 1/2's lists, memory and descriptors): larp has no
    whole-frame recorder; its `capture` saves presented frames and target dumps (F7, capture
    build: replay.md; `LARP_CAPTURE_RAW`: texels as `.raw`), its loader's `replay.rs` is another thing (title functions run again for added recording
    threads). Bringing it means writing the recorder against larp's host.

## Benchmark

As on core 2: outputs in [benchmark.md](benchmark.md) "Core 3", the flight in [benchmark-flight.md](benchmark-flight.md).

- **The flight** is the add-on `Addons/benchmark` ([addons.md](addons.md)), part of every larp.exe; its marks
  come to `larp_hle::bench::benchmark_says`. No mod menu needed (until 2026-12-10 it was the trainer's).
- **Recording threads:** with the mod menu's trainer linked the title gets larp's 8 recording threads as in
  play. Runs c3bench1-3 had 5: the array move refused on a field of the trainer's section
  ([core3-sixty.md](core3-sixty.md) "The title's threads and where they wait"); since C3SIXTY
  round 2 the move skips `.zrox`.
- **Timing:** `larp-gpu/src/benchrun.rs` (from `victory-gpu`), called once per title frame from
  `queue.rs` after the present. It times the title's frames; with frame generation the
  `shown` column gives the swap chain's presents since the last title frame (generated ones
  included), and `front` whether the game's window was in front.
- **Input:** while a flight runs (`larp_hle::bench::holds_input`) the title gets nothing from the
  pad or keys and the mouse is let go, with either input: ours (the default; `vinput/glue.rs`
  `benchrun` answers from `crate::bench`, Esc held 2 s stops it) and larp's (`gameinput.rs`,
  `mnk.rs`: no clip, no recentre, no raw mouse). `VICTORY_AUTOSTART` presses A briefly at the
  title's menu (`larp-hle/src/bench.rs`, asked by both inputs' polls).
- **Its page in F10's Addons tab** (`Addons/benchmark/src/page.rs`, through `bench::ask`, `stop`, `stands` and
  `last_run`): all of it, or the places, parts, passes, world, hour and weather picked (`Pick::plan`, e.g.
  `downtown,beach/settle,look*2`); output in `<data dir>/bench/bench-<time>` (a launch
  `VICTORY_BENCH_OUT` as given, then `-run<n>`), the result in a panel for 60 s and under the picks. Esc or
  the page stops it. Any number of runs a session (the user, 2026-12-06): each is numbered
  (`VICTORY_BENCH_RUN`), the one before put aside; a later run keeps the player's switches. The picks take
  presses whenever no run flies or is being written.
- **Unattended:** `probes\Run-Bench.ps1` builds with `Build.ps1` and launches with
  `Run.ps1` (own cache and data copies, `VICTORY_WINDOW_FRONT=1`,
  `VICTORY_NO_CRASH_DIALOG=1`, the NVIDIA profile checked, `VICTORY_CLOCK` passed for the world
  clock line once it lands on core 3).

## Mod menu (C3MENU)

- **What it is:** the Z-ROX trainer's own menu ([trainer.md](trainer.md), [zrox.md](zrox.md)),
  linked into the title, which reads the title's keyboard table and the pad through our
  input's shared page (`vinput/gameinput.rs` `menu_share`). The layer draws it ([ui.md](ui.md) "The mod
  menu"; the trainer's Scaleform movie where it cannot). Its rows stay the trainer's: its
  commands run only inside its hook (`Game` is lent per call).
- **Linked when** its switch says so ([addons.md](addons.md)): `VICTORY_ZROX=1`/`0`, then `addon_zrox` in larp's
  `settings.ini`, then `mod_menu` there (older versions' key), read before the image is prepared; default
  **off**. Linked by `Addons/zrox/src/addon.rs` (the cache key stays the original's hash).
  Linking is not inert (code): the cheat-input handler `0x141bae8b0` gets a 7-byte jump to the
  trainer's dispatcher, which runs at every call; the trainer's start reads the player and learns
  outfits with title commands every 5 s. Bytes at the hook and the keyboard table's read
  (`0x1452399c1`) match `zrox-layout` (ghidra, 2026-12-06).
- **In the F10 menu:** its switch and page are the add-on's, under Addons ([addons.md](addons.md)); a row there opens
  the mod menu as the Xbox button does (`vinput::open_mod_menu`; our input only). The menu's own pages:
  [controls.md](controls.md) "The F10 menu".
- **Keys, one menu each:** F10 (and our F1/F6) larp's settings menu; F4 (or the key set in F10), the Xbox button or
  RB + D-pad left the mod menu. The trainer's hotkeys are **off** (`Addons/zrox/zrox.toml`: `none`
  but `menu`; the user, 2026-12-06), set in its own Settings > Key bindings, not in F10. Its clash
  check names our bindings' use of a key: page v6 carries the keys and what each does per group, and
  larp's own (`vinput/keyboard.rs` `taken_keys`, again at each change). A key is bound whatever
  Shift does. `settings::menu_tests` checks the file's keys against the default bindings.
  F10 over an open mod menu: the mod menu stays and gets no key until F10 closes. The menu's own
  F3 (search) is also the key of larp's stats: both happen.
- **The F3 stats and the menu** (C3OVERLAP, the user, 2026-12-06: the panel lower, under the HUD
  row; the menu right of it): the stats 16 % down (`overlay::CORNER_TOP`); the host fills the
  page's v3 panel edges (`overlay::corner_covers`) and the trainer moves its root right of them
  (its movie only: `clear_panel`, `root_shift`; the menu the layer draws is placed by `modview.rs`). An older trainer's span still moves the stats
  (`beside_menu`). UI size: the widest 16:9 view, else the widest screen-like one of all views
  (C3MENUSIZE: a 1024 x 1024 movie first left none, so the menu never moved; `pick_canvas`).
- No pad key opens F10.
- **Seen working** in the user's play (2026-12-06, `zrox.log`): F4, the menu, its keys, the D-pad.

## Errors (C3ERRORS)

WARN/ERROR kinds of larpplay3 (play-20261206-033728), c3bench2/3/5: cause, handling (`C3ERRORS`).

- **`regions` "window ... over a buffer the GPU owns" (2 ERRORs).** Both asks lie wholly outside
  the taken buffers the lines list (measured): the check asked whether the 4 MiB *window* met one.
  Now the ERROR is said when the *ask* meets a taken buffer; a window beside one is INFO. So at a
  buffer's taking: WARN only if the window's asks met it (open: card-memory.md "Windows asked
  before a take (C3REGIONS)"), else INFO "a buffer is taken under a window ... meet none of it".
- **"buffer view: not on an element of its host copy" (stride 12).** Fed heap's first 128 KiB had no
  64 KiB line below (inferred); now 2 front lines (`LARP_FED_FRONT_LINES`): INFO "made on a line".
- **"unordered buffer view: the host would refuse it" (format 39, count 0).** FUN_14025ecc0
  (0x14025ed33) via FUN_14511f150, count from the buffer object (+0x40): an empty buffer, which the
  console reads as 0, writes dropped: INFO "the title's view has no elements"; other refusals
  stay WARN. Frames: `larp-image-b99f876b74d4a77f.dll+offset` = Ghidra 0x140000000 + offset.
- **"title slots past 606782 read a null slot".** Title heap = pool and blocks, then a ring read
  through tables (0x145cabb00, 0x145eb2540); hook `view_heap_split`: c3bench10 INFO `indexed=...`.
- **rpcrt4.dll** is served (`modules/rpcrt4.rs`); **SDL3.dll** not loaded: pads, C3INPUT's.
- **Streamline at the start.** "Ignoring plugin 'sl.…'": it loads every `sl.*.dll` of its first
  plugin folder (`pluginManager.cpp`); now `<LARP_CACHE_DIR or temp>\streamline-plugins`, the four
  asked for, hard-linked. "slDLSSGGetState must be synchronized": `prepare` off the present thread;
  the menu offers 3 until the first DLSS-G present asks. "sanitizeResourceExtent": now tagged each
  present. "cloneResource ... alignment 65536": D3D12 reports 65536 for alignment 0 (card test): INFO.
- **"Frame rate over 100.00ms"** (Streamline): a present gap over 100 ms, the symptom of long frames.
  Graphics pipelines made ahead are released and loaded from their blob at the first draw, on the
  title thread: mostly 5-10 ms (c3bench13 `pso_ms / pso_loaded`), some 450-880 ms. The play of
  2026-12-06 13:06 (`stalls.log`): 50 world frames ≥ 500 ms, 41 with such loads, 6 more with a make.
  C3HITCH: those an earlier run drew (`drawn-pipelines.txt`) are kept (`LARP_PIPELINES_KEEP_DRAWN=0`
  off): 2 ≥ 500 ms frames in the 14:37 play. C3HITCH 2: a miss queues its vertex/mesh shader's group
  (`make::siblings_of`, ≤ 12,000; `LARP_PIPELINES_SIBLINGS=0` off); WARN "long frame" from 150 ms.
- **"Couldn't lock the mutex on sync present"** (larpplay3 at the quit, c3bench3 at a DLSS-G on).
- **queues "a wait for a memory value was not met at a present"** (c3bench2/3/5/11, first world
  second, direct queue, gate = reference − 1). The title's CPU gate ([title.md](title.md) "Queues"):
  job FUN_142678250 stores the frame-pool counter after its write-backs; nothing on the CPU waits
  for it. A present now waits ≤ 50 ms for a CPU-stored value (no list writes it, no held signal):
  INFO "waited for the title's CPU to store"; WARN only if it never came. Forced passes: fences first.
- **"Out of order frame - will skip the present"** (2 a run, ~4 s after DLSS-G on). sl.dlss_g's
  `presentFrame` (0x180048a9f) skips a present whose frame's fence values passed. c3bench8 (74 s,
  the bench's first teleport): both skips follow "on, reset" then "off: no inputs" (the title
  showed a record again, no upscaler dispatch: no depth, vectors or camera); told off, it still
  reached DLSS-G in on mode. Such a present while on now takes the last inputs, reset (counter
  `held_over`; ring "on, the last inputs again"); `off_yet_generated` and INFO "DLSS-G showed".
- **Reflex "a present came with frame number n, not above the last present's"** (`reflex.rs`
  `renumber`, C3NORT fg): it carries the last present's number + 1, the counter moved past the
  frames in flight (`IN_FLIGHT` = 6), so renumbering ends with them (to d79bd5e it never ended:
  c3nort65play 34,400 from 52 s, measured). Expected: "(n so far)" under ~100 a play.
- **Stalls** ("no frame begun for 20 s"): every thread's stack (INFO "stall stack:", innermost first,
  `module+rva`; also `stalls.log`), title waits, the sixty line every 5 s. c3bench2 88 s: the world's
  start. **The hang** (C3HANG; c3bench5 357 s, the play of 2026-12-06 at 13:51): a job thread spins in
  `FUN_1450eb750` (0x1450eb826 in both dumps), main waits on that job, then the title's watchdog
  writes 0x0 at 0x142215c35 (30 s). The function looks an entity up in the frame's entity map
  (0x14876fc48/4c/50) with no exit but the key. `titlefix.rs` stops at a missing key, writes nothing
  for it, WARNs "title entity map" (key, pool, map); why it is missing is open. Play: `probe-play.log`.

## DLSS 5 (C3DLSS5)

DLSS 5 is NVIDIA's 3D-guided neural rendering for RTX 50 cards; NVIDIA's own name for the
feature is DLSSNR. Core 3 runs it through NGX on the finished picture, behind the title's tone
mapping and before its interface, off by default (`crates/larp-gpu/src/dlss5.rs`).

### Where it comes from (sources checked 2026-12-06)

- **Streamline has no plugin.** Streamline 2.14.16 (the newest public release, 16 Oct) declares
  `kFeatureDLSS_NR` = 1004. Its changelog names a plugin `sl.dlss_nr` (2.14.0), but none ships,
  and neither does an options header.
- **NVIDIA has no public DLSS 5 SDK.** NVIDIA staff on the developer forum, 9 and 20 Nov: "not
  available for public access yet", no evaluation or preview release; partners only. Community
  tools (DLSS5ForUE5, OptiScaler DLSS-NR forks, DLSS5-Swapper) use an `nvngx_dlssnr.dll` taken
  from elsewhere (310.8.0.0 is called "leaked" on that forum thread). We do not use any of them.
- **NVIDIA's open-source RTX Remix runs it** (`src/dxvk/rtx_render/rtx_dlss_neural_rendering.*`,
  `rtx_ngx_wrapper.cpp`). Its build takes NVIDIA's package `rtx-remix-ngx_sdk_dlnr` version 2
  from NVIDIA's public package store (`packman-external.xml`). The package holds the NGX headers
  of the feature (`nvsdk_ngx_defs_dlssnr.h`, a Vulkan helper and no D3D12 helper) and the runtime
  `nvngx_dlssnr.dll` 310.9.16. We took that package. Its origin, hashes and signature (valid,
  NVIDIA Corporation) are in `<deps>\ngx-sdk-dlnr-2\SOURCE.txt`. NVIDIA's headers are not
  copied into the repository. `dlss5.rs` names the parameters it sets.
- **The feature in NGX:** feature number 18 (`NVSDK_NGX_Feature_Reserved18`).
  - Capability parameters: `DLSSNR.Available`, `.NeedsUpdatedDriver`, `.MinDriverVersionMajor`
    and `.MinDriverVersionMinor`, `.FeatureInitResult`.
  - Creation parameters: `DLSSNR.Width` and `.Height` (the output size), and
    `DLSSNR.Hint.Render.Preset` (Default, or A-G; RTX Remix uses B, "the lightweight network").
    In 310.9.16 only A differs (5.5 ms against B's 3.0 at 3440x1440); all others give B's result.
  - Evaluation inputs: `Color` and `Output` (RTX Remix uses RGBA16F at the output size), `MVec`
    and `Depth` (render size), and `ControlMask` (RGBA8: R intensity, G tone, B structure). Each
    takes a sub-rectangle.
  - Optional evaluation inputs, for evaluating at the end of the pipeline: `Backbuffer`,
    `BidirectionalDistortionField`, `UI` and `UIAlpha`.
  - Evaluation controls: `Intensity`, `LocalStructureStrength`, `LocalToneStrength`, `Style`
    (models A, B and C), `UseAutoMask` and `MaskBlendMode` (none, mean, min or max), and
    `SkinStructureStrength` (characters, with the auto mask).
  - Further evaluation values: `Reset`, `DepthInverted`, `Enabled`, `UICorrection`,
    `MVecScaleX` and `MVecScaleY`, and the optional `ScalingRatio`.
  - RTX Remix's defaults: intensity 1, structure 0.7, tone 0.3, model A, auto mask on (min),
    characters 0.5.
  - The model works on SDR values. RTX Remix tone-maps the picture before the model and inverts
    the tone map after it. It keeps the original HDR colour in the curve's shoulder (0.75-0.99)
    and calls this highlight recovery.

### How core 3 runs it

- **NGX:** the same NGX core and project as DLSS super resolution (`dlss.rs` `prepare`). NGX
  starts once per process, and Streamline starts it first: only the folders Streamline is given
  count. `streamline.rs` `ngx_folders` gives it `LARP_DLSS_PATH` and `LARP_DLSS5_PATH` beside its
  own (`dlss.rs` where there is no Streamline); without them NGX answers "not available". The log
  says which ("DLSS 5: available ..."); asked for and not available is one WARN.
- **Where it runs:** behind the draw of the title's composite pass (`PS_Composite` and its 11
  variants, known by their hashes: `TONE_MAPS`), once a frame, where its one target has DLSS's
  output size. The model works on what a display shows; that pass is what makes it (exposure,
  bloom, local tone mapping by place, looks, curve), into R10G10B10A2. No fixed curve before it
  can stand for it (c3d5b, the pass recorded). Later is too late: the title draws its interface
  over the same picture. Only under DLSS; FSR and the title's own upscaler get none. HDR pictures go
  through an SDR rendition and a gain map ([hdr.md](hdr.md) "DLSS 5 on an HDR picture").
- **What it takes:** the depth and motion vectors DLSS took, copied where DLSS ran (`given`; the
  copies frame generation makes), and the title's reset.
- **The passes** (shaders in `dlss5.rs`): `encode` copies the picture for the model and writes an
  all-ones control mask; NGX evaluates DLSSNR into a texture of ours; `decode` writes the
  picture's format, copied over the picture. 600 DLSS pictures with no composite pass are one WARN.
- **Measured:** `decode` sums how far the shown picture moved: the menu's line and the log line
  "DLSS 5: what it did to the picture" (`change_percent`; `level` is the mean of what the model saw).
- **The feature:** made on the list for the output size, preset B. Its map comes from NGX's
  capability parameters, as NVIDIA's helper asks (`LARP_DLSS5_PRESET=1`: network A). A refused
  creation is not retried for that size; 30 failed evaluations in a row give it up for the run.
  History is reset where the title resets it, and after any frame it did not run.
- **Settings** (the file and the F10 menu, page Picture): `dlss5` off/on (`LARP_DLSS5`),
  `dlss5_intensity`, `dlss5_structure`, `dlss5_tone` (0-1 in tenths), `dlss5_model` (A, B, C)
  and `dlss5_characters` (off, or 0-1; off is no auto mask). The variables are
  `LARP_DLSS5_INTENSITY`, `_STRUCTURE`, `_TONE`, `_MODEL` and `_CHARACTERS`. The menu line
  says whether it runs or why not.
- **Log:**
  - always: "DLSS 5: textures made", "DLSS 5: feature made", "DLSS 5: first evaluation
    recorded", and "DLSS 5: given up" with the reason; the panel's VRAM pool "DLSS 5";
  - in diagnostics builds, the report line "DLSS 5 ... per frame".
- **In the game** (C3D5, 2026-12-23, SDR, 3440x1440 at DLSS Quality, model C). Until then it ran on
  DLSS's linear picture behind a curve of ours: the model saw a mean level of 0.47-0.53 where the
  screen showed 0.13-0.16 (c3d5a). Now it sees 0.124 of a shown 0.126 (c3d5c, Jason's kitchen at
  midnight), once every frame, none failed; by day it moves the picture by 1.4-1.5 % (c3d5d).
  Seen on and off by turns: people gain relief and shading, surfaces and roads hardly change, no
  smear in motion. It costs the card 3.3 ms, the frame 0.9 +- 1.5 ms (the processor is the limit).
- **On and off by turns:** `dlss5 = on` in the run's settings and `LARP_SET_TURNS=dlss5=off` with
  `LARP_LMB_EVERY=<s>` (a still view) or `Run-Bench -Windows -Cuts 'now,now+-lmb'`.

### Card test

`dlss5::tests::dlss5_answers_and_runs_on_the_card` (`--ignored`, `--test-threads 1`, with
`LARP_DLSS_PATH` and `LARP_DLSS5_PATH`): NGX answers, the feature is made at 3440x1440 from
2288x960 inputs and runs with our passes on a test picture in R10G10B10A2. The model sees the
picture's own level; at intensity 0 the picture comes back as it was, also an HDR one; at 1 it
moves. With `LARP_STREAMLINE_DIR` too it runs as the game does, Streamline up first. Result (RTX
5090, 2026-12-23): the model 3.0 ms (preset B), 3.2 ms with our passes; 109 MB on the card.

## Frame generation waits for steady frames (`fgsettle.rs`, from the C3LESSONS audit)

- Frame generation (DLSS through Streamline, or FSR) switches on after 2 s of presents under 100 ms
  apart, with its inputs, no host pipeline made or queued; then open (`LARP_FG_SETTLE=0`: open
  from the start; the layer no longer switches it off itself, errors76).
- **The inputs come from the layer's upscaler** (C3NORT fg: `dlssfg::dispatched`); the title's own
  (TAA2, `upscaler=off`) gives none (c3nort65play never started, measured). While it is asked for,
  the layer's answers where the setting is off (DLSS, else FSR, at `upscaler_mode`; `dlss.rs`
  `upscaler_for`) by the frame reset, and gives the title's back after; `settings.ini` stays.
- Lines: "... the frames are steady ..."; "DLSS frame generation: on, n generated", "... asked for
  n"; "... held off until the frames are steady again (...)"; "upscaler: the settings' choice
  taken ... for_frame_generation=true"; every 10 s while asked and shut "... held off until the
  frames are steady; ...": `presents` = `no_inputs` + `pipelines_being_made` + `over_100_ms` +
  `kept`, and the `upscaler`. Menu: "Held off until the frames are steady (last: why)".
- **Why** (larpplay3, measured): on 1 s into the run, in the pipeline load (an 8,740 ms present).
- **One frame a present** (errors76/77): never switched off (off/on showed one frame again in 12 of 19). sl.dlss_g's `shouldInterpolate` shows no generated frame without Streamline's `hasFocus` (foreground process ours or our parent; "DLSS-G disabled: window not focused"; retail has no switch): c3nort76play's 19 each had another program in front, ended with ours. At the 90th present ("... kept on ...") an INFO where every present of it was without the focus (`windowwatch::focused`, `unfocused=` = `presents=`), else a WARN (one begun in front began for another cause); an INFO at its end.
- **"FC feedback: 1"** is the driver's `NO_IFLIP`: c3nort76play's 45 each had a window shown over ours (33 ShareX captures, 1 its notice, 11 the Start menu, in front: the walk now counts it): named, an INFO; else a WARN (a window of our own process over ours is named, never counted as another program's). Lines name the window in front, those over ours, the monitor's Hz. Streamline's `rsync.cpp`/`dlfgPresent.cpp`/`flipMetering.cpp` information is logged, 32 a line; focus and interpolation changes all; a timer reset or a skipped sync present adds our last presents and the focus.

## The glow under an upscaler (C3HUNT, `shaders/replace/bloom_level.hlsli`)

- **What the title does.** The bloom's first level is half the size of the picture the upscaler hands on: CS_BloomDownsampleKaris 93cbd0fbe56c13e3 makes it for
  the glare and the metering, CS_BloomDownsampleKarisWithOpticalMask 84cab312955c0693 for the bloom. A texel is 13 taps of 2 x 2 pixels in five boxes of four, each
  tap weighed in its box by 1 / (1 + k x exposure x light): a glint that fills one tap of a box is held down by the other three. The stars, the lens ghosts and the
  masked glare blur come from that level; the log's "scene light" does not follow the switch.
- **Why an upscaler makes it glow.** The weights go by the picture's pixel: a rendered pixel with the title's own upscaler. DLSS, Ray Reconstruction and FSR hand on the screen's
  size, a rendered pixel 1.5 pixels across (Quality), 1.72 (Balanced), 2 (Performance) or 2.98 (Ultra Performance): a glint fills whole boxes and nothing holds it.
- **What runs.** Both programs are ours, one text. Where the picture is over 1.6 times as wide as the scene's depth (the input at t240, for its size alone) a tap is 4 x 4
  pixels, the 13 lie twice as far apart, and all are weighed in one. Elsewhere they are the title's own sum: held against its code on one group each, 1e-6 apart at most. **Switch:** a trial's `glow=0`: the title's weights at every size. **Counters:** `bloom_held` (93cb) and `bloom_held_mask` (84ca), the texels each held down; still with the title's own, DLAA, Quality and `glow=0`.
- **In the game** (c3hunt18, the bloom's share of 255 beside a tube lamp at night, own upscaler 2.2 to 2.5; without, then with): Performance 6.1-6.8, 1.8-2.3; Balanced 4.8, 1.4; Ultra 6.0,
  0.9; Ray Reconstruction 6.5, 2.1; ghosts 5.6 6.7 1.9, 0. Quality alike, no card time. In motion the glow is as unsteady as with the title's own (3 to 10 %, own 3 to 7), before 1 %.
  At Ultra two glints side by side still get through in part (in the model 58 of 2,400, one alone 6).
