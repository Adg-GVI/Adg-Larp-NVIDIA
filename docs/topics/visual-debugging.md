# Visual debugging (C3HUNT)

The [run ledger](../runs.md) gives individual tests, including their warnings. The [history](../history/core3.md) records the changes and rejected fixes.
The branch starts at 919619e2. The December 30 play executable is the reference. Dev times below compare settings within one run.

## Baseline and coverage

The play benchmark c3hunt0 used Default at 3440×1440, 13:00, with the extra layers off. Across 4,477 frames it averaged
33.1 fps, with a 1% low of 18.2 fps and p99 of 47.73 ms. The Key Lento route differed. Compare only the matching segments.
The baseline had a Streamline warning. The separate c3hunt26 release measured 30.2 fps while other work ran.
The builds and loads differed too much to attribute the difference to the changes.

### Back-to-back release comparison

Runs c3hunt39 and c3hunt40 repeated the baseline flight with the same settings, game traffic, and 12 captures each.
The 3440×1440 figure is the desktop. At 11/12 s respectively the game's size log reports 2864×1200 rendered
and 4296×1800 output. Here and below, native in these tests means the game's own temporal upscaler with the
extra layers off. The word does not establish a one-to-one render scale.
Both excluded the Key Lento route. Both finished all 16 segments including travel with zero failed checks.
The times below exclude travel. The total difference was one frame over 135.2 s, too small to claim a speedup.

| Metric | Play (39) | C3HUNT optimized (40) |
|---|---:|---:|
| Frames across 11 matched segments | 4,471 | 4,472 |
| Average fps | 33.1 | 33.1 |
| 1% low fps | 18.0 | 18.9 |
| p99 frame time, ms | 48.87 | 49.80 |
| Frames over 50 ms | 34 | 42 |
| Frames over 100 ms | 1 | 0 |
| Suburbs south, ms | 39.50 | 41.70 |
| Downtown, ms | 33.70 | 33.43 |
| Key Lento, ms | 32.07 | 29.43 |
| Beach, ms | 22.25 | 22.23 |

The southern suburbs route went from 40.96 to 43.63 ms, with 15 then 35 frames over 50 ms. Across all matched segments the median
absolute change was 1.18%. These two runs do not isolate a cause. Check recording order by turns with the other settings held fixed.

The same 11 pairs of pictures gave mean FLIP between 0.0329 and 0.0980 while settling. The two largest differences were the
southern suburbs route (0.3705) and downtown look (0.3182). The first pair showed different trucks. In the second the camera
was farther from the parked truck in the branch picture. The differences include traffic, camera placement and the overlay.

Run 48 repeated the flight at these same sizes. The 11 matched segments gave 30.19 fps and 55.57 ms p99.
The southern suburbs accounted for 233 of 255 frames over 50 ms. Runs 50 and 51 repeated just this stop
back to back with the play and branch executables, averaging 40.40 and 42.82 ms. The route averaged 16,330
and 16,341 draws respectively. The programs matched different driver profiles (0x40000000 vs 0x50000000 at
4 s), as did runs 39 and 40. Both have the required bit. With verified copies using the same profile value
0x50000000, runs 55 and 56 gave 41.17 and 45.76 ms (16,185 and 16,153 draws on the route). The difference
remained. This comparison alone cannot isolate code cost. [Run 57](enginehook-ports.md) isolates the recording order.
Run 59 used the corrected size (2288×960 to 3440×1440) and averaged 31.65 fps over 11 matched segments. Suburbs south contributed 51 of 65 frames over 50 ms.

### Presets

| Native preset | Downtown, 22:30 (ms) | Suburbs south (ms) |
|---|---:|---:|
| Potato | 29.2 | 31.5 |
| Series S | 27.9 | 35.1 |
| Series X | 32.0 | 36.0 |
| PS5 Pro | 36.5 | 52.5 |
| Default | 35.3 | 49.9 |

These are c3hunt1 samples. Runs 2–9 and 17 also covered driving, rain, storm, underwater, the airport, hills, marsh, beach, house, shops,
first person and mirrors. The automated patrols were partial. A distant bank lost its lit rooms at the model change between 645 and 660 m
(c3hunt12). The dark Series X wall did not recur in c3hunt17. Neither observation justifies a lighting override.

## What the measurements support

| Runs | In the game |
|---|---|
| 2–4, 7, 9–10 | The sun's leaf test brought wall brightness from 88–95 to 79 without changing the fence's 60. With rays off at ultrawide the stand-in went from zero marched rays to 53.7 million of 54.2 million. |
| 5–6, 22–24 | Adjusting bounced-light history reduced the road's darkness 22 frames behind a car from 13.3% to 2.6%. An earlier version left new ground unsettled. Its replacement left 1.4% growing after eight seconds. |
| 10–14, 19, 21 | DLSS, Ray Reconstruction, full path tracing, DLSS 5 and generated pictures from DLSS, FSR and XeSS were sampled. No trail was found behind the running character. DLSS 5 added about 5 ms on the card in one view. FSR upscaling was unavailable. |
| 15, 20, 22, 24 | Repeated resets stopped growing. Mapping fell from 1,242–1,601 ms to 59–79 ms, and old shared heaps reached zero ten seconds after the last reset. XeSS took over from FSR in 1.6 s. |
| 16, 18–19, 23–24 | Lamp edge error fell from 0.19 to 0.13 px. Five traces cost 0.62 ms instead of 0.50. DLSS Performance bloom fell from 6.1–6.8 to 1.8–2.3 against native 2.2–2.5. A stronger star remained with Ray Reconstruction. |
| 24–29 | Sending stills over the live socket coincided with network driver work up to 75 ms. The dev client can share memory. The branch also records long frames, tracks changed heap slots, expands copy and texture capacity, and marks camera jumps. |
| 25–29 | Doubling object distance cost 15.6 ms in the dev comparison. Scheduling the heavy lists together saved 4.7–6.1 ms in dev. The release comparison in 28 also switched other optimisations. It cannot isolate distance. |
| 27–36 | A hue rule and extra GPU waits failed. Isolating shared memory led to the bounced-light resolve reading neighbours with unwritten light. Checking the lobes took coloured drops to zero in three swaps and two violet peaks from 1,261 and 1,292 to 38 each. |

## Checks on the rebuilt branch

In C3HUNT dev builds, `g.trial("gradient=1")` removes the screen gradient for comparison. Value 2 removes the scene statistics
and 3 uses the title's smoothing. The log checks the constants handed to the composite. The previous trial's count closes when the next begins.
`g.trial("exposuretrace=1")` logs the small CPU read maps and the title's exposure pair each frame. End with `g.trial("none")`.

- **Rain, c3hunt37.** The log at 20 s names the rebuilt resolve `34fb51b8a0312e82`. A stationary Banshee downtown in heavy rain gave
  zero coloured pixels in all 21 samples before and after toggling TAA. The 75th percentile counts of bright rims were 65,838, 62,441 and 66,685.
  The truck check timed out waiting for a still after switching on Ray Reconstruction. No truck figure comes from this run.
- **Sky, c3hunt37.** At 14:05, pitch 88°, the change of slope was at 0.512 of the picture height. The game's own gradient placed
  the join at 0.5104. The bend measured 2.07, 2.35 and 2.45% with the gradient, 0.21% both times without it, and 0.20% with the game's smoothing.
  The composite held the requested values on 77/77 and 78/78 frames without the gradient (231 and 236 s).
  Cloud structure under overcast and lamp glare at night limited the comparison. The night peak persisted with the gradient off.
  In c3hunt65 the local join in 7c649c422f6208e4 costs 2.0–2.3 µs extra per draw and keeps the original ramps outside ±1/16 height.
- **Reset, c3hunt37.** At 14:05 in sun, camera (-1352, -1883, 6.55), yaw 30°, pitch 3°, field of view 68°, switch DLSS native
  to upscaling off and mode default. In two 640-wide films a single picture each had 97.18% of pixels at or above 240 in all channels.
  Presents 11843 and 12060 had no missed neighbours. The first pair of new read maps at 329 s had zero at byte four.
  CPU frame numbers and present numbers have different clocks.
- **Reset by turns, c3hunt38.** Keep the same view. For the second and fourth changes only, seed each new exposure target at
  byte four with the last checked EV (−12.9), after checking the title's caller. At 117 and 152 s both targets took it, and there
  were no zero EVs in those intervals. All four films still had exactly one 97.182% white picture, at 3602, 3979, 4345 and 4694.
  The first and third flashes preceded the zero EV by 120 and 133 ms (the films' `at_us` and the exposure pairs at 99 and 135 s).
  The read maps cannot explain the flash. The diagnostic write is removed.
- **Composite, c3hunt38.** The pixel program `7c649c422f6208e4` drew the bits of the raw table A +0x80 scalar
  (`_1392`) with an inverted copy as a check. The replacement bound 14 times in half a second. The decoded value was 256.0 in
  all nine presents 5222–5230, including the flash at 5224. The overlay itself changes the white area. Do not compare this film's
  white fraction to the other four. All five films have zero missing presents.
- **Wet truck, c3hunt38.** The log at 195 s confirms raw reflections with Ray Reconstruction. Seven samples after each of four cuts
  peaked at 285, 290, 286 and 287 violet pixels. The two retained views show no large violet patches. The count includes the interface
  and scene colours. It does not confirm the lower peaks from run 36. At 215 s the exposure monitor failed its check during the truck test.

### The first picture of a reset

The c3hunt41 films follow the c3hunt37 switch, 800 pixels wide. All four cover every present. In the first the composite
reports its inputs in bit strips paired with their inverses. At presents 3777, 3778 and 3779, `TEXCOORD.z` was 0.000130832,
0.807732 and 0.000130832. The green scene sample at (0.47, 0.54) was 35.19, 23.41 and 35.41. The raw scalar stayed 256.
The vertex program `7affbd5bbaa830f3` forwards red from the 1×1 float texture at s1+224. In the c3hunt36 dump the writer
`00fae01469d3945d` reads the other texture's green channel for the previous log exposure, writes the new log exposure
as green and its power of two as red. The first bad value means −0.308 EV instead of −12.9. Its origin is still open.

Holding just that input at the value from present 3779 reduced the peak white fraction to 0.002% twice (4055 and 4491).
The shader bound 13 and 11 times in half a second respectively. In between, restoring the original produced a 97.126% white
picture at 4266. With exposure held, the road was missing and the camera jumped in that picture. A fixed exposure would
hide only one part of the fault. The shader change was for measurement alone.

### Keeping the last complete picture

In c3hunt42 the first present after the frame reset callback was the incomplete picture in all six switches. The live feed measures
the source before the flip. For a second measurement, Desktop Duplication sampled the central 512×256 of the foreground game
at 120 Hz, reduced to 128×64 grey. Count a white sample if over 90% reaches 240. Repeated samples can see the same game frame.
The switch was DLSS native (DLAA) to the game's own upscaler at native scale, without frame generation. The game used the house
save copy, whose larger map changes the fraction of white pixels. The camera was the same as in c3hunt37.

| Time | First frame | Source white, % | Withheld from DXGI | White samples on desktop |
|---|---:|---:|---|---:|
| Day | 3744 | 95.551 | no | 5/480 |
| Day | 4105 | 95.551 | yes | 0/480 |
| Day | 4431 | 95.551 | no | 6/480 |
| Day | 4771 | 95.552 | yes | 0/479 |
| Night | 5273 | 0.094 | no | 0/480 |
| Night | 5686 | 0.094 | yes | 0/478 |

No film missed a frame. At 110, 141 and 180 s the log confirms a successful flip on both sides of each withheld picture.
At night the first frame lost buildings and showed a displaced skyline. White area alone cannot measure that defect.
This keeps a bad picture off screen. It does not shorten the reset (980–1,157 ms between presents here).

The branch arms the next frame number at the game's frame reset callback. The present checks that number on entry, before
waiting for queued work. The previous frame must have succeeded on the same swap chain. A new or resized chain, scheduled
capture, frame generation or an intervening reset cancels the hold. Normal presents allocate no buffer and do not wait.
The dev control `g.trial("resethold=0")` shows the incomplete frame. `g.trial("none")` restores the default.

The rebuilt default path in c3hunt43 reproduced the trial. At 91 and 123 s controls 3537 and 4303 reached DXGI and
gave 4/479 and 5/479 white desktop samples. At 107 and 138 s frames 3920 and 4684 were withheld, with 0/478 and 0/480.
All four were 95.55% white at source. At night, source light dropped from 38.43 to 18.50 then 38.70 at control 5235.
At 5589, withheld at 175 s, it went from 39.45 to 18.70 then 39.97. All 12 films report the same camera pose throughout
and no missed presents. See `Logs/c3hunt42-43-display.csv` for the adjacent frames and both measurements.

On all six c3hunt43 films the largest event from `film.flashes()` matches that frame number. This compares each pixel to
both its neighbours at a fixed camera. At 5235 and 5589, 25.30% and 25.53% of the image changed by at least 32 grey
levels for a single frame, most of it darker. A simple white-pixel check misses both events.

### Native presets with ray tracing off

The house copy has ray tracing off. That changes both the shaders used for shadows and the level to which Default returns.
In c3hunt42 after the switches, two fixed suburban views at (−1067.6, 139.8, 4.9) faced north at 14:00 and south at 22:30.
Median times in ms over 2.2 s each were 39.9/33.4 for Potato, 46.7/36.2 for Series S, 46.1/37.1 for Series X and 55.5/42.0 for PS5 Pro.
The game kept its startup level for local ray-traced shadows. Traffic moved. These dev samples cannot establish a release slowdown.

At 258 s returning to Default, the game stopped in its allocator at title+0x2219650. The dump records a 500 MiB request
aligned to 256 bytes with the prior 700 MiB pool. Game Physical had 3,511,258,896 of 4,026,531,840 bytes in use.
Even without fragmentation only 491.36 MiB remained. With ray tracing off PS5 Pro now keeps Series X's high BVH level.
With rays on it still uses ultra. This leaves an explicit choice of that level available. The heap size stays unchanged.

The repeat, c3hunt43, ran the same switches, then took the same south suburban cameras through all five levels. At 225 s
Series X allocated 500 MiB. At 238 s PS5 Pro applied level 2, and at 252 s the change back to Default wrote level 2 again.
Neither switch allocated a new pool. The game passed present 7359, completed both Default views and entered the house.
The same dev medians were 37.2/33.1, 38.5/32.9, 42.1/33.6, 51.1/37.4 and 53.1/39.6 ms respectively. The samples had
no broken frames or pipelines being made. Passing this sequence does not establish that repeated changes are safe.

The large allocation trace still shows a problem. In c3hunt43 the 500 MiB pool at 15 s was followed by 250, 500, 250 and
500 MiB at 196, 225, 302 and 337 s. The expected delta matched each allocation. The trace saw no corresponding large free.
The largest gap before the last four shrank from 1,908,604,928 to 860,028,928 bytes. The last request left 3,420,889,072 of
4,026,531,840 bytes in use. Trace the old pools' lifetime before changing any heap limit or generalising the preset fix.

In the house at (−2348.5, −5527, 7), interior 140545, the noon bathroom camera was (−2349, −5534, 8.6), yaw −90°, pitch −5°,
field of view 60°. The 800-wide films with the world held missed no presents. The other camera faced a wall. It gives no door result.

| Preset | Bathroom median ms, running | Held frames | Film flicker median / p95 |
|---|---:|---:|---:|
| Default | 26.3 | 62 | 0.280 / 0.310 |
| Potato | 24.6 | 68 | 0.321 / 0.624 |
| Series S | 25.0 | 69 | 0.279 / 0.313 |
| Series X | 25.5 | 63 | 0.280 / 0.300 |
| PS5 Pro | 26.0 | 66 | 0.277 / 0.301 |

The film rows give −5° for all five. At 0° and 4296×1800 in c3hunt63, Potato's higher tail did not recur. The star around the window was absent.

At 168 and 181 s in c3hunt42 three replacement shaders (`f607780aa8e502d0`, `3592426e3e9142d8`, `b58eb3ca6ee46427`) each
went 600 dispatches without the view at t240. The last sun atlas from `191ecaed66eea3b1` had expired. The missing view
recurred at 165 and 179 s in c3hunt43. Compare night with and without a reset to tell whether this affects the picture.

### Returning the old structure pool

In c3hunt44 the live client set structure quality to low, high, low at 82, 86 and 90 s. The title's settings block
changed each time. All four checked heap samples still showed one 500 MiB pool. It resized only on the next reset.
At 180 s two frees named the same address, 6,093,292,544. The first, from title+0xbfaefa, returned a 117,760-byte
allocation inside the arena. The second, from title+0x5b1a7a2, named the arena's own base. The inner allocator still
owned the address but reported zero bytes handed out there. After that call the 524,288,000-byte request was still
live. The replacement occupied another 262,144,000 bytes at 7,517,948,928.

On this build, with host tracing off, the resize call at title+0x5b1a79d can use the title's own write-combined
free at title+0x2472ef0. Both instruction sequences must match, the global backing pointer and a live request must
name that base, and the arena must own the address but return a size of zero. Unknown sizes take the original route.
No other caller changes. Count one release with `left=None` per replacement, then check for one live pool in `g.heap()`.

In c3hunt45, 80–172 s, all ten replacements gave a matching WC free and `left=None`. All 15 checked samples
held exactly one pool. After 12 presets the title charged 1,929,465,472 bytes against 1,929,379,760 at entry,
a difference of 85,712 bytes. An explicit switch to ultra with DLAA and back to high without it left 1,929,471,952
bytes charged. The aligned gap was smaller (1,478,281,472 against 2,096,940,544 at entry). Individual pool lifetime
and largest contiguous gap measure different things. No heap limit changed.

The structure quality row now requests a frame reset after the title commits a different value. A preset that
keeps that value needs no additional reset for this row. If the reset callback is unavailable, the change waits for startup.

With rays on in c3hunt46 the independent changes to low, high and ultra at 146, 152 and 158 s allocated
250, 500 and 700 MiB on the card. All 13 heap samples had zero large WC requests. No WC resize release ran.
After nine preset changes and the three single changes, card use rose from 9,275 to 10,341 MiB.
The layer's texture objects went from 1,353 to 1,899 MiB and its ray tracing from 724 to 841 MiB.
These are snapshots six seconds after the last change. Recheck after the old textures have time to retire.

### Indoor and night checks

With the player at (−2348.5, −5530.3, 7) at noon in c3hunt44, the door, kitchen, table and bathroom films covered
63, 58, 61 and 60 presents, none missed. No centre frame in 234 complete triples crossed the 1% flash threshold.
The median / p95 flicker scores were 0.297 / 0.328, 0.274 / 0.304, 0.306 / 0.329 and 0.272 / 0.306.
The worst tile was the map at (0.144, 0.881) in all four. Exclude the left 21% when comparing the table.

In c3hunt45 the table camera was (−2348.5, −5528.5, 8.8), yaw 50°, pitch −35°, field of view 60°.
These are short dev samples at noon, 1.3 s running then 1.65 s held at 800 pixels wide.
All five films have complete triples between their endpoints, with zero candidates at the default flash threshold.

| Preset | No RT median / p95 ms | Held frames | Flicker median / p95 outside map strip |
|---|---:|---:|---:|
| Potato | 24.0 / 26.5 | 68 | 0.362 / 0.408 |
| Series S | 23.5 / 25.7 | 71 | 0.354 / 0.383 |
| Series X | 24.3 / 26.7 | 67 | 0.351 / 0.394 |
| PS5 Pro | 29.7 / 33.8 | 55 | 0.353 / 0.380 |
| Default | 31.2 / 32.3 | 55 | 0.352 / 0.373 |

With ray tracing on in c3hunt46, the same view and timing gave another 287 frames, none missed and no flashes.
The highest flicker score moved from the floor near the door to the blind. The short timings include different traffic.

| Preset | RT median / p95 ms | Held frames | Flicker median / p95 outside map strip |
|---|---:|---:|---:|
| Potato | 27.5 / 31.6 | 58 | 0.323 / 0.331 |
| Series S | 26.5 / 29.8 | 59 | 0.324 / 0.340 |
| Series X | 26.4 / 28.4 | 60 | 0.321 / 0.332 |
| PS5 Pro | 28.4 / 32.1 | 55 | 0.325 / 0.331 |
| Default | 28.8 / 31.4 | 55 | 0.319 / 0.324 |

At 22:30 downtown in c3hunt44 the sun atlas views ended at 181 s on entering DLAA. The three t240 warnings
followed at 192 and 202 s. From 164 to 194 s the first consumer counted 17,578 probes, 10,472 without a usable
copy and 7,106 without an atlas. From 194 to 225 s all 35,660 lacked the atlas. The other two consumers' marched
counts stayed at 27,012,823 and 47,947,199. The expired reads rose by 3,996, matching the consumers' 1,998,
999 and 999 binds. Test the input by turns with daylight as a positive control.
At 187 s the source frame 6503 had 3.21% bright and 23.39% dark excursions. DXGI went from 6502 to 6504.

### Switching the sun input by turns

In c3hunt47 at 81–98 s the five standalone changes low, high, low, ultra and high replaced their pools immediately.
Changing to low at night at 138 s did too. Six releases, six `left=None` results and one live pool in all seven
samples. This run used the final guard requiring the builder hooks to be active.

At the same downtown camera, alternate t240 every three seconds for just the three consumers named above.
Use the frame numbers of the switches, take the mean image from 45% to 87% of each complete interval, and
measure the mean absolute luma difference on the road (0.28, 0.72) to (0.72, 0.91), on a 0–255 scale.
Compare consecutive intervals with pairs two intervals apart. Both held films have a fixed camera and zero missing presents.

| Time | Presents | Complete intervals | Across switch | Repeating same setting |
|---|---:|---:|---:|---:|
| 22:30 | 3961–4577 | 6 | 0.020–0.078 | 0.025–0.104 |
| 14:05 after night reset | 5269–5792 | 5 | 0.683–1.006 | 0.305–0.428 |

No separate night effect was measurable here. At 103–133 s the switched-off count rose by 1,964 while neither march
count moved. At 146 s the clock returned to day. By 164 s the atlas producer had added 458 binds since 133 s and
the two march counts had risen from 8,174,054 and 15,373,807 to 13,034,726 and 20,243,824. Daytime road luma was
higher in both on intervals than all three off intervals. This confirms recovery in this view. The expired-view
warnings in c3hunt44 remain recorded. This shorter night after the reset did not test a prolonged outage.

### Texture lifetime after a reset

In c3hunt49 at the table, with rays on, the camera stayed fixed and the world advanced. Texture objects measured
1,369.0 MiB after a 35 s control, then 1,613.7 and 1,818.1 MiB 35 s after identical five-preset cycles.
At 65 s the last figure held. At 256 s the retirement queue balanced (3,980,262 = 3,980,112 done + 150 waiting,
oldest 7 ms) and old shared heaps accounted for zero. The first three changes took 2.015–2.183 s, the same
three in the second cycle 0.832–0.918 s. Page mapping took 45–52 ms in these six frames.
The [depth array trace](hle.md#depth-arrays-held-after-a-frame-reset) and [placed views](hle.md#views-of-replaced-light-textures) explain the two holds. The repeat ended 14.75 MiB below its start.

### Night after a reset
In c3hunt65 at 469–499 s, 970 fresh b48d reads said cascades off, matching 3,876 expired reads at t240 by the three consumers.
The replacement uses an explicit null only with a fresh zero gate and an idle producer. In c3hunt68 at 376–437 s, 7,912 reads
took that path, expired reads stayed flat and neither march advanced. At 467–498 s all 1,048 checks were on, with 1,048 copies,
both marches advancing and no more deliberate nulls. The three warnings did not recur. See also the [sky](hdr.md#the-vertical-grade-before-output).
