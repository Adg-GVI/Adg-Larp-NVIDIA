# Display: game time, frame limiters, render size, DLSS and frame generation

How frames are paced and presented. Switches: with each part below; those of cores 1-2:
[victory-readme.md](../archive/victory-readme.md) "Switches". Addresses are the image's (base 0x140000000, build 1.0.2.1).

## Game time (`victory-hle` `modules/gametime.rs`)

- **Core 3** (`larp-hle` `gametime.rs`): the ceiling and the meter below; floor, interval and front-end budget are larp's `frame_rate`; XeSS frame generation: [xess-frame-generation.md](xess-frame-generation.md); DLSS 5 and the frame generation gate: [core3-additions.md](core3-additions.md).
- **Why the title played in slow motion:** its game clock steps
  `min(1/15 s, max(seconds, floor)) * scale` per frame, so below 15 fps every frame advances the
  world 66.7 ms however long it took (0.83x at 80 ms, 0.67x at 100 ms); above 30 fps it would
  advance 33.3 ms (2x at 60). Nothing we hand the title causes it; QPC and its frequency are the
  host's (10 MHz) and right. (run gametime1)
- Evidence: the fwTimer update image+0x22264d0 (once a game frame; `QueryPerformanceCounter`,
  1/frequency at image+0x9e4f5c0 from image+0x4daa2e0) steps clocks with image+0x2226040 (`clock,
  seconds, scale, clamp`): system clock image+0xab5d010, game clock image+0xabbef40 (step at
  +0xc, copied to the global step image+0xabce278 that 20 systems read), unclamped clock
  image+0xa943788. Ceiling image+0x6159ec0 (0.0666667, shared by 65 sites; only its two loads here
  are patched). Floor image+0x6847660 (1/3000 s) or, while image+0x7453cc0 is set,
  image+0x6849844 = 1/target rate (image+0x22434a0 from image+0x2241fd0; else 30.0 at
  image+0x6159d50). Tokens and frame statistics do not feed time (the hypothesis that counting
  frames slowed the world was wrong). (unverified)
- **`VICTORY_GAME_TIME`** (on by default): the ceiling's two loads (image+0x2226045,
  image+0x2226833) are re-pointed at our float `VICTORY_GAME_DT_MAX` (0.25 s); each load checked
  byte for byte, any mismatch leaves the title alone. Run gametime1: game clock 0.79-0.93x
  without, 0.99-1.00x with. Risk: a long frame moves physics, AI and scripts by its whole length;
  lower `VICTORY_GAME_DT_MAX` (0.1) if that shows. (run gametime1)
- **`VICTORY_UNLOCKED=1`** (implies game time): the 30 fps floor's loads (image+0x222605a,
  image+0x2226854) read the title's 1/3000 s floor; our frame waits end at once (or at
  `VICTORY_FPS_CAP=<n>`); the front-end limiter is off (below). In `VICTORY_AB` (diagnostics) the
  loads are patched once and our floats follow the phase (written every 100 ms). (code gametime.rs)
- **The meter** `VICTORY_GAME_SPEED_LOG` (on, all builds), every 5 s: "game speed: 5.01 s real,
  game clock 3.72 s (0.74x), title's unclamped clock 5.01 s (1.00x), 12.1 fps, step now 66.7 ms,
  ceiling ..., floor while locked ..., front-end limiter off|on|untouched". Read it in play (the
  game clock stands still in menus). (code gametime.rs)

## Frame limiters

| Limiter | Where | Locked | `VICTORY_UNLOCKED` |
|---|---|---|---|
| The title's 33.333 ms interval | image+0x247ab10 -> `frame::set_interval` (table by sync divider image+0x61ece60) | sets our tick clock | token unit only (code) |
| Origin wait (frame start) | `frame::wait` kind 0, polled with time-out 0 | times out to the next tick | at once, or every 1/`VICTORY_FPS_CAP` (code) |
| Vblank wait | `frame::wait` kind 1 | next tick | at once / cap (code) |
| Blocking flip wait before each present | `frame::wait` kind 2, INFINITE | sleeps to the next 33.3 ms tick | at once / cap (code) |
| Tokens | `frame::wait` | frame numbers | real-time intervals (`VICTORY_FRAME_TOKENS=ticks` alone too) (code) |
| Frame statistics | `frame::statistics` | none (only latency markers ask) | none (code) |
| Game step floor / ceiling | image+0x2226040 | 1/30 s / 66.7 ms | 1/3000 s / `VICTORY_GAME_DT_MAX` (code) |
| Swap chain | host.rs `Present(0, 0)`, flip discard, 2 buffers | sync interval 0 | `ALLOW_TEARING` when the system allows; HDR10 colour space with `hdr` on ([hdr.md](hdr.md)) (code) |
| Frame latency, presents in flight | host.rs (`ahead`, `late_free_present`) | DXGI default 3; a pipeline, not a cap | unchanged (code) |
| DLSS-G / Reflex | `dlssg.rs` | Reflex low latency, `frame_limit_us` 0, no Reflex sleep | unchanged (code) |
| The title's front-end limiter | image+0x120530 (loading and front-end loops image+0x2257e80, image+0x4fd1b20); flag image+0x7453ec9 (set by image+0x5ea7cd0), budget image+0x98f84ac = 33333 µs | Sleep(2) then spin to 33.3 ms | its flag load (`mov bl, [rip+disp]`, image+0x120562) reads our byte: 0 (run gametime1) |

The front-end limiter was found in run gametime1: unlocked, our waits slept 0 ms, yet menus and
loading stayed at 33.3 ms. In play the pacing was our flip wait alone. (run gametime1)

Unlocked is the default, in the benchmark (`probes\Run-Core2.ps1`) and in the user's launcher
(core 1's launcher) alike; neither sets `VICTORY_FPS_CAP`. (code)

## Even pacing (`crates/victory-gpu/src/pace.rs`, `VICTORY_PACE`, on since run pace2: shown pictures change 32.0 -> 4.2 ms, avg frame +1.7 %)

- **Core 3:** `larp-gpu` `pace.rs` (C3BEAT, cut `pace`, on) is the flip pacer below at larp's `frame::wait` kind 2; line and figures: core3-sixty.md "The beat". The rest is core 2's record.
- **Core 3's pacer at the picture** (C3PICTURE, `picpace.rs`, cut `picture`; line `pace picture:`,
  `in_*` the card's arrivals, `out_*` the let-go). Why: presents reach `Host::present` evenly
  (c3even1) while PresentMon's shown real frames change about 2x as much with `long+pace` as
  without (c3pm2): the card's finish of each frame wanders. The swap chain presents from a queue
  of its own (`LARP_PRESENT_QUEUE=0`: the graphics queue). At picture n the graphics queue
  signals `ready` = n behind the copy; the present queue waits for it and, held, for `beat` >= n,
  then presents and signals `shown` = n; the graphics queue waits for `shown` of the last picture
  before writing the next buffer. The watcher (`larp pictures`) holds the card's arrival to the
  last let-go plus the median natural pair cost (`pace::Pacer`), at most 40 ms. c3pic2 held the
  graphics queue itself: shown change settle/look/route 2.4-2.6/2.9-3.1/3.8-4.0 ms against
  4.6/3.7-4.8/5.6-6.6, but avg frame +8.3 % (route +11 %) and route frames over 100 ms 10-11
  against 2-3: the next frame waited behind the hold. c3pic3 (present queue, A B B A, A =
  `long+pace`): avg 44.22 ms against 44.99 (-1.7 %), let-go change (`out_chg`) 0.7-2.9 ms
  against 4.4-14.4. On by default since. c3pic4 (as c3pic3, PresentMon): shown change
  settle/look/route 1.8-2.1/2.3-2.5/2.5-2.7 ms against 4.6-5.0/3.6-4.1/6.2-6.5, avg -0.3 %, shown
  over 100 ms 3 against 3. Card tests `picpace::tests` (the graphics queue goes on while held).
- **PresentMon** (`probes\Run.ps1 -PresentMon`, Run-Bench too; one admin prompt): what reaches
  the screen, `Logs\presentmon-<tag>.csv`; `python probes\runlog.py presentmon <tag>`: shown
  frames per segment (median, change, over 50/100 ms) and per pass.

- **Presents come in short/long pairs.** The title keeps one frame in flight: at present N its
  render thread waits for present N-1's token (FUN_142474740 stores token N, waits for N-1; title
  0x142474740). While the chain `C` is longer than the render thread's own part `R` ([core2.md](core2.md)
  "Frame model"), only `P(N+1) - P(N-1) = C + R` is fixed: any split `a`, `C + R - a` of a pair
  repeats itself, so the split wanders with each frame's noise. Run benchab5 (host presents, 18
  flight segments): successive changes reverse 75-94 % of the time (random ~67 %), lag-1
  correlation of intervals -0.13 to -0.81, median change 8-93 ms, pairs' median 46-145 ms ≈ two
  frames; the frame split's medians R 23, C 44.7, frame 32.9 = (C + R) / 2. (run benchab5)
- **What reaches the screen, and the step.** The picture of frame N is seen when the card
  finishes its copy (sync interval 0, tearing): the benchmark's `card_ms`. The render thread starts
  frame N+2 when token N is set, and that start is where the title reads its game step: with the
  throttle binding, the step of frame N+2 is the set-to-set interval of frame N. Holding the
  title's flip wait (round 1, run pace1, main d6764d5) evened only the presents' let-go (change
  2-35 ms on against 14-44 off, flips still 46-86 %): the chain after it (pass, sends, card)
  kept its noise in both the pictures and the steps. The pair model (C2PACE round 2, normal
  noise fitted to benchab5's segments) agrees: with the flip held, pictures and steps change
  8-34 ms; with the picture held, 0.4-6.9.
- **The pacer at the picture** (core 2, `core2::present`; `VICTORY_PACE_AT=flip` for the old
  place). The host queue waits for a fence of ours before picture N's copy; the watcher thread
  (`core 2 pictures done`) signals it at the last picture's finish plus the target, then waits
  for the picture's finish. The card's next lists queue behind the copy, so the frame after starts
  on the card on the same beat. Frame token N (put before its picture's copy, C2CH) is not set
  before its picture is finished plus the median landing (the finisher's look to its set), as
  an unheld token follows its picture (`crate::fence::set` → `core2::present::hold_token`; held at
  most 300 ms). The steps then follow the pictures two frames ahead on one beat. Nothing is let go
  or reused earlier relative to the card: the hold only delays the copy, the card's next lists
  and the token's set, as a slow card would.
- **The beat** (`pace::Beat`): a picture's natural cost is `(its frame's lists done − the
  picture three before's finish) / 2` (the finisher's look that sets its token, `finisher_took`,
  else its own finish when unheld): the pair's mean whatever our holds did, so the target never
  climbs on its own holds (round 1's median of held intervals less a margin ran to 20 % and held
  11-53 % of the waits). The target is the median of the last 24 costs (none before 6; an interval
  over 1 s starts them again); a late picture is never held (a floor, not a clock). Tests
  `pace::tests::the_beat_at_the_picture_evens_pictures_and_steps` (pictures and steps change
  under 3 ms at under 6 % of the rate on the model with benchab5's noise),
  `the_beat_does_not_follow_its_own_holds`, `the_flip_pacer_evens_the_titles_pairs`.
- **Core 2's model and switches** (record): paced pictures change 0.4-6.9 ms at 2-6 % of the
  rate (unpaced 4.3-48.5); a fixed grid (33.3/40/50 ms) costs 15-46 %. The flip pacer
  (`VICTORY_PACE_AT=flip`) holds the flip wait (kind 2, title+0x142482405) on the same beat;
  `VICTORY_PACE=turns` alternates 6 s turns; line "even pacing:" (runlog `pace_*`, `pic_*`).

## Presentation and window

- The swap chain is the window's size; the title's picture is drawn onto it scaled with its
  proportions kept (`host.rs` `present_planes`, `compose::fit`, one bilinear sample; exact at 1:1).
  sRGB pictures through an sRGB view of the back buffer (`target_format`). Tests `compose::tests`. (test compose::tests)
- Borderless window and DPI (`victory-hle` `lifecycle.rs`): `VICTORY_WINDOW`, Alt+Enter switching,
  DXGI's own Alt+Enter off (`MakeWindowAssociation`), per-monitor DPI aware before any window. (code lifecycle.rs)
- **Front-end viewports**: menus, account picker and loading projected at 3840x2160 because their
  screen viewports (image+0x58045b0, rebuilt by image+0x2493310, windowed by image+0x58048d0) read
  the graphics record's +0x134/+0x138 (the saved `resolutionFullscreen`). Patch at image+0x58048d4
  (`widescreen::screen_window`): the `vmovsd` displacement 0x20 lower, to the current resolution
  (+0x114/+0x118). Reporting the display mode or `uiResolution` in settings.xml is not the fix. (unverified)
- **Cutscene bars** (core 3, `crates/larp-hle/src/bars.rs`): the title's own by default; F10 > Picture > "Black bars in
  cutscenes" (`black_bars`) or `LARP_BLACK_BARS=off` leaves them out, the scene fills the screen and is not stretched:
  [fidelity-ports.md](fidelity-ports.md) "Black bars". (code bars.rs)

## Frame generation (`crates/victory-gpu/src/dlssg.rs`, `VICTORY_DLSSG`)

- Streamline 2.14.16, manual hooking: `slInit` before the device (after `upload::keep_room`, so
  NGX cannot take the 4 GiB below 2^37), `slSetD3DDevice`, the swap chain from a
  `slUpgradeInterface`'d factory, Reflex markers each frame. Struct layouts asserted at compile time.
  Needs hardware-accelerated GPU scheduling (`HwSchMode` 2). `VICTORY_DLSSG_FRAMES` 2x-4x. (code dlssg.rs)
- Inputs: on Series X the title never calls its FidelityFX upscaler (`victory-hle` `ffx.rs`: 0
  calls). Depth and motion vectors come from the G-buffer pass's targets, caught at its target
  bind (four or more targets, the first R16G16_FLOAT one and a depth of its size;
  `dlssg::note_gbuffer`: a set under half the area is another pass's, only while the screen's is
  recent, 0.5 s): core 1 in `draw.rs` `set_targets`, core 2 in its recorder's bind
  (`core2/list.rs` `targets` → `note_gbuffer`). Both bind the same host copies
  (`resource::host_copy`), which the tags name. Depth reversed (sky 0); motion vectors in pixels,
  current to previous, y down. No HUD-less colour is given (the HUD is in the picture). (code ffx.rs, list.rs)
- **Where the tags go** (both cores): `host.rs` `present_planes` records them into the present's
  own list (`Frame::tag`, Streamline's copies with `ONLY_VALID_NOW`) with the back buffer, after
  the picture's copy or composite. Under core 2 that list goes to the host's direct queue by
  `core2::present::execute`, behind the frame's lists in the title's call order (the line,
  [core2-recording.md](core2-recording.md) "Threads: sync, submit, present"), and before the next
  frame's: the copies read what the frame's last list wrote, whatever the title records meanwhile.
  Reflex markers: simulation and render-submit start when a frame's token is taken (after the last
  present), render-submit end at the tag, present start and end around `Present`, on the thread
  that presents (core 2: `core 2 present`). Tests `core2::tests::framegen` (card).
- **States** (`dlssg::tag_state`; Streamline is started without state tracking, so it moves each
  tagged texture from the state it is told to a copy source and back). Core 1: the state core 1
  tracks (run port2ab: depth `COPY_SOURCE`, motion vectors `PIXEL|NON_PIXEL_SHADER_RESOURCE`, in all
  67 tag lines of 40 core 1 runs). Core 2 keeps no legacy states: a host texture rests between
  lists in `COMMON`, or in unordered access when the last list that named it (by close order) left
  it so (`HostTexture::resting_uav`). An input resting for unordered access is moved to `COMMON`
  by an enhanced barrier before the tags and back after (`dlssg::tags_from_common`, `tags_done`), so
  Streamline's legacy barriers start and end in `COMMON`, the one state in which a texture passes
  between legacy and enhanced barriers (GDK "D3D12 Enhanced Barriers", validation; core 2's
  `Recorder::settle` met the same on the PC's debug layer). The G-buffer's depth has no unordered
  access (core 2 writes depth through twins). Line "frame generation every 5 s" counts tagged
  inputs in unordered access (expected 0, and the same every window: resting is known by close
  order, not run order).
- **The line** "frame generation every 5 s" (runlog `fg_*`): the title's presents and a second
  (`fg_native_fps`), presents that generated and of them with the last inputs again
  (`VICTORY_DLSSG_HOLD`), off; Streamline's frames shown per generating present (its state, asked
  every 30 presents); shown a second `(generating x per + off) / s` (`fg_shown_fps`) and its ratio
  to the title's (`fg_ratio`); tagged inputs in unordered access; switches off since the start.
  Self-check: generating + off = presents.
- Stutter: memory kept while off (`eRetainResourcesWhenOff`), hold through 8 presents without a new
  G-buffer (one-frame offs 19-24 -> 4, run all1). A held present re-tags the last title textures
  only while they are still the G-buffer's (set in the last second) or the newest upscale's. (code)
- **What Streamline does with the tags** (its source, `sl.common/resourceTaggingForFrame.cpp`):
  depth and motion vectors (`ONLY_VALID_NOW`) are copied in the present's list into clones from
  its own pool; it keeps no reference to ours, and the generation at `Present` reads only the
  clones and its own off-screen back buffer. The present's list keeps the tagged textures until
  it is reset (`Frame::held`, `host.rs` `present_planes`). Clones are recycled two presents later
  (by the Reflex present marker). In the default queue mode the presenting queue waits for the
  generation's work. (code)
- **First switch on held for steady frames** (`VICTORY_DLSSG_SETTLE`, on under core 2; `0` off,
  `all` core 1 too; `dlssg::Settle`): generation switches on only after 2 s of presents under
  100 ms apart (Streamline resets its frame timer above that) with no pipeline being made; then
  it stays open. Line "frame generation: the frames are steady ... it may switch on from now". Run
  fgon (core 2, without it) switched on at the world's start (presents 100-200 ms apart) and
  lost the device 21 presents later; see "The fgon loss" below. (test
  `frame_generation_waits_for_steady_frames_once`)
- **Measurement** (every build): the line "frame generation: the tagged textures are now ..." when the host copies tagged change (serial, address, size, format, the state given); the queue journal's picture entry ends with "frame generation's tags: ..."; the removal report adds "frame generation at the loss: presents, generating at n presents (first, last), the last tag, tagged host copies replaced, Streamline's inputs fence right after the last generating present (completed value against that present's and the one before's)".
- A Streamline warning that "timed out" (fg2 497 s: `waitCPUFence` 500 ms, value 11626, in a 783 ms frame with pacing at show holding 97 % of pictures; cause not named) carries `ours=`: core 2's `jobs` (pictures' watcher, picture's thread, Present) and the queue journal. (code)
- **The fgon loss** (fgon, 57f0094): 0x887A0006, 21 presents after the switch on; Xid 13 "Illegal Instruction
  Encoding" on 11 SMs; the queue stopped in core 2's frame-2226 lists. Not settled (history C2FG2). (run fgon)
- **The fg2 loss** (run fg2, 01d70bc, generating 2x for 550 s): 0x887A0005 at 610 s, DRED state 0,
  no page fault, 0 breadcrumb lists, no event in Windows' System log (no Xid, no TDR). Measured:
  the direct queue held only the arena's tile mappings when the device went (journal #330748-55,
  eight `UpdateTileMappings`, not seen finished; the next lists reached it 0.09 ms after the loss);
  the last `UpdateTileMappings` returned 0.66 ms before the loss, no call of ours ended with it
  gone; no list of ours was on the card (so DRED's 0 lists, `marks` on); 28.8 of 29.8 GB, never
  over the budget; Streamline logged no error. benchab1/2/4 lost the device the same way with
  Streamline not loaded: frame generation is not needed for this loss. (run fg2)
- **What removes a device so** (inferred, code and Microsoft's documents): not our code nor
  Streamline (it only passes `RemoveDevice` through; a failed clone logs and returns).
  `UpdateTileMappings` returns nothing: the video memory manager runs the GPU-address updates behind
  the queue's fence (`D3DKMTUpdateGpuVirtualAddress`); per the D3D11.2 page, an update that cannot
  make page-table memory removes the device; changing existing mappings needs none. No caller, no
  fault, no reset, as in fg2. Page tables do not show in `QueryVideoMemoryInfo` (+0.00 MB for 2,048
  regions, test `page_tables_are_made_once_with_the_floor`): the budget line cannot see them.
- **Built (C2FG3):** the floor ([core2-sync.md](core2-sync.md) "The floor"), the journal's follower
  ([workflow.md](workflow.md) "Debugging a removed device or a hang"). Counters: `c2_floor=1`,
  `c2_regions_first=30720` in every growth line; no loss in 10 min of generation (unconfirmed).
- Not read from the title: the field of view (`VICTORY_DLSSG_FOV`, 50) and the jitter. (unverified)
- **Defaults:** off in code; the launcher (`Play-VIctory.cmd`) sets `VICTORY_DLSSG=1` where the SDK
  is, under both cores (core 2 since C2FG). Turn it off (`VICTORY_DLSSG=0`) for recordings and
  picture judgements; `probes\Run-Core2.ps1` keeps it off, `probes\Run-Bench.ps1` takes the
  launcher's (on).
- Pacing with it on: our pacer evens the title's pictures (`pic_change_ms`, "Even pacing" above);
  Streamline places the generated frame between two of them.

## Output and render sizes (`crates/victory-gpu/src/sizes.rs`, `victory_hle::modules::widescreen`)

- **Core 3** (`larp-hle` `widescreen.rs`): the mode and the front end's viewports as below, no UI
  plane, larp's back-buffer budget; `screen` by default. F10 (C3DISPLAY): `display_resolution` (sizes that fit the arena, next start; env wins), `window_mode` (borderless default, live), render native (DLAA); C3CONSOLE: `console` (Console profile, series-x default or series-s, `LARP_CONSOLE`, next start; `--console` wins); the back-buffer budget is patched at each console's site whose stock differs (Series S's stock is 1080p with a 4K UI plane, 0x5200000).
- **Core 3, render size** (`dlss.rs` `render_size`): the output's times the scale, on a 16-pixel grid,
  at most 4096 pixels a side: the title's tile lists hold column and row in 8 bits each
  (`CS_ShadowRenderTiledCascades` and 14 more). 4296x1800 native renders 4096x1712 and DLSS does the
  rest (F10 and the log say so); 3440x1440 and 3840x2160 stay native. Models (`PRESETS`): M, but L
  for Ultra Performance ([lmb-ports.md](lmb-ports.md) "The model"); `LARP_DLSS_PRESET`. Ray Reconstruction: [ray-reconstruction.md](ray-reconstruction.md).
- **Output.** The title takes no display mode from the system: it picks the largest of five 16:9
  modes of its own (`{w, h, 60, 1}` at image+0x615c0c0, read by image+0x5a38910);
  `widescreen` replaces that entry before the title starts (byte-checked). The HUD and menus are
  laid out over the whole output (`widescreen::screen_window`), so a filling output puts the HUD
  at the screen's edges. (unverified)
- **The display arena**: image+0x247ad10 makes the two display buffers in a 64 MiB arena and
  checks `left over + reserve <= 0x1fffff` (`int3` at image+0x247af25). `screen` sizes fill the
  arena as 4K does; for `native` the `int3` becomes a `nop` (checked). Sizes that overflow it are
  never given. (unverified)
- `VICTORY_WIDE`: `screen` (launcher default; 4296x1800 on 3440x1440, scaled down; 16:9 screens
  keep 3840x2160), `native` (the screen's size, no rescale or bars; too large screens get their
  shape at the arena's most), `WxH`, `off` (3840x2160, bars on 21:9). Priority at launch is `VICTORY_WIDE`, `LARP_RESOLUTION`, `LARP_SET=display_resolution=...`, then the saved choice.
- `VICTORY_RENDER`: unset/`title` 2/3 per side; `dlaa` 1.0, `quality` 0.667, `balanced` 0.58,
  `performance` 0.5, `ultra` 0.333; `<n>p` (n rows at the output's shape: `1080p` = 2580x1080 on
  3440x1440); `WxH`; a scale. Rows to a multiple of 8; `Render::size` does the title's arithmetic. (code sizes.rs)
- **How the scale gets in**: the Series X upscaler class (table image+0x6300bf0; the FSR class at
  image+0x6300b50 is Series S, never called) sets its scale range in slot 9 (image+0x28f1e70:
  `[rcx+0x90]` = 2/3, `+0x94` = max with image+0x1fb4300's answer); slot 11 (image+0x7e9380)
  truncates `width * [this+0x94]`. Patch `widescreen::render_scale` (23 bytes at image+0x28f1e78,
  byte-checked): the immediate becomes our scale, `vmaxss` `vmovss`; at start only. (unverified)
- Open: 16:10 and 32:9 not seen in game; live size changes; a saved smaller `resolutionFullscreen`.

## DLSS Super Resolution (`VICTORY_DLSS`)

- **The title's upscale** (read from capture-2 with `victory replay --flow`): TAA at the render
  size before post (`TAA2:CS_TAA2_Resolve` df11dcd012cd7382: current colour table offset 56,
  depth 32, motion vectors 80, 1x1 exposure 72, history 112 -> history out UAV 136 and picture UAV
  160, all RGBA16F), helpers `CS_ReconstructSurfaces`, `CS_Disocclusion`,
  `CS_TAA2_PrepareFrameStats`; post at render size (`PS_Composite` tonemaps into R10G10B10A2);
  then `VS_TAA2_SpatialUpscale` + `PS_TAA2_SpatialUpscaleWithDithering` (4f4ec7b16673362f): a
  5-tap Catmull-Rom plus blue-noise dither into the display buffer; the HUD after it. (unverified)
- **Built** (`draw.rs` `dlss_upscale`): when the bound pixel program is
  `PS_TAA2_SpatialUpscale*` (`dlss::role`) and DLSS is on, the draw is replaced by
  `dlssg::upscale` (viewport 1; frame generation keeps 0) with the upscale's SRV, the G-buffer's
  depth and motion vectors (`dlssg::gbuffer`) and the draw's target as output; states via
  `list::ensure_state`, restored with `State::replay`. Anything missing: the title's draw runs
  (logged once). Inputs: LDR colour, no exposure, reversed infinite depth, motion vectors in
  pixels (`mvecScale = (1/w, 1/h)`), jitter (0, 0), reset on a size change or a gap over 0.5 s. (code draw.rs)
- Streamline: the same instance as frame generation (`dlssg::start`); `kFeatureDLSS` only with
  `VICTORY_DLSS` set (`off` loads it switched off for the menu). 30 failures in a row turn DLSS
  off for the run. Constants set once a frame (`dlssg::host::constants_wanted`): two upscales
  before one present failed with Streamline error 27 `eErrorDuplicatedConstants` (run disp1);
  error 27 is now taken as constants present. Lines "DLSS: supported", "options set",
  "evaluated", "upscaled in place of the title's spatial upscale"; panel `DLSS QUALITY
  2864X1200 > 4296X1800` or why off, `N MISSED`. (unverified)
- **API** (`victory_gpu::dlss`): `mode()`/`set_mode(Mode)` (`Off`, `Dlaa`, `Quality`,
  `Balanced`, `Performance`, `UltraPerformance`, `On`), `preset()`/`set_preset` (`Default`,
  `J`, `K`, `L`, `M`), `render_size(mode, output)`, `Mode::for_sizes` (DLSS runs in the mode
  the sizes are; DLAA at ≥ 95 %), `dlssg::dlss_optimal_size`. (code dlss)
- **The jitter** (not used yet): image+0x5384270 (once a frame, from image+0x6e3090, view setup
  image+0xa81940) fills 16 Halton(2,3) jitters at image+0xab4677c, steps modulo the phase count
  image+0xab4664c, scale image+0xab46650, writes per view a 0x4c-byte block at image+0xab46668
  (current, previous, 3x3 weights by offsets at image+0x62ff080; kernel by flags
  image+0xab46821..23: tent, two cubics, Gaussian `exp2(-2.29 x^2)`). The weights reach the
  resolve's constants +0x6c..+0x8c; `dlss::fit_weights` fits them back and `jitter_from_peak`
  gives the jitter. Run disp1: Catmull-Rom, misfit 0.0001-0.0005, eight phases. (unverified)
- `VICTORY_DLSS_TAA=off` (built, never run): the resolve replaced by copies of its current colour
  into both outputs, DLSS gets the fitted jitter; `off-flip` the other sign. With `VICTORY_DLSS`
  every resolve's constants +0x40..+0xb0 are logged ("the title's TAA resolve weights") for 32
  frames and every 600th. (unverified)
- Left: full DLSS with jitter (unverified); DLSS in place of `CS_TAA2_Resolve` (better DLAA);
  possible sky banding (the title dithered to 8 bits; not seen).
- Tests: `dlss::tests`; on the card `dlssg::host::dlss_upscales_a_flat_picture_on_the_card`
  (`--ignored`, needs the SDK, `--test-threads 1`); `dlssg::tests::dlss_sets_its_constants_once_a_frame`.
