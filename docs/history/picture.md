# History: picture faults (core 1) and how each was found

Newest first. One entry per item. Grep before trying something. Core 2's picture faults:
history/core2-textures.md.

## 2026-12-01 Black beach sand: console mesh records (X, 0, 0)
- Near terrain (meshlet tessellation: `MSTS_VS_TerrainTransformPassthrough`, indirect mesh draws of
  `MST_DS_TerrainTransform` + `PS_TexturedDeferred_11edf958`) missing from the G-buffer (54.5 %
  empty): the lighting lit zero albedo/roughness, a black mirror. The title writes records as (X, 0,
  0); the console's `D3D12XBOX_DISPATCH_MESH_X_ARGUMENTS` runs X groups; our clamps kept
  `min(y,1)`, `min(z,1)` = no group. Fixed: clamps give (X, 1, 1) (`indirect.rs`,
  `indirect/batch.rs`); direct `DispatchMeshX` already did.
- Found on the user's capture (`Record-Frame.bat`, Ctrl+F9) with `victory replay --pixel`,
  `--images`, `--skip-shader`. Not the cause: water-patch wave64 forms, the dithered fade. Proof:
  `indirect::tests::console_mesh_records_run_their_groups_along_x_alone`; replay with the fix 0.5 %
  empty. Same fix as #996 in the opengrip dev log (rentry.co/opengrip-gtavi).

## 2026-12-01 Boats jump in the loading screen's water scene: `SW_64KB_R_X` read-back
- One ocean 256x256 `R32_FLOAT` map is in the render XOR mode (128x128 block, pipe XOR of x/y bits
  7, 8); the tiler could not address it, so its read-back was dropped ("a texture copied back
  could not be tiled ... Swizzle(27)") and the CPU read a stale map. Now placed as XG does (test
  `victory-formats` `render_xor_64kb_textures_land_where_the_consoles_library_puts_them`). Not
  seen in game yet (unverified).
- Title: water setup image+0x1e49230 makes `DeepOcean_Variation%d_KeyFrame%d_Sim%d`; textures from
  image+0x2e66fd0, image+0x2e67a40; `OceanWaveSim` passes image+0x294f80, image+0x294db0, run
  from image+0x2e66900. If boats still jump: the unlocked loading scene steps 3-10 ms (A/B with
  `VICTORY_UNLOCKED=0`).

## 2026-12-01 The blocky band near the ground: final gather cut at 65,535 groups
- Runs rtallrun(2), snapband, recband, wideoff: a darker, bluer band below a staircase of 16-pixel
  tiles. Not RT cores, stage 1 or widescreen. `victory replay --pixel` on recband: values part at
  `CS_ScreenProbes_TemporalResolve_ReflectiveCaustics` (34fb51b8a0312e82); the probes and all
  rays were fine (7,060 trace groups = sum over 144 region-bins).
- Cause: `CS_FinalGather_0_1_1_0` (2dc364df5d3278b8) asked 86,152 groups, our clamp ran 65,535:
  2,578 tiles never gathered (old light). Fix branch `band-fix`: dispatches in pieces
  (`USER_GROUP_BASE_X`, translator v14, `VICTORY_INDIRECT_PIECES`).
- bandfix/bandfix2: ~3 fps while pipelines compiled (cache refilled, not warmed). bandfix3
  (AB 120 s): off shows teal 16x16 blocks under the edge, on they are gone.

## 2026-11-29 Water and boats: black tiles, glossy paint, face noise
- Black tiles round packages, hulls, lamps: the twin form of
  `CS_TransmissionVolumetrics_Tiled_LocalLights` (6f225b64) dropped skips over two light loops
  that never end with EXEC empty; `ir::without_skips` keeps them (translator v8; CPU executor: v8
  matches the console's 354 stores). Run combo1 clean.
- Near-black glossy paint with no BVH builder: reflection targets cleared to zero;
  `VICTORY_REFLECTION_CLEAR=mean` fills them with the stand-in's average light (`ambient.rs`
  `reflection_fill`), launcher default since run boatsmean. Unsettled: darker water in some frames.
- Face noise in the opening cutscene: textures being rechecked looked at first before a skin bake
  (`VICTORY_BAKE_CHECK`); clean since, not proven.

## 2026-11-28 Water black boxes found by one recording and offline replay (translator v6-v8)
- Recording `E:\VictoryRecord\capture-1` (boat, Ctrl+F9); all steps offline (`victory replay
  --retranslate`). Chain: `CS_TransmissionVolumetrics_GenerateTiles` (1aa247ed) -> tile list ->
  `_Tiled` (5dc3b259) -> `CS_Transmission` (cad2edef) draws a tile black where the volume is 0.
- v6: GenerateTiles' "without skips" form gave its two host waves overlapping list slots (~475
  tiles lost a run); it takes the twin form first now (`emit::TWIN_FIRST`). v7: 66 tiles still
  empty: an outer loop stopped where only some lanes passed (found with `VICTORY_PROBE_AT`,
  `VICTORY_PROBE_SHIFT`, `VICTORY_PROBE_GUARD`; the CPU executor `exec::tests::recorded_group`,
  `VICTORY_EXEC_GROUP` stored 63 lanes where the card stored none). v8: `_LocalLights` (6f225b64)
  lost skips over loops (`without_skips(.., loops)`). Not the cause: LDS sync
  (`VICTORY_TWIN_LDS_SYNC`), SDWA packing, EXEC algebra. Open then: lines at water edges.

## 2026-11-28 Reflections on glass, eyes and glasses too bright: stale reflection targets
- Found with pass snapshots (run snaprefl): the reflection chain's hit shading
  (`CS_RaytracingResolve`) is left out without a BVH, so reflection targets kept stale memory (a
  sky panorama). Not the cause: a cap pass after `CS_DeferredFallbacksAlpha_SkyProbe` (runs
  mirror2, mirror0; reverted).
- Fixed (run reflclear): before the first writer (`CS_DummyResolve`, `CS_RayBudgeting_Fill`;
  `ambient::first_reflection_writer`) the R11G11B10 UAVs are cleared once per host list
  (`draw.rs` `clear_stale_reflections`). Pixels whose rays hit now mirror black: led to
  `VICTORY_REFLECTION_CLEAR=mean` (2026-11-29). Run boats1: the reflection term is what vehicles
  look like.

## 2026-11-28 Translation census: what is inexact and what runs in play
- `VICTORY_HOST_WAVE=32 VICTORY_WAVE_APPROX_LOG=<file> VICTORY_LIST_DIGEST=1 victory translate
  --list` crossed with 3,283 bound programs: compute 25 untranslated (4 used), 41 approximate
  wave64 forms (26 used: shadows, irradiance cache, cluster lights, water foam), 195 geometry
  (none bound), 187 untraced resource entries. The common root: wave64 cross-lane work on a
  32-lane card. Led to the CPU executor, the in-game checker and the twin form
  (topics/shaders.md).

## 2026-11-27 Graphics status after the 0x1c8 fixes (run meshfix, prison cell)
- 0x1c8 made 25,450, refused 0; 0x1b8 56,964 (112 tag-5 records ignored: measured exact, the
  same stencil masks as tag 0); 0x218 ~1,200 (1,463 root-constant programs gated, later 0).
- RT without a BVH drops ~630 indirect + ~350 direct a frame (`CS_RaytracingResolve` ~315
  pipelines left out at use, `make::left_out`, through plain `create_compute`, not 0x218; the
  title asks no RT feature query, so there is no non-RT path to force). User decision: builder
  on (~28 ms CPU more) or off with the ambient stand-in.
- The card was full: `VICTORY_LEVELS_ON_DEMAND=1` in the launcher kept 13.7 GB of levels with no
  title memory mapped (`VICTORY_CARD_ACCOUNTING=1`, run wateracct); set to 0.
- `7f61193d` `CS_BeginUpdate` refused by the driver (E_OUTOFMEMORY), reproduced offline, never
  dispatched. Variants of 0x1c8/0x1b8 booked (`known::note`); "being made at use" are library loads.

## 2026-11-27 Plan for a perfect picture (phases A-H), superseded by core 2
- Done meant: native coverage (no silent drops), no structural corruption in captures of the
  fresh-save opening cutscene (`E:\CGBJ\backup\save-snapshot`; never the user's real save), clean
  logs, then frame time. Fix by failure class (refused at translation, wrong binding, missing host
  feature, wrong memory mirror), never by hash bisect.
- Phases: A root constants (on by default after the 0x1c8/0x1b8/mesh fixes; faces still mangled
  in capture `heapraw` after two `2b` alias fixes), B descriptor changed after loading (~959),
  C address model (two computed terms ~188, untracked high half ~82), D wave32 lane masks
  (~120-200; later the twin form), E host features and RT, F visuals, G frame time, H close-out.
- RT then: DexNom's shadow-ray kernels ported, never exercised in the tested scenes; 315 RT
  pipelines left out without BVH.

## 2026-11-27 Black boxes on characters after the upstream merge (prison cell)
- Runs 1-6: boxes whenever 0x1c8 was on (`VICTORY_PRECOMPILED=graphics`/default), gone with it off;
  0x218 off darkened the room (its ~1,200 compute pipelines light it). The root-constant gate was
  not the cause. Causes: 0x1b8 refused derived pipelines (no skin) and the register block read at
  wrong offsets (`CB_TARGET_MASK` 0xcc); mesh pipelines' registers 0x54 further (9,306/9,306
  match). Verified in game (probe-regsfix2, probe-meshfix).
- Same day: water patches from the wide form of `CS_TransmissionVolumetrics_Tiled`/`_LocalLights`
  (validates, not exact): reverted, `TRANSLATOR_VERSION` 2. White water start after cuts: open then.
- `VICTORY_LEVELS_ON_DEMAND=0` in the launcher (13.7 -> 6.2 GB of copies). Root constants on by
  default since (`VICTORY_FSPX_CONSTANTS=0` off): same picture and frame time in the cell.

## 2026-11-25 Faults fixed on the RX 7900 XTX line
- Boats sank: ocean height/displacement textures written by compute and read by CPU physics were
  never read back; Geckomacabre's read-back (fxceless f5c03f3b), `VICTORY_TEXTURE_BACK` (on).
- Device loss every ~16 min: a slot showed a texture before its upload ran; `VICTORY_SHOW_AFTER=1`
  (likely fixed, not proven). A rare lost write (6 of 200 stress runs): a view mapped between our
  guard look and our lock; none in 603 runs after.
- Blocky patches: indirect dispatches cut at 65,535 (lifted on AMD; see the band, above). Square
  holes in shadows: quad-neighbour wave reads with helper lanes (AMD). Cube reflections: DXIL `Log`
  is base 2; normalized codes one step off. Every ray missed: the dispatch flag "counts are
  threads".
