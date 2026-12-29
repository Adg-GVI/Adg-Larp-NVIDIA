# Picture meters, pixel watch and FLIP (C2METER)

How a run measures its picture and names the calls that wrote a point, and how two bench runs'
shots compare. The faults themselves: [picture-faults.md](picture-faults.md).

Three measurements of the picture in a normal run, every build, without screenshots or PIX
(decisions.md 2026-12-05 "Picture faults are measured"). The meters are on by default (since
C2METER round 2, `VICTORY_METERS=0` turns them off); the pixel watch is off by default.

**Core 3** (C3EXTRAS): the meters run in `larp-gpu` `meters.rs`, the same line and switches.
At larp's present (`host.rs` `present`) a list of ours, sent as a flight, samples the plane the
title shows first, before the copy and before frame generation's present (so with frame
generation on too); the picture's layout is bracketed by larp's `barriers::bracket`. An alarm
is logged as "picture meters: alarm: a dark area appeared or grew in frame F, box l-r,t-b"
(core 3 has no pixel watch: it follows core 2's recorder; [core3.md](core3.md)).

## Picture meters (on; `VICTORY_METERS=0` off; `crate::meters`)

- **What is sampled.** Once a second, the host's present downscales the title's picture (not the
  panel's back buffer) on the card. The copy is 344 columns wide, keeping the aspect (344x144 at
  3440x1440). The compute pass is recorded into the picture list; there is no full-size read-back.
- **What each output pixel holds.** The mean encoded RGB of its block (float pictures are
  sRGB-encoded first), the mean |Laplacian| of full-resolution luma, and a NaN/Inf count.
- **Where it is measured.** A thread of its own reads the 8-byte texels back and measures them.
- **The line.** Every 5 s: "picture meters (C2METER, VICTORY_METERS; 5 s from frame F)". It gives
  the medians of the window's samples, and `*_max` / `*_box_worst` for its worst sample:
  - `mt_dark_pct`: luma ≤ 16 of 255.
  - `mt_dark_area_pct` / `_max`, `dark_box_worst=l-r,t-b`: the largest 4-connected dark area, in %
    of the screen, with its box.
  - The same for white (all channels ≥ 250).
  - `mt_l5/l50/l95`: luma percentiles.
  - `mt_contrast`: the mean standard deviation of luma in 8x8 tiles.
  - `mt_detail_mean`: the mean |Laplacian| x 1000. `detail_ninths` gives it by screen ninth; top,
    mid and low are its thirds.
  - `mt_streak`, `_max`, `_tiles`: structure-tensor anisotropy, the largest over 8x4 tiles with
    gradients, and the tiles at 0.9 or more.
  - `mt_nan`: NaN/Inf pixels.
  - `mt_measure_us`: the processor's time per sample.
  - `mt_colour_pct`, `mt_colour_area_pct` / `_max`, `colour_box_worst`: the colour meter (below).
- **The colour meter (C2PIC).** A colour outlier is a pixel of the small image whose chroma (Cb, Cr
  of BT.709 on encoded values) lies more than 0.05 from the median chroma of the ring of pixels 6
  away (Chebyshev), whose own chroma is above 0.04 (not grey), and whose ring is even: the ring's
  median distance from its median chroma is below 0.02. "Even" keeps a patch of foreign colour on
  one surface (rb6's lime and pale-blue blocks on the sea) and drops edges between two surfaces
  (foliage against the sky). The HUD is left out (the panel top left, the minimap bottom left, the
  icons bottom right). The meter is the outliers' share and their largest 4-connected area, with
  its box.
  - Calibration on the bench shots of rb1-rb6 (the shots at the meters' 344-wide box means): rb6's
    beach climb, where the blocks show, has a largest area of 0.14 %. rb5's beach climb, without
    them, has 0.04 %. rb6's other shots reach 0.19 % (key-lento route), 0.17 % (beach settle), and
    at most 0.09 % elsewhere. The meter compares a segment run against run. It does not read 0 on
    a clean picture: compare the same segment against rb5's.
  - Its alarm has its own floor: an area of 0.12 % or more that appeared or grew 1.5x.
- **Alarm.** A dark or white area of 2 % or more, or a colour area of 0.12 % or more, that appeared
  or grew 1.5x since the sample before, asks the pixel watch to watch the box. Dark goes first,
  then white, then colour. The watch takes 4x3 points inside the box and one 3 % outside each side
  (see "The trace").
- **runlog.** `series` shows the `mt_*` columns, including `mt_colour_pct` and
  `mt_colour_area_max`. `summary` gives their medians and the three worst windows by dark area,
  white area, colour area, streak and lowest detail, with times and boxes. It then gives the pixel
  watches' "who" lines and the traces' lines.
- **Saved samples.** `VICTORY_METERS_SAVE=<n>` saves the small image (RGB) and its detail map
  (16-bit) every n seconds. They go to `VICTORY_METERS_DIR`, by default
  `meters\run-<unix s>` in `LARP_DATA_DIR` (`Run.ps1`: `Logs\meters-<tag>`), at most 30 MB a run.
- **Every frame** (core 3, tests). `VICTORY_METERS_FRAMES=1` samples every present, up to 8 on the card
  at once, for a fault of a single frame. A frame whose middle luma is at or below 16 gets a line
  ("picture meters: frame F is near black") and, with `VICTORY_METERS_SAVE` set, its small image
  (`black-f<F>.png`; the images every n seconds are then not saved). Every 5 s a line counts the
  frames measured and those not. A sample takes some 28 ms on the meters' thread (c3fpv8), so above
  about 35 fps the lines fall behind the picture; the frame numbers stay right.
- **Cost** (card test `meters::tests::meters_on_the_card_and_their_cost`, 3440x1440
  R10G10B10A2, test build without optimisation), once a second:
  - the card: 0.10 ms a sample;
  - the present's thread: recording 0.004 ms warm (0.36 ms the first), the copy out of the
    read-back memory 0.01 ms (unpacking moved to the meters' thread in round 2);
  - the meters' own thread (normal priority, not on the frame's path): 16-20 ms; 25.4 ms after C2PIC.
    The test's picture is grey, and the colour meter's ring runs only for coloured pixels, so a
    real picture costs more: the run's `mt_measure_us` gives it;
  - making its objects (a shader compile, ~50 ms) once a run, on a thread of its own since round
    2 (the samples start when they are made).
  - On by default since round 2 for these figures: about 0.02 ms of the present's thread and 0.1 ms
    of card a second.

## Pixel watch (`VICTORY_PIXEL_WATCH=1`, core 2, `core2/pixelwatch.rs`)

- **What it follows.** Up to 16 points of the picture in one watched frame. A point is mapped to
  each texture's size and level; the copy is a 1x1 `CopyTextureRegion` into a 16 MB read-back
  ring, with the textures moved to the copy layout and back (`Recorder::around`).
- **By pass (a watch of its own).** A pass is a recording's calls between two render target binds,
  or between a bind and the recording's close (pass 0: the calls before the first bind).
  - At each bind, one layout change copies the values the ending pass left in its bound targets
    and in the textures its calls wrote otherwise (unordered access views, clears), and the newly
    bound targets' values (their value before the pass).
  - At the close, the last pass's values.
  - Per call only a count and the textures its unordered access views name: no copy and no
    layout change.
- **The picture.** Dark and white are judged on the picture only: the host textures the host's
  presents showed lately (`pixelwatch::picture`, its last 4). The frame's working textures
  (G-buffer, depths, motion, shadows: about 200 in rb3) are counted, not judged: in rb3 "made dark"
  named their clears at every point.
- **The follow-up (at the next present, at most two deep).** Only for a point of the picture made
  dark or white: that change names a pass and a span of its calls. When the span holds more than
  one call, the next frame watches that span call by call (rb3: 47 follow-ups of grid points that
  were neither, none of use):
  - in passes that begin with the same title pipeline and bind the changed texture (or, without
    bound targets, any);
  - only the changed texture's points, after every `stride`-th call and the span's last. The
    stride keeps the copied calls near a budget of 256 a frame (at most 512, the rest counted);
  - clears of a wanted texture are copied in any pass.
  - A change between two copies names "one of calls a-b"; a third watch narrows that to one call.
- **`VICTORY_PIXEL_WATCH=all`.** Every call copied in the watched frame (round 1): slow, for a
  test or a still scene.
- **What it leaves out (counted).** Depth targets (D3D12 copies a depth plane only whole),
  multisampled targets, targets of another shape than the picture, formats it cannot decode, and
  in a call by call watch points outside the call's first viewport and scissor. An unordered
  access texture's first level and slice is watched. A texture first seen at a pass's end (an
  unordered access texture) has no value before: its first change shows `?->value`.
- **When it reads.** 4 presents later, once the card has finished the frame's picture (or 120
  presents more). The report and the follow-up are worked out at that present; the lines are
  written on a thread "pixel watch".
- **The lines.**
  - "pixel watch N (C2METER, VICTORY_PIXEL_WATCH): frame, trigger, by pass | call by call in n
    passes | every call, points, passes P, calls watched C (K with copies), copies, targets, host
    time in the watch X ms; left out ...; changes ...". runlog: `pw_passes`, `pw_calls`,
    `pw_copies`, `pw_changes`, `pw_host_ms`, `pw_follow` (a follow-up's trigger is "follow-up of
    watch M").
  - "pixel watch N point k (x, y)": the picture's value there, "made dark by #e (call i)" or "#e
    (one of calls a-b)", the same for white, the picture's changes as `#event t<target>
    old->new`, and the working textures' changes counted; or "the picture not watched here".
  - "pixel watch N: who made it dark: ...; who made it white: ...".
  - "pixel watch N targets": the picture's (title texture, host serial, format, size,
    subresource, target or unordered access), or "NOT WATCHED"; the working textures counted.
  - "pixel watch N call #e": recording and event, its place ("pass p (c calls, first title
    pipeline, last)" for a pass's end, "pass p call i" for a call), kind, pipeline, targets
    written, work (vertices, groups, records), viewport, and for a call the views read (textures
    with host serial, title object, format, size and levels; other and NULL views counted).
  - "pixel watch N: follow-up at the next present, call by call in: ..." or "no follow-up (...)".
  - For a call, each texture read is listed with its levels and two more fields: `first f` is the
    first level the title's view asks for, and `base b` is the title level the copy's level 0 is
    (held levels). A view whose first level is below the copy's base reads another level than the
    one asked for.
- **Triggers.** A 4x4 grid every `VICTORY_PIXEL_WATCH_EVERY` s (default 10; 0 = none). The
  meters' alarm (4x3 points in its box and 4 outside, "The trace"). The Scroll Lock key with our
  window in front, or a file `pixel-watch-go` in `VICTORY_DATA_DIR`: the centre and 8 points 1 %
  and 4 % from it. At most one watch of its own in 5 s; its follow-ups come at once, and so do
  the watches of a meters' series.
- **Tests.** `core2::tests::pixel_watch`: every call names draw 3 of 5 and a UAV dispatch (`all`);
  by pass names pass 1 ("one of calls 1-5") and asks a follow-up of calls 1-5, which names call 3
  and its dark pipeline; with another texture shown, nothing is dark and no follow-up. The test
  `a_meters_watch_traces_the_dark_to_a_working_texture` draws the black road: a G-buffer cleared
  to zero and drawn only right of a line, the picture lit only where it was drawn. The trace names
  the G-buffer, "ZERO" at all 12 fault points and at none of the 3 normal points. At the normal
  points it was written last by the pass that begins with the G-buffer's pipeline, and at the fault
  points by another pass. `pixelwatch::tests::alarm_points_and_series` covers the alarm's points
  and the series' triggers.

## The trace (C2PIC; a meters' watch)

The meters' box says where the picture is wrong. The trace follows that box back through the same
frame's working textures to the pass that wrote the fault.

- **Points.** 12 points in the box (4 columns, 3 rows) and one 3 % outside each side (left, right,
  above, below), kept inside the picture.
- **Fault and normal points.** Each point is judged on the picture's last value there:
  - a dark alarm: luma at most 40/255 encoded or 0.02 linear. This is not the meters' 16: rb6's
    black road reads about 24/255 in its shot, a dark surface lit by the sky;
  - a white alarm: clipped, as before;
  - a colour alarm: chroma more than 0.05 from the median chroma of the 16 points.

  The normal points are the box's points without the fault. When the whole box shows it, the
  outside points that do not are used instead.
- **Leads.** Every working texture (not the picture) that has values at both kinds of point is
  compared. A texture is named when, ranked in this order:
  1. "ZERO": its bytes are all zero (as cleared) at half or more of the fault points, and at a
     quarter or less of the normal points. A draw is missing at the fault;
  2. "DARK" (dark alarm only): its value is dark at the fault points by the same shares. It was
     written black;
  3. "ANOTHER LAST WRITER": no pass that wrote it last at a fault point wrote it last at a normal
     point;
  4. "ANOTHER VALUE" (colour alarm only): a channel differs by more than a quarter.

  At most 8 are named. Each line gives the texture (title, host serial, format, size,
  subresource), then for each kind of point: the points, the zero and dark counts, a value, and its
  last writers as `#event`. Those events are told first in the watch's call lines, with their pass,
  first and last pipeline, and the views they read.
- **Follow-up.** A lead's last change at a fault point that spans more than one call of its pass
  asks a follow-up of those calls, before the picture's own follow-ups. That names the call that
  wrote it.
- **Series.** A meters' watch whose picture shows no fault at any of its points is armed again with
  the same points at the next free present, without the 5 s gap. A series has six watches at
  most, and a new alarm wins over it. This is for rb6's watch 37, which read all 16 points of the
  black road's box bright.
- **Lines.**
  - "pixel watch N trace (dark|white|colour): the picture is dark at points ... (n of 16), normal
    at points ... (inside|outside the box); working textures named L (of W)", or "... the picture
    shows no dark point (of 16); its points are watched again ...";
  - "pixel watch N trace t<k> title ... host ... f<format> WxH sub s target|unordered: <why>; at
    the fault: ...; at normal points: ...".
- **runlog.** `summary` counts the meters' watches and those that saw the fault, then lists the
  first 12 trace lines.
- **Cost.** A series is up to six watched frames by pass within about a second. In rb6 a watch by
  pass took a median 17.6 ms of host time, 40 ms at most.
- **In rb3** (70 watches, 47 follow-ups): host time median 15.6 ms, most 25.5 ms a watched frame.
  In steady segments the second around a chain (grid and two follow-ups) has its longest frame
  52-70 ms against a 34 ms median; frames more than 2 s from any watch have the same p50 as all
  frames (beach circle 37.7 and 37.7): the watch is not rb3's +3.5 ms p50 against rb2.
- **Bookkeeping only in watched frames.** Binds look up their targets' title textures only while
  a frame is armed (round 3); the `pixel-watch-go` file is looked for every 16th present.
- **Cost** (card test `core2::tests::pixel_watch::a_watched_frame_of_14000_calls_costs`:
  14,000 draws in one pass into a 3440x1440 R16G16B16A16_FLOAT target, 16 points, test build
  without optimisation; plain frame 49 ms recording, 0.3 ms card):
  - by pass: +4.3 to +5.6 ms recording (two rounds), +0.0 ms card (32 copies: the bind and the pass's end);
  - the follow-up of that pass (every 55th call copied, 255 calls): +17.4 to +18.1 ms recording, +2.2 ms
    card (about 9 us of card a copied call: the target's move to the copy layout and back);
  - every call (`all`, round 1): +522 to +541 ms recording, +128 ms card.
  - A real frame has many passes (check42: about 5,800 calls a frame); each pass costs one layout
    change of its targets at its bind. The head line's "host time in the watch" and the run's
    frame times give the cost there (no run yet).

## FLIP A/B (`probes\flip-ab.py`)

- **What it compares.** `python probes\flip-ab.py <A> <B>` pairs two bench runs' shots by name
  (`bench-<seq>-<spot>-<phase>.png`). It keeps only the segments that are `plan=as_planned` and
  `check=ok` in both runs, read from the `bench: result` lines through runlog.py; `--all` keeps
  every pair.
- **What it gives.** NVIDIA FLIP (pip `flip-evaluator`, LDR, 67 pixels a degree) for each pair:
  the mean, and the share of pixels over 0.1 and over 0.3. They go into `Logs\flip-<A>-<B>.csv`.
  Magma heat maps of the 3 most different pairs, 860 px wide, go to
  `Work\flip\<A>-<B>`.
- **Options.** `--dir` points at the main checkout's `Logs` from a worktree. `--self-test <png>`
  checks that a shot against itself gives 0 and against a blurred copy more than 0.
- **The floor between runs.** The shots are timed from the log to about 1 s, so the views differ
  between runs. p1fixa against p1fixb (the same build) gives FLIP means of 0.04-0.52 (median
  0.14): two runs' shots measure the camera's place as much as the picture. A fault shows as a
  pair far above that floor, or in the same segment across builds with turns (`benchmark.md`
  "Program census and turns").

## Quality that pops in along the way (`probes\pops.py`, `probes\steps.py`)

Two readings of one flight (`Run-Bench -Phases 'settle,route'`, `LARP_STEPS=<csv>`), by the metre of road:

- **`pops.py`**, in the picture: `record` takes the middle of the window up to ten times a second while the route is flown (six
  at the user's settings, 3.5 m apart); `read` lays each picture over the one before by optical flow, at the same size, and
  counts the surfaces that got more than 1.3 times as detailed at once, less those that lost as much; `show` marks the worst.
  Checked on made pictures: nothing popping reads 0, a part turned sharp 200 tiles, the same turned soft 232 the other way.
- **`steps.py`**, in what the title streams: from `larp_hle::steps`, a line a frame (the camera, the streaming focus, textures
  and modules that came in): how far the focus is from the camera, and how unevenly things arrive (`burst`, variance by mean).

A surface that comes near also shows a little more than it did, whatever the renderer: read the figures of two arms of one
flight against each other, not one alone.
