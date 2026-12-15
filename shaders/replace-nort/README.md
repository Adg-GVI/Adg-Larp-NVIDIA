# Replacement shaders without ray tracing (CGBJ C3NORT)

The second set of replacement shaders: the title's programs as they run with the F10 menu's **Ray
tracing off** (`ray_tracing` in `settings.ini`, `LARP_RAY_TRACING=0`). With it off the layer makes no
ray-tracing structures (`crates/larp-gpu/src/nort.rs`), and every program that would trace them runs
from this folder or not at all. The goal is a picture close to the title's with ray tracing, on cards
without RT cores, at a frame cost below the ray-traced one. Topic: `docs/topics/ray-tracing-off.md`.

Everything in `../replace/README.md` holds here (names, stages, bindings, the one rule), with these
differences:

- **Compiled to `target/shader-replace-nort/`**, by the same build step (`apps/larp/build.rs`); the
  release play carries and unpacks it as it does the first set. The layer finds it by
  `LARP_SHADER_REPLACE_NORT=<folder>`, else `shader-replace-nort` beside the executable or two
  folders up (`crates/larp-gpu/src/shader_replace.rs` "the set without ray tracing").
- **Used only with ray tracing off**, and then before the first set: a file here wins over the
  first set's file for the same program. With ray tracing on this folder is not read for any program.
- **No ray queries and no structure views.** A `.views` file beside a file here is refused. The
  layer takes out of the program's interface the structure views a substituted walk's translation
  declares (root SRVs `t248..t251 space1`, their user-data dwords, the instance arrays, positions'
  pool and counters), so a file here must not declare `RaytracingAccelerationStructure` or bind them.
- **Any of the title's programs may have a file here**, not only the trace programs: a pass that
  reads what the traces wrote (a denoiser, a temporal pass, the shading of traced hits) may be
  rewritten for the set without ray tracing too, when that gives a better picture or a cheaper frame
  with the stand-ins' output (the user, 2026-12-09). Such a file is used only with ray tracing off.
- A program that traces rays and has no file here has its dispatches dropped with ray tracing off;
  the log names each once: `ray tracing off: a program that traces rays has no replacement without
  ray tracing`. That line is the list of what is left to do.

## How a file here is made

Start from the program's file in `../replace/` (its comments say what each site traces and what
the code after it reads). Keep its code, and put in place of each site's ray query (`TraceRayInline`,
the `Proceed` loop, the committed getters) what stands in for it: the same outputs, with the meaning
the code after the site gives them. Say at the top of the file, for each site, what stands in and how
it differs from the traced result.

A pass with no file in `../replace/` (a consumer, a miss pass) starts from its translation turned
into HLSL, the way the first set's files were made:

- **The translation a run makes, not `larp translate`'s.** Offline, with no host heap, the translation
  puts the heap view at slot 1 and clamps nothing; a run puts it after the title's slots (606783 in a
  heap of 1,000,000) and clamps to 606782 and 999999 (`../replace/README.md` "Bindings"). Take the
  program from a run (`LARP_SHADER_SAVE`, or the run cache's entry with its PSV0). The miss passes
  made from the offline one read every constant by place from the wrong view (runs c3nort4-10).

1. Its console container from the play cache's created programs
   (`Cache\pipelines\created-shaders.bin`: `VICPSHD1`, then each container as a u32 length and its
   bytes; the program's hash is the first 16 hex digits of the container's BLAKE3).
2. Its translation: `LARP_SHADER_REPLACE=<the first set's folder> LARP_EMIT_DUMP=<folder> larp
   translate <hash>.compute.cdxil --list` writes it as `<...>_Cs.dxil` and prints its interface.
3. `E:\CGBJ-deps\dxil-spirv\build\dxil-spirv.exe <dxil> --output <spv>`, then
   `E:\CGBJ-deps\dxil-spirv\third_party\SPIRV-Cross\build\spirv-cross.exe <spv> --hlsl
   --shader-model 66 --output <hlsl>` (both built from their official sources, 2026-12-09).
4. Its bindings restored as the translation makes them (`../replace/README.md` "Bindings": the
   heap arrays as `ResourceDescriptorHeap` reads, t252/t253 as raw buffers, user data at b0).

| Effect | Programs (first set's names) | Stand-in |
|---|---|---|
| Laser shadows | LaserLightShadowRaytracing | a miss (done: `32ed072b9f845048`) |
| Sun and light shadows | RTShadowTrace32*, TraceShadowRays_*, RaytraceShadows_* | a screen-space march (`sunshadows.hlsli`); the five CS_TraceShadowRays files' `lightshadows.hlsli` march of the title's ray to the light, a hidden point on the receiver's own plane no hit (lamps72; before it every ray was a miss); their counters at 0x1140, one block declared alike in the five `.inputs` |
| Sun shadows (distant) | RTDistantShadowTrace* (`a1b20bc47e3c9597`, `17829ac71aab4e8d`, `e8c962358d862e3f`, `afeea48bbb9913ad`) | the title's sun cascades first (`lightshadows.hlsli` `NORT_DISTANT_CASCADE`: cascade 2 where it holds the point, else 3, from the atlas at t240 and the program's own constants at table B +0x180; shadowed with chance 1 - lit), the march for every ray they leave lit and past cascade 3 (shadow73; its step's swept depth counts as the caster's; casc74: 12 of its 32 points over the first 16 m, for the small casters cascade 3 is drawn without; shadow77: from a receiver past 64 m the next 12 up to a quarter of its distance, at most 128 m), the shadowed share per band and `out_far` (past cascade 3 beyond 600 m); with ray tracing off the title's last cascade 1.75 times as far by its own extension (`larp-hle` `lastcascade.rs`, `LARP_LAST_CASCADE`); counters: a1b20 and e8c9 alike at 0x1080 (siblings75), 1782 at 0x10c0, afeea none since lamps72; the title's tile lists (who draws the screen's sun shadow: lists 0-3 are 191e and its siblings 65de, be6c, 804b; they and the eight of lists 4-15 read so far (4-7, four PPPC) all read the distant answer at table 0 +0x6e0) once a frame with a tile on list 18, 19 or 21 at 0x1100, one `more` block declared alike in the three (`nort_distant_lists`) (ray-tracing-off.md "Distant sun shadow from the cascades") |
| Probe sun visibility | IrradianceCache_ShadowTrace_WithFar (`f607780aa8e502d0`) | the title's sun cascades (`cascade.hlsli`: the atlas at t240, the constants 191e copies) |
| Sun cascades (no rays) | CS_ShadowRenderTiledCascades (`191ecaed66eea3b1`) | the first set's code; copies its cascade constants to u252 0xc00 and counts the white balance's estimates, the probes' colour and the baked LUT |
| Indirect light | ScreenProbes_TraceRays_*, Primary_GatherVBuffer and IrradianceCache_GatherVBuffer (plain), GatherAlphaVBuffer*, DeferredGather_* | screen-space tracing against the depth pyramid, the last frame's light, sky and ambient |
| Irradiance-cache probe rays | IrradianceCache_GatherVBuffer_WithFar (`b58eb3ca6ee46427`) | a march through the sun's cascades (`icmarch.hlsli`): entries, undersides and a ground plane as surface hits; a hit asks for its irradiance-cache cell (`icact.hlsli`); with switch bit 9 (`roomb58e`) each ray is walked through the camera's room's cells and the entry's rays that meet one are counted per entry (`icroom.hlsli`, the `openings` line for the tail's origin; `room_rays`); those that meet the room before any cascade hit are `room_sky`, and stay the title's misses (r86-r87's bit 10, `roomlightb58e`, gave them the met cell's light in the light form for a53a: removed in r88, neutral in c3nort88room) |
| Light mixer's cache lights (no rays) | CS_LightMixer_SampleIrradianceCache (`b957ea3d24638c72`, r87) | the run's translation's code (one light a lane: its SH from the irradiance cache's cells of its room's region); with switch bit 11 the brightest L0 of the camera's room's lights goes to b48d's day gate (`roomcells.hlsli` `nort_daygate`; `gate_lights`, `gate_over`, `gate_l0_x1024`, in 3592's block declared alike); with bit 10 too (`placedgate`, r88) a light the title places as the camera's fill (its record's word 6, bit 1) is left out of the gate (`gate_fill`): the bathroom's gate stood on the fill light alone |
| Irradiance-cache entries' rooms (no rays) | IrradianceCache_InsideGeometryCheck (`efc24eb5fd16cf7a`) | the run's translation's code (the title tags an entry with its rays' room from the resolves' hit counts, which without ray tracing stay 0: region 0, and b957ea3d24638c72 gives every light of a room SH 0); with switch bit 9 an entry more than 31 of whose rays met the camera's room in b58e takes that room (`icroom.hlsli`; `room_probes`, in b58e's block declared alike) |
| Primary entries' rooms (no rays) | CS_Primary_InsideGeometryCheck (`fb351395fc26d2d8`, r85) | the translation's code, efc2's twin (the title tags an entry with its rays' room where half of them hit a room's instance; without ray tracing region 0, and the mirror's lighting 6ae44005bc936404 gives every pixel of a room's instance no indirect light); with switch bit 13 (`roomprimary`) an entry takes the region 3592 found for its probe (`iproom.hlsli`; `primary_tagged`; r90: `tag_takes`, every entry handled, and `tag_turned`, those whose region is not the one carried over from the last frame; in 3592's block declared alike) |
| Primary probe rays | Primary_GatherVBuffer_WithFar (`3592426e3e9142d8`) | the same march and cell; the record takes the probe's own region. The white balance and b48d's misses read these probes. With switch bit 13 (`roomprimary`, r85; the `openings` line) each probe is given the camera's room, region 0 beyond an opening, for fb35, by its entry's number in this frame's table (the gather list's .y, r90) (`iproom.hlsli`; `primary_walked`); with bit 14 too (`closedprimary`, r87) a ray of a probe of the camera's room that goes out through none of its interior's openings before its end (`iproom.hlsli` `ipr_goes_out`) carries the room's light (the met cell's, else the room's mean) in the light form, for 2fe0 (`closed_rays`, `closed_met`, `closed_open`, `closed_luma_x1024`) |
| Primary probe rays' light (no rays) | CS_Primary_Shade (`2fe078146e7045ff`, r86) | the run's translation's code, CS_IrradianceCache_Shade's twin; with switch bit 14 (r87; bit 10 in r86) a light-form record with a miss's distance (3592's room ray) takes its RGB (`primary_lit`, in 3592's block declared alike); with LARP_COUNTS its up-going sky misses and their light over the outside's (`sky_up`, `sky_up_over_outside_x1024`) |
| See-through cells' schedule (no rays) | CS_Alpha_Schedule (`aab1b3c7248ee5de`) | the translation's code; with the camera in an interior, a cell before a room's surface (refl77: by the scene's depth behind it against the room's where kept, `room_by_depth`; else the map's tile; 36f0 alike), or one whose slice middle lies within `NORT_NEAR_ROOM` (1 m) of the camera whatever its tile (`roommap.hlsli`: what Jason holds), goes on 36f04a4ed0ad1d9b's list where the title lights it from the primary probes, unless the scene's depth (t241, else t242) is the sky's 0 behind it (blocks58; `room_sky`) |
| See-through cells' rays (no rays) | CS_GatherAlphaVBuffer_WithFar (`36f04a4ed0ad1d9b`) | the first set's code, every site a miss (the record of distance 10000 CS_ShadeAlpha lights by its sky texture times the record's tint). With the camera in an interior a missed cell before a room's surface is removed (no light) unless the sky is behind it; elsewhere its tint is the bounce light behind it over the sky's (`gi.hlsli`). One within 1 m of the camera before a surface is in the room whatever its tile and keeps the tint a cell off a room's tile gets from the light behind it (else beside it): over the sky's, toward 1 as open as it is (`nort_near_tint`; `near`, `near_own`, `near_t_x1024`) |
| Missed probe rays (no rays) | CS_ScreenProbe_RayMiss (`b48d48f8304e5bd3`) | the translation's code; marches the screen, fills a room's rays from the light kept in the room's cells (`roomcells.hlsli`; a hit on a face the room's pixel lies behind is none, `rc_hit`, and with the camera outside every room's pixels but a portal's teach the cells, `rc_learns`: room72), and gives a ray that goes out through an opening the outside's light, by day from the probes beyond it (`openings.hlsli`), where they give none from its pixel's first-try point (the title's second try there): as much of it as the opening covers of the ray's cone (a 64th of the sphere; the rest the fill), and once the ray's bin of opening place and way out has settled, that bin's light per unit of the outside's times the frame's outside (`roomcells.hlsli` `rc_day_*`; ghost59: `day_kept_off_x1024` counts it; room73: with the camera outside no lookup beyond, the bin as kept inside, and the facade put for 06bb, aab1 and 36f0, `rc_facade_put`). With switch bit 11 (`nodayb48d`, r86) and the camera in a room whose cache lights bring the day in (r87's day gate: b957's L0, `roomcells.hlsli` `nort_daygate`) no ray is a day ray (the fill or its hit; `day_switched`, was `day_kept`; below the gate `day_gated`); the camera's room's fill against all fills (`fill_room_luma_x1024`, r88). With switch bit 12 (`seenday`, r95; with bits 10 and 11) the day bins of the camera's room's openings hold what the camera's picture shows through them: the day rays of a room without a light of its own take it (`roomcells.hlsli` `rc_day_ray`; `day_own`), and where the window lights pass the gate the rays from the back of a thin surface in an opening (`rc_thin_ray`, `openings.hlsli` `nort_opening_at`; `thin_rays`, `thin_luma_x1024`). The sky dome's bins out of view keep their light (`roomcells.hlsli` `rc_dome_step`, r90; r88's bit 15; `dome_rail_x1024`, word 24, what its rail moved them by). Copies the cascades' constants where 191e does not run, and keeps the meter (`meter.hlsli`) |
| White balance, last step (no rays) | CS_ColorDownsample (`b0095eb50222e808`) | the translation's code; stores the camera's room for the others (`roommap.hlsli`) |
| Probe light's temporal blend (no rays) | CS_ScreenProbes_TemporalResolve (`34fb51b8a0312e82`) | the run's translation's code; with a view at its t245 (the `.inputs` line; only its size counts; on unless `LARP_REPLACE_INPUTS` says off), the camera in a room and the pixel a room's (by its depth against the room's where kept, else its tile: refl77 `nort_room_at`, `roommap.hlsli` `room_by_depth`), it blends history and new light in linear light, not in the title's square roots above 1, and by day (the room cells' day share of the outside's light; nothing below 0.01, so none in the evening's end and at night) a pixel of 14 frames of history or fewer, below its class's most and growing or reset, takes as its new light (p x mean + new) / (p + 1), p the day share times (most / N - 1) so its own light counts 1 / most as in a settled pixel, mean the history of the places 16-128 pixels beside it (where none and the last frame hid its place behind something nearer, 256 then 512: turn71, not a wall a fast turn brings into view) of its class (the title's, bits 6-7 of the frames' word) with 1 frame or more, weighted by them, and the last depth (t245) within a tenth of its own (`nort_seed`, ghost57/58/59, against the shadow images behind Jason; held only on a camera's far jump, over 4 m (openings.rs `FAR`), bit 1 of b48d's hold word; young, seeded and their share off counted at 0xde0); at any hour a pixel of no history (the strip a turn shows) or a young one takes this frame's mean of its surface 16-128 pixels off, and the seed's mean is held within 1.25 of it (settle73 `nort_now`; asked and answered at 0x478 and 0x638); outdoors the title's blend stays. `LARP_REPLACE_INPUTS=alternate:<s>` with `LARP_REPLACE_INPUTS_ONLY=34fb51b8a0312e82` switches it alone. `NORT_RESOLVE_TITLE` compiles the translation alone (the build never does) |
| See-through layers' reflections, temporal blend (no rays) | CS_TemporalResolve1_Alpha (`34992f2b65a789a5`) | the run's translation's code; a miss on a pane 1 m or more off reprojects at the pane, not at 10000 (glass71); a pixel with a layer it would store black takes this frame's light of the same pane on the nearest ring (by the title's half size, glass73), else the reprojected history, never the history at its own place (`tr1fill.hlsli` `nort_fill`); a lit store under a quarter of that light's luma takes it (`nort_floor`, glass73; the phone's specks, the trails beside the glass door's frame, ray-tracing-off.md "The phone's glass"); counters at 0x1000-0x103f |
| Emitters' brightness (no rays) | LightMixOutputCS_Scene_Emitters (`6a62009bc6a4146e`) | the run's translation's code; with the camera in a room, at any hour, an adaptive emitter's ambient luma is at least the room's light (pi on the SH's branch, 1 on the cache's; `lightmix.hlsli`; by night the room's lamps', phone67), so a screen indoors (the phone) leaves the palette's floor; that lift is kept (u252 0x11b8): a frame without its own (an unknown room, no room light) takes it for about 2 s, then it fades over about 1 s, outdoors at once; a screen within 3 m of the camera (the phone held, anywhere) or any in a room is backlit: its weight at least noon's indoor weight x noon's 2^EV / the frame's 2^EV, so the picture shows it as at noon at any hour (phone71); counters at 0x1040 (`lm_near`, `lm_held`: raised by the kept lift, `lm_backlit`) |
| Reflections | RaytraceVBuffer_*, PPR_Raytrace | screen-space reflections, the reflection probes |
| Particle collision | CollisionRaytraced | the depth buffer |

## `openings.hlsli`, `roomcells.hlsli` and `meter.hlsli`

- `openings.hlsli`: the openings of the title's rooms to the outside at `t244 space1` (the line `openings` in the
  `.inputs` file), whether a ray goes out through one and how much of its cone (`nort_opening_cone`), its way out of
  16, where beyond it the outside's light is looked up, and what each was last seen to let through; `nort_look` (r97, 06bb,
  switch bit 5) says what stands in one where a ray crosses it, learnt by place at 0x9b1d0, the state's end. Include it after
  `gi.hlsli`, with `NORT_PORTAL_NEAR` defined.
- `roomcells.hlsli`: the light of the rooms' surfaces by cells of 1 m in the world, behind the counters' 0x1180 bytes
  (head 0x1180, cells 0x11c0 on), then the day rays' light by opening place and way out (0x411c0 on, `rc_day_*`;
  then the switch's word and icroom's counts; `shader_replace.rs` `STATE_BYTES` is the end), and the rooms' light from the cells (0xe00). b48d puts, takes in and reads both; 06bb6e728c7c99bf gives them
  the outside's light: its upward rays by way out into the sky dome's 128 bins (4 bands by 32 sectors; the day bins' free word), whose mean over
  all of them is the outside's light whatever the view (sky74, `rc_dome_step`; the bins out of view keep
  theirs (r90; until then they moved by the mean step of those in view, which climbed under a still sky), but on a
  whole-sky change, 4 bins or more all off one way by over 2 log2, on a far cut 1; held within 1.5 log2 of what 4 bins or
  more in view keep, back 0.1 log2 a frame: dome-check76). Include it after `openings.hlsli`; after
  `gi.hlsli` alone it is only `rc_sky_put` and `rc_dome_*`. Its sums are named in b0095eb50222e808's `.inputs`: b48d's own line has its 32 names.
- `meter.hlsli`: the light on the screen at 0x2a0 of the counters' buffer, for the log's line of the same name, and the
  cascades' constants copied where 191ecaed66eea3b1 does not run. Include it after `nort_rooms` and `nort_is_room`.
- `tr1fill.hlsli`: 34992f2b65a789a5's fill (`nort_fill`: this frame's light of the same pane on the nearest ring of
  1-8 half texels by the title's half size, else the reprojected history; glass76: the mean as the title's filter
  weighs its samples, the brightest of 3+ left out), its floor for dim stores (`nort_floor`, glass73; glass76: of 2
  samples or more, and what it saw for the counter tr1_specks; glass-check76: a title's store standing
  alone over the pane's light scaled down to its brightest kept sample), a speck without history (`nort_uncovered`,
  glass77, glass-check77: the pane's light of 2 samples or more; the fill too takes 2 or more), a miss's reprojection distance (`nort_miss_t`, glass71: the pane from 1 m), the title's R9G9B9E5 packing (`nort_pack`) and a table entry's raw word as the
  translation reads it (`nort_table_word`). Include it after the translation's bindings.
- `lightmix.hlsli`: 6a62009bc6a4146e's ambient luma of an adaptive emitter (`nort_lm_ambient`: the room's light at any
  hour, from the cells' rooms at 0xe00 or the view's rooms' mean), kept at 0x11b8 by
  the dispatch's first group with the frame of group 0's room slot (`nort_lm_step`), the title's weight curve again for
  its counters and noon's backlit level (`nort_lm_weight`), the backlit screen's weight (`nort_lm_backlit`, phone71)
  and its sums at 0x1040. Include it after the translation's bindings; it includes
  `roommap.hlsli` and `roomcells.hlsli` (their defines alone).
- `b48d48f8304e5bd3.compute.hlsl` compiled with `NORT_METER_ONLY` is the title's pass with the meter and nothing else of
  ours (it binds no openings): for a run with ray tracing on, in a copy of the first set named by
  `LARP_SHADER_REPLACE`, with an `.inputs` file of its own (the t240 and t243 lines and a `counts` line). The build never
  compiles it so.
- `icroom.hlsli`: the irradiance cache's rooms without ray tracing (switch bit 9): b58e's walk of an entry's ray
  through the camera's room's cells (`icr_meets`, as `rc_along`; the cells' layout copied, a test holds it equal) and the
  count per entry behind the switch's word (`ICR_AT` 0x4b1d0, 32768 half words; `shader_replace.rs` `IC_ROOM_AT`), which
  efc24eb5fd16cf7a takes and empties (`icr_take`). The including file defines `ICR_BUFFER` as its u252 first.
- `iproom.hlsli`: the primary probes' rooms without ray tracing (switch bit 13, r85): whether a probe lies beyond an
  opening of the camera's interior (`ipr_beyond`, openings.hlsli's `nort_beyond_opening` copied: a test holds the two
  equal) and the region per primary entry behind icroom's counts (`IPR_AT` 0x5b1d0, 131072 half words;
  `shader_replace.rs` `PRIMARY_ROOM_AT`), which 3592426e3e9142d8 puts (`ipr_put`) and fb351395fc26d2d8 takes and empties
  (`ipr_take`), both by the entry's number in this frame's table (the gather list's .y: the title numbers the entries anew
  each frame, r90). The including file defines `IPR_BUFFER` as its u252 and declares `nort_openings` (t244), or defines
  `IPR_NO_BEYOND` (fb35).

## The fixes' switch

`flags.hlsli` (C3NORT fx78): one 32-bit word for the whole run's replacements, so one game run can show each fix off
and on in windows of a few seconds. `LARP_NORT_FLAGS=<mask>` (hex `0x..` or decimal, bits 0-15; unset: the default
`0xeba9`, below; `0x0`: every fix off, the old picture) holds it all run; `LARP_NORT_FLAGS=alternate:<s>:<mask>` gives 0 before the world's first frame
(the first with 1000 draws or more, as `LARP_REPLACE_INPUTS=alternate` finds it), then `<mask>` in the odd windows of
`<s>` seconds and 0 in the even ones; `LARP_NORT_FLAGS=cycle:<s>:<m0>,<m1>,..` (1 to 8 masks) gives 0 before the
world's first frame, then window k of `<s>` seconds takes mask k mod n (`cycle:6:0,0x1,0x3,0x30`: off, bit 0, bits 0+1,
bits 4+5, again), so one run shows several sets against the same off windows. A mask with a bit above 15 is refused
in every form (a WARN; the word stays 0). The log says the word at the start and at each window:
`nort flags: 0x21 (window 3) [room06bb+doorsees06bb]; was 0x0; the card held 0x0 (copy n) at the newest copy back`, and
every 30 s `nort flags on the card: ...` (the word the newest copy back found against the one wanted and written: the
switch's self-check). Read each window's state from its own line: a 30 s counters line straddles windows.

- The word lies in the counters' buffer at `NORT_FLAGS_AT` (0x4b1c0, past the day rays' table; `shader_replace.rs`
  `NORT_FLAGS_AT`, a test holds the two equal). larp copies it there from an upload slot behind the first submission
  after the word changes (with the counters' copies back, `counts_copy`); every dispatch of a later submission reads the
  new word. A window's first frame may still read the last window's word in the passes of its first submission, and an
  async pass running across the write may too: leave a window's first frame out of a fault's measure.
- A fix: `if (nort_flag(<bit>)) { the fix } else { the old path }`, with a counter (the file's `counts` line) that adds
  only in the fix's branch, or, where the off windows must show the fix's case exists, one word that counts the case in
  both states (in fx78 559d's `settled_mixed`; none now): the run reads each window's state from the log. Bits:
  0 `room06bb`, 1 `pane06bb`, 2 `seed34fb`, 3 `skyshare06bb` (r91, with bit 0; round 78's `him_b48d` had the bit and was
  retired: his pixels have an instance and a room, so it could never act on him), 4 `flatfill` (r96: b48d, a pin and never a
  default: by night a cell gives its room's mean light), 5 `doorsees06bb` (r97: 06bb, with bit 0: what stands in the
  opening a reflected ray leaves by), 6 `trail34fb`,
  7 `daycells` (r94: b48d and 3592, a cell of the rooms never lit by day gives the room's light by day; r97: inside,
  by the settled daylight alone, and the openings' light goes into the cells), 8 `paneroom`
  (r94: 06bb, with bit 0: a pane's closed ray takes the room's cells' mean; r96: a lying pane keeps the light beside it), 9 `roomb58e`,
  10 `placedgate` (r88), 11 `nodayb48d` (r86), 12 `seenday` (r95: b48d, with bits 10 and 11, the
  daylight the picture shows through a room's openings; r90's `oldprobe` and r88's `ownopening` removed), 13 `roomprimary` (r85), 14 `closedprimary`
  (r87; r86's `young06bb` removed) (`NORT_FLAG_<NAME>` defines); 15 `lampcap` (r96: b48d, by night a cell gives 4 times its
  room's mean at most). Out: fx78's `edges559d` (4) and `casc0873` (5), r94's `panewall` and r88's `stilldome` (15), fill80's
  removals of b48d's stand-ins (7 and 8 until r87). Bits 10 and 11 count apart
  (`gate_fill`; `day_switched` and `day_gated`) and may be set together. A new bit: its name in
  `flags.hlsli`'s list and define and in `shader_replace.rs` `FLAG_NAMES` (a test holds them equal).
- The default (r88, r95, r98, `shader_replace.rs` `NORT_FLAGS_DEFAULT`): with `LARP_NORT_FLAGS` unset the word is `0xeba9`, all
  bits but 1, 2, 4, 6, 10 and 12, the fixes the runs adopted (`docs/topics/ray-tracing-off.md` "The fixes' switch"); the log says
  `nort flags: 0xeba9 (default, all run: LARP_NORT_FLAGS unset; 0x0 is the old path)`. Bits 1, 2, 4 and 6 stay off
  (pins, or no run has shown them help), 10 and 12 too (with 5, 7, 8 and 15 on the doorway's trail comes back). `alternate` and `cycle` still give 0 before the world's first frame and in their off windows.
- Only a counting file reads the word (larp binds u252 to a file whose `.inputs` has a `counts` line; the build then
  defines `LARP_COUNTS`). Without it `nort_flags()` is 0: the old path.
- u252 is declared once per program (dxc refuses two resources at one register). `flags.hlsli` reads
  `NORT_FLAGS_BUFFER` if the file defines it (its own declaration, before the include), else `gi_counts` when
  `roommap.hlsli` came first (`gi.hlsli` includes it), else `larp_counts`, declared there under the
  `NORT_LARP_COUNTS_DECLARED` guard. So include it after `gi.hlsli` / `roommap.hlsli`; a file that declares u252 itself
  without that guard (191e, 3592, b58e, efc2, f607, fb35 `larp_counts`; 3499 `nort_counts`) first defines `NORT_FLAGS_BUFFER`.
- The names `nort_flag`, `nort_flags`, `NORT_FLAGS_*` and `NORT_FLAG_*` are this file's: no other global may take them.

## Wave operations

**Never decide anything by a wave operation on a value that comes out of a branch** (a hit, a put, a
missed ray), and least of all `WaveActiveCountBits(ok)`. dxc (1.10.2611, the play build's) may copy
the operation into both sides of the branch, each then over its own lanes only: on the side where `ok`
is false it counts `false`, and a wave whose first lane is there sees 0. `gi_room_put` lost five rays
in six that way. Sum the count together with the data in one `WaveActiveSum` of a vector, and look at
the program (`dxc -dumpbin`): no `waveAllOp(i32 135, i1 false` and no sum of a constant 0. The test
`no_wave_operation_of_a_counting_file_is_of_a_constant` looks at every counting file.
