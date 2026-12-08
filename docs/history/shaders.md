# History: shader translation, pipelines, cache, warm

Newest first. One entry per item. Grep before trying something.

## 2026-12-05 C2PIPE 3: user words no record lists, sizes of images, dead registers at joins (translator v20)
- "Two computed terms" (188) was mostly user SGPRs past the listed parameters: the console
  packs every root parameter from dword 4 (all 43 programs with gaps fit only that), heaps
  after; core 2 fills the unlisted words from the title's own root signature (list slot 33).
- Lowering: an image's first half read for its size (370), cubes, `clamp` on integer add and
  subtract, DPP compares, packed literals; wave32 `s_mov_b64`/`s_or_b64` of mask halves are
  masks; joins with a dead register (a spill slot's old descriptor dword, or its copy) take 0;
  VCC above the initialised SGPRs is 0; XOR swaps may read `b` between the XORs; `s_bfm` exec
  rows; one join budget (4,096); BDD limit 2^22; a value read where it is not made refuses.
- Book census (21,865): compute 4,484 of 5,474 emit, validate and make (v19 4,052); 0 stopped
  emitting; 990 left, 460 of them "a lane mask holding lanes elsewhere read as data".

## 2026-12-05 C2PIPE 2: the warm's 480 refused compute programs; one wait budget (translator v19)
- `warm --check --used` refused 480 compute programs that only the book holds (not in
  shaders.rpf, so the rpf census read 0). `probes\Census-Book.ps1` runs the census on the book;
  `translate` prints a `failed` line over every stage. Book, main b694dd1: 1,508 failing.
- Tracker: made-raw typed views by offset, XOR swaps as moves (`ir::unswap`), table addresses
  with two computed terms and a `src_scc` carry, parked `s105`/`vcc`. The 480: tracked 91 ->
  354, "changed after loading" 254 -> 7, pipelines 0 -> 20; the rest stop in lowering
  (masks read as data, descriptor words read as data) or at two-term addresses. Book: 1,508 ->
  1,422 failing, none lost, 23 programs' DXIL changed (hence v19).
- Warm: an untranslatable shader is not marked done. rb3's drop with `made=true`: a second
  thread waiting in the same frame got 0 of the shared budget (`FrameBudget`: one end for all).

## 2026-12-05 C2PIPE 1: every program validates and makes its pipeline (translator v18)
- `7f61193d` (`weatherParticle:CS_BeginUpdate`): E_OUTOFMEMORY in every run, an assertion in
  NVIDIA's compiler (`nvgpucomp64.dll`) on a group-shared atomic add of `0 - x` (bisected on
  patched console code, then DXC HLSL); now an add of `waveReadLaneFirst(0) - x`. The NVIDIA
  shader-heap VA profile setting (0x001ABC0F) changed nothing.
- 71 mesh programs past 32 KiB: the console's packed-half parameters were two 32-bit rows each;
  now carried as its dwords (`H16_*`), the pipeline's pixel program reading them per vertex.
- Census of shaders.rpf (core 2, 32 lanes, 26,084 programs): 1 pipeline and 71 validator
  refusals before, none after; only those 72 programs' DXIL changed.
- Core 2 calls wait for a pipeline being made (10 s a frame) instead of being dropped (one a run:
  rb1a, rb1b, p1fixa: a variant first drawn in play, made 12-54 ms later).

## 2026-12-05 C2GEO round 8: precompiled host pipelines started by their key
check6 still made 372 drawn-before host pipelines at the draw (check5 477), each a parent new to
`early-variants.txt`. Round 6's cause (unread words varying run to run) was not it: the decoded
parent follows from the host key. The cache's census after check6: 3,100 of the early list's
booked keys (2,568 mesh) sit under no listed parent, drawn only while lists were keyed by bytes;
each run draws a few hundred of them. Precompiled pipelines now also start, at creation, every
seen set of targets whose host key an earlier run drew. No list is relisted.

## 2026-12-05 C2GEO: precompiled parents keyed by their decoded state
Each run listed 350-520 precompiled parents new to `early-variants.txt` (check2 47,022->47,540,
check3 ->48,055, check4 ->48,405, book1 48,441->48,784) while the early list stayed at 10,247 keys
and the book took nothing new (book1: made 0, loaded 3,995): the same host pipelines under parent
keys that hashed the register block's and records' bytes, unread words included. Their host
pipelines were made at the first draw and, under core 2, dropped ("still being made", mesh
programs, 0.2-0.5 a frame at check4's Key Lento shot). The parent now hashes the shaders and the
decoded state. The 1,549 early keys missing from the book are not this: book1 drew none of them.

## 2026-12-02 C2RS: core 2 translations say their reach (`core2-v3`)
- `core2::Reach` per program (root views' bounds, reads by address, structure walks) in the
  cache's `RCH1` trailer; the card-read set uses it ([core2-read-set](../topics/core2-read-set.md)
  "Reach from the translator"). Core 2's cache must be refilled (victory shaders + warm, RT on).

## 2026-12-02 W2: the lighter lowering (`core2-v2`)
- Branch `worktree-agent-ac9a89bc44f0e6c90`. One window per base, no crossing path, records
  read once; placement keeps allocations off 4 GiB lines. Family B DXIL 917 → 453 KiB, compile
  ~42 → ~7.5 s (core 1 ~6); 71 slowest compute programs 60.3 → 32.8 MB DXIL (core 1 29.0).
- Corpus unchanged in coverage; core 1 byte for byte the same. Kept.

## 2026-12-02 C2W: pipelines second pass (run core2j)
- Branch `worktree-agent-a40edacf36446764e`. core2j: ~1,850 draws a frame dropped, ~1,200
  pipelines pending; 1,228 stuck with 2 workers = the slow lane's cap (`slow_limit()`); fixed by
  `make::idle_takes_slow` under core 2.
- Warm never filled the host library; the driver's DXCache does not keep the largest pipelines.
  Fixed: warm parts merged into `host-pipelines.bin` (`known::merge`); `victory warm --check`.
- Offline reproduction on a copy of the cache: 513 of 600 load from the library after the fix.
- 480 early-list pipelines have a compute shader that does not translate under core 2; 518 left
  out by `VICTORY_BVH_BUILDER=0`.

## 2026-12-02 Core 2's pipelines and its 660 ms frames (run core2f)
- Branch `worktree-agent-ab49b43cb3cda81f4`. core2f: ~660 ms frames, card 98 % idle, ~1,850
  draws a frame dropped for "no host pipeline", >1,000 pipelines being made throughout.
- Causes: the cache had core 2's own `known-shaders.bin` (4,131 of 21,865 containers), so 3,845
  pipelines lacked a container (books merged); title threads waited for and stole pipelines
  (core 2 policy now: no budget, no steal); requested pipelines starved behind early ones
  (`REQUEST_WORKERS`); core 2 DXIL compiled 1.9-8x slower (led to `core2-v2`).
- Also found: the page sync cost ~8-9 ms at every submission, `GetWriteWatch` ~1 ms per GiB
  watched (see history/core2-sync.md).

## 2026-12-01 Twin form with EXEC per console lane for every wave64 program (`twin-exec`)
- 23 wave64 programs were refused on 32-lane hosts (`no wave32 lowering for this wave64 program`;
  dispatches dropped: particles, decal trails, hair shadow masks, ...); 41 took approximate forms.
- Forced twin before: all 23 lowered, but two 32 KB-LDS programs failed validation and five with
  barriers had them as fences only (loops closed by plain jumps). Fixed (`twin_base`,
  `with_jump_exits`); twin tried after the exact forms for all. 39 of 41 approximate ones moved
  to it. Translator 10 -> 11. Not yet run in game (unverified).

## 2026-12-01 Graphics programs that did not load: PSV0, geometry, mesh past 32 KiB (`gfx-load`)
- 17,597 vertex/pixel/mesh refused for `PSV0` (our string table wrote repeated semantic names
  once; checked against DXC 1.6.2112 and 1.8.2405 assemblers): fixed, all validated. Not a
  validator-version matter.
- 195 `GS_VoxelizeGeneric` translated to geometry shaders; the title never makes them, so they are
  not the blue band's cause. 71 mesh programs past 32 KiB: fitted per pipeline to what the pixel
  shader reads. Translator v11 (17,668 translations changed): refill once.

## 2026-12-01 World-start drops cut (warm-drops `8ac69f3`, `163f25d`)
- Up to ~1,300 direct and ~3,000 indirect draws a frame dropped for ~20 s at world start, even
  with a warm cache: lasting black blocks and speckled skin. Early variants
  (`early-variants.txt`): 857 -> 2,017 pipelines start early. Dynamic slots 2^19. Drops named in
  the log every 5 s; expected launch messages at info.
- Blocks round the player's outline (runs recedge 495 drops, mergemain 488: blocks; fgshots 11,
  recedge3 6: none): a cold pipeline cache, not a bug. Not frame generation, not the strand-hair
  passes (skiphair). Pickup's missing doors: no drop explains them (unverified, needs a spawn).

## 2026-12-01 Black boxes and missing NPC skin: pipeline state, not the view heap
- Derived pipelines (0x1b8) from precompiled bases (0x1c8) were refused (~42,700 a run): NPC skin
  missing. Fixed in `create_derived`. `GraphicsState::precompiled` read `CB_TARGET_MASK` at 0x78
  instead of 0xcc: depth-only proxies wrote colour (black boxes). Offsets checked offline against
  2,408 + 9,306 pipelines. Both faults also in pure upstream.
- Wave32-only: `CS_TransmissionVolumetrics_Tiled_LocalLights` (6f225b64) lost its skips over
  light loops (black rectangles on water; `ir::without_skips` keeps them); BVH unpack box programs
  must start with lanes past the count off (blocky RT light).

## 2026-11-28 Twin lanes for the defrag program (translator v4)
- `02384a60` cost 21.1 ms of card a frame: one group of 128 threads scanning 358,656 elements, its
  two 32-lane host waves meeting on an LDS counter ~100,000 times. v3 (`lower.rs` `pair_meeting`:
  first active lane adds and polls, others `WaveReadLaneFirst`) 17.3 ms, checker MATCHES.
- v4 `VICTORY_WAVE_TWIN` (`lower::with_twin_lanes`, `emit::twin`): host lane l holds console lanes
  l and l + 32, so nothing meets. Checker MATCHES (64 invocations); gputwin 1.61-1.67 ms; release
  −4 ms a frame. Kept, on for this program (`1` for all `widen` takes; `0` off).
