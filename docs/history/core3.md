# History: core 3 (larp)

Newest first. One entry per item. Grep before trying something.

## 2026-12-31 C3HUNT compares release pacing without diagnostics

- DRED and Sixty are opt-in through Run.ps1 -Extra. The same optimized build with both on and
  off (124 and 127) gave 26.56 and 32.96 fps over 11 matched segments. The original play gave
  33.10 fps. Run 127 still had 35 frames over 50 ms, 25 of them on the southern suburbs route.
- For play with worktree probes set both shader directories to the play copies. Run 125 paired
  the old input parser with new shaders and was excluded. Run 126 used the right pair.

## 2026-12-31 C3HUNT indexes large texture lists

- In c3hunt115 the first south route spike landed at frame 6 in all five passes.
  Searching by texture identity cost 0.172–0.220 ms with the index and 0.593–0.822 ms without it.
  Both modes still took 80–90 ms for that frame. Keep the bounded index for the lookup saving.
- The fifth pass traced 2,383 submission waits. Inferred links to geometry item 140fd2d80 account
  for 16.945 of 26.728 s across the sample. This does not isolate a cause for the spike.

## 2026-12-31 C3HUNT tests attenuation on vehicle surfaces

- Run 123. A vehicle-only quarter fade cleared the wet tank center, 398 dark pixels to zero
  and 401 restored. The upper rim remained mottled. Leave the switch off by default.

## 2026-12-31 C3HUNT checks the doorway and neon interiors

- Runs 118, 120 and 122. Reducing the diffuse and glossy updates cut the mat's flicker,
  but raised the wood's brightness even with a roughness gate. Keep the trial off.
  The early room counters precede the new resolve counters in the copy.
- Run 120, native Potato at 23:00. All 1385 frames at Jack of Hearts, Delights and
  Tankard had the expected interior. Delights' letters stopped blinking with the world held.
- Run 122, 1099 more frames. A 32-frame floor pulse at Jack of Hearts survived the
  lamp history, farcut and glow switches. Camera (−686.53,1208.82,5.2), yaw 15, pitch −5, FOV 68.

## 2026-12-31 C3HUNT separates mat flicker from the daytime window

- Run 116 without overrides read 0xffa9 on the card. At noon 34.69% of the pane was white,
  33.41% on Potato. The mirror at 22:30 still clipped 755 of 850 pixels on the right.
- Run 114, 881 frames. The preceding daylight flags give the same mat flicker as the new
  default. Turning off primary room classification with closed rays already off cuts the
  tile score from 0.636 to 0.093 but removes daylight. Leave the classification in place.
- Run 113. No violet outside the two compass icons after four cuts to the wet truck. Sparse
  normalization cut dark excursions from 282 to 128 but left large dark areas after a pan.

## 2026-12-31 C3HUNT enables the measured daylight path

- c3hunt109. With the original shaders at 0xffa9 the 1451-frame walk passed the coverage check
  at all four sampling offsets. Wood trail 2.26–2.71% versus 2.70–2.93% in 106. The full region
  including the mat was 2.92–3.84%. The prior 0xeba9 decision followed c3nort98walkc and walke.
- Omitting 25eb, 34fb and 48e7 separately reduced mat flicker from 1.07/1.08/1.06 to
  0.33/0.49/0.45 in held trials. Skipping 34fb also clipped the wood. No programs disabled.
- 4179 first-approach observations were unsupported. Run 84 at 494–514 s showed kind 35 while
  absent and 43 on return. FUN_144e91330 gates the lookup on bit 3. Track detached owners separately.

## 2026-12-31 C3HUNT rejects extra recording and descriptor threads

- c3hunt112. Control, both trials twice, control. All 3694 consecutive intervals matched.
  At route frames 1–29, recording cost per region was 1964/2732/2585/2010 ns. Mirroring cost
  2954/3373/3357/3130 ns per handle. Both worker paths are removed. Indexed search alone
  warrants isolation. Search took 1.94/0.74/0.69/2.55 ms across the same route openings.
- The stale mirror fixture failed when a queue switched to unbind-only. It now verifies rejection
  and resets its own counts. All 15 GPU and 11 LOD tests then passed.
- All C3HUNT runs now require the crash recorder by default, including benchmarks.

## 2026-12-31 C3HUNT rejects the smooth-surface bypass

- c3hunt104. At 22:30 the RT mirror showed the lit wall but clipped zero of 850 right-side pixels
  throughout 170 frames. The reverse view shows the fluorescent tube. Without rays 108 clipped 751.
- A wet tank at 13:55 had 311/278/10/290/0/359 dark pixels before a pan with raw, local averaging,
  smooth bypass, raw, filtered and raw. Across six pans 535 frames contained no violet in the crop.
  At 412 s the bypass changed 4378 of 4472 valid samples. It also worsened tile specks at 17:30.
  The wood did not provide weighted samples at this angle. Hard cuts still need a separate check.

## 2026-12-31 C3HUNT keeps loaded rooms at reduced detail

- c3hunt111. At 112 s the southern cluster passed all 14 rows. At 224 s the bank passed all 9.
  At 0.75 after loading at 1, switching off reduced bright pixels from 242 to 3 on the tower,
  512/464 to 205/76 on the adjacent buildings, 10263 to 2256 on the bank. First approach still dark.
  4811 plans completed with 195274 edits checked against the applied sets. At 193 s the independent
  detailed slot audit exceeded its capacity by 58 samples. Exclude that window from slot totals.
- Doorway at 334 s. The mat and floor scored 2.32 and 1.79 on the live flicker meter. Four candidates
  remain after 28 trials. No single program confirmed.

## 2026-12-31 C3HUNT identifies texture work on the longest route frames

- c3hunt110 matched 2897 consecutive intervals. The longest interval of each route was frame 7.
  Recording 5682–7867 copies took 11.27–13.65 ms. Draining metadata for 3123–3233 mirrors took
  8.95–9.79 ms with zero upload lists. These are parts of an 88–93 ms interval.
- At 125 s two separate travel frames (seq 5 frames 35 and 47) took 164.795 and 160.662 ms on
  the host. The second included 47.524 ms on textures and 85.414 ms waiting at 142481f73.

## 2026-12-31 C3HUNT separates stale membership from unloaded rooms

- c3hunt106 at 129 s. The warm cluster had 12 current and two unregistered rows, despite 14 table entries.
  At 230/235/246/256 s the bank had four of nine current. Both lost their children after lowering detail.
  The tower stayed resident with all six. Its bright count went from 251 to 3 with the trial disabled.
- 67 windows balanced, 4979 plans finished. All 33 disabled windows skipped planning. The dev trial
  now checks bounded portions of the current table before accepting a complete resident group.

## 2026-12-31 C3HUNT links southern route stutters to texture work

- c3hunt105 matched 2826/2826 consecutive benchmark intervals by index and duration. All three first-30
  peaks occurred on frame 6. Pass 3 took 98.646 ms including 23.76 ms on mips and 7.62 ms on events.
  Pass 1 frame 6 instead counted 70.33 ms waiting and 2.82 ms in textures, with mips higher on frames 7–8.
  The new linked measurements separate these operations and check time and work totals.

## 2026-12-31 C3HUNT checks the original daylight programs after the rollback

- c3hunt108, DRED ready at 4 s. The original shaders with 0xffa9 ran to completion. At 117 s room 98
  gate_x16=0, EV −6.734. Pane clipping 33.74% against 89.19% stock in 103. After travel 32.71%.
  The last five presets measured 30.81–32.20%. The upper rail never lit up. No changes to the default.
- The walk had 940 consecutive frames, but 85–87% floor coverage failed the required 90%.
  At 22:30 the mirror's right side was white in 751/850 pixels at the median of 128 frames,
  while the pane had 0/2072. The same reflection appears with the original flags in 77.

## 2026-12-31 C3HUNT retires the experimental room-light latch

- c3hunt103 used the restored binaries until live substitution. Stock pane 89.19% at 100 s.
  At 123 s the changed b48d ran once and progress stopped. At 136 s 0x887A0006.
  DRED identified submission 32852 list 25 recording 597195. Both marker 1997 and first incomplete
  command 1998 named b48d. The other 131 unfinished lists had no progress. No instruction or fault address.
- Removed the entire extra latch and its two shader branches. Startup and live loading reject the retired
  pair by length and digest. Live loads log their digest. Use only the original compiled programs for the
  [daylight check](../topics/ray-tracing-off.md#the-seen-day). No second run of the failed variant.

## 2026-12-31 C3HUNT follows whole room groups across a detail switch

- c3hunt102, 23:50, tower above the highway. At 0.75 on arrival 3/1770 bright with or without the trial.
  After scale 1, dropping to 0.75 with the trial retained 256, disabling it gave 3, a second transition 248.
  The nearby cluster failed both times. The bank had zero known groups after moving to its location.
- All 19 changed reports balance by ticket and member, 2096 plans finished, no partial set.
  295/1295 registrations missed. Disabled planning still took 287 µs per submission at 112 s.
  Separate registration, residency, eligibility and scheduling on the next run. Keep automatic changes dev only.

## 2026-12-31 C3HUNT verifies GPU diagnostics before live debugging

- c3hunt94 left no command breadcrumbs. With the user's approval, archive its block and report under
  `Logs/crash-c3hunt94` and resume monitored testing after matching all 101 startup replacements to 89.
- c3hunt101 at 4/5 s confirmed forced settings and ready device probes. Required mode fails before play
  if these checks fail. The recorder bounds the command ring and associates intact markers with recordings.
  [Workflow](../topics/workflow.md#debugging-a-removed-device-or-a-hang) covers crash archives and runlog.
  Four DRED tests and synthetic append, truncate, new report and interlock checks passed.

## 2026-12-31 C3HUNT localizes a recurring long frame on the southern route

- Across c3hunt0/39/40/48/50/51/55/56/57/59 the longest of the first 30 intervals on the suburbs-south
  route occurs at frame 6–9 in 12 of 13 passes, counting from zero. The exception is 55 at frame 16.
  Baseline 0 frame 7 took 95.380 ms. In 57 without captures, frames 7/6/6/6 took 67.823/82.487/75.350/70.101 ms.
- At 140 s the host tail showed 82.5 ms, including 54.5 ms submit waits and 18.4 ms sending textures.
  At 186 s the window peak was 72.8 ms, so matching by duration alone fails. The new dev
  [tail CSV](../topics/core3-sixty-line.md#the-tail-line) associates the two clocks by present.
  Verify the matching rows before attributing the route peak to a specific operation.

## 2026-12-31 C3HUNT catches a device removal between launcher polls

- c3hunt94 reached picture 2932, then graphics stopped before fence 16491 and copy before 655.
  At 73 s all 11 submissions were still pending. The device reported 0x887A0006. No DRED breadcrumbs.
  Windows recorded nvlddmkm 153 and a WATCHDOG dump. The first unfinished list names 724 pipelines.
- Run.ps1 broke out on process exit before checking the last messages. It now checks the merged
  streams, writes the interlock before collecting diagnostics and checks again after lock acquisition.
  Seven synthetic exit cases passed. The manual interlock blocked c3hunt95 before launch.
- All 255 LOD submissions were daytime with zero edits. Only b48d and b957 changed among 101 shaders.
  Offline rebuild 97 matches all 101 sizes and logged BLAKE3 prefixes in 89, with the original 4864-byte readback.
  The specific GPU cause remains open. See [the launch rule](../topics/workflow.md#debugging-a-removed-device-or-a-hang).

## 2026-12-31 C3HUNT separates the reflection fade on weighted samples

- c3hunt88 444–500 s, rain on the truck. The first seven frames gave 309 dark pixels at rest,
  326 bypassing only early exits, zero bypassing only weighted samples and zero bypassing both.
  At 480 s all 253,824 faded samples were weighted and owned. Removing the weight on the bathroom
  tiles instead raised the spatial residual from 2.05 to 3.05. Keep the weight until locally pinned.
- Switching the filter with time held also changed exposure. Exclude those image pairs.
  All 37 complete RR intervals accounted for 11,069 evaluations and 122 SR dispatches, none held.

## 2026-12-31 C3HUNT checks the reset worker and depth prediction

- c3hunt88 84–170 s. Across 15 presets the last 11 job-free switches had a median 518.8 ms peak
  with a single long frame per reset. The second frame after the peak took 27.9 ms at the median.
  The worker drained all 104,217 references across 22 switches by 553 s.
- Across the first 14 switches all 168 unused prewarmed textures came from three Series X resets.
  Each followed two lower local shadow settings. Test whether separate histories improve coverage.

## 2026-12-31 C3HUNT separates camera fill from window light

- c3hunt89 at noon, from 165 to 195 s all 1,218 room light records were the moving camera fill.
  Leaving it out alone raised pane clipping from 89.14% to 99.32%. Adding measured daylight through
  the openings took clipping to 31.64%, with 20,232,478 rays taking that path. Restoring gave 89.76%.
- The [day gate](../topics/ray-tracing-off.md#the-day-gate) keeps both kinds of evidence. A thin-surface
  override raised the top rail's spatial residual to 10.70 vs 1.64 stock. The camera-only branch avoids it.
  Check entry and walking after the rebuild. The blind itself remains darker than with traced rays.

## 2026-12-31 C3HUNT isolates two groups of illuminated rooms on the southern skyline

- c3hunt87 at 23:50. Selecting the six-row group at detail scale 0.75 brought the tower from 3 to 257
  bright pixels, and back to 3 when released. The 14-row group restored the nearby cluster independently.
- At 173, 240 and 366 s all groups balanced. The 158 and 168 s reports each saw two host frames
  with partial groups. Neither interval establishes atomicity. Selection by ticket remains a dev trial.

## 2026-12-31 C3HUNT checks the light behind the bathroom blind

- c3hunt86. At noon the lower pane clipped 88.60% of 38,414 pixels at 115 s. Taking only measured bins
  for the back of the blind gave 64.73% at 266 s. The complementary test contributed no settled rays.
- Substituting uniform sky light left the top rail speckled. RMS of the 4-pixel horizontal residual
  was 10.54 versus 1.66 stock. Checking the actual crossing twice also left RMS over 10. Neither ships.
- The room gate was on with camera fill included. Distinguish that fill from the room's own lights next.

## 2026-12-31 C3HUNT separates the raw reflection fade from the material mask

- c3hunt85, 17:30 bathroom then rain at 13:55. At 172–452 s all 8,135 RR dispatches ran. The first
  interval at 162 s counted an outstanding request and is excluded. Count after the result from now on.
- A dev switch kept class restoration but skipped the final fade weight. Dark outliers on the tank
  fell from 391 to zero and returned to 397. The wall tile deviation was 0.17/0.17/0.15. Reinstating
  the title's dither instead gave 0.30. A global removal risks the bright floor from c3raw10.
- At 460 s all 52,363 references sent to the release worker had drained. Ten preset switches still
  paused for 530–934 ms. See [settings](../topics/hle.md#the-follow-up-frame-during-a-preset-change).

## 2026-12-31 C3HUNT checks the loaded rooms behind distant glass

- c3hunt80, bank at 23:50, scale 1. Changing only nine sibling radii took the bright area from 3.14% to
  16.13%, back to 3.28%, then 16.05%. All nine passed the initial cull either way. At 0.75 the trial
  kept nine where stock kept zero. Repeated culls shared a frame number, so frame count alone cannot verify coverage.
- c3hunt84 found the same bank ticket after travel with a different parent instance. Switching from 1 to 0.75
  and back changed the resident child item again. The [dev census](../topics/lmb-ports.md#checking-lit-rooms-in-a-dev-build)
  now records those identities. The trial rechecks them before changing one selected dictionary.

## 2026-12-31 C3HUNT isolates the blind and a second skyline

- c3hunt82 held the exposure while checking three ways to bring daylight in. Restoring day rays alone
  darkened the blind. Taking light from seen openings on all day rays lit the entire room too strongly.
- In c3hunt84 with exposure active, thin surfaces alone took pane clipping from 88.68% to 64.24% and
  back to 89.55%. The upper rail lit up too, 8.38% over 230 against zero. Two walks gave overlapping
  doorway decay ranges (0.93–1.01 and 0.95–1.09 s). No change to the default.
- From suburbs south at 23:50, three building groups lost their resident children at scale 0.75. The
  x625–654 tower went from 238 to 3 to 239 pixels above 90 in one or more channels in the 1/.75/1 cycle.

## 2026-12-31 C3HUNT keeps the scene's guides in the bathroom

- c3hunt81 at 108 s showed the scene's 2864×1200 albedo unprotected after a 2880×1216 bind with different
  motion vectors and depth. The last related release had no discard. The trace could not prove submission order.
- In c3hunt83 switching protection off/on/off/on at 110/135/159/183 s yielded 0 of 296, 292 of 292, 0 of 299
  and 299 of 299 dispatches running Ray Reconstruction at 120/150/180/200 s. The two successful windows retained
  the scene through 585 and 599 other binds. The startup window at 100 s failed dispatch accounting and is excluded.

## 2026-12-31 C3HUNT separates the second settings stall

- At 148 and 154 s in c3hunt80, dropping 4,944 and 4,514 references took 149.7 and 171.3 ms.
- In c3hunt82 the bounded worker drained 45,904 references, with no outstanding work at shutdown.
  At 76 s the first batch took 252.4 ms, spanning nine presents. At 270–320 s the second frame after
  each of nine changes took 23–32 ms. The larger initial pause remains.

## 2026-12-31 C3HUNT removes the bathroom entry starburst

- In c3hunt77/79/80 the same noon Potato entry with rays off gave ring means of 201.67/115.63/114.10 during seconds 3–8 of the film.
  The original, live trial and rebuilt shader gave four/zero/zero bulb pulses. Rebuilt star contrast fell from 23.75 to −2.03.
- At 105–110 s in 80, b48d switched from the temporary estimate to 29 weighted cells across 120 ticks. At 120 s the counters
  read 43,434,393 temporary and 9,287,770 handover rays. The 884-frame film missed none. No pixels stepped by over 50 in the crop.
- The settled pane still had 88.72% near white. Skipping 939c in a second visit took it from 89.2% to 4.0% and back to 88.8%.
  That draw removes visible geometry. Its material cannot be dropped as a fix.

## 2026-12-31 C3HUNT separates the bathroom window from the room flash

- c3hunt76 with the room held untrained, 9b75 removed the coloured ghost, 4273 the star rays, 5460 the soft glow.
  Taking out the last dropped the surrounding ring's mean RGB from 206 to 130. The pane remained over 92% near white.
- c3hunt77 the cold daylight blend ran 120 ticks on each visit. Both used the same slot, with distinct room IDs 418 and 34.
  The maximum RGB crop step fell from 51.44 to 0.98 and 1.19. In 161,184 pixels none changed by over 50.
- Native-sized glass under the blind, excluding the bottle, all three channels at least 250. At noon 88.64% and 88.52%,
  at 17:30 0.08%, at 22:30 zero and back to noon 87.07%. The pre-blend halo and bulb pulses are still open.

## 2026-12-31 C3HUNT separates the bathroom flash, distant windows and reflection noise

- c3hunt70 held back room readiness. The lighting step followed re-enabling it. Without a swap in 72, present 3590
  went from 83.22 to 142.83 mean light as the room gained 29 eligible cells. Holding too early had hidden the fault.
- c3hunt70 bank at 23:50, distance scale 1, just 2.97% bright. In 72 extending nine siblings to 717.93 m gave 15.65%.
  Registration is shared across hours. A permanent correction needs narrower scope.
- c3hunt69/71/73 truck in rain. Dark speckles on the tank track raw RR, including during a pan. The chrome stripe
  also occurs with DLSS without RR. A violet pixel count alone cannot separate reflected colour from corruption.

## 2026-12-31 C3HUNT measures the first-use preset freeze

- c3hunt69 found 21,378 byte-identical repeated reads out of 25,596 in four resets. Reuse in 71 left thousands.
- c3hunt72 had 3,285 and 3,719 repeated reads. All started before an earlier copy was ready.
- In 74 the first reset served 6,370 of 7,588 requests from 1,218 distinct reads. All 3,303 waits succeeded.
  Time taking jobs fell from 668 ms to 258 ms. The remainder of a preset change includes other work.

## 2026-12-31 C3HUNT rounds off the rainy grade and checks shadow availability

- c3hunt63 isolated the slope change. c3hunt65 compared two widths at two hours and found the narrower one shifted brightness less.
- c3hunt68 switched [the rebuilt composite](../topics/hdr.md#the-vertical-grade-before-output) to stock and back at both hours.
- In c3hunt65 the missing atlas followed the title's cascade gate. In 68 the [night path](../topics/visual-debugging.md#night-after-a-reset) ran and day resumed.
- c3hunt67 isolated room glass on the bank. The distance 1 control drifted from 28.9 to 39.8 ms. No cost estimate from this pass.

## 2026-12-31 C3HUNT checks room lighting on arrival

- c3hunt43 had no eligible cells in the bathroom. The held Potato bulb changed by 46.75 levels in one frame.
- In c3hunt65, 29 cells and 435 held Potato frames showed no repeat of the pulse.
- In c3hunt68 the room had 30 weighted cells before the first bathroom film. The first Potato film peaked at 3.84 levels.
- The [two-view patrol](../topics/presets.md#live-checks-after-a-preset-change) covers all five presets. Wider coverage and generated screens during switches remain open.
- Other open checks include the game's elapsed clock with wet ground, the texture worker trial and the separate reflection experiment.

## 2026-12-31 C3HUNT indexes shared pages during a change of preset

- c3hunt64 separated first-use waits from a long search after mapping, sampled in FUN_142473e20.
- c3hunt66 matched the ordered results for every row in seven resets including Ray Reconstruction.
- c3hunt67 reduced [the second cycle's median peak](../topics/hle.md#render-target-aliases) from 1,364 to 552 ms.
- First-use waits, a shorter second hitch and sound starvation remain open.

## 2026-12-31 C3HUNT compares the same rainy street on five presets and extra layers

- c3hunt59 established 31.65 fps over 11 matched segments at the corrected 3440×1440 output size.
- c3hunt60 saw one repeat event on the minimap. c3hunt61 showed that setting weather alone left one pass dry.
- c3hunt62 held rain and wetness through 572 source frames with [no large flash](../topics/presets.md#holding-the-rain).

## 2026-12-31 C3HUNT retires displaced light views in persistent tables

- c3hunt54 left ten old 2864×1200 light textures in 43 slots after returning to Default.
- Recheck the cast target and slot after submission. c3hunt58 kept ten current textures and none of the old set.
- [Other sizes and sweep cost](../topics/hle.md#views-of-replaced-light-textures) include four remaining old textures.
- In the separate c3hunt57 release comparison the recording tail shrank, but the matched frame interval included zero.

## 2026-12-31 C3HUNT applies the display choice for a single launch

- c3hunt48 asked for 3440×1440 but the selector read only the saved choice, yielding 4296×1800. Use the resolved value.
- Explicit `VICTORY_WIDE` and `LARP_RESOLUTION` retain priority. The saved settings remain untouched.
- c3hunt53 at 3 and 9 s reported 3440×1440 output, 2288×960 scene. At night the hold skipped incomplete source frame 5262.

## 2026-12-31 C3HUNT clears ended R16 array descriptors after submission

- Each superseded set had 54 unchanged direct slots, holding nine arrays and nine twins. Copies and rewritten slots stay intact.
- c3hunt54 returned all 486 of these slots' holds after two cycles. Retained resources fell from 162 to zero.
- This leaves ten initial format 42 textures held only by memory descriptors. [Evidence](../topics/hle.md#depth-arrays-held-after-a-frame-reset)

## 2026-12-31 C3HUNT follows individual texture charges across settings changes

- The live client returns exact memory bytes without moving the printed comparison baseline.
- In dev with `LARP_TEXTURE_HOLDS=1`, creation IDs and destruction notifications track each texture through address reuse.
- c3hunt52 found 18 resources, 40.5 MiB, held only by slots whose views had ended after each change from the second on.
- A new card test first saw no host views. It now makes the texture resident before writing descriptors, as a first use does.
- The test checks a direct write against a copy, a replacement and a returned slot. See [visual debugging](../topics/visual-debugging.md).

## 2026-12-31 C3HUNT looks up the existing NVIDIA profile from a reduced environment

- Before c3hunt48 NVAPI failed to find the program (−166) or profile (−163) and refused a write (−137).
- Setting just the missing `ALLUSERSPROFILE` to Windows' common application data path found 0x50000000 for all three queries.
- `Run.ps1` fills in the missing variable before checking. The release passed the normal check and logged 0x50000000 at 4 s.

## 2026-12-31 C3HUNT returns the old structure pool on resize

- The new live heap meter and the title's own free trace in c3hunt44 found a 500 MiB request still live after replacement.
- One checked resize call now gives the empty backing block to the title's WC allocator with rays off. Inner frees keep their route.
- c3hunt45 counted ten returns for ten replacements, including ultra back to high. The individual quality setting needs a frame reset.
- The film reader checks both bright and dark one-frame jumps. The night reset source in c3hunt44 changed over 26.6% of the frame.
- [Evidence and remaining checks](../topics/visual-debugging.md)

## 2026-12-31 C3HUNT traces a crash when returning from PS5 Pro with ray tracing off

- At c3hunt42 frame 7357 the title broke asking for a 500 MiB pool with 491.36 MiB free. The earlier pool was 700 MiB.
- The preset now keeps the Series X pool without rays. An explicit level still takes precedence.
- c3hunt43 returned to Default with no new allocation and reached the house. Other level changes still add pools. [Evidence](../topics/visual-debugging.md)

## 2026-12-31 C3HUNT keeps the last picture through the first incomplete frame

- c3hunt42 measured the source before the flip and the centre of the game's window after it. Both controls flashed, neither hold did.
- The first frame after the DLAA to native reset lost the street at night too. The hold covers that one frame without frame generation.
- The default path in c3hunt43 withheld the exact first frame and gave zero white desktop samples in both day switches.
- The source and live film still see the fault. The reset still stalls. [Evidence](../topics/visual-debugging.md)

## 2026-12-31 C3HUNT isolates the white picture in the composite

- c3hunt41 read the exposure from the 1×1 texture through the composite. It rose from 0.000130832 to 0.807732 for one present.
- Holding the input at its neighbour cut the white fraction from 97.126% to 0.002% twice. The view still jumped and lost its road.
- Rejected the shader override. [Films and measurements](../topics/visual-debugging.md)

## 2026-12-31 C3HUNT rules out the CPU exposure read as the cause of the flash

- c3hunt38 held the previous EV on each fresh read in two of four resets. The EV stopped falling to zero. The first picture stayed 97.182% white.
- Removed the trial write. The dev trace keeps the present and time to compare the CPU's readings with films.
- The composite's raw scalar stayed 256 throughout the fifth reset. [Evidence](../topics/visual-debugging.md)

## 2026-12-31 C3HUNT checks after rebuilding the resolve

- c3hunt37 showed zero coloured drops in 21 samples across two resets. A truck still timed out.
- The heavy rain sky's join followed the title's gradient in two switches. Overcast and night remain inconclusive.
- The first city picture after switching off DLAA was 97.18% white twice. The EV reached zero on two new read maps.
- [Measurements, coverage and open work](../topics/visual-debugging.md)

## 2026-12-31 C3HUNT: coloured rain drops and violet blotches: our resolve read light nobody wrote

- **Cause:** the resolve of the bounced light (34fb51b8a0312e82, C3LIGHT's) took the translucent light of neighbours the gather had not written it for. With the alias pool shared
  (C3VRAM) the ray hits lie in that memory. Now a neighbour counts only if its lobes say so. [Topic](../topics/grain.md)
- **Shown** (c3hunt36, by turns): drops 5,740 to 8,681 pixels to 0 in 3 of 3; violet 1,261 and 1,292 to 38 and 38.
- **How it was found:** `poolshare=0` took both away (c3hunt33), halves of the pool led to a pair, the ray hits' buffer and one picture (c3hunt34), a frame written down to that
  picture's three programs (c3hunt36).
- **Failed before it:** the hue rule (below); a wait where pool memory changes hands (c3hunt35: it acted 464 to 544 times a line and changed neither fault, taken out. On the card a
  test showed the next owner's pass overlapping the last one's without it: no fault of the game is known that comes from that).

## 2026-12-31 C3HUNT live tools for frame resets and shader changes

- In c3hunt30, `g.shader` counted for 500 ms while the driver took 2,797 ms for `df11dcd012cd7382`. The client now waits for the replacement pipeline.
  A worker makes it alongside the frame and discards it if cancelled. The same cause for `71883e40620a567a` is unverified.
- In c3hunt29 the films ended after 14 or 15 presents, before the reset. The new `minimum=True` keeps recording after the action.
  The index gives each picture's dimensions. `film.others` lists the originals saved separately when the size changes.
- For `g.still(screen=True)`, the host now presents one frame itself under FSR frame generation. In-game verification is pending.

## 2026-12-30 C3HUNT: violet blotches with raw reflections after a cut: the hue rule acted and did not help, taken out

- **The fault, measured better** (c3hunt29, dev 246e7c1f): the truck `phantom` on its side downtown, Ray Reconstruction with raw reflections. Its dark underside is clean in the first two pictures after a
  cut, from the 3rd or 4th on full of violet, blue and orange blotches (up to 14,194 violet pixels of a still 1900 wide), and clean again after some 20 to 25. `rr_reflections=filtered` and DLSS: 0 at all times.
- **Not the drops:** dried (`rain off; wet 0`) it is there too, 4,691 of a still 700 wide.
- **Not odd colours by lot:** the area's mean light rises from 28.3 29.5 34.6 to 35.7 34.9 45.7 where `filtered` has 28.0 32.6 33.0: red and blue too much, green nearly none.
- **What was tried** (0914c80a): a raw sample on turned ground that is much purer in colour than its 5 by 5 pixels gets their hue. On the card's made-up samples it took away 98 %. In the game, by turns three
  times, most violet pixels without 14,194, 12,423, 3,986, with it 5,854, 5,779, 6,247, while it changed up to 72,646 counted samples in 5 s. So lone samples of pure colour are not the cause.

## 2026-12-30 C3HUNT: objects at twice the distance: the scene of the rays is recorded early again

- **Asked:** `lod_scale` 2 costs 15.6 ms at suburbs-south by day (c3hunt25, dev build), 6.1 on record (c3lmb8, in the city).
- **Cause of some 5 ms, in that dev build:** of the lists that wait on one counter only the heaviest went first. At 1 that is the scene of the rays; at 2 two geometry lists weigh more, so the scene's
  stayed the fifteenth, began some 20 ms late and ended the recording alone. With the sun's rays at low, in the same run, it was 8.8 ms shorter and the frame 5.0. In the release runs on record
  (c3ehook2, c3hunt28) the scene's is the heaviest at 2 already: the gain there is unknown.
- **Now:** the cut `groupall`: all heavy lists of a group first, heaviest first. The order of submission is the title's, so the picture is the same. The order line says when each heavy list ran (`heaviest=`)
  and what items waited for command memory (`memory_ms=`). It acts only while the cut `lmb` and its part `group` are on.
- **To confirm:** by turns in a release run, `-groupall` against it, `lmb` on in both arms: `group_all` above 0, `rec_last_by` another list, `rec_active` and the frame shorter.
- **The rest** is work for more objects, spread over the recording and the job threads. Leaving out what is too small to see would win little (520 of 18,072 draws cover 1 to 4 pixels).
  [Topic](../topics/enginehook-ports.md) "The order of recording"

## 2026-12-30 C3HUNT: rain, what the title asks for and what the mod menu gives

- **Asked:** c3hunt25 showed "rain" dry for minutes, a road dry again 9 s after a thunderstorm took heavy rain's place, no lightning, no drops on a windscreen.
- **Read in the title:** rain falls under its type's clouds only; the ground's wetness is a map and a number (20 s to wet, 100 s for puddles); a held weather has all the rules
  of one that came by the plan; the thunderstorm asks for half of heavy rain. None of the rain's programs is replaced or left out by us. [Topic](../topics/rain.md)
- **Faults of the mod menu:** "Rain & wind levels" called SET_RAIN, whose number nothing reads; "Heavy rain" held the ground wet and the weather, but no rain between the clouds.
  Both hold the title's own pair for the falling rain now (0x149e6ffd0); the Weather page has Heavy rain and Tropical storm.
- **For the run that is to show it:** state fields `rain`, `rain_heavy`, `wet`, `soaked`, `lightning`, `strikes`; commands `rain` and `wet`.
- **Not explained:** the dry road and the missing lightning; by the code neither can be. **Not seen in any run:** the change itself.

## 2026-12-30 C3HUNT: the live line stopped the sound itself, by its pictures over the socket

- **Corrects the sound's entry below,** which took the stops of 35 to 53 ms for the PC's own. Windows' trace beside c3hunt25: while stills of up to 18 MB went over the loopback socket, single put-off calls
  of `tcpip.sys` held a processor for up to 75 ms (44 over 5 ms in 8.5 s; at rest 2.4 ms at most). c3hunt24's three fit it and were not traced. A smaller receive window only made it less.
- **Fix:** answers over 16 KB lie in memory shared by the connection's name for it; the socket has the line alone. An old client or exe goes on as before. Compare by `g.shared(False)`.
  Without the game (a test, 60 answers of 18 MB, three times each way): by the socket 11 or 12 sleeps of 1 ms of a time-critical thread ended over 5 ms late, by up to 69; by memory none, 1.8 at
  most, and an answer takes 18 ms for 51 to 61. [Topic](../topics/live.md) "The line"
- **A `tp`'s jump is a cut:** the title marks one only where another camera leads; its own went 54 m with none (c3hunt25). Marked in dev builds while the command lasts, `jumpcut=0`: not. `cam ... ms=0` too.
- `drivertrace.py` goes through a trace once and tells windows by driver (`--windows`); `lights` keeps 131,072 things and lets the oldest go.
- **Left:** a release's own teleports (the mod menu's) have no cut either; no run has shown any of this yet.

## 2026-12-30 C3HUNT: long frames at jumps: host copies past their bound, and textures left to the submission

- **Long frames of c3hunt24 and c3hunt25 by cause** (24 and 62, 7.4 and 50.4 s together): 33 frame resets 45.8 s and 24 just after one 4.8 s, each set off by a
  setting the live session changed (upscaler, taa, the sun's shadows, frame generation); 7 shaders tried live 3.1 s; 18 at jumps 3.4 s; 2 at a change of swap chain 0.6 s; 2 while loading 0.2 s. No change of mapping and no pipeline at a jump.
- **At a jump** the title's threads wait for the submitting one: its texture stage 470 and 575 ms in the middle window of five seconds, 800 at most (38 to 150 in calm ones), its looks at slots 290 to 680 (35 to 100).
- **Two bounds of ours:** the copies' heaps stopped at 512 MB, past which a copy takes 0.9 to 1.4 ms and not 8 us (4,302 and 3,081 of them), and of the textures made ahead 256 could wait: the
  submission made 31 and 41 % itself. Now 1 GB and 4,096, the second within its 64 MB as before.
- **The lock of the picks** (93 and 99 ms at two jumps): the log named no holder. That copies past the bound made those waits is inferred: beside the most of them no wait was longer than some 20 ms.
  `picks_wait_by=` and `picks_held_top=` name it now, and `worst_submit=` tells the longest frame by the submitting thread's places, `passes` among them.
- **Not yet seen in a run.** Switches `slabroom=0`, `texroom=0`; counters `past_was=`, `slab_heaps=`, `early_past=`, the pass marks in the [Topic](../topics/card-memory.md) "Two bounds that made frames long at jumps"

## 2026-12-30 C3HUNT: coloured rain drops at native: the title's filter makes none on the card with made-up input; a script to name what does

- **Fault** (c3hunt25): green and blue rims on the drops on dark paint with the title's filter, 639 to 3,056 pixels a still, with DLSS 1 to 250, which drew 2144x896 for its 2864x1200.
- **Tried on the card with larp's own translation and made-up input:** `CS_TAA2_Resolve` leaves a moving grey rim grey (84 cases of its other textures; of 30 made-up sets of constants a
  third blew up in light, not in hue), and so does the scene colour's history. Rims coloured in the input stay so, a quarter to two thirds of the pixels.
- **Inferred, seen in no run:** the colour is in the filter's input. No fix was written. Suspected: the colours of the reflections' own rays; the resolves' clamp made none in a model of it.
- **Added** (taken out again 2026-12-31, the cause is found)**:** `probes\drops.py`, switches by turns in a running world, as `g.pin` holds the world and the fault is gone then. Its first version's "filter shows its input" gave
  every pixel a neighbour's texel and it knew two of the 13 resolves; put right before any run. [Topic](../topics/grain.md) "Coloured rain drops"

## 2026-12-30 C3HUNT: new ground's bounced light settles again, and the trail stays away

- **Fault:** the cure of the trail behind a driving car (entry below) kept new ground from ever settling: 83 and 70 % of a dim room's pixels still growing 8 s after a cut (c3hunt22), bands on the road.
- **Cause:** its test. The neighbours' stored sum is never 0, and a probe's grain is common to all the places it looks at. In a model that gives the room's five measured shares within 1.5 points
  every variant with a test leaves some; in the game the best one 3.8 % after 14 s (c3hunt23).
- **Now:** no test. The count goes on as in the plain mean, the later frames weigh 4 times as much (2.5 at the last), switched by `lightlater=`, counted by `resolve_growing`, `resolve_leaning`. On the
  card's test whole within 60 frames, the ground 6 % too dark 22 frames after a car's shade (plain mean 17, the test's rule 8), for 14 to 37 % more grain while it grows.
- **c3hunt24:** 0.0 and 1.4 % still growing 8 s after a cut; behind eight cars, side by side, 2.6 % too dark after 22 pictures (plain mean 13.3, the test 2.2); no more flicker behind a walker.
  [Topic](../topics/bounced-light.md) "The light's memory"
- **Left:** a stronger factor (5, 6: a point less trail, more grain), a longer reach of the test, giving back what the first frames brought.

## 2026-12-30 C3HUNT: the lamps' memory and who walks up to the camera, a rule to try and its sums

- **From the code, seen in no run** (c3hunt23 looked at Jason walking away: nothing)**:** the surface rule takes for still what comes straight at a held camera, as its place in the picture hardly changes. On the card, at 8 m and
  3 cm a frame, all of it forgets by rule 2 and nothing by the title's or by 3, which leaves out what the title marks. It stays 2; 4 is what 3 was (no tile forgets).
- **c3hunt24 refutes it for the game:** 12 walks to and fro before a held camera, 1.5 to 2.2 % of what is marked refused, the same grain and flicker by 1, 2 and 3.
- **The mark:** the stencil byte, made in 0x14008eee0 of the entity's kind (0x144de6130): 0x41 a person, 0x42 a vehicle, 0x40 an object. In c3nort54off indoors a fifth of the
  picture carries bit 6 without a person: furniture. "What the player holds" was wrong.
- **To decide it in one run:** a dev build sums what kept, lost and found nothing by rule and mark, about 0.02 ms of the card a million pixels asked, none by `lampsums=0`. Lines `dev` in an `.inputs` file and a folder
  `shader-replace-dev` keep it out of every other build. The line of the rule says the one in force: in c3hunt16 it said 2 while 0 ran.
- **The bloom's two programs** added to one sum; each has its own now, behind the counters' state, where there is room. [Topic](../topics/lamp-shadows.md) "What a lamp's shadow remembers"

## 2026-12-30 C3HUNT: what stops the sound's threads: counters, a watch, and three remedies to try by turns

- **Known from the logs:** a click about once in 50 minutes of live runs, from stops of the audio thread of 30 ms and more, in a mix or outside by chance; in 6 of 32
  every time-critical thread stood. What stops them is not known: only the mix was timed.
- **Now:** the audio thread's whole way round (`soundloop.rs`), the device's periods the output missed, streams made anew, each silence with its 60 ms as parts; in
  dev builds a watch (`soundwatch.rs`) that asks Windows for a standing thread's state. **To try:** `soundring=12`, `soundfill=1`, `soundwake=1`.
- **Wrong until now:** the title sleeps after every mix, not only at a full ring; `out_silent_title` counted 2 to 5 times too many (now a ring of 4 kept beside ours);
  the audio thread took the sixty line's lock after each sleep. [Topic](../topics/chapter3-play.md) "What stops the mixer"
- **c3hunt24:** three stops of 35 to 53 ms were the PC's: every sleep late at once, one processor at interrupts for as long. Which driver is not known. No remedy is shown to help.

## 2026-12-30 C3HUNT: long frames said by the presents, and FSR goes on until XeSS is ready

- **Figures too long:** the stall watch measured a long frame to its own first look after it, and took every thread's stack in between: 1,136 ms said of 369 (c3hunt12), with the
  next frames' counts. Two presents now bound the length and all counts, each time over 150 ms is said or summed once a window, and the meter goes on over
  a change of the swap chain. [Topic](../topics/core3-sixty-line.md) "Long frames"
- **The stacks could stop the sound:** on a PC with every processor at work one thread stood 2.3 to 2.4 s for its stack (test); raised with its reader, 0.03 ms.
- **FSR to XeSS:** FSR went off as XeSS was asked for: 18 s with nothing generated while its pipelines compiled (c3hunt14). It now goes on as DLSS did; a card test of the
  host's own presents changes there and back three times. XeSS taken back while it compiles held one present for 1.4 s in it, 4 to 6 ms now. [Topic](../topics/xess-frame-generation.md) "Changing in play"
- **c3hunt24:** XeSS took over after 1.6 s, FSR generating until then (18 s with nothing before).

## 2026-12-30 C3HUNT: the heap pass is told of all a jump or a change of upscaler does

- **Seen:** 440 passes over every slot of the heap past the first 90 s in 50 of 300 runs' logs, some 110,000 slots nearly all as they were: 212 ms in the
  middle, 350 at most, the submission waiting. c3hunt12 after its jump: 255 ms of a frame of 369.
- **Cause, read from the code:** the two logs a pass asks what came since its last look. c3ehook4's reset lets go of and makes some 1,500 textures, up to two
  entries each time: past the 4,096 changes one held; the other held 16,384 ended views, and the view table has had 12,091 entries at most. c3hunt24
  names it: 6,083 changes, 67.7 ms (`heaplog=0`); 4,120 and no such pass with the fix.
- **Fix:** 65,536 of each, and the ranges met found in one walk. Without the game: after 6,000, 20,000 and 60,000 changes a pass on the card looks at no slot
  for the log's sake and leaves what a look at every slot finds. Switch `heaplog=0`. [Topic](../topics/dropit-ports.md) "Passes over every slot"
- **Not the walk:** 48 passes were 79 to 453 ms at naming few slots; the four looked at stood behind another thread's pass over every slot, which had the
  lock.

## 2026-12-30 C3HUNT: slots the title never writes again let go of the pools it gave back

- **Seen (c3hunt20, the count of the entry below):** 1,317 MB of the first pool for good, 1,014 MB of a later one for minutes: 63 copies, all held by title view
  slots 332,600 to 339,714 alone, 61 with no view in their record, 2 naming memory.
- **Cause:** the title's 62 persistent view tables, two of each. A pass writes its table only in a frame it runs in; one that stopped with the last upscaler leaves views
  of released targets, on the console bytes nobody reads. Here a host slot keeps what it shows until its record is made again.
- **Fix:** `staleslots.rs` looks at those tables for 10 s after a give-back and lets go of such slots three frames and their submissions later. On the card's test
  the heap stays until then and goes after. In c3hunt22 618 slots let go and nothing is left over (2,331 MB in c3hunt20). [Topic](../topics/hle.md) "What a frame reset costs"
- **The mapping of the entry below, in that run:** 62 to 85 ms a reset, 1,242 to 1,601 before.

## 2026-12-30 C3HUNT: a run of the pool's pages is mapped once, and a count of what holds old heaps

- **Mapping:** c3hunt15 has the growth gone, and 1.2 to 1.6 s of each reset's 2.1 to 3.1 s in mapping: each page mapped the view before it anew, one page
  longer. Now a run's view is mapped as far as it may grow and cut when the run ends otherwise. Without the game 1,050 to 1,114 ms
  before, 64 to 71 ms now, as many views; in c3hunt20 62 to 85, the reset's frame 0.8 to 1.3 s. [Topic](../topics/hle.md) "What a frame reset costs"
- **Not done:** mapping a run when it ends. The title may touch a page at once, and nothing ends the last run.
- **1,317 MB on the card:** the live pool until the first reset, left over only after one. The ranges kept empty hold none. The code has some
  six places that may hold them: `poolheld.rs` counts the copies by holder in dev builds. c3hunt20: 61 of 63 by view slots of the title's with no view in their record.

## 2026-12-30 C3HUNT: every frame reset froze the game longer than the one before

- **Fault:** 1.95 s at the first reset, 5.43 s at the last of c3hunt10; 152 to 178 ms more each time, resets to the same upscaler compared (c3hunt10, 11).
- **Cause:** ours. The title gives its alias pool back with `VirtualFree`; Windows refuses it while views lie in the range, and nobody looked. All
  earlier pools stayed mapped, and each of some 50,000 pages mapped went over every address that shows it. In the runs: the reset's stacks
  in `title_memory_view` and `aliases_of_block`, and each pool 3 to 3.7 GB above the last.
- **Fix:** `modules/memapi.rs` serves that call, `xmem::give_back` takes the views away. Without the game: nine pools 1,026 to 1,837 ms before, 951 to
  1,014 ms now. In the game (c3hunt15, 16 resets): DLSS 2.1 to 2.3 s, the title's own 2.6 to 3.0 s, no rise. [Topic](../topics/hle.md) "What a frame reset costs"
- **Not it:** pipelines (none made). **Beside it, open:** earlier pools' heaps on the card, up to 9.0 GB for minutes, 1,317 MB for good.

## 2026-12-30 C3HUNT: a lamp's traced shadow got steps and lit patches while the camera moved

- **Seen (c3hunt10, 11):** a table's shadow under a restaurant's lamp: its front edge wobbles 0.37 to 0.39 pixels standing, 0.60 to 0.80 at 4 m/s, alike with both upscalers; in the
  pictures steps on the slanted edge and a lit patch beside a chair's leg.
- **Cause, read in the code and not yet pinned in a run, the title's own design:** a pixel takes one of the four around its place in the last frame by lot, and floor from behind the leg takes the leg's light. Why the front edge, which is nearly level, wobbles more at 4 m/s is **open**.
- **Fix:** all four by their weights, and none off the pixel's own surface, in the five traces of both sets, switched by `lamphistory=`. On the card's test a slanted edge steps by 0.85 to 1.07 pixels in motion by the title's rule, by 0.27 to 0.29 by ours, 0.29 standing. In the game (c3hunt16): 4.5 % of the pixels off by the title's rule, 3.8 % by ours, for 0.12 ms.
- **Not it:** the ray's place in a block (Eighth) and the way back (Half) are the console's, step for step; no limit on the camera's movement. In a simulation twice the rays gained a third of what this does.
  [Topic](../topics/lamp-shadows.md) "What a lamp's shadow remembers"

## 2026-12-30 C3HUNT: three times the glow round lamps under DLSS and Ray Reconstruction

- **Fault** (c3hunt11, night, 4296x1800): the bloom adds 2.5 to the wall beside a tube lamp with the title's own upscaler, 7.2 with DLSS Performance, 6.8
  with Ray Reconstruction; stars 0.1 and 1.1; lens ghosts 0 and 6.9. Scene light's brightest 122-178 own, 182-243 DLAA, 750-2,070 Quality, 3,000-7,000 Performance.
- **Cause (from the title's code and a model of it that rises the same way):** the bloom's weights against glints go by the picture's pixel, and there a rendered pixel covers
  two or three. **Not it:** the coronas (left out in c3hunt15: scene light 5,559 with, 5,803 without), the chain's sizes, the exposure's scale.
- **Fix:** the first level's taps go by the rendered pixel, all 13 weighed in one. [Topic](../topics/core3-additions.md) "The glow under an upscaler"
- **Tried in the model and left:** wider taps in the title's five boxes (as much far glow as before), one weighing of narrow taps (two glints side by side get through).
- **Seen in c3hunt18, by turns with `glow=0`:** the bloom's share at Performance 6.1-6.8 to 1.8-2.3, ghosts 5.6 6.7 1.9 to 0, stars 1.1 to 0. "Scene light" did not fall: a wrong measure.

## 2026-12-30 C3HUNT: a dark, stepped trail on the road behind a driving car

- **Cause:** ours, C3LIGHT's long memory of the bounced light. A pixel just uncovered took the true mean of all its pictures, the first of them in the car's shade.
  Pinned by swapping the resolve (34fb51b8a0312e82) while the game ran: 22 pictures after the car the road was 14 % too dark, 5 % by the title's rule.
- **Fix:** a memory still growing lets go too, by the title's own length, where six of the disc's nine places bear a change out: 5 % and no steps (c3hunt6).
  [Topic](../topics/bounced-light.md) "The light's memory"
- **Not it:** the upscaler (`taa` 0), the light's level, the sun's rays. **Without the count of places** thin edges lost their memory while the view moved.

## 2026-12-30 C3HUNT: the live line's own faults that looked like the game's

- **A jump of the camera left dark tiles** for a moment: the title marks a cut only where another camera leads. A jump over 5 m or 30 degrees now makes one; the old one goes
  8 steps later (at once, every second jump fell back to the game's camera: c3hunt3). Cuts marked after three jumps of three (c3hunt4).
- **A switch of an option that was the title's own did not go back,** and the switches after it stayed on: it goes back by `default` now.

## 2026-12-30 C3HUNT: without ray tracing no ray was marched at most picture sizes

- **Fault:** c3hunt4 (Potato, 2864x1200, ray tracing off): cold white light on the living room's floor, blotches in the bathroom; b48d and 06bb
  `marched` 0, half the null inputs' reads at t241, the rest at t242.
- **Cause:** the scene's depth was taken from two of the nine forms of CS_InitDepthPyramid; the title chooses by size, 3x3 there. Over all logs t241 had a
  view at 2144x896, 2288x960 and 2293x960 alone (3x4), t242 (2x2) never. The fall back to the title's miss light hid it.
- **Fix:** an `.inputs` line names every form of its source, the one bound last is read; t242 and its code are gone; the resolve's and the screen trace's
  other forms are named too; an input 600 dispatches without a view is a WARN.
- **Seen in c3hunt9:** b48d marches 53.7 of 54.2 million rays (0 before), null inputs 21 at the start and no more (272,027 before), the floor warm, the bathroom's wall
  even; flicker of 8 px cells there 0.16 % in the median and 0.63 at the 95th hundredth, 2.3 and 10.7 before. No error line. [Topic](../topics/ray-tracing-off.md) "Inputs from other programs"

## 2026-12-30 C3GLIDE: a far advert screen blinked while the camera rose

- **Cause:** ours, C3LIGHT's waves of 48 pixels for far nets: the screen is smaller than a wave, so it was all there or all gone. Pinned by the trial `farcut` on one climb
  (blink4): jumps of 29.4 with waves, 3.2 and 5.3 without.
- **Fix:** the waves only while the camera stands. 27.0, 27.1 to 4.1, 2.1 by turns (blink5); in the flight filmed again, 0 draws by waves (glide4) and the blinking of
  all lights from 34 to 36 s, weighed by size, 570, 446, 438, 337, 179 to 184, 87, 36, 55, 5. [Topic](../topics/grain.md) "Far netting"
- **Told as fixed too early:** the entry below removed the smears, not this. Only the whole picture's sharpness had been looked at, not each light.
- **Not it:** the title's depth bias (never asked for), its culling of small things (33.4 with it off), a depth fight, the jitter's order.

## 2026-12-30 C3GLIDE: distant lights smeared in the benchmark's flight

- **Cause:** the benchmark's own camera. A separate start camera made the title mark a cut at nearly every glide, and the upscaler began afresh in full flight.
  Pinned by flying both ways by turns in one run (glide1): 5 smears in each old climb, at the marked cuts; none in the new.
- **Behind it:** the plan turned the view otherwise than the title does; the joints of the climb jumped by up to 50 pixels. Predicted from the title's own
  functions, seen in the video to 0.1-0.5 degrees, gone in glide3.
- **Play is not touched:** 61 s of driving downtown at night without a cut or a restart (glide2). [Topic](../topics/benchmark-flight.md) "How the camera moves"

## 2026-12-30 C3HUNT: tree crowns too thin in the sun's rays

- **Seen** in c3hunt3, by changing `sun_alpha_commits` while the game ran: a wall behind a tree at 102 with ours, 90 at the texture's level 3, 48 with whole cards, 76 in the
  drawn maps.
- **Not the threshold** (first idea: 0.5): `FUN_144ee0570` gives trees 0.1, below the 0.176 of their drawn shadow; 0.5 is for people's materials.
- **The level:** ours read level 0, the finest. Now the rule of the title's own rays, with the sun's disc for the lamp's size over its distance: 32 texels kept for leaves, 64
  for all else. By turns in c3hunt10, means over 25 s: under the poster 53 before, 27 and 26 now; the pavement 51, 40 and 40; the card 0.1 to 0.4 ms less (c3hunt7).
- **c3hunt7's wall (88 to 95, 79) proved nothing:** the palm moves, one reading of it is anything from 63 to 96. Behind leaves: means over 25 s, by turns.
- **32 for all** made a chain-link fence's shadow darker (52 for 60 on a road of 77): the record's kind 3 parts leaves from fences. [Topic](../topics/lamp-shadows.md) "The sun by rays"

## 2026-12-30 C3HUNT: dark towers at night with `lod_scale` 1

- **The title's own, no fix:** at 1 the second far model stands there, which has no rooms; its far windows follow `powergrids.zmt`, and at 23:50 most offices' plans are off.
- **Measured (c3hunt9):** the bank's panes are `standard`'s program at 1, `standard_2lyr_interior`'s at 2; bright pixels 4,098 and 19,475. The first far models have a state at 1 as well
  (strength 1, renewed 118 times): loaded, not drawn. Power: `da361b46` 0.3, `fadf760e` 0, `1a5ffb3a` and `17724ae1` 1.
- **Why so near:** the title's street areas (`AIWE_Global_LOD_.8`) end the first far model at 641 m there, not at 718.
- **Ruled out:** the card's test of what is hidden, the far windows' colours and ids, quads behind the far model's wall, a simpler program of the same material, a fault of ours.
- **Added, dev builds alone:** `g.lights`, `g.power` (`roomlights.rs`). `g.lights` gave places within 32 m cells until its fix the same day. [Topic](../topics/lmb-ports.md) "Far windows at night"

## 2026-12-30 The seventh release, v2026.12.30

- The user: commit, merge main, push both origins, a release on GitHub; the release before stays there.
- Source 7dfb18b (main 6177318). c3release7: the zip from a new folder to the end of a benchmark flight, no warning. [Topic](../topics/release.md)

## 2026-12-30 C3THIRDS: yellow-green reflections at native 4K

- **Cause:** the title makes the place of a pixel's three dwords in floats, which hold no odd number past 2^24: row 1456 of 3840 x 2160. The trace wrote every odd pixel's
  hit a dword aside; the readers, in whole numbers, read a mix. Pinned by changing that line alone while the game ran (c3rec1).
- **Fix:** whole numbers, in the translator (`thirds.rs`) and in 25 replacements. [Topic](../topics/ray-reconstruction.md) "Whole numbers past 2^24"
- **Wrong first idea:** something sized for 1440 rows. The line only happens to lie near there.
- **Shown** in c3rec2: 0.0 % loud pixels, 13.0 with the title's line put back. `room_cone.rs` was missing in `sources()` since C3NIGHT: a change of it would have
  been served from old translations.

## 2026-12-29 The sixth release, v2026.12.29

- The user: a line in the README that this build is not for launchers, push both origins, a release build on GitHub.
- Source cbc4bdb (main 6886b5b). c3release6: the zip's files from a new folder to the end of a benchmark flight. [Topic](../topics/release.md)

## 2026-12-29 C3CRASH: animation records written over other memory

- **The cause is the title's:** `FUN_144da2e30` counts a block's room in 32 bits and stores 16; the 1365th mark of a clip goes 65,296 bytes before the block. Four dumps hold it, one of them
  of the build of 2026-12-28 (c3fpsoldnight2). [Topic](../topics/chapter3-play.md)
- **Wrong first ideas:** a map zone unloaded too early (only its first 48 bytes were foreign), a double release, the add-ons (c3crash2 fell without them), our structure pool.
- **Guard:** `animblock.rs`; 40 jumps without a crash twice (c3crash3, c3crash4), 12 and 26 without it.

## 2026-12-29 C3LIGHT: the frame rate measured against the play build before it

- **Far lists of plants in the ray-tracing scene cost 4.4 to 5 ms:** objects, dummies and trees alone now, 45.0 to 40.5 ms downtown (c3fpsturn3), 41.85 to 36.93 over the day's flight.
- **A rule by descriptors** was taken out again: it did not follow the time. [Topic](../topics/lamp-shadows.md)

## 2026-12-29 C3LIGHT: the lamps' shadows by rays, hair in them

- **`rt_local_shadows` High is our default:** at the title's Low the shadows are drawn maps without hair (c3light46). By rays three people's hair is in them, five places
  are calmer (0.4 to 3.2 % of the tiles for 1.4 to 5.2), the card takes 2.6 ms more (c3light47 to 49). [Topic](../topics/lamp-shadows.md)
- **No fault:** the road in a passing car's headlights looks coarse and is: contrast 34 to 36 % for 28 to 30 % in the same place seen 5.5 times nearer and averaged over each
  pixel; the title's own upscaler shows 20 %. NVIDIA's models D, E and F alike (c3light48). A first figure of 12 % came of a too wide mean.
- **No fault:** the shadow of a railing in the moving picture; the one blink measured was a bird landing in it (c3light46).
- **Not written:** far textures asked for earlier: no more detail (c3light46). [Topic](../topics/smoove-ports.md)

## 2026-12-29 C3LIGHT: the grain over the picture, and what boiled

- **One net over everything:** the title dithers its picture twice with the same noise. Moving 1.37 to 0.72 of 255, standing 0.54 to 0.27 with one (c3light15). [Topic](../topics/grain.md)
- **Lit walls at night:** `ultra`, our default from C3NIGHT, was the speckle: `medium` again; its light's memory is gradual, openings 2.40 to 0.42 % (c3light16). The title's last step
  draws one probe of four by dice for each pixel: the mean of the four now, 1.38 to 0.78, the wall's own 0.77 (c3light26, 27). [Topic](../topics/bounced-light.md)
- **Far nets:** cut by lot for each pixel, and DLSS keeps the dots. By waves now, in 422 programs: 10.3 to 3.3, the true picture has 2.8. Leaves: the lot rules only the
  middle eighth of their fade, 1.57 to 1.27 (c3light30 to 37). [Topic](../topics/grain.md)
- **Water:** Ray Reconstruction was told of a third of it, all now (c3light17); its lamps are held down by the title's own rule, which the bare rays went round: steps
  over 60 of 255 from picture to picture 260, 306 to 98, 117, the title's own 90, 98 (c3light40 to 45). [Topic](../topics/ray-reconstruction.md)
- **Kept for a small gain:** four rays to a lamp's shadow, the jitter's order by fours (slow boiling at night 0.25 to 0.20), the plants' sway (a bush -16 %).
- **Tried without gain, taken out:** a mask for leaves, reflections' motion, colour cleaning, guards for wet roads, cars kept farther, hair's rows and gap, one-row tables, NVIDIA's
  other models, the relief's lot taken out of the dust pass, the dither behind DLSS 5. The hunt over 24 views finds nothing with the camera still (c3light19, 23).

## 2026-12-29 C3PT: path tracing, second level: long rays with colour, sun and lamps

- `path_tracing=full`: two rays for each 2 x 2 pixels to 10 km in the title's light's place, one strike a block kept over the frames and shared with
  neighbours (ReSTIR GI), a radiance cache by cells of the world. [Topic](../topics/path-tracing.md)
- **Where a material's colour lies differs by class**, so one fixed place would have read wrong ones: the table was read out of all 277 classes' hit
  programs. 165 are known; grounds of layers, people, weapons and vehicles are not, and have a grey.
- The lamps are the title's own grid for its hits, eight a cell, in place of Tequila's uncapped list.
- **In the game** (c3light25, 29): at first most strikes had no colour and no lamp. The material table lacked 64 classes and all with layers, and the title keeps a second
  list, the lamps about the camera, which had not been read. With both: colour 28 to 60 % by day and 86 % by night, lamps 0.4 to 25 % of the strikes; flicker against
  the title's own light 0.994 by day, 0.945 at night (1.064 before), its light 1.004 and 0.989 of the title's.

## 2026-12-29 C3PT: path tracing for the bounced light, first level, from Tequila

- Its contact rays (by thefrizzynero and recompdev, after larp-more-better) as an option of ours, `path_tracing`, off: two rays a pixel ahead of the bounced
  light's temporal resolve, with the title's irradiance cache and the sun at what they strike. [Topic](../topics/path-tracing.md)
- Tequila's hooks belong to another engine. Ours stands on the resolves' own tables, which hold all it reads at the same places in all six, and on the
  near structure a tracing program bound last.
- Missing: the two resolves of half the pixels; what a ray strikes has no colour of its own.
- In the game (c3light25, 29): flicker 0.970 to 1.020 of off, light 1.001, 0.24 ms of the card.

## 2026-12-29 C3LIGHT: leaves whose motion leaves the wind out

- 49 of the title's mesh programs, 21 of them for plants without bones, give this frame's swayed place as the last frame's too: a leaf in the wind has no motion
  for the upscaler. The time and the wind before are in the buffers they read, and the title's other plants use them.
- The translator runs that stretch twice (`emit/by_hash/sway.rs`, `LARP_LEAF_SWAY`, trial `leafsway`). [Topic](../topics/grain.md)
- An earlier reading of ours, that these programs work the last wind out by themselves, was wrong. A bush in the wind flickers a sixth less, palms the same (c3light22).

## 2026-12-29 C3LIGHT: window panes that blazed green once Ray Reconstruction was switched off

- Seen live: `dlss rr`, then `dlss` or `off`: panes green, balconies without a reflection or red and green, for good; not after a start without it (c3light18, 19).
- **The title's own shortcut, which a console never walks back:** for whole textures its two lists of tiles a layer become one buffer, and back at half it makes both
  again in that one. Its pool said so: 648 objects under `off` where the start had whole textures, 651 where it had half ones, the three lists.
- The layer gives the second lists back ahead of the reset (`rrtitle.rs` `lists`, `LARP_RR_LISTS`). [Topic](../topics/ray-reconstruction.md)
- **The dots of fading objects** turn by fours, the jitter's places too: each pixel saw such an object in one quarter of its width only. The jitter's order
  now fits both ([lamp-shadows.md](../topics/lamp-shadows.md)). By arithmetic; no such dots are to be seen with either order (c3light22).
- **Tried without gain, not kept:** the title's history kept for the water alone (steps over 25: 39.6 and 29.6 against 32.4 and 41.9 with the bare rays); whole
  motion vectors for the leaves near the camera, which the title shortens (0.000 % of the picture has any).

## 2026-12-29 C3LIVE: the live line in dev builds alone

- The user: "make sure this toolset only appears under addons in dev builds and not for release". Until then the monitors were a dev build's,
  but the add-on, its port, the pad and picture hooks and the trainer's commands were in every build since 14feebf5 (no play build or release had been made).
- Now all of it hangs on `larp`'s feature `dev`; `Build.ps1` and `Package.ps1` look for `LARP_LIVE` in the finished exe. [Topic](../topics/live.md)
- Of 156 strings of the line's own files the release exe holds the 27 everyday ones a play build from before the line holds too; the last
  release with it held 120. The dev exe plays as before and has the add-on in F10 (c3live14, c3live15).
- `larp-live` asks the layer for the tools, so a bare `cargo build --release` would have put them into larp.exe too: `default-members` is `larp` alone.

## 2026-12-28 C3LIGHT: the user's eight light and shadow faults, and why the console has none

- The console's picture is clean; what broke it here was mostly ours. **Textures read a level finer** than the picture's lines ask for: rings on roads, sparks in
  the headlights' light ([lmb-ports.md](../topics/lmb-ports.md)). **Raw reflections** in place of the water's own smoothing: lamps flickered on water
  ([ray-reconstruction.md](../topics/ray-reconstruction.md)). **A far jump taken for unknown code:** 65 ms of the processor for the traced sun, which so looked out of reach.
- The sun's near shadows by rays by default: bumps along an edge 0.63 to 0.27 pixels, 0 to 3 ms; small things keep their shadow farther out; the player's
  headlights take the sharp maps ([lamp-shadows.md](../topics/lamp-shadows.md)). F10 has presets ([presets.md](../topics/presets.md)), an add-on keeps the radio station.
- Two options did nothing without a frame reset that the title does not ask for; the layer asks now.
- **The flash beside a lit window at night** (first not reproduced): a thin edge pulsed with the upscaler's 32 steps, as the title forgets its light there. A longer
  memory: its worst 15 to 3 % in one weather, 15 to 14 in another (c3light12; [bounced-light.md](../topics/bounced-light.md)). LMB-Smoove's fixes: [smoove-ports.md](../topics/smoove-ports.md).
- **Tried without gain, not kept:** the lamps' masks for every pixel, sun maps of 4096, another filter for the drawn sun, the water's rays spread over their neighbours, the bounced
  light's scale and curve, finer depth maps for its probes. Runs c3light1 to c3light12, by turns inside each.

## 2026-12-28 C3GTAP: what the three "What you own" switches give and take

- Asked of the title itself, live, item by item (c3gtap1 to c3gtap5). GTA+: a tenth off 22,949 of 25,038 prices and three free
  rentals, gone when it is off, back when it is on. The garage's door did not open: the claim is not seen.
- **Our text was wrong:** a pack switched off does not stay in the save. The title takes it out, in the running game and at a start
  (Ultimate 296 items to 4, Vintage 3 to 0). On again, the title gave back all but the Vintage garage, its mark and one item: its
  taking award names them, its giving one leaves them out.
- `again.rs` has the title give them by the awards the save counts as given. The same reproduction then has 296 and 3 again, from a
  start with the packs off and after off and on in the running game (c3gtap4, c3gtap5). [Topic](../topics/ultimate.md)
- A row of F10 is only selected by a click: Enter flips it, F applies it. Two rounds were void before that was seen.

## 2026-12-28 C3LIVE: a dev build that finds, pins, films and proves faults by itself

- The user: "all kinds of monitoring (toggleable) in dev builds", "true automatic debugging/data collection toolset". `Build.ps1 -Dev`: 10 s after a
  change in `larp-gpu` (release 95), 126 s cold. Monitors, switches and films are behind the features `dev`/`monitors`: in no release. [Topic](../topics/live.md)
- Pinning one program after another took 10 s each, 1,302 in a view (c3live10); by groups 60 tries for 1,235 (c3live11). Leaving out the
  exposure's own store whitens the picture for 20 s, whatever is done: such programs are tried last.
- A program as HLSL and back: SPIRV-Cross loses the heap's views, the wave size, the tables between stages and their packing; 43 % of the first
  sample compiled again, 93 % with those put back (149 of 160). Loosely compiled a vertex program put back was 2.39 levels off, with `-Gis` 0.3.
- A teleport while our camera is far never ended: the world loaded round the camera. A monitor's lone catch past a gliding camera is mostly
  nothing: `patrol` looks twice, and single tiles count only where the camera stands still.

## 2026-12-28 C3LIVE: the card lost at the first picture without Streamline
- c3live9 (`LARP_STREAMLINE_DIR=none`, the first run without Streamline since C3PICTURE of 2026-12-07) lost the device 23 s in: 0x887A002B
  (access denied), "landing at the removal, submission 4: the layer's own, as the present's copy", `present_queue=true`.
- The swap chain was made on the present queue whoever made it, and the graphics queue writes its buffers. Streamline's allows that,
  the system's takes writes from the queue it was made on alone. In every build since C3PICTURE, for whoever has no Streamline.
- Now only Streamline's goes by the present queue (`Presenter::paced`); the system's is made on and presented from the graphics queue.
  Card test `xess::tests::a_plain_swap_chain_takes_writes_from_its_own_queue_alone` (ignored: it removes its device): the same 0x887A002B.

## 2026-12-28 C3LIVE: the game played and watched in real time from outside

- The user: scripted runs are too slow, screenshots are no vision. The add-on "Live line" and `probes\live.py`: a loop outside gets every present's picture
  with what was measured in it, steers by it, and has the trainer do the rest. [Topic](../topics/live.md)
- c3live1: every present seen at 35 a second, none missed; a picture 26 ms old in hand; stick to changed picture 95 to 157 ms; anywhere on the map in 0.3 to 2 s,
  loaded after 4 to 8; a car in 0.4 s; the feed 0.3 to 0.9 ms of 42.
- c3live2: `g.when` stopped the world at the first picture with flicker over 12. **No key had ever reached the game:** the line's greeting was named `key`, as the
  request is, and every request `key` was answered as a greeting. It is `hello` now, with a test; F10, F3 and W work (c3live4).
- **A build's first start took 160 s, its next 64 to 78:** the list of pipelines known to be on disk is one build's, and two lines that take turns wrote over each
  other's. The six newest are kept (`ready.rs`).
- **For every session's runs** (the user: "other sessions can use the tool in their session runs"): each run by its tag, `Run.ps1 -Live`, `Run-Bench.ps1 -Live`,
  the `live` MCP server. c3live8: a benchmark joined, 340 presents seen, none missed, not held. In play is after the opening scene (c3live5 to 7).

## 2026-12-28 C3DLAA: DLAA by its name; the tensor cores measured

- DLAA was there since C3DISPLAY as the render size "native", which nobody could find by its name. The menu says `native (DLAA)` now, F3 "DLAA", and
  `settings.ini` takes `dlaa`. Outputs above 4096 pixels a side are told that theirs is upscaled.
- **The network runs on the tensor cores** (Nsight Systems' samples beside a card test, with the user's OK): 42.7 % busy at DLAA, 47.3 % with Ray
  Reconstruction, 0.00 % in the steps without a network. By itself DLAA costs 2.2 ms with model M, 5.0 ms with Ray Reconstruction (Quality 1.2, 2.4).
- **Ray Reconstruction at DLAA, never made in the game before, works** (c3dlaa2): 10 ms more card than Quality, 1 to 2 ms more frame. c3dlaa1 was
  wasted: the benchmark's settings ask for 4296x1800, which is no DLAA. [Topic](../topics/dlaa.md)
- `Run.ps1` waited for nobody, and would have for its two hours: it took Parsec's own start line ("IPC AS Client Connected.") for a guest. Only a guest's line counts now, and
  a start of Parsec ends the session before it. A session from this PC to another one never counted.

## 2026-12-28 C3NIGHT: walls that flashed at night, openings that crawled, Esc in the radio, Spotify's level

- From a play at an apartment building at midnight. **Walls:** one ray in a thousand hit one lamp's texel of a room behind a window and lit a whole wall for a
  frame. `room_cone.rs`: the room is read as wide as the ray is; spread below and above 2.45, 5.97 to 0.72, 0.68 (c3night14, 16).
- **Openings:** the console's level gathers light 32 pixels apart. The title's `ultra` is our default now: noise there halved, what is left is its film
  grain (c3night17); 0.4 to 0.75 ms of card. Reflections keep their size with it. [Topic](../topics/bounced-light.md)
- **Windows' glow:** a cube read with gradients lost its least level. **Reflections:** raw ones on mirrors no longer weighed against
  their neighbours, 80-83 to 91-93 % of their light kept (c3night24, 22). [Topic](../topics/ray-reconstruction.md)
- **Refuted on the way:** a wrong marker at the probes' corners; raw reflections as the openings' grain; a filter of ours. Two launches wasted: an
  old exe after a failed build (c3night15), a cold cache (c3night18).
- Esc closes the vehicle and radio menu (`TOGGLE all off (its closing key)`, c3night21, 22; the menu itself never came up in a scripted run).

## 2026-12-27 C3SPOTIFY: the crash as the phone's app closes; the logo on the wheel
- The user's play crashed 5 min in (c4crash1): "the app closes: the phone shows something else", then a read of 0 at `0x4d9f055` under the drawing
  of the phone's screens, then 0.49 s after the closing our own WARN that the picture was gone.
- Read in the code: a closing app drew the picture it had for 0.5 s more; one on its way replaced it, and it was let go after 0.3 s. A list of
  drawings holds the texture itself. Now the newest picture is drawn, and a replaced one stays 4 frames too. [Topic](../topics/spotify.md)
- **Not seen gone in a run:** a scripted one (c4crash2) stayed at the start screen and showed nothing; the user tries it. The counters to look at:
  `without its picture` 0, `pictures as it closed` above 0.
- The station's picture on the wheel is the logo, never the cover (the user: hard to find otherwise).

## 2026-12-27 The play build's profile counted the start 2^20 times and more
- The flight of a new profile (c4pgo1, 26 min, most of it making pipelines for the first time) gave one that LLVM would not merge: counts of
  2^64 - 1. `__llvm_profile_write_file` adds the file to the counters before it writes (`%m` in the name), and we call it every 20 s: each call
  doubled what was there, 80 times over in that run, some 23 times in the flights before. Shown in a program of 25 lines: 100 calls counted 51,200.
- So the profiles of c3lmb36, c3v9, c3open and c3spotpgo had the start as their hot code. The counters now go back to 0 after each write;
  `-Merge` refuses impossible counts. New profile c4pgo2: [lmb-ports.md](../topics/lmb-ports.md) "Built from a profile".

## 2026-12-27 The user's folders out of the tree; the documents checked against C3MENU3

- A line of work's mark is `C3...` alone, and no file names a full path: documents name what is in the main checkout, `<deps>` the tools; scripts
  and tests ask git and look for the game beside it (`probes\paths.ps1`, `roots.py`, `larp-testkit`), and `cargo xtask policy` refuses a new one.
- Every document and the comments that cite one read against the code after C3MENU3: 79 places named a page, a file or a section that is gone
  (F10 > Keys is Controls, the Benchmark page is under Addons, `modmenu.rs`, sections of dropit-ports.md). 36 were confirmed by a second
  reader; the other 43 by looking each target up.
- The benchmark's end page says "Empty world", as its page does. `pausemenu/edit.rs`'s test on the title's own files is `#[ignore]` without `LARP_UI_FILES`:
  it passed before without looking.

## 2026-12-27 C3MENU3: Spotify's own station; what the player owns and Spotify's set-up under Addons
- The user: not "Radio LARP" on WKTT's place but "Spotify", one more on the wheel; the launcher's questions into F10. The title's own
  constructor makes the station from a record without tracks (c3menu4). [Topic](../topics/spotify.md) "The station"
- Its tile was empty and without a name (c3menu4, 5): the wheel takes words only with a loaded file of texts behind them, and draws a picture only
  with a texture of its key that has a size. Both now go as another station's. A first fix (0c84d05) read the code wrong: `0 names`, no picture. Seen right in c3menu7.
- Ultimate Edition, Vintage Vice City Pack and GTA+ go on and off in the running game: 42 to 86 ms each (c3menu4), once the title is told
  that its products changed. [ultimate.md](../topics/ultimate.md)
- Spotify's key and Client ID are pasted on its page and tried at once; a key that is not taken falls back to the one before.

## 2026-12-27 C3MENU3: one interface: the F10 menu, the F3 stats, the Z-ROX and the first-person menu
- The user: the "console look" of F10 was awful, Apply hard to reach, Start game left the title screen on. Now one look for all, for pad, keys
  and mouse, every size; Enter game goes on into the game; two entries of ours in the title's pause menu. [design.md](../topics/design.md)
- The add-ons moved to `Addons/<name>/` with one list, one switch each and shared hooks. [addons.md](../topics/addons.md)
- F3: off, minimal, standard, full. No cost to be seen: 33.1-34.4 fps off, 32.7-34.2 full, by turns in one run (c3menu3).
- c3menu1 showed the menu up to a second late and a benchmark begun behind the pause menu: the first drawing is made ahead, and what needs the
  game leaves the pause menu first.
- A review of the branch found six faults, mended before the merge: "Back to the game" with changes waiting left the pause menu open.

## 2026-12-27 C3LOOSE: what C3FIDELITY left open: decorations, the window while it loads, the probe's landing
- The user: "Fix the open stuff". Color exports go to a program's declared targets in order: 221 programs wrote a layer to the wrong
  target or to none (c3loose6: target 4 never, 6 passes of 6; c3loose5, 7: in 6 of 6). [Topic](../topics/fidelity-ports.md) "Color exports"
- The window answers while the title makes its thread wait: 0 of 1,113 asks unanswered in six runs. fidlast2's WARN was the title's own load,
  with a lock held; the watch says so now, by the holder's stack. [workflow.md](../topics/workflow.md) "The window watch"
- The probe views' player is sent on with the title's own warp, again until he stays: the second landing held in five runs of five,
  without the warp the fourteenth (c3loose3). What draws him back is not known. [trainer.md](../topics/trainer.md) "Probe views"
- A sampler heap's slots past the title's have their linear sampler (they were made null, a point sampler, right after).
- A wrong turn: the pass recorder copied level 0 whatever the target's view names, so c3loose2 to 4 seemed to show passes that
  change nothing. It copies the view's level and slice now (`target 0 level 3`).

## 2026-12-27 C3HDR5: the three frame generators under HDR, with DLSS 5
- The user: make sure everything works with all three. It does (c3hdr5f, g, i): one generated to each frame, none failed, the light
  of the generated frames alone within 1 % of the title's own (FSR's in its last turn; before it both varied by up to 4 %).
- Two faults mended: a swap chain made after a present that could make none did not get HDR10's colour space (found in the code, not
  seen in a run); Streamline's "Invalid backbuffer resource extent" as XeSS was first chosen (c3hdr5f: 1, c3hdr5i: 0).
- FSR could not be chosen in our own runs or play: no script named AMD's runtime. `Run.ps1` and `Play.ps1` do now.
- New: `LARP_ONLY_GENERATED=1`, and 0 (none) among `LARP_FRAME_GENERATOR_TURNS`.
- FSR doubles the turning minimap's icons, in SDR alike (c3hdr5h): not HDR's, not looked into. Open: a display in HDR.
  [Topic](../topics/hdr.md)

## 2026-12-27 C3HDR5: DLSS 5 under HDR, by a gain map
- The user: make HDR and DLSS 5 work together as libultrahdr does it: SDR and a gain map, the model on the SDR, the original's gain
  map back on. Done per pixel in our own two passes; the library is processor code around JPEG and is not used.
- The conversion of before (PQ, tested on the card only) never fitted: at this pass the title gives linear light in small floats.
- First try wrong too, though its card tests passed: 1 taken as 100 nits and BT.709. c3hdr5b's recording: 1 is one of the title's nits,
  AP1; the model had been shown a level of 0.83 to 0.95. Corrected: 0.307 against SDR's 0.326 at one view (c3hdr5d, c3hdr5e), moved by
  1.25 % in both, darkened alike. `LARP_HDR_FORCE=1` makes the title render HDR on a display that is not in it.
- c3hdr5a never left the menu: a fresh checkout's first run looks up every pipeline again. Open: a display in HDR.
  [Topic](../topics/hdr.md)

## 2026-12-27 C3FIDELITY: Fidelity's own fixes, each looked for here first
- The user: "yes, go ahead with Fidelity's own fixes in this branch", after a video of Hustler (its renderer is C4NATIVE's line). Six
  faults, each looked for in a run of ours with a number of its own; what did not show got no fix.
- Taken: near things that blink out with a still camera (fidstill1: missing in 29 to 31 of 44 pictures, now 0 of 47); the setting
  "Black bars in cutscenes" (fidbars1: 79 to 80 black rows, 0 with it off); AMD's RCAS for NIS under DLSS (fidnight1: a line in beads).
- Not visible, on `claude/c3fidelity-not-shown` only: road specks, decal squares, lamps past the sixteenth in a tile (fidlamps2:
  60,897 such tiles, no box in any picture). The rule for the dark road squares was here already.
- The probe views' placement: the player was held in the air or far off in three runs; now he must have landed near the place, else he
  is teleported again. Something draws him back after a landing (fidlast1: 4 of 4); clearing his tasks did not stop it (fidlast2).
  [Topic](../topics/fidelity-ports.md)

## 2026-12-27 C4SHARE: each vertex of a mesh group worked out once, by an index buffer the card writes: slower, taken out
- The card test promised -1.3 to -2.5 ms a frame. In the game the mesh draws gained 0.23 ms and writing the indices cost 0.66: the card's work
  +0.47 +- 0.09 ms, the frame +0.52 (c4share1). The programs drew the same triangles (6,395 of 6,685 can have it).
- A more powerful processor changes nothing here: it is the card's time. [core3-card.md](../topics/core3-card.md) "Each vertex of a group once"

## 2026-12-27 C4MEETS, C4WHOLE, C4STEPS: more passes for named programs: the card's work 0.4 ms less
- 13 compute programs are translated without a meeting before each write of the same constant, with halves kept halves, or with a loop's views
  read ahead of it: all stretches 18.65 to 18.25 ms (-0.397 +- 0.152, c4meets1). `LARP_MORE_PASSES=0` takes it back.
- The same passes over every program gained nothing. [core3-card.md](../topics/core3-card.md) "Programs with more passes of their own"

## 2026-12-27 C4RTJOIN: ray-tracing builds of one call after the other go to the card together
- Builds and position copies 0.817 to 0.536 ms of the card (-0.281 +- 0.020, the second c4steps1). On by default with `rtwaits`.
  [core3-card.md](../topics/core3-card.md) "Ray-tracing builds joined"

## 2026-12-27 C4MESH: the title's mesh programs are vertex programs: the card is busy 2 ms less a frame
- 8,594 of 8,681 programs, both forms run on the same input, none different. Card busy -2.20 +- 0.30 ms of 21.1 (c4vertex1); the frame, which
  the processor sets, -0.40 +- 0.52.
- It cost the recording threads +5.89 ms in its first run and nothing by the fourth: the driver compiles each pipeline a second time in the
  background. Asked to finish that at once it took 11 to 94 s and wanted more every time (c4finish1); with it off both forms cost twice as
  much (c4still1). The pipeline's object asked for ahead: no gain (c4early1). Both taken out.
- A review before it became the default found that a PC without resizable BAR would have lost every mesh draw. The tables lie in the PC's
  memory there. [core3-card.md](../topics/core3-card.md) "Mesh programs as vertex programs"

## 2026-12-27 C4BIGPAGES: the streamed geometry on 2 MiB pages of the card: no gain, taken out
- A card test had reads all over 16 MB 2.4 times as fast where a reserved buffer's pieces lie on 2 MiB in the heap too. In the game 2.0 GB of
  chunks moved on it and 64 KiB past it by turns: card +0.16 +- 0.46 ms, frame +0.28 +- 0.66 (c4big1).
- Reads over 1 GB cost the same either way in the test already (1.06 times): the test at the game's own reach was the one to believe.
  [core3-card.md](../topics/core3-card.md) "Pieces on 2 MiB"

## 2026-12-27 C4ASYNC: the title's async compute on a queue of its own: they overlap, and nothing is won
- Built whole (own queue, waits by name or by the title's fences, transitions a compute list cannot make handed to the graphics queue). Both
  queues at work at once 1.38 ms a frame, the card busy just as long: +0.03 +- 0.29 ms (c4async1). The submission costs 2.26 ms more.
- It needs the title's own five recording threads; with our eight its async compute is off. Off by default.
  [core3-card.md](../topics/core3-card.md) "The title's compute queue"

## 2026-12-27 C4SECOND: Darner's changes to the translated programs beside ours in one run: no gain
- Loops, the zero rule, tables' constants and lists as root buffers, fast math, exact mesh counts: +0.89 +- 0.92, +0.08 +- 0.65 and
  +0.22 +- 0.66 ms (c4second2, c4fast3, c4churn1). Its authors' gains were on an RTX 2080 Ti and an RTX 5070.
- A change of pipeline costs the card 0.12 us in the game, not the 0.1-1.6 us of the card test. [core3-card.md](../topics/core3-card.md)

## 2026-12-26 C4CARD: what the card waits for; heavy lists first; things to draw by pipeline: no gain
- The card works 20-22 ms a frame with its shader units held 14 % of the time (c4card1's counters). Not its clock (2.94 GHz), not the
  starting of draws (9-10 ns each, 25-35 a dispatch, card test): the programs' own reads that wait for each other (inferred).
- `heavy`, a thread raised only for a list that was long last time, took `side`'s place: -0.87 +- 0.43 ms (c4group1), -0.43 +- 0.75 (c4skip1).
- Things to draw grouped by pipeline (5,761 runs of one pipeline a frame, 976 possible): -0.04 +- 0.72 ms (c4group1). Taken out.
- The eight heaviest programs left out: 1.75 +- 0.43 ms less of the card's 20.6 (c4skip1).
- c4order1's busy copy queue was our own times being read back. [core3-card.md](../topics/core3-card.md)

## 2026-12-26 C4UNSEEN: draws of nothing left out on the processor: too few found, taken out
- 3,902 of 6,299 recorded draws of instance batches are empty. The card's planes, distances and levels tested before a batch's packet find
  494 a frame for 2.7 ms of thread time (c4unseen2, nothing left out in it), and four times called empty what was drawn.
- The rest is hidden behind something (main view) or lies in another shadow cascade: at most 5 ms of thread time there, not built.
- c4unseen1's 40 wrong ones with counts of billions: the title had used the arguments' memory again. A copy counts only with the packet's
  own words in it. [core3-cpu.md](../topics/core3-cpu.md) "Batches a view shows nothing of"

## 2026-12-26 C4STEPS: Darner's draws and dispatches in our build: right, and no gain
- Its 16 replaced draws and dispatches all go through four functions of the title's. Three stand in larp now (`roots`, `compute`), and a
  pipeline's bind in one flat block (`steps`): c4steps1 and c4steps2, 0.00 +- 0.56, +0.10 +- 0.68 and +0.10 +- 1.02 ms. All off.
- c4steps1 had shown -0.82 +- 0.56 for `roots`: our own timer of the title's calls, which it saves. `LARP_APITIME=0` leaves it out.
- What did gain of Darner's: its tables (`native`, -1.28 +- 0.68, c4tables2) and lists not cut at each group (-1.39 +- 0.73, c4prof4).
- Other programs beside the game (c4steps2, 228 s): 3.2 of 16 threads, the largest 0.93, our own
  run's script and Windows' counters 0.25. [core3-cpu.md](../topics/core3-cpu.md)

## 2026-12-26 C3CPU: 2 MiB pages for the title's heaps and program: no gain
- The title asks for them, the console gives them, and the user gave the account the right. Moved between two frames of a bench, all threads
  standing: -0.49 +- 1.12, -0.54 +- 0.85 and, with all three heaps, -0.25 +- 0.67 ms a frame (c3cpu17 to 19). Taken out.
- c3cpu16 died at the first move: the program has a section that may not be read. The loader's test had used another module, which has none.
- c3cpu17 looked like -1.4 ms until more was left out after each change: the way back to small pages is the dearer one.
- Its moves made the 19 silent periods of the sound and 116 of the 117 long frames. The last (c3cpu19, 0.3 s: the submitting thread preparing
  a submission) is not explained; none like it in c3cpu13 to c3cpu18. [core3-cpu.md](../topics/core3-cpu.md) "2 MiB pages"

## 2026-12-26 C3CPU: threads that waited for nothing; every pipeline of the title's files; smaller shaders
- `apart`: announcements into the fed heap stood for each other at a lock per 4 KiB. Now only where bytes meet: 23.3 to 10.7 ms a frame of the
  title's threads there (c3cpu14). `holds`: more table entries named in one place. With `long` off -2.66 +- 1.31 ms a frame (c3cpu15).
- `fetch`, larp's own loops for the title's objects and packets with prefetches: no gain, taken out (c3cpu13).
- 4,708 sets of programs no play had asked for, from the title's files; first launch 121,593 pipelines in 16 min 47 s instead of 102,843 in
  38 (c3cpu12): fewer instructions, the driver's disk flush put off, the menu at four pictures a second.
- Not reached: larp's own part halved (168 of 543 ms, flat), 20 ms a frame. [core3-cpu.md](../topics/core3-cpu.md)

## 2026-12-26 C3CPU: the whole picture of the processor time; `long` off; 20 ms is not there to be had
- c3cpu2 (Windows' trace beside our timers): 614 ms of processor time a frame of 47.5, 262 of it the title's, 157 ours. The tick's chain of
  jobs sets the frame. All figures, the simulation and why 20 ms is out of reach at this spot: [core3-cpu.md](../topics/core3-cpu.md).
- `long` off by default: -1.91 +- 0.89, -2.55 +- 0.84 and -1.96 +- 1.01 ms a frame, p99 5 to 9 ms lower, more even frames (c3cpu4, c3cpu6, c3cpu8).
- Built, flown and taken out again: moving a woken thread to processors with room (`spread`, `early`), waking a worker for 4 units (`wakes`).
- A fault of our own measuring: with states every 5 s, `side` and `wake` were switched one window late, so c3cpu3's -2.22 ms for the job
  workers' own priority was `side`'s. Found by `rec_off` standing with the wrong state in c3cpu5; fixed, shown right in c3cpu6 and c3cpu8.
- c3cpu3 ran the title's 13 job workers above normal, against decisions.md "Safety of the PC" on too wide a reading of it; not done again.

## 2026-12-25 C3CPU: a remote session under a running game loses the card
- c3cpu1 (the job timer's first run) was reset by Windows at 393 s, 30 s after Parsec connected and switched the display. So were c3bv6,
  c3raw1 and c3raw3: 4 of 4; none of the other 142 kept runs since 2026-12-22 lost the card. Why the card stands: not known.
- Now `Run.ps1` waits for the end of an open session before a run and ends a run at the display's change (exit 9); c3cpu1 would have ended
  18 s before the card stood. Checked against the logs, not yet in a run.
- c3cpu1 was also slow from its start: every other `Present` held for 300 to 540 ms, as in c3rr1, which had none of C3CPU's hooks. The cause
  is not known and its log could not tell: now it names the windows over ours and the screen's beat, and such a run ends after 20 s of it
  (exit 10). [workflow.md](../topics/workflow.md) "Pictures held at Present", "A remote session under a running game"

## 2026-12-25 C3CPU: where the processor time goes, from the exact counters only (the user's question; read, no run)
- c3v9b, medians, ms a frame of 44.5: process 505. Job workers 244, recording threads 93, companions 62, host 60 (the driver's compiler
  25 of it), submit 18, the title's other threads 15, render 10, relay, land and pipelines 4, update 1. The groups add up to 507.
- The update tick is the frame (44.5): 1.0 of its own work, 43.7 waiting, 31.5 at title+0x509898d and 6.3 at +0x5df645, both for jobs.
  The render thread stands 16.0 at title+0x23cf5b9 once its lists are recorded; the throttle is 0.1.
- The job workers' 244 by function: not known. The sampler sees little of them and almost nothing of the recording since 2026-12-11
  ([core3-sixty-line.md](../topics/core3-sixty-line.md) "The sampler is starved"). FUN_14221c1f0 runs every job through one indirect
  call, so each could be timed by its function there. Not built.

## 2026-12-25 C3SPOTIFY: the readme's step 2 and the launcher's question for the key
- The readmes of v2026.12.25 said, after W: Enter, then paste. The launcher waited for the key already: that Enter went back to
  the question, where the pasted key stood on the screen and was no answer. Reproduced in a real console with the exe of 20:33.
- The readmes say: paste straight away. The launcher goes on waiting after an Enter too many, and takes a key pasted at the
  question (`ask_key`, test `an_enter_too_many_still_waits_for_the_key`; the same console run). W itself was not pressed there.
- Pushed to GitHub as d1f13aa; the zip of v2026.12.25 keeps the old text and launcher. [spotify.md](../topics/spotify.md)

## 2026-12-25 C3RELEASE: the fifth release, v2026.12.25
- The user: commit everything, push both origins by the rules, publish a new release; and Spotify's setup documented in the README.
- Source f54e685 (main 500f514). Left out of the repository: local tool settings and a stray empty shader file in the root.
- c3release5: the zip from a new folder to the end of a benchmark flight, 193 s at the menu, no warning and no error. Spotify's question
  seen in a real console window for the first time, answered no. Not tried: setting Spotify up with it from start to end.
- A test build's `xtask policy` failed in a build folder that a deleted worktree had used: it carries its checkout's path, as larp's
  build script did. The hook's own (`target\debug`) is main's.
  [release.md](../topics/release.md)

## 2026-12-25 C3XE2X: the menu offers only off and 2x with XeSS
- The user: "Fix xess 3x framegen (still only works as 2x)". It cannot be: Intel's library makes one frame on cards not Intel's, its guide
  says so, 3.0.2 is the newest, and its licence forbids changing how it runs. The user chose: with XeSS the menu offers off and 2x.
- Before, 3x could be picked and ran as 2x; the status line's "Its most is 2x." lay past the panel's edge.
- Runs c3xe2x and c3xe2xb (the user's settings with `xess` and 3x): one generated to each of 378 presents in 10 s, missed 0; the row
  "2x (XeSS's most)", chosen from: 2x, default (off), off. FSR, which makes one too, goes by the same rule (not seen in a run).
  [Topic](../topics/xess-frame-generation.md)

## 2026-12-25 C3SPOTIFY: the play build of 18:38 checked; shuffle came on by itself
- c3spotplay (that exe, a save copy with the user's own settings, FG 3x): the app, the volume, the pause menu, search, the library work;
  "Not with these songs" for shuffle and for repeat, for the first time in the game. WARN 2, both Streamline's frame timer (as c3ch3run8).
- Its log: shuffle off, a song chosen, shuffle on without a request. Round 3 had it that Soloist turns shuffle off for each new list;
  tried list by list, Spotify remembers it for each. Ours only brought "on" back, so a list shuffled once was shuffled ever after.
- Now both ways, and watched for 3 s, for it can be told after the list plays. The live test: the album came on shuffled and was off
  0.25 s later. In the play build of 19:15, not run. [spotify.md](../topics/spotify.md)
- The one of 19:05 carried no replacement shader (26 MB for 39): its build script was a deleted worktree's. `build.rs` asks cargo now.

## 2026-12-25 C3SPOTIFY round 3: every function tried, 18 faults fixed
- The user: a round of debugging, try all of it, fix the bugs. Read first, then tried on the account and in the game (runs c3spotpause0 to c3spotback).
- Seen, then seen gone: the pause menu over the app had no buttons (c3spotpause0; c3spotkeys, c3spotpad2); Soloist turned shuffle and
  repeat off with each new list, and changes neither for the songs after one played alone, where the button lied (live test); each start
  was at volume 100, and "Connect your Spotify" showed at each (c3spotdies; c3spotback).
- From the code, with tests: Enter before the answer picked the older text's song; "STARTING" stayed 8 s on what plays already; buttons
  dead after a lost connection; AltGr counted as Back; names and covers never asked for again after a network fault; the app over a call.
- Not a fault of ours: no HUD, wheel or phone in c3spotpad and c3spotcaron. The test's `car` came within 0.3 s of the world's start and
  cut it short; at 0.6 s and later all is well, with Spotify on or off (c3spotcaroff, c3spotflash, c3spotcar).
- Not tried: the launcher's question in a window, a call over the app, a network that is gone. [spotify.md](../topics/spotify.md)

## 2026-12-25 C3RAW: raw reflections under Ray Reconstruction, after larp-more-better's (Beer's)
- The user: "add raw reflections", no half solution. Opaque, water and glass, guides, distances; the title's filters off by its own bytes.
- c3raw2: every pass refused (the constants come as buffer views only). c3raw5: stripes and coloured dots in the frames that were not raw:
  whole textures read as half ones by the title's flag; it is now told so in every frame (c3raw6).
- Too bright on rough floors, theirs too: the title fades reflections out over roughness by dropping rays, and their edit gives those
  pixels the whole reflection. Pinned by turning single programs back to the title's (c3raw10: floor 254; 167 with its masks; 78 with its filters).
- Dropping at random as the title does (c3raw12, 13): right in the mean, but the bathroom's tiles crawled (7.5) and the floor stayed at
  182. Now the fade dims (c3raw14): tiles 3.1 (DLSS 3.5), floor 98 (filtered 89). The play build has it (c3rawplay). Not seen: wet roads. [Topic](../topics/ray-reconstruction.md)

## 2026-12-25 C3SPOTIFY round 2: real music, and an app to choose it
- The user: does it really play, skip, choose? Then: a search for pad and keyboard, Discover Weekly and Liked Songs, Spotify's look.
- Soloist, asked on the account: artists play too, `spotify:collection` is refused, `spotify:user:<any name>:collection` is the
  Liked Songs of whoever is signed in. It can neither search nor list: that takes the Web API and a Client ID of the user's own.
- c3spot10-13: works by both; faults found and fixed: a press by two ways (pad and key) counted twice; the song page took 276 ms to
  paint (12 layers of shadow under the cover; now one, only where it shows); a wrong server's error told in WinHTTP's number.
- c3spot12's stand-in left its made-up sign-in in the user's data folder: the launcher would not have asked for a Client ID. Removed;
  a run with a stand-in no longer touches that file (after the play build was made; it matters to tests only).
- c3spotreal, with the user's Client ID: real search in 0.4-0.7 s, their 10 lists; Discover Weekly comes with the last songs heard only.
- `cargo test -p larp-hle` failed once in `the_occluders_depths_are_the_titles_to_the_bit` (case 343, code not touched here), as in
  C3CH3 round 3; not run again. [spotify.md](../topics/spotify.md)

## 2026-12-25 C3SPOTIFY: the user's Spotify on WKTT and in an app on the phone
- The user asked for what drkm9743's kyty-spotify-fm does, in our build. That repository has no licence: written anew, from the title's code.
- c3spot1-3: the station silenced, but every radio on it counted, other cars' and shops' too; now only the one the player listens to.
- c3spot5: the app drew 906 frames on a black screen (a texture put into the frame's list of screens does nothing). Now it draws as a
  script does. The test car's radio could not be heard: its engine was off.
- c3spot6: near-black came out grey: 8-bit sRGB values taken as light. Now 16 bits of linear light on an sRGB screen.
- c3spot8, all of it with a stand-in for Spotify's player: tuned in: play; 1,873 blocks silenced and 26 songs asked in 10 s; left: pause;
  icon, app, queue, volume, play. Its one WARN is a long frame at the world's start (two pipelines made), as in runs without it.
- The real player takes the user's key and waits to be picked; a pick and real music are not tried: they need the user's Spotify app.
- The play build (the user): f65e277 with C3CH3 and this, from the worktree. New Windows features changed eight crates' ids, so a new
  profile (c3spotpgo), known to all twelve; c3spotplay ran the file itself. [spotify.md](../topics/spotify.md)

## 2026-12-25 C3RR: DLSS Ray Reconstruction, from larp-more-better and DropIt
- Compared from their sources: larp-more-better's is the fullest and the base, the hold is DropIt's; bandaid's is older,
  LarpCeption publishes none, vodka asks for a login. Left out then: larp-more-better's raw reflections (C3RAW has them).
- Their camera, read from the reflections' resolve, is wrong twice: its position with every sign turned (c3rr2), and the frame before's
  (c3rr3: the record of the dispatch before, to the digit; the shader finds the last frame's pixel by it). Ours is the title's record.
- c3rr1 (3.6 fps from the menu on, under DLSS too; the next run with the same exe was normal: cause not found), c3rr2 to c3rr4 clean of it.
- +0.9 ms of card, softer in motion than DLSS: a choice in F10, not the default. The tests' camera counter (0 alike) found the fault.
  [ray-reconstruction.md](../topics/ray-reconstruction.md)

## 2026-12-25 C3CH3 round 3: seven runs; a second crash behind the first, found and fixed
- c3ch3run2: the ring of 8 blocks has no silent period (4 would have had 6). c3ch3run3, object distance 4 to fill the pool: 23,699 in
  use, then a crash of another kind: the title's list of all it draws (47,500, no end) written over its own end pointer. Now 64,000 and an end.
- c3ch3run4-6 did not get there (47,385, 47,494, 46,572). 3x traffic changed nothing (the benchmark sets 1x at its start), nor did
  height: the list follows what is loaded, not what is seen. c3ch3run7 at distance 8 did: 47,632, no crash.
- c3ch3run8, the user's own settings: the pool at 21,930, over the title's 20,000; the list at 44,171; pictures clean.
- `cargo test occlusion` crashes at times (`occlusion.rs`'s oracle: `[f32; 4]` handed to title code that loads them aligned) and Windows' crash
  window then holds the lock: ten minutes here. Not fixed, left out of the filter.
  [chapter3-play.md](../topics/chapter3-play.md)

## 2026-12-25 C3CH3 round 2: the crackle's place found, the sound's ring doubled
- c3ch3run1 (one run, asked for by the user): no crash, 17,541 of 40,000 instances at most; the pool's fix in place, not needed there.
- Its sound counter read 0 of 0: it sat on an output path the title does not use here. `mixes_long=0` was not met (40; top 19.2 ms).
- `xma_drained` says nothing (the title takes all there is at every read): removed.
- The title keeps 4 blocks (21 ms) before the device; a mix of 10 ms can empty it, and the period is silent. Now 8. Tests only.
  [chapter3-play.md](../topics/chapter3-play.md) "The sound"

## 2026-12-24 C3CH3: the user's play of chapter 3: a crash, crackling sound, a stop of 18.5 s
- Crash: the title's pool of 20,000 entries of instance data empty, its taker writes through null (title+0x4f3fc13); 23,798
  entities alive. Now 40,000 in room the region had unused, and the default entry instead of null.
- Sound: Opus packets of 5 to 20 ms in 63 windows of 5 s. The audio thread mixes itself, the XMA decoder goes first, the cut `opus`
  is off; new counters at the output (`c3ch3 sound`: `out_short`).
- The stop was the whole PC's (Windows' CPU starvation log), as in c3nort72play and eleven times before this repository. Now said (`stall.rs`).
- Tests only: the user asked for no launch. None of the three is confirmed in a run.
  [chapter3-play.md](../topics/chapter3-play.md)

## 2026-12-24 C3RELEASE: the fourth release, v2026.12.24
- The user: "push to origins with the rules", "and make a new release on github". origin at main's head; source 33394b7 (main 97b6c62).
- The whole outgoing diff read before it went out (two credits added to the zip's readme), the README and
  the notes checked against code and runs: the cache's size was out of date (17 GB, not 13), as were the video memory and the job workers' level.
- c3release4: the zip from a new folder to the end of a benchmark flight, no error; the world's first frame took 1.8 s.
- c3open4's second long frame was 806 ms: `ms` in that warning is the frame's own length, not a sum (it was written as 274).
- The public branch's eight commits were made again the same day (same trees, messages, dates; tags moved): the docs name the new ids
  ([release.md](../topics/release.md) "Publishing on GitHub").

## 2026-12-24 C3OPEN: one pipeline of each set of programs no run has drawn with, made ahead
- c3xell3, a death: three first draws held frames of 0.5 to 1.5 s, two of them with a blob. Missing was the driver's own code for the set.
- Shown on the card across two processes: 50 sets given before 8.9 ms on average, 50 others 945 ms. The driver keeps it by exe folder.
- c3open5 (a new folder, no pass): 320 of 691 first draws of sets not loaded over 100 ms, the longest 3.4 s. After the pass of c3open7
  (8,284 of 9,406 sets), the same start, c3open8: 0 of 168, the longest 44 ms; of sets loaded 2 of 747 (195 ms at most).
- Cost, two at a time: 24.4 -> 25.3 ms a frame while it runs, about an hour once a folder (c3open6). Twelve in play: c3open7, one frame of 8.6 s.
- The play build had its 9,406 made at the menu in 5 minutes (c3openwarm); c3openplay after it, a death in it: no first draw over 50 ms.
- c3open4, Jason's death on the play's cache: no first draw over 50 ms; two frames of 0.5 and 0.8 s at the respawn, the title's own jobs.
- [pipelines.md](../topics/pipelines.md) "One of each other set, ahead". Not covered: a new quad mask variant.

## 2026-12-24 C3OPEN: ERROR of the regions after a change of size: the title's persistent tables
- `play` 128, c3dlss3 256, c3reg4 1,024 of "an ask answered by a window ...", all from the heap pass; c3reg4 names three slots.
- They lie in the title's 124 persistent tables, which keep views of buffers it has released; the pass took them for views picked by index.
- The pass leaves the tables out (a draw that binds one readies it itself); every 5 s a census says how many such views stand there.
- c3open11, three changes of the picture's size: 8 released, 4 over a buffer the GPU owns, 11.9 million entries left out, ERROR 0,
  the pictures those of c3bvmain1. Replaces C3REGIONS round 3 (never merged). [card-memory.md](../topics/card-memory.md)

## 2026-12-24 C3OPEN: a console of larp's own in front held every present and caught the mouse
- C3FRONT2 left open why a change of focus holds presents for ~310 ms. Not any window: one that Windows counts as larp's own, a classic
  console larp is the first program of (a double click on larp.exe, or Run.ps1; from GTA6_Larp.bat it is cmd's).
- c3open2: 27 long frames in 3 rounds of 4 s, the mouse held in the console in 232 of 232 samples; other windows in front: none.
- Now the game runs in a process of its own beside such a console, and "is the game's window in front" has one answer (`game_window`).
- c3open3, the same script: 0 and 0 of 226. By switching, `LARP_CONSOLE_APART=0` in the same program (c3open10): 48 long frames of
  302 to 611 ms, all there, and still the mouse free (0 of 233). [workflow.md](../topics/workflow.md) "The console's window apart"
- Not built: a timer of Present and `LARP_PRESENT_TEARING`, written before the trigger was known.

## 2026-12-24 C3OPEN: Freeze time gives way to the story
- `play` (2026-12-23): the hold put the clock back 119 times in 12 minutes, scenes made for the evening stood in the noon sun; it also held
  the title's 12:00 for the saved 13:48.
- A move of 3 minutes or more in one look is the game's: the hold stands aside and is back after 20 quiet looks (10-13 s).
- c3open7 (test steps): 18:00 in a mission and 16:00 stayed, back after 40 and 12 s, put back 0. c3open9: 13:48 held from the restore on.
- Not seen yet: a real scene. Any other far set of the game's now shows for 10-13 s. [trainer.md](../topics/trainer.md)

## 2026-12-24 C3OPEN: XeSS's swap chain made behind the loading picture
- c3xell2, c3xell3, c3playcheck2, c3front4: made 2 to 3.5 s into the shown world, a long frame of 674 to 773 ms at each start.
- Making it was tied to the steady gate, which only the generating needs. Now the title's FidelityFX context names what it takes.
- c3open3: made 43 s before the world, no long frame at its start, generation on once steady, missed 0, refused 0.

## 2026-12-24 C3OPEN: "2 dropped indirect draws" were the play's own switch
- The start file leaves two programs out (depth of field off); every such call was counted and warned of as dropped.
- c3open1-2 with the switch by turns: 2 a frame with it, 0 without; both programs named. Now "left out as asked", one INFO each, no WARN;
  dropped 0 (c3open3). A pipeline missing for any other reason is a drop with its warning as before. [pipelines.md](../topics/pipelines.md)

## 2026-12-24 C3XELL: XeLL's refused sleeps after a death
- The user: "Fix them" (`play`, 2026-12-23: 34 "Sleep() called for frame: N but expected frame: M", 3 presents without a generated frame).
- Our frame counter also numbers presents no game tick made and jumps 6 ahead after one out of order; XeLL and XeSS-FG want the next number.
- First guess, wrong: the pause menu (c3xell1, six openings: none). The controls' "STATE menu" only says the player has lost the pad.
- Reproduced at will: Jason killed by a scripted explosion (`VICTORY_PROBE_DO`, new). c3xell2, before the fix: 64 refused sleeps in 2.3 s of
  black screen as he comes back, 2 presents missed. c3xell3, the same script with the fix: 0 and 0, 148 presents of no tick.
- The fix: the ticks' frames have numbers of their own for both libraries ([xess-frame-generation.md](../topics/xess-frame-generation.md) "Numbers").
- The card test found a second gap, a tick that builds no frame; the frame after it now starts anew. It fails on the counter's numbers.
- Not reproduced: the short bursts of `play` at 02:54:47 and of c3front3 (0.1 s each, no death seen); the same messages, the same numbers.

## 2026-12-23 C3FRONT2: the start-up helper asks for the game's window, not the terminal's
- The user: "Fix the freezes" (c3playcheck, below). `to_front` took the process's first visible window. Of a program started from
  Windows Terminal that may be the terminal's `PseudoConsoleWindow`: asked, it hands the front to the terminal, ~0.11 s of calls a try.
- In the kept logs that name the windows: never in front 2 of 272 (c3lamp1, c3playcheck), both with the console's first. Found in
  front at try 1 it ended the tries with the game behind (c3lmb33: `front_pct` 0 in 14 of 18 segments).
- Reproduced at will (the terminal raised over the game's window once as it shows): c3front3, the build before: the game in front
  0 of 69 s, 21 long frames in 37 s, 23 fps. The fix, same setup, c3front4: there at try 1, before the script had to raise anything, 88 of 90 s in front, one long frame while loading, 31 fps.
- `title_window` had the same trap closed on 2026-12-09 (a524bd9); the helper now asks it. Test: fails on the old lookup.
- Not shown: why a change of focus holds a present for ~310 ms with XeSS on (c3lamp1, without it, had 5 long frames in all): C3OPEN,
  a console of larp's own in front.

## 2026-12-23 The play build after C3LAMP and C3D5: freezes of our own window helper
- c3playcheck (780c4f6, the user's settings, DLSS 5 on, lamps at Ultra): 37 long frames, ~310 ms each, every 1.17 s, all title threads idle.
- Not the pictures taken (no fixed distance in time), not pipelines (none made). They stop when `larp_hle::bench::to_front` gives up.
- Pinned by the switch: the same run with `-NoFront` (c3playcheck2) has 2, both while loading. Older than this merge; fixed by C3FRONT2.
- The start file and the scripts now take the replacements from `target\shader-replace`, as the play build compiled them.

## 2026-12-23 C3D5: DLSS 5 moved behind the title's tone mapping
- The user: "fix dlss5 neural stuff. it is not working pretty much". [core3-additions.md](../topics/core3-additions.md) "DLSS 5".
- It ran every frame and failed never; it was shown the wrong picture: mean level 0.47-0.53 where the screen showed 0.13-0.16
  (c3d5a), behind an exposure we metered (53-85 on a still view) and an ACES curve that stood for the title's.
- First thought, disproved by recording the composite pass (c3d5b): one fixed curve and exposure of the title's. It exposes by place.
- Now on the composite pass's result, before the interface; the meter, its settling and the curve are gone. c3d5c: 0.124 of 0.126.
- Not a fault: jitter (the runtime reads no such parameter), the presets (only A and B exist), the motion vectors' scale (no smear, c3d5d).
- A review before the merge: with the generation off and its generator XeSS or FSR, every present let go the depth and vector copies
  DLSS 5 takes, so each frame made two textures anew. They stay while it takes them (`takes_inputs`, tested).

## 2026-12-23 C3LAMP: the lamps' shadows above Low fixed, every level offered
- The user: "debug and fix the local shadows. make them work on higher than low". [lamp-shadows.md](../topics/lamp-shadows.md).
- The shadow atlas's byte held history over a root of the visibility and the lighting reads it as byte / 255: squares. Ours has the
  visibility on top; with it one ballot for a list's place, the denoisers' mean, eb9a by whole waves. Sources named in the topic.
- The shadow's outline on the tile grid (25 % by chance): Medium 56/43 % before (c3shad5), 28/29 % (c3lamp3); Ultra 27/29 % (c3lamp7).
- `Run.ps1` and `Play.ps1` pointed at the author's compiled replacements of 2026-12-06: a replacement changed since then did not run from them.
- Wrong turns: the leftover grain is not the motion flag, not the noise table, and mostly the title's own (simulated).

## 2026-12-23 C3SHAD: the user's play of the night: shadows, hair, light, freeze
- The user: broken shadows indoors and in a cutscene, Jason without hair, very bright outdoors, a crash at the end.
- Shadows: `rt_local_shadows` above Low, pinned both ways and held at Low (c3shad4-6, c3shad11; [lmb-ports.md](../topics/lmb-ports.md)).
- The crash: the recorder's deadlock of C3FREEZE, met again in c3shad1 with the play exe; its fix merged, flown in c3shad11 and c3shad12.
- Hair: no fault. The save wears style cce8414e, a shaved head (c3shad12); e2e1e38b draws whole with the same settings (c3shad9).
- Light: the trainer's Freeze time put the clock back to 12:00 119 times while the story ran: about 60 times a clock that ran on, else hours
  the game had set (07:00 to 22:00). Not changed; it now says which. The save from before the scene is gone, so it was not replayed.
- A line in `pipeline.rs` threw the index of finished pipelines away (c3shad10 never left the menu): such helpers go to `make.rs`.
- Open: two indirect executions dropped in most frames of that play; in none of the flights. The warning names programs and reason now.

## 2026-12-22 C3V9: vodka 0.9's speedups flown, seven of eight on by default
- Launches allowed again. A review of the diff by area with a second reader for each finding (12, none high) came first: `warm` kept its
  blocks when memory ran short and charged the windows without it for giving them back; fixed before the measuring run.
- c3v9pgo (the profile), c3v9a, c3v9b: -1.09 +- 1.03 and -1.00 +- 2.38 ms a frame, p99 72 -> 66 and 71 -> 66. `surplus` had nothing to do: off.
- The comparison of picture meters by place first said +30 of brightness: its place grid ended at 45 s of a 48 s pass. Check that a fit's
  places cover every window before believing it.
- `the_census_counts_a_busy_thread` measured the clock, not the thread: by slices now, so it holds beside other work.

## 2026-12-22 C3V9: vodka 0.9's speedups, written and tested, not flown
- The user: work on vodka 0.9's speedups, look for recent updates too, no game launches (they play); builds are fine.
- v0.8.1 to v0.9.0 (e71f45a) read whole; bandaid has nothing new. In: eight cuts (`v9`, off by default) and six changes without
  one ([v9-ports.md](../topics/v9-ports.md)). No shader or pipeline changes.
- Found on the way: `-Fast` never used its profile. Its crates' ids differ from the collecting build's, which had `--target`
  (`pgo_ids.py`: eleven crates, none known; now nine, larp.exe 46.6 -> 40.0 MB). Fixed in `Build.ps1`; the gain is not measured.
- Tests on the processor, at idle priority: the graphics layer's with the cuts off (the 138 near the changes) and on (430: all but what
  opens a window or wants the card), the storage's and the app's. `the_census_counts_a_busy_thread` fails beside others at
  that priority (17 of 50 ms counted), not alone.

## 2026-12-22 C3RELEASE: the third release, v2026.12.22
- The user, 2026-12-22: "merge to main and push origins and make a release build on github". Source 26f3cf8 (main 1a568ce).
- `Package.ps1` builds with `-Fast` now and adds the first-person mod's credits and fp-drivecam's licence; 71 MB with XeSS.
- Run c3release3 (the zip in a fresh folder, no settings.ini, add-ons answered no) was closed after half a minute because the user
  wanted no game then: replacements usable=85 and 76, `fpv: installed parts=10 of=10`, DLSS and XeSS available, no warning or
  error; the world not reached. The user chose to publish without the full start; the release's notes say it.

## 2026-12-22 C3BV: the best DLSS setting at 3440x1440
- The user: a lower render is fine, enlarged to 3440x1440 with good quality; find the best DLSS settings.
- Now Quality (2288x960) with model M by default on 20 GB cards; before, native with K ([lmb-ports.md](../topics/lmb-ports.md)
  "The render's size", "The model"). M for every mode but Ultra Performance.
- c3dlss1-3: K smears the road in motion at native too; 0.75 is a little sharper but its grain pops 1.7 times as often; L
  gives M's picture; half is clearly worse. No size changes the frame at suburbs-south.
- c3dlss4, a start on the defaults: 2288x960, Quality, M, no warning and no error.
- `LARP_DLSS_TURNS=<scale>:<model>,...`: a size and a model for each pass of the benchmark.

## 2026-12-22 C3BV: bandaid's and vodka's frame time
- The user: import every frame and processor-time gain of bandaid (c42c70b) and vodka (da4549a). 207 items compared; in are 17
  cuts (`bv`) and seven changes without one ([bv-ports.md](../topics/bv-ports.md)), the picture untouched.
- c3bv5: 52.42 -> 49.29 ms (-3.13 +- 0.97), p99 85.1 -> 75.4, frames over 100 ms 3.3 -> 1.4 a minute; c3bv6 -1.92 +- 1.79.
- No gain: `boost` (c3bv2, 0.5 ms slower), `still` (c3bv4). `side` cleared (c3bv6). Vector copies: the bus sets the pace (card test).
- c3bv7 (clean): -4.19 +- 1.33 ms; the newest three (`blocks near rtpool`) -0.73 +- 1.53, `near` shows no gain.
- The relay took a removed device's fences for finished work and told the title so: it asks first now. A standing card is said
  after 4 s. (c3bv6's end was the user's remote session switching the display: not a fault.)

## 2026-12-22 C3XEFG: Intel XeSS frame generation as a third generator
- The user, 2026-12-22: build dlssg_for_sm86's `Engine=XeSS` into the project, not its DLL and ini. It publishes
  no source and runs shaders taken out of Intel's library, which the licence forbids; so Intel's own library is driven by our code
  ([xess-frame-generation.md](../topics/xess-frame-generation.md)). 2x at most on this card, by that library.
- Card tests: two frames shown at every steady present, the generated one exactly half way.
- Runs c3xefg1-4 (suburbs-south, DLSS and XeSS in turns of 15 s). c3xefg4: 900 presents with XeSS, 865 generated to, 26 resets, 9 off,
  0 missed; 18.6-25.0 fps of the title shown as 36.1-49.3.
- Faults found and fixed on the way: textures and the present's number given while it was off (-14, -12); 11 s without
  generated frames at the first change (DLSS now goes on); Streamline not told of the present it came back in.

## 2026-12-22 The far windows' deferred draws ran empty (a lead from crsn-nightlight-fix, the fix our own)
- nightwin2 (downtown, 23:30): the deferred window draws read 0 instances, the colour draws 32 and 17,194 from the same
  culling. With a wait recorded straight after the culling (nightwin3, pass recorder) they read 30 and 18,031.
- Cause: the title's barrier behind the culling names textures alone (dropit-ports.md "Compute handed to draws").
- nightwin4, switched each second in one run: on 66/16,845 and 30/18,329, as the colour draws; off 0/0 in all four sets.
- Not taken from that repository: 15 % of the rooms lit and extra lamps (invented: our room data equals the title's, about
  half lit at 23:13), the occlusion test switched off (not shown to be wrong here), waiting for the window pipelines (ours are).
- Open: what it changes in the final picture and in frame time is not measured.

## 2026-12-22 C3FREEZE: the freeze in the first world frame (nightwin1): sorted items starved the earliest one
- All 8 recording threads waited for command memory in items whose turn it was not (title+0x4a19), the render thread for
  the item whose turn it was (title+0x43c3d5d): no thread had begun it. Of `order` and `group` together (first=4, grouped=13).
- Fix: the last thread free takes the earliest item not begun (`must_begin`; dropit-ports.md "From LarpCeption"). Test
  `no_order_keeps_the_earliest_item_from_its_memory`: random orders stand still without it, none with it.
- Run c3freeze1 (suburbs-south, 4 passes, `group+direct` by turns): no freeze; `earliest_kept` 1,750 of 234,575 items taken
  (1.39 % with `group`, 0.10 % without), `most_later` 7 of 8, every check ok. One frame of 1,989 ms at the world's start (WARN).
- No gain of `group+direct` in it: +0.20 +-1.26 ms (c3lmb20: -9.88, before `table`). The side without them has got better:
  the recording's tail 4.1 ms, 18.4 then; with them 4.1, 7.1 then. Whether the rule costs anything was not measured by turns.

## 2026-12-21 C3LMB: larp-more-better's ports, the benchmark's world, the render's size
- The user, 2026-12-21: import larp-more-better's frame and picture fixes, each one an improvement; quality popped in along
  the flight. Kept, each judged by turns in one run (lmb-ports.md): `group+direct` -9.88 ms (c3lmb20), `awake` (c3lmb29),
  `wide`, `hold`, `mips`, `whole` (c3lmb35), `aniso` (c3lmb39), `point` (card test); lod_scale 2 by default (the user).
- The steps along the flight were the benchmark's own: the streaming focus hopped up to 133 m behind the camera (c3lmb31).
- The rest was the render's size: half the lines, enlarged. Native: tiles that turn sharp at once 4.55 -> 0.10 a metre,
  the frame the same (c3lmb34); the default where the card has 20 GB.
- Out, no gain: tex, fit, stay, few, desc, quiet, long, under, the spin floor, videos, gentle, ahead.
- Against main (c3lmb37): 17.9 and 17.5 fps moving, detail 46-72 % up; the fast build from a profile.

## 2026-12-17 C3RELEASE: the second release, v2026.12.17
- The user, 2026-12-17: "create a release on github". Source 1686d55 (main 2f2279f), the package named by it.
- `Package.ps1` rewrites the libraries' paths (`--remap-path-prefix`); the script refuses a larp.exe that names
  the builder's account folder.
- Run c3release2 (the zip unpacked in a fresh folder, no arguments, no LARP_ variables, the cache
  cache-bench): replacements usable=85 and 76, add-ons asked (none), 102,903 pipelines ready 3 min 8 s
  after they were queued (8,837 made, all with their blob, 0 compiled; known=0: a new exe checks them all), the world,
  suburbs-south, its own end, exit 0. WARN 3x Streamline's frame-timer reset. Not seen: the folder pickers.

## 2026-12-15 C3NORT r98: the runs of r94-r97, the default is 0xeba9 (bits 5, 7, 8, 15 adopted; 10 + 12 not)
- Bathroom (c3nortroom95, bits 10 + 12, **off**): EV -2.88 -> -6.65, RT -6.52; its blind stays dark (24, RT 81).
- Living room at noon (c3nortr97d, r97n, with 10 + 12 on), the table before the exposure: day load 8.1 -> 5.5, night load 2.7 -> 4.7, RT 4.74.
- The door on the floor (bit 5): blind / pane 1.09 -> 0.31 (RT 0.46), stile / pane 0.97 -> 0.58 (RT 0.56).
- Night (c3nortnight96): door ghost 5.4 -> 1.0, specks 309 -> 1, the tabletop 1.35 (RT 1.41); light inside the chair's shadow
  25 -> 9 % of the lit floor (RT 5 %) with bit 15; bit 4 confirms the cells' lamp light as the cause.
- Walk, the doorway floor after Jason passes (c3nort98walkc, walke; 98walk, walkb void): 0x0 3.7 %, 0x6a09 0.8-0.9, 10 + 12
  alone 0.9, 5 + 7 + 8 + 15 alone 1.5, all six 3.2, RT 1.2: 10 + 12 stay off. The clash is not pinned.
- Open: status.md "RT off".

## 2026-12-15 C3NORT r97: the rooms' light by the settled day (bit 7), what stands in an opening (bit 5) (card tests only, not run)
- Measured: the same view and mask, before the exposure: 2.73 after a night load (c3nortr94a), 8.1 after a day load (room91), RT
  4.74; a day load's first seconds 600-780, then 12 (c3nortpf1): cells out of view kept it.
- Bit 7 also (roomcells.hlsli `rc_settle`, `RC_LIT_INSIDE`): inside, a cell answers by day only with light got 480 frames after
  coming in or the gate's opening; `rc_window` puts the openings' light into the cells (0.04 fitted, `win_luma_x1024`).
- Bit 5 `doorsees06bb` (openings.hlsli `nort_look`): a reflected ray asks the picture, else what was learnt, what stands in the
  opening; a blind or stile closes it (`ray_shut`). The floor showed the door as one sheet: blind / pane 1.02, RT 0.46.
- Out: `casc0873` (no effect in c3nort80pin). Not built: the rug's flicker at the sill (not pinned), the grain.
- Run: `Work\tmp\c3nort\r94a.ps1` from 00:00 and from 12:00, masks 0x6a89, 0x6aa9, against c3nortpf4-rt, the TV off.

## 2026-12-15 C3NORT r96: a lying pane keeps its light (bit 8), two switches for the lamp's glow (bits 4, 15) (card tests only, not run)
- Bit 8 made the glass tabletop 2.28 times its surroundings (RT 1.41, 1.40 without; c3nort93night): a lying pane keeps the light
  beside it (`pane_kept`), else takes `GI_WALL` of the cells' mean; a door's pane takes the mean as before. `panewall` is out.
- The glow within 2 m of the lamp, 2-4 times RT's (c3nortpf5), cause not pinned: by night bit 4 `flatfill` (the pin: a cell gives
  its room's mean) and bit 15 `lampcap` (4 times it at most), `fills_capped` (`rc_fill_light`).
- Refuted: that we drop the lamp's shadow: RT's first midnight view has none either; no patch of the title's distance rule.
- Out: `edges559d` (`settled_mixed` 0 in 12 runs). `nort flags by word`: 30 sums; `checks across the lines` bounds sums of
  different lines. Run: `Work\tmp\c3nort\r96\night96.ps1` (0x6a09, 0x6b09, 0x6b19, 0xeb09 at 00:00).

## 2026-12-15 C3NORT r95: the daylight the picture shows through an opening (bit 12 `seenday`), bit 3 in the default (card tests only, not run)
- c3nortroom91: in 0x6e01 the bathroom's day rays come back but carry 0.08 a ray (0.90 at 0x0): all fall to the second try at
  the pixel, where bit 13's tags leave no probe of region 0 (inferred). EV -3.05, RT -6.53.
- Part A (a room without a light of its own): the day bins hold the last frame's lit picture at the crossing; a day ray of the
  second try takes its bin, else half of the outside's (`day_own`); only from an outside of 300 up (review: c3nort93night's
  living room has no window light at night either). Part B (window lights past the gate): rays 120-127 of a thin surface's
  probe within 0.3 m of an opening take the bin in full (`thin_rays`): the dull blind at the deck's door.
- The latch tells no light (0) from not known yet (1); a bin's tag names its source. `nort flags by word`: 24 sums.
- Default 0x6a09 (bit 3: no square left in the frame's glass, room91). `oldprobe` is out: room91 pinned it (kitchen 2.03 % to 0.00 %).
- Not built (refuted or not pinned): a share of the day rays by the door, the sill's pulse. Run: `Work\tmp\c3nort\r95\room95.ps1`.

## 2026-12-15 C3NORT r94: cells learnt at night (bit 7), the pane's light at night (bits 8, 15) (card tests only, not run)
- Bit 7 `daycells` (roomcells.hlsli `RC_LIT_BY_DAY`, `rc_fill_light`; icroom.hlsli): a cell never lit at an outside of 300 or
  more gives the room's light by day, all of it from 900. c3nortpf4 (loaded at night, noon at 30 s) kept dark rooms.
- Bit 8 `paneroom` (06bb): a pane's closed ray takes the room's cells' mean, not `gi_beside`'s light (the door's frame or the
  view's mean, 12 times apart at night: the ghosts in the glass, c3nortpf5); bit 15 `panewall`: times `GI_WALL`.
- Counters: `fills_unlearnt` for `camera_marks`; `pane_cells`, `pane_closed` for `split_refused`, `over_out`, which went to
  b58e's free words 0x598, 0x5a0. `nort flags by word` gives 19 sums. No retired bit is left; the default stays 0x6a01.
- Review: no mark in a held frame (a cell in view at a time skip was marked with the night's light and stayed dark).
- Not built: r92's `keephouse` (cells lost on an outing). Unconfirmed until `Work\tmp\c3nort\r94a.ps1` and `r93\night93.ps1`.

## 2026-12-15 C3NORT r90: the primary probes' regions by this frame's entry, the sky dome's bins out of view stay (not run)
- c3nortpf2a (cycle of six masks, camera still): the glass's flashing (vase, oven window, mirror, shelf) comes and goes with
  bit 13 alone (the vase 75 % of tiles over 6 levels, 0 % at 0x4a01).
- 3592 put each probe's region by last frame's table (`_859`), fb35 takes by this frame's number (the gather list's .y; the
  title numbers the entries anew each frame, 715da27a0501263f). Now both by the list's .y; bit 14 by the region just found.
  Bit 12 is `oldprobe`, the old put, for the run that pins it. Counters `tag_takes`, `tag_turned`.
- The sky dome (roomcells.hlsli): no mean step for the bins out of view, bit 15 retired; a far cut moves them only where 4
  or more bins in view go one way by over 1 log2; the rail needs 4 measured bins (`dome_rail_x1024`). c3nort89room's drift.
- Removed: bit 12 `ownopening` (no effect in c3nort89room), `ipr_first_out`, `ipr_open_share`, two counters.
- r91: the squares in the picture frame's glass come and go with bit 0 (c3nortpf2a). New bit 3 `skyshare06bb`, off in the
  default: the sky by the ray's elevation (`ray_low`). The log: ten sums by word (`nort flags by word`). Run: `room91.ps1`.

## 2026-12-15 C3NORT r88: the adopted bits by default (0x6a01); bits 10, 12, 15 new (card tests only)
- Default: `LARP_NORT_FLAGS` unset is `0x6a01` (bits 0, 9, 11, 13, 14; c3nort86room, 87walk/88walk, 88room); `0x0` the
  old path. Removed (neutral in c3nort88room): bit 10 `roomlightb58e` with a53a7977fe762268's replacement, bit 12
  `shareb48d`, b58e's `room_lit*`, 3592's `ic_none` and `down_rays`.
- Bit 10 `placedgate` (b957): the day gate leaves out the camera's fill light (`gate_fill`); the bathroom's gate stood on it.
- Bit 12 `ownopening` (3592): a room ray goes out only through the camera's room's own opening, by its learned share
  (`open_share_x1024`, `closed_other`): the mirror's door 1.73 against RT 0.97.
- Bit 15 `stilldome` (roomcells.hlsli): the dome's bins out of view keep their light (`dome_held_x1024`): the outside
  3800 -> 6400 with the camera still. Not done: widening bit 10 to closed IC entries (efc2's region store unfound).
- Unconfirmed until `Work\tmp\c3nort\room89.ps1` shows each counter above 0 and its fault's number move.

## 2026-12-15 C3NORT r87: bit 10 from 1.25 m, bit 11 behind a day gate, bit 14 the closed primary rooms (not run)
- Removed: bit 14 `young06bb` (no effect in c3nort87walk), fill80's bits 7 and 8 (retired, refused), 3592's part of
  bit 10, the counters that moved by 0 (3592's `ic_inside`..`ic_region_off`, `eye_blocked`, `null_atlas`, `no_copy`).
- Bit 10: b58e's light walks from `ICR_FROM` (the probe's own cell lit the table dim); `room_lit` per ray.
- Bit 11: only where the camera's room's cache lights reach L0 20 (b957ea3d24638c72 in the set, `nort_daygate`);
  bits 11 and 12 count apart (`day_gated`, `day_shared`) and may be set together.
- Bit 14 `closedprimary`: 3592's probes of the camera's room are closed but for its openings (`ipr_goes_out`).
- Card tests only; run `Work\tmp\c3nort\room87.ps1`. Unconfirmed until `gate_over`, `room_lit`, `closed_rays` move.

## 2026-12-15 C3NORT r86: r85's bits 10-12 removed; IC rays take the room's light (10), no day rays inside (11), the stile's share (12), the trail (14) (not run)
- Removed (c3nort85room): 10 `young34fb`, 11 `fewefc2` (no effect on their faults), 12 `roomhitb58e` (the table 0.856 to 0.063).
- 10 `roomlightb58e`: b58e's (with 13, 3592's) ray meeting the camera's room first stays a miss in the title's light form
  with the met cell's light (`icr_light`, `icr_word`); a53a7977fe762268 / 2fe078146e7045ff join the set as the run's
  translation and take it for the sky (`room_lit` 0x630, `room_lit_luma_x1024` 0x600, `primary_lit` 0x6f0, was `ic_null`).
- 11 `nodayb48d` (the far side's light; its rays through the glass stay `gi_through`), 12 `shareb48d` (the stile's
  speckle): b48d; `day_switched` 0x38 (was `day_kept`).
- 14 `young06bb` (the doorway floor's wash, pinned to 06bb's old rule in c3nort86walkpin): a fresh pixel of the camera's room
  closed in by this frame's portals (`room_closed_flag`, as bit 0's). Runs: `room86.ps1`, `walk86.ps1`.

## 2026-12-15 C3NORT r85: four fixes behind switch bits 10-13, from the finders' reports (not run)
- 10 `young34fb` (fault f, the shadows under the table): 34fb's young pixel keeps the title's new light (no `nort_now`,
  no seed); counter `seed_skipped`. 11 `fewefc2` (fault d, the bathroom): efc2 tags with more than 15 room rays (`room_few`,
  0x600, was `jumps_in`). 12 `roomhitb58e` (the window side's overshoot with bit 9): b58e's ray that meets the room first
  ends there, its record carrying the room for a53a (`room_sky` 0x608, `room_ended` 0x630; were `jumps_out`, `ground_waves`).
- 13 `roomprimary` (fault g, the dark mirror; the title's 6ae44005 and fb35 ISA): fb351395fc26d2d8 (CS_Primary_InsideGeometryCheck)
  in the set as its translation; 3592 gives each primary probe the camera's room unless beyond an opening (`iproom.hlsli`,
  state 0x5b1d0, `STATE_BYTES` 0x9b1d0); `primary_walked` / `primary_tagged` (3592's words 2, 3; were `missed`, `title_hits`).
- Fault e (the window gap's pulse): no new bit; its finder's fix is bit 0 (`room06bb`), already there. DXIL without
  counts of 34fb, 3592, b58e, efc2 is HEAD's byte for byte (dxc 1.10). Run: `Work\tmp\c3nort\room85.ps1`.

## 2026-12-15 C3NORT icroom: the irradiance cache's entries take the camera's room (switch bit 9, `roomb58e`)
- Cause (ISA of b957, efc24eb5, 29cb081b, 535f8a95; c3nort82buf): b957 counts a cache cell for a room's light only where
  its region is the room; InsideGeometryCheck efc24eb5 writes the region from the resolves' hit count and nearest hit,
  which without ray tracing stay 0 (b58e: `rays == missed`), so every cell is region 0 and the window lights get SH 0.
- Fix: b58e walks each ray through the camera's room's cells (`icroom.hlsli`, as `rc_along`) and counts per entry at
  0x4b1d0; efc24eb5 (now in the set: the translation) gives an entry with more than 31 the camera's room. Counters
  `room_rays` (0x590, was `missed`) and `room_probes` (0x5e0, was `up_rays`), 0 with the bit off. The tail of every
  openings reader carries the origin (`origin_tail`). b58e's DXIL without counts is HEAD's byte for byte (dxc 1.10).
- Not run yet: `Work\tmp\c3nort\rec83.ps1` (cycle:20:0,0x200 at the table view, bursts in each window).

## 2026-12-15 C3NORT bufrec OOM: the toggle's read-back pool made as needed, given back, kept off the PC's commit limit
- Measured (c3nort82buf-nort): "memory allocation of 1144064 bytes failed" at 225 s, a second after its second toggle.
  Private bytes were flat (24.9 GB from 200 s to 221 s, host copies 6670 alive 978 MB): no growth, no leak. The first
  toggle (198 s) added 1040 MB, the pool's 8 chunks of 128 MiB of the PC's memory, kept for the session (c3nort82buf-rt:
  "diagnostics 1024" in the PC's memory from 227 s to 319 s). The PC's commit left fell from 1557 MB to 271-477 MB.
- c3nort82buf-rt went as low as 141 MB left and lived; c3nort81pin-nort (same pool, toggles) had 1.1-1.3 GB left at 24.6 GB private.
- Fix (passrec.rs): two chunks at the toggle, the others as copies need them, each only where the PC keeps
  `LARP_RECORD_COMMIT_KEEP_MB` (1024) to commit; given back once the toggle is off and written; lists keep a chunk until
  their reset. Report line: pool MiB, chunks made, given back, not made, the PC's commit left. Not run yet.

## 2026-12-14 C3NORT bufrec: the pass recorder copies buffer views (`LARP_RECORD_BUFFERS`)
- Why: the RT-only window-side light enters 1cd9bc634417a981 through its light palette t0+30, written by the title's
  CS_Scene_Lights ab619d0b from the irradiance cache our b58e/f607 fill; no record held it (passrec copied textures and
  constant ranges only), so the palette, light records and cache light were inferred, never measured.
- `LARP_RECORD_BUFFERS=<most bytes a view>` (default 0: off, records as before): every buffer view the tables name,
  each title range once, copied before the execution and the unordered ones again after, from the host buffer the slot
  shows (fed heap or host copy); a view over the most is refused with its line, never cut. Line `buffer ...` in
  index.txt, bytes in the packs ([replay.md](../topics/replay.md) "The pass recorder").
- Unit tests of the variable and the line; diag build. Not run yet (Work\tmp\c3nort\rec82.ps1, reader term\bufread.py).

## 2026-12-14 C3NORT fill80: b48d's room fill and lookup beyond as switch bits 7 and 8 (removals, to pin)
- Measured (c3nort80rec-rt/-nort, recan rep-*.txt): the lit scene before the composers is ours/RT 0.35-0.40 on the window
  side, 1.8-2.9 on the far side, flat and bluish; b48d: `room_filled/room` 0.498, every day ray looked up beyond.
- Bit 7 `nofillb48d`: a room's non-opening fill ray keeps the title's own miss light (`gi_title`); `room_unfilled` at
  0x78 (was `room_special` = threads_with_ray - room - outside). Bit 8 `nobeyondb48d`: no `nort_beyond`, the title's
  lookup at the pixel (region 0) as before noon48; `day_unmoved` at 0xc0 (was `goes_in_portal`). Both 0 with the bit off.
- dxc 1.10: b48d's build without counters is HEAD's byte for byte; with counters, HEAD's once the flags read false and
  the two words count as before. Not run yet: the run cycles 0x0, 0x80, 0x100, 0x180 at the table view.

## 2026-12-14 C3NORT trail79: the seed's neighbours' history out of a young pixel (switch bit 6, `trail34fb`)
- Measured (c3nort79walk, view 0 76-211 s and view 3 from 481 s, trail.py): the floor's tail behind the walking Jason
  is 2.5 % (2.31-2.70) and fades in 0.86 s with nothing skipped; with 34fb frozen (skip list 2) 0.44 %, 0.22 s; every
  other skip leaves it. Flags 0x0 all run: seed and nort_now on; seeded/young 0.98-0.99, seed_off/seeded 0.12-0.14.
- Inferred (34fb's code): the title refuses a just-uncovered pixel's history (class test) and starts it at N 1; our
  `nort_seed` puts its neighbours' history there, 1 - (k + 1)/30 of what is stored at k frames, half at 15, then
  fading at 1/15 a frame: the light the place around him had as he left, held about a second.
- Bit 6: a young pixel takes no seed, only `nort_now` and the title's 1/N (bit 2 also takes `nort_now` out).
  Counter `trail_unseeded` at 0xdd8 (06bb's room73 `glass_in` retired; it read 0 all of c3nort79walk). The counting
  build (34fb's only one) is HEAD's byte for byte once the bit's test and the 0xdd8 add are taken out (dxc 1.10).
- Not yet run. The run must show trail.py's |tail| down toward 0.3-0.8 % with `trail_unseeded` > 0 in bit 6's windows.

## 2026-12-14 C3NORT round 78 after its cold review: bit 3 retired, case counters, `cycle`
- Bit 3 `him_b48d` removed (now `spare`, a mask with it refused): c3nort78in0's meter points (`560/560/4/4/2` at 71 s,
  his head over a fifth of the frame) show Jason's pixels have an instance and a room, so it never acted on him.
- Bit 0 keeps the title's miss for a ray that leaves through an opening (`ray_out`, 0x170: the floor by the door was
  closed in); bit 1 takes a pane only where no 3 x 3 pixel holds its depth (`pane_edge_refused`, 0x178: silhouettes);
  bit 2 gates the no-history pixels' `nort_now` too. `settled_mixed` (559d 0x1d0) and `in_casc_marches` (0873 0x1d8)
  count their case with the bit on or off; `split_refused` (0x188). `closed_luma_x1024`, `room_luma_x1024` retired.
- `LARP_NORT_FLAGS=cycle:<s>:<m0>,..` (1-8 masks): window k takes mask k mod n.
- Still not seen in a run (`ray-tracing-off.md` "The fixes' switch").

## 2026-12-14 C3NORT round 78: every fix behind one in-run switch
- Why: round 77's six fixes passed every card test and the user's next play (c3nort78play) showed every fault still
  there. glass77's `pane_edge` stayed 0 for 19 minutes (measured, 1138 s): its rule sat under 06bb's `gi_front`, the
  title's class-31 test, which is never a glass pane. The flicker fix ran 1.9 M times and changed nothing.
- What: `LARP_NORT_FLAGS` (`flags.hlsli`, `alternate:<s>:<mask>`, off by default), one word at 0x4b1c0: 0 `room06bb`
  (closed in unless beyond an opening), 1 `pane06bb` (a sample by its own pixel), 2 `seed34fb` (no seed for a young
  pixel), 3 `him_b48d` (him does not clear the map), 4 `edges559d` (no variance shortcut), 5 `casc0873` (no march in
  cascades 0-2), each with a counter; `LARP_CASCADE2` (cascade 2's far end). b48d alone numbers the openings' tail.
- From the code only; no fix seen in a run. Awaits the A/B run (`ray-tracing-off.md` "The fixes' switch").

## 2026-12-14 C3NORT glass-check77: only a speck without history takes the pane's light; the white square counted
- Checked glass77 (code, no run). glass77's `nort_uncovered` gave every lit store without history the ring's mean (the
  pixel's own sample left out): a highlight of two samples (2000 in a ring of 433.7, top 3000) went to 433.7, which the
  title's history weight then holds. Now only a speck by the floor's test (over 4x that light and over its top) takes it.
- `pane_edge_room` measured against refl77's depth path in this tree, not 76play's vote: replaced. 34992's words now
  `tr1_no_history` (0x1020, lit stores without history) and `tr1_uncovered` (0x1038, of them the specks taken: the white
  squares); tr1_specks + tr1_uncovered is 76play's tr1_specks. Test `an_empty_alpha_sample_takes_this_frame_s_light`.

## 2026-12-14 C3NORT refl77: a pixel's room by its own depth, not a room map tile that flips (boxes, the door's frame)
- The user (c3nort76play, by day indoors): boxes flicker on the glass door's lower half, a window and the floor before
  the door; white blotches flash on the open sliding door's frame at noon. Not measured: no counter shows the map's flips.
- Code (inferred): a map tile (18 x 15 px) is its last probe's surface (b48d `roommap_put`), so one showing floor and deck
  flips as probes move, and 34fb's blend, aab1/36f0's cells and 06bb's closed light against the title's sky with it.
- Now, the camera in a room and water76's room depth kept, 06bb, 34fb, aab1 and 36f0 judge a pixel (the scene behind a
  cell) by its own depth: within the room's farthest pixel of its facade tile (+0.5 m, 10 %) the room's, beyond it the
  outside's; a tile of no room's pixel (him, the bay: -0) tells nothing, the old rules decide (`room_by_depth`, check).
- 06bb's `not_marched` (0 since 70 s) is `map_flips` (b48d's map changes). Tests: the map's, `a_pixel_s_room_is_its_instance_s`,
  `a_room_s_see_through_cells_go_on_the_list` extended. Open: 06bb writes no hit distance (the trace's t, -1 a miss).

## 2026-12-14 C3NORT lights77: a bright thing a ray passes behind lights nothing (traffic lights at night)
- The user (c3nort76play, night drive at 00:00): traffic lights "very blurry and overpowering with light", a sign glowing.
- Measured: not 6a62 (862-923 s lm_raised 0, lm_backlit 0; adaptive 0.4 % of records, all at the title's floor before and
  after); EV at 00:00 +0.35..+0.53 as 72play's (no ray-traced night run to set it against). 06bb's hits 31-53 times the
  title's miss light of the same rays (180-253 against 4.7-5.8 x1024 a hit), by day 0.003-0.9: a lit street under a dark
  sky gives that too, so not proof. Inferred (code): a step's sweep let every ray passing behind a lens take its light.
- gi.hlsli `gi_thin_bright` (b48d, 06bb): a hit over 8x the origin's light, from a step before in front, stands only if 6
  halvings cross it within its own thickness (lights-check77: from a step behind a surface they closed on that surface
  and lost the wall the ray went into behind it). Test `a_bright_thing_the_ray_passes_behind_lights_nothing`.
  Unconfirmed: against c3nort77night0 (the same flight), 06bb's hit_luma_x1024/hits in the flight under half (112).

## 2026-12-14 C3NORT shadow77: the title's last cascade 1.75 times as far by its own extension; a far receiver's march
- Measured, c3nort76play 08:00 (954-1106 s): shadowed share cascade 2 / 3 / past 3: a1b20 0.59-0.93 / 0.50-0.71 /
  0.05-0.12, 1782 0.59-0.97 / 0.21-0.62 / 0.01-0.20; noon a1b20 0.35-0.91 / 0.04-0.28 / 0-0.14; `c3_empty` 0-0.009 of c3_rays.
- Read (ghidra): 0x14146da20 sizes the five split distances a frame; where the entity tracker sets 0x1484ddd90 the last only
  is times `extendedlastcascadescale` (1.75). `lastcascade.rs`: with ray tracing off that branch always taken, our scale
  (`LARP_LAST_CASCADE`), cascades 0-2 untouched; `sun cascades:` every 5 s. Not found: what keeps small casters out of 3.
- `nort_march`: from a receiver past 64 m, 12 points up to a quarter of its distance (<= 128 m), 8 beyond (test: a caster
  30-40 m along the ray from 400 m, every ray; before about 6 in 10). `c3_empty` became `out_far` (past 3, beyond 600 m).
- Unconfirmed: needs a run at 08:00 (`grep <tag> "sun cascades"`, `counters <tag> 0x1080`). Where the line says the tracker
  "asked", the title had the extension already (shadow-check77: the line, not this run, says whether the drive had it).

## 2026-12-14 C3NORT errors77: DLSS-G's focus rule and the desktop's windows named; the exposure before a frame; the title's park
- c3nort76play (measured): 45 "FC feedback: 1", each with another program's window over ours (33 ShareX region captures to the second of its hotkeys, 1 ShareX notice, 11 the Start menu, which `over_ours` missed: z-order bands; the window in front now counts). With one named: INFO, else WARN; our own process's windows never count (check).
- 19 "one frame a present" WARNs: sl.dlss_g's `shouldInterpolate` (FUN_18004bca0, rea) shows no generated frame without the focus ("DLSS-G disabled: window not focused", 32+ lines; retail has no `runWhenNoFocus`); 19 of 19 had another program in front, 19 ended with ours. `windowwatch::focused` (Streamline's `hasFocus`): such a stretch is INFO with `unfocused=` (check: only where every present of it was unfocused; the WARNs were ShareX 6, claude.exe 12, SearchHost 1).
- Exposure WARN at 8 s: EV 0, scene 0 0 0, multiplier 1.0 both slots until 51 s (no frame measured, the white point before the visual settings; FUN_1428f8850); c3nort77base the same, 10-48 s, all before the load. Not judged until a measured frame was read, the settings' 11.2 was seen (check: the load's clock needs VICTORY_CLOCK), or 10 s after the load.
- windowwatch WARN at 15 s: the window thread parked by the title (FUN_140126820 Sleep(1) on DAT_14745563c while FUN_143239250 runs FUN_142473850), 5.0 s; INFO when the stack says so and Windows does not count it hung (else, or once it does, a WARN).
- Measured only (still WARN): frame timer resets (4) and the skipped sync present (361 s, 4 ms after a focus loss) add our last presents and the focus. All focus and interpolation lines told (were cut at 32, 194 s).
- Tests: `windowwatch::tests::{the_title_s_own_park_of_its_window_thread_is_known_by_its_stack, the_focus_is_judged_as_streamline_judges_it, the_window_in_front_over_ours_counts_once}`, `dlssfg::tests::a_one_frame_stretch_without_the_focus_is_dlss_g_s_own_rule`, `streamline::tests::dlss_g_s_focus_rule_and_interpolation_changes_are_noted`, `exposure::tests::an_unmeasured_pair_before_the_first_frame_is_not_judged`.

## 2026-12-14 C3NORT glass77: a pane is over the depth buffer by its own pixel; uncovered glass takes its pane's light
- The user (c3nort76play): white squares flash on glass at Jason's edge; lines on the glass table; white down the door's edge.
- Measured (34992, 30 s windows): tr1_specks 0.4-1.8 % of tr1_pixels, after / before 0.42-0.94; none names an edge.
- Cause (code, inferred, unmeasured): 06bb judges a surface over the depth buffer by the nearest of 3 x 3 (water's rule); a
  pane's sample beside Jason or the door's frame was not over, so judged by the instance behind the pane (the outside):
  its miss took the outside's light, the pane's others the room's. 34992 stored a pixel without history (just uncovered)
  as its lone sample and filled black ones from one sample. Fix: `gi_over_own_depth` for gi_front; `nort_uncovered`, the fill
  of >= 2 samples. Counters (34992's block): 06bb's pane_edge (was tr1_spiked); the rest as glass-check77 left them.
  Tests extended. The table's lines: only inferred (the door's edge reflected). Unconfirmed.

## 2026-12-14 C3NORT dome-check76: the dome's bins out of view held within 1.5 log2 of those in view
- Checked dome76 (code, no run). Measured in c3nort74play: the runaway is the dome's own (its output against 06bb's title
  miss light: 13 times at 257, 622 and 653 s). Not the cause: the dome's words +12 have no other writer (rc_day_take
  stores +0..+11 and the banks +16..+79; the facade is +44/+76). The 32-bit sums hold 2.1 M rays a bin a step.
- Inferred only: the c-weighted shared change. No counter names it. dome76 removes it, but nothing pulls a bin out of
  view back while it stays out (a still camera at a wall: half the dome unmeasured for minutes).
- Fix: such a bin is kept within RC_DOME_RAIL (1.5 log2) of the kept light of the bins measured now (of their measures
  on a jump), back 0.1 log2 a frame. Test `bins_out_of_view_stay_within_the_sky_s_range`: the west half set 16 times,
  the outside's light 4 times before, 2^0.75 after.

## 2026-12-14 C3NORT water-check76: only a surface facing up leaves the room; a door's pane from inside stays closed in
- Checked water76 (code, no run): its cause is not in c3nort74play's data (no counter splits `over` by room tile); the
  tile is 18 x 15 render px (2288 x 960), 27 x 22.5 on the 3440 x 1440 screen, not 13 x 15: the size match is loose.
- Found: a pane seen from inside (a glass door, a window) is over the depth buffer too; where it fills a facade tile
  (107 x 90 screen px) b48d puts only -0 there, so water76 gave its middle tiles the open sky's miss in place of the room.
- Fix: `gi_faces_up` (gi.hlsli): the half vector of the camera's way and the ray within 60 degrees of world up. Water and
  table tops pass; vertical and downward panes stay the room's. Test extended (op 7). Unconfirmed, as water76.
- Open: for one frame after a fast turn a glass table on a tile that showed only the bay reads -0 (beyond): its miss
  takes the title's light for that frame (`over_out` counts it with the water).

## 2026-12-14 C3NORT dome76: the sky dome's bins out of view follow the sky, not the view's spread; no at-once moves
- Measured (c3nort74play, flashbangs indoors): outside 3.3e3 -> 6.6e4 -> 192 over 205-225 s, cell_held 60 % of 196-226 s
  with 4 cuts (the dome's jump-hold); 575-655 s still (no cuts, held 0-5 %) 7.7 times in 30 s to the half's 6.55e4,
  while 06bb's title miss light held (closed_title_luma/closed_in 1.9e4-2.5e4). runlog `light` line dome76: outside over
  it, 72play 0.8-1.6, 74play up to 13.
- Cause (code, Python model): sky74 moved every bin by the c-weighted mean of measured - kept of the bins in view, at
  once from 0.03; bins out of view had no anchor and summed each frame's spread (tinted half: 161 times in 400 frames).
- Fix: a bin in view steps 0.2 (at most 0.1 log2 a frame); the others move by the mean step of bins measured now and at
  the step before (the kept word's low bit); at once only on a far cut or all such bins off > 2 log2 one way. Test
  `the_dome_follows_the_sky_not_the_view_s_spread`; twice the sky now over a second.

## 2026-12-14 C3NORT glass-check76: the title's own specks on glass clamped; what glass76's counters can name
- Checked glass76 (code, no run): the title's weighing (_614, _6615 with _6562 = _1104 = _328 on the store path) is
  matched; its test figures hold by hand (6, 8.4, 9, 754.5). Unproven: c3nort74play has no counter naming its cause.
- Found: the floor stores exactly the light it compares with, so tr1_specks could never see a speck we store; it saw
  only the title's own lit stores. Those (a half-size firefly the title's resolve passes: the see-through cells' sky,
  the specks since c3nort36) glass76 left as they were.
- Changed: such a store (over 4x the pane's light about it and over all its samples but the brightest) is scaled
  to that sample's luma, both stores (packed too); tr1_specks counts it. Check: tr1_specks + tr1_dark_before <= pixels.
- Open: the floor's step (a store just under 1/4 jumps to the full light beside one just over) is counted by neither.

## 2026-12-14 C3NORT errors76: the exposure judged by a whole pair; DLSS-G kept on in a one-frame stretch; pacing told
- Measured (c3nort74play): the 18 "FC feedback: 1" spells each had another window in front: 8 ShareX region captures (to the second of the hotkeys in ShareX's log), 9 SearchHost.exe, 1 claude.exe. All 11 first one-frame stretches began at one; of 23 switch-offs (2 s without FG each) 19 were switched on again: 12 showed one frame again for 90 presents, 7 two frames at least once (next `tries` back at 1); of 7 kept-on stretches 3 ended by themselves after 3.7-4.2 s, 4 were switched off later (errors-check76's count).
- `dlssfg`: no switch-off; one WARN at the 90th present ("kept on ..., its end told", `title_fps`, `in_iflip`), an INFO at its end. `over_ours` adds the monitor's Hz and whether the window in front is hidden/cloaked. Open: why DLSS-G drops the generated frame in independent flip (its fps beside the Hz will say whether too close).
- RSYNC "Flip queue is empty" (3 ERROR, 691.38 s SL clock, 18 ms before NO_IFLIP, claude.exe in front): sl.dlss_g `FUN_180063c00` `notifyFrameFlipped` got a flip with no present queued. Not settled; Streamline's `rsync.cpp`/`dlfgPresent.cpp`/`flipMetering.cpp` information now logged (32 a line): sl.dlss_g's "RSYNC: Flush." is logged at level 1 (`SL_LOG_INFO`, rea), so it passes our `log_level` 1.
- Exposure (title code): FUN_140b96aa0 puts the EV in the slot at the index, FUN_140428180 turns it, FUN_1428f8850 makes that slot's multiplier later in the update; in between the slot read pairs a new EV with an old multiplier. The 76 "another white point" lines and the FAILED at 689 s (10.48) fell where the EV moved fast (the dome's 685 s glare made it move; not the cause). Inferred: the run logged no override weights, and 10.48 = 11.2 x 2^-0.095 fits a 2-frame EV step only by assumption; the FAILED line now names the other slot. Now the other slot's whole pair is judged, looks for up to ~250 ms, another white point only under the title's override (weights logged).
- Not fixed: the 663 s long frame (mesh pipeline 11534336... "loaded from its blob" 346 ms on a Recording thread); "Frame rate over 100 ms": 663 s that frame, 5 of 9 1.1-2 s after a ShareX capture.
- Tests: `exposure::tests::a_slot_between_its_ev_and_its_multiplier_is_judged_by_the_frame_before_s_pair`, `dlssfg::tests::a_one_frame_stretch_is_told_once_and_kept_on`, `streamline::tests::dlss_g_s_pacing_information_is_told_by_its_line`, `windowwatch::tests::a_window_over_ours_is_named`.

## 2026-12-14 C3NORT water76: water seen from a room is the outside's beyond the room's pixels, not by one map tile
- The user (c3nort74play): from inside, dark 8-16 px squares over the bay through the door, open or shut; fine outside.
- Measured (06bb, camera in room 673, 531-653 s): `over` 0.81-0.85 of marched rays (45.7M of 56.2M at 562 s); room 129
  (135-196 s) 0.32-0.49. No counter split them by room tile: whether they were closed in is not in the log.
- Inferred (code): with the camera in a room `gi_open_of` closes a surface over the depth buffer on a room's tile, and
  `gi_in_room_px` gives it its one tile (no instance vote); b48d writes no tile without a probe and a frame's tile is the
  last probe's, so stale or mixed tiles (18 x 15 render px) close water rays in: 0.6 of the bed's light or the room's mean.
- Fix: b48d, the camera in a room, puts per facade tile the farthest view depth of a room's pixel, negated (`room_inner_put`;
  the facade's readers see none); 06bb's water beyond it by 0.5 m and 10 % is out of the room (`gi_beyond_room`).
  `over_out` (0x198, was `room_closed_outside`). Test `water_seen_from_a_room_keeps_the_title_s_miss`. Unconfirmed.

## 2026-12-14 C3NORT glass76: TR1's light about a pixel weighed as the title's filter weighs it; no single-sample floor
- The user (c3nort74play): "random particles" on the glass table and all glass, from outside and inside while turning.
- Measured (34992, c3nort74play): glass73's floor (dim stores: tr1_dark_before - tr1_zero_out_before) took 0.4-4.4 % of
  the layer's pixels a 30 s window inside and out (3.1M of 411M at 104 s, 2.2M of 50M at 287 s); fills 0.1-0.3 %;
  tr1_size_differs 0 in every window (the views are the title's half size). 06bb glass_in grew only outside (74-135, 562 s).
- Cause (code, inferred, unmeasured): the title's filter weighs each sample u by 1 / (1 + luma(u) x _327) and its store
  turns the blend back; `nort_now_fill` took the linear mean of the nearest ring with any sample, so one bright sample
  carried it and the floor (store < 1/4 of it) stored that, a fresh set of pixels each frame.
- `nort_now_fill`: the title's weighing, the brightest of 3+ left out, rings added until `least` samples; the floor needs 2.
  Counters: tr1_specks (0x1028: a store over 4x the light about it), tr1_spiked (0x1030: glass73's floor would have made one); tr1_size_differs, tr1_no_history gone.

## 2026-12-14 C3NORT siblings75: 191e's siblings take the distant answer too; who draws the drive is counted
- Asked: replace 191e's siblings (65de, be6c, 804b) so their tiles take the distant answer past the cascades.
- Read (console code, `larp shader-info --disasm`): the title's 25 tile lists (0c02 clears, 9991 words, eae3 counts,
  1b66 args, b8f3 fills); lists 0-3 = 191e, 65de Misc, be6c CascadesCB, 804b MiscCB. All four read table 0 +0x6e0
  behind the same `& 0x2004` gate and blend; Misc (wholly past the cascades) takes it whole. No sibling replaced: past
  cascade 2 the screen shows our distant answer whoever draws the tile; the line is where that answer turns lit.
- Added: `nort_distant_lists` (lightshadows.hlsli) counts the lists once a frame at 0x1100 (`more`, alike in a1b20,
  1782, e8c9); e8c9 counts its rays with a1b20 at 0x1080. Unconfirmed: needs a play (`counters <tag> 0x1100`).
- Checked: lists 4-7 and four PPPC programs carry the same gate and 0x6e0 read; a tile without bit 2 or 13 has no
  distant answer anywhere (Misc past the cascades: lit), `t_misc + t_misc_cb - t_distant` > 0 bounds those.

## 2026-12-13 C3NORT sky-check74: the dome's sectors 32, not 8; the test's fan off the sectors' bounds
- sky74's test fan had its edges exactly on the 8 sectors' bounds, so every bin was seen whole or not at all. A view's rays
  end inside a bin; after a wide turn the only bins seen before and now are such edges, and their part's slope was taken as
  the whole dome's change, at once. Python model of `rc_dome_step` with the fan turned 20 degrees: 8 sectors 1.13 times
  between views (test sky), 1.34 (a sky like 08:00's 2.75x); doubled sky 1.92/1.82. 32 sectors (128 bins, 384 of the 512
  free words): 1.004 / 1.003, doubled 2.001; random look about 1.01-1.03 (8 sectors 1.06-1.15, before sky74 1.16-2.04).
- `rc_dome_step` in two passes of 16 `[loop]` turns of 8 unrolled bins (no 128-arrays in a lane); the test's fan turned
  20 degrees (fails with 8 sectors). First built with an unroll count of 8 on the 128 bins: dxc 1.10 emitted 8 turns and
  no rest (DXIL: 8 bins' loads, 16 exchanges), so only bins 0-7 (south-west, lowest band) counted; a camera that never
  looked there never knew the outside's light and held every frame (11 `rooms_tests::` failed; the sunlit ones looked
  west). The sky74 test now refuses `[unroll(` in the set; the day-ray test doubles the head as it is (the dome's).

## 2026-12-13 C3NORT casc74: cascade 3 is drawn, without the small casters; the march looks close to its start
- Measured, c3nort72play noon (345-436 s): cascade 3 shadowed 0.08-1.5 % of a1b20's rays (cascade 2 >= 17-35 %), 0.4-0.7 %
  of 1782's (>= 49-53 %); at the house (132-254 s) 3.7-19 %, at 08:00 32-46 %. 191e ran no group from 315 to 436 s
  (0x480 dispatches +0, 0-47 a window from 132 s; at 08:00 up to 1067): its indirect args sit beside those of 65de113e23fa4fdd,
  be6ce5d849d51127 and 804b342cb4b9d1e9 (cap62off: +0x20, +0x40, +0x60); inferred, uncounted: those took the drive's tiles.
- cap62off: the atlas is cleared and all four quarters drawn each frame before a1b20 and 191e (254 draws into cascade 3);
  cascade 3 has no empty texel (cascade 2: 18.5 %), houses and trees in it, but 8 kinds of program draw into it against 47
  into cascade 2. Inferred: cars and props cast nothing beyond cascade 2; their noon shadow lies within metres of the ray's
  start, where the march put 3 of 32 points. Not established: why cascade 3 answers near 0 at noon (191e's constants: only
  a view's first 16 bytes are in the ops file). `nort_march`: 12 points over the first 16 m. Test: a car's shadow at noon.

## 2026-12-13 C3NORT sky74: the outside's light a room takes is the sky dome's, not the view's; no settle
- The user (c3nort72play): after fast turns the light on walls took too long to settle; wanted right at once.
- Measured (rooms' cells line, room 289, noon): outside 5612 -> 5184 -> 4320 -> 6716 over 246-262 s, room_light 23.1 -> 22.4 -> 17.5 -> 28.4 with it; 5 s windows with turns 1.17-1.73 max/min room light, 1.10-1.56 outside; still windows 1.01. New `runlog.py light` line `sky74`: 90 % of windows 1.49 (72play), 1.50 (70play), 1.55 (65play).
- Cause (code): `rc_sky_step` took the geometric mean of the rays 06bb cast that frame (the view's), eased 0.2 a frame outside e^0.18; every cell's day part, the day bins and 34fb's day share are per unit of it, so a turn moved the whole room, then it eased.
- `rc_sky_put`/`rc_dome_step`: one pixel in four of 06bb's upward rays into 32 bins of way out (4 equal-area bands x 8 sectors; the day bins' free word); all bins move by the rays' mean of measured - kept of bins in view (at once from 0.03 log2, else that share, at least 0.05), a bin in view steps 0.1 to its own; the light is the mean over all 32 (unmeasured bins at their ring's mean). The room slot's mean takes a change over 2 % at once. RC_BAND gone; 0x1198-0x11a3 free.
- Test `a_room_s_light_does_not_follow_where_the_camera_looks` (east/west 1.55x sky; turns within 5 %; twice the sky twice at once); `unseen_cells_follow_the_outside` by views. Inferred, open: a ring's first look about moves the light once (simulated 0.80 east then west); a pixel class's tint in the title's miss light (06bb bit 28 of t352 x +328) is not taken out.

## 2026-12-13 C3NORT room73: a room's glass and light seen from outside judged as from inside (the facade)
- The user (c3nort72play): from the deck the glass table and terrarium glared, right at once on stepping in. Measured, camera outside (60-100 s) against room 289 inside (105-140 s): room_mean 200-516 against 8-15, room_bounce 0-1518 against 36-71 (light report); b48d day_moved_back / day_moved 0.22-0.32 against 0.5-0.92, a room's ray's stored light about 1760 against 240; 36f0 camera_in 0 and room_tile 15k-22k of 3.6M-4.8M missed cells (tint 0.9 of the sky); aab1 room_sent 0.
- Inferred cause: the camera gates. 06bb gave a room's pane in front of or over the depth buffer the open sky with the camera outside; 36f0/aab1 left a room's cells the sky's or the probes'; b48d's day rays looked up the deck's probes beyond each opening, which from inside are mostly out of view.
- Fix: b48d puts the facade (per tile of 32 x 16, the farthest view depth where its ray to a room's pixel came through an opening of the room; the day bins' free word, emptied with their banks). Beyond it 06bb's panes, aab1's and 36f0's cells are judged as from inside; a window's pane stays the outside's. Outside, 06bb's room rays refuse hits on faces they lie behind; b48d's day rays take their bin as kept inside, no lookup beyond.
- Counters: 06bb room_luma_x1024 (was over_by_light), room_rays and glass_in at 0xdd0 (were reflected_tested/old; room_rays the rays the room closes in, `gi_room_in`: no pane or water left the outside's, whose sky would read as the room's); 36f0 judged_in (was camera_in); b48d's check day_kept <= day_moved dropped. Test: `a_room_s_glass_seen_from_outside_is_judged_from_inside`; aab1's list test extended.

## 2026-12-13 C3NORT fg73: one frame a present comes out of independent flip; DLSS-G kept on there, the windows over ours named
- c3nort72play (measured): 37 WARN in 16 episodes (tries 1/2/3: 16/12/9); each first stretch had "FC feedback: 1" in it (15) or 1.3 s before (1); 21 of 28 off/on tries showed one frame again, each after 2.05-3.6 s held off (`gap_before_ms`); "Frame rate over 100 ms" (5) fell in no stretch.
- "FC feedback: n" is `NvAPI_D3D12_SetFlipConfig`'s `flipConfigFeedbackMask`; 1 = `NVAPI_FLIP_CONFIG_FEEDBACK_NO_IFLIP` (Streamline's `nvapi.h`; sl.dlss_g `FUN_18005f130`: warned at the first bad answer after 30 good, "Achieved 'good' FC feedback state", an information, at the 30th good after it).
- errors71's "a present over 100 ms after every switch-off" was ours: `fgsettle` kept no time while open, so the first present after a switch-off was timed from the gate's opening (25 of 25 held lines `over_100_ms=1`). `Clock::close` now times it from the switch-off's present.
- `dlssfg::stuck_step`: out of independent flip (`streamline::no_iflip_for`) DLSS-G stays on (WARN "kept on until they are"); switched off only after 90 one-frame presents in it. Each flip feedback, "good" again (INFO, with the spell's ms) and each long stretch's end name the windows over ours (`windowwatch::over_ours`: foreground, overlapping uncloaked windows by process and class, monitor cover).
- Inferred, open: what composes the window (an overlay, a screenshot tool's notice?). Tests: `fgsettle::tests::the_present_after_a_switch_off_is_timed_from_it`, `dlssfg::tests::a_one_frame_stretch_out_of_independent_flip_stays_on`, `streamline::tests::independent_flip_is_lost_from_a_bad_answer_to_the_next_good_state`, `windowwatch::tests::a_window_over_ours_is_named`.

## 2026-12-13 C3NORT glass73: TR1's fill by the title's half size; a dim store takes this frame's light; no halved history
- The user (c3nort72play): from inside, dark 8-16 px squares over the bay seen through windows (blinds' edges always,
  the middle as the camera pitches). Measured (34992, camera in room 289, 170-465 and 500-720 s): `tr1_zero_out_after`
  / `tr1_pixels` 0.001-0.012, after / before 0.68-0.91 (glass71's aim <= 0.3); 0.53-0.54 in the last two (outside).
  The fill failed most where c3nort65play's (upscaler off) left 0.19-0.28; 70play and 72play ran DLSS 67 % (fg68).
- Cause (code, inferred): `nort_now_fill` placed its rings by the light view's own size; the title reads its half-size
  views by its constants' half size (_129, _130); views outsizing the frame put the rings elsewhere. Also the moved
  fill halved the history and the title's 0.98 weight held such a block dark; dim stores were never counted.
- tr1fill.hlsli: rings by the title's half size; `NORT_TR1_DECAY` 1; `nort_floor`: a lit store under 1/4 of this frame's
  light's luma takes it. Counters: `tr1_dark_before` (0x1008), `tr1_size_differs` (0x1028) replace the samples' sums.

## 2026-12-13 C3NORT shadow73: every distant ray the cascades leave lit is marched; a far step's swept depth is the caster's
- The user (c3nort72play): driving, the sun's shadows end at the same distance as before shadow71. Measured, the shadowed
  share per band (casc_hits - c3_shaded bounds cascade 2's): a1b20 at 08:00 (747-808 s) cascade 2 >= 46-58 %, 3 32-46 %,
  past 3 (march) 4-8 %; 1782 at noon (345-436 s) cascade 2 >= 49-53 %, 3 0.4-0.7 %, past 3 2-4 %. The line is where 3 or
  the march takes over. Inferred: cascade 3 holds no small caster (noon: nothing), the march came in only from 0.36 of it,
  and its 10 m cap on a step's depth stepped over hills and blocks its 50-100 m far steps entered.
- `lightshadows.hlsli`: cascades first, then the march for every lit ray (32 points); thickness 1 m + 5 % + the depth swept away from the camera.
  Sums renamed: c2_rays c3_rays out_rays c2_shaded c3_shaded out_shaded c3_empty march_hits. Test extended.
- Next drive by day: the three shares without a break (each >= half the one before); `c3_empty/c3_rays` near 1 at noon
  says the title draws cascade 3 empty. Unconfirmed.

## 2026-12-13 C3NORT settle73: a pixel a turn shows takes this frame's mean of its surface, not one frame of the probes
- The user (c3nort72play): after a fast turn the light on walls and floors settles over a moment; wanted right at once.
- Code: 34fb stores a pixel of no history (its place off the last screen: the strip a turn shows) as its new light came,
  N 1, then 1/N; none of it was seeded or counted (resolve_young is the on-screen branch only). Measured: young pixels'
  light lay 0.14-0.25 off their neighbours' mean by window (resolve_seed_off / seeded); turn71's far share 0.48-0.66.
- `nort_now`: such a pixel and a young one (N <= 14, any hour, camera in a room, room tile) take this frame's mean of
  their own and >= 4 places 16-128 px off in 8 ways (depth 10 %, normal 0.9, material bits 0x47); the seed's history
  mean held within 1.25 of it. 0x478/0x638 now `resolve_unsettled`, `resolve_now` (were turn71's far pair).
- Test `a_pixel_without_history_takes_this_frame_s_mean_of_its_surface`. Next play, fast turns indoors: now / unsettled
  >= 0.9, unsettled - young > 0 (neither shows the settle); seed_off now compares with the surface mean. Unconfirmed.

## 2026-12-13 C3NORT refl72: a room's floor by its instance this frame; water over its bed takes the title's miss
- Floor (code, floor71's checker): 06bb's room came from b48d's map, a frame late: the band Jason uncovered read his tile
  (outside) and could take the sky. 06bb's t243 is now the title's instance picture (b48d's table 4 +0xbe0, this frame;
  its 7 inputs were taken, t243 was the unread two-frame bounce): `gi_in_room_px` takes the map's word over 25 places of
  the same instance that showed the same surface last frame (t245), else the tile. No buffer input: `nort_rooms` stays b48d's.
- Water (`l71/water-design.md`, measured there): `gi_over_depth` (3 x 3 nearest), `gi_open_of`: over the bed it is open.
  `GI_REFINE` 3 halvings of a far step's hit (islands smeared up). Counters `over`, `over_by_light`, `tile_overruled`;
  `uncovered_sky` leaves out water (its bed's last depth made every water miss one: refl-check).
- Tests `a_pixel_s_room_is_its_instance_s`, `a_surface_over_the_depth_takes_the_title_s_miss`, `a_far_hit_is_refined_by_halving`.
  Next play, deck: `uncovered_sky` / misses near the inside level, `tile_overruled` > 0; bay: `over` / rays >= 0.5, closed < 0.03.

## 2026-12-13 C3NORT room72: a room seen from outside takes the room's light, not the house front's
- Measured (c3nort70play, before the store scale): camera outside (60-125 s) room_mean 517-1377, room_bounce 767-2178;
  in room 97 2-30 and 32-72. b48d, stored per room ray, 70-101 s (scale 0.0039): day rays 1.94, fills 0.98, hits 0.12
  (64/32/4 %); 162-192 s inside 0.28, 0.05, 0.01 (~0.0095). Outside 65 % of day rays from the probes beyond, inside 8 %.
- Cause (code, inferred): from outside a room's rays run behind the house front; the march met its sunlit face; the
  view's mean took those hits and the sky; cells learnt only inside, so the fills took that mean (outside's light).
- `rc_hit`: a hit on a face its pixel lies behind is none (room's cell or mean); the mean takes hits on rooms'
  surfaces only (no sky); `rc_learns`: outside, rooms' pixels but a portal's teach the cells. `room_behind` at 0x80.
- Test: `a_room_seen_from_outside_takes_the_light_it_takes_inside` (30 before, 0.3 inside). Day rays unchanged: 497 of
  the outside's 777 decoded a room ray, so room_bounce outside stays some 14x inside's until they are (room-check).

## 2026-12-13 C3NORT lamps72: lamps and local lights cast shadows with ray tracing off; a receiver does not shadow itself
- Cause (code): the five CS_TraceShadowRays files' march never ran (the depth's signs until shadow71, then held off by
  `NORT_LIGHT_MARCH`): every lamp ray a miss. c3nort70play has no count of them; cap62off/on (noon) no dispatch.
- The march takes the title's ray as is (07c9: origin 1-5 cm off along the normal, t max to the light's sample point
  less its radius), 16 points to a tenth short of the light. New: a hidden point whose depth lies on the receiver's
  own plane (raw depth affine around the origin's pixel, read once, at the first hidden point) is no hit; without it a
  grazing ray over a floor hit within a pixel of its origin (card test, 64 px). Define removed.
- Counters: afeea's block 0x1140 (no ray in c3nort70play), declared alike by the five; the set takes such a block as
  shared. Test: `a_lamp_s_ray_is_shadowed_by_what_stands_between_only`. Next play, at night indoors: `hits` / `marched`
  > 0, `hits_at_origin` / `hits` < 0.1. Unconfirmed.

## 2026-12-13 C3NORT glass71: a miss on a pane reprojects at the pane; the fill reaches 8 half texels, not 32
- Picture 19 (c3nort70play): bright and dark 16 x 16 blocks on the glass door. Measured: room 97 130-255 s
  `tr1_zero_out_after` / before 0.72-0.84; `tr1_miss_samples` / `tr1_pixels` 2.3-2.9; cap62off (the phone indoors at noon, not
  the door): 94 % of the layer's half-size distances -1 (miss), 0.02 % above 0; cap62on 39 % and 57 %, 53 % unlit.
- Cause (inferred from 34992's code): history reprojects at the four samples' shortest distance + the pane, a miss
  10000, so off the place was the far scene's; moving, it left the pane, the +96 mask rejected whole blocks, and
  glass69's rings up to 32 carried one far light over them. Now `nort_miss_t`: 0 for a pane >= 1 m off (10000 nearer,
  the held phone); rings 1-8. `tr1_no_history` now counts every layer pixel. Test: `an_empty_alpha_sample_takes_this_frame_s_light`.
- Risk (inferred): glass 1 m or more off that moves with the camera (the player's car driving) now reprojects as if
  still; watch `tr1_zero_out_before` / `tr1_pixels` driving (c3nort70play 314-650 s, outdoors: 0.001-0.006).

## 2026-12-13 C3NORT errors71: no host copy reads a taken buffer; asks of gone buffers do not hold a take; the one-frame WARN says its stretch
- c3nort70play 116 s ERROR (measured): `shadow.rs` `copy` read 0x15c7ea140+89644 of the window 0x15c400000 over seven taken buffers. Cause (inferred): `Batch::add` joins a submission's asks of a window into one span. `Shadow::copy` now copies `regions::outside_taken` only.
- 2 WARN "taken under a window ... may not have run" (530, 623 s, measured): every ask in flight was `draw.rs` `heap_pass` after the let-go of that very range, in its frame, 2 and 6 frames before the take. `judge_take_gone`: such asks, at most `ASK_FLIGHT_FRAMES` after the let-go, give INFO `taken_after_gone_asks`. The title frees the memory through `gbuf_release_parts` from the present's 8-slot ring (`FUN_1424846d0`).
- 18 WARN "one frame a present" (measured): 7 of 8 episodes began within about 3 s of "FC feedback: 1", one after "Frame rate over 100 ms". After every switch-off a present took over 100 ms. The cause is open: the WARN now carries the stretch's presents by kind, gaps, and Streamline's pacing warnings before and in it (`streamline::pacing`).
- Tests: `regions::errors71_tests`, `shadow::c3errors_tests::asks_of_gone_buffers_do_not_keep_a_take_in_flight`, `streamline::tests::pacing_warnings_are_told_apart`, `dlssfg::tests::a_one_frame_stretch_adds_up`.

## 2026-12-13 C3NORT phone71: a screen is backlit: the picture shows it as at noon at any hour
- Pictures 22, 23 (c3nort70play): the phone at 00:00 by lamps dimmer than at 12:00. Measured: room 513 88.5 at 12:00
  (EV -7.34), 0.012 at 00:00 (EV -0.66); lm_floor_after / lm_floor_before 0.55 (192-222 s), 0.24 (680-711 s).
- Cause: the picture shows weight x 2^EV (6a62's exposure e is the 1 x 1 texture at table 0 +3136, x = 2^y, y the EV:
  cap62off 0.01658 = 2^-5.914); the weight follows the room, the exposure stops at EV ~0: night 0.39 of noon (inferred).
- lightmix.hlsli `nort_lm_backlit` at both lists' weight: within 3 m of the camera (camera-relative place: record +0
  plus table 1 +256 +192), or in a room, at least W(K x 88, 2^-7.335) x 2^-7.335 / 2^EV (K the branch's, as the lift's),
  at most 2.2. lm_amb_zero and lm_fading became lm_near and lm_backlit; lm_floor_after counts only emitters at the floor
  before too. Next play, phone out at night: lm_backlit / lm_adaptive near 1, floor_after 0.

## 2026-12-13 C3NORT shadow71: the distant march runs (the depth's signs); it comes in before cascade 3 fades
- Pictures 20, 21 (c3nort70play, day drive): a line at a fixed distance past which shadows end. Measured: a1b20 march_hits
  0 of 479,776,888 rays (outside 111,526,128), 1782 0 of 201,916,096, e8c9 0 of 28,564,345: no march ever hit.
- Cause (code): the depth is reversed (sky 0), so b8 < 0 and b12 + 1 - d < 0 (07c9 `_958` > 0 as is, a1b20 its |.|); the
  march asked `near_ > 0` and den > 0, so `c.ok` was false and it returned at once. Shadows ended at cascade 3's fade.
- lightshadows.hlsli: lin = |b8 / (d1 - |d|)|, near |b8| / max(|b12|, |d1|); the march's weight over 0.36-0.42 of cascade
  3 (191e's order: distant in, then the cascades' fade 0.42-0.48). The local lights' march stays a miss (`NORT_LIGHT_MARCH`).
- Counters (same block): screen3 is `c3_shaded` (added last), march_hits only rays outside the cascades. Unconfirmed until
  a day drive shows march_hits / outside > 0.05, at least half c3_shaded / in_c3, and no line.

## 2026-12-13 C3NORT turn71: a fast turn's wall patches: the seed's far rings only behind him
- The user (c3nort70play, day, room 97/513): after a fast mouse turn blotchy lighter patches of a few hundred px on the
  walls, an even darker wall once settled. Code: ghost59's rings of 256/512 px seeded any young pixel whose 16-128 gave
  none, by depth within 10 % alone: a wall the turn shows (history's place off the screen, or refused as the camera moved)
  took another surface's light (window side, sunlit floor) for 14/15 of its first frame, held at 1/15 a frame. Inferred:
  the run has no turn split (seeded/young 0.34-0.99, seed_off 0.15-0.22 by window); b48d's fills, hits and days alike.
- 34fb nort_seed: 256/512 only where the last frame hid the pixel's place behind something nearer (its last depth there
  under 0.9 of its own: him); else its new light as it came. Counters resolve_far_refused, resolve_far_share_x1024 at
  0x478/0x638 replace ghost58's strip pairs. Next play, fast turns by day: refused > 0, share / refused over 0.55
  confirms (noise alone 0.50-0.52); under 0.45 the raw new light was the brighter: the fix is wrong-way, look at b48d.

## 2026-12-13 C3NORT floor71: a room's floor seen from the deck reflects the room, not the sky where he just stood
- The user's video (day, camera on the deck): bright grainy streaks on the room's floor in the pixels he just uncovered;
  gone a few steps inside. Cause (code): 06bb's `gi_in_room_tile` closed a room's surface in only with the camera in a
  room; outside, the test by light decided, and `gi_guide` (room off) gave a just-uncovered pixel his light (outdoor),
  so it opened to the sky's miss light, raw where the title's denoiser has no history. Measured (c3nort70play): every
  window with the camera outside has `room_closed` 0 (70-131 s, 314-650 s) while the meter shows rooms' surfaces.
- Fix: the tile decides wherever the camera is (1 m rule only in a room; a pane in front, `gi_front`, by the camera's as
  before: shop windows); 06bb's guide never takes another surface's light (beside on its plane, else none); a room's
  surface with none takes the room's mean. Counters `room_closed_outside`, `uncovered_sky` (were `_luma`/`_bounce_x1024`).
- Next play, deck into a lit room: `room_closed_outside` > 0, `uncovered_sky` / misses as low as inside. Unconfirmed.

## 2026-12-13 C3NORT fg68: frame generation brings the layer's upscaler; the gate says what holds it; Reflex renumbering ends
- Cause (c3nort65play, measured): `upscaler=off`, so the title ran its own TAA2 and made no FidelityFX dispatch. Frame generation takes its inputs only from the layer's answer to that dispatch (`dlssfg::dispatched`), so the steady-frames gate never opened (asked at 394 s, nothing to 1088 s), and nothing logged why.
- A: while frame generation is asked for, `dlss.rs` `upscaler_for` answers the title's own with DLSS, else FSR, at `upscaler_mode`, by the frame reset. Switched off, the title's own comes back by the same reset. settings.ini is untouched, and the menu texts say so.
- B: `fgsettle::say_held` logs every 10 s while frame generation is asked and the gate is shut: the presents by kind (no_inputs, pipelines_being_made, over_100_ms, kept; they add up) and the upscaler answering. It reads that upscaler without fixing it (`in_use_said`).
- C: `reflex.rs` `renumber`: an out-of-order present carries last + 1, and the counter moves past the frames in flight (`IN_FLIGHT` 6). Until now it took the counter's next number, and every later present was renumbered (34,400 in c3nort65play).
- Tests: `dlss::tests::frame_generation_brings_the_layers_upscaler`, `frame_generation_off_gives_the_settings_choice_back`, `fgsettle::tests::held_presents_add_up_by_kind`, `reflex::tests::renumbering_ends_with_the_frames_in_flight`. Unconfirmed until a play shows the `for_frame_generation=true` line, the FidelityFX context and "frames are steady".

## 2026-12-13 C3NORT shadow70: the distant sun shadow takes the title's cascades before the march (the red line)
- With ray tracing off the sun's shadows ended at a fixed distance. Code: 191e takes cascade 3 only where word 140 is
  not 3 and multiplies by the distant trace past 0.36 of cascades 0-2, exactly the pixels a1b2/1782/e8c9/afee trace;
  the screen march finds little there. Captures cap62on/off: cascade 3 drawn in both, before the shadow list.
- lightshadows.hlsli `NORT_DISTANT_CASCADE`: cascade 2 where it holds the ray's end, else 3 (191e's atlas at t240, the
  program's own constants at table 5 +0x180), shadowed with chance 1 - lit; the march past cascade 3, blended in over
  its fade 0.42-0.48; night or no atlas: the march. Counters 0x1080-0x117f (8 sums a file; adds in the sums' order).
- COUNTS_BYTES 0x1180: the cells' head 0x1180, hold 0x11b4, kept lift 0x11b8, cells 0x11c0, day bins 0x411c0
  (STATE_BYTES 0x4b1c0); 34fb's loads and the tests' pins with them. Unconfirmed until a day drive shows screen3,
  in_c3 and casc_hits and no line.

## 2026-12-13 C3NORT glass69: TR1's black stores beside a moving frame take this frame's light, not the history's place
- Pictures 17, 18 (c3nort65play, off): dark blocks of about 16 render px beside the glass door's frame bars, moving.
  34992's counters (30 s lines, 528-1078 s): 2.26-2.93 of 4 gathered samples per layer pixel are misses with no light;
  before / pixels 0.002-0.008; after / before 0.017-0.60 (0.186-0.284 in the last three windows); checks passed.
- Code (inferred): the title rejects its history per 16 x 16 block of last frame's layers (table +96); a miss
  reprojects at 10000, so glass beside a moving bar loses its history in 16-px steps; phone63's fill read the history
  at the pixel's own place (the bar's 0), which stays on the screen as the scene moves: the trails.
- tr1fill.hlsli `nort_fill`: this frame's half-size light of the same pane (10 % in depth) on the nearest ring of
  1-32 texels x +704 words 0 and 1 (the filter's and the store's scale), else the reprojected history, halved. Counters
  tr1_fill_now (was tr1_history_fill), tr1_fill_history at 0x1038; after + now + history = before.

## 2026-12-13 C3NORT phone67: the phone's screen takes the room's light at any hour (lamps at night)
- The user: at 19:00 indoors with lamps on the screen went back to the game's dim value. phone65-66's lift was day x
  room luma, and night (day's share < 0.01, a factor copied from 34fb's seed gate, no reason of its own) faded it.
- The room's light is the room's at any hour: the cells take the lit picture (t240, lamps included) as day x outside
  + lamp, and rc_take's mean uses this frame's outside light (c3nort65play room 225: 3.0 at 12:00, 0.024-0.08 at 19:00).
- lightmix.hlsli: lift = room luma (K 1 cache, pi SH), no day factor or night fade; hold and outdoor fade stay. A
  noon-learnt room does not lift to daylight at night: the day part follows the outside, the lamp part keeps < 0.25
  (unseen_cells_follow_the_outside, lamps_by_day_...); the view's mean (< 6 cells) catches up in about 1 s (inferred).
- Next play, indoors at 19:00 with lamps, phone out: lm_raised / lm_adaptive near 1, lm_floor_after / lm_floor_before
  < 0.01; outdoors lm_raised 0 after the 60-frame fade.

## 2026-12-13 C3NORT phone66: the phone's screen keeps its lift (no black flicker)
- c3nort65play: the phone bright by day but flickering black; lm_floor_after / lm_floor_before 0.034, 0.010, 0.004
  by day in room 225 (frames whose own lift failed), 0.48 / 0.32 at 194-254 s (outside's light 0.025, clock 19:00).
- lightmix.hlsli keeps the lift (day x room luma) at u252 0x10b8 (free in the cells' head), stamped with group 0's room
  slot frame (b48d's bind) by 6a62's first group. A frame without its own (unknown room or sky, no room light) takes it
  120 frames, then it fades over 60; known outdoors or at night (known sky) it fades over 60 at once. The far-jump bit
  no longer stops the lift. Nothing kept: the title's. Counters lm_held, lm_fading replace lm_*_lit_x1024 (0 all run).
- Next play, phone out indoors by day: lm_floor_after / lm_floor_before < 0.01, lm_held > 0 where frames lose it.

## 2026-12-13 C3NORT phone65: an adaptive emitter by day in a room takes the room's light (the phone's screen)
- cap62off/on: the phone's draw 909d7b7af414d9e0 multiplies its emissive by the palette 6a62009bc6a4146e writes; an
  adaptive emitter weighs base x max(0.0002, 2.2 x t(L)), L the ambient luma (cache x 1/pi, or b957's SH); off, a
  room's cache holds about no light: the floor, 0.17 against 51.8 (302x).
- New file from the run's translation (Cache\shaders f7\0abaf623..., PSV0 equal): by day with the camera in a room L
  becomes max(L, K x day x the room's luma) (lightmix.hlsli; K pi on the SH's branch, 1 on the cache's, from the
  units of b48d's miss light and 34fb's store scale: inferred; only the picture against rays on checks it). Else
  the title's, bit for bit. Counters lm_* at 0x1040: COUNTS_BYTES 0x1080; cells' head 0x1080, cells 0x10c0.
- Next play, phone out indoors by day: lm_raised / lm_adaptive > 0 (0 outdoors, at night); lm_floor_after /
  lm_floor_before <= 0.5.

## 2026-12-13 C3NORT phone63: the phone's glass takes its history where TR1 would store black
- cap61 (frame 7345, off): the glass a5d8 adds 34992f2b65a789a5's packed light (0x1340), 0 at all 296 specks.
- The brief's cause (`!(0 < _1257)`) cannot fire for a pixel with a layer: _1257 adds the layer's depth; a word
  0xFFFFFFFF is distance 0 there, a negative distance 10000. The zeros come from the blend: no sample with light
  (b795's give-up: distance 0, light 0; d2b1 class 0; 06bb's misses, -1) and no or a black history (inferred).
- New file from the run's translation (Cache\shaders entry, PSV0 two bytes off the offline one): where a layer pixel
  would store black it stores the lit 3 x 3 mean of its history, decoded and scaled (tr1fill.hlsli). Counters
  tr1_* at 0x1000: COUNTS_BYTES 0x1040, the rooms' cells' head moved to 0x1040, cells 0x1080, day bins 0x41080.
- Next play, phone out indoors by day: tr1_zero_out_after / tr1_pixels near 0 with tr1_zero_out_before > 0.

## 2026-12-13 C3NORT phone60: see-through cells within 1 m of the camera in a room take the room's light
- The user's pair (pictures 13, 14): the phone indoors at noon is dark with black specks with ray tracing off,
  readable with it on. The phone's glass is a see-through surface: with it on its gather ray hits the room; off,
  36f0 removed its cells (light 0 in CS_ShadeAlpha, label_10E44) or dimmed them to 1/31 of the sky's.
- Now (always on): a missed cell within NORT_NEAR_ROOM (1 m) before a surface is in the camera's room whatever its
  tile, and takes its own bounce light, else the light beside it, over the sky's (gi.hlsli nort_near_tint, the
  off-tile formula). aab1 sends such cells to 36f0's list; 06bb's gi_in_room_tile counts them. Counters near,
  near_own, near_t_x1024 (36f0). A run must show near > 0, near_own/near >= 0.95, the screen readable.

## 2026-12-13 C3NORT ghost59: the day light steadied at its source (b48d D1/D2); the seed through quick turns
- c3nort59play (pictures 11, 12): copies only on quick turns; blotchy glow on Jason's tank top. Captures: the new light
  swings 0.10-0.23 (16-24 px) and 0.17-0.35 (100-200 px) frame to frame by day; Jason (title class 1) never settles.
- D1: a day ray takes its cone's share of the opening (no yes/no flip at edges). D2: the outside's light a day ray
  looks up is kept per opening x 16 directions (roomcells.hlsli rc_day_*, state 0x41040-0x4b03f), per unit of the
  outside's light, EMA as the cells; reset on a new opening or a far cut. Counters day_edge, day_kept, day_kept_off.
- Seed: far cuts (> 4 m, openings.rs FAR) alone stop it; places of 1 frame count; of the pixel's title class; rings
  256/512 where 16-128 give none. Phone: exposure line in every play (EV's held seconds); its dark screen open.
- A run must show: day_kept/day_moved high by day, resolve_seed_off/seeded from 0.22 to <= 0.10, across/pairs to 0.50.

## 2026-12-13 C3NORT blocks58: glass blocks over the sky; aab1 keeps a cell with the sky behind it
- The user's 7.webp (night, room 129, glass door): blocks of the room map's 128 x 64 tiles, only over the sky through
  the pane. b48d writes no tile without a probe, so tiles over the sky keep stale room bits; aab1 then sends their -2
  cells to 36f0, which gives a cell before the sky the open sky at full tint. Inferred from the code; 06bb not_marched 0.
- aab1 reads the scene's depth (t241, else t242, as 36f0) and keeps -2 where it is 0 (`room_sky` at 0x760, was `other`).
- A run must show: aab1's t241/t242 lines bound; `room_sky` > 0 indoors with sky through glass, 0 outdoors; 36f0's
  inside and kept-sky counts fall; no blocks over the sky when the camera moves.

## 2026-12-13 C3NORT ghost58: the seed's prior by the pixel's age; a cut, not the outside's light, stops it
- c3nort58play/58play2 and the user's 6.png (08:00): a pale outline kept. The copies are 34fb's per-pixel age contours
  (block sd 0.18-0.33 over 16 px, 0.04-0.13 over 256), not a frame-wide error; ghost57 left 1/(4N) of the first frame's
  light, and holds after jumps of the outside's light left 13-27 % of young pixels unseeded (58play2).
- Prior = day x (most/N - 1): by full day a young pixel's new light enters at 1/most, as a settled pixel's. The seed
  stops only on a camera's jump or an unknown sky (bit 1 of b48d's hold word). Toy model k-steps 0.003-0.009 (57: 0.019-0.048).
- `resolve_seed_off_x1024` grows (my "falls" was runlog grep cutting lines). New: `resolve_pairs`, `_across_above` (0x478/0x638).
- A run must show: by day seeded/young >= 0.95 with <= 1 cut a window; across_above / pairs <= 0.53 (57: 0.56-0.62); at
  19:00 and night seeded 0; a day F7 capture k1 <= 0.02.

## 2026-12-12 C3NORT ghost57: the shadow images behind Jason found in 34fb; young pixels seeded by day
- The user's F7 captures (c3nort57play: 4188/4735 OFF, 5075 ON): copies of his outline on bright walls lie on 34fb's
  frames contours, first in its output (contour/mid 1.40/1.66/1.25; depth, albedo, 1171/3811 flat), OFF too. Each
  strip he uncovers keeps its first frame's new light at 1/N; by day it swings 9-15 % a frame (the k = 1 steps).
- `nort_cap` replaced by `nort_seed`: by day (prior 3 x day share; none at 19:00, sky 0.12-0.15, nor while b48d's hold
  word says a cut), a growing or reset pixel of N <= 14 takes (3 x mean + new) / 4, mean the N-weighted history of the
  places 16-128 px beside it with N >= 2. Modelled on the captures: k = 1 steps 0.034-0.046; a soft 7-9 % band follows.
- A run must show: by day `resolve_seeded` / `resolve_young` >= 0.95, `resolve_seed_off_x1024` / seeded 100-135; at
  19:00 seeded 0 with young > 0; a day F7 capture k1 <= 0.045, k2-k6 <= 0.03 (floor 0.013). Dusk (sky 4-40): no run yet.
- Not done: 34fb's new light (placed f67, s1+120) has no raw in a capture; b48d's near-Jason halo (5075).

## 2026-12-12 C3NORT: frame capture without diagnostics (the capture build)
- A feature `capture` (diagnostics includes it) carries F7, `frame-<n>-ops.txt`, target dumps and cells;
  `probes\Build.ps1 -Capture` builds release code with it (`--profile capture`), the rest of diagnostics off.
- Outside a captured frame a command asks `capture::armed` (a load or two); the key's line is at info.
- Left to diagnostics: draw bytes, the black-frame probe, the lines of dropped draws, barriers, waits and
  the title's region copies (replay.md "The capture build").
- Why: the diagnostics build ran 4.2 fps in the world (c3nort54off; release 32.9): with DRED on (Run.ps1)
  it writes every draw's op text, and its content checks hash title memory each frame. The capture build
  ran 43 fps (c3nort55off). Scripted keys can count from the load (`VICTORY_KEYS_FROM=load`).
- The trail runs c3nort55off/56off showed no trail (young/settled 0.81-1.30); 34fb's `nort_cap` held 17 %
  of young light at noon and at 19:00 alike: not trail-specific, still unconfirmed.

## 2026-12-12 C3TAKES: window asks before a take name their caller and order

- c3ready1's one WARN kind, "a buffer is taken under a window ... asked for its bytes in frames
  whose lists may not have run", 7 times: each ask was exactly a buffer let go in its frame, and
  every line named `host.rs` `buffer_copy_watched` as the asker, so no run could say whether a
  draw read it or a view was made again. The lookups pass their caller on now, let-gos are
  numbered and the asks ordered against them ([card-memory.md](../topics/card-memory.md)
  "Windows asked before a take"). Measurement only; no fix until a run names the asker.

## 2026-12-11 C3NORT ghost53: the resolve holds a young pixel to its settled neighbours (noon trail candidate)
- Refuted from the code: the bent cones (1171, 3811) are made each frame from depth and normals, no ray input, no history.
- Measured (c3nort50off, 164-194 s): 97 % of b48d's room fills take a cell (no own light, no test); refused hits 72 and
  test-2 rays 1,184 a frame of 138,600 (the tests run in even windows only: at most twice that while they run). b48d's
  own substitutions for a surface just uncovered are too few for 2-5 times.
- 34fb with its flag: a pixel of 6 frames or fewer, below its class's most, takes its new light at most 1.25 times the
  brightest history 16-128 px beside it (depth within 0.1, 8 frames on). Counted at 0xde0 (`resolve_held*`,
  `resolve_kept*`), where b48d's young count was (retired). A cause after 34fb it cannot touch. Candidate; not yet run.

## 2026-12-11 C3NORT ghost51: one lookup for every day ray, the resolve in linear light (noon trail candidates)
- The user's picture during c3nort50off (kitchen, noon): nested outlines behind Jason, the place just left brightest and
  grainy, darker step by step. First seen in c3nort48off; no earlier noon run with ray tracing off had him walking
  (47off: the idle camera), so whether it came with noon48 is not known.
- Measured (c3nort50off, b48d's counters, camera in room 225): moved day rays 0.08-0.63 stored, kept ones 3.5-12.6; the
  kept rays, about 1 in 1,100, carried 22-28 % of the room's light in the 112 s and 143 s lines (fireflies). Inferred
  (dxc_xs of da2f): cells the camera does not face are not asked for, so beyond such an opening no probe stands.
- Now every day ray takes one lookup; where the probes beyond give nothing, the second try is the pixel's first-try point.
- 34fb (the resolve) in the set: with its t245 bound, the camera in a room and a room's tile, it blends linearly, not in
  square roots above 1 (a model: 0.60-0.86 of the mean settled at noon). Candidates; not yet run.

## 2026-12-11 C3NORT ghost49: the last frame's light only of the same surface, ray tracing off (a candidate)
- The user, run c3nort48off: ghosting on Jason while moving, "Trail behind him". Stills 6 s apart cannot show it.
- From the code: our reads of the last frame's light had no test of what stood there then; the title's own screen trace
  cb6adcc6da2613ff has one (1/16 of the depth). t243 is the texture 34fb51b8a0312e82 last read, not the one it wrote.
- The march, the cells and the fills of a room's pixel now test against the last frame's depth (t245) and take the same
  plane's light beside it, the bounce light comes from the history's other texture (t246, `pair`).
- The stills' strips are brighter than floor and figure (6-29 %): old light of him would darken them; not the trail's fix:
  it stayed in c3nort50off (the user's picture; whether these inputs were on then is not known).
- `young_luma` over `young_beside_luma` (c3nort50off 0.41-0.82): just uncovered (`gi_guide`: same surface, 1-2 frames,
  12 or more beside on its plane) darker than settled, against 34fb's square roots; unexplained (t246, t247 one frame's?).
  Left out: reflections' hit distance and motion, march hits' moving signal, the sky at the march's end. Not run-confirmed.

## 2026-12-11 C3READY: LarpCeption's ready-first recording and job workers at normal, measured
- Read at a521335 ([dropit-ports.md](../topics/dropit-ports.md) "From LarpCeption"). Cuts `ready`, `level`;
  the crash recorder off unless asked for. Their storage workers below normal are left out.
- An item's counter is a broadcast a job sets (`FUN_1400317f0`), not one item's permit: a rule built on
  the latter would have kept the heaviest lists back; caught by its own tests.
- Taking ahead only with 4 or more of the 11 shared 256 KiB command segments left: one late item could
  otherwise wait for segments the earlier ones give back only when submitted.
- c3ready1 (states every 5 s, `Run-Bench -Windows`, `runlog.py windows`): `level` -1.75 +-0.96 ms,
  `ready` +0.12 on top (+-1.5 by shuffling the labels). The recording's wait fell 7 ms, the frame did not.
  `level` is on by default (the user), `ready` off.

## 2026-12-11 DropItLikeItsHot read for frame-time ports (nothing ported)
- Its 1.3.2 (2409bb1) and commits read against our main; the list: [dropit-ports.md](../topics/dropit-ports.md).
- First: the heap pass ahead of the frame, small copies from standing heaps, the fed heap written in place,
  the heaviest recording items first, and the thread set, raised priorities included (the user).
- The title's own code (`FUN_1443c38a0`) lets items that wait on nothing be queued in another order.
- c3beat1 read again: with `long+pace` lighting ends the span alone for 1.1 ms (8.3 without, c3paths1), the
  submit thread is as long as the span; 530 heap passes of 16 ms or more in 4.5 min, half of it making copies.

## 2026-12-11 C3NORT: a room's light kept by cells in the world (`roomcells.hlsli`), ray tracing off
- Cause: the one mean of the view's own rays followed the view: 0.022 to 3.5 in one room at 19:00 over the idle camera's
  cuts (c3nort45off), 190 to 460 at noon (46off).
- A model of a room refused: the first design's drop rule (units with the exposure in them), means of logarithms, walks by
  fixed steps (5 times too bright at a lamp), a ray taking the cell it leaves (0.42-1.97 of true by view).
- c3nort47off: evening and night near ray tracing's pictures; over cuts at 00:00 1.6 times, at 19:00 9 (a lamp counts
  once seen); cells seen again within 1.25 times: 104 of 413 (0.8 was asked). Its first seconds of noon had no daylight.
- Confirmed there: the dark room whitened the windows (same view: EV -2.7 to -6.0, white 4.6 to 1.3 % as daylight came).
- c3nort47on (the meter with rays): noon's room 22 of bounce light against 26 off, EV -5.97 against -6.02.

## 2026-12-11 C3NORT: daylight into rooms with ray tracing off: the title's own portals as openings
- Measured (c3nort45off, noon): 91.9 % of 84.7 M room rays filled, at 0.098 against 15.0 outside; the mean 594 to 0.7 in
  about 8 s. Correction: it does not settle at what the lamps sustain; noon's is 25-38 times 19:00's, the same lamps.
- Correction: indoors 191ecaed66eea3b1 is bound and gets no groups, so the cascades' constants were never copied and the
  marched probes held pure sky. b48d copies them now where 191e does not run.
- b48d: a ray out through an opening (an enabled portal between a room and room 0) takes the outside's light; frames at an
  opening take the room's; hits beyond one leave the mean. 06bb: a room's tile is closed in however bright.
- New: a meter of the light on the screen (both modes), the exposure's log, `LARP_NORT_OPENINGS_AFTER`, `runlog.py light`.
- c3nort46off: noon's room mean 460-470 (45off 0.55-0.85), windows see-through. No part without: the room came at 41 s.
- Correction: a HIGHER EV is a brighter picture (the multiplier is the white level: 6.5e4 outside at noon, 44 at 19:00).

## 2026-12-11 C3NORT: rooms with ray tracing off: the specks' own cells, the room's light late, white frames
- Measured (c3nort38, 44in): the specks stayed; 12 steps of 100,000 rays took one ray in six of 7.2 M put; pixels of no
  room 9.69 of bounce light against 0.23. Not yet run: all below; that the -2 cells and the frames are these is inferred.
- aab1's -2 cells are lit from the primary probes and never reached 36f0; now listed indoors (its file, the room map).
- dxc split `WaveActiveCountBits(ok)` over the branch on ok; count and light are one sum now; 16,000 rays a step of 0.25.
- b48d: rays of no room's pixels that go into a room take its light (a march step before its surface, or the portal).
- The camera's room comes from the title's constants: b0095eb50222e808, not 23d507cbb6a22e86 (the same block, but the
  title's FUN_1414681a0 sets byte 0x8c and the room only for the last step). 0x1fff outside, so byte 0xc0 tells indoors.
- `VICTORY_CLOCK_STEPS` (gameclock.rs) changes the time during a run (topics/workflow.md).
- Dropped: a cap in 2561 alone (cabb also lights sprites), a jump-and-rest state machine for the mean, the ray's last step.

## 2026-12-11 C3NORT: the primary probes' rays marched through the sun's cascades (3592), hits ask for their cells
- Measured (c3nort42off): b58e's march works (46 % hits, 6.0 m) and the white balance did not move (t11 14.0 kK, 41off
  the same): it, and b48d's misses, read the primary cache, whose gather 3592 still missed every ray.
- From 2fe0's ISA: inside the levels a hit takes light only from irradiance-cache cells, made where a gather's hit asks.
- Now 3592 marches as b58e does (distance, record with the probe's region) and both ask for the title's cell
  (icact.hlsli; its test runs the title's own block beside it). Counters: 3592 at 0x640, with what the cells were
  before; f607's probes by list; 191e's texel (0,1) in place of (1,0)'s bins.
- From 23d5's ISA: a hit between a probe and the camera drops the probe; none left is 6500 K (`eye_blocked`, `t11_5k_7k`).
- Run c3nort43off/on: t11 14.0 to 9.7 kK (on 7.8), LUT b/r 0.870 to 0.905 (on 0.930), sky B-R +12.7 to +23 (on +30).
  Open: t11 wanders 600 K in a window (on 25-40); `ic_none` is 1.00 on as well, so the `ic_*` counts read wrong.

## 2026-12-11 C3NORT: the irradiance cache's rays marched through the sun's cascades (b58e)
- Measured (c3nort41off): 191e's white-balance probe estimate >= 13 K in 100 % of reads (on: 7-9 K in 43 %), LUT
  centre b/r 0.870 (on 0.899); shade too bright and blue. Inferred from code: b58e's misses give a53a only sky.
- Now b58e marches a missed ray through the cascade atlas (icmarch.hlsli, t240 as f607): an entry (lit to shadow)
  or exit (shadow to lit, an underside) within 0.5-3 m is a hit, a wave's ground plane for rays ending in shadow;
  its t into the distance tile, a surface record (atlas normal, grey 6/31, region 0) at +320. Counters at 0x580.
- Picked over a screen march with a statistical fill (virtual occluders in the probe distances, flicker) and
  AmbientMap SH for misses (visibility one scalar per column, needs a run's translation of a53a). Run c3nort42off: above.

## 2026-12-11 C3NORT: the replacements' counters in the card's memory, two copies read back
- Measured (c3nort40on/off, LARP_CARD_TIMES): off, b48d48f8304e5bd3 4.49 ms a frame (2.18 in c3nort13b, before the
  room mean, indoor share and more counters); graphics queue 27.60 off, 23.47 on. That ~34 64-bit atomics a wave
  in system memory over the bus; run c3nort41off: b48d 0.154 ms, graphics queue 20.96 off against 25.64 on.
- Now a committed buffer in the card's memory, `globallycoherent` in the shaders, the shared state read once a wave;
  each second an early and a late copy (a copy-to-copy barrier between) into the pair the newest landed does not
  hold; checks read left sides early, right late. `lost` copies counted; no first copy in 5 s is INFO, then WARN.
  A copy behind a legacy UAV barrier read wrong sums on the card (its test); an enhanced global barrier reads them.
- 191e also counts the white balance's estimates by 2000 K bins and 052a's baked LUT centre (t241, `texture3d`:
  a new `.inputs` word, the null view 3D); (0,0), (0,1) and the size sums left out for the 32-name limit.

## 2026-12-10 C3NORT: rooms at night, and the specks indoors with ray tracing off
- The user's "night" screenshot was at noon: Z-ROX's freeze put the held 12:00 back within 0.5 s of Night
  (play log 1349 s). The trainer now holds a time set from the menu while the freeze is on.
- The room fill was 1.6-4x the mean of the light put into it: a pixel's own light (up to 4x) lifted it.
  Own light may now only darken; the mean steps every 100,000 rays, steps counted (c3nort36-38: at or under).
- The specks were CS_GatherAlphaVBuffer_WithFar's missed cells taking the sky. A tint toward the room's light
  left them brighter than the walls (c3nort37). Now removed indoors (b48d's room share over 0.5; c3nort38:
  share 0.88, removed 1.00). Corrected 2026-12-11: its shots are full of specks; other cells light them (inferred, above).
- Test runs start at 00:00 but the game folder's Z-ROX settings.toml holds freeze at 12:00 after ~16 s.
- c3nort35 had no VICTORY_AUTOSTART: 150 s at the start screen.

## 2026-12-10 C3NORT: the sun's shadow missing in some starts: kept pipelines and the samplers' order
- Cause: a pipeline's blob holds its static samplers' numbers, which the driver gives in the order of their
  making; threads made that another one at every start (pipelines.md "Static samplers in a kept pipeline").
- Now made first in one order, with the places in the blobs' names. c3nort34: raw 140 of 621,510, shade whole.
- Ruled out on the way, each on the card: the compare's program, the sampler's words, the texture's kind and view,
  sampler heaps' size and order, root signatures raced by threads, 1,620 cold compiles beside it (20 processes). A compare by hand
  (c3nort26) hid it. What gave it away: programs compiled anew were right, those loaded were not.
- A first version compiled 17,556 anew at the menu (c3nort31, stopped: "38 min"); now the drawn and compute ones.
- The run scripts pin `shaders/replace` to a frozen folder: an edit there reaches no run; one in `replace-nort` does.
- WARN of c3nort33/34: frame-rate notice 29x, window watch 2x, long frame 1x, flip metering 1x, auto-start 1x.

## 2026-12-10 C3NORT: rooms lit with ray tracing off
- Cause (c3nort16's counters): a room's miss light is exactly 0 without ray hits, while reflections and dust
  took the open sky. Now the room's own mean light, and no sky where a pixel is closed in (topic "Indoors").
- Failed: 0.7 of the pixel's last bounce light (c3nort16, near black); 0.95 of it (c3nort17, ran away to 176);
  a mean every wave moves itself (c3nort18: moves lost, over 90 s to settle).
- c3nort19: walls, tiles, floor lit; light level; faint dust specks left (16 % of cells black). c3nort20/21: the street as before (dark 0-3.9 %).
- Open: the tree's sun shadow missing in one street shot (c3nort21, topic "State").
- WARN: window watch 1x in each; long frame 1x (c3nort19, 20), 5x (21); frame-rate notice 16x, 21x (20, 21).

## 2026-12-10 C3NORT: the play found no replacement shaders with ray tracing off
- The user: "all colourful sparkly crap". `probe-play.log`, its second start (off): "no set without ray
  tracing", 13 trace programs dropped. `GTA6_Larp.bat` did not name the folder, and larp looked beside
  the exe and two folders up, not in `target\`. My runs all had it from `Run.ps1`.
- Now the bat names it, larp finds it itself, and off without the set stays on (`nort::choose`).
- Run c3nort15 (their settings, a copy of their indoor save): 15 programs of the set ran, 0 dropped, no
  coloured noise. Indoors still wrong: near-black walls, white patches on the floor (topic "State").
- WARN of c3nort15: window watch 1x.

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
  says when its thread stops answering, with its stack (topics/workflow.md "The window watch").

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

## 2026-12-06 The cleanup: core 3 only, everything under one folder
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
- Runtime: NVIDIA's signed `nvngx_dlssnr.dll` 310.9.16.0 from RTX Remix's public package (`<deps>\ngx-sdk-dlnr-2`, SOURCE.txt); the official DLSS 5 SDK is not public.
- Card test `dlss5_answers_and_runs_on_the_card` (RTX 5090, measured): "DLSS 5: available true" (FeatureInitResult 0x1, driver at least 615.0); 3840x2160 from 1920x1080, preset B: model 5.35 ms (median of 12), model with our encode/decode passes 4.83 ms (median of 12; clocks differ between the two loops); 5546 of 5546 texels finite, mean change 0.0070.
- Not run in the game yet. Not known: whether the title's exposure and motion-vector scale are what DLSSNR wants.
- `fgsettle.rs`: frame generation switches on only after 2 s of presents under 100 ms apart, with no pipeline being made, at start and after each of the layer's switch-offs (larpplay3 had it on 1 s in, during the pipeline load).

## 2026-12-06 C3INPUT: our input on core 3, the default
- The main tree's input modules came over unchanged but for paths into `larp-hle`
  `modules/vinput/` (gameinput hub, sony, kbm, camlook, mapcursor, vehicle, keyglyphs) and
  `larp-formats` `keyglyphs`; a small `glue.rs` stands in for victory-core/gpu (F10 menu keys,
  perf panel on F3, larp's frame count, input switches from `settings.toml`).
- larp's input stays compiled; five marked `C3INPUT` edits choose ours unless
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
