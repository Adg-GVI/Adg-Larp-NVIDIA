# Upstream, forks and credits

Where this tree comes from, how it merges upstream, and whose work it carries. The project's
own README: `README.md`.

## Lineage

- **VIctory** (github.com/Marvisak/VIctory) by Marvisak and contributors: the loader, runtime
  services, the Direct3D 12 back end and the shader recompiler. GPL-3.0-or-later. (unverified)
- **fxceless/victory-fork**: the fork the AMD line started from (its README: below,
  "fxceless"). (unverified)
- **The RX 7900 XTX fork** (github.com/avatarmanz/VIctory-7900XTX, base of the old
  `README-base-line`): speed on AMD RDNA 3. On 2026-11-25 (i9-12900K, 64 GB, 7900 XTX, 1440p,
  Series X profile): menus 30 fps; prologue 50-75 ms; boat mission 46-53 ms; street chase
  100-165 ms; flying 42-57 ms; 41 min without a crash; 40-46 GB private memory (64 GB RAM
  advised). Started at 280 ms two days earlier. Its changes: list calls written down and
  translated by our threads (`VICTORY_THIN`); submissions prepared by our thread and joined
  (`VICTORY_ASYNC_SUBMIT`, `VICTORY_JOIN_PARTS`); shader output returned by changed dwords on a
  thread of its own (`VICTORY_RELAY`, `VICTORY_LAND`); buffer fills on the card
  (`VICTORY_CARD_STEPS`); cheaper write catching (one view opened at a fault, resting blocks,
  title code that looks before it writes); textures on a copy queue of their own (ended a device
  loss every ~15 min); boats float (texture read-back); frame record and replay. (unverified)
- **cool_fox** (codec-d/cool_fox, codec_d's Windows build, launcher `Play-VIctory.cmd
  pareto-residency`, cache `%LOCALAPPDATA%\VIctory\cache-pareto`): the zips are this tree's merge
  base (git now: remote `origin` = alienists). Upstream wins conflicts; strip CR first. (unverified)
- **This tree, Adg-Larp-NVIDIA**: the NVIDIA (RTX 5090) line; core 3 (larp) only since 2026-12-06.
- Reference only, never merged: the Whiplash-Gta6 tree (below, "Whiplash").

## larp (core 3's upstream)

- larp: a VIctory fork (GPL-3.0) whose author shares zips; core 3 is its tree, at the
  repository's root since 2026-12-06 (in `core3/` before) ([core3.md](core3.md)). Branch
  `larp-upstream` holds each zip as one commit, the zip's tree at its root.
- **Taking a new zip:**
  1. Extract it into a new empty folder (untrusted input).
  2. In a worktree of `larp-upstream`, replace its files with the zip's and commit "<zip> as
     received".
  3. On main: `git merge larp-upstream` (both trees at the root now; git follows the move out of
     `core3/` by rename detection, unverified for the first zip after the move).
  4. Read the diff before building.
- Larp's own credits (VIctory, XCL, Darner for mouse and keyboard) are in `README.md`.

## Credits

This is a tree of other people's work with more on top. The history is kept, and commits taken
from elsewhere name the commit and its author.
- **VIctory** (Marvisak/VIctory) by Marvisak and its contributors.
- **fxceless/victory-fork** and the people whose pull requests it carries.
- **DexNom/VIctory**: ray tracing fixes, cube gradients, sparse textures.
- **Belobug/VIctory-Belobug-AMD**: the ambient light idea, pipeline workers, and work by
  romainhedouin.
- **FQY55kai/ZJOU-VICTORY**.
- **myokex/victory-amd**: the guard over every view of a page (with Spexivus, joroyt and
  tightfall), and Joshua Odom's reads into title memory.
- **Geckomacabre** and **cxy0072019-sketch**: the texture read-back.
- **avatarmanz/VIctory-7900XTX** and **codec-d/cool_fox**: the AMD speed work and the Windows
  build this tree merges from.
- **XCL** (ivall/xcl, GPL-2.0-only) was read for how the same title behaves under another layer;
  no code of it is here.
- **DLSS Ray Reconstruction** ([ray-reconstruction.md](ray-reconstruction.md)): larp-more-better's code, DropIt's
  hold, and by larp-more-better's own notes rickestrickster/larp v1.3.0-rr-release before them (GPL-3.0-or-later).
- **Raw reflections** under it: Beer's, as larp-more-better 0.8.1 has them (on CuddlyBlanket's larp-frontier; GPL-3.0-or-later):
  the places in the title, the programs' edits, the weighting, the distances, the water and glass guides.
- Z-ROX (`mods/zrox/`): its own README and attribution headers ([zrox.md](zrox.md)).
- Changes were made with Claude Code.

License: GPL-3.0-or-later, as VIctory (`LICENSE`); the files not covered are named in
[asset-policy.md](asset-policy.md).

## Whiplash (another team's fork; reference only, never merge)

- Same base as ours (`9c6e376`, the team tree of 2026-11-27), copied 2026-11-30. ~370
  conflicting hunks in 43 files (`watch.rs` 109); nothing measured better here. Take single
  features behind a switch, measured here. (unverified)
- Where: `E:\Whiplash-Gta6` (no git history); local branch `whiplash/snapshot` (`4e9e9dc`, not
  pushed) with their docs under `docs/whiplash/` (`findings.md` FIX-nn/BUG-nnn,
  `external-rd-roadmap.md` from ~54 ms in the prison on an RTX 5090, ...). Compare a file: `git
  diff 9c6e376 whiplash/snapshot -- <path>`; their switches (298 not in ours on 2026-11-30): `git
  grep -ohE "VICTORY_[A-Z0-9_]+" whiplash/snapshot -- crates apps`. (unverified)
- Their launcher `victory play` (`apps/victory/src/play.rs`; F1 settings `host/menu.rs`, F3
  stats; `victory preload`); caches under `%LOCALAPPDATA%\victory`. (unverified)
- What they have that we lack, by area (their file names):
  - memory/copies: `VICTORY_GPU_RESIDENT` (`gpu_owned.rs`: card-written buffers stay on the
    card, a `PAGE_NOACCESS` trap fetches 64 KiB on CPU touch), `VICTORY_GPU_READONLY_SPLIT`
    (`gpu_ro.rs`), `VICTORY_SOFT_VIEWS=copies`, `VICTORY_WC_NO_BACK`, `VICTORY_SPLIT_DISPATCH`,
    memory knobs for 32 GB PCs (`VICTORY_SLOT_EVICT*`, `VICTORY_VRAM_BUDGET_MB`, ...), sparse
    buffers (`sparse_buf.rs`); (unverified)
  - tables/heaps: `VICTORY_CUT_TABLES`, `VICTORY_LIST_ALIAS_EXACT`, `VICTORY_HEAP_SYNC_AT_SUBMIT`
    (ours `VICTORY_HEAP_SYNC_AT_CALL`), table memo variants; (unverified)
  - textures: `VICTORY_TEXTURE_RETRY`, `VICTORY_SWEEP_WRAP`, `VICTORY_PRELUDE_UPLOADS`,
    `VICTORY_TEXBACK_ASYNC`, ...; (unverified)
  - shaders: paired-lane wave32 with an allowlist (`VICTORY_PAIRED_ONLY`, their face/hair fix
    BUG-017; ours runs twin waves), `VICTORY_LEAVE_OUT`, translation switches
    (`VICTORY_LDS_BOUNDS`, `VICTORY_NAN_EXACT`, ...); (unverified)
  - their ambient stand-in (R27/P26 paths); DLSS, FSR 3 frame generation, display modes, boot
    videos; DualSense, mouse, key file, DirectStorage and audio knobs; Aftermath, PIX markers,
    NaN meter, graph dumps. (unverified)
- Tried here 2026-11-30 (ported, then deleted at the user's word): `VICTORY_BUFFERS_AHEAD`,
  `VICTORY_ASYNC_PSO_SAVE`, `VICTORY_EARLY_DEPTH`, their stand-in. Runs wl1, wl2: no gain (the
  frame is the CPU's; async PSO saves +1.27 ± 0.72 ms); their stand-in looks about the same;
  flipping stand-ins within a run breaks the picture (compare whole runs only). (run wl2)
- Worth a look later: `VICTORY_GPU_RESIDENT`, then `VICTORY_GPU_READONLY_SPLIT` (measure our
  copy-back share first). Do not take `VICTORY_RIPE_BLOCKS=0` (drops our guard against the device
  loss of runs n08/n11) or `VICTORY_LEVELS_ON_DEMAND=1` (a loss here: 69-74 vs 57-65 ms). (unverified)

## fxceless (the fork the AMD line started from, 2026-11-25)

- On an i7-14700KF / RTX 4070 12 GB: boots, menus 30 fps, the opening cutscene and the prologue
  render; 2-4 fps (420-450 ms, 240-350 with `VICTORY_RELAY=2` or `VICTORY_LATE_WAIT=3
  VICTORY_WIDE_BACK=1 VICTORY_CARD_BUFFERS_MIN_MB=1 VICTORY_CARD_BUFFERS_MB=1024`); everything in
  shadow black (no RT); ~24 GB of memory in play. (unverified)
- Its changes we carry: descriptor records the title copies as plain bytes mirrored before every
  submission (PR #305 by Flyander; ~40,000 records a frame); buffer views off an element get a
  copy of their own; room kept for a world's first-frame targets; guards over every view of a
  physical page (`VICTORY_VIEW_GUARD`, on; myokex `c6dc4d8`, after PR #115 by Spexivus, joroyt,
  VIctory #1122 by tightfall); kernel reads read beside (Joshua Odom `10ea38e`);
  `VICTORY_PAGE_WRITES=guards`; `VICTORY_DSTORAGE_RETRIES`; `VICTORY_FULL_CARD_PASS`;
  `VICTORY_CARD_ROOM_FOR_BUFFERS`; `victory translate --warm all --jobs N`; shader cache keyed by
  `TRANSLATOR_VERSION` (`VICTORY_SHADER_KEY=source` the old key); counters `VICTORY_MERGE_RACE`
  (none of 138,000 copy-backs), `VICTORY_WALLS_TRACE`, `VICTORY_CARD_ACCOUNTING`. (unverified)
- Rendering fixes then: meshlet culling read scene buffers as the wrong view kind; per-draw
  tables ran out (card hang); compute-packed light read back through empty copies; gathers at a
  named level read level 0; implicit-level samples outside pixel shaders (730 programs); rectangle
  lists, depth and stencil twins, texture read-backs; clean-up passes over translated modules
  (−43 % host instructions, ~20 ms of card a frame on that PC). An intermittent device loss was
  the pipeline library replaced while mapped. (unverified)
- Upstream VIctory then (2026-11-24, RX 6700 XT): world at 1-2 s a frame, unlit; shaders mesh
  8,765/8,765, vertex/pixel 12,550/12,592, compute 2,579/2,637. Upstream's debugging switches are
  in topics/workflow.md "Upstream's debugging switches". (unverified)
