> **Archived 2026-12-06.** The README of cores 1 and 2 (`victory.exe`), whose code left the tree
> that day (it is in git history before the cleanup commit). Core 3 (larp) is the only system
> now: [README.md](../../README.md), [docs/INDEX.md](../INDEX.md).

# Adg-Larp-NVIDIA

**Adg-Larp-NVIDIA** is built on larp, a fork of [VIctory](https://github.com/Marvisak/VIctory),
a compatibility layer that runs an Xbox Series title on Windows from files the user supplies,
tuned for **NVIDIA RTX cards**. Since 2026-12-06 its base is larp (`core3/`, see
[core3/README.md](../../README.md)); the earlier cores (`crates/`, the team's upstream line
`codec-d/cool_fox`) are paused, and the sections below describe them.

**This repository contains no game files, code or assets.** You need your own
copy of the title. It is not affiliated with or endorsed by the game's
developer or publisher.

- **Target:** a steady **33.33 ms** frame (30 fps, the title's own cap) in the
  open world, Series X profile, with the picture right.
- **Test machine:** RTX 5090, Ryzen 7 5800X3D (8 cores / 16 threads), 64 GB,
  Windows 11, a 3440x1440 screen.

Last update: 2026-11-29.

## Where it stands

| | Now |
|---|---|
| Menus, videos, loading | 30 fps |
| Play on the boat, Chapter 1 (release build, ~4,000 draws a frame) | **51-53 ms** a frame; 5,000+ draws ~67 ms |
| With DLSS frame generation | two frames shown for each rendered one: ~36-41 fps shown from ~18-21 rendered |
| The card | ~28 ms busy a frame: no longer the wall |
| The processor | the wall: the submitting thread works ~47-54 ms a frame, all 16 threads busy |
| Ray-traced light | on through the launcher (`VICTORY_BVH_BUILDER=1`): the title's structure builder runs and its trace programs use the RT cores (run rtdrops3: ~7,000 draws a frame at 9-10 fps rendered, 0 dropped); without it, reflection targets cleared and a stand-in for indirect light |
| Translation | vertex, pixel, mesh and geometry programs all translate, and dxil.dll takes all but 71 mesh programs whose outputs pass D3D12's 32 KiB alone (each pipeline gets them fitted to what its pixel shader reads); compute: every program of `shaders.rpf` (the 23 wave64 programs that had no lowering take two console lanes a thread with EXEC emulated: run twinrun, 0 programs that do not translate, 0 draws dropped) |

Numbers are from runs of the user's save (`probes/Probe-Save.ps1`). The world
is not deterministic, so switches are judged only by turning them on and off
inside one run (`VICTORY_AB`), never by two runs side by side.

## What is different from the base

The base is the first commit of this repository (**CGBJ**, the team tree of
2026-11-27),
with upstream merged in on the same day (upstream won every real conflict).

**The picture**

- **The band of old, darker and bluer light at the bottom of the picture,
  fixed (cards other than AMD).** The screen probes' first tile list
  (`CS_FinalGather_0_1_1_0`, one group per 8x4 pixels) asks for 86,152 groups
  at 2864x1200; D3D12 runs at most 65,535 along a dimension, so the argument
  clamp cut it and the last 2,578 tiles of 16x16 pixels, the lowest of the
  picture, were never gathered. Such a dispatch now runs in pieces of at most
  65,535 groups, each told its first group: every compute program adds a
  host word to its group number along X (`USER_GROUP_BASE_X`, translator
  v14), direct dispatches loop on the CPU, and indirect ones are clamped into
  pieces in the batched clamp and run in one execution through a command
  signature that sets that word (`docs/topics/shaders.md` "Dispatches over 65,535 groups").
  AMD cards keep running them whole. `VICTORY_INDIRECT_PIECES=0`: cut at
  65,535 as before (a `VICTORY_AB` switch in diagnostics builds). Tests: `victory-gpu` `warp_wide_dispatches_run_in_pieces`,
  `batch_tables_place_pieces`, `wide_dispatches_run_in_pieces_of_every_group`;
  `victory-shader` `a_piece_of_a_dispatch_numbers_its_groups_from_its_first`,
  `a_count_of_threads_holds_across_the_pieces_of_a_dispatch` (all on WARP).
- **Every console wave64 compute program translates exactly for the card's
  32-lane waves (built and validated, not yet run in the game).** A program
  no exact form takes now runs as two console lanes a host thread, its
  per-lane branches and loops taken by the whole console wave as the
  console takes them, each lane under its own EXEC bit
  (`docs/topics/shaders.md` "Wave64 programs on 32-lane hosts"). The 23 programs the game dropped (GPU
  particle emitters, projected-decal trails, `CollectTriangles`,
  transmission volumetrics, hair shadow masks, `DefragHeap`, liquid trails)
  translate and
  validate, and 39 that took an approximate form (half-wave results) take
  it instead. `VICTORY_WAVE_TWIN_EXEC=0`: as before (only the named
  programs take the twin form). Tests: `victory-shader` `twin_exec_tests`
  (`VICTORY_TWIN_PROGRAMS=<folder>`: the saved programs that need it; the
  twin forms run on the card, the tests' default, and are skipped on WARP).
- **Black boxes over characters and missing skin, fixed.** The title's
  precompiled pipelines (device method 0x1c8) were built from the wrong
  registers (write mask, cull, winding, depth clip and bias); pipelines derived
  from them (0x1b8, ~57,000 a run) were all refused; mesh register blocks sit
  0x54 bytes later than vertex ones. Each read was checked against the title's
  own state for the same shaders: 0 refusals now.
- **Root constants on by default:** 0x218 refuses only the programs that do
  not translate (23 instead of 1,488).
- **Graphics programs the validator refused (translator v11, refill the caches
  once):** 17,597 vertex, pixel and mesh programs had a `PSV0` that shared one
  copy of a repeated semantic name, where dxil.dll wants one per element; the 71
  mesh programs over D3D12's 32 KiB of outputs are translated per pipeline with
  only what its pixel shader reads (both shaders); the 195 geometry programs
  (`GS_VoxelizeGeneric`, which the title never makes pipelines of) translate.
  See docs/topics/shaders.md "Graphics programs the validator refused".
- **Water:** no dark patches (an inexact wave64 form, refused again), no black
  tiles from the volume light (a skip the twin form had dropped: translator v7,
  0 of 7,542 tiles empty), and none around the mission's packages, boats' hulls
  and lamps (the local-light volume program ran light loops no console lane
  enters, which never ended: translator v8, refill the caches once); card
  memory 13.7 GB lighter with levels on demand off.
- **The ocean map the title's CPU samples now gets the waves (boats jumping
  in the loading screen's water scene; not yet seen in game):** one of the
  256x256 `R32_FLOAT` maps the wave passes write is in the render XOR mode
  (`SW_64KB_R_X`), which the tiler had no addresses for, so its read-back
  into title memory was dropped in every run ("a texture copied back could
  not be tiled ... Swizzle(27)"). That mode is now placed as the console's
  layout library (XG) places it on Series X, every element size, mip tails
  and array slices (Series S keeps it unaddressed). Each texture copied back
  is named once in the log: "texture copied back into title memory" with its
  address, size and mode. No switch: `VICTORY_TEXTURE_BACK=0` still turns
  the read-back off.
- **Eyes and glasses no longer mirror an outdoor sky indoors:** stale
  reflection targets are cleared before their first writer while there is no
  builder (`VICTORY_REFLECTION_CLEAR=0`: off; `flip:<seconds>`: on and off in
  turns, logged, for an A/B in one run). Known cost: what those rays hit mirrors
  nothing, so glossy paint looks dull and dark paint (the yacht, cruisers)
  near-black. `VICTORY_REFLECTION_CLEAR=mean` (the launcher's default since run
  boatsmean of 2026-11-29: outboard motors and dark hulls keep their sheen;
  `=1` gives the black clear back) fills those pixels with the surroundings'
  average light instead;
  `flipmean:<seconds>` compares it with black in one run.
- **Skin baked from the right bytes (lead, not yet confirmed in game):** the
  title bakes its characters' skin into textures of its own, from textures
  it streams in. One it fills after our upload, through another view of the
  same memory, used to be looked at again only 4, 16, 56, 176 and 576 frames
  later; a bake in between took the bytes from before (another texture's)
  for as long as the character lived: coloured noise over a face and neck,
  in some runs only. Now every bake first looks at all of them and uploads
  the changed ones (`VICTORY_BAKE_CHECK=0`: only the looks due in the next
  12 frames, as before). Each one found is a warning with `before_bake=true`.

**The frame**

- **The title's heap defrag program**, 21 ms of card time a frame, runs as two
  console lanes per host thread (`VICTORY_WAVE_TWIN`): **1.6 ms**, the same
  result to the dword. About 4 ms off every frame in play.
- Five list threads instead of eight, heap records every 1 ms, the card no
  longer kept awake: **56.5 -> 52 ms** in play.
- **Fewer hitches:** a thread waiting for a pipeline that no worker has started
  makes it itself (`VICTORY_PIPELINE_STEAL=1`, launcher); a first-use wait
  budget for play exists (`VICTORY_PIPELINE_WAIT_PLAY_MS`, off). In play each
  5 s window had 0-1 frames over 100 ms (99th percentile 77-83 ms). What is
  left is mostly the pass that uploads textures picked by index (85-195 ms in
  the frames that still hitch). `VICTORY_FRAME_PACE=100` logs every frame over
  100 ms with what happened in it, and present intervals every 5 s.
- **Copies in the card's memory, only those touched:** before each submission
  the submitting thread looked at all ~3,400 such copies for changed bytes, 17
  times a frame; now only at those written since (`VICTORY_CARD_PENDING`, on;
  `0`: all, as before). Measured in one run (perfab1, in-run A/B, 18 pairs):
  the submitting thread's "copies in the card's memory" 9.8 -> 8.0 ms a frame;
  the frame time's change was within the run's noise.
- **One fan-out instead of two or three (measured: no gain shown):** before a step that
  writes title memory, and at the end of a submission's steps, the fills, the
  textures due and the refreshes each woke the wide threads and waited for the
  slowest, one after the other. `VICTORY_FANOUT_JOIN=1` (off by default; a
  `VICTORY_AB` switch in diagnostics builds) does them as one fan-out at the
  same place; they read only title memory and each writes memory of its own,
  so their order among themselves does not matter. The frame lines say how many
  fan-outs a frame makes and how many the switch saved ("fan-outs over the wide
  threads per frame"). Run ab1 (in-run A/B, 9 pairs): ~78 fan-outs a frame off,
  ~69 on; the submitting thread's costs and the frame time moved within noise,
  so it stays off.
- **Heap records asked for at the title's call (measured: no gain, stays off):** the
  submitting thread waited 8.1-8.6 ms a frame ("submit: waiting for the heaps'
  records") for a round of the heap thread asked for when it prepared a
  submission, about 0.4 frame after the title's `ExecuteCommandLists`.
  `VICTORY_HEAP_SYNC_AT_CALL=1` (off by default; a `VICTORY_AB` switch in
  diagnostics builds, read once per call and carried with the submission)
  asks for the round at the title's call, on its thread, and the preparing
  waits for that one: the title wrote what the lists read before its call
  (the console's promise), so the round sees it. A submission behind a wait
  for a memory value, one joined with a part that has none, or one after a
  write of ours into a shader-visible heap since the call (landings, copies
  and steps at submission; `HEAP_WRITTEN_BY_US`) asks and waits for a round
  of its own, as before. The line "the heaps' rounds asked at the title's
  call" gives per frame the rounds asked, the submissions that used one (and
  their wait) and those that fell back. Run c1ab1 (in-run A/B, 6 s phases, 17
  neighbour pairs): 32 rounds asked a frame but only 1 submission a frame used
  one. Nearly all are parts behind a memory-value wait or joined with one,
  which carry none. The submitting thread worked +1.07 +- 0.45 ms (the extra
  rounds), the frame -0.11 +- 0.45. Stays off. To be worth anything, parts
  behind a wait met by a flight's bottom-of-pipe write (the card, not the CPU)
  would have to keep the round (docs/history/core1.md "2026-11-29 C1: the heaps' records round asked at the title's call").
- **Renderer port #2 switchable in one run (measured in run port2ab: no frame
  gain shown, it misses writers; stays off):**
  `VICTORY_PORT_DESCRIPTORS=1` (off by default, from the team tree) patches
  the six stores in which the title copies descriptor records into its draws'
  tables, and its `memcpy`/`memmove` into the heap, to mark the slots they
  write. The heaps' sync then reads the marked slots instead of every changed
  64 KiB page (before: ~290 pages, ~600,000 slots, 15-16 ms a frame of the
  heap-sync thread), with a fallback that looks at a few watched pages a frame
  and logs view records no mark told of, with their writer.
  `VICTORY_PORT_DESCRIPTORS_USE` (on unless `0`; a `VICTORY_AB` switch in
  diagnostics builds) says whether the sync goes by the marks. Off, they are
  cleared unread and the pages looked at as before, the stores still patched,
  so one run measures what using the marks saves (what the patched stores
  cost the title's threads is in both arms). The line "renderer port 2 ... per
  frame" gives the slots told, those cleared unread, and the fallback's misses
  (docs/history/descriptors.md "2026-11-30 Table-builder hook designed; renderer port #2 measured instead"). Run port2ab (2026-11-30, diagnostics,
  8 s phases, 150 s): all six stores patched; ~74,000 slots told a frame. The
  heap-sync thread's asking fell from 5-7 ms a frame to 0.2-0.4 ms, while
  reading and comparing (2-3.6 ms) and making (7-11 ms) stayed the same. The
  submitting thread's wait for the round is only 0.5-4.7 ms a frame now
  (~1.5 against ~2.4 in one pair of phases). Frame: 3 pairs, +2.17 +- 0.62 ms
  with the marks in use (all three agree, but under the 5 pairs the report
  needs: inconclusive). The fallback found 8-192 view records a frame that no
  mark told of, their blocks' last writers outside the title's image, so with
  the marks in use those slots show an old view until the fallback reaches
  them.
- **W5: the title's ring tells its own writes (built 2026-12-01, not measured;
  off):** `VICTORY_RING_HOOK=1` replaces the title's ring bump
  (FUN_144d9d9a0), its twin (0x144e3cc00) and its `clwb` helper
  (FUN_144e4b670) by functions of ours, after comparing every byte of each
  (`victory_game::ring`; another build is left alone). Each hands out the same
  range and pushes it into a buffer of the calling thread's (no lock, no
  system call). The ring's 8 MiB (part 3 of the 32-bit heap: tables,
  constants, list bookkeeping) is then not guarded: what the bumps handed out
  is noted as written, by 4 KiB part, before anyone reads the journal about
  it and again at the title's next `ExecuteCommandLists`, so refreshes copy
  those parts and not whole 64 KiB blocks. Our own stores there (descriptor
  records, `CopyDescriptors*`) are pushed the same way. The clwb ranges are
  counted by kind only. In diagnostics builds `VICTORY_AB` may name it: the
  sites stay patched and the use turns per phase. The line "ring hook per
  frame" gives ranges and bytes pushed, noted, noted again, guard faults in
  the ring and in low32 (docs/topics/title.md "The ring allocator and its writers").
- **Renderer port #1 placed at last, a loss (run port1run2: the card 28 →
  215 ms a frame; stays off):**
  `VICTORY_PORT_CONSTANTS=1` (off by default, from the team tree) opens the
  title's 32-bit graphics heap in place, as a PC engine keeps per-frame data
  in upload memory: the card reads and writes the title's bytes where it
  wrote them, with no write watch, upload or copy back for it (today ~17 MB a
  frame in ~600 pieces, ~6,000 constant-buffer fills). In its only run
  (inplace2) it placed nothing: `xmem` splits physical pages into 16 MiB
  sections (`VICTORY_SECTION_PAGES`), and the title's 174 MB buffer was
  scattered over them. With the switch, an allocation of up to 512 MiB is now
  one section (logged "physical pages as one section"); the 6.1 GiB page
  pool stays split. Run port1run: the one section was made, but the buffer was
  still refused, because the title maps the five pieces of that memory in the
  order D, E, A, B, C and its buffer spans C, D, E: two runs of the section in
  swapped order. Placing it would need one heap over two views of ours, which
  D3D12 refuses (WARP test `warp_one_heap_over_two_views_side_by_side`:
  E_INVALIDARG; a heap is one allocation). So with the switch `xmem` now
  places this allocation's pages in the section by address when they are
  first mapped (logged "physical pages placed in their section by address"),
  which makes the reservation one run. Run port1run2: the buffer placed in
  place, the picture right, the submitting thread's preparing 34-41 ms
  against 60-69, but the card busy ~215 ms a frame against ~28 (frame
  218-222 ms): shaders read its constants and skinned vertices over PCIe.
  Risk confirmed: skinned vertices live in that buffer too and would be read by the
  card over PCIe. Decided when the buffer is first copied, so not switchable
  within a run (docs/history/core1.md "2026-11-30 Renderer port #1 placed at last").
- **The card reads title memory itself (`VICTORY_PULL=1`, off by default; measured:
  it works, no frame gain, so it stays off):** refreshes of the title's physical pages (the gpu window, the
  garlic placeholder and low32 memory: ~73 % of the ~76 MB refreshed a frame) no
  longer copy on the CPU (title memory into a copy's CPU side, that into the
  submission's upload memory). The title's page sections are made committed
  (`xmem`; a section the host will not commit stays reserved and is copied as
  before) and opened as host heaps, and the card's copy engine copies the written
  pages straight from them into the copies, in a list of ours just before the
  submission's lists, when the card comes to it, as the console's card reads
  memory. Shaders still read the copies (the big ones in VRAM), never title memory
  over the bus. Not pulled, ever: pages our own preparing writes (the title's
  buffer copies done on the CPU, placed copies, `CopyMemoryToMemoryX`), pages
  shaders are declared to write (the landing compares against the CPU side there;
  where a pull went, that page is copied on the CPU first), and a page before it
  has been a candidate in `VICTORY_PULL_PROBATION` (8) frames without either.
  `VICTORY_PULL_USE` (on unless `0`; a `VICTORY_AB` switch in diagnostics builds)
  says whether refreshes pull or copy, so one run measures it. The line "pulls per
  frame" (diagnostics) gives the bytes pulled, those left to the CPU and why, the
  queued pulls cancelled, and writes of ours onto pages that may have pulls in the
  air (the remaining risk: such a pull reads that write early)
  (`docs/topics/core1-memory.md` "Pulls: the copy engine reads title pages"). With `VICTORY_HOT_PAGES` as well, a block the title writes
  every frame is left unguarded only where every other view of its page is pulled
  (`VICTORY_PULL_HOT=0`: as without pulls). Runs pullab1 and pullhot1 (2026-12-01,
  in-run A/B of `VICTORY_PULL_USE`): 340 sections opened, the picture right, ~17 MB a
  frame pulled, all of it windows over the gpu window (their refreshes 23 MB / 20.7 ms
  → 0.3 MB / 13.3 ms of threads' time a frame); every page of the copies in the card's
  memory is declared written by shaders (the 174 MB heap whole), so none is pulled,
  and no hot block could be left open; the send thread +1.3 ms a frame; frame
  −0.38 ± 1.01 and +0.80 ± 0.43 ms: no gain. The copying it removes is off the frame's
  critical chain; finding the writes and landing what shaders wrote are on it.
- **What shaders wrote lands on the card (`VICTORY_LAND_CARD=1`, off by default; needs
  `VICTORY_PULL=1`; measured: a small gain, a cost on the card, stays off for now):**
  for copies in the card's memory over the title's physical pages (the 174 MB heap and
  the garlic placeholder buffers), a merge pass of ours runs on the card right after the
  compare that ends each flight and blends what its shaders wrote into title memory
  (through the page's section heap) and into the copy's CPU side; the relay neither
  fetches nor merges those pieces, it notes the pages and tells the title. Copies in
  private memory land on the CPU as before. What makes it safe is an order: for such a
  copy every write into its CPU side under ranges flights in the air declared happens
  on the card's queue. The title's bytes under flights' writes are only named on the
  CPU (`merge_under_writes`), declared by the submission being prepared, and an under
  pass in its list of ours, behind every earlier flight's merge, puts title memory into
  both sides; so the CPU side is exactly what the card held when a flight began, and
  the merge needs no list of bytes to leave out and no lock. Works with the submission
  in two stages. `VICTORY_LAND_CARD_USE` (on unless `0`; a `VICTORY_AB` switch in
  diagnostics builds) changes only with nothing in the air. Line "landing on the card
  per frame" (flights, pieces merged, MB stored, parts named, the relay's noting).
  Run landab2 (2026-12-01, in-run A/B, 4 pairs): the relay's landing 24.2 → 21.0 ms a
  frame, its merging 27.2 → 12.9 ms on all threads, pieces merged on the CPU 772 →
  417 (377 on the card), frame median −0.78 ± 0.34 ms (all pairs agree, too few for a
  verdict), the picture right; but something of ours stays queued on the card ~10 ms a
  frame longer (the merge reads the CPU side over the bus, latency-bound). Fixed
  2026-12-01: where it merges every piece (a range not compared: no before side, or
  `differs` full) the merge read the compare's results 4 GiB past them (HLSL's `&&` does
  not short-circuit), and the card stalled in the pass, then reset, wherever nothing was
  mapped there; the read is behind a branch now. Tests on the card show the hazard the
  order removes and the order itself (`landcard::tests`; `docs/topics/core1-memory.md` "Landing on the card", archived `design-land-card.md` 4.2).
- **Views kept across a list's recordings (not measured yet):** a list thread
  made each view its tables hold again in every recording (~115,000 per 50,000
  tables, ~2 us each). `VICTORY_VIEWS_ACROSS=1` (off by default; a `VICTORY_AB`
  switch) keeps them, and copies one made earlier only if its resource is not
  released and what it shows is the same host copy (of a texture, and from the
  same level; of buffer memory). At most 32,768 per thread, let go after 4
  frames unused. The frame line says how many were made, reused and made again
  (`docs/topics/descriptors.md` "Core 1: views kept across a list's recordings").
- **The submission in two stages (on by default since run abD4):**
  `VICTORY_SUBMIT_STAGES` (on unless `0`; a `VICTORY_AB` switch in
  diagnostics builds, safe to flip at any submission) prepares submission
  k+1 on the line's thread while a thread of ours (`victory-send`, normal
  priority) sends k: the card copies' take, the heaps' records wait,
  `ExecuteCommandLists`, the signal. Needs the relay, `VICTORY_SEND_OWN` and
  `VICTORY_ASYNC_SUBMIT`. At most `VICTORY_SUBMIT_STAGES_DEPTH` (1-4, 2)
  prepared submissions wait. At its hand-off a submission's flight goes into
  the line of flights with a pending fence: what its shaders may write, its
  card steps, its lists, its bottom-of-pipe writes. The next prepare, the
  line's memory-value waits and the signals behind it see it as if it had
  been sent; it never lands, and is never waited for on the card, before the
  send thread gives it its fence (a removed device fails, as before). The
  send thread's own waits are for flights up to its own. Only a submission
  that asks for sizes, or with bottom-of-pipe writes told at once
  (`VICTORY_LATE_WAIT_WRITES=0`), still holds the next prepare until it has
  landed, as the way without stages does. Presents, synchronous submissions
  and settles of the title's threads wait for the FIFO. The take gate
  (`VICTORY_SUBMIT_STAGES_GATE`): at its hand-off a submission claims the
  card copies its send is to take (those touched, its placed copies'); its
  send takes those alone and lets them go after its placed copies. With
  `order`, the default, the next prepare does not wait for a claimed copy
  before its own steps ran (the merges of title bytes beside flights'
  writes, the refreshes ahead of the steps): every writer puts the bytes in
  before it marks them, the take swaps the marks out before it reads the
  bytes, so a mark before the swap is read with its bytes (or newer title
  bytes, written after k's call, which nothing on the console keeps from k)
  and one after it stays for the next take. Once its steps began
  (refreshes may carry what its own CPU copies, runs and fills put into
  title memory, which k must not see) it waits before a claimed copy.
  `copy`: it waits before every claimed copy (run abD3: 4.7 waits, 7.3 ms a
  frame, nearly all on one copy); `all`: one gate for every copy. It waits
  as a whole only behind a submission with placed copies to copies in the
  PC's memory, or when only touched copies cannot be taken
  (`VICTORY_CARD_PENDING=0`, `VICTORY_COPY_COMPARE=2`). With the variable
  set at all (or named in `VICTORY_AB`) the line's thread keeps normal
  priority in both arms; unset and not named, nothing of the stages takes a
  lock or waits. Run abD (every submission held): frame and submitting
  thread ~0 +- 1 ms. Run abD2 (pending flights, one gate): submitting
  thread -2.09 +- 0.32 ms, frame median -0.79 +- 0.41; the gate 5.3 ms in
  8.4 waits a frame, the FIFO never deeper than 1 (the send thread is idle
  when one is handed). Run abD3 (per copy): submitting thread -1.13 +- 0.29
  ms, frame -0.42 +- 0.33. Run abD4 (`order`, 17 pairs): submitting thread -2.74 +- 0.35 ms (16 of 17 agree), frame median -0.81 +- 0.38; the gate 1.3 ms a frame, all once the steps began; the send thread busy 12.4 ms of ~54. The line "the submission
  in two stages" gives per frame the handed submissions, the held and not
  held, the line's thread's time and waits (room, gate, held), the send
  thread's busy time and lock wait, the FIFO depth and the barriers; "held
  by" the reasons; "the two stages' FIFO and gate" the depth distribution,
  hand-offs while the send thread was still sending, the copies claimed,
  and the waits before claimed copies by how many such copies were written;
  "the two stages' take gate" the writes into claimed copies by where (merges,
  refreshes ahead of the steps, once the steps began), waited or by order
  (`docs/topics/core1-submit.md` "The submission in two stages", archived `design-two-stage-submit.md`, stage B).
- **Constant buffers read as raw buffers (stage 1 not measured yet):** 14,840 table
  groups a frame were made afresh only because they hold a constant buffer (the
  host's constant buffer views need 256-byte alignment, the console's 16).
  `VICTORY_RAW_CONSTANTS=1` (off by default; read once at start, so it cannot
  turn in one run) translates reads of the title's constant buffers through
  tables and the heap as raw loads at the console's exact offset (out of range
  reads give 0, as the console's range check), and the host makes every title
  slot holding a constant buffer a raw view of its copy when the slot is
  mirrored (null ones and the list's own copies raw too). Root constant buffers
  and our user data stay constant buffers. The translations go into the shader
  cache under a key of their own, so the first run with the switch translates
  and compiles everything again (a warm-up run); runs without it keep theirs.
  With it, `VICTORY_CONSTANTS_IN_PLACE` (on unless `0`; a `VICTORY_AB` switch in
  diagnostics builds) reads tables holding constant buffers in place, the
  bytes brought up to date at submission like a buffer view's, instead of
  making them afresh with the bytes copied for the draw; both feed the same
  shaders, so it may turn in one run. A constant buffer whose copy has no side
  in the card's memory, or that has no raw view, still has its table made
  afresh. `docs/topics/descriptors.md` "Core 1: constant buffers as raw buffers"; stage 0's counters are in
  `VICTORY_CENSUS=1`. Run cen3 (stage 0, 2026-11-30): of 15,549 groups a frame made
  afresh for a constant buffer, 8,267 (53 %) need a snapshot anyway (their
  table is past the host heap, title slots from 737,855); of 19,171 constant
  buffer entries 7.5 % are on a copy with one side; reading the other 7,283
  groups in place costs 6.7 ms a frame of the list threads (the what-if).
  Run abRaw measured it at ~4.7 us a group, not ~0.9: every entry of such a
  group (its textures and buffers too, ~6.8 an entry) went through `mirror`
  and `readable` at every draw, where the tables made afresh skip what their
  list brought up to date before (`ready_once`, the list's views); the
  what-if had left those entries' `readable` out. So with in place,
  `VICTORY_IN_PLACE_ONCE` (on unless `0`; a `VICTORY_AB` switch in diagnostics
  builds) leaves an entry of a shader resource or a constant buffer as it is
  when its list brought the same record up to date for the same tested depth
  target since anything changed in the list (its epoch) and the title's slot
  is still made from that record: one hash probe instead of the view lookup,
  the refresh, the upload and state checks. Unordered access entries are done
  at every draw. `VICTORY_IN_PLACE_ONCE_ALL=1` (off by default; a `VICTORY_AB`
  switch) does the same for the other tables read in place, those without a
  constant buffer (with or without raw constants: the 8,120 groups a frame
  of default runs; not measured). A constant buffer slot made from a new
  record looks its copy up once, not twice. Line `raw constants in place per
  frame` (diagnostics builds, with `VICTORY_RAW_CONSTANTS=1` or
  `VICTORY_IN_PLACE_ONCE_ALL=1`): the groups read
  in place for a constant buffer, their entries, those left as they were,
  mirror calls (deciding and reading), entries brought up to date, constant
  buffer refreshes asked and new to the list (the rest deduped by the list),
  and with `VICTORY_CENSUS=1` only, the ms reading and deciding (all list
  threads) and ns a group; then the other groups' entries with
  `VICTORY_IN_PLACE_ONCE_ALL`.
- **Shaders pick their own descriptors, stage 1: the tax alone (not measured yet;
  saves nothing):** `VICTORY_SHADER_VIEWS=1` (off by default; read once at start)
  translates every descriptor a shader takes through a table to also load the
  title's record of it (16 bytes at the table address's byte offset) from a copy
  of the title's view and sampler heaps on the card (root SRV `t250`, 65 MiB), a
  constant buffer's one 8-byte directory entry more (read from the same buffer
  for stage 1), in a branch on a user-data dword of ours whose bits above bit 0
  are a mask the host keeps 0: what is loaded is folded into the heap index with
  it, so results never change and the loads cannot be dropped. The host copies
  the pages the heaps' sync finds written (ring pages too) into that buffer, read
  into upload memory on the sync's threads and copied by a list that runs first
  in the next submission, ending with a barrier. The content only has to be
  plausible (nothing reads it yet); the copy traffic is the real one. Programs
  with a spilled user-data table (the structure builder's) are left alone. The
  translations go into the shader cache under a key of their own (a warm-up
  run). `VICTORY_SHADER_VIEWS_TAX` (on unless `0`; a `VICTORY_AB` switch in
  diagnostics builds) runs the loads and the copies, or skips both with the same
  translations, bindings and root signatures. Lines: `descriptor record pages
  copied to the card per frame` (pages, MB, ms of the sync's threads reading
  them, copy lists and ms of the submitting thread recording them); with
  `VICTORY_CARD_SPANS=1`, `the card's own stamps by the shader views tax since
  the start`: submissions, frames, card working ms a frame and a submission with
  the tax on and off (difference two lines for a window of play). Stop rule
  (docs/topics/descriptors.md "Core 1: shaders pick their own descriptors", archived design-shader-views.md section 6): card busy +3 ms a frame or the frame
  +1 ms (16 pairs) is a no-go; go at +2 ms or less.
- **Shaders pick their own descriptors, stage 2: ring tables resolved in the shader
  (round 3 measured: picture right, frame -0.97 ms against its off arm, about even
  with default; round 4, keys and the record table, not measured yet):**
  `VICTORY_SHADER_VIEWS=2` (off by default; read once; the shader cache keys on it, so
  a warm-up run first). Records stay as they are (three words): a view's record words
  1 and 2 are its key, the same as long as the view lives. The host keeps the views it
  makes in pools just below the host view heap's null slot (2^18 slots by default,
  `VICTORY_SHADER_VIEWS_POOL`, 4,096 to 2^20) and a **record table** on the card (2^19
  buckets of 4 entries, 16 MiB at the start of the record buffer): key → host index,
  by the key's bucket and fingerprint. Shaders load the record, then its key's bucket,
  and take the entry with its fingerprint (none: the null slot), when bit 0 of their
  switch dword is set, else the title's slot as before; table constant buffers are read
  as raw bytes (stage 2 turns `VICTORY_RAW_CONSTANTS` on, so the off arm is the raw
  constants path with `VICTORY_CONSTANTS_IN_PLACE`). The title's slots and the dynamic
  ones fit below the pools, so fewer title slots have host slots (737,855 - 2^18 on the
  RTX 5090) and **both arms make more ring tables afresh than default runs do**.
  `VICTORY_SHADER_VIEWS_RING` (on unless `0`; a `VICTORY_AB` switch): on, a stage whose
  translation is in the form makes no table afresh; the host scans its entries (every
  slot of each view table, array slots once a frame): each record's key is looked up in
  the table (no lock), a key met for the first time takes a slot, made by that draw
  after `readable` and put into the table; a slot whose texture's host copy or buffer's
  copy changed is given up for another (once a frame a slot); the host does what
  `readable` does for unordered access, constant buffer refreshes and a shader
  resource's first read in the list. A stage falls back whole for another heap, a key
  with no slot or no table entry (bucket full), a constant buffer without a card side,
  or an ambient stand-in after it. Views of resource objects are never evicted; other
  slots are taken again least recently used first (used: found by a scan), only
  `QUIET` (4) frames after their last use and once the card passed the last submission
  of the frame after, out of the table first. The record copies run in both arms, off
  the heaps' round: the sync hands the written ranges to a worker thread, which compares
  them in place with a mirror of what the card has (`safecopy::changed`). Where the host
  has card memory the CPU maps (`D3D12_HEAP_TYPE_GPU_UPLOAD`, a resizable BAR; round 6)
  the record buffer lies there and the CPU writes changed records and table entries in
  place (8-byte stores, then a fence), with no copies at all; each submission waits for
  the worker. Else (`VICTORY_SHADER_VIEWS_MAPPED=0`, or no such memory) it copies the
  runs of changed records and the changed table buckets (buckets up to 64 apart in one
  copy), no barriers. Lines: `shader views, stage 2
  (VICTORY_SHADER_VIEWS_RING on/off)`: host views alive by kind and keys held; per
  frame slots taken, made by draws, keys left out of the table, constant buffers
  without a card side, evicted, refused; stages through records, fresh tables not made,
  entries scanned (array slots, unordered access, first reads, constant refreshes, left
  alone); views made on what is gone; stages that fell back by reason. `descriptor
  records per frame by arm`: for each arm, MB of records looked at, records changed,
  ms of the worker, runs and MB copied, table buckets copied, ms the submission waited
  for the worker, ms recording the copy lists. The first 32 shaders not in the form
  are logged once each. Stop rules: docs/topics/descriptors.md "Core 1: shaders pick their own descriptors", archived design-shader-views.md section 6; rounds 3 and
  4 in sections 13 and 14.
- **Copy less (`VICTORY_COPY_COMPARE`; level 1 on by default, `0` off):** a refresh
  of a 64 KiB page written whole (guard blocks) compares it with the copy
  4 KiB at a time and copies only the pages that differ (`1`). It sends to
  the card as before, so what the card gets is unchanged. `count`
  (diagnostics builds) only compares and counts, and copies as before. The
  line `copy sources per frame` gives the share of pages that are alike.
  Write-combined, uncached and card-mapped CPU sides are never compared.
  `1`: run compare1, frame -1.08 +- 0.61 ms (78 % of pairs agree). `2` (off
  unless given; run s4l2ab1: half the MB sent up, the submitting thread about
  -2.5 ms, inconclusive) also sends only the differing 4 KiB pages of copies
  in the card's memory. It can lose a title write as `VICTORY_SEND_CHANGED`
  did, where a shader wrote the card side through a view nobody declared and
  the title then wrote the value the CPU side holds. So level 2 skips copies
  with known undeclared stores, copies over the ranges of
  `VICTORY_COPY_COMPARE_KEEP` (`address+length` in hex, comma separated; run
  upcheck1 found `0xe87710000+0x1800000`), and, with `VICTORY_UPCOPY_CHECK=1`,
  every copy the look at rest finds differing. The pages it leaves unsent go
  up at the first submission after the mode stops being 2, so an A/B turn
  leaves nothing behind. In diagnostics builds, `VICTORY_COPY_COMPARE=2` with
  `VICTORY_AB` naming it turns between 2 and 0. The `copy sources per frame`
  line ends with the MB marked to go up, the MB of alike pages left unsent
  and the MB of those sent later. See
  [docs/topics/core1-memory.md](../topics/core1-memory.md) "Copy compare". With
  `VICTORY_UPCOPY_CHECK=1`, each copy the look at rest finds differing also gets
  a line naming what else lies in its memory: the other copies in the card's
  memory over it and the textures the host writes there. This is meant to find
  the undeclared writer (docs/topics/console-runtime.md "The undeclared card writer"). Run
  upcheck2: the 24 MB copy shares its memory with neither.
- **Title memory costs by kind (diagnostics builds, always on):** with the
  `copies per frame` line, one line `title memory costs by kind per frame`
  splits the costs of keeping copies of title memory by what the title asked
  `XMemVirtualAlloc` for: garlic committed (write-combined, 0x400), garlic
  placeholder (physical pages), onion (coherent, 0x20000), cached (0x2000),
  gpu window (0x800), cpu window (reserved CPU-only), cpu only (committed),
  low32 (flags 7), other (0x40000 uncached, and memory not from
  `XMemVirtualAlloc`). Per kind, per frame: refreshes (MB copied and ms of
  each copy's refresh, summed over threads), faults (guard write faults),
  re-guards (blocks made read-only again, and the ms of those
  `VirtualProtect` calls), watch asked (MB of the kernel's write-watch
  askings, 4 KiB pages found, ms), sent up (MB to copies in the card's
  memory), landed (MB the card wrote that were looked at, MB put into title
  memory), under flights (pages and MB of title bytes put in beside the
  flights' writes, ms of those merges). A cost goes by its start address (a
  copy's, a range's); kinds with nothing are left out. A second line,
  `refreshed 64 KiB blocks per frame`, counts the blocks refreshes copied, those
  in view memory, and how many physical pages were copied for more than one
  view (run dedup1: ~88 a frame of ~1,800 blocks). Each kind's refreshes also
  say their calls, the ms of them spent asking what was written (the journal,
  the kernel or the guards; the rest is copying), and the looks at the other
  views of the pages they take (the guards making those read-only: under the
  copy's kind; their `VirtualProtect` calls count as the other view's
  re-guards). The asking is split further (each thread's own count, taken
  around each asking): waits for the journal (to read it and to note in it),
  for the ranges held, for the guards' lock `WIDE` and for stripes, and the
  time in `VirtualProtect` and `VirtualQuery` calls; the rest is walking.
- **Lean askings (`VICTORY_ASK_LEAN=1`; off by default, no gain in run abLean: frame +0.42 +- 0.52 ms, the line +0.85 +- 0.59; of the GPU window's 17.3 ms asking a frame: VirtualProtect 5.3, journal waits 4.9, WIDE 1.4, stripes 1.1, walking ~4.6; a `VICTORY_AB` switch
  in diagnostics builds):** an asking about guarded view memory publishes
  what it took with no lock (each block's bit set and its clean bit looked
  at again: whatever opens a block clears its clean bit before its published
  bit, so one of the two looks sees it), in place of taking `WIDE` and the
  blocks' stripes a second time, which the title's faults on the same blocks
  hold; and it does not read the journal for an asking ahead before its
  range is held when the range has blocks read-only by our hand (view
  memory is in no asking ahead). Run abWin: the GPU window's refreshes spent
  ~94 us a call asking (19.7 of 31.7 ms a frame), 22 us of it per look at
  the other views and the rest mostly in those locks (stripes 125 waits a
  frame, 16.8 ms of all threads).
- **Other views made read-only in runs (`VICTORY_WINDOW_REFRESH=1`; off by default, no gain in run abWin: the CPU-view blocks come one at a time, 0-1 runs a frame; frame +0.96 +- 0.67 ms; the gpu window's refreshes 31.7 ms a frame of which 19.7 ms asking what was written, 209 calls;
  a `VICTORY_AB` switch in diagnostics builds; with
  `VICTORY_GUARD_STRIPES` on):** the title writes its GPU window's physical
  pages through their CPU-only view, so a refresh of a copy in the GPU window
  makes those CPU-view blocks read-only again, one `VirtualProtect` each
  (~260 a frame at ~17 us in run abD4, against ~1 us for a read-only-and-back
  pair with nothing else running: the cost is the other threads, not the
  pages), with the stripes of both views held while the title's faults wait.
  With the switch a refresh's piece of blocks makes the other views' blocks
  that follow one another in one view read-only with one call; single blocks
  go as before. The line `guards over several views of a page` says per
  frame how many other views' blocks went in how many runs and how many one
  at a time, with their ms, and whether the switch is on. Run
  `cargo test -p victory-gpu --lib --features diagnostics,victory-shader/host
  -- kinds::tests::window_refresh_costs_bench --ignored --nocapture` (no GPU)
  for the costs without the title.
- `VICTORY_HOT_PAGES` (leave blocks the title writes every frame unguarded) is
  **slower on Windows**: +10.6 ms a frame (run perfab2); keep it off.
- **Guards without the one lock (on by default; `VICTORY_GUARD_STRIPES=0` is the one lock):** run stripes1 (diagnostics, 15 s phases): guard-lock waits 154-198 ms a frame of all threads' time with the one lock, 13-41 ms with stripes; the submitting thread busy 75-86 ms against 50-76; frame median -9.6 ms on one pair (inconclusive). The
  title's write faults and the refreshes of guarded copies all waited for one
  lock, 34.8 ms a frame of all threads' time (perfab1). What is known of each
  block is now bits; `VICTORY_GUARD_STRIPES=1` has faults and refreshes take a
  shared lock and the stripes of their blocks (4,096) instead, and only
  changes of mapping, the kernel's writes and frees take the lock alone;
  `0` is the one lock, as before. It may be turned in one run
  (`VICTORY_AB`, diagnostics builds). The frame line "waits for the write
  trackers' locks" gives its waits, the takes alone and the time in
  `VirtualProtect`. See [docs/topics/core1-memory.md](../topics/core1-memory.md) "Guards and write watch".
- **Asking the kernel less:** `VICTORY_WATCH_KNOWN` is **on by default (1)** since
  run abBC (2026-11-30, 16 pairs): frame median −0.76 ± 0.27 ms, the submitting
  thread −0.77 ± 0.35. In the 81 off-phase lines (mode 2), 0 askings were answered
  for memory no reservation told of. `VICTORY_WATCH_KNOWN=0` asks as before.
  `VICTORY_KERNEL_LEAN=1` (run abAC: the submitting thread +0.88 ± 0.51, frame
  within noise; **no gain, off**)
  (off by default; a `VICTORY_AB` switch) turns on `VICTORY_LEAN_SPLIT`, which
  is also a switch of its own (`0`/`1`, `VICTORY_AB`). A submission's ranges
  that lie close together are one run of the write watch. A run that held view
  memory, or two reservations side by side, was refused and cut in halves at
  its middle range, so one reservation's ranges took two or three askings.
  With the switch the run is cut where the reservations told of end
  (`watched.rs`), one asking each. Ranges in no reservation told of go by
  halves as before, and a range no answer holds is asked alone later, as
  before, so nothing goes unasked. The `kernel askings per frame` line ends
  with the runs and the reservations' ranges asked as one.
  `VICTORY_WATCH_KNOWN` (skip askings about memory in no reservation told of,
  281 refused of 580 a frame in run cp1) may now be turned in one run too:
  with `VICTORY_AB` naming it, on is `1` and off is `2` (asks and counts what
  `1` would have lost; must be 0). `VICTORY_QUERY_CACHE` (answer questions about
  views and placeholders' holes from what the runtime told) is a `VICTORY_AB`
  switch as well. It stays off and outside the lean switch: on Windows it
  spares only the 7-16 view questions a frame, not the 76-87 about where holes
  end.
- **A placeholder's hole once taken for something else is held again (both
  lock modes):** a refresh that asked Windows about a hole while the runtime
  was unmapping a view there (`UnmapViewOfFile2`, keeping the placeholder)
  was told "free, no placeholder", and the hole was then asked about at every
  refresh and its range never known by its bits (no write was lost: it was
  only slower). Such a hole, still reserved, is now asked about again and held
  if it is a placeholder's; one the runtime told of memory at stays asked
  about. The `watch::tests` run one at a time against the other guard tests
  (they share every block's bits and reuse each other's addresses), which
  made the whole `watch::` suite fail in 12-27 % of runs at 4 threads.
- Raising thread priorities was tried and crashed the PC (bugcheck 0x10E): no
  thread of ours is raised. Lower, never raise.

**Tools to find out instead of guess**

- **A CPU reference executor** for the console's compute code
  (`victory_shader::exec`, wave64 semantics, all 2,682 compute programs) and an
  **in-game checker** (`VICTORY_CHECK`, diagnostics builds) that reruns a
  dispatch on the CPU and compares its writes with the card's.
- **Frame recording and offline replay** (Ctrl+F9, `Record-Frame.bat`,
  `victory replay`, `--flow` for each draw's targets and viewport): the title's
  watchdog is held while it records. See [docs/topics/replay.md](../topics/replay.md).
- Pass snapshots (`VICTORY_SNAP`), shader probes (`VICTORY_PROBE_AT` and
  friends), a translation census, the problem journal (`VICTORY_PROBLEMS=1`).
- **The in place probe** (`VICTORY_INPLACE_PROBE=1`, beside `VICTORY_INPLACE`):
  once, at the first sweep, it opens title-like memory of its own as a graphics
  heap and says what the card's driver makes of it (`in place probe:` lines),
  and it now also measures **card memory the CPU maps** (GPU upload heaps,
  resizable BAR): whether there is any, committed buffers and heaps of 64, 512
  and 2048 MB and where they are mapped, the CPU's write and read speeds and
  the card's copy speed against the PC's memory, what `VirtualQuery`,
  `VirtualProtect` and write watching make of the mapping, and whether a
  second mapping can be had (`in place probe: card memory the CPU maps:`
  lines). Everything it makes is freed. It also tries one heap over a range of
  single-page views of a section in scattered order, the page pool's layout
  (`scattered views`; refused on the RTX 5090).
- **CPU profiles of our own threads** (diagnostics builds):
  - `VICTORY_TIMELINE_SAMPLE_OURS=1` with `VICTORY_TIMELINE` samples every
    `victory-*` thread (up to 48) as the title's submitting threads are, every
    ~0.25 ms, with names resolved. docs/topics/core1-submit.md "Where the CPU goes" shows how to
    weight the samples by each thread's processor time.
  - `VICTORY_CENSUS=1` adds these lines:
    - `list-call translation by kind` (the list threads' time by kind of call);
    - `descriptor table groups` (why draws' tables are made afresh);
    - `bound stages` (bindings seen again this frame or in the two frames before);
    - `raw constants census` (not measured yet; stage 0 of
      docs/topics/descriptors.md "Core 1: constant buffers as raw buffers"): of the groups made afresh for a constant
      buffer, those that need a snapshot anyway (slots past the host heap), and
      their constant buffers by copy (one side, off 16 bytes, none), view and size;
    - `raw constants what-if` (not measured yet): the list threads' ms a frame to
      read the groups made afresh for a constant buffer alone in place instead
      (records, raw views made where a record changed, into a slot of the
      thread's own; refreshes asked for), and root constant buffers bound in
      place or copied for the draw, with their KiB. Its timeline span is
      `tables: in place, what-if` (spans under 5 us are not kept: use the line).
    - `dirty pages of copies per frame (VICTORY_CENSUS, over-copy probe)` (not
      measured yet; docs/topics/descriptors.md "Core 1: shaders pick their own descriptors", archived design-shader-views.md section 4): at each submission,
      before its asking, every copy's taken pages written since (journal, the
      write watch asked without reset, guards), and those outside the
      submission's ranges; per frame the distinct ones outside every range of
      the frame, new and still dirty from the frame before; by kind. Stage 3's
      stop rule reads the outside MB a frame (over ~30 MB: per-entry refreshes
      stay). The probe's own ms and kernel calls are in the line (~80 ms a frame
      in run landc1). It also gives the outside pages a range of the last
      `VICTORY_CENSUS_RECENT=<frames>` (8) frames met: what a refresh of every
      dirty page something read lately would copy on top. `VICTORY_CENSUS_OVERCOPY=0`:
      the census without this probe.
    - `blocks landings put new bytes into per frame` (run landc1: 881 blocks,
      34.5 MB a frame): 64 KiB blocks and MB of 4 KiB pages landed, by kind.
      **`VICTORY_CENSUS_LANDED_TRAP=<n>`** (off unless given) arms one block in n
      with a read trap (`PAGE_GUARD`) on the pages landed, in write-watched
      private memory only (garlic committed; view memory is left out). From a
      landing to the next landing into the block (or its release) is an episode,
      counted when it ends as touched by the title reading, the title writing
      only, our modules only, or nothing; a touch of ours (by what the thread was
      at: refresh or compare, landing, title bytes under flights' writes, other)
      takes the trap off a page, and it is armed again after the submission's
      refreshes or the next landing job, once a block a frame (round 2: in
      landc1 our refreshes took every trap first). Not covered: kernel calls that
      read an armed page (a file write from it) fail once; the runtime's kernel
      writes disarm first. The line ends with the title's page traps by kind
      and the title's first 32 touching instructions (`title+0x…`, read or
      write), and says what it covers: write-watched private memory (garlic
      committed, onion, cached committed, cpu only); the physical-page views
      (garlic and cached placeholders, low32, the cpu and gpu windows) only with
      **`VICTORY_CENSUS_VIEW_TRAP=1`** (off unless given): a landed block there
      is armed at every title address that shows its pages (not when more than
      8 do), with the guards' lock alone; the guards' own changes of protection
      take the flag off first and put it on again after, so they find what they
      left there. Addresses mapped after the arming are not armed, and an
      unmapping (the runtime unmaps whole views to change one page) ends the
      episode as a release.
    - **The P0-2 census** (`crate::coherence`, docs/topics/core2.md "The five rules",
      archived design-native-30fps.md section 6; not measured yet), six lines beginning `coherence census:`,
      every five seconds, per frame:
      - `mixed blocks per frame`: 64 KiB blocks the CPU wrote in a frame (the
        title's guard faults, the write watch's 4 KiB pages less those we had
        stored GPU writes into since its last answer, the runtime's file and
        storage writes), and of them those the GPU wrote within 8 frames,
        declared (shader writes as declared per copy, the title's buffer
        copies as recorded) or seen (landings with new bytes; copies,
        bottom-of-pipe values and read-backs we store): "mixed ÷ CPU-dirty" is
        the percentage after "declared or seen". Also CPU only, GPU-written and
        GPU only, the same for 4 KiB pages (bytes seen), the notes by source,
        and by kind. A second line, `mixed blocks by copy`, names the ten copies
        with most mixed blocks (address, bytes, kind).
      - `guard-fault writers per frame`: for low32, the cpu window and the
        rest, the 20 instructions with most write faults (`title+0x…`), with
        the allocation and copy the first fault hit.
      - `page mappings per frame`: `XMemMapPhysicalPages` maps and unmaps,
        `XMemMapPhysicalPagesScatter` and `CopyPageMappingsBatchX` (pages by
        range kind: from the pool, one pool page, cleared, skipped), calls and
        64 KiB pages apart.
      - `indirect executions per frame`: by the argument kinds of their
        signatures, the console's own by name (pipeline state, descriptor
        table, topology, `FlushPipelineX`, mesh dispatch X ..), and the
        signatures executed.
      - `read-back candidates per frame`: query resolves, copies recorded into
        title memory, bottom-of-pipe values and read-backs put in, by the kind
        of memory written (onion and cached are the CPU-cacheable ones).
        `D3DFlushEntireCpuCache` is not imported by this title.

      Not covered: CPU writes to pages no copy refreshes (the write watch is
      asked only for copies' ranges); a title write into a view block a
      landing of ours opened (not beside the guards) before it was guarded
      again; title stores done beside the guards (`VICTORY_STORE_BESIDE`,
      `VICTORY_COPY_BESIDE`, off by default) other than their faults; landings
      on the card (`VICTORY_LAND_CARD=1`).
- **`VICTORY_CARD_BUFFERS_ONE_MB=<n>`** (probe): title buffers over n MiB keep their
  copies in PC memory, so the card reads them over the bus as it would read zero-copy
  memory (run gp-p1: the 174 MB heap alone, card +7 to +10 ms).

**Playing it**

- **Borderless full screen**, DPI aware, the picture fitted with its
  proportions kept (`VICTORY_WINDOW=windowed` for a frame; Alt+Enter switches).
- **True widescreen** (`VICTORY_WIDE=screen`): the title renders in the
  screen's shape. On 3440x1440: 4296x1800 output, 2864x1200 render, no bars,
  the HUD at the screen's edges, cutscene bars edge to edge with what the
  title draws on them (the hold-to-skip button) left visible. The menus,
  account picker and loading screens fill the screen too: their projection read
  a copy of the saved 3840x2160 made once at start, and now reads the current
  size (one byte-checked instruction). `VICTORY_WIDE=off`: 16:9.
  **`VICTORY_WIDE=native`**: the title's output is exactly the screen's size
  (3440x1440 on 3440x1440, 2560x1440, 1920x1200, 5120x1440 ...), shown as it
  is with no rescale and no bars, on screens of any shape (16:9, 16:10, 21:9,
  32:9). The title keeps its two display buffers in a 64 MiB arena and stopped
  when a smaller output left more than 2 MiB of it over: that check (one
  `int3`, byte-checked) is taken out for such sizes. A screen with more
  pixels than the arena holds (5120x2160) gets its shape at the arena's most
  (4344x1832), scaled down. **`VICTORY_RENDER`** picks the internal render
  size: a DLSS mode's ratio (`dlaa`, `quality`, `balanced`, `performance`,
  `ultra`), `1080p` (1080 rows at the output's shape), `WxH` or a scale; the
  title's own is two thirds of the output. See
  [docs/topics/display.md](../topics/display.md) "Output and render sizes".
- **Settings menu (F1)**: output and render size, the upscaler, ray tracing,
  frame generation, Reflex, the stats panel, the window and frame rate, the
  mouse and pads, every key of every map, picked in game and kept in
  `settings.toml` (keys in `keymap.txt`) in the data folder. It opens by
  itself on the start screen, where Enter or A still starts the game. See
  [Settings menu](#settings-menu-f1).
- **PlayStation pads without emulation**: a DualShock 4 or DualSense (USB or
  Bluetooth) is read directly, with rumble, and the prompts show PlayStation
  icons when one is connected (Xbox icons otherwise).
- **DLSS frame generation** through NVIDIA Streamline (`VICTORY_DLSSG=1`, the
  launcher's default where the SDK is; `VICTORY_DLSSG_FRAMES=2` or `3` for
  more; under core 1 and core 2). Depth and motion vectors come from the title's own G-buffer. Needs
  Windows' hardware-accelerated GPU scheduling on. It keeps its memory while off
  (`VICTORY_DLSSG_RETAIN`, on) and stays on through up to 8 presents without a
  new G-buffer (`VICTORY_DLSSG_HOLD=8`, launcher): one-frame switches off and on
  were a third of the 100 ms hitches (19-24 a run before, 4 after). The
  G-buffer follows the render size as it changes (dynamic resolution); only a
  much smaller pass's (a reflection's) is passed over.
- **DLSS Super Resolution and DLAA** (`VICTORY_DLSS=dlaa|quality|balanced|performance|ultra`,
  off until seen in game) in place of the title's spatial upscale: the title's
  render-size picture (after its TAA and post, before the HUD) is upscaled to
  the output by DLSS instead of its Catmull-Rom filter, with the G-buffer's
  depth and motion vectors. The render size is the display settings' choice
  (`docs/topics/display.md` "Output and render sizes"); DLSS runs in the mode the sizes are.
- **Keyboard and mouse** laid out as on the series' PC releases, with six maps
  (on foot, car, motorbike, boat, helicopter, plane) and raw, unsmoothed mouse
  movement. A real pad works beside it. **The map follows what the player is
  in**, read from the title's own memory every 250 ms (the player, the vehicle
  the player sits in, its type byte; checked byte for byte against 1.0.2.1;
  `VICTORY_VEHICLE_DETECT=0` turns it off): in play it read ON FOOT, then BOAT
  (type 9) when the boat section began. **True mouse look:** the mouse turns
  the camera 1:1 in the camera's own look input, with no stick smoothing or
  acceleration, and the camera knows it is being looked around with, so it
  no longer pulls back behind the player while the mouse turns it. Wheels
  (Tab, Q) and prompts that want the right stick held (hot-wiring's "drag
  left") get the mouse as a stick that stays where it is pushed. In the map
  (opened with P, M or V) the mouse moves the white cursor, WASD the map under
  it; while the game is paused no camera takes the mouse. In vehicles the
  camera stays where the mouse leaves it.
- **Key prompts that follow the input.** The game's own button prompts (HUD,
  help pop-ups) show the keys bound to them while you play with keyboard and
  mouse: white keys sized to their names (W, SHIFT, SPACE), in the game's own
  font, a mouse with the pressed button dark, arrows. A key wider than the
  pad's round button (SHIFT, SPACE) starts where a single key does and gets a
  box as wide as it in the text, so the words beside it keep their gap (in
  the start screen's bar too). Touch a pad and they go
  back to the pad's icons, on screen ones included. With a DualShock 4 or
  DualSense connected the pad's icons are PlayStation's (cross, circle,
  square, triangle, L1/R1, L2/R2, L3/R3, OPTIONS, SHARE), else Xbox's
  (`VICTORY_PAD_GLYPHS=ds4` or `xbox` fixes them); `VICTORY_KEY_GLYPHS=0`
  keeps the game's icons only.
- **Stats panel** (F3) in release builds too: GPU and CPU, frames shown and
  rendered, output, game and render sizes, input, RAM and VRAM, the work of a
  frame, and how many pipelines are being built (red while any is, green at
  none: a draw whose pipeline is not built yet waits for it within a budget or
  is dropped, so frames are slow and the picture can miss things until it
  reads 0). DROPPED counts the draws and dispatches a frame not run on the
  card; the log says what each is (every 5 s at info, in release builds too:
  "draws and dispatches dropped per frame, by reason and program", each reason
  marked `chosen` for a setting's, such as the ray-tracing structure builder
  off without `VICTORY_BVH_BUILDER=1`, or `FAILED`; the first drop of a program
  for a failure is a warning).
  Under core 2 (`VICTORY_CORE=2`) the work rows are core 2's own, each a
  frame's average over the last second (they no longer flash), "-" where a
  number is not known, ms a frame unless named; the box is two lines higher:
  - `TITLE THREADS: OURS a MS  BUSIEST b MS`: our time on the title's threads,
    all together (list calls, views, record copies, calls put in the sync
    thread's line, guard faults; the timing line's "ours"), and the processor
    time of the busiest title thread (near the frame: that thread bounds it);
  - `TITLE WAITS ON US a MS  SUBMIT THREAD b MS`: the most any one title thread
    waited for our work (fence events, blocking fence waits, frame waits), and
    the submit thread's processor time;
  - `SYNC THREAD a MS  WATCH b  DIFFS c`: the sync thread's processor time, and
    of the page sync, asking the write watch and the guards, and the diffs;
  - `GPU EXECUTING a MS  IDLE b`: the card running core 2's lists (their GPU
    timestamps, read a few frames late), and the frame less it;
  - `DRAWS a  DROPPED b (NO PIPELINE c)`: the title's draws, dispatches, mesh
    dispatches and indirect executions; the calls core 2 dropped, all reasons,
    and of them those with no host pipeline (being made, left out, refused);
  - `MB UP a  DETILED b  BACK c  COPY BACK d`: MB the page sync put into the
    card's memory (exact ranges and diffs), textures detiled on the card,
    read-back textures landed, and ms landing what the card wrote back.

  The thread rows need `VICTORY_CORE2_THREADS` (on), the GPU row
  `VICTORY_CORE2_GPU_TIME` (on).
- **Mod menu: the Z-ROX trainer, built in.** Linked into the title when it
  loads (no injector, no patched game file); the controller's Xbox button or F4
  opens it. Spawn vehicles and weapons, god mode, wanted level, noclip, play as
  another character, time and weather, and more. See
  [Mod menu (Z-ROX)](#mod-menu-z-rox).

## Controls

Each of the title's actions is on the key GTA V on PC has for the same
action. The title's pad layout is the one TheGamer's GTA 6 controls guide
lists (2026-11-22); the keys press the buttons this title uses for them, not
GTA V's.

On foot: W/A/S/D move, the mouse turns the camera, left button shoots, right
button aims, Shift sprints, Space jumps (and rolls while aiming), F gets in and
out, R reloads and melees, Q takes cover, E interacts, Ctrl crouches, C looks
back (tap while aiming: the sight), Tab the weapon wheel (the mouse picks), 1
holsters (a tap of LB), the mouse wheel swaps weapons while aiming (Y), Caps
Lock Focus (L3 + R3, GTA V's special ability), Alt the partner menu (hold
D-pad right, GTA V's character wheel; Alt + X switches character), Up/T phone,
Z the HUD and objectives (hold: quick navigation), Esc pause, P/M the map
(View), G D-pad left, X RB.

In a vehicle: W throttle, S brake, A/D steer, Space handbrake, E horn, H
headlights (tap B), X duck (hold B), Q the radio menu (hold D-pad left; the
mouse picks), Tab the item wheel (hold LB), the right mouse button aims from
the vehicle (LB) and the left one shoots (RB), R the car door's attack or a
motorbike's side kick (X), the left and right arrows the turn signals, C looks
back (tap: road rage), F gets out (double tap: engine left running); Shift
presses A and Ctrl LS (on a motorbike Shift and Ctrl lean: Ctrl + W wheelie,
Shift + S stoppie). In the air: W/S throttle, A/D yaw, the number pad or
I/J/K/L pitch and roll, G landing gear; R, Ctrl, Shift and Tab as on foot (X,
B, LS, LB). Every pad button has a key in every map, so every prompt shows
one. The map switches by itself with what the player is in; F (getting in and
out) and End (the next vehicle map) still work as manual overrides. F1 (or F6)
opens the settings menu (KEY HINTS there shows or hides the key hints), F3 the
panel, F8 frees the cursor, F9 switches mouse look. In a vehicle the camera
stays where the mouse leaves it (no pull back behind the vehicle while you
drive with keyboard and mouse; `VICTORY_VEHICLE_AUTO_CENTER`). On the map the
mouse moves the white cursor, WASD moves the map under it, the left button
sets the waypoint under the cursor.

Not from the guide, so guessed: aiming from a vehicle on LB (as on GTA V's
pad); the aircraft's buttons (GTA V's layout). The guide's combinations need
both keys: cinematic driving is hold Z + Esc, the vehicle menu hold Q and move
the mouse up, inspecting is hold the right button + C.

The key prompts show the keys of the map in use: in a car "[RB]" is SPACE
(the handbrake), on foot X. The icon movie carries as many key sets as its
length holds (an icon whose keys in a set differ from the on-foot ones gets
a child of its own, named `vk1`, `vk2`, ...), and the platform name's case
picks the set (`Xbsx` the pad, `XBSX` set 0, `XBSx` set 1, `XBsX` set 2,
...). With the DualShock icons (the launcher's) there are three: on foot,
cars/motorbikes/boats (the car's keys), helicopters/planes (the
helicopter's); with the Xbox icons two: on foot and every vehicle (the
car's keys). The log line `keys and pad icons drawn` says which map shows
which set (`maps=ON FOOT:0, CAR:1, ...`).

**The mouse as a held stick.** Some prompts want the right stick pushed one
way and held (hot-wiring: the mouse icon in the right ring, "drag left"). While
such a prompt's right-stick icon is on screen, and while a selection wheel's
key is held (Tab, Alt on foot, Q in a vehicle: they press `StickHold` with
their button), the mouse is the right stick held like a knob: move it left and
the stick stays left until you move it back or the prompt goes (`mouse hold`,
400: counts that push it all the way). A keymap can also bind `StickHold`
alone (`all <key> = StickHold`) for the same by hand. The prompt is told by the icon movie itself: the right stick's icons
read `Capabilities.serverString` each frame they are drawn with keys, visible
on the stage, and the layer counts that getter's calls (no movie of the title
reads it otherwise). `VICTORY_LOG=warn,victory_hle::modules::kbm=info` logs `a
prompt wants the right stick held` when one comes.

`keymap.example.txt` lists every binding; copy it to `keymap.txt` to change
them. The key prompts name the keys of the on-foot map as the keymap sets them
when the game starts.

The mod menu has buttons and keys of its own: see
[Mod menu (Z-ROX)](#mod-menu-z-rox).

| Setting | Values |
| --- | --- |
| `VICTORY_KEY_GLYPHS` | `solid` (the launcher's default): key prompts on; `0`: off |
| `VICTORY_PAD_GLYPHS` | `auto` (the default): PlayStation icons when a DualShock 4 or DualSense is connected at start, else Xbox's; `ds4` or `xbox` fixes them |
| `VICTORY_SONY_PAD` | on: DualShock 4 and DualSense read directly over HID (USB, Bluetooth, rumble), in slots XInput leaves empty; `0`: leave them to a tool that makes them Xbox pads |
| `VICTORY_RUMBLE` | 100: the pads' rumble at the title's strength; `0` to `100`: that percentage of it (`0` none), for Xbox and PlayStation pads alike; the menu's RUMBLE, live |
| `VICTORY_VEHICLE_AUTO_CENTER` | `mouse` (default): a vehicle's camera stays where the mouse leaves it while you play with keyboard and mouse (a pad gets the game's re-centring); `off`: never re-centres; `on`: the game's always |
| `VICTORY_MAP_CURSOR` | on: on the map the mouse moves the white cursor and the waypoint goes under it; `0`: the older map mode (the mouse as the left stick) |
| `VICTORY_MAP_CURSOR_SPEED` | `1`: the map cursor's speed (0.1 to 8) |
| `VICTORY_MOUSE_SENS`, `VICTORY_MOUSE_INVERT`, `VICTORY_MOUSE_AIM` | the settings menu's mouse speed, invert Y and aim speed over the keymap's `mouse sensitivity`, `invert`, `aim` |
| `VICTORY_KEY_HINTS` | on: the box of the map's keys after each switch; `0`: off |
| `VICTORY_START_MENU` | on: the settings menu opens on the start screen (Enter or A still starts the game); `0`: not |
| `VICTORY_AUTOSTART` | `1`: the game starts itself with no key pressed and no focus taken (START GAME picked, then A pulsed through our own input until play); on by itself with `VICTORY_BENCH` or the start screen's START BENCHMARK |
| `VICTORY_WINDOW_FRONT` | `1` (unattended runs only): the title's window takes the focus and is brought to the front once (it is kept behind otherwise while the auto-start or a benchmark runs); to test the 33.3 ms floor of background benchmarks (docs/topics/benchmark.md "The 33.3 ms floor") |
| `VICTORY_AUTOSTART_SKIP_CUTSCENES` | with the auto-start: hold A through the first N cutscenes (`-1` all; unset: none) |
| `VICTORY_KEYMAP` | a keymap file; the launcher uses `keymap.txt` beside it when there is one |
| `VICTORY_KBM` | `0`: no keyboard-and-mouse pad (the old I/J/K/L stand-in) |
| `VICTORY_ZROX` | on: the Z-ROX mod menu is linked into the title; `0`: the title as it is |
| `VICTORY_VEHICLE_DETECT` | on; `0`: the map only by F and End |
| `VICTORY_CAMERA_LOOK` | on: the mouse turns the active camera 1:1 in its own look input (see below; F9 switches it in game); `0`: the mouse is the right stick |
| `VICTORY_MOUSE_TRACE` | `1`: log every pad read's mouse turn |
| `VICTORY_GAME_TIME` | on by default: the title's game step follows real time: its 1/15 s ceiling (slow motion below 15 fps) becomes `VICTORY_GAME_DT_MAX` (run gametime1: game clock 0.79-0.93x of real time without it, 0.99-1.00x with it); `0` keeps the title's ceiling (docs/topics/display.md "Game time") |
| `VICTORY_GAME_DT_MAX` | seconds, 0.01 to 2: the step's ceiling with the fix (a load hitch moves the world at most this much); 0.25 by default |
| `VICTORY_UNLOCKED` | on by default (run unlocked1: menu 134-138 fps instead of 30, game clock 1.00x in play); `0` keeps the title's 30 fps. Every frame limiter lifted: the title's 30 fps interval paces nothing (frame waits end at once), its own 30 fps limiter of the loading and front-end screens is off, presents tear when the system allows it, tokens follow real time, and the game step has neither the 30 fps floor (2x speed at 60 fps) nor the 1/15 s ceiling; implies `VICTORY_GAME_TIME` |
| `VICTORY_FPS_CAP` | frames a second, with `VICTORY_UNLOCKED`: frame waits of each kind at most this often; none by default |
| `VICTORY_PACE` | on by default since run pace2 (`0` off); `1`: with `VICTORY_UNLOCKED`, frames reach the screen on an even beat instead of in short/long pairs: under core 2 the host queue waits before each picture's copy until the last picture plus the frames' own cost (the median of their pairs' natural means) and the title's frame token waits for its picture, so the pictures and the title's game steps follow one beat; without core 2 the title's flip wait is held instead; `turns`: off and on by 6 s turns (the benchmark splits its figures by them). Every 5 s an `even pacing` line (docs/topics/display.md "Even pacing") |
| `VICTORY_PACE_AT` | `show` under core 2 (the picture); `flip`: hold the title's flip wait instead of the picture (round 1's place, for comparison) |
| `VICTORY_FRAME_TOKENS` | `ticks`: frame tokens count the title's intervals of real time (skipping on slow frames, as a console's do), not frames; on with `VICTORY_UNLOCKED` |
| `VICTORY_GAME_SPEED_LOG` | on: every 5 s a `game speed` line: real seconds, the title's game clock and its unclamped clock over them (1.00x is real time), fps, the step and its bounds; `0`: off |

The launcher's defaults beyond the controls:

| Setting | Launcher | Does |
| --- | --- | --- |
| `VICTORY_WINDOW` | `borderless` | `windowed` for a framed window (Alt+Enter switches) |
| `VICTORY_WIDE`, `VICTORY_RENDER`, `VICTORY_DLSS` | `native`, `1080p`, `on` | the screen's own size (no bars), rendered at its 1080p and upscaled by DLSS; `VICTORY_WIDE=screen`: the 4K-sized picture scaled down, `off`: 16:9 |
| `VICTORY_PRESENT_FIT` | on (code default) | `0`: the swap chain at the picture's size, stretched |
| `VICTORY_STREAMLINE_DIR`, `VICTORY_DLSSG` | the SDK under `E:\CGBJ-deps`, `1` | frame generation |
| `VICTORY_DLSSG_HOLD`, `VICTORY_DLSSG_RETAIN` | `8`, on | frame generation stays on through short gaps, keeps its memory |
| `VICTORY_PIPELINE_STEAL` | `1` | a waiting thread makes its own pipeline |
| `VICTORY_DYNAMIC_SLOTS` | unset (code: 2^19 on a card of 1,000,000 views, up to 2^20 on bigger ones) | view slots for descriptor tables made per draw; 2^18 ran out at the world's first frames (draws dropped, "no free dynamic descriptor slots"); on a 1,000,000-view card the title keeps at least 400,000 of its own |
| `VICTORY_REFLECTION_CLEAR` | `mean` | reflections of hit rays get the average light; `1`: black; `0`: not cleared. Only while the structure builder does not run: with `VICTORY_BVH_BUILDER=1` the rays write the reflections and this does nothing |
| `VICTORY_PANEL` | `1` | the stats panel (F3) |
| `VICTORY_BVH_BUILDER` | `1` | ray tracing: the title's BVH builder runs, its structures are kept as DXR ones, its trace programs use the RT cores (`VICTORY_RT_QUERY=all` follows); `0`: off, and every builder stage and shadow-ray pass is dropped (~150 a frame) |

The prompts switch on the input you last used: a key or the mouse shows the keys,
a pad's button or stick the pad's icons. To see it in the log, start with
`VICTORY_LOG=warn,victory_hle::modules::keyglyphs=info`: `icons switched` at
every switch, and every ten seconds `icon code read the platform name` with a
count (the prompts' own code at work).

The drawn icons are pure white and black like the game's own, because the prompts
tint whole icons while a button is pressed or held (black parts take the pressed
colour, white stays): they press and hold exactly as the game's icons do.

**Pictures of every key, for a launcher's key bindings.** `victory key-icons
<folder>` draws every key a keymap can bind, exactly as the prompts draw its cap:
letters, digits, F1-F24, the number pad, the arrows, Shift/Ctrl/Alt (both and
each side), Space, Enter, Tab, Caps Lock, Esc, Backspace, Insert, Delete, Home,
End, Page Up/Down, Pause, the punctuation keys, the mouse buttons and the wheel
(114 in all). For each it writes `<name>.png` (transparent around the cap,
`--height` pixels high, 128 by default, as wide as the cap) and `<name>.svg` (the
same outlines, any size), `<name>` being the key's name in `keymap.txt` (`W`,
`LShift`, `Mouse1`, `WheelUp`, `PageUp`, `Numpad7`, `Comma`), and `keys.json`
listing them all (name, the cap's text, files, size). The names are in the
game's font when `--game <folder>` (or `VICTORY_GAME_DIR`) holds its `data.rpf`,
else in a small font of ours. The game's font is not ours to hand out, so the
pictures are made on your machine and not kept in this repository:

```
target\release\victory.exe key-icons E:\VictoryKeyIcons --game "E:\GTA 6"
```

Every one of these keys now has a cap in the game's prompts too. Before, keys
such as Page Up, Insert or the comma showed a dash when bound.

**Mouse look.** The mouse turns the camera by an angle: `mouse degrees`
(0.025) a count times `mouse sensitivity` (times `mouse aim`, 1 by default,
while the right button aims), with no stick, dead zone, smoothing or
acceleration in between. Cameras turn through a look helper whose rebuild
(image+0xe4e3d0) makes each frame's turn (radians, yaw then pitch) from the
look stick, and marks the helper as looked around with: a byte at +0x94 and
the title's clock (image+0xabbef40) at +0x90 while the stick is pushed. The
mouse's turn is added right after that rebuild, and the helper is marked the
same way, so the camera's follow logic knows the player is looking around and
does not pull the camera back behind the player while the mouse turns it (it
did before: the turn went in later, unmarked). The counts are taken at that
moment, so each frame turns by exactly what the hand did up to the camera's
own update. Any camera whose helper lies in the director's active camera
(its +0x910; the director caught at its constructor image+0x5bcc730 and
destructor image+0x420e480) takes the mouse: the on-foot and boat camera
(class 0x1f13c983, helper at +0x1cc0) and other cameras built on the same
helper. Every hook is checked byte for byte against 1.0.2.1. While a wheel is
held, a held-stick prompt is on screen or `StickHold` is down, the mouse is the
stick instead (above). F9 switches mouse look off and on;
`VICTORY_CAMERA_LOOK=0` turns it off. The log says every 30 s how many frames
the mouse turned a camera (`other_cameras`: of a class other than the on-foot
one).

**The mouse in the map and the menus.** While the title is paused (its game
clock, image+0xabbef40, standing still over two frames: the pause menu, the
map, loading) no camera takes the mouse, even one that still updates under the
menu: before, camera look ate the mouse there. And when a View key (P, M or V)
opened the map, the mouse moves the map's cursor: it is the **left** stick
there, which the map's cursor follows on a pad (the user's report of
2026-12-01: the mouse, as the right stick or a camera's, could not move it).
Esc or Backspace (backing out of the map), or P again, end that, and so does
the title running on. `mouse map = 0` in the keymap keeps the right stick in
the map too. The log says `the map is up; the mouse moves its cursor` and
`the map closed`. A map opened from the pause menu's tabs (not with a View
key) keeps the mouse on the right stick.

Where no camera takes the mouse (menus, cameras without the helper, or mouse
look off), the mouse is the right stick, made when the title reads the pad
(once a frame): the movement since its last read, over the time since. Past
full deflection (`mouse full`, counts a second at sensitivity 1: raise it for a
high-DPI mouse) the rest is carried into the next frames for up to `mouse
carry` (100 ms). The title's own stick dead zone is 0.25, which `mouse
deadzone` matches. `VICTORY_MOUSE_TRACE=1` logs every read and the mouse
thread's events once a second.

**Key caps in text and bars.** The title places every icon by the left edge of
a 64 x 64 box: in a line of text (image+0x2a52d80 writes the size; the inline
object's layout, image+0x58ab7b0, draws the icon a gap in) and in its bars'
icon elements (image+0x58c9570: the icon at the element's left edge, the
element as wide as the square whatever the key, as in the start screen's
"ACCOUNT PICKER [F]  PLAYER [SPACE]"). A key wider than the square (SHIFT,
SPACE, CTRL, the WASD cluster) used to be drawn centred on it, so it reached
into the words before it ("PLAYER[SPACE]", 2026-12-01). Now a wide key starts
where a single key starts in the square (its 50-twip margin) and reaches past
it on the right only, so every key has the same gap before it as F and the
pad's icons. In text, while the keys are shown, the box is also as wide as the
key (its reach in the icon movie plus that margin), so the words after it keep
their gap too; in a bar the element stays the square's width, so a wide key
there reaches into the gap after it. The log line `text boxes of icons wider
than the square` lists the widened icons when the movie is made, and every
30 s how many boxes were widened.

## Settings menu (F1)

**F1** or **F6** (the keymap's `Settings`, so `keymap.txt` can move them) or
the pad's **RB + D-pad right** opens and closes VIctory's own settings menu: a
box in the middle of the screen, drawn by us in the stats panel's lettering
(not the title's UI). While it is open the title gets no keys, buttons, sticks
or mouse movement, and the Z-ROX menu no buttons.

On the game's start screen (the grey screen where you pick the profile and
press A) the menu opens by itself once, START GAME on top: **Enter, Space or
A start the game** from any entry, as without the menu, and Left / Right
still change entries first if you want. `VICTORY_START_MENU=0` (GAME page)
keeps it shut there.

| | Keyboard | Pad |
|---|---|---|
| Pick an entry | Up / Down, W / S | D-pad up / down |
| Change it | Left / Right, A / D, Enter | D-pad left / right, A |
| Page | Q / E, Page Up / Down, Tab | LB / RB |
| Apply | F | X |
| Close | Esc, Backspace, F1, F6 | B, RB + D-pad right |

**Changes wait until you apply them.** A changed entry is marked `*` and its
value turns blue; the line under the list counts the changes not applied. Under
the list are three buttons: **APPLY** (saves them; entries tagged `LIVE` take
effect at once), **APPLY AND RESTART** (saves them, then the game closes and
starts again by itself, so entries tagged `RESTART` take effect; progress not
saved in the game is lost) and **DISCARD**. Each entry's tag on the right says
when it takes effect: `LIVE` (green) at once, `RESTART` (grey) at the next
start, `NEEDS RESTART` (amber) saved but not in effect yet. Closing the menu
with changes not applied asks once more; closing again drops them. At the
start screen, starting the game applies the changes first.

Pages: **DISPLAY** (below), **CONTROLS** (keyboard and mouse on or off, mouse
look, mouse speed, invert, aim speed, the car camera's re-centring, the map
cursor and its speed, key hints, key and pad icons, PlayStation pads, rumble
strength 0-100 %, vehicle detection), **KEYS** (pick a map, then Enter on an action and press the new key
or mouse button; Esc keeps the old one; RESET KEYS goes back to the defaults;
kept in `keymap.txt`, taken at once) and **GAME** (skip movies, the Z-ROX menu,
the start-screen menu). The mouse's entries are `LIVE`.

| Entry | Choices | Applies |
|---|---|---|
| OUTPUT | the screen's shape at the 4K's area (`VICTORY_WIDE=screen`, 4296x1800 on 3440x1440), native (the screen's own size), the display's other modes of the screen's shape, 16:9 | next start |
| RENDER | the game's own (two thirds), DLSS DLAA / Quality / Balanced / Performance / Ultra Performance, 1080p, 1440p, each with its size for the output picked (`VICTORY_RENDER`) | next start |
| UPSCALER | the game's own upscale, DLSS Super Resolution (`VICTORY_DLSS`: `0` or `on`; read by the DLSS upscaler, which lands separately) | next start |
| DLSS PRESET | NVIDIA's default, J, K, L, M (`VICTORY_DLSS_PRESET`) | next start |
| RAY TRACING | on, off (`VICTORY_BVH_BUILDER`) | next start |
| FRAME GEN | off, DLSS 2x, 3x, 4x (`VICTORY_DLSSG`, `VICTORY_DLSSG_FRAMES`) | at once while frame generation runs in this game, else next start |
| REFLEX | on, on + boost (`VICTORY_REFLEX`; Reflex runs with frame generation) | at once with frame generation |
| STATS PANEL | on, off (`VICTORY_PANEL`; F3 still shows and hides it) | at once |
| WINDOW | borderless, windowed (`VICTORY_WINDOW`; Alt+Enter still switches) | next start |
| FRAME RATE | unlocked, the game's 30 fps (`VICTORY_UNLOCKED`) | next start |
| FPS CAP | none, 30 to 144 (`VICTORY_FPS_CAP`) | next start |

APPLY saves to `settings.toml` in the data folder (`VICTORY_DATA_DIR`): one
`NAME = "value"` line under `[switches]` for each entry changed. Every start
applies it over the launcher's value of that switch, so only what was picked
differs from the launcher; delete a line (or the file) to go back. A failed
write shows in red on the menu. `VICTORY_SETTINGS=0` neither reads nor writes the file (for
comparing runs); `VICTORY_SETTINGS=<file>` uses another. The design, and what
the sizes are, is in [docs/topics/display.md](../topics/display.md) "Output and render sizes".

## Mod menu (Z-ROX)

The **Z-ROX** trainer (GPL-3.0-or-later; its source is in [zrox/](../../mods/zrox/README.md))
is built into victory.exe. When the title loads, its trainer is linked into the
title's image and runs inside the title's own cheat-input handler; no
`Z-ROX.exe` injector and no patched copy of the game file are needed. Only the
title's build 1.0.2.1 is supported: the console line `mod menu` says whether it
was linked, and any other build runs as it is. `VICTORY_ZROX=0` leaves it out.

What it has: **Spawn vehicle** (every vehicle by name, with a search field),
**Player** (heal, invincible, infinite ammo and stamina, fast run, bullet, fire,
explosion and fall proofs, no ragdoll, noclip, relationship and criminal
status, *Wanted level*: clear it, clear heat (every faction forgets your
crimes and the car it saw you in), or both at once, never wanted (on / off), or
set it to any level from 0 to 6 stars, *Money*: your cash and bank as they
are, an *Amount* ($1,000, $10,000, $100,000 or $1,000,000) and a *Target*
(cash or bank) to *Give* it to, the bank refused while you have no bank
account yet, *Set cash* to an amount you type, or *Clear cash* (the bank and
stash stay), and
*Character*: play as Jason, Lucia or Mandy, save the person nearest
you and play as them, clothes), **Vehicle** (repair, flip upright, boost,
invincible vehicle, engine, more power), **Weapons** (any weapon you can
carry), **World** (teleport to the
waypoint, time of day, freeze time, weather, slow motion, clear the area, skip
mission or cutscene, No NPCs), **Teleports** (debugging spots from the densest
city to open country: Downtown, Industrial, the airport runway, Suburbs North
and South, Key Lento, Hamlet, Marsh, Stone Hills, North Beach; to the free camera; save
a spot and come back to it; show your position), **Free camera** (on: the
camera leaves you and flies on its own while you are held where you stood;
off: it comes back to you), and **Unload Z-ROX** at the bottom of the first
page.

**Free camera.** Switch it on in the menu (or Shift+F4), close the menu, and
fly: move (left stick, or the keys you walk with) goes where the camera looks,
jump goes up, crouch goes down, sprint flies five times as fast; look (right
stick or the mouse) turns it. Far from you the world loads around the camera.
Switch it off (menu or Shift+F4) to have the camera back on you; *Teleports* >
*To the free camera* puts you on the ground under it instead. A cutscene or a
load that takes the camera puts it back on you by itself.

The spots come from the game's own map data (each area's streaming shape;
Key Lento is also measured in a run, and the runway's middle is worked out
from the airport's shapes, so it may be a little off). Each teleport lands you
on the ground and `zrox.log` names where; to keep another place, fly there with
the free camera and *Save this spot*.

**Opening and closing the menu**

| | Xbox controller | Keyboard and mouse |
|---|---|---|
| Open / close | **Xbox button** (the guide button in the middle), or **RB + D-pad left** (hold RB, press left) | **F4** |
| Close from the first page | B | Esc |

The title never sees the Xbox button (the console keeps it for itself), so it
does nothing else in the game. Windows opens its Game Bar with that button
unless "Open Xbox Game Bar using this button on a controller" is off
(Settings, Gaming, Xbox Game Bar): turn it off.

**In the menu**

| | Xbox controller | Keyboard |
|---|---|---|
| Move up / down | D-pad up / down (hold to scroll) | Up / Down arrows, or Numpad 8 / 2 |
| Page up / down | LB / RB | Page Up / Page Down |
| Select, switch on or off | A | Enter, or Numpad 5 |
| Back one page | B | Esc, or Numpad 0 |
| Search (the vehicle list), an amount (*Set cash*) | | type letters, digits, space, `-` `.` `,`; Backspace deletes (and goes back when the search is empty) |

Money is the title's own: cash and bank are an item in the player's
inventory, in accounts, read through the title's inventory commands (the
accounts its own balance reads use). Cash is added the way picking up cash
adds it; the bank through the same add of the title's, with the bank account
as the place. Whether you have a bank account is the title's answer too: its
command says whether your inventory holds a bank container. On the Money
page select *Amount* or *Target* to change them, then *Give*. A change lands
a moment later; the menu then says what you have
([docs/topics/trainer.md](../topics/trainer.md)).

With the stats panel on (F3, or `VICTORY_PANEL=1`) the menu moves right, to
just past the panel, at any window size, and back when the panel goes. The
menu's movie draws one of its stage pixels to one pixel of the game's picture
(not stretched to it), so VIctory shares the picture's size with the menu
(page version 4) and the move is the panel's edge in the picture's pixels: on
a 3440 x 1440 screen (picture 4296 x 1800) 716 pixels. Before, the menu took
the panel's share of the picture as a share of its 1920-pixel stage and moved
only 293, still under the panel (the user's run of 2026-12-01). The menu's
black box starts on the picture's top row, with no gap above it, as the panel
does (it was 72 of the picture's pixels down: 57 on a 3440 x 1440 screen); in
a window with bars above the picture (4:3, tall) that is the picture's top
edge, below the bar.

While the menu is open the D-pad, A, B, LB, RB and Menu (Start) work only in
the menu, not in the game; a controller's sticks and triggers still play. The
keyboard belongs to the menu: the keys move nothing in the game, while the
mouse still turns the camera. The other trainer hotkeys do nothing while it is
open.

**Hotkeys** (keyboard, menu closed)

| Key | Does |
|---|---|
| F5 | spawn a vehicle 5 m ahead and seat you in it |
| Shift+F6 | give the weapons named in `zrox.toml` (`weapons = "..."`; none by default), with ammo (F6 alone is VIctory's settings menu) |
| F7 | clear the wanted level |
| F2 | never wanted (on / off; the same switch as the menu's, read from the game) |
| Insert | invincible (on / off) |
| F10 | spawn a companion 3 m ahead |
| F11 | place a prop 2 m ahead |
| F12 | log the nearest people, vehicles and objects to `zrox.log` |
| Shift+F12 | show what lies straight ahead |
| Shift+F4 | free camera (out / back to you) |

The controller has no trainer hotkeys: use the menu. Z-ROX's own F8 and F9
are VIctory's free-mouse and mouse-look keys, so never wanted and invincible
moved to F2 and Insert. All of these, and the vehicle, weapons and ammo the
hotkeys use, can be changed in a `zrox.toml` next to the game's executable
(the built-in settings are `crates/victory-zrox/zrox.toml`); `zrox.log` there
says what the trainer did.

The menu's look is Z-ROX's compiled movie
(`zrox/crates/zrox/menu/menu.gfx`), the repository's second binary file, an
exception to the asset policy like the BCPack tables
([docs/topics/asset-policy.md](../topics/asset-policy.md)).

## Known issues

- **Mouse look needs the camera's look helper:** cameras built without it
  (some vehicle and cinematic cameras) still get the mouse as the right stick.
  At 10-20 rendered frames a second aiming feels slower than the mouse is: the
  camera moves when a frame is drawn. Scripts that switch the look input off
  (a fixed camera in a cutscene-like moment) do not stop the mouse's turn of a
  camera that still runs its helper.
- **Vehicle keys** are the series' layout on GTA V's pad buttons, not yet
  checked against this title's (on foot is: Space jump, Shift sprint, R
  reload, Ctrl crouch, Q cover). The open keyboard and mouse work is listed in
  [docs/topics/controls.md](../topics/controls.md).
- **Rainbow noise on a face, sometimes:** in the opening cutscene a character's
  skin can show multicoloured noise on some launches and not others (a texture
  holding the wrong data, or read before it arrived). A check before the skin
  bake went in (`VICTORY_BAKE_CHECK`); faces have been clean since, though it
  only ever showed on some launches.
- **Frame generation at ~20 rendered fps** adds noticeable input lag and still
  resets its pacing at frames over 100 ms.
- **Ray-traced light is on through the launcher, off without it:** `Play-VIctory.cmd`
  sets `VICTORY_BVH_BUILDER=1` (the code's default is off; `0` turns it off). Off,
  reflections of what rays hit get a stand-in (the average light), not real
  reflections, and every builder stage and shadow-ray pass is dropped. On, it cost
  about 28 ms more CPU a frame, with blocks of wrong light, when first tried (run
  rel-rt); the fixes for the blocks follow. The node test and node formats were checked against the
  GDK's own builder (no mismatch; [docs/topics/ray-tracing.md](../topics/ray-tracing.md) "Structure format",
  tests need `VICTORY_BVH_GDK=<folder>`). Two switches for the blocks and the
  overlapping dynamic structures:
  `VICTORY_FAULTS_WINDOW=<frames>` lets the pages taken from shaders' faults
  (`VICTORY_FAULTS_ALL`) count again every so many frames (they were a cap for
  the whole run, reached 30 s in; on by default since 2026-12-01, 128 frames, as
  every validated ray-tracing run had it; `0` or `off`: the run-long cap);
  `VICTORY_BVH_SIZES_WAIT=2` (off by default) has the title's present wait until the structures' sizes asked for that frame have landed (a
  test of the cause, slow). Run bvh1's dump showed the cause of the blocks:
  every static structure the title unpacks is left without a box hierarchy
  (the walk: `VICTORY_BVH_DUMP=<dump folder>`, a test in `victory-shader`);
  `VICTORY_BVH_TRACE=1` now also logs the builder dispatches that unpack the
  first 24 static structures (program hash, arguments) and the pages turned
  down. Run bvh2 found why: the box-unpacking programs (console wave64) ran
  every lane of a level's partial last group on the 32-lane card; translator
  v9 starts such programs with the lanes past the dispatch's count cleared
  (refill the caches: `victory shaders`, `victory warm`). Translator v10 does
  the same for the builder's ten programs with a group barrier (their sums
  and scans over a group ran the surplus lanes too). The index and vertex
  buffers the builder unpacks and builds leaves from are now made ready
  before its dispatch (they are named only inside its array of triangle
  descriptions, and were read as zeros: 73 % of the static structures'
  leaves had no vertices) by geometry readiness (on by default since run
  bindrun2: 0.05 % of the leaves without vertices, at 9.5-11 fps;
  `VICTORY_BVH_GEOMETRY=0` turns it off; the card spells of run rel-rt3 were
  the walks through the broken dynamic structures, fixed since), and
  the ten-second line counts it ("geometry"). At the submission of every list
  that names a buffer, its arena pages of the last 4 frames are compared whole
  with title memory, as round 4 did (runs geo1 and geo2, which compared less,
  had the blocks back), and a small buffer's own bytes in older pages too; a
  buffer in a title buffer that shaders write (skinned vertices) can be copied on
  the card into the pages that hold it for the builder (`VICTORY_BVH_SKINNED=1`;
  off by default: with it the blocky light came back, run geo3s0). `VICTORY_BVH_DEAD=1` gives pages turned down a page of zeros for 64
  frames instead of a fault note at every access (off by default: not neutral;
  `ab:<seconds>` turns it on and off by turns in one run). The title reads each
  new dynamic structure's compacted size back through a buffer copy, in the
  same list, of what the builder's size program wrote; that copy is made on the
  card at its place now. Done on the CPU at submission, it read another
  structure's size, and the compacted copies overwrote their neighbours
  ([docs/topics/ray-tracing.md](../topics/ray-tracing.md), "Known gaps").
- **Ray tracing on the card's RT cores: the default whenever the title's ray
  tracing is on (`VICTORY_BVH_BUILDER=1`)**: stage 1 keeps DXR structures of
  the title's, and the trace programs of stage 2's tables (`VICTORY_RT_QUERY`,
  `all` by default) trace them with ray queries in place of their walks (runs
  rt22run, rt25run, rtallq: every dispatch given its TLAS, no device loss)
  ([docs/topics/ray-tracing.md](../topics/ray-tracing.md) "On the RT cores").
  Under core 2 (`VICTORY_CORE=2`) both run in core 2's recordings, on by
  default with the builder unless `VICTORY_RT_QUERY=0` (`probes\Run-Core2.ps1`
  passes `0` unless `-RtQuery all`); line "core 2 rt cores" every 5 s; the
  probe `VICTORY_RT_RAYS` is off there unless set
  ([docs/topics/ray-tracing.md](../topics/ray-tracing.md) "Core 2").
  `VICTORY_RT_STRUCTURES=1` (on by default with the builder, `0` off; needs the builder,
  `VICTORY_BVH_BUILDER=1`) keeps DXR acceleration structures of the title's
  every frame, used by nothing yet: the leaves read out of the console
  structures on the card, a BLAS per bottom level (static ones built once,
  dynamic ones refit when the builder names them), a TLAS per top level a
  frame; each new shape of pass is first closed on a list of ours (stage 1
  turns itself off with the reason if it does not, never the title's list),
  the programs are made on a thread of their own; every ten seconds an "rt
  structures: status" line (walking dispatches seen, passes, why they did
  not run, why stage 1 is off) and, when they ran, an
  "rt structures: a frame" line with the builds, their card and CPU time
  and memory. `VICTORY_RT_MB` bounds the BLASes' memory
  (1024). Every dynamic BLAS is refit at every pass (the title builds them in
  batches its builder dispatches name only a few of; `VICTORY_RT_REFIT=named`:
  only the named and those whose header changed, as before). Core 2: a ray-query
  recording after builder stages that followed the pass builds its TLASes again,
  `VICTORY_RT_REFRESH` a frame (4; `0` off); `VICTORY_RT_REFRESH_REFIT=1` refits
  the dynamic BLASes first (`turns`: on in even 30 s turns; off by default),
  those the pass rebuilt in place too (`VICTORY_RT_REFRESH_REBUILT`, on; `0` off);
  a list sent behind such stages without a refresh gets a late refresh sent ahead
  of it (`VICTORY_RT_LATE_REFRESH`, on; `0` off).
  Diagnostics builds add an agreement probe (`VICTORY_RT_RAYS`, 256
  rays a frame; needs the Windows SDK's `dxc.exe`, `VICTORY_PC_DXC`):
  `RayQuery` against the emulated walk of the title's own structures, aimed
  at instances that have a BLAS, each disagreement put under its first
  cause (an instance without a BLAS, a stale or incomplete BLAS, the walk
  cut by a page without a copy or by its limits, unexplained). Dynamic
  structures the title changed lately are refit at every pass; changes are
  also found by a hash of each header. The census also hands the
  structures it finds (the top levels' instance nodes, the bottom levels they
  name) to title memory by address, whose pages are made ready over the next
  frames, before the title's rays fault on them: `VICTORY_RT_PAGES` pages a
  frame (128; 0 off: pages come from faults only, as before),
  `VICTORY_RT_PAGES_ALL` in all (16,384, 1 GiB). A candidate top level whose
  header page is there but holds neither level's header (one outside title
  buffers whose page is a window by address, as the distant shadows' 0xd5d1ac100)
  is read through the copy its builder's root views write: its bytes are copied
  on the card into the pages the census reads, ahead of it (`VICTORY_RT_THROUGH=0`:
  never). Diagnostics builds log where
  the probe's walks were cut (the page each lacked, named) and count the
  census's instances by their bottom level's state. Tests
  on WARP (`crates/victory-gpu/src/rt/tests.rs`, with `VICTORY_BVH_GDK`,
  `VICTORY_BVH_DUMP`) and the stage-0 probes in `victory-shader` (`bvh_dxr`:
  `VICTORY_RT_FRAME=nodes` and `VICTORY_RT_EMPTY=nan` try the rejected
  variants, `VICTORY_RT_DEBUG=1` prints more, `VICTORY_RT_OUT=<folder>` is
  where the probes' HLSL is compiled). The traversal loops' census:
  `VICTORY_RT_CENSUS=<shader save folder>` (`victory-shader/tests`).
- **Ray tracing on the RT cores, stage 2 (rounds 1-3d): built offline, not run
  in the game.** `VICTORY_RT_QUERY=<hash,...>` (the names `VICTORY_SHADER_SAVE`
  gives the containers; `all` for every program the table knows; `all` by
  default with `VICTORY_BVH_BUILDER=1`, off without it) translates the named trace programs with their traversal loops
  replaced by inline DXR `RayQuery`s, roles by hand
  (`crates/victory-shader/src/rt_query.rs`). For the programs the user's
  scene dispatches use
  `VICTORY_RT_QUERY=5f13c9550dc4ab39,f607780aa8e502d0,f22a76fcb967ee59,3592426e3e9142d8,b58eb3ca6ee46427,36f04a4ed0ad1d9b,6d7fe7745ab9c6d8`
  (with `VICTORY_RT_STRUCTURES=1`):
  - `5f13c9550dc4ab39` `CS_IrradianceCache_ShadowTrace` and
    `f607780aa8e502d0` `CS_IrradianceCache_ShadowTrace_WithFar` (both its
    loops; the second refuses front faces): one opaque query each, the first
    hit ends it;
  - the others by steps: DXR picks each instance and triangle node, the
    title's own loop code tests it, runs its candidate code (the opacity
    test, the material table, what it keeps apart) and keeps what it keeps;
    a triangle it takes is committed. `f22a76fcb967ee59`
    `CS_ScreenProbes_TraceRays_RayBinning_BVH_Mixed_ShaderBinning_WithFar`:
    all five loops (1-3 the probe's ray with the material table, 4-5 is the
    probe inside geometry); `3592426e3e9142d8`
    `CS_Primary_GatherVBuffer_WithFar` and `b58eb3ca6ee46427`
    `CS_IrradianceCache_GatherVBuffer_WithFar`: all eight loops each;
    `36f04a4ed0ad1d9b` `CS_GatherAlphaVBuffer_WithFar`: all four (loop 4
    straight up).
  - Round 3b: `6d7fe7745ab9c6d8`
    `CS_RaytraceVBuffer_RayBinning_ShaderBinning_Mixed_WithFar` (all seven;
    its alpha test picks views from the heap; the mask is the ray's bin
    register) and the programs without the far field, all loops:
    `3d121c93c7f9a057` `CS_GatherAlphaVBuffer`, `a74a0746279f960d`
    `CS_IrradianceCache_GatherVBuffer`, `aeb93e0888250bd3`
    `CS_Primary_GatherVBuffer`, `9ac4b1d124bf5473`
    `CS_ScreenProbes_TraceRays_RayBinning_BVH_Mixed_ShaderBinning`,
    `41d9434155880e8a` `CS_RaytraceVBuffer_RayBinning_ShaderBinning_Mixed`,
    and `be59cd593738e557` `CS_PPR_Raytrace`.
  - Round 3c: `0873f80dd84a3c5c` `CS_RaytraceShadows_Mixed` (three first-hit
    loops) and the wave64 programs `4e816e1ef600ddcf`
    `CS_TraceShadowRays_Fullres`, `0f9382de73901605` / `f76abe011ea678b3`
    `CS_ScreenProbes_TraceRays_BVH_{Shared,Mixed}_ShaderBinning` and
    `ca91c1392fd098a4` / `d5f6125b52723fc9` (the same `_WithFar`), all loops
    by steps. Round 3d: `07c93bfb77fecebb` `CS_TraceShadowRays_Full`
    (wave64), its loop 2 by steps. Round 3e: its loop 1 by steps too; that
    loop takes its top level from a view picked from the heap, which no TLAS
    word names, so the dispatch gets a TLAS table instead (the user-data word
    `USER_RT_TLAS_TABLE`: by top-level address, the TLASes stage 1 built
    earlier in the same list) and the loop looks its top level up in it; a
    top level not in it walks (the design doc's "Stage 2 round 3e"). Every
    family A program of the table:
    `VICTORY_RT_QUERY=5f13c9550dc4ab39,f607780aa8e502d0,f22a76fcb967ee59,3592426e3e9142d8,b58eb3ca6ee46427,36f04a4ed0ad1d9b,6d7fe7745ab9c6d8,3d121c93c7f9a057,a74a0746279f960d,aeb93e0888250bd3,9ac4b1d124bf5473,41d9434155880e8a,be59cd593738e557,0873f80dd84a3c5c,4e816e1ef600ddcf,0f9382de73901605,f76abe011ea678b3,ca91c1392fd098a4,d5f6125b52723fc9,07c93bfb77fecebb`;
    `VICTORY_RT_QUERY=all` takes the same and family B's two.
  A dispatch gets a TLAS (the user-data word `USER_RT_TLAS`) when stage 1
  built it earlier in the same list; else the program takes its loops as
  before. The switch keys the shader cache when set; without it every
  program translates as before. Tests on WARP: `victory-shader` `ray_query`
  and `rt_query` (`VICTORY_RT_PROGRAMS=<shader save folder>`: each program
  of the table translates and validates both ways), `victory-gpu`
  `rt::query_tests` (with `VICTORY_BVH_DUMP`; `VICTORY_RT_QUERY_RAYS`, 8192
  rays a top level; `VICTORY_RT_DEBUG=1` prints odd rays;
  `VICTORY_RT_NO_CULL=1` steps without the culling flag). Each loop's roles
  as the template reads them: `VICTORY_RT_ROLES=<hash,...>` with
  `VICTORY_RT_CENSUS=<shader save folder>` (`victory-shader/tests`
  `family_a_census.rs` `loop_roles`); `VICTORY_RT_FORMS=1` with it emits a
  wave64 loop replaced as for hosts of 64- and 32-lane waves
  (`VICTORY_WAVE_WHY=1`: the forms tried).
- **Stage 2 round 4 (family B): built offline, not run in the game.** The same
  switch takes two programs whose traversal is the second template (the top
  level walked once a wave, each lane's bottom levels in an inner loop):
  `559d9f0184e15fe3` `CS_TraceShadowRays_Checkerboard` (the first hit ends a
  lane's walk) and `32ed072b9f845048` `CS_LaserLightShadowRaytracing` (the
  nearest hit). The whole walk, inner loop included, is one opaque query a
  lane (`crates/victory-shader/src/rt_query_wave.rs`); without a TLAS the walk
  runs as before. With rounds 1-3e (the full list; `all` is the same):
  `VICTORY_RT_QUERY=5f13c9550dc4ab39,f607780aa8e502d0,f22a76fcb967ee59,3592426e3e9142d8,b58eb3ca6ee46427,36f04a4ed0ad1d9b,6d7fe7745ab9c6d8,3d121c93c7f9a057,a74a0746279f960d,aeb93e0888250bd3,9ac4b1d124bf5473,41d9434155880e8a,be59cd593738e557,0873f80dd84a3c5c,4e816e1ef600ddcf,0f9382de73901605,f76abe011ea678b3,ca91c1392fd098a4,d5f6125b52723fc9,07c93bfb77fecebb,559d9f0184e15fe3,32ed072b9f845048`.
  Tests: `victory-shader` `rt_query_wave` (`VICTORY_RT_PROGRAMS`: the walks'
  regions, both translations validated, the shader cache's key), and
  `victory-gpu` `rt::query_wave_tests` on WARP (`VICTORY_BVH_GDK`,
  `VICTORY_RT_PROGRAMS`; `VICTORY_RT_QUERY_RAYS`, 2048 rays a program): the
  walk run on the console's terms by the reference executor
  (`victory_shader::exec`; WARP cannot run a 32-lane wave walk) against the ray
  query on WARP, over the GDK's bottom levels under a top level of 24
  instances. The other family B programs: `tests/family_b_census.rs`
  (`VICTORY_RT_CENSUS`, `VICTORY_RT_USERS`).
- **Stage 2 round 4b (family B): built offline, not run in the game.** Three
  more programs, eight walks: `51ada146938b49a2` `CS_RaytraceShadows_Shared`
  (its three walks, one opaque query a lane, the walks' TMin by moving the
  origin) and, by steps (DXR hands each lane's candidates to the walk's own
  instance and leaf code a wave instance at a time, as its leaf tests only
  opaque triangles, which stage 1's BLASes do not keep apart),
  `b0f711280e298008` `CS_RTDistantLODLightShadow` (four walks) and
  `afeea48bbb9913ad` `CS_RTDistantShadowTraceLeakPlugTemporalUpsample4X32_Tiled`
  (its first walk). With every earlier program of both tables:
  `VICTORY_RT_QUERY=5f13c9550dc4ab39,f607780aa8e502d0,f22a76fcb967ee59,3592426e3e9142d8,b58eb3ca6ee46427,36f04a4ed0ad1d9b,6d7fe7745ab9c6d8,3d121c93c7f9a057,a74a0746279f960d,aeb93e0888250bd3,9ac4b1d124bf5473,41d9434155880e8a,be59cd593738e557,0873f80dd84a3c5c,4e816e1ef600ddcf,0f9382de73901605,f76abe011ea678b3,ca91c1392fd098a4,d5f6125b52723fc9,07c93bfb77fecebb,559d9f0184e15fe3,32ed072b9f845048,51ada146938b49a2,b0f711280e298008,afeea48bbb9913ad`.
  `rt::query_wave_tests` takes `VICTORY_RT_WALKS=<hash,...>` (only those
  programs' walks), `VICTORY_RT_DEBUG=1` (odd rays) and, for a walk by steps,
  `VICTORY_RT_FOURTH=<n>` (the epilogue stores vN as its fourth word, default
  the triangle last handed, to see a register of the walk).
- **Stage 2 round 4c (family B): the role reader, offline.** The roles of a wave walk
  read from its code (`crates/victory-shader/src/rt_query_wave_read.rs`; it reads every
  hand walk of the table the same). 30 more programs whose walks it places (the
  `RTShadowTrace32*` family, `RTDistantShadowTrace*32_Tiled`, the `_Shared` VBuffer and
  ScreenProbes programs, four `TraceShadowRays_*`, 285 walks, all by steps) are in the
  table, but `VICTORY_RT_QUERY=all` leaves them out: name them (not run on WARP yet; round
  4g below proves 26 of them and puts those in `all`).
  Tests: `VICTORY_RT_READ=<hash,...>` (the reader's report on those programs: roles,
  refusals, a table entry), `VICTORY_RT_READ_TRANSLATE=<hash,...>` or `all` (the
  translate tests take those of the read programs), `VICTORY_RT_HELD=1` (the wave test
  also takes the programs held out of the table: LeakPlug32, to run on the card, the
  tests' default, design doc "LeakPlug32 on the card").
- **Stage 2 round 4g (family B): the read programs proven against the executor, offline.** Of the 30
  programs whose walks the role reader places, 26 (`RTShadowTrace32*`,
  `RTDistantShadowTrace*32_Tiled`, the `_Shared` VBuffer and ScreenProbes programs) are now in
  `VICTORY_RT_QUERY=all`: every walk of each agrees with the walk run by the reference executor
  (`victory-gpu` `rt::query_wave_read_tests`: the walk's prologue, the program's layout and the
  data its candidate code reads, all from the walk's roles and code; 280 walks, 268,679 rays, 0
  unexplained on the card, `VICTORY_TEST_CARD=1`, and alike on WARP). The four
  `TraceShadowRays_*` are not proven (2-4 % of the rays differ, on WARP and on the card: lanes
  leave the walk without a hit, the walk keeping its walking lanes as data, as LeakPlug32 did)
  and stay named only
  (`rt_query_wave::UNPROVEN`). Their five walks the reader refused (the top level picked from
  the resource heap) are placed: looked up by the walk's base in the dispatch's TLAS table
  (`WAVE_READY`). The reader reads a mask test by the value compared (one ScreenProbes walk was
  read as 0xc0 where it takes every instance). A program whose walks replaced together do not
  structure (the three 36-walk `RTShadowTrace32*_Tiled` and `TraceShadowRays_FullAdaptive`)
  keeps each replacement that still does (some 20 of 36 walks on the RT cores, the rest
  emulated) instead of failing to translate. `TRANSLATOR_VERSION` 15. Test: `VICTORY_BVH_GDK`,
  `VICTORY_RT_PROGRAMS` as `rt::query_wave_tests`, on the card, the tests' default (a
  release build: some 1 s a walk; on WARP in a debug build some 10 s); `VICTORY_RT_WALKS=<hash,...>`
  (default every read program; keep a batch under 10 minutes),
  `VICTORY_RT_WALK_INDEX=<k,...>` (walks by their place in the reader's order),
  `VICTORY_RT_QUERY_RAYS` (1024), `VICTORY_RT_DEBUG=1` (what the prologue gives each register,
  odd rays), `VICTORY_RT_STORE=<a,b,c,d>` (store those registers, vN or sN, after the walk
  instead; no verdict), `VICTORY_RT_SHOW=<ray,...>` (whose stored words to print),
  `VICTORY_RT_FOURTH=<vN|sN>` (the fourth stored word), `VICTORY_RT_STREAMS=0` (the streams a
  record names all zeros), `VICTORY_RT_LANE_LDS=0` (WARP's lanes share LDS as WARP runs them;
  default each lane's own, as the card's 32 lanes keep their stacks apart),
  `VICTORY_RT_PATCH=<offset>:<word>,...` (hex: title words replaced in the test's copy, say an
  `s_nop` by a `v_mov_b32` into a VGPR the walk never touches, to store a register mid-walk).
- **Stage 2 round 4h (family B): `CS_TraceShadowRays_Half/Quarter/Eighth/FullAdaptive` proven,
  offline.** Their 2-4 % of walk-only rays came from the lowering: the walks keep their walking
  lanes as a number and take the lanes that hit out of it with `s_not_b32` of a compare's lanes
  then `s_and_b32` (`s1 = s88 & ~(hit & exec)`); the lane-mask word had no value there, the
  join after the instance path brought 0, and every lane that had been through an instance left
  its walk. `packed_mask_word` now takes a mask whose set lanes all run the block that writes it
  as its ballot there (the console's word) and follows `s_not_b32` and the `andn2/orn2/nand/nor/xnor`
  forms (`emit/lower.rs`; test `emit::wave64_tests::a_number_less_a_compares_lanes_is_read_as_the_number_it_is`).
  On the card all 30 read programs (290 walks, 278,314 rays) agree with the executor, 0
  unexplained, and round 4's walks with LeakPlug32 too; `rt_query_wave::UNPROVEN` is empty, so
  `VICTORY_RT_QUERY=all` takes all 30. Of the 2,732 compute translations of run bvh2 one other
  changes: `CS_RaytracingResolve_b1139868_Wrapped` (`52ab310c43b9f99c`), which had such a word
  silently 0; watch the ray-tracing resolve in the next run. `TRANSLATOR_VERSION` 16. Design doc
  "Stage 2 round 4h".
- **Family B's walks fitted fast.** Translating each of the three 36-walk
  `CS_RTShadowTrace32*_Tiled` programs with `VICTORY_RT_QUERY` on took about 2 minutes, on the
  title's thread for a precompiled pipeline not in the shader cache: loading stalled with ray
  tracing on. Each table entry now records the walks the search keeps as they were
  (`WaveRoles::unfit`), so the translation replaces the others and structures once
  (`rt_query_wave::fitted`; it falls back to the search where the list does not structure). A
  walk by steps no longer computes the whole-program liveness it never reads
  (`rt_query_wave::bounds`): that was most of the time, in the reader and in every
  replacement. With ray tracing on, the four programs that keep walks now translate in 2-5 s,
  against 13-135 s on main; the 36 table programs take 8.5 s, against 2 min 58 s. The
  translations are main's, byte for byte (digests of the 36 table programs), so no version
  change. Test `rt_query_wave::the_recorded_unfit_walks_are_the_searchs`
  (`VICTORY_RT_PROGRAMS`, `VICTORY_RT_FIT=<name,...>`, `VICTORY_RT_FIT_TIME=1`). Design doc
  "Fitting the walks fast".
- **Title memory by address**: a page a bigger title buffer begins in (not at its start)
  now reads that buffer's copy (it was the CPU's page: the builder's stores at the
  buffer's start, the distant shadows' top level header, read zeros by address).
  Logged once: `a page a title buffer begins in is read from that buffer`.


## Build and run

You need Windows 10/11 x64, a CPU with AVX2, a Direct3D 12 card with shader
model 6.6 and mesh shaders, the pinned Rust toolchain, the MSVC build tools
with a Windows SDK, and your own dump of the title.

```powershell
cargo build --release --locked -p victory
```

```powershell
$env:VICTORY_GAME_DIR = '<your dump folder>'
.\Play-VIctory.cmd
```

The launcher starts the Series X profile (`VICTORY_CONSOLE=series-s` gives the
other) with this tree's defaults. For frame generation, point
`VICTORY_STREAMLINE_DIR` at the Streamline SDK's `bin\x64` folder (the SDK is
not in the repository; its licence forbids it).

Before the first run, and after a change of the translator or the driver,
fill the caches once with `Precompile-Caches.bat` (`victory shaders`, then
`victory warm`). Each run also notes which pipelines it drew with, so the
next one starts them as soon as the title creates them, before its world's
first frame (`early-pipelines.txt`, and for the title's precompiled pipelines,
which name no targets, the targets they were drawn into: `early-variants.txt`,
both in the cache's `pipelines` folder). The first launch after an update
writes the second list; until then those pipelines load at their first draw
and the world's first seconds miss what they draw.

`victory warm` reads the book of pipelines (`known-pipelines.bin`) and the
title's shader containers (`known-shaders.bin`) in the cache's `pipelines`
folder: a cache made by copying the lists from another needs both files (a
pipeline whose container is missing is not tried, and the line at the end
says how many). What warm makes goes into the cache's host pipeline library
(`host-pipelines.bin`, merged at the end from the parts its processes leave in
`pipelines\warm-parts`): a run loads those instead of making them. Warm with
the same settings as the game (`VICTORY_CORE`, `VICTORY_BVH_BUILDER`: what a
setting leaves out is not made). The line at the end says what could not be
made and why (each in `warm-refused.txt`). `victory warm --check --used` makes
nothing and says how many of the pipelines earlier runs drew with a run would
load from the library. Under `VICTORY_CORE=2` the driver takes minutes over the
largest compute programs; `--longest 900 --retry-bad` gives them 15 minutes
and tries again those `warm-bad.txt` names.

For diagnostics (recording, checker, probes):

```powershell
cargo build --release --locked -p victory --features diagnostics --target-dir target-diag
```

Tests, always filtered and with `--test-threads 4` or fewer (a full parallel `victory-shader` run
on the card bluescreened the test machine once, 0x10E, 2026-11-27), under `probes\build.lock`:

```powershell
cargo test -p victory-gpu --lib --features diagnostics,victory-shader/host -- <filter> --test-threads 4
cargo test -p victory-hle -p victory-shader --lib --features victory-hle/diagnostics,victory-shader/host -- <filter> --test-threads 4
```

(alone, `victory-gpu`'s tests need the shader crate's `host` feature that the app turns on;
`cargo xtask policy` besides). **The tests run on the card** (the owner's decision, 2026-12-01):
every test that makes a D3D12 device, or uses `victory-gpu`'s host device, makes it on the
default adapter, the RTX 5090, with no variable set. WARP (the software adapter) only with
`VICTORY_WARP=1`, one variable for both crates (`VICTORY_D3D12_WARP=1` names it for
`victory-gpu`'s tests too); `VICTORY_TEST_CARD=1` keeps the card even then. WARP differs from the
card (waves of 4 lanes, no `WaveSize(32)`, no depth bounds filtering, descriptors that are
pointers): the tests whose result depends on that say `skipped on WARP: <why>` there, and a test
that fails on WARP and passes on the card is WARP's problem. The rule is one function a crate:
`victory_shader::emit::host::tests_on_warp` (with `Host::for_tests`, `tests_device` and
`not_on_warp`) and `victory-gpu`'s `testdev` (`on_warp`, `device`, `not_on_warp`); a new test
takes its device from them, never from `EnumWarpAdapter` or a variable that makes it return
early. Each adapter's device, and the shader tests' queue, is kept for the test process: making
them again took the card's driver some 30 ms a queue, which made `emit::valu_tests` take 278 s on
the card. Every filtered group's time on the card and on WARP, and the tests that fail on both
already: [docs/topics/workflow.md](../topics/workflow.md) "Tests on the card".

## Switches

Every `VICTORY_*` environment variable the code reads, by area, alphabetical in each table.
The prose above says more about many of them; a row links to it or to a design doc where
there is more.

- **Default**: what the code does with the variable unset. For an on/off switch, *on*
  means on unless set to `0`, *off* means off unless set to `1` (or, where the row says so,
  any value but `0`). A switch that is off in both the code and the launcher says why: a
  loss or no gain measured (with the run), not measured, the older behaviour kept for
  comparison, a shortcut or experiment, or harmful.
- **Launcher**: what `Play-VIctory.cmd` sets when the variable is not set already, so what a
  game started through it gets. `GTA6_PC_CGBJ.bat` (local, not in the repository) sets the
  folders and calls `Play-VIctory.cmd`; its own values are marked. `—`: not set.
- **Needs, conflicts**: the other switches it needs to do anything, those it turns on or off,
  and those it overrides or that override it. `—`: nothing else.
- **In a run**: *fixed* is read once (at start or at first use) and stays for the run. *A/B*:
  in a diagnostics build `VICTORY_AB=<seconds>,<switch>,...` turns it on and off inside one
  run, the way every measurement here is made. A few have turns of their own.
- **Builds**: *all* works in release and diagnostics builds; *diagnostics* only in a build
  with `--features diagnostics` (elsewhere it is read by nothing, or as the row says); *tests*
  only in the tests named.
- **Keys the shader cache**: the translation depends on it, so changing it translates the
  shaders again (a warm-up run, or `Precompile-Caches.bat`).

`cargo xtask switches` checks that this section lists every name the code and
`Play-VIctory.cmd` read, and nothing they do not, and that every row fills all seven cells
with a description of what the switch does; `cargo test -p xtask` runs the same check
(`readme_lists_every_switch`).

### Running: folders, profile, log, build

| Switch | Default | Launcher | What it does | Needs, conflicts | In a run | Builds |
| --- | --- | --- | --- | --- | --- | --- |
| `VICTORY_CACHE_DIR` | `%LOCALAPPDATA%\victory\cache` | `%LOCALAPPDATA%\VIctory\cache-pareto`; `E:\CGBJ\Cache` (GTA6_PC_CGBJ.bat) | Where translated shaders and pipelines are kept (also `cache_dir` in the config file) | Overrides `cache_dir` in the config file | fixed | all |
| `VICTORY_CLOCK` | unset: the save's time | — (`probes\Run-Core2.ps1`, `Run-Locked.ps1`, `Bench-AB.ps1`, `Probe-Save.ps1`: `-Clock 17:30`) | `HH:MM`: a loaded save's world clock is applied at that time (the save clock record's apply hooked, build 1.0.2.1), so every run starts at the same time of day whatever the last run's autosave left; for 30 s after a load the clock's setter and move may not move it 10 game minutes or more (the save's time came back within 5 s without it: clk2), then the title's own time changes stand; their calls are logged for 60 s; logs `clock: VICTORY_CLOCK=...` at start and `clock: the save's world clock HH:MM:SS applied as ...` at each load; a bad value is refused with a warning. See [docs/topics/workflow.md](../topics/workflow.md) "A fixed game clock" | — | fixed | all |
| `VICTORY_CONFIG` | `victory.toml` in the current folder | — | The config file to read (see `victory.example.toml`) instead of `victory.toml`; an empty value counts as unset | — | fixed | all |
| `VICTORY_CONSOLE` | `series-x` (victory.exe's `--console`) | `series-x` | Launcher only: the console profile `Play-VIctory.cmd` passes to `victory run --console`; `series-s` runs the Series S profile | — | fixed | the launcher |
| `VICTORY_DATA_DIR` | `%LOCALAPPDATA%\victory\data` | `E:\CGBJ\Data` (GTA6_PC_CGBJ.bat) | Where the title's saves and its other persistent data are kept (also `data_dir` in the config file) | Overrides `data_dir` in the config file | fixed | all |
| `VICTORY_EFFICIENCY_MODE` | off: the older behaviour (slow cores when not in front) | — | `1`: Windows may run the process in its efficiency mode (lower clocks, slow cores) when its window is not in front; by default it may not | — | fixed | all |
| `VICTORY_GAME_DIR` | unset | `..\GTA6.Xbox.v1.0.2.1` beside the launcher; `E:\GTA 6` (GTA6_PC_CGBJ.bat) | The title's dump folder (with `game_scarlett_master.exe`); also `--game` and `game_dir` in the config file | Overrides `game_dir` in the config file; `--game` overrides it | fixed | all |
| `VICTORY_HEAP` | mimalloc | — | `system`: our own blocks come from the system's process heap instead of mimalloc (the default, whose threads keep free blocks of their own) | — | fixed | diagnostics |
| `VICTORY_LOG` | `info` (as `RUST_LOG`) | `warn` (unless `RUST_LOG` is set) | The log filter, as `RUST_LOG` takes it (`warn`, or `warn,victory_hle::modules::kbm=info`); `RUST_LOG` is read when this is unset | — | fixed | all |
| `VICTORY_LOG_DIR` | unset: the log goes to the console only | `<VICTORY_DATA_DIR>\logs` (else `%LOCALAPPDATA%\VIctory\logs`); `probes\Probe-Save.ps1` sets `0` (its runs keep their own log) | The log also goes to `victory-<unix time>-<process>.log` in this folder (no colours): the unix time and process `crashes.log` names for a crash, so a player's own session keeps what the console showed. The newest 10 are kept, each at most 256 MiB; `0`: none. See [docs/topics/workflow.md](../topics/workflow.md) "Debugging a removed device or a hang" | — | fixed | all |
| `VICTORY_PROCESS_PRIORITY` | above normal | — | `normal` (or `0`): the process keeps the priority it was started with (by default above normal, so other programs do not starve the title's streaming thread) | — | fixed | all |
| `VICTORY_RELAUNCHED_FROM` | unset | — | Internal: set for a relaunched `victory` (a handle of the process it replaces) | Set by `victory` for the process it starts; not set by hand | fixed | all |
| `VICTORY_SETTINGS` | `settings.toml` in `VICTORY_DATA_DIR` | — | The settings menu's file: read at start (its switches override the launcher's) and written at each change; `0`: neither read nor written (comparing runs), `<file>`: that file. See [Settings menu](#settings-menu-f1) | Only the menu's switches are taken from the file | fixed | all |
| `VICTORY_RUNNER` | unset | — | Launcher only: another `victory.exe` for `Play-VIctory.cmd` to run (Build-PGO.ps1's collecting build) | — | fixed | the launcher |
| `VICTORY_SKIP_CPU_CHECK` | off | — | `1`: skips the start-up check that the processor has AVX2 (for CPU emulators such as Intel SDE) | — | fixed | all |
| `VICTORY_ZROX_BUILD` | on | — | Build time: `0` builds `victory.exe` without the Z-ROX trainer (the menu is then never linked) | — | build time | `cargo build` |
| `VICTORY_ZROX_DLL` | unset | — | Build time (`cargo build`): `<path>` a Z-ROX trainer built elsewhere instead | — | build time | `cargo build` |

### Presentation and window

| Switch | Default | Launcher | What it does | Needs, conflicts | In a run | Builds |
| --- | --- | --- | --- | --- | --- | --- |
| `VICTORY_DISPLAY_MODE` | the console's own | — | The display size the console reports: `WxH`, or `screen` for the host's primary screen | — | fixed | all |
| `VICTORY_FPS_CAP` | none | — | Frames a second: with `VICTORY_UNLOCKED`, frame waits of each kind at most this often | `VICTORY_UNLOCKED` | fixed | all |
| `VICTORY_PACE` | on (run pace2) | — | `1`: even pacing: pictures (core 2) or the title's flip wait held to the frames' own cost, the frame token after its picture (docs/topics/display.md "Even pacing"); `turns`: off/on by 6 s turns | `VICTORY_UNLOCKED`; the longer of it and `VICTORY_FPS_CAP` | fixed (`turns`: by turns) | all |
| `VICTORY_PACE_AT` | `show` (core 2) | — | `flip`: the pacer holds the title's flip wait, not the picture | `VICTORY_PACE` | fixed | all |
| `VICTORY_FRAME_TOKENS` | frames (ticks with `VICTORY_UNLOCKED`) | — | `ticks`: the title's frame tokens count its intervals of real time, skipping on slow frames as a console's do, instead of counting frames | `ticks` is implied by `VICTORY_UNLOCKED` | fixed | all |
| `VICTORY_LATE_WAITS` | off: the older behaviour, slower (17 ms of every 730 ms frame, run 58) | — | `1`: a blocking wait for an event that already happened sleeps on to the next tick, as before (by default it ends at once) | — | fixed | all |
| `VICTORY_PANEL` | off in code; on through the launcher | `1` | The stats panel (F3): GPU and CPU, frames shown and rendered, sizes, RAM and VRAM, pipelines being built, draws dropped | The settings menu's STATS PANEL | F3 and the settings menu show and hide it | all |
| `VICTORY_PRESENT_FIT` | on | — | The picture is drawn to fit the window, its proportions kept; `0`: the swap chain at the picture's size, stretched | — | fixed | all |
| `VICTORY_RENDER` | the title's own (two thirds of the output); unset with `VICTORY_DLSS` naming a mode (`quality` ...): that mode | `1080p` | The internal render size: a DLSS mode's ratio per side (`dlaa` 1, `quality` 0.667, `balanced` 0.58, `performance` 0.5, `ultra` 0.333), `<n>p` (n rows at the output's shape), `WxH` (its rows), or a scale (`0.75`); rows to a multiple of 8, the columns at the output's shape (the title keeps one scale and truncates: 2580x1080 for `1080p` at 3440x1440); the title's upscaler's scale range pinned at start (byte-checked). See [docs/topics/display.md](../topics/display.md) "Output and render sizes" | `VICTORY_WIDE` sets the output it is a share of; the settings menu's RENDER | fixed | all |
| `VICTORY_SKIP_MOVIES` | off: a choice | — | `1`: the title's Bink movies (the intro and others) are skipped as if they had ended | — | fixed | all |
| `VICTORY_STREAM_ROWS` | `1440`: the console's render rows (C2TEX round 31) | — | The title's texture streamer picks a texture's level from the screen's pixel density. Each viewer's +0xc2c and +0xc30 grow with its viewport's rows squared, so with fewer rows than the console's 2560x1440 the title asks for coarser textures (at 1080 rows the thresholds are 0.56 of the console's). Viewers with the render size's rows get those two terms recomputed by the title's own FUN_140770d80 at these rows (image+0x770b10 hooked, byte-checked); the render, the viewport and +0xc28 stay. `off` (or `0`, `render`): the render size's own terms; `<n>` (240-4320): n rows; never fewer than the render's. Line "stream rows" once per viewport size. See [core2-readback](../topics/core2-readback.md) "The title's streamer" | `VICTORY_RENDER` (its rows) | fixed | all |
| `VICTORY_UNLOCKED` | on | — | Every frame limiter lifted (menus 134-138 fps); `0` keeps the title's 30 fps. Implies `VICTORY_GAME_TIME`. See [Controls](#controls) | Implies `VICTORY_GAME_TIME` and `VICTORY_FRAME_TOKENS=ticks` | A/B | all |
| `VICTORY_WIDE` | off (16:9) in code; `native` through the launcher (run disp2, 2026-12-01) | `native` | The title's output size: `screen` its shape at the 4K's area (wider screens only), `native` exactly the screen's size (any shape; the display arena's leftover check taken out; more pixels than the arena holds: the shape at its most), or a mode `WxH`; `off` or `0`: 16:9. See [True widescreen](#what-is-different-from-the-base) | The settings menu's OUTPUT (`settings.toml` overrides the launcher) | fixed | all |
| `VICTORY_WINDOW` | `windowed` | `borderless` | How the title's window is shown: `borderless` covers the screen without a frame, `windowed` a framed window (Alt+Enter switches) | — | fixed | all |
| `VICTORY_WINDOW_MAX` | the screen | — | `WIDTHxHEIGHT`: a limit smaller than the screen for the window and swap chain | — | fixed | all |

### Input and controls

| Switch | Default | Launcher | What it does | Needs, conflicts | In a run | Builds |
| --- | --- | --- | --- | --- | --- | --- |
| `VICTORY_CAMERA_LOOK` | on | — | The mouse turns the active camera 1:1 in its own look input (F9 switches it); `0`: the mouse is the right stick. See [Mouse look](#controls) | `VICTORY_KBM`; the title's build 1.0.2.1 (the look helper's hooks) | F9 turns mouse look in game | all |
| `VICTORY_GAME_DT_MAX` | `0.25` | — | Seconds, 0.01 to 2: the longest game step with `VICTORY_GAME_TIME`, so a load hitch moves the world at most this much | `VICTORY_GAME_TIME` (or `VICTORY_UNLOCKED`, which implies it) | fixed | all |
| `VICTORY_GAME_TIME` | on | — | The title's game step follows real time (its 1/15 s ceiling becomes `VICTORY_GAME_DT_MAX`); `0` keeps the title's ceiling | `VICTORY_UNLOCKED` implies it (it cannot be off while unlocked) | A/B | all |
| `VICTORY_KBM` | on | — | Keyboard and mouse are a pad the title reads (the PC layout of `keymap.example.txt`); `0`: the old I/J/K/L stand-in | — | fixed | all |
| `VICTORY_KEYMAP` | built-in map | `keymap.txt` beside the launcher, if there is one | A keymap file whose bindings replace the built-in ones (see `keymap.example.txt`) | `VICTORY_KBM` | fixed | all |
| `VICTORY_KEY_GLYPHS` | off in code; `solid` through the launcher | `solid` | `solid` (or `1`, `on`): the title's button prompts show the bound keys while keyboard and mouse are used; `0`: the title's icons only | — | fixed | all |
| `VICTORY_ONE_PAD` | on | — | The title sees one pad, fed by the keyboard and every host pad; `0`: each host pad its own device | — | fixed | all |
| `VICTORY_PAD_GLYPHS` | `auto` | `auto` | The pad's prompt icons: `auto` PlayStation's when a Sony pad was seen by the time the icon movie is read (~9 s), else Xbox's; `ds4` (or `dualshock`, `ps4`, `ps`) PlayStation's; `xbox` the title's own. See `docs/topics/controls.md` "PlayStation pads" | `VICTORY_KEY_GLYPHS` (the icons are drawn with the keys) | fixed | all |
| `VICTORY_SONY_PAD` | on | — | DualShock 4 and DualSense read over HID (USB and Bluetooth, rumble); the n-th fills slot n where XInput has no pad, so one a tool shows as an Xbox pad is not read twice; `0`: not read | — | fixed | all |
| `VICTORY_RUMBLE` | 100 | — | the pads' rumble as a percentage of the title's (0-100, every kind of pad); read again when the settings menu applies a change | — | fixed | all |
| `VICTORY_VEHICLE_AUTO_CENTER` | `mouse` | — | The vehicle camera's re-centring (camFollowAutoCenter, image+0xb69900): `mouse` held at its current angles while in a vehicle with keyboard and mouse in use; `off` (or `never`, `0`) always held; `on` (or `title`, `1`) the title's | the title's build 1.0.2.1 | the settings menu (live) | all |
| `VICTORY_MAP_CURSOR` | on | — | The map's cursor (SetCursorNorm, image+0x23246d0) follows the mouse once it moved on an open map; `0`: the older map mode. See `docs/topics/controls.md` "Map cursor" | `VICTORY_KBM`; the title's build 1.0.2.1 | fixed | all |
| `VICTORY_MAP_CURSOR_SPEED` | `1` | — | The map cursor's speed: counts / 1920 (across) and / 1080 (down) of the map's view times this, 0.1 to 8 | `VICTORY_MAP_CURSOR` | the settings menu (live) | all |
| `VICTORY_MOUSE_SENS` | the keymap's `mouse sensitivity` | — | Mouse speed over the keymap's (up to 20) | `VICTORY_KBM` | the settings menu (live) | all |
| `VICTORY_MOUSE_INVERT` | the keymap's `mouse invert` | — | `1`: mouse up looks down | `VICTORY_KBM` | the settings menu (live) | all |
| `VICTORY_MOUSE_AIM` | the keymap's `mouse aim` | — | The turn while aiming, a share of the turn otherwise (up to 4) | `VICTORY_KBM` | the settings menu (live) | all |
| `VICTORY_KEY_HINTS` | on | — | The box of the map's keys after each map switch; `0`: off | `VICTORY_KBM` | the settings menu (live) | all |
| `VICTORY_START_MENU` | on | — | The settings menu opens once on the title's start screen, START GAME on top (Enter, Space or A start the game from any entry); `0`: it stays shut | — | fixed | all |
| `VICTORY_AUTOSTART` | off; on with `VICTORY_BENCH` set at launch | — | `1`: the game starts itself without any key of the system's and without taking the focus: START GAME picked 2 s after the start screen's menu opened, then A on the stand-in pad and pad 0 (0.3 s every 4 s) until play (`bench: in play` while benchmarking, else over 200 draws a frame), 150 s at most; the window takes no focus until then; the start screen's START BENCHMARK turns it on too (docs/topics/controls.md "Hotkeys, benchmark input block, auto-start, focus") | — | fixed | all |
| `VICTORY_AUTOSTART_SKIP_CUTSCENES` | `0` | — | `N`: with the auto-start, A held through the first N cutscenes (`-1` all) (a fresh press every 2 s; cutscenes by letterboxing, `VICTORY_CUTSCENE_LOG`) | `VICTORY_AUTOSTART` | fixed | all |
| `VICTORY_VEHICLE_DETECT` | on | — | The key map follows what the player is in, read from the title's memory every 250 ms; `0` or `off`: only F and End switch it | `VICTORY_KBM`; the title's build 1.0.2.1 | fixed | all |
| `VICTORY_ZROX` | on | — | The Z-ROX mod menu linked into the title; `0`: the title as it is. See [Mod menu (Z-ROX)](#mod-menu-z-rox). Core 3 (larp): off unless `1`, `VICTORY_BENCH` or `mod_menu = on` in settings.ini (F10, page Mods); `VICTORY_ZROX` wins (docs/topics/core3-additions.md "Mod menu (C3MENU)") | A build with the trainer (`VICTORY_ZROX_BUILD` not `0`); the title's build 1.0.2.1 | fixed | all |

### Frame generation

| Switch | Default | Launcher | What it does | Needs, conflicts | In a run | Builds |
| --- | --- | --- | --- | --- | --- | --- |
| `VICTORY_DLSS` | unset or `0`: Streamline's DLSS not loaded; `on` through the launcher (run disp2: 1,200+ upscales 2580x1080 to 3440x1440, none missed) | `on` under core 1; `0` under core 2 (DLSS SR is wired in core 1 only) | DLSS Super Resolution in place of the title's spatial upscale (`PS_TAA2_SpatialUpscaleWithDithering`, render size to output size, before the HUD): `on` (or `1`) upscales from whatever render size the title has; `dlaa`, `quality`, `balanced`, `performance` or `ultra` say which render size is wanted (`victory_gpu::dlss::render_size`); `off` loads it switched off, for the settings to turn on (`victory_gpu::dlss::set_mode`). DLSS always runs in the mode the render and output sizes are. See [DLSS Super Resolution](../topics/display.md) | `VICTORY_STREAMLINE_DIR` naming the SDK's `bin\x64` and an RTX card; shares frame generation's Streamline when both are on; the render size comes from `VICTORY_RENDER` (`docs/topics/display.md` "Output and render sizes") | the settings change the mode (next frame) | all |
| `VICTORY_DLSSG` | off in code; `1` through the launcher where the SDK is | `1` where the Streamline SDK is, under both cores (core 2 since C2FG, 2026-12-05); `0` turns it off (recordings, picture judgements) | DLSS frame generation through Streamline (`1`, `on` or `fg`): one generated frame between each two of the title's (`VICTORY_DLSSG_FRAMES`). Depth and motion vectors are the title's G-buffer, caught at its target bind under either core. The log's "frame generation every 5 s" line (runlog `fg_*`) gives the title's presents a second, those generating and the frames shown a second. See [DLSS frame generation](#what-is-different-from-the-base) and `docs/topics/display.md` "Frame generation" | `VICTORY_STREAMLINE_DIR` naming the SDK's `bin\x64`, an NVIDIA card with frame generation, Windows' hardware-accelerated GPU scheduling on | fixed | all |
| `VICTORY_DLSSG_FOV` | `50` | — | Degrees: the camera's vertical field of view handed to frame generation and DLSS with the G-buffer, which carries no camera numbers of its own | `VICTORY_DLSSG` or `VICTORY_DLSS` | fixed | all |
| `VICTORY_DLSSG_FRAMES` | `1` | — | Frames generated for each rendered frame, 1 to 3 (multi-frame generation) | `VICTORY_DLSSG`; 2 and 3 need a card that generates more than one frame | the settings menu changes it in a run | all |
| `VICTORY_DLSSG_HOLD` | `0` in code; `8` through the launcher (a third of the 100 ms hitches were one-frame offs) | `8` | Presents in a row (0 to 30) that keep frame generation on without a new G-buffer, tagged with the last one; `0` turns it off at the first such present, which caused a third of the 100 ms hitches | `VICTORY_DLSSG` | fixed | all |
| `VICTORY_DLSSG_SETTLE` | on under core 2 | — | Frame generation's first switch on waits for 2 s of presents under 100 ms apart with no pipeline being made, then stays open (run fgon switched on at the world's start and lost the device); `0` off, `all` under core 1 too. See `docs/topics/display.md` "Frame generation" | `VICTORY_DLSSG` | fixed | all |
| `VICTORY_DLSSG_RETAIN` | on | — | Streamline keeps frame generation's memory while generation is off, so turning it on again does not reallocate (a stutter); `0`: freed | `VICTORY_DLSSG` | fixed | all |
| `VICTORY_DLSS_PRESET` | `default` | — | DLSS's network in every mode: `default` (NVIDIA's choice per mode), `j`, `k`, `l` or `m` | `VICTORY_DLSS` | the settings change it (`victory_gpu::dlss::set_preset`, next frame) | all |
| `VICTORY_DLSS_TAA` | on (the title's TAA runs; the replacement is an experiment, not run yet) | — | `off`: while DLSS upscales, the title's TAA resolve (`CS_TAA2_Resolve`) is replaced by copies of its current colour, and DLSS gets the jittered picture with the jitter read back from the resolve's nine filter weights (the title makes them from its jitter with a tent or Gaussian kernel, image+0x5384270; the log's "TAA resolve weights" lines are what to check first); `off-flip`: the same with the jitter's other sign | `VICTORY_DLSS` on and up | fixed | all |
| `VICTORY_REFLEX` | `on` (low latency) | — | NVIDIA Reflex's mode while Streamline runs: `on` low latency, `boost` low latency with boost (the card's clocks kept up); frame generation needs Reflex on | `VICTORY_DLSSG`; the settings menu's REFLEX changes it in a run | the settings menu changes it in a run | all |
| `VICTORY_STREAMLINE_DIR` | unset | `E:\CGBJ-deps\streamline-v2.14.16\bin\x64` if there | The Streamline SDK's `bin\x64` folder (not in the repository) for frame generation and DLSS | — | fixed | all |

### The picture: textures, light, reflections

| Switch | Default | Launcher | What it does | Needs, conflicts | In a run | Builds |
| --- | --- | --- | --- | --- | --- | --- |
| `VICTORY_AMBIENT` | off: a stand-in, set by the launcher | `0.8` | The stand-in for indirect light where ray-traced light is missing: `<level>` estimated from the scene times that level, `constant:<level>` a fixed level; unset or `0`: off | Acts only while the structure builder does not run: with the launcher's `VICTORY_BVH_BUILDER=1` it does nothing | fixed | all |
| `VICTORY_AMBIENT_AIR` | `0` (the title's): a stand-in, set by the launcher | `1.5` | How much the air may scatter in the ambient stand-in, as a multiple of the light around it (`<multiple>`); unset or `0` keeps what the title has | `VICTORY_AMBIENT`; acts only while the structure builder does not run | fixed | all |
| `VICTORY_AMBIENT_SHADE` | built in | — | `<strength>,<radius>`: how dark and how wide the shade in creases is in the ambient stand-in for indirect light | `VICTORY_AMBIENT`; acts only while the structure builder does not run | fixed | all |
| `VICTORY_BAKE_CHECK` | on | — | Before a skin bake, every slot still due a look is looked at; `0`: only those due in the next 12 frames. See [Skin baked from the right bytes](#what-is-different-from-the-base) | — | fixed | all |
| `VICTORY_BAKE_EXACT` | on | — | A draw of the title's decoration bake sees the textures it picks by index as title memory has them then; `0`: as the pass left them | — | fixed | all |
| `VICTORY_BAKE_TEXTURES_MS` | `1500` | — | Ms the pass that uploads textures picked by index may take just before a decoration bake | `VICTORY_HEAP_TEXTURES` (the pass over textures picked by index) | fixed | all |
| `VICTORY_CARD_DETILE` | off: an experiment, not measured in game yet (W4, `docs/topics/core2-textures.md` "Detilers") | — | `1`: title-filled textures are detiled on the card: the refresh copies title memory's bytes into the staging buffer as they are, a list at the head of the submission detiles them into a buffer in the card's memory (compute, every addressable layout: linear, 256 B, 4 KiB and 64 KiB `S`/`D`, thick 3D, `SW_64KB_R_X`), and the lists copy from there into the host textures; layouts it does not address, linear ones, levels on demand stay on the CPU. A line every 5 s counts staging buffers by mode, element size and where they are detiled | Not with `VICTORY_UPLOAD_AHEAD` or `VICTORY_LEVELS_ON_DEMAND` (those textures stay on the CPU) | A/B (a turn off detiles on the CPU as before, then the card copies the rows into its buffer) | all |
| `VICTORY_COPY_OVER_TITLE` | zeros | — | What a first copy into a title texture does not write: zeros; `title` what title memory holds; `0` left alone | — | fixed | all |
| `VICTORY_DEPTH_TWINS` | on | — | Depth textures with unordered access get one-plane twins (R32 or R16, R8 for stencil); `0` none (such views stay null), `stencil` only formats with stencil, `nodepth` no depth-plane twins | — | fixed | all |
| `VICTORY_EARLY_TEXTURES_MS` | `12` | — | Ms a frame the pass that uploads textures picked by index takes before any shader asks; `0`: never | `VICTORY_HEAP_TEXTURES` | fixed | all |
| `VICTORY_HEAP_RECHECK` | on | — | Textures picked by index are looked at again after their upload, in case the title wrote them meanwhile; `0`: not | — | fixed | all |
| `VICTORY_HEAP_SPREAD` | on | — | Slots looked at again for no write are spread over the passes; `0`: all at every sixteenth pass | — | fixed | all |
| `VICTORY_HEAP_TEXTURES` | on | — | Textures the title fills itself whose views sit in the view heap are made and uploaded for shaders that pick them by index; `0`: off | — | fixed | all |
| `VICTORY_HELD_LEVELS` | on | — | A texture placed in memory is kept and uploaded from the first level its views show; `0`: whole | Off whenever `VICTORY_LEVELS_ON_DEMAND=1` | fixed | all |
| `VICTORY_KEEP_SHOWN` | `1` | — | A slot written with a view of another texture goes on showing the old until the new is uploaded: `0` never (zeros, then neutral), `1` one of the same kind, `2` any of the same dimension | — | A/B (2 against 0) | all |
| `VICTORY_LAZY_TEXTURES` | on | — | Host copies of textures are made on first use; `0`: when the title creates the texture | — | fixed | all |
| `VICTORY_LEVELS_MIN_KB` | `1024` | — | KiB from which a texture is made level by level with `VICTORY_LEVELS_ON_DEMAND` | `VICTORY_LEVELS_ON_DEMAND=1` | fixed | all |
| `VICTORY_LEVELS_ON_DEMAND` | off: harmful here (13.7 GB of levels the title does not hold, run waterheld) | `0` | `1`: textures made with levels on demand (tiled resources). Kept off: it takes no texture of this title and turns off held levels (13.7 GB of levels, run waterheld) | A card with tiled resources tier 2. Turns off `VICTORY_HELD_LEVELS` | fixed | all |
| `VICTORY_PICKED_MB` | `32` | — | MB of the textures shaders pick by index that are looked at in turn each frame for changes | — | fixed | all |
| `VICTORY_PLACED_FILLER` | off: the older behaviour (two host copies for two views of a texture) | — | `1`: the filler words of a placed texture's description count in its key, as before (two views then got two host copies) | — | fixed | all |
| `VICTORY_PLANE_NOW` | on | — | A depth plane whose twin shaders wrote is given it before the next draw that binds it; `0`: when the list closes | — | fixed | all |
| `VICTORY_READ_BACK` | on | — | Textures the title reads back (copied back into title memory) are copied; `0`: switched off | — | fixed | all |
| `VICTORY_RECHECK_SOON` | on | — | A texture found changed with nothing to tell of it is looked at again the next frame; `0`: after four | — | fixed | all |
| `VICTORY_REFLECTION_CLEAR` | black (zeros) in code; `mean` through the launcher | `mean` | Reflection targets before their first writer while there is no builder: unset or `1` black, `mean` (or `mean:<level>`) the surroundings' average light, `0` not cleared; `flip:<s>` and `flipmean:<s>` turn by turns. Under `VICTORY_CORE=2` (C2V5) every setting but `0` clears to black (`mean` is core 1's own stand-in). See [Eyes and glasses](#what-is-different-from-the-base) | Acts only while the structure builder does not run: with the launcher's `VICTORY_BVH_BUILDER=1` the rays write reflections and this does nothing | by turns with `flip:` or `flipmean:<seconds>` | all |
| `VICTORY_REUPLOAD_WHEN_FULL` | on | — | A texture with a host copy is still brought up to date while the card has no room for new ones; `0`: no | — | fixed | all |
| `VICTORY_RIPE_BLOCKS` | `12` | — | Blocks of textures made ahead so one has stood a while before its first piece is taken; `0`: none | — | fixed | all |
| `VICTORY_TABLED_TEXTURES` | on | — | Slots draws read through tables leave the queue of textures picked by index; `1` keeps them in it | — | fixed | all |
| `VICTORY_TEXTURE_AWAY_MS` | `3000` | — | Ms a texture's memory must stay unmapped before the host slot that shows it goes null and its copy may be let go | — | fixed | all |
| `VICTORY_TEXTURE_BACK` | `256x256f41,256x256f16,64x64f16,128x128f36` | — | Kinds of textures copied back into title memory (`<w>x<h>f<format>,...`; `1` the default list); `0`: none. See [The ocean map](#what-is-different-from-the-base) | — | fixed | all |
| `VICTORY_TEXTURE_BUDGET_MB` | the system's budget | — | MB of card memory host texture copies for shaders that pick by index may use | — | fixed | all |
| `VICTORY_TEXTURE_CATCHUP` | on | — | A backlog of textures due gets three times the bytes and time until it drains; `0`: the plain budget | `VICTORY_HEAP_TEXTURES` | fixed | all |
| `VICTORY_TEXTURE_COPY` | off: the older behaviour, slower (0.6 ms a MB against 0.3) | — | `1`: a texture all of whose memory is mapped is read through the kernel's copy, not in place | — | fixed | all |
| `VICTORY_TEXTURE_FILL` | on | — | A refresh that does not wait and finds a page missing fills its staging buffer from the pages there; `0`: left as made | — | fixed | all |
| `VICTORY_TEXTURE_GUARD` | on | — | A texture whose hash changed is checked against what the guards saw written, to tell writes behind their back; `0`: not | — | fixed | all |
| `VICTORY_TEXTURE_HASH_BACKOFF` | `32` | — | A guarded texture with no write seen is hashed for its turn every eighth frame, half as often after each four turns that found it unchanged, at most every this many frames (a power of two, 8 to 256); a write or a change found starts it at eight again; `0`: every eighth frame for all, as before | `VICTORY_TEXTURE_GUARD` | fixed | all |
| `VICTORY_TEXTURE_HOT` | on | — | A texture written behind the guard's back is hashed at every check for a while; `0`: every eighth frame | — | fixed | all |
| `VICTORY_TEXTURE_KEEP` | on | — | Host texture copies on the card are kept while there is room; `0`: let go after the idle time | — | fixed | all |
| `VICTORY_TEXTURE_NO_WAIT` | off in code; on through the launcher | `1` | A texture refresh that finds the runtime remapping title memory goes on without waiting | — | fixed | all |
| `VICTORY_TEXTURE_ONCE` | on | — | A staging buffer for one upload is filled without asking the write watch and guards; `0`: with | — | fixed | all |
| `VICTORY_TEXTURE_POOL` | on | — | Textures are placed in pooled blocks of card memory, pieces reused after a while; `0`: each texture its own allocation | — | fixed | all |
| `VICTORY_POOL_GIVE_LATER` | on | — | A pooled texture's release (run inside the D3D12 runtime and any layer wrapping it, PIX's under its own lock) never waits for the texture pool's lock: its piece is taken in when the pool is next held (run core2pix3 stood still with a release waiting for the pool inside PIX's layer); `0`: the release takes the lock, as before | `VICTORY_TEXTURE_POOL` | fixed | all |
| `VICTORY_TEXTURE_ROOM_PERCENT` | `90` | — | Share of the card's budget (50 to 97) up to which copies of textures picked by index are made | — | fixed | all |
| `VICTORY_TEXTURE_SAME` | on | — | An upload is skipped when the host copy already holds what title memory holds now; `0`: not asked | — | fixed | all |
| `VICTORY_TEXTURE_STAGE_MB` | built in | — | MB of textures picked by index staged and uploaded per frame (a backlog drains in fewer frames with more) | `VICTORY_HEAP_TEXTURES` | fixed | all |
| `VICTORY_TEXTURE_STAGE_MS` | `250` | — | Ms a pass over textures picked by index may take on the recording thread; the rest waits for the next frames | `VICTORY_HEAP_TEXTURES` | fixed | all |
| `VICTORY_TEXTURE_SWEEP` | on | — | Host copies of textures nothing names any more are let go, a part at a time; `whole` all each time; `0` nothing | — | fixed | all |
| `VICTORY_UPLOAD_AHEAD` | off in code; on through the launcher | `1` | Texture uploads read, detiled and copied ahead by threads of ours, not in the lists | — | A/B | all |
| `VICTORY_WIDE_TEXTURES` | on | — | A submission's textures are brought up to date on several threads; `0`: one after the other | `VICTORY_WIDE_REFRESH` | fixed | all |

### Pipelines and caches

| Switch | Default | Launcher | What it does | Needs, conflicts | In a run | Builds |
| --- | --- | --- | --- | --- | --- | --- |
| `VICTORY_D3D12_BACKGROUND` | on | — | `0`: the runtime's background shader recompiles (the "D3D Background Thread"s) are switched off | — | fixed | all |
| `VICTORY_EARLY_ALL` | off: starts every pipeline, asked for or not (for filling the driver's cache) | — | `1`: every title pipeline is started at creation, asked for before or not, so the driver's cache holds it for later runs | — | fixed | all |
| `VICTORY_LIBRARY_HANDLE` | on | — | The mapped pipeline library's file handle stays open while mapped; `0`: closed after mapping | — | fixed | all |
| `VICTORY_LIBRARY_LOCK` | off: the older behaviour | — | `1`: one lock is held by every call into the pipeline library, as before | — | fixed | all |
| `VICTORY_LIBRARY_MAP` | on | `0` (GTA6_PC_CGBJ.bat) | The pipeline library's file is memory-mapped; `0` read into memory (mapped, the NVIDIA driver drew with corrupted pipelines, 2026-11-26) | — | fixed | all |
| `VICTORY_LIBRARY_TRIM` | on | — | The mapped library's pages leave the process's memory once no pipeline loaded for 10 s; `0`: kept | — | fixed | all |
| `VICTORY_PIPELINE_BOOK` | off in code; on through GTA6_PC_CGBJ.bat (records for `victory warm`) | `1` (GTA6_PC_CGBJ.bat) | `1`: every pipeline the title creates is written down (`Cache\pipelines\known-*.bin`) for `victory warm` | — | fixed | all |
| `VICTORY_PIPELINE_LOWEST` | on | — | Pipeline workers run below the title's threads; `0`: level with the streaming thread | — | fixed | all |
| `VICTORY_PIPELINE_SLOW` | a quarter of the workers; under `VICTORY_CORE=2` only while other work waits (run core2j: two of ten workers on 1,228 such pipelines, eight idle) | — | `0`: no cap on workers making pipelines known to take long that no draw asked for | Under core 2 a free worker takes them whatever the cap | fixed | all |
| `VICTORY_PIPELINE_STEAL` | off in code; on through the launcher | `1` | A thread that waits for a pipeline no worker has started yet makes it itself, instead of waiting behind the low-priority workers. Core 1 only: under `VICTORY_CORE=2` title threads never make a pipeline, whatever it says (a first compile there can take minutes) | Not under `VICTORY_CORE=2` | fixed | all |
| `VICTORY_PIPELINE_WAIT_MS` | `500`; `0` under `VICTORY_CORE=2` (run core2f: ~660 ms frames with over 1,000 pipelines being made) | — | Ms a frame, over all threads, draws may wait for pipelines being built (then they are dropped); under core 2 a draw whose pipeline is not made is dropped at once unless this is set | Default follows `VICTORY_CORE` | fixed | all |
| `VICTORY_PIPELINE_WAIT_ONCE` | off under core 1: no measured gain on record; on under `VICTORY_CORE=2` | — | `1`: a pipeline is waited for in one frame only (under core 1 not passes over the screen; under core 2 those too); later frames drop its draws until it is made; `0`: off under core 2 too | Default follows `VICTORY_CORE` | fixed | all |
| `VICTORY_PIPELINE_WAIT_PLAY_MS` | as `VICTORY_PIPELINE_WAIT_MS` | — | The wait budget once the world plays, while fewer than `VICTORY_PIPELINE_WAIT_PLAY_QUEUE` are queued | — | fixed | all |
| `VICTORY_PIPELINE_WAIT_PLAY_QUEUE` | `256` | — | While fewer pipelines than this are queued, the play budget (`VICTORY_PIPELINE_WAIT_PLAY_MS`) holds; above it, the loading budget | `VICTORY_PIPELINE_WAIT_PLAY_MS` | fixed | all |
| `VICTORY_PIPELINE_WAIT_SHARED` | on | — | The frame's wait budget is one for all threads together; `0`: one per thread | — | fixed | all |
| `VICTORY_PIPELINE_WORKERS` | two thirds of the logical processors, 2 to 16 | — | Threads that make pipelines, 1 to 64; they run below the title's threads. Besides them two make passes over the screen alone, and under `VICTORY_CORE=2` two more only pipelines draws asked for | — | fixed | all |
| `VICTORY_PRECOMPILED` | both | — | The title's precompiled pipelines (device methods 0x1c8 graphics, 0x218 compute): `0` neither, `graphics` or `compute` only that one | — | fixed | all |
| `VICTORY_PRECOMPILED_MESH` | on | — | `0`: the title's precompiled mesh pipelines are refused (`E_NOTIMPL`), so the title makes its own; on, they are made from the registers 0x54 bytes on | — | fixed | all |
| `VICTORY_SCREEN_WAIT_MS` | `10000` | — | Ms passes over the screen may wait for their pipeline (under the title's 30 s watchdog; under `VICTORY_CORE=2` each such pipeline in one frame only); `0`: like the others | `VICTORY_PIPELINE_WAIT_ONCE` (under core 2) | fixed | all |
| `VICTORY_SKIP_PIPELINES` | unset | — | Shader hashes (as the pipeline diagnostics print them) whose pipelines are not made, to find one that hangs or draws wrong | — | fixed | diagnostics |
| `VICTORY_WARM_SECONDS` | unset | — | `victory warm`: stop taking new shaders after n seconds (it goes on from there next time) | — | fixed | all |

### Submission, lists and threads

| Switch | Default | Launcher | What it does | Needs, conflicts | In a run | Builds |
| --- | --- | --- | --- | --- | --- | --- |
| `VICTORY_ASYNC_SUBMIT` | off, but on with `VICTORY_THIN` | on (through `VICTORY_THIN=1`) | `1`: submissions are prepared by a thread of ours, not the title's (needs the relay and lists cut at their waits). Needed by `VICTORY_SUBMIT_STAGES` | The relay (`VICTORY_RELAY`, on) and lists cut at their waits (`VICTORY_CUT_WAITS`); else it stays off with a warning. Turned on by `VICTORY_THIN` | A/B | all |
| `VICTORY_BURY_LAG` | `64` (`16` on a PC low on RAM) | — | Submissions after its last use before an object let go is dropped and a host list reset | — | fixed | all |
| `VICTORY_CARD_AWAKE` | off: measured, no change | — | `1`: keeps the card's clocks up between submissions (a compute group counting on a queue of its own); `turns`: 20 s on, 20 s off | — | A/B; by turns with `turns` | all |
| `VICTORY_CARD_STEPS` | off in code; `2` through the launcher | `2` | Steps done on the card at their place: `1` constant buffers of descriptor tables, `2` the title's buffer copies too. Needs the relay's second stage | The relay's second stage (`VICTORY_RELAY=2`) | fixed | all |
| `VICTORY_CORE2_ALIASES` | on | — | Core 2 puts what the CPU writes through views of physical pages outside the arena into those pages' arena pages: the title streams its meshes and textures into its streaming pool's pages through a CPU-only window (CPU memory, no arena tile) and the card reads them where the pool is mapped in graphics memory (the pool, the GPU-only window); such a view of a page the card sees is guarded when mapped, its writes diffed in at the next visibility point and put before it is unmapped; `0`: as before C2V3, nothing reaches the card through that window and every streamed mesh reads zeros (test `core2::tests::stages::meshes_read_what_the_cpu_wrote_through_the_streaming_window`) ([core2-sync](../topics/core2-sync.md) "Views outside the arena: the streaming CPU window") | `VICTORY_CORE=2` | fixed | all |
| `VICTORY_CORE2_ALIAS_EVEN` | `whole` | `units`, `0` | `units` (C2PACE round 25, not proven safe): no evening at the mapping; each 4 KiB page's first diff puts the whole 4 KiB instead (`c2_alias_units_evened`, runlog `gr_units_evened`; test `core2::tests::streaming::a_pool_page_taken_again_holds_what_the_cpu_writes_evened_by_units`): off the title's mapping thread, but a card write to the 4 KiB before the CPU's first write there is lost. `whole`: Core 2 gives a physical page the title maps into a view outside the arena (its streaming CPU window) the CPU's bytes in its arena page, the whole 64 KiB, as the view is mapped, so that the page sync's diffs of what the CPU then writes there (against the bytes before each write) start from the card's bytes: the title maps there only pool pages it has just taken from its free list for a new resource, whose old bytes on the card (an old resource, or the card's own writes, which never reach the CPU's side) are dead. `0`: as before C2V4, a new resource's dwords equal to the CPU's old bytes there (zeros, mostly) are taken for no write and the card keeps the old ones: stretched meshes, noise textures (test `core2::tests::streaming::a_pool_page_taken_again_holds_what_the_cpu_writes`) ([core2-sync](../topics/core2-sync.md) "Views outside the arena: the streaming CPU window") | `VICTORY_CORE=2`, `VICTORY_CORE2_ALIASES` on | fixed | all |
| `VICTORY_CORE2_BACK_COPY` | on | — | At the title's present, core 2's list that retiles the textures the title's CPU reads back (the ocean maps, `VICTORY_TEXTURE_BACK`) into the arena also copies the retiled bytes into a READBACK heap of ours (CPU-cached), one buffer pair for the present instead of a buffer made per texture, and the finisher lands them from there by a memcpy, in the same order as before (after the flights' lands, before the title fences behind them). `0`: as before C2G, a buffer made per texture at each present and its bytes landed from the card's memory through BAR or the lander (run core2k: 46 textures, 11.7 MB a frame, 55 ms of the finisher's frame, 9.1 ms a present on the submit thread) ([core2](../topics/core2.md) "Measuring core 2") | `VICTORY_CORE=2` | fixed | all |
| `VICTORY_CORE2_CACHED_EXACT` | off: not run yet; the check (`VICTORY_CORE2_EXACT_CHECK=1`) must show it complete first (C2X, 2026-12-02) | — | `1`: core 2's page sync takes the parts of the 32-bit heap that are CPU-cached and GPU-visible but not coherent (cached garlic: parts 1 and 5, protection 0x1004 and 0x2004) out of its guards and diffs, as the console's rule says every CPU write there the GPU reads is written back first: their bytes come from the title's write-backs alone (the clwb helper's ranges, and the descriptor write-back FUN_144ecc830, then patched at load, bytes checked) and from our own record writes and copies there, all told exactly ([core2-sync](../topics/core2-sync.md) "Exact sources: covers, self-drain, seal, check") | `VICTORY_CORE=2`; the clwb helper and the descriptor write-back both replaced (another build: nothing covered); Bink's planes (FUN_14532f140's inlined write-backs) are not told | fixed | all |
| `VICTORY_CORE2_CALLPARTS_EVERY` | `16`: one call in 16 split (C2REC: splitting every call cost ~1.3 µs an indirect execution in the recording benchmark, caches cold; one in 16 cost as none) | — | C2REC: the line "core 2 list-call parts per frame" splits one call in this many of each title thread (draws, dispatches, mesh dispatches, indirect executions, barrier calls) into its parts; `0` none. Above 1 the line gives the split calls' parts scaled to every call's time (the list-call line's) and says how many were split. `docs/topics/core2.md` "Measuring core 2". | `VICTORY_CORE=2` | fixed | all |
| `VICTORY_CORE2_SHARED_ROOTS` | on | `0`, `turns` | C2REC: host pipelines share root signatures (on by default since runs core2ch5 and core2sr2, two clean `1` runs after core2rec7's in-run -5.4 ms a frame; `0` gives each pipeline its own root): every pipeline of a kind and stages (compute; vertex or mesh, with or without pixel) gets the one root of per stage user-data constants of a fixed count (60 dwords for one stage, 28 each for two) and a table of 16 heap samplers in core 2's sampler heap, its static samplers as heap samplers of the same state, which the recorder binds (a stage with more constants or samplers, root views or an integer border colour keeps its own root, counted). `turns`: each pipeline is made both ways, and 15 s turns (the first not sharing) bind one or the other: the frame split and recording lines carry `sr=` / `sr_judged=`, `probes\runlog.py summary` gives medians by turn. Run core2rec3: 2,095 root signature sets a frame; core2rec4 (constants padded to powers of two, tables as long as the samplers): 1,415, 64 distinct roots. Core 2 only (`VICTORY_CORE=2`). The pipeline library's names change with the root's bytes: warm with the same value, in a cache of its own. Counters: the recording line's root signatures, sampler tables set and pipelines with a shared root; the views line's sampler blocks; each heap sampler state is logged once ("core 2 heap sampler"). `docs/topics/core2-recording.md` "Shared root signatures". | `VICTORY_CORE=2` | fixed | all |
| `VICTORY_CORE2_CLAMP` | off: a safety switch, not a fix | — | `1`: core 2's indirect patch pass clamps runaway counts (mesh groups to 2^20, dispatch groups to 2^20 along X and 65,535 along Y and Z) | `VICTORY_CORE=2` | fixed | all |
| `VICTORY_CORE2_COLD` | on | — | Core 2's page sync stops asking the write watch (~1-3 ms per GiB asked, whatever is written) about a watched chunk of graphics memory (`VICTORY_CORE2_WATCH_CHUNK`) that had no written page for 10 s: the chunk is guarded instead (a CPU write faults and goes at the next pass), and asked again after more faults in a pass than asking it would cost (32 for a 32 MiB chunk; 256 for whole ranges), a kernel write the file and storage reads tell, or a commit there; each cold chunk is asked once anyway every 64 passes (a few at every pass), and a write found there without a fault is counted (`c2_missed_pages`) and put. `0`: everything watched asked at every pass (run core2g: 4.6 GB, ~6.6 ms a point with the guards) ([core2-sync](../topics/core2-sync.md) "Page sync") | `VICTORY_CORE=2` | fixed | all |
| `VICTORY_CORE2_CHANGE_TIMES` | off | — | `1`: after each pass begun by the present, 24 of its hot guard pages and 24 of the pages it put something into are hashed (read through the kernel) and polled about every millisecond until the next present; the timing line's "change times" bins them by how long before that present they changed (<2, 2-5, 5-10, 10-20, >=20 ms), not changed or unreadable, with a self-check; `runlog.py` keys `ct_hot_*`, `ct_put_*`, `ct_bad`. A diagnostic: a thread at normal priority, ~5 % of a core ([core2-chain](../topics/core2-chain.md) "Change times") | `VICTORY_CORE=2` | fixed | all |
| `VICTORY_CORE2_COMPUTE_QUEUE` | off: on, it drew a flat card over Jason's head in run core2c3 (4 of 11 shots; right in 12 of 12 with it off, core2c3off): an ordering between the host queues is missed, not found yet | — | `1`: core 2 records the title's compute lists (list type 2: its four compute queues' asynchronous work, 2.2 ms of the card's 21.7 a frame in 8.8 lists in run core2cq) on host compute lists and sends them on a compute queue of its own, beside the host's direct queue, so they overlap the direct work (both busy at once 0.83 ms a frame in core2cq). Ordering stays the title's: a memory-value wait met by a write sent on the other host queue, a title fence wait whose signal is on the other host queue, and a title queue's own next submission there each wait on the card for that submission (host fence waits); a wait released anyway at a present waits for all that was sent; the detiling's head list waits for the compute submissions that wrote memory and the compute queue waits for our detiling and tile mappings. A pass of ours only a direct list holds (a depth texture's copies and its twins, the stencil plane's draw, graphics layouts) is left out of a compute list (`direct_needed` in the submissions line) and that title list is recorded on direct host lists from its next reset on. The submissions line gives `compute_submissions`, `compute_lists`, `cross_waits`, `joins`, `direct_needed`; the card split line `busy_direct`, `busy_compute`, `overlap`. Unset or anything but `1`: every title list on the direct queue | `VICTORY_CORE=2` | A/B | all |
| `VICTORY_CORE2_TITLE_SCOPES` | off (C2P4, not yet run) | — | `1`: core 2 keeps the title's barrier sync scope where the host's access is wider than the title's (a texture at rest in `COMMON` has the copy accesses, a global barrier on the common access every write): the title's stage plus the scopes of the accesses it does not cover (`COMPUTE|COPY`) instead of `ALL_SHADING|COPY` (741-773 of 874-989 title barrier calls a frame waited on every shading stage in check41). The barriers line counts `title syncs kept to the title's scope`; the waits line's title groups wide should fall ([core2-sixty](../topics/core2-sixty.md) "P4. The card's time") | `VICTORY_CORE=2` | A/B | all |
| `VICTORY_CORE2_BACKS_PRIORITY` | off (C2P4; p1fixb inert: `VICTORY_CORE2_BACK_COPY` was off there) | — | `1`: the read-back buffers the card writes at the present (`VICTORY_CORE2_BACK_COPY`) are made with the highest residency priority (`SetResidencyPriority` MAXIMUM). Run p1off: the present's read-back list went from 0.65 to 14-20 ms a frame at ~200 s for the same work with card memory near its budget (inferred: the buffer left video memory). The finisher line's `kept resident first` counts them ([core2-sixty](../topics/core2-sixty.md) "P4. The card's time") | `VICTORY_CORE=2` | A/B | all |
| `VICTORY_CORE2_CARD_KIND_FOLLOW` | off (C2DETAIL 1, not yet run) | — | `1`: colour textures with a target or unordered-access flag registered before the card wrote them (still zero at registration) take their title memory's bytes when it changes (CPU, DirectStorage, mapping, copy, shader buffer view) until the card writes them (a target, a clear, a copy, an alias move, a call through their unordered access view). The growth line's `c2_card_kind_changed` counts such changes on every build, `c2_card_kind_followed` those followed; a line names the first kinds ([core2-textures](../topics/core2-textures.md) "Textures of the card's kind") | `VICTORY_CORE=2` | A/B | all |
| `VICTORY_CORE2_DIFF_HASH` | on | — | Core 2's page sync keeps, beside each 4 KiB page's snapshot (the bytes last put into the arena from the CPU's side), a 128-bit hash of it (two AES rounds a 16-byte block): a page the write watch or the guards name whose hash is that hash put nothing and its snapshot is not read (half the pages of run core2m's passes, written again with the bytes they had); a page that only ever held zeros, or is all zeros again after a diff, keeps no snapshot bytes. A land or an exact range into a snapshot, or a pass with the switch off, makes the hash forgotten (compared in full once). `0`: every page named compared with its snapshot, as before ([core2-sync](../topics/core2-sync.md) "What it costs and the levers") | `VICTORY_CORE=2`; a processor with AES-NI (without it, off) | A/B | all |
| `VICTORY_CORE2_EARLY` | off until a run's judged turns show it (C2CH, 2026-12-02) | — | Early sends: core 2's mid-frame passes are not shares of the frame (`VICTORY_CORE2_MID_PASS`) but begun at the latest start that ends before the next present as the median of the last 8 frames says (the frame less a margin of 4 %, at least 1.5 ms, less the cost of the last mid-frame passes), or at once when the card has run out of work (no submission in the air) and the line holds 4 submissions or more; at most 3 a frame, given up past the latest start. Run core2sp2: every pass was begun by the present, a submission waited 39.26 ms in the line and the card waited 17.6 ms a frame for work. `1`: on; `turns`: off and on by turns of 15 s, the frame split and card split lines saying `early=` and `early_judged=` (`probes\runlog.py summary` prints the judged windows' medians by turn) ([core2-chain](../topics/core2-chain.md) "Early sends") | `VICTORY_CORE=2`; `VICTORY_CORE2_ONE_PASS` (on) | fixed, or own turns | all |
| `VICTORY_CORE2_EVEN_WATCH` | off: a check (a 64 KiB copy for a page taken, at most two looks of 2 x 64 KiB at the end of a pass) | — | `1`: C2GEO: up to 32 streaming-pool pages evened as their CPU-window view is mapped (`VICTORY_CORE2_ALIAS_EVEN`), one a pass, are kept with the bytes they were evened to and looked at 1, 2, 4 ... 256 passes later, at the end of the page sync's pass: dwords where the card's copy is neither the evened byte nor the title's (the card's side changed after evening; the title's zero where the card has data counted apart) and those the CPU wrote and nothing put (the same at two looks; round 3: MISSED when the card held the evened byte at both looks, else the card's own write back), and the card's changes between two looks with the title's byte the same; line "core 2 evened-page watch", runlog `ew_*` (test `core2::tests::streaming::the_even_watch_tells_card_writes_from_cpu_writes_not_put`) ([core2-sync](../topics/core2-sync.md) "The evened-page watch") | `VICTORY_CORE=2`, `VICTORY_CORE2_ALIAS_EVEN` on | fixed | all |
| `VICTORY_CORE2_FLOOR` | on | — | C2FG3, unconfirmed: the arena's floor. At the arena's creation every tile of every buffer is mapped to one zeroed 64 KiB page (one `UpdateTileMappings` a buffer), and a tile let go shows that page instead of NULL, so the driver makes all page tables at the start and no later mapping call needs page-table memory (run fg2's loss: no fault, the queue holding only the arena's tile mappings). Unmapped tiles still read 0; a card write there lands in the floor page. Growth `c2_floor`, `c2_regions_first`; `0`: NULL as before, page tables made as regions are first mapped ([display](../topics/display.md) "The fg2 loss", [core2-sync](../topics/core2-sync.md) "The floor") | `VICTORY_CORE=2` | fixed | all |
| `VICTORY_CORE2_FLOOR_PAGES` | 1024 | — | C2WARN round 4, unconfirmed: the floor's pages (a power of two up to 65536; 64 MiB by default). Tile t of a buffer shows the floor's page t % pages while no pool page is mapped there, so each run of that many tiles maps the floor in order, one range; `1`: every tile the one page (`D3D12_TILE_RANGE_FLAG_REUSE_SINGLE_TILE`), which made the arena's mapping calls cost 8x what they cost without a floor (runs rb4a/rb4b). [core2-sync](../topics/core2-sync.md) "The floor". |
| `VICTORY_CORE2_FLIGHTS` | 1 (one frame in flight, as before) | `2` | C2P1, unconfirmed: two frames in flight. The title's frame throttle (FUN_142474740, its call of the token wait at image+0x24747aa, build 1.0.2.1) waits through core 2 and goes on once the previous present's token is issued and everything sent before the present before it has landed: the card runs at most one frame more of work behind the title's CPU. The title's fences stay true (set after the card ran and the lands). The CPU's writes into the arena (page sync diffs and puts, exact ranges, DirectStorage, evened views) go into a staging ring (4 KiB units with a byte mask) and reach the arena by one copy on the queue at the end of each pass's page sync; pool pages the title frees wait for that copy and the card's pass of what was sent; read-back reads wait (100 ms at most) for their slot's land; the page check and memory-value waits read through the staged bytes. Line "core 2 two frames in flight (C2P1)" every 5 s (runlog `p1_*`) ([core2-sixty](../topics/core2-sixty.md) "P1. Two frames in flight" and "Staged writes (two flights)") | `VICTORY_CORE=2` | fixed | all |
| `VICTORY_CORE2_EARLY_BACKS` | on with `VICTORY_CORE2_FLIGHTS=2`, off with one flight | `1` on, `0` off | C2FRAME, unconfirmed: each read-back slot the title stamps (FUN_1453f1950) is also copied at the close of the command list its stamping context records (context +0x127c8) and landed once that list has run, so reads waiting for their land (two flights) go on sooner. A ring's early lands make its slots fresh only once 8 early copies matched the present's copy of the same stamp with new bytes; one mismatch distrusts the ring for the run (a WARN if it was trusted). Line "core 2 early read-back copies (C2FRAME" every 5 s (runlog `rbe_*`) ([core2-flights](../topics/core2-flights.md) "Early read-back copies") | `VICTORY_CORE=2` | fixed | all |
| `VICTORY_CORE2_EARLY_SPLIT` | off | `1` on, `0` off, `turns` on and off by turns (2 windows of 5 s each, starting on: an in-run A/B) | C2FRAME round 3, unconfirmed: a title submission's host submission ends right after a list that made early read-back copies (`VICTORY_CORE2_EARLY_BACKS`), so its flight, and the finisher's land of those copies, finishes once that list has run on the card, not behind the rest of the title's submission; the subrenders' reads waiting for their land go on sooner. The early copies' line says the state in each window and counts the splits and the lists after the stamping lists (runlog `rbe_split_now`, `rbe_splits`, `rbe_after`) ([core2-flights](../topics/core2-flights.md) "R's critical path: the subrenders' reads") | `VICTORY_CORE=2`, early copies on | fixed | all |
| `VICTORY_STALL_WATCH` | on | — | Core 2's stall report (C2P1): once the title has not presented for 5 s (PIX not loaded), where every thread is, again each minute while it lasts ("core 2: stall state" with our long waits, a "core 2: stall" line per place with 16 frames, ids and names, "core 2: stall dump" with its sum; named offline by `probes\stallnames.py <tag> <victory.exe>`), and "core 2: the title presents again". Any wait of core 2's own over 1 s (the throttle's token wait, the stage's close) says once who waits for what ("core 2 stall: one of our waits passed 1 s") and when it ended. Run p1on froze on a lock cycle only a minidump showed ([core2-sixty](../topics/core2-sixty.md) "Stall report"); `0`: no watch thread (the 1 s wait lines stay) | `VICTORY_CORE=2` | fixed | all |
| `VICTORY_CORE2_EXACT_CHECK` | off: a check, it keeps the guards' cost | — | `1`: memory exact sources cover (the ring; with `VICTORY_CORE2_CACHED_EXACT=1` the cached garlic) stays guarded, asked of the write watch and diffed, never hot; a pass puts its exact ranges before its diffs, and what the diffs then find there (written after it was put, or never told) is counted by 64-byte line when no exact range put it by the first submission after the write, as the cover alone would have missed it: "MISSED ... lines a pass" in the line "core 2 exact sources per frame", by family, as told only before they were written (the ring's timing) or by nothing, with their writers. 0 there is the proof that the cover misses nothing (C2X, C2Y) ([core2-sync](../topics/core2-sync.md) "Exact sources: covers, self-drain, seal, check") | `VICTORY_CORE=2` | fixed | all |
| `VICTORY_CORE2_GPU_DETAIL` | `32` | — | One frame in this many is timed in detail on the card: core 2's title lists recorded in it take a GPU timestamp wherever the pipeline or the kind of call changes (draw, mesh, dispatch, each kind of indirect execution; calls counted) and around our passes inside them (indirect patch passes, alias copies, depth twins and planes, the ambient stand-in, the textures' rest at a list's end) and the title's barriers, and the GPU time lines split those lists' time whole into them (the card split's `d_` fields, `probes\runlog.py card`) and name the top pipelines (by their shaders) with their calls; a timestamp waits for the work before it, so those frames run slower (the line compares them with the others). `0`: no frame in detail | `VICTORY_CORE=2`; `VICTORY_CORE2_GPU_TIME` (on) | fixed | all |
| `VICTORY_CORE2_GPU_TIME` | on | — | Core 2's lists take GPU timestamps (every title list at its first command and its close, and our own: detiles, the present's read-backs, the picture, the lander's copies), read without a stall once their submission has run; a line every 5 s says the card's busy time a frame by queue, the gaps between the lists of a submission, the title lists' by the title's queue and the top lists, ours by kind, and a second the same as `key=value` fields (the card split, read by `probes\runlog.py card`), and the host's card-clock line and the panel's "GPU BUSY" are the card's execution time from them. `0`: no timestamps, and nothing says the card's time under core 2 (the card-clock line counts core 1's sends only) ([core2](../topics/core2.md) "Measuring core 2") | `VICTORY_CORE=2` | fixed | all |
| `VICTORY_CORE2_HELD` | on | — | Core 2 makes a placed texture's host copy from the lowest first level the title's descriptor slots show now, and makes it again (larger, or smaller once no slot showed more of it for 1 s) when that changes, with its views; `0`: from the lowest level any view ever made showed, never smaller (run core2f: 14.2 GB of title-filled copies) | `VICTORY_CORE=2`; `VICTORY_HELD_LEVELS` (on) | fixed | all |
| `VICTORY_CORE2_HELD_SEEN` | on | — | `0` off. On: the refit also grows a held-back copy (no slot shows it now, the mapping shows more levels) when a slot was written with a view of it from below its levels in the last 10 s (a slot written again since, the draws reading copies of the record); counted `c2_refit_seen_grown` (C2PIC: core2move1's blocky billboard; on since core2geo2, a billboard sharp, VRAM +0.8-1.7 GB under the budget; [core2-textures](../topics/core2-textures.md) "Levels the copies hold") | `VICTORY_CORE=2`; `VICTORY_CORE2_HELD` | fixed | all |
| `VICTORY_CORE2_LAND_SHADER` | 0 (off, C2TEX) | — | For A/B only (the title's read-back buffers land by `VICTORY_CORE2_READ_BACKS`): what the title's shaders write through unordered access buffer views in descriptor tables, and buffers it maps outside a READBACK heap, land where its CPU reads them: `1` CPU-cacheable memory (after the flight, before the title's fences; at the `Map`), `2` also every range of at most 64 KB in memory the CPU can read (write-combined too). Run c2tex1 measured `2` at 112-144 ms a frame. Lines "core 2 shader writes the CPU may read" (`sw_*`) and "core 2 maps outside a READBACK heap" (`mo_*`) compare only with `VICTORY_CORE2_READ_BACK_CHECK=1` ([core2-readback](../topics/core2-readback.md) "Checks and the generic paths") | `VICTORY_CORE=2` | fixed | all |
| `VICTORY_CORE2_STREAMER` | unset | `1` | Under either core (round 29: under core 1 each present samples and the lines come every 5 s; every line and "title votes" names its core, "core 1 title streamer" etc.; the viewers add their viewport half size): line "core N title streamer: shown" (every 5 s: each entry with a slot texture, the title's first level from the slot, current at target or not, and our host copy of the texture at that address: none, no copy now, from the title's level or 1, 2, 3+ levels coarser, those held by the card's mapping alone, the first 6 coarser). Lines "core 2 title streamer: picked leaf textures and their entries" (round 25, with `VICTORY_CORE2_PICKS`: each picked texture of the `_READS` variant joined with its streamer entry, record, slot and the first level by the title's rule; round 26: the requests reaching those entries with their users by tier, cap and root) and "core 2 title streamer: voted above target" (round 24: entries judged against the title's target rule, by the asset record's cap; 10 examples voting 3 with record, slot, texture) and "core 2 title streamer: the vote's inputs" (round 22: the LOD settings, group scales, type distances, the adaptive scale, each live viewer's scale, cap and camera) (at most every 5 s) and line "core 2 title streamer" with core 2's submission line, read from the title's globals: its streaming pool (used on average and at most, size, peak, free 64 KiB pages), presents with the pool full, driving and over 28 m/s (the title caps rises then), in flight; its asset entry table by state (settled by tier, rising by target, falling, targets, highest votes, voted above target, lists, rising by module), with add-up checks. Tells whether textures stay coarse because nothing asks for more or because the pool or the drive cap holds them (C2TEX round 21; [core2-readback](../topics/core2-readback.md) "The title's streamer") | none (any core) | fixed | all |
| `VICTORY_CORE2_VOTES` | unset | `1` | Hooks the title's texture tier vote (FUN_144fd0520); line "core 2 title votes" every 5 s: calls by tier, viewer, distance band and near (< 20 m) LOD group (adds up), the nearest 10 entities and the nearest 16 voting tier 0 with every part of the vote (distance, type, group, LOD type, archetype word, radius, texel figure, scales, LOD distance, K, MIN, thresholds as metres, the tier and both again from the parts); round 27: also hooks the score mover FUN_144e3afd0 and the texture-set vote FUN_1421f9b10 and tells the score moves into the picked leaf textures' requests (by kind, old x new tier, holder, caller) and the asks for their assets (entity, distance, tier, nearest 12); round 28: also hooks FUN_144f4fbd0 (each ask with its distance, thresholds, tier and texel figure) (C2TEX round 23; [core2-readback](../topics/core2-readback.md) "The title's streamer") | none (any core) | fixed | all |
| `VICTORY_CORE2_READ_BACKS` | 1 (lands; since run check2) | `0`, `none` | The title's read-back rings (`CpuReadBackShaderResourceBuffer`s: the terrain's virtual texture feedback, GPU particles' bounds and counts, imposters, puddles, shadow classes, ..): the title's read and stamp of a slot are hooked (build 1.0.2.1), the slots a frame stamped are copied by the card at its present into a READBACK ring and land in title memory (a memcpy) before the title reads them. `1` lands (the default since run check2: 0.91 ms a frame, stale 0; off from c2tex2c, where the land kept the finisher 70-83 ms a frame in the kernel, until C2TEX round 3 fixed it); `0`: counted only; `none`: not hooked. Line "core 2 title read-backs" (runlog `rb_*`: `rb_stale` reads that no land reached since the slot's stamp, `rb_terrain_requests` the terrain feedback's page requests as the CPU reads them, `rb_terrain_pages` the pages the title gave a slot in its last request pass, `rb_terrain_waiting` its pages waiting to be drawn, `rb_terrain_drawn` those it drew in the last frame, `rb_land_ms` the landing's cost a frame; copies only of pages mapped on the card) ([core2-readback](../topics/core2-readback.md) "The title's read-back buffers") | `VICTORY_CORE=2` | fixed | all |
| `VICTORY_CORE2_READ_BACK_CHECK` | off | `1` | Compares what the title's CPU reads with the card's bytes (BAR reads): the read-back rings at each read (`rb_differ`, 64 KB a read, 4 MB a 5 s window), every shader-written range of at most 64 KB after its flight (`sw_*`), `Map`s outside READBACK heaps (`mo_*`, C2RTFX's `mp_*`). Off: those are counted only, at no BAR cost ([core2-readback](../topics/core2-readback.md) "Checks and the generic paths") | `VICTORY_CORE=2` | fixed | all |
| `VICTORY_CORE2_HOT_PAGES` | on | — | A 4 KiB page core 2 guards that faulted at two passes of the page sync in a row is left writable and diffed at every pass; after 8 passes whose diff of it put nothing it is guarded again. `0`: guarded again at every pass (run core2g: ~1,100 guarded pages faulted at every point) | `VICTORY_CORE=2` | fixed | all |
| `VICTORY_CORE2_ROOT_SPAN` | on (C2PACE round 5, no run yet) | — | A place's root constants are set from the first to the last dword that differs from what the place holds (`Set*Root32BitConstants` with an offset), when the place holds the parameter and its words are known; else whole. The recording line adds dwords set, sets of the span alone and sets with nothing known (runlog `host_constant_dwords`, `host_constants_span`, `host_constants_forgotten`). `0` sets them whole. `docs/topics/core2-recording.md` "Root constants by their changed span" | `VICTORY_CORE=2` | fixed | all |
| `VICTORY_CORE2_JOIN` | off until a run's judged turns show it (C2REC, 2026-12-02) | — | Consecutive patched indirect executions (mesh records, dispatches in pieces) of one kind with the same host pipeline, root signature and root words, in one patch pass and with no call between that may record, run as one host `ExecuteIndirect`: the first's job writes every member's records after its own and their sum as the count. `1` on; `turns`: 15 s turns, the first off, the frame split line gains `join=` and `join_judged=` (0 or 1) and `probes\runlog.py summary` gives the judged windows' medians by turn. The census line "core 2 indirect joins per frame" says how many could join and why the rest cannot: written only while this switch is set (any value, `0` too; run core2ch2: 7,086 patched executions a frame, none joinable); the recording line counts host `ExecuteIndirect`, pipeline sets (root signatures among them, after an unbinding) and root constant sets. `docs/topics/core2-recording.md` "Joined executions". | `VICTORY_CORE=2` | fixed, or own turns | all |
| `VICTORY_CORE2_KERNEL_CLOSE` | on | — | Core 2 opens the pages it guards under a kernel write the runtime tells before it comes (a file read, DirectStorage by address into the title's streaming CPU window) only while the write lasts: they are diffed at every pass of the page sync until 250 ms after the write's end, then guarded again by a pass and diffed once more; the runtime's notice once DirectStorage wrote by page number, through a view of its own (whose bytes the pages' arena pages took at once), opens nothing. `0`: as before C2S2, both made the pages hot, diffed at every pass until 8 passes put nothing from them: at the loading screen's ~1 s passes ~110,000 pages of the streaming window that no longer changed, a pass of 0.6-1.2 s and the frame with it (run core2q; benchmark `core2::sync::tests::loading::a_pass_while_the_title_loads_costs`) ([core2-sync](../topics/core2-sync.md) "Kernel writes and loading") | `VICTORY_CORE=2` | fixed | all |
| `VICTORY_CORE2_HOT_QUIET` | 8 | — | Passes in a row whose diff of a hot guard page put nothing before it is guarded again (C2CH). The timing line counts hot pages made, guarded again for quiet, and made hot again within 16 passes of that (the rule's misses; runlog `hot_made`, `hot_ended`, `hot_again`). Run core2ch3: 1,690 of 2,328 sampled hot pages did not change from one present to the next ([core2-chain](../topics/core2-chain.md) "Hot pages") | `VICTORY_CORE=2`; `VICTORY_CORE2_HOT_PAGES` (on) | fixed | all |
| `VICTORY_CORE2_HOT_EARLY` | off until a run's judged turns show it (C2CH, 2026-12-03) | — | The page sync's hot pages handed to the diff workers at the pass's start, before the write watch and the guards (run core2rec7: 5,367 hot pages a pass waited behind 2.0 ms of write watch and ~2 ms of guards while the workers idled). Not handed early: pages quiet for `VICTORY_CORE2_HOT_QUIET` passes (the guards protect them first at that pass), pages open for a kernel write or settling, pages of views outside the arena, pages exact sources cover, and none while a tail is held (`VICTORY_CORE2_PRE_PASS`). `1` on; `turns`: 15 s turns, the first off, the frame split and timing lines say `cut=` and `cut_judged=` (one clock with `VICTORY_CORE2_TEX_PARTIAL` and `VICTORY_CORE2_TEX_LISTS`; `probes\runlog.py summary` prints "the pass's fixed cost by turn"). The timing line counts hot pages diffed, put, handed at the start and the self-check "not diffed nor covered" (0) ([core2-chain](../topics/core2-chain.md) "The pass's fixed cost") | `VICTORY_CORE=2`; `VICTORY_CORE2_SYNC_OVERLAP` (on) | fixed, or own turns | all |
| `VICTORY_CORE2_TEX_PARTIAL` | off until a run's judged turns show it (C2CH, 2026-12-03) | — | A texture marked dirty by ranges (the page sync's puts, mapping changes, copies) is detiled only in the subresources whose tiled bytes (`detile::Job::span`, from the program's own address formula) meet a changed range; the others keep their texels. Whole when a shader wrote its memory, when every texture is marked, at registration, or past 32 ranges. Run core2rec7: 215-286 textures a point detiled whole at ~20 µs each (4.5-5.9 ms of the 6.7 ms textures part). `1` on; `turns` as `VICTORY_CORE2_HOT_EARLY` (one clock). Proven by `VICTORY_CORE2_TEX_CHECK` ([core2-chain](../topics/core2-chain.md) "The pass's fixed cost") | `VICTORY_CORE=2` | fixed, or own turns | all |
| `VICTORY_CORE2_TEX_AHEAD` | on (C2PACE round 4, no run yet) | — | A visibility point's texture views remade and refits (copies made again for the levels the slots and the mapping show) run on their own thread (`core 2 textures ahead`, normal priority) while the sync thread does the page sync; the sync thread then waits for them, marks and records the head. Mapping changes after the refit took the tiles are the next point's. pace2 at Key Lento and downtown look/circle: views and refits 2.2-5.5 ms of a 13-19 ms pass on the chain, 13-17 ms on routes. The timing line says at which share of the passes and how long the sync thread waited (runlog `tx_ahead_pct`, `tx_ahead_wait_ms`). `0` off ([core2-chain](../topics/core2-chain.md) "The textures beside the page sync") | `VICTORY_CORE=2` | fixed | all |
| `VICTORY_CORE2_TEX_HEAD_AHEAD` | off since C2PACE round 10 (check9 moving: the sync thread's wait for the textures' thread 4.6 → 13.4 ms, its head 10.2 → 3.2: the head moved onto the longer side, no gain) | `1` | With `VICTORY_CORE2_TEX_AHEAD`, the textures' thread also marks the prelude's tiles and records the head of the textures dirty by then (one list, never the check's head); the sync thread sends it after the page sync, then marks the tiles written since and detiles them in a second head. check5/check6 moving: the head 8.9-11.6 ms of a 15.8-18.9 ms textures part; bench `core2::tests::the_head_recorded_ahead_costs`: the sync thread after the page sync 3.73 → 0.26 ms beside 12 busy threads. The line "the head recorded beside the page sync" (runlog `ha_pct`, `ha_ahead`, `ha_late`, `ha_bad`, `ha_ms`). `1` on ([core2-chain](../topics/core2-chain.md) "Moving at check9") | `VICTORY_CORE=2`, `VICTORY_CORE2_TEX_AHEAD` | fixed | all |
| `VICTORY_CORE2_TEX_EARLY` | on (C2PACE round 9, no run yet) | — | The next visibility point's textures prelude (and head, with `VICTORY_CORE2_TEX_HEAD_AHEAD`) begins on the textures' thread at the present's put, inside the chain's wait (check5/check6 moving: 21-24 ms), instead of at the page sync's start; runlog `ha_early_pct`; its lead (the textures' thread's run before the pass took it) and the run's slack: runlog `ar_lead_ms`, `ar_slack_ms` (C2PACE round 10). `0` off ([core2-chain](../topics/core2-chain.md) "Moving at check9") | `VICTORY_CORE=2`, `VICTORY_CORE2_TEX_AHEAD` | fixed | all |
| `VICTORY_CORE2_KERNEL_FINAL` | on (C2PACE round 9, no run yet) | — | A kernel write whose bytes are all there when the runtime's call returns (DirectStorage's reads, `fread`, a `ReadFile` that is not pending) is guarded again at the next pass and diffed there once, instead of at every pass for 250 ms after its end; a pending `ReadFile` still settles. check5/check6 moving: ~7,100 settling pages diffed a pass (runlog `op_settling`); bench `core2::sync::tests::loading::finished_kernel_writes_cost`: a pass 29.5 → 23.1 ms beside 12 busy threads. `0` off ([core2-chain](../topics/core2-chain.md) "Moving at check5 and check6") | `VICTORY_CORE=2`, `VICTORY_CORE2_KERNEL_CLOSE` | fixed | all |
| `VICTORY_CORE2_TEX_LISTS` | on, 4 lists (C2CH, since run core2move1's judged turns: the head 11.2 → 4.6 µs a texture driving) | `0` | The textures' head at a visibility point recorded into several lists on core 2's workers (shares of about equal subresources, one ExecuteCommandLists): `1` or `on` 4 lists, `N` (2 or more) N lists, at most one per 8 textures; `turns` 4 lists by turns as `VICTORY_CORE2_HOT_EARLY` (one clock). Not for a head of more than one scratch group nor for the check's head ([core2-chain](../topics/core2-chain.md) "The pass's fixed cost") | `VICTORY_CORE=2` | fixed, or own turns | all |
| `VICTORY_CORE2_KEEP_SMALL` | on (C2PACE round 12, since run check11's judged turns: frame 80.1 → 69.5 ms, route windows alone 82.4 → 69.3) | `0` | A host copy of 1 MiB or less whose slots show fewer levels keeps its levels instead of being made again smaller (core2move1 driving: ~100 copies of ~80 KB made again a texture point, ~10 ms of the pass), unless the card's use is over its budget, or (C2PACE round 11) a slot shows a level the smaller copy would drop (the mapping dropped it: made smaller as before, runlog `cm_keep_refused`); it goes with the let-go once no slot shows it. `0` off; `turns` by turns on the cuts' clock (with `VICTORY_CORE2_HOT_EARLY`; `VICTORY_CORE2_CUT_TURN_S`); the time and card memory lines carry `cut=`, and runlog's "the pass's fixed cost by turn" gives the refits, their ms, `textures_ms` and `tx_ahead_wait_ms` by turn. The card memory line counts refits looked at, made again with their ms, small copies kept, the grown ones by why, and (C2PACE round 12) copies a slot shows levels of that the mapping dropped, of them kept (runlog `cm_refit_*`, `cm_kept_small*`, `cm_grown_*`, `cm_shown_dropped*`) ([core2-chain](../topics/core2-chain.md) "Refits while moving") | `VICTORY_CORE=2`, held levels (`VICTORY_CORE2_HELD`) | fixed, or own turns | all |
| `VICTORY_CORE2_RT_REACH_WIDE` | off (C2PACE round 12, no run yet) | `1`, `turns` | With the builder on, core 2's card-read set bounds ray tracing's arguments by allocations of up to 2,048 MiB (at least; `VICTORY_CORE2_RT_REACH_MB` otherwise): run check11's every unbounded address lay in the title's general heap (0xd00000000, 1,172 MiB), and each pass sending one put every write (the set not applied at 31 % of the passes). On: the heap joins the set whole at such a dispatch and the set stays applied; its written pages are diffed at every pass (runlog `set_out_unbounded` says how many before turning it on). `turns` on the cuts' clock; given pages stay in the set, so off turns after an on turn diff them too ([core2-read-set](../topics/core2-read-set.md) "The set while moving") | `VICTORY_CORE=2`, `VICTORY_BVH_BUILDER=1`, `VICTORY_CORE2_READ_SET` | fixed, or own turns | all |
| `VICTORY_CORE2_HEAP_HOLDS` | on (C2PACE round 13; on since run check16's judged turns) | `0`, `turns` | The title's general heap (0xd00000000) answers core 2's block query with the block that holds an address, found by its 16-byte boundary tags (a walk down at most 1 MiB, each tag checked against its neighbours; blocks over 64 MiB, free blocks, the slabs and unreadable memory refused and counted), not only a block that begins there. Ray tracing's addresses in the heap then give the card-read set their own block, so the passes naming them need not put every write; the narrow form of `VICTORY_CORE2_RT_REACH_WIDE`. The reach census counts the heap's answers (runlog `rc_heap_*`, `rc_rt_heap_*`); `turns` on the cuts' clock ([core2-read-set](../topics/core2-read-set.md) "The set while moving") | `VICTORY_CORE=2`, `VICTORY_CORE2_REACH_POOL` (on) | fixed, or own turns | all |
| `VICTORY_CORE2_AWAY_WAITS` | off (C2PACE round 17, no run yet) | `1`, `turns` | A dirty texture no title slot shows any more (the held levels' away) whose host pool slots are idle as the let-go asks (no slot made or copied for 60 frames, the card past them) is not detiled: it waits, dirty, and is detiled at the first point after a slot shows it or uses its copy again; gone or replaced ones drop off. The timing line counts the away ones with idle slots in both turns and those held back, woken, dropped and waiting (runlog `aw_*`), and the heads' textures detiled again within 1 s and shown (`dt_again_shown`); `turns` on the cuts' clock ([core2-chain](../topics/core2-chain.md) "Moving at check19") | `VICTORY_CORE=2`, `VICTORY_CORE2_HELD` (on) | fixed, or own turns | all |
| `VICTORY_CORE2_WRITTEN_EXACT` | off (C2PACE round 16; check19's turns: marks fell ~45 %, routes judged worse on) | `1`, `turns` | A 64 KiB tile written (DirectStorage by page number, a view's page evened, the page sync's 4 KiB puts through views outside the arena) marks for detiling only the textures its written bytes meet, not every texture over the tile; and tiles only written are not sent to the refit (a write changes no mapping). The timing line counts both ways at every point (runlog `we_tile_met`, `we_bytes_met`, `we_outside` must be 0, `rf_sent`, `rf_written_only`) and the heads' textures by slot and how lately (`dt_*`); `turns` on the cuts' clock ([core2-chain](../topics/core2-chain.md) "Moving at check16") | `VICTORY_CORE=2` | fixed, or own turns | all |
| `VICTORY_CORE2_CUT_TURN_S` | `15` | seconds, 4-120 | A turn's length on the cuts' clock (`VICTORY_CORE2_HOT_EARLY`, `_TEX_PARTIAL`, `_TEX_LISTS`, `_KEEP_SMALL`, `_RT_REACH_WIDE`, `_HEAP_HOLDS`, `_WRITTEN_EXACT`, `_AWAY_WAITS` with `turns`): run check11's 15 s turns locked to the bench's route-and-travel cycle (27-33 s), every travel in off turns; a length such as 11 s crosses it ([core2-chain](../topics/core2-chain.md) "Refits while moving") | a cut with `turns` | fixed | all |
| `VICTORY_CORE2_TEX_CHECK` | off: a check, it detiles whole every Nth head | — | `1` (16) or `N`: every Nth textures' head at a point detiles every texture whole and compares on the card, unit by unit, the subresources a partial head skips (or would) with the rows their host textures held; the units differing since the start are counted on the timing line ("the check": must be 0, runlog `check_differ`), on and off turns alike ([core2-chain](../topics/core2-chain.md) "The pass's fixed cost") | `VICTORY_CORE=2` | fixed | all |
| `VICTORY_CORE2_LAND_THREADS` | 4 | — | Threads (the finisher one of them, at most 8) that land the present's read-back textures into title memory, in parts of about equal bytes, before the title's fences behind them are set (run core2sp2: 11.7 MB in 46 textures a frame took the finisher 4.72 ms, on the chain to the frame token); under 1 MiB, or `1`: the finisher alone, as before ([core2-chain](../topics/core2-chain.md) "The finisher's lands") | `VICTORY_CORE=2` | fixed | all |
| `VICTORY_CORE2_MAP_LAND` | off | `1` | At the title's `Map` of a buffer outside a READBACK heap that it made for unordered access (its own read-back buffers, placed at its addresses: the GPU particles' bounds and alive counts among them), the card's bytes land in title memory first, as a READBACK buffer's do (at most 4 MiB a `Map`). Off: they never land, and the CPU reads what it last wrote there. The line "core 2 Maps of buffers outside READBACK heaps (C2RTFX)" counts such `Map`s either way, with `VICTORY_CORE2_READ_BACK_CHECK=1` compares up to 64 KiB of each with the card's bytes (8 MiB a 5 s window) and names the buffers (runlog `mp_*`) ([core2-sync](../topics/core2-sync.md) "Read-back: Maps of buffers the card writes") | `VICTORY_CORE=2` | fixed | all |
| `VICTORY_CORE2_LATE` | on | — | Core 2's page sync leaves the write watch's resets and the guards' protections for after its pass's sends: the pass asks the write watch without the reset and diffs what it named, diffs the guards' faulted pages without guarding them again, hands its calls to the submit thread, and only then asks the 2 MiB blocks it would have reset with the reset, guards the faulted pages of the arena's memory again, and diffs what both answered once more (a write between the pass's diff and the reset or guard is put then; one after it is named, or faults, at the next pass). The flushes of the processors' translations a reset waits for (run core2take: most of the write watch's ~15 ms) and the `VirtualProtect` calls (~4.5 ms) leave the chain from the present to the card. Nobody doing it after the sends: the next pass does it first. Never with `VICTORY_CORE2_EXACT_CHECK=1`. `0`: at the pass, before its sends, as before ([core2-sync](../topics/core2-sync.md) "Late work, the card-read set, mid-frame passes") | `VICTORY_CORE=2`; off under `VICTORY_CORE2_EXACT_CHECK=1` | A/B | all |
| `VICTORY_CORE2_LATE_GUARDS` | off: its bench beside 12 busy threads took 0.6 ms off the pass (30.42 → 29.80 ms) and put 6.9 ms on the late work (12.43 → 19.31 ms), so the sync thread does more a frame (C2PACE round 7, 2026-12-04) | `1` | With `VICTORY_CORE2_LATE`, core 2's page sync leaves every page it would guard again to the late work after its pass's sends, not only the arena's faulted pages: hot guard pages gone quiet, pages whose kernel writes settled (DirectStorage into the streaming CPU window: run check3, ~690 a pass), and faulted pages of views outside the arena. Each stays writable and open (a view going diffs it) until the late work guards it and diffs it once more, so the pass makes no `VirtualProtect` call; the timing line's "the kernel's calls" counts them (runlog `kc_protect_calls`, `kc_late_protect_ms`). With `1` set, `VICTORY_AB` may turn it in a diagnostics build ([core2-sync](../topics/core2-sync.md) "Late work, the card-read set, mid-frame passes"; bench `core2::sync::tests::loading::guards_after_the_sends_cost`) | `VICTORY_CORE=2`; `VICTORY_CORE2_LATE` (on) | A/B | all |
| `VICTORY_CORE2_LAYOUTS` | off: a check, costs a lock per bind | — | `1`: core 2 follows every host texture's layout by the title's barriers in recording order and logs binds and barriers that disagree with it (the first 16 of each) | `VICTORY_CORE=2` | fixed | diagnostics |
| `VICTORY_CORE2_LET_GO` | on | — | Core 2 lets go of the host copies of textures no title slot has shown for 10 s (2 s while the card's use is at 85 % of its budget or more), and of the copies core 1's paths replaced, once the card is past the lists that read them; `0`: kept (C2CH; docs/topics/core2-card-memory.md "The let-go") | `VICTORY_CORE=2`; `VICTORY_CORE2_HELD` | fixed | all |
| `VICTORY_CORE2_POOL_EVICT` | off | `1` | Core 2's view pool takes back, once its fresh slots run out, any quiet slot even if its key is live (the old clock; records the title keeps in its heaps then read another view): only for an A/B against the fix, which reuses only slots whose key went (C2CH; docs/topics/descriptors.md "Core 2's view pool over a long play") | `VICTORY_CORE=2` | test | all |
| `VICTORY_CORE2_POOL_SWEEP` | on | `0` | Off: core 2's view pool keeps every key's slot until its texture is let go or its object released. On: at each 10 s census, a key no title slot has named at two censuses in a row and unused for 640 frames gives its slot back (null view), and keys whose view was not made hold no slot (C2POOL; docs/topics/descriptors.md "Core 2's view pool over a long play") | `VICTORY_CORE=2` | test | all |
| `VICTORY_CORE2_POOL_SLOTS` | 1000000 | a number | Core 2's host view heap size, so a short run reaches the pool's end (core2poolA/B used 100000) (C2CH; docs/topics/descriptors.md "Core 2's view pool over a long play") | `VICTORY_CORE=2` | test | all |
| `VICTORY_CORE2_LEVELS` | off | — | `1`: the growth line adds a census of the host copies the title fills by the levels they hold (`c2_lv_whole`, `_as_slots`, `_to_grow`, `_to_grow_stuck` (of `_to_grow`, those no refit waits for: 0 unless the refit has a gap), `_as_mapped`, `_held_back` (no slot shows the texture, the mapping shows more levels than the copy holds), `_to_shrink`, `_held_back_mb`, `_adds`) and logs the largest held back ("core 2 levels: copies held back"); with `VICTORY_SNAP_STRIP` each strip line names the texture views its pass read with their levels, and textures read with fewer levels than asked are followed ("core 2 levels: a followed texture": slot writes, refits, registration) (C2PIC; docs/topics/core2-textures.md "Levels the copies hold") | — | fixed | all |
| `VICTORY_CORE2_SKIP_PROGRAMS` | unset | `<text>,...` | Core 2 leaves out the draws, dispatches and indirect executions whose pipeline label (shader hashes and program names, as pass strips name them) holds a text; `@readback`: the compute programs seen writing a texture the title reads back (the ocean's wave maps, each named once: "a compute program writes a texture the title reads back"); counted on "core 2 skipped passes" lines (C2PROBE; docs/topics/core2-textures.md "Recording a probe view") | `VICTORY_CORE=2` | fixed | diagnostics |
| `VICTORY_CORE2_READS_OF` | unset | `<text>,...` | For the passes whose pipeline label holds a text (e.g. `Water`): each texture their shader views read, by title memory, with when it was last written by a pass (this frame, the frame before, earlier, never) and by which program; every pass's writes are noted while set. Line "core 2 reads of named passes" (C2RTFX; docs/topics/core2-textures.md "Who wrote what a pass reads") | `VICTORY_CORE=2` | fixed | diagnostics |
| `VICTORY_CORE2_PICKS` | unset | `<text>,...` | For pipelines whose pixel program's container holds a text (e.g. `PS_PropFoliageDeferred`, the leaf programs) and has their layout (user SGPR 8 a table, 14 a constant, 15 the view heap): up to 256 draws per 5 s read, at submission, the three textures the program picks by index (the material buffer at table entry 0xac0, its dwords +0/+4/+8): the heap records, the card's copies, the textures' levels and detiling state, whether their title bytes are zero; also the draw constants (b4 space 2, the table at user SGPR 10: record, card copy, the clip dwords), the sampler at sampler heap +0x520 (its host description) and the mesh's vertex stream header (root descriptor at user SGPRs 11-12: card copy, coordinate and colour formats). Lines "core 2 picks", "core 2 picks: draw constants, sampler, vertex stream", "core 2 picks: a named program's bindless texture" and "core 2 picks: a named program's draw constants" (C2TEX; docs/topics/core2-textures.md "Leaf cards"). Round 12: a text `pi:<hash>` names one pixel variant; the line "core 2 picks by pixel variant" gives, by pixel shader hash, the alpha scale, coordinate, shown level and alpha block classes, each adding up to its picks. Round 13: the dither scale is b4 0x8c (round 9 read 0x9c, the alpha test's reference); also the alpha test (none: b4 0x9c and 0xa0 both 0, reference, N.V), the fade switch, our copy starting past the view's first level, and the shown level's blocks on the card's arena against title memory. Round 14: the fade switch read from table 9 entry 0x20 (rounds 9-13: entry 0), the fade volumes (off, list flagged, empty, volumes) and the distance fade. Round 15: the mesh program's table (its user SGPR 9) entries 0x40-0x140, the first 1 KB of each against the card's copy, the instance words' fade bytes (entry 0xe0) and the hide bits (entry 0x100); line "core 2 picks: the mesh program's inputs". Round 16: the fade and hide classes for adc5c689's picks only, from title memory and from the card's copy; a differing entry's writer (the newest pipeline of ours whose unordered access buffer view meets it, or none known); line "core 2 picks: a mesh input the card holds otherwise". Round 17: where the card's copy differs from non-zero title words, the page sync's view of that dword (in the ring's exact region, how writes there are found, the snapshot: missed, as last put, none), and the writer's view range and the pick's mesh program in the told line. Round 18: up to 4 picks a window read the host texture's level the draw shows (the +0 texture) back just before the draw and, once the list has run, compare it block by block with title memory's bytes of that level untiled through our layout, with each block's alpha floor on both sides; line "core 2 picks: the alpha texture as the card holds it", up to 2 reads a window told on "core 2 picks: a leaf texture read back". Round 20: picks of the skinned leaf mesh program 89a62261 read its skinning inputs: the first 16 stream vertices' weights and bone indices, the bones they take (table 8 entry 0xa0, 48-byte matrices, by the mesh table's entry 0x100 base), each matrix classed from title memory (a transform, degenerate, all zero) and against the card's copy (writer, page sync's view), and the instance words' fade bytes (entry 0x120); line "core 2 picks: the skinned leaves' bones", up to 4 bones a window told on "core 2 picks: a skinned leaf bone" | `VICTORY_CORE=2` | fixed | all |
| `VICTORY_CORE2_WATER_TILES` | unset | `1` | The tiled water resolve's masks: per resolve call, each mask the water's tiling or classification wrote, when (this frame, the frame before, earlier), in which list (the same, another direct list, a compute list), whether a clear of it was recorded after that write, whether it is read through another title texture over the same memory; the resolve's indirect record in title memory and on the card; round 17: the other writes to a mask's memory (shaders' buffer views, copies, buffer clears, value writes, the page sync's puts), each read by their order, reads whose host texture holds its texels alone, the first writers named; round 18: writes through texture views by other programs' calls to a title texture over a mask's memory, and clears of such textures' views; round 19: those through the mask's own title texture, and card twin moves into a mask (`VICTORY_CORE2_CARD_TWINS`). Line "core 2 water tiles" (C2GEO rounds 16-19; docs/topics/picture-faults.md "The water-edge mosaic") | `VICTORY_CORE=2` | fixed | every build |
| `VICTORY_CORE2_CARD_TWINS` | off | `1` (up to 1 MiB), `all` | Core 2 card twins: when the card writes a title texture (an unordered access texture view; a barrier out of a writing layout), each other tracked title texture alike from the same first byte whose texels live in its host texture alone takes its texels at the next barrier or the list's end, through a buffer (on the console the two are one memory; the water's tile masks are zeroed through another texture). With `1`, twins of more than 1 MiB are left (`all`: any size). Off by default since check31: the masks reset through their own textures, and no twin moved. Counts in the "core 2 checks" line (C2GEO rounds 19-20; docs/topics/picture-faults.md "The water-edge mosaic") | `VICTORY_CORE=2` | fixed | every build |
| `VICTORY_CORE2_JOIN_MAPS` | on | `0` | Core 2's arena keeps its tile-mapping changes until core 2's next submission (any queue: the title's lists, the picture, detiling, the lander) and sends them then, sorted and joined into runs, one `UpdateTileMappings` per (buffer, heap); `0`: one batch per mapping call of the title's, sent at once, as before. The title maps its pools a 64 KiB page a call after START GAME (45,401 calls, 3,750 ms of `UpdateTileMappings` in check29). Counted on the line "core 2 the title's page mappings" (changes kept, flushes) (C2PACE round 22; [docs/topics/core2-chain.md](../topics/core2-chain.md) "The loading screens") | `VICTORY_CORE=2` | fixed | all |
| `VICTORY_CORE2_XWATCH` | unset | `<text>,...` | Core 2 watches every indirect execution of the host pipelines holding a text (as `VICTORY_CORE2_TURNS`): what the card ran (the patch pass's words, or the first record and count of a direct execution, copied after it and read eight presents later: not run, no work, X zero, count zero), title memory's first record as the CPU saw it, the record's last writer this frame by recording order and the page sync's puts over it; the named programs' direct dispatches and groups. Line "core 2 watched executions" every 5 s (C2GEO round 18; docs/topics/picture-faults.md "The black road patch") | `VICTORY_CORE=2` | fixed | every build |
| `VICTORY_CORE2_RT_FAR` | off | `1` | The rt check reads a sampled top level whose bounds are absurd whole (16,384 instance nodes at most, on its own thread once a second): each unmasked instance's bottom level whose box reaches past 2^20, counted as holding a coordinate under 2^100 (a triangle the RT cores take) or only at or past it (the builders' fill); the former's leaves read for their triangles past 2^20. Line "core 2 rt check: far levels" every 5 s, and the window's three such instances nearest the top level's origin with their place and first far triangle (C2GEO round 21; docs/topics/picture-faults.md "The black road patch") | `VICTORY_BVH_BUILDER=1` (core 2) | fixed | every build |
| `VICTORY_CORE2_PICKS_READS` | unset | `<pixel hash>` | With `VICTORY_CORE2_PICKS`: the 4 read-backs a window (round 18) go to that pixel variant's picks only (8 hex digits, e.g. `6539386a`) (C2TEX round 20) | `VICTORY_CORE2_PICKS` | fixed | all |
| `VICTORY_CORE2_CENSUS` | unset | `1`, or `<text>,...` | Core 2 counts the calls of host pipelines one of whose shaders' containers holds a text (`1`: Foliage, Tree, Leaf, Leaves, Imposter, Impostor, Billboard, Vegetation, Grass, Bush, Shrub, Palm, Plant, Branch, Canopy, Hedge, Ivy) by label (each stage's shader hash and first program name); with a benchmark each segment ends with "core 2 census of bench segment <seq> <spot> <phase>" (frames, programs, calls, the check that they add up) and a line a program, most calls first (C2TEX round 11; docs/topics/benchmark.md "Program census and turns") | `VICTORY_CORE=2` | fixed | all |
| `VICTORY_CORE2_TURNS` | unset | `<text>,...` | Core 2 leaves out, by turns, the calls of host pipelines whose shaders' containers hold a text (every text that matches; `xx:hex`, e.g. `pi:d3bf7d8d`, names a stage by its shader hash, C2TEX round 12): turn 0 of each round none, turn i text i; each benchmark segment starts a round; lines "core 2 turn n began" and (a turn later) "core 2 turn n ended" with calls a frame by text, all and left out, and the check; the panel's second line names the turn; `Run-Bench.ps1 -Shots` takes a shot in the middle of each turn (C2TEX round 11; docs/topics/benchmark.md "Program census and turns") | `VICTORY_CORE=2` | fixed | all |
| `VICTORY_CORE2_VIEWS_OF` | unset | `<text>,...` | Core 2 tells what the host pipelines holding a text (as `VICTORY_CORE2_TURNS`) read through their tables: each distinct texture or buffer once (layout field, flags, our swizzle, view, filled from title memory or on the card, whose), and every 5 s the line "core 2 views of named programs" (runlog `vo_*`; C2GEO round 11; docs/topics/benchmark.md "Program census and turns") | `VICTORY_CORE=2` | fixed | all |
| `VICTORY_CORE2_TURN_SECONDS` | `3` | seconds (0.5 or more), or `0` | A turn's length for `VICTORY_CORE2_TURNS`; `0`: a turn a benchmark segment that is not travel, the first leaving out nothing, its line at the segment's end, its shot named by it (with `<spot>/<phase>*n` every pass flies the same path: C2TEX round 12) | `VICTORY_CORE2_TURNS` | fixed | all |
| `VICTORY_CORE2_CABLES` | unset | `1`, or `<text>,...` | `1`: the `MSNC_VS_Cable` programs (else those whose non-pixel container holds a text): each distinct (stream, table) draw's vertices, every one its meshlets name, read at submission through title memory and the card's copies (at most 512 draws a 5 s window, spread over it); line "core 2 cable census" every 5 s (refusals by reason, height spans, vertices past the map, card copies differing, odd draws; runlog `cb_*`); "core 2 cables: a draw refused" (the first four of each reason, with the record's words); "core 2 cables: an odd draw" (100 m of height or a far vertex; once a stream) with the furthest vertex, its raw bytes through title memory and the card, the stream's field words and the vertex's writers (our newest unordered access view, copy, compute root view over it); "core 2 cables: a good stream's writers" (eight); each stream's first draw and odd streams' draws measured besides the sampling (C2GEO rounds 12-15; docs/topics/core2-read-set.md "Stretched geometry") | `VICTORY_CORE=2` | fixed | all |
| `VICTORY_CORE2_STRETCH` | unset | `1`, or `<text>,...` | `1`: the `MS_VS_Transform` mesh programs (else those whose container holds a text): each distinct (vertex stream, table) draw, up to 2,048 per 5 s, read at submission: the stream header's position box (scale and offset per axis, 0x60-0x7c), the object matrix (table at user SGPR 9, entry 0x80), the world extent they give, and whether the card's copy of header or matrix differs from title memory. Lines "core 2 stretch census" (5 s, the largest draw) and "core 2 stretch: a draw past its box" (C2GEO; docs/topics/core2-read-set.md "Stretched geometry") | `VICTORY_CORE=2` | fixed | all |
| `VICTORY_CORE2_SKIP_PROGRAMS_AFTER` | unset | `<file>` | Skip only once the file exists (made after the process started; a bare name is looked for in `VICTORY_RUN_DIR`), e.g. the trainer's `probe-view-0`: the waves freeze as they were | `VICTORY_CORE2_SKIP_PROGRAMS` | fixed | diagnostics |
| `VICTORY_CORE2_LEVELS_FOLLOW` | unset | — | `<hex title address>,...` with `VICTORY_CORE2_LEVELS=1`: those textures followed from the start (at most 8 in all) | `VICTORY_CORE2_LEVELS` | fixed | all |
| `VICTORY_CORE2_LEVERS` | `workers`: ours and the title's workers kept apart for the run (C2REC) | — | Where threads may run (C2Q; affinities only, never a priority). **Unset: `workers` (C2REC): every thread not the title's (ours, the runtime's, the driver's) is kept off the processors the title pins narrowly and their SMT siblings, and the title's threads other than the subrenders pinned only there go to the rest, again at every 5 s window** (runs core2rec2 and core2rec3, turns in one run: `R` as is 38.9 and 38.4, ours apart 39.5 and 39.9, workers 35.6 and 33.8); `apart`: ours apart alone (the default from C2Q3 to C2REC; run core2lev3: `R` 29.6-32.7 against 34.8-40.6 as is); `none` (or `0`): no lever, as before C2Q3. `turns` cycles every 10 s through as is, the runtime's background shader work off (`SetBackgroundProcessingMode`), every thread not the title's kept off the processors the title pins narrowly (masks of at most 6 processors, and their SMT siblings: 8-13 in run core2r), every title thread unpinned, and (C2Q3) only the five subrenders unpinned, judging the second 5 s window of each turn and saying each one's frame time so far on the threads line, with the render thread's own part of the frame `R` from the line "the title's frame split" (a lever that shortens `R` while the card's chain is longer shows half of that in the frame); `turns:apart,...`: as is and the levers named, by turns; `workers` (C2REC): ours apart, and the title's threads other than the subrenders that it pins only to the narrow processors and with a subrender (run core2ch2: two job workers of priority 2 on the subrenders' 8-12, busy 7.7 and 6.9 ms a frame) moved to the process's other processors, their masks back after (`turns:apart,workers` judges it against ours apart alone); `background`, `apart`, `unpinned`, `subrenders`, `workers` (a list): those for the whole run ([core2](../topics/core2.md) "Title threads and placement") | `VICTORY_CORE=2`, `VICTORY_CORE2_THREADS` (on); `VICTORY_D3D12_BACKGROUND=0` keeps the background work off in every turn | fixed, or own turns | all |
| `VICTORY_CORE2_MAPPED` | on | — | Core 2 makes a placed texture's host copy only from the first level whose title pages, and those of every smaller level, the card's mapping shows (the title streams levels by mapping their pages), and makes it again when a mapping under it changes (larger at once if a slot shows those levels, smaller after 1 s); `0`: the slots alone decide (run core2g: 6.9 GB of copies over pages mapped in part) | `VICTORY_CORE=2`; `VICTORY_CORE2_HELD` (on) | fixed | all |
| `VICTORY_CORE2_MEMORY_MAP` | off: a census for runs that measure (C2MM, 2026-12-02): it logs each allocation once and follows the title's pool allocator | — | `1`: core 2's memory map logs once each allocation and placement the title makes through our HLE and runtime ("core 2 memory map: +": its range and bytes, the API, the title's call site as Ghidra addresses, the console protection and what each processor sees, where it lies for core 2's card, whether the page sync watches, guards or covers it), points the title's pool allocator at ours to log its blocks too (`victory-hle`'s `titlepools`; also by default, for `VICTORY_CORE2_REACH_POOL`), and every 5 s writes the totals by kind and by class ("core 2 memory map", "core 2 memory map classes"), checked against the window's, core 2's heap's, the noted graphics memory's, the upload pool's and the HLE's own counts (a MISMATCH is a warning). Off: the regions are kept all the same (the pool's blocks aside) for the checks line's "GPU touches outside the arena" and the logs that name an address ([core2-memory-map](../topics/core2-memory-map.md)) | `VICTORY_CORE=2` | fixed | all |
| `VICTORY_CORE2_MID_PASS` | unset (none): run core2rs (`50` with the read set applied) gained (23.3 fps median, chain 45 ms) but dropped to 10-16 fps: the mid-frame pass, as long as the present's, ran into the next present and the present's pass waited for it; C2K's follow-up holds it to the frame (below); a run must confirm before it becomes the default (C2K, 2026-12-02) | — | Percents of the frame after a present (comma-separated, at most 4, e.g. `50` or `33,66`; the frame is the shortest of the last 8) at which core 2's sync thread, holding the frame's calls for its pass (`VICTORY_CORE2_ONE_PASS`), begins a pass with what the line holds, only if it can end before the next present: taken to cost the most of the last 4 mid-frame passes (sync and late work; before any, the last present's pass), it begins at its share or earlier at the latest start that ends a margin (4 % of the frame, at least 1.5 ms) before the next present; with the thread free only later, the frame has none (the timing line's "given up ... a frame"). It syncs and sends what the title submitted by then, so the card runs it while the title records the rest (run core2apart: the card idle ~28 ms of a 54 ms frame waiting for the frame's one pass), and the present's pass syncs and sends only what came after. The timing line says the passes begun mid-frame and by the present apart (ms to sync, pages, submissions) ([core2-sync](../topics/core2-sync.md) "Late work, the card-read set, mid-frame passes") | `VICTORY_CORE=2`; `VICTORY_CORE2_ONE_PASS` (on); best with `VICTORY_CORE2_LATE` (on) | fixed | all |
| `VICTORY_CORE2_ONE_PASS` | on | — | Core 2's sync thread holds the title's calls in its line until the title's present is there, and syncs the frame in one pass (run core2m: two passes a frame of ~30 ms, back to back, the pages the title rewrites at every frame read twice); a pass begins sooner when a title thread waits on the CPU for a fence whose signal the line holds (`SetEventOnCompletion` with or without an event, a thread looking at the fence's value again and again), when a signal such a wait asked for is put, when the line holds 256 submissions, or when the oldest call waited 1.5 frames (`VICTORY_CORE2_PASS_HOLD`). The timing line counts the passes by what began them. `0`: a pass whenever the line holds something, as before ([core2-sync](../topics/core2-sync.md) "What it costs and the levers") | `VICTORY_CORE=2`; `VICTORY_CORE2_SYNC_THREAD` (on) | A/B | all |
| `VICTORY_CORE2_PRE_PASS` | off | — | A pass before the present (C2CH): ms before it (e.g. `12`), or `turns` (12 ms, off and on by turns of 15 s; the split lines say `pre=`, `pre_judged=`; `runlog.py summary` prints "passes before the present by turn"). Begun once a frame that long before the next present as the median of the last 8 frames says, with or without submissions in the line: it syncs, sends what the line holds, and guards the hot pages once it has found them (the tail), so the present's pass diffs only the hot pages written since (they fault), the write watch's delta, the exact ranges told since and the textures over those; the tail's pages are opened again after the present pass's sends. Run core2ch3: of the pages a present's pass put, 383.5 of 2,131 sampled changed 10 ms or more before the next present and 43.5 later. Counted: passes before the present, the tail's pages skipped, faulted, opened, with a self-check ([core2-chain](../topics/core2-chain.md) "Passes before the present") | `VICTORY_CORE=2`; `VICTORY_CORE2_ONE_PASS` (on) | fixed, or own turns | all |
| `VICTORY_CORE2_PAGE_CHECK` | off: a check, it reads the arena's VRAM through the bus (C2RS: at most ~0.5 ms at the end of a pass, the rest at the next ones; before, one pass every 5 s read it all: 185-250 ms frames) | — | `1`: at the end of a page sync pass, every 5 s, ~64 random 64 KiB tiles (C2RS: and 16 of the card-read set's latest long ranges, counted apart) that show the card a page (the GPU-only window, other physical-page views, committed memory, the streaming CPU window) are read in title memory and in the arena page the card reads; a 4 KiB page that differs is read again a pass later: written meanwhile, put since, or still differing, named in the line "core 2 page check" (where it lies, how the page sync finds writes there, its class by the page's snapshot: the CPU wrote it and no pass put it, as last put, title zeros, no snapshot; its dwords: the card's zero where the title has data; for the GPU-only window whether the host's view shows another page) and followed while it stays so ([core2-sync](../topics/core2-sync.md) "Views outside the arena: the streaming CPU window"). C2PIC: also the pages of vertex buffers, index buffers and graphics root views bound at an address not bound for 300 frames, at the end of the sync of the pass that sends them, cut to the placed resource they start in (dwords by direction, the CPU-window view read-only or open, whether a list sent lately wrote the page on the card); line "core 2 page check, geometry bound fresh", runlog `pg_*` ([core2-read-set](../topics/core2-read-set.md) "The page check's geometry") | `VICTORY_CORE=2` | fixed | all |
| `VICTORY_CORE2_PASS_HOLD` | `100` | — | Milliseconds at most a call waits in core 2's line for its frame's pass (`VICTORY_CORE2_ONE_PASS`): the hold is 1.5 frames (from the presents), at least 4 ms and at most this, so a wait no hook sees (the title reading a fence's value straight from memory) or a stretch without presents (loading) costs that at most | `VICTORY_CORE=2`; `VICTORY_CORE2_ONE_PASS` (on) | fixed | all |
| `VICTORY_CORE2_PATCH_WAIT` | on | — | Core 2's indirect patch pass (mesh records made (X, 1, 1), dispatches in pieces) waits behind a barrier of its own for everything recorded before it that may have written the records and counts it reads; `0`: as before C2V2, behind the title's barrier alone, which is for its command processor (compute shading to indirect execution) and orders nothing before a compute pass: the pass ran beside the title's culling and read its counts before they were written, so no mesh the culling fed was drawn (test `core2::tests::meshes::records_the_title_wrote_just_before_run` fails with `0`) ([core2-recording](../topics/core2-recording.md) "Indirect") | `VICTORY_CORE=2` | fixed | all |
| `VICTORY_CORE2_PRESENT_THREAD` | on | — | Core 2's pictures are shown by a thread of ours (`core 2 present`, normal priority): the thread that sends waits only until the picture's copy is on the queue, not for the swap chain's `Present` (a flip, the frame latency). `0`: shown by the thread that sends, as before (the copy still goes to the queue without core 1's submission path) ([core2-sync](../topics/core2-sync.md) "Page sync") | `VICTORY_CORE=2`; `VICTORY_CORE2_SYNC_THREAD` (on) | fixed | all |
| `VICTORY_CORE2_REACH_POOL` | on (C2MM, 2026-12-02: runs core2mm1 and core2mm2 missed nothing with it) | — | `0` turns it off. On: the title's pool allocator is followed (as with `VICTORY_CORE2_MEMORY_MAP=1`) and core 2's card-read set takes the pool block around a root view's or a ray-tracing argument's address instead of the reservation that holds it (run core2rt1: every address it could not bound lay in the garlic pool, one 2.1 GiB reservation; run core2mm2: 7,902 unbounded ray-tracing addresses a run to 0, root views past any bound 29,580 to 89); an address in the title's general heap (the coherent pool at 0xd00000000) takes the block that begins there, by the heap's own size function (run core2mm2: the last 89, one draw a frame), still at most `VICTORY_CORE2_ROOT_REACH_MB` and `VICTORY_CORE2_RT_REACH_MB` ([core2-memory-map](../topics/core2-memory-map.md) "Inside the title's pools") | `VICTORY_CORE=2`; matters while `VICTORY_CORE2_READ_SET` is applied | fixed | all |
| `VICTORY_CORE2_READ_SET` | on (C2RS, 2026-12-02): each translation reports what its programs read beyond their records (`core2::Reach`, shader cache `core2-v3`): root views as far as their reads reach, or the allocation around the address (`VICTORY_CORE2_ROOT_REACH_MB`); a submission with a program that reads by an address it computes or loads, a root view with no bound, or a translation of no known reach has every CPU write put first (the set not applied at that pass; counted, timed and named in the line "core 2 card-read set"); walks of ray-tracing structures nothing builds are left to the set (`VICTORY_CORE2_WALKS_ALL`); with the builder on (`VICTORY_BVH_BUILDER=1`) its stages and the walks give the set what their arguments name (each root view's and root-constant title address: the allocation around it, `VICTORY_CORE2_RT_REACH_MB`, or a packed structure there; the buffers the builder's triangle descriptions name), and only one in write-watched memory with no bound has every write put first | — | `0`: measured only. On: core 2's page sync applies the card-read set: write-watched 4 KiB pages above 4 GiB the card was never given an address in (buffer views' records, root views, vertex and index buffers, indirect arguments and counts, copy sources, textures core 2 detiles, memory of ours the card reads by address) are not diffed (owed), their 2 MiB blocks not reset for them, and write-watched chunks holding no page of the set not asked; a page entering the set is diffed at the next pass whatever the write watch says, before that pass sends; pages owed are diffed when it stops being applied. Measured in every build (the timing line's "card-read set", the line "core 2 card-read set") ([core2-read-set](../topics/core2-read-set.md) "Reach from the translator") | `VICTORY_CORE=2`; the page check (`VICTORY_CORE2_PAGE_CHECK=1`) classes its pages apart | A/B | all |
| `VICTORY_CORE2_ROOT_REACH_MB` | `64` | — | C2RS: for a root view (root CBV, SRV, UAV) whose programs read it at offsets they compute (no bound in their translation, `core2::Reach`), core 2's card-read set takes the title allocation around its address when it is at most this many MiB (clipped to the address's 4 GiB unit, where W2's reads wrap); a larger one, or none known there, and the submission's pass puts every CPU write instead (counted in the line "core 2 card-read set"). `0`: always the pass that puts every write. Memory that is not write-watched needs neither (the set leaves only that out) ([core2-read-set](../topics/core2-read-set.md) "Reach from the translator") | `VICTORY_CORE=2`; matters while `VICTORY_CORE2_READ_SET` is applied | fixed | all |
| `VICTORY_CORE2_RT_REACH_MB` | `1024` | — | C2RS: with the ray-tracing structure builder running, core 2's card-read set takes, at each dispatch of a builder stage or a walk of the structures, the title allocation around every title address its arguments name (root views; root constants that are addresses, as core 1's `memory.rs` reads them) when it is write-watched and at most this many MiB; a packed structure there whole; and for the builder the buffers an array of triangle descriptions there names (their allocations, or their bytes). An argument in a larger write-watched allocation, or in write-watched memory of no allocation, has every CPU write put before its submission (counted in the line "core 2 card-read set": "ray tracing naming write-watched memory with no bound", with the programs). `0`: every such argument in write-watched memory has that pass ([core2-read-set](../topics/core2-read-set.md) "Ray tracing with the builder on") | `VICTORY_CORE=2`, `VICTORY_BVH_BUILDER=1`; matters while `VICTORY_CORE2_READ_SET` is applied | fixed | all |
| `VICTORY_CORE2_RT_RECENT` | on (C2V5, 2026-12-02): run core2rt3 spent 5.10 ms a frame of dispatches naming ray tracing's addresses again in every recording | — | `0`: core 2 gives the card-read set every address a builder stage or walk names once in every recording, as before. On: an address given in the last 64 frames by the same kind of program (builder or walk), with the set forgetting nothing since, is not given again (not upload memory, nor an address that held triangle descriptions); the reach census and the rt check count it once in that time ([core2-read-set](../topics/core2-read-set.md) "Ray tracing with the builder on") | `VICTORY_CORE=2`, `VICTORY_BVH_BUILDER=1` | fixed | all |
| `VICTORY_CORE2_WALKS_ALL` | off | — | `1`: core 2's card-read set does not leave the walks of ray-tracing structures to the set while nothing builds them: a submission with a program that walks a structure (reads nodes by address) has every CPU write put before it, as other programs that read by address. Off: such walks are counted ("walks of ray-tracing structures nothing builds") but need no such pass: with the builder off the structures' memory holds no structure anything made, whatever the CPU last wrote there | `VICTORY_CORE=2`; with `VICTORY_BVH_BUILDER=1` walks take what their arguments name instead (`VICTORY_CORE2_RT_REACH_MB`) | fixed | all |
| `VICTORY_CORE2_RESIDENT_MADE` | off | `1` | C2PACE round 25 (off since round 26: check36 freeze frame 1,509.6 ms against check33 1,481.1, the making paid the paging itself, views 267.2 ms against 253.7): host textures with memory of their own (not cut from a block) and depth twins are made resident (no `D3D12_HEAP_FLAG_CREATE_NOT_RESIDENT`, no `MakeResident` after, which waited on the CPU for the paging, ~226 µs each in check33's loading freeze); the wait until they are mapped (`VICTORY_WAIT_RESIDENT`'s copy on a queue of ours) stays, for twins too. The longest frame's mapping thread counts them (runlog `mf_made`, `mf_made_ms`, `mf_resident_ms`, `mf_mapped_ms`). off: as before ([core2-chain](../topics/core2-chain.md) "The loading screens") | `VICTORY_CORE=2`, `VICTORY_WAIT_RESIDENT` on | fixed | all |
| `VICTORY_CORE2_SAMPLE` | on | — | A thread of ours samples, every 2 ms in turn, the (at most 8) busiest threads of the last 5 s window: suspends one, takes its registers and the top 16 KiB of its stack (kernel calls only while it is suspended), resumes it; the thread lines then say the functions most samples were in, with the title function each was called from: the first title frame above it by unwinding the copy (C2Q3; before, the first word that looked like a return into the title, which stale words fooled: a job worker's idle wait read as "< title+0x4d9d9f0", the job queue's pop called just before it) (C2Q). `0`: no sampling | `VICTORY_CORE=2`, `VICTORY_CORE2_THREADS` (on) | fixed | all |
| `VICTORY_CORE2_SEAL` | on | — | Core 2's page sync holds a ring range (told by the title's bump when it is handed out, before it is written) while the title thread that was handed it has not called a core 2 list method since, puts it at every pass meanwhile (8 at most) and once more at the first pass after that call, so the submission that reads it finds what the thread wrote however many passes took the range before. `0`: the old way, put at the next pass and the one after, and again at the next submission: a range written after those (a thread stalled between the bump and its write) was never put while the ring is covered ([core2-sync](../topics/core2-sync.md) "Exact sources: covers, self-drain, seal, check") | `VICTORY_CORE=2`; the ring's hooks (`VICTORY_RING_HOOK`, on with core 2) | fixed | all |
| `VICTORY_CORE2_SUBMIT_THREAD` | on | — | Core 2's calls (lists sent, signals, waits, presents) are done by a thread of ours (`core 2 submit`, normal priority) in the order of the title's calls, while the sync thread syncs the next pass (at most one pass ahead). `0`: the sync thread does a pass's calls after its sync, before the next (run core2idred: a pass's sync 50-61 ms then its calls 38-53 ms) ([core2-sync](../topics/core2-sync.md) "Page sync") | `VICTORY_CORE=2`; `VICTORY_CORE2_SYNC_THREAD` (on) | fixed | all |
| `VICTORY_CORE2_SYNC_OVERLAP` | on | — | Core 2's page sync asks the write watch chunk by chunk on the sync thread while its workers already diff the pages each chunk named (the kernel answers one ask at a time whatever the threads: more threads asking were slower), then hands them the guards' and hot pages. `0`: everything asked, then diffed (run core2m: the write watch 8.6 ms a pass with the six workers idle, then the diffs 16.0 ms). Never with `VICTORY_CORE2_EXACT_CHECK=1` ([core2-sync](../topics/core2-sync.md) "What it costs and the levers") | `VICTORY_CORE=2`; off under `VICTORY_CORE2_EXACT_CHECK=1` | A/B | all |
| `VICTORY_CORE2_SYNC_PARTS` | `6` | — | Threads (the sync thread and up to 7 workers of its own, normal priority) a pass's page diffs and exact ranges are spread over; `1`-`8` (run core2idred had 4: diffs 22-24 ms over ~37,400 pages a pass; the diffs are bound by memory: 4 threads 12.3 ms, 8 threads 11.2 ms over 36,450 pages in the benchmark) | `VICTORY_CORE=2` | fixed | all |
| `VICTORY_CORE2_SYNC_THREAD` | on | — | Core 2's page sync and submissions are done by a thread of ours (`core 2 sync`, normal priority) in the order of the title's calls (`ExecuteCommandLists`, queue signals and waits, presents): one page sync for everything that came since its last pass, then the lists sent and the picture shown; a title thread waits only at a third present (or the 513th submission) the thread has not taken yet. `0`: synced and sent at each `ExecuteCommandLists` on the title's thread, as before (run core2g: 72-82 points a frame, 797-884 ms of page sync a frame) ([core2-sync](../topics/core2-sync.md) "Page sync") | `VICTORY_CORE=2` | fixed | all |
| `VICTORY_CORE2_TOKEN_FIRST` | on | — | The title's frame token (the signal right behind its present) goes on the host queue after the present's read-back textures are retiled and before the picture's copy is handed to the present thread, not after the submit thread's wait for that copy (run core2ch2: the sends part of the chain 2.9 ms, mean 4.6; the wait for the picture's copy 1.24 ms a frame). The title's next lists still follow the copy. The timing line counts "issued before its picture's copy" ([core2-chain](../topics/core2-chain.md) "Sends") | `VICTORY_CORE=2` | fixed | all |
| `VICTORY_CORE2_TYPED_TWINS` | on (C2GEO round 23, no run yet) | `0` | A typed buffer shader resource view off its element's alignment (check42: `R32G32B32_FLOAT` views of 624 bytes at ring positions 4 or 8 bytes past a multiple of 12, ~0.8 a frame, null before) is made over a slot of one CPU-visible ring of its own bytes, copied from title memory when made and at every pass for the 512 made last (`core2/twins.rs`); line "core 2 typed views". `0`: such views stay null and read zeros ([picture-faults](../topics/picture-faults.md) "Stretched draws over the picture") | `VICTORY_CORE=2` | fixed | all |
| `VICTORY_CORE2_UPLOAD_HOLD` | on | `0` | Core 2 keeps the upload memory a title list handed out (`AllocateFromCommandAllocatorX`: the BVH builder's triangle and instance descriptions) when the title resets the list while a submission of it is still in the air, until that submission has run; on the console that memory lives with the list's allocator. On by default since core2rq18 (agreement 94-98 % to 99.5-99.96 %). `0`: let go at the reset, as before, and the next list's hand-out can write over what the earlier list's dispatches read before they run. The line "core 2 lists' uploads at the title's reset" counts both (C2RT round 17) ([core2-recording](../topics/core2-recording.md) "Lists' uploads") | `VICTORY_CORE=2` | fixed | all |
| `VICTORY_CORE2_TAKE_ALONG` | on | — | Once core 2's sync thread has synced a pass, the signals, waits and releases at the front of its line (put while the pass synced, after its last call and before any call that needs a sync) go with the pass, in their order behind it. The title paces its frames on the present's fence: its submission thread calls `PresentX` and then signals the direct queue's fence, and at its next present the render thread waits for that value by reading the fence's memory (`Sleep(0)` loop at title+0x4fb0c27, no hook sees it); the present begins the pass at once, and a signal put a moment after the take waited behind the next frame's submissions for the next present, a whole pass more of the render thread's spin. The timing line says how many calls a frame went along, and how long the present's signal took from its present to being set. `0`: left in the line, as before (test `core2::tests::sync_thread::the_signal_behind_a_present_goes_with_its_pass` fails with `0`) ([core2](../topics/core2.md) "Frame model") | `VICTORY_CORE=2`; `VICTORY_CORE2_SYNC_THREAD` (on) | A/B | all |
| `VICTORY_CORE2_THREADS` | on | — | Core 2 accounts for every thread of the process: a line every 5 s (C2Q) with each thread's processor time (its cycle count), what it is (the title's, by the entry its `CreateThread` names; ours; the driver's), its affinity and priority, ours on it by kind (list calls, views, record copies, calls put in the sync thread's line, guard faults) and its waits by kind (the title's `WaitForSingleObject(Ex)`, `WaitForMultipleObjects`, `Sleep`, contended critical sections and SRW locks, fence events, with the call sites of long waits), and a verdict: one title thread busy for the frame (its work bounds it) or none (the frame waits, and on what); with them (C2Q3) "the title's frame split" (from core 2's line: the render thread's own part `R`, its wait for the frame before `s`, the card's chain `C`, medians and means) and "one frame laid out" (the frame nearest the median: the render thread's waits of 0.2 ms or more in order with their wakers, the token's set, the subrenders' bursts, the main thread's waits). Wraps those title imports and `CreateThread`; `0`: nothing wrapped, no line ([core2](../topics/core2.md) "Title threads and placement") | `VICTORY_CORE=2` | fixed | all |
| `VICTORY_CORE2_WATCH` | off | — | `<w>x<h>f<format>,...` (DXGI format numbers): core 2 logs what happens to each texture of those kinds, its first 12 events by title address, at most 256 lines (`core 2 watch:`): a view of it made, tracked (its swizzle) or not detiled on the card and why (never filled), marked by its bytes changing (CPU, mapping, copy) or by shaders' buffer writes, kept for a partial change, written by the card, detiled from the arena, a copy into it dropped, written through an unordered access texture view. C2V5: `64x320f41`, the hair's strand widths (table 0, dword 232 of `VS_HairStrandGeometry`), all zero in core 2 before C2V5d. Also the line "core 2 watched textures" every 5 s: the events a frame; copies into them from memory judged at recording, sending and once run (the card's bytes as the CPU's, DIFFERING at sending, CHANGED while they ran), their bytes read as floats; detiles from the arena; draws reading their views by what the view's slot shows then ([core2-textures](../topics/core2-textures.md) "Picture faults") | `VICTORY_CORE=2` | fixed | all |
| `VICTORY_CORE2_WATCH_PROGRAMS` | unset | — | `<hash prefix>,...` with `VICTORY_CORE2_WATCH`: only draws of pipelines one of whose shaders' hashes starts with one of them are looked at for the watched textures' views (unset: every draw, ~700 ms a frame in core2rt4; `2d0cace65bc05bb2`, the hair, costs a few) (C2PIC) | `VICTORY_CORE2_WATCH` | fixed | all |
| `VICTORY_CORE2_PIPE_CHECK` | `0` | — | `<n>`: every nth pipeline change a core 2 recorder serves from its pipeline cache is checked against a fresh look-up of the title pipeline for the bound targets; the recording line adds "found ones checked against a fresh look-up: ... the same, ... ANOTHER, ... none now" and the first 8 others are warned ("core 2 pipeline check") (C2PIC) | — | fixed | all |
| `VICTORY_CORE2_WATCH_CHUNK` | `32` | — | MiB: core 2's page sync asks the write watch, and makes memory cold or hot (`VICTORY_CORE2_COLD`), in chunks of this size, so a written page keeps only its chunk asked; `0`: whole watched ranges, as before (run core2idred: 4.16 GB asked a pass, 10.5-12.1 ms, with 11 of 16 ranges cold) | `VICTORY_CORE=2` | fixed | all |
| `VICTORY_CORE2_WATCH_PIN` | on | — | Core 2's page sync keeps a write-watched 4 KiB page named at two passes in a row written: its written bit is not reset and it is diffed at every pass (with `VICTORY_CORE2_DIFF_HASH`, a page rewritten the same costs a read and a hash), until 16 passes in a row put nothing from it. A chunk is then asked without the reset, and only the 2 MiB blocks that hold a written page not kept are asked again with it: a reset flushes the address translations of every processor running a title thread and waits for them (beside 12 busy threads 33,000 written pages cost 15.5 ms with the reset, 3.0 without; run core2m: 8.6 ms a pass). `0`: every written page reset at every pass, as before ([core2-sync](../topics/core2-sync.md) "What it costs and the levers") | `VICTORY_CORE=2` | A/B | all |
| `VICTORY_CUT_WAITS` | on | — | A list is cut at its waits for memory values and run part by part, as on the console; `0`: off | `VICTORY_QUEUE_WAIT` and `VICTORY_SPLIT_WAITS` (both on) | fixed | all |
| `VICTORY_CUT_WRITES` | off: no measured gain on record | — | `1`: a list is also cut into host lists at its writes of memory values, not only at its waits, so a write lands where the console would make it | `VICTORY_CUT_WAITS` | fixed | all |
| `VICTORY_DECLARE_ONCE` | on | — | What a list's shaders write is declared once until the list next writes title memory; `0`: at every dispatch | — | fixed | all |
| `VICTORY_FANOUT_JOIN` | off: no gain (run ab1) | — | `1`: a flush's fills, textures due and refreshes go out over the wide threads as one fan-out (no gain in run ab1). See [One fan-out](#what-is-different-from-the-base) | The wide refreshes (`VICTORY_WIDE_REFRESH`) | A/B | all |
| `VICTORY_FAST_CORES` | `2` | — | Which of our threads ask Windows for the fast cores: `0` none, `1` the threads a frame waits for, `2` and those they share work with, `3` the rest too | — | fixed | all |
| `VICTORY_FILL_TITLE` | off: no measured gain on record | — | `1`: a small fill or title-buffer copy does not wait for flights when the title wrote the memory since; `2`: only for the second reason in `host.rs` | — | A/B | all |
| `VICTORY_INDIRECT_BATCH` | `1` | `2` | Indirect executions of one record clamped in batches: `1`, `2` the batched clamp of the launcher, `0` each on its own | — | fixed | all |
| `VICTORY_INDIRECT_CARD_BUDGET` | on | — | A list's indirect-work budget lives in the card's memory; `0`: in memory the CPU maps | — | fixed | all |
| `VICTORY_INDIRECT_PIECES` | on (not on AMD) | — | Dispatches of more than 65,535 groups along X run in pieces; `0`: cut at 65,535. See [The band](../topics/shaders.md) | A card that runs at most 65,535 groups along X (not AMD) | A/B | all |
| `VICTORY_INDIRECT_REST` | off: one oversized record would leave every later draw empty | — | `1`: a record that does not fit what is left of its list's budget takes the rest, so later records run empty | — | fixed | all |
| `VICTORY_INDIRECT_WIDE` | on | — | On AMD cards, indirect dispatches up to 2^20 groups along X run whole; `0`: 65,535 | An AMD card (elsewhere dispatches stop at 65,535) | fixed | all |
| `VICTORY_INDIRECT_WINDOW` | off in code; on through the launcher | `1` | Indirect draws reading record after record of one argument buffer are clamped a window at a time | — | fixed | all |
| `VICTORY_JOIN_COPIES` | off in code; on through the launcher | `1` | A title buffer copy that continues the one before it in its list becomes one step with it | — | fixed | all |
| `VICTORY_JOIN_LISTS` | `48` | — | The most lists the line's thread gives the host as one submission when it joins parts (`VICTORY_JOIN_PARTS`) | `VICTORY_JOIN_PARTS` over 1 | fixed | all |
| `VICTORY_JOIN_LISTS_ON` | as `VICTORY_JOIN_LISTS` | — | With `VICTORY_AB` naming `VICTORY_JOIN_PARTS`: the most lists joined in its on phases | `VICTORY_AB` naming `VICTORY_JOIN_PARTS` | fixed | diagnostics |
| `VICTORY_JOIN_PARTS` | `1` | `8` | How many parts of the title's submissions (cut at their memory-value waits) the line's thread gives the host as one, fewer submissions at the cost of waiting for the last part | Turns on `VICTORY_REFRESH_FRONT`, which it needs | A/B (`_ON` against `_OFF`) | all |
| `VICTORY_JOIN_PARTS_OFF` | `1` | — | With `VICTORY_AB` naming `VICTORY_JOIN_PARTS`: parts joined in its off phases, so two limits above 1 can be compared | `VICTORY_AB` naming `VICTORY_JOIN_PARTS` | fixed | diagnostics |
| `VICTORY_JOIN_PARTS_ON` | `8` | — | With `VICTORY_AB` naming `VICTORY_JOIN_PARTS`: parts joined in its on phases | `VICTORY_AB` naming `VICTORY_JOIN_PARTS` | fixed | diagnostics |
| `VICTORY_LANE_CORE` | off: no measured gain on record | — | `1`: the submitting thread, the one a frame waits for, gets a fast core to itself (nothing else of ours on that core's two threads) | — | A/B | all |
| `VICTORY_LATE_WAIT` | `3` with the relay (the default), else `0` | — | Submissions go to the card without a wait for each: stages `1`, `2` (exact), `3`; `0` off. Off with `VICTORY_GPU_TIMING` | Off with `VICTORY_GPU_TIMING` set (in any build); `0` also turns the relay off | fixed | all |
| `VICTORY_LATE_WAIT_LISTS` | `256` | — | The most host lists in the air before the flights are settled (the CPU waits for the card); `128` was the old value, which stopped the submitting thread twice a frame | Late waits (`VICTORY_LATE_WAIT`, on with the relay) | fixed | all |
| `VICTORY_LATE_WAIT_WRITES` | on | — | A submission with bottom-of-pipe writes may fly; `0`: settled as soon as sent | Late waits; `0` holds the two stages' next prepare until the submission landed | fixed | all |
| `VICTORY_LAZY_PRELUDE` | on | — | A host list's prelude (texture transitions, twin copies) is made only when it needs one; `0`: always | — | fixed | all |
| `VICTORY_LIST_LOW` | off: no measured gain on record | — | `1`: the list threads run below normal priority, so that with every hardware thread busy the threads a frame waits for run first (lowering only) | `VICTORY_THIN` (the list threads) | A/B | all |
| `VICTORY_LIST_POOL` | on | — | Host command lists that have run are reset and used again; `0`: each is made new and thrown away | — | fixed | all |
| `VICTORY_PLACED_ORDER` | off: only its tests behind it | — | `1`: a copy at its place is in the way only of card work that stands behind it in the lists | `VICTORY_COPIES_IN_PLACE` | A/B | all |
| `VICTORY_PLACED_READERS` | on | — | A copy at its place waits only for readers of what it writes; `0`: counts readers ahead of it too | `VICTORY_COPIES_IN_PLACE` | fixed | all |
| `VICTORY_QUEUE_WAIT` | on | — | Queues wait for the fences the title signals, as on the console; `0`: every submission runs when it is made | — | fixed | all |
| `VICTORY_RELAY` | `2` | `2` | The relay (flights in the air, what shaders wrote landed by a thread of ours): `2` its second stage, `1` the first, `0` off | Late waits (`VICTORY_LATE_WAIT` not `0`); off with `VICTORY_KEEP_SNAPSHOTS=1`. Needed by the two stages, `VICTORY_ASYNC_SUBMIT`, `VICTORY_CARD_STEPS`, `VICTORY_LAND_CARD` | fixed | all |
| `VICTORY_RELAY_COPY` | off in code; on through the launcher | `1` | The pieces the relay fetches from the card's memory come over the card's copy queue, not the drawing queue | The relay | fixed | all |
| `VICTORY_SCRATCH_POOL` | on | — | Lists share their 4 MiB scratch chunks, given back at reset; `0`: a list keeps every chunk it ever took | — | fixed | all |
| `VICTORY_SPLIT_WAITS` | on | — | A submission is held list by list behind its waits for memory values; `0`: whole | Needed by `VICTORY_CUT_WAITS` | fixed | all |
| `VICTORY_SUBMIT_DEPTH` | `64` | — | How many submissions may wait in the line when the title's submit call returns (64: about two frames) | — | fixed | all |
| `VICTORY_SUBMIT_FRAMES` | `1` | — | How many presents may wait in the line when a present call returns: `1` the frame before is sent, `0` both are | — | A/B (`_ON` against the value) | all |
| `VICTORY_SUBMIT_FRAMES_ON` | `2` | — | With `VICTORY_AB` naming `VICTORY_SUBMIT_FRAMES`: its value in the on phases | `VICTORY_AB` naming `VICTORY_SUBMIT_FRAMES` | fixed | diagnostics |
| `VICTORY_SUBMIT_STAGES` | on | — | The submission in two stages (prepared on the line's thread, sent by `victory-send`); `0`: in one. See [The submission in two stages](../topics/core1-submit.md) | The relay, `VICTORY_SEND_OWN` and `VICTORY_ASYNC_SUBMIT` (on through `VICTORY_THIN`) | A/B | all |
| `VICTORY_SUBMIT_STAGES_DEPTH` | `2` | — | How many prepared submissions may wait in the FIFO for the send thread, 1 to 4; the line's thread waits for room past it | `VICTORY_SUBMIT_STAGES` | fixed | all |
| `VICTORY_SUBMIT_STAGES_GATE` | `order` | — | The take gate: `order`, `copy` (waits before every claimed copy), `all` (one gate) | `VICTORY_SUBMIT_STAGES` | fixed | all |
| `VICTORY_THIN` | off in code; on through the launcher | `1` | List calls are only written down on the title's threads and translated by list threads of ours (turns on the line of submissions, `VICTORY_ASYNC_SUBMIT`) | Turns on the line of submissions (`VICTORY_ASYNC_SUBMIT`), which needs the relay and cut waits | fixed | all |
| `VICTORY_THIN_FEWER` | off: no measured gain on record | — | `1`: only `VICTORY_THIN_FEWER_N` of the list threads take work, leaving the processor's other threads to those a frame waits for (the processor is saturated in play) | `VICTORY_THIN` | A/B | all |
| `VICTORY_THIN_FEWER_N` | `6` | — | How many list threads take work with `VICTORY_THIN_FEWER` (1 to 32; 6 of the default count) | `VICTORY_THIN_FEWER` | fixed | all |
| `VICTORY_THIN_THREADS` | a third of the logical processors | — | How many list threads translate the title's recorded list calls (1 to 32) | `VICTORY_THIN` | fixed | all |
| `VICTORY_WAIT_ASK` | off: the older behaviour, slower | — | `1`: Windows is asked whether a wait's memory is committed first, as before | — | fixed | all |
| `VICTORY_WAIT_FORCE` | on | — | A present runs what queues still hold; `0` keeps waits held across presents (a wait nothing meets then stops the title) | — | fixed | all |

### Memory and copies

| Switch | Default | Launcher | What it does | Needs, conflicts | In a run | Builds |
| --- | --- | --- | --- | --- | --- | --- |
| `VICTORY_ALIAS_COPY` | on | — | A texture made for a view the title placed in memory takes the bytes of the title texture of the same shape the host writes in that memory; `0`: off | — | fixed | all |
| `VICTORY_ASK_EARLY` | off: no gain (run cpu-2) | — | `<ms>`: a thread asks about memory found written between a submission's askings, every so many ms (no gain in run cpu-2) | — | fixed | all |
| `VICTORY_ASK_LEAN` | off: no gain (run abLean) | — | `1`: an asking about guarded view memory takes two locks fewer (no gain in run abLean). See [Lean askings](#what-is-different-from-the-base) | Guarded view memory (the guards, `VICTORY_SAFE_COPY`) | A/B | all |
| `VICTORY_ASK_ONCE` | on | — | Askings about written memory once per submission, not per range; `0`: per range | — | fixed | all |
| `VICTORY_CARD_ALL` | off: no measured gain on record | — | `1`: every title buffer's host copy gets a side in the card's memory however small, so the card never reads one over the bus while a refresh writes it | — | fixed | all |
| `VICTORY_CARD_BUFFERS` | on | — | Host copies of big title buffers live in the card's memory; `0`: all in the PC's memory. Read when a copy is made | — | fixed | all |
| `VICTORY_CARD_BUFFERS_MB` | scaled to the card's memory | — | The most MB of title-buffer copies kept in the card's memory (the rest stay in the PC's); by default scaled to the card's local memory | `VICTORY_CARD_BUFFERS` | fixed | all |
| `VICTORY_CARD_BUFFERS_MIN_KB` | unset (`VICTORY_CARD_BUFFERS_MIN_MB`) | `64` | The smallest title buffer, in KiB, whose copy goes to the card's memory (64: every title buffer) | `VICTORY_CARD_BUFFERS`; overrides `VICTORY_CARD_BUFFERS_MIN_MB` | fixed | all |
| `VICTORY_CARD_BUFFERS_MIN_MB` | scaled to the card's memory | — | The smallest title buffer, in MiB, whose host copy goes to the card's memory; smaller ones stay in the PC's memory, read over the bus | `VICTORY_CARD_BUFFERS`; `VICTORY_CARD_BUFFERS_MIN_KB` overrides it | fixed | all |
| `VICTORY_CARD_BUFFERS_ONE_MB` | unset: a probe of zero-copy, a loss (card +7 to +10 ms, run gp-p1) | — | Probe: `<n>` title buffers over n MiB keep their copy in PC memory (what zero-copy would cost the card) | — | fixed | all |
| `VICTORY_CARD_HASH_LEN` | on | — | The card's hashes cover only the title buffer's own bytes (rounded to 16); `0`: the whole 64 KiB-rounded copy | `VICTORY_CARD_BUFFERS` | fixed | all |
| `VICTORY_CARD_PENDING` | on | — | Before a submission only the copies in card memory written since are looked at; `0`: all ~3,400 | `VICTORY_CARD_BUFFERS`. Off (`0`) makes the two stages' take gate wait whole | A/B | all |
| `VICTORY_CARD_REHASH_RUNS` | off in code; on through the launcher | `1` | Pieces hashed again after sends to a card copy are hashed in runs of touching pieces, once each, not a pass per range | `VICTORY_CARD_BUFFERS` | fixed | all |
| `VICTORY_CARD_ROOM_FOR_BUFFERS` | on | — | The texture queue leaves card room for title-buffer copies not made yet; `0`: off | — | fixed | all |
| `VICTORY_CARD_ROOM_FOR_TARGETS_MB` | `3072` | — | MB of card memory the texture queue leaves for render targets and host copies not made yet; `0`: none | — | fixed | all |
| `VICTORY_CARD_WINDOWS_MB` | `0`: none; no measured gain on record | — | The most MB of windows outside buffers whose copies go to the card's memory | — | fixed | all |
| `VICTORY_CLZERO_ASK` | off: the older behaviour, slower (2-9 ms a query) | — | `1`: what Windows said about memory is asked again at every emulated `clzero` instead of remembered per thread | — | fixed | all |
| `VICTORY_COMMITTED_QUERY` | off: the older behaviour, slower (8.8 ms a question) | — | `1`: whether memory is committed is asked of `VirtualQuery`, as before (slow in big blocks) | — | fixed | all |
| `VICTORY_COPIES_IN_PLACE` | on | — | The title's buffer copies run on the card at their place in the list; `0`: all at submission on the CPU | — | fixed | all |
| `VICTORY_COPY_ASK` | off: the older behaviour, slower (a seventh of the submitting thread, run 60) | — | `1`: Windows is asked whether a copy's title destination is mapped before it is copied (slow) | — | fixed | all |
| `VICTORY_COPY_BESIDE` | off: no measured gain on record | — | `1`: the title's `memcpy`, `memmove` and `memset` are ours and put bytes into guarded blocks beside the guards | — | A/B | all |
| `VICTORY_COPY_COMPARE` | `1` | — | Pages written whole are compared 4 KiB at a time and only differing ones copied; `2` also sends only differing pages to card copies; `count` counts only; `0`: off. See [Copy less](../topics/core1-memory.md) | Level 2 needs `VICTORY_CARD_BUFFERS`; with `VICTORY_AB` naming it, it turns between 2 and 0 | A/B (2 against 0) | all (`count`: diagnostics) |
| `VICTORY_COPY_COMPARE_KEEP` | unset | — | `address+length,...` (hex): title ranges whose differing and alike pages level 2 always sends, for buffers the card writes where nothing declared it (run upcheck1: `0xe87710000+0x1800000`) | `VICTORY_COPY_COMPARE=2` | fixed | all |
| `VICTORY_DIRECT_WRITES` | on | — | Title memory is written with `NtWriteVirtualMemory`, not `WriteProcessMemory` (which asks about the pages first); `0`: as before | — | fixed | all |
| `VICTORY_DSTORAGE_HALF` | off: the older behaviour (as DirectStorage on the PC) | — | `1`: a streaming queue submits itself once half of it is enqueued, as DirectStorage on the PC does | — | fixed | all |
| `VICTORY_DSTORAGE_IO` | `handles` | — | How streaming reads files: `one` handle, `handles` (one a worker), `overlapped`, `direct` (past the file cache) | — | fixed | all |
| `VICTORY_DSTORAGE_RETRIES` | `12` | — | Times a streaming request is tried again (about 1.5 s in all) before it fails | — | fixed | all |
| `VICTORY_DSTORAGE_STAGING_MB` | `256` | — | MiB of staging memory our streaming workers have, so that several-MB chunks of the title's archives do not starve the other workers | — | fixed | all |
| `VICTORY_EXACT_BACK` | on | — | What shaders wrote goes into title memory run by run; `0`: the whole stretch from the first changed byte to the last | Needed by `VICTORY_LAND` | fixed | all |
| `VICTORY_FETCH_CHECK` | off: not measured (what the hashes cost, how often a piece is caught) | — | `1`: pieces a landing fetched are hashed again to catch ones torn by a write in between | The relay (landing what shaders wrote) | fixed | all |
| `VICTORY_FULL_CARD_PASS` | on | — | On a full card, the pass over textures picked by index holds back slots that need a new host copy (looked at again ~4 s later); `0`: as before | — | fixed | all |
| `VICTORY_GUARD_ASK` | off: the older behaviour, slower (0.6 ms a question) | — | `1`: Windows is asked whether a range is a view even when the guards know it already | — | fixed | all |
| `VICTORY_GUARD_HOLES` | on | — | A range starting in an unmapped block of a placeholder counts as view memory, decided by its first pages that are there; `0`: off | — | fixed | all |
| `VICTORY_GUARD_REST` | `3000` | — | Microseconds a block the title just opened by a write is left open by those that take it; `0`: not at all | The guards (`VICTORY_SAFE_COPY`) | A/B | all |
| `VICTORY_GUARD_STRIPES` | on | — | Faults and refreshes take a shared lock and the stripes of their blocks; `0`: the one lock. See [Guards without the one lock](../topics/core1-memory.md) | The guards (`VICTORY_SAFE_COPY`). Needed by `VICTORY_WINDOW_REFRESH` | A/B | all |
| `VICTORY_HOT_PAGES` | off: a loss on Windows, +10.6 ms a frame (run perfab2) | — | `1`: guarded blocks the title writes every frame are left writable (slower on Windows, +10.6 ms a frame); `2` also skips askings that must be refused | The guards (`VICTORY_SAFE_COPY`); with `VICTORY_PULL`, see `VICTORY_PULL_HOT` | A/B | all |
| `VICTORY_INPLACE` | `0`: off; zero-copy title memory failed here (docs/history/core1.md "2026-11-29 Zero-copy title memory measured") | — | Title memory opened in place instead of copied: `1` windows in private memory committed whole, `2` title buffers too | — | fixed | all |
| `VICTORY_INPLACE_MB` | `4096` | — | The most MB of title memory opened in place at once (opening locks its pages into the PC's memory) | `VICTORY_INPLACE` | fixed | all |
| `VICTORY_KEEP_FREED` | on | — | Memory the card was given stays with it while there is room; `0`: given back at once | — | fixed | all |
| `VICTORY_KEEP_SNAPSHOTS` | off: turns the relay off; ran the PC out of memory at 768 MB (run 80) | — | `1`: a copy's snapshot is kept between submissions and only changed pieces taken again | Turns the relay off | fixed | all |
| `VICTORY_KEEP_SNAPSHOTS_MB` | `256` | — | The most MB of snapshots kept with `VICTORY_KEEP_SNAPSHOTS` (all of it resident PC memory) | `VICTORY_KEEP_SNAPSHOTS` | fixed | all |
| `VICTORY_KERNEL_LEAN` | off: no gain (run abAC) | — | `1`: the kernel is asked fewer, larger questions (turns on `VICTORY_LEAN_SPLIT`; no gain in run abAC). See [Asking the kernel less](#what-is-different-from-the-base) | Turns on `VICTORY_LEAN_SPLIT` unless that is set itself | A/B | all |
| `VICTORY_KNOWN_HOLES` | on | — | Placeholders are known for what they are, not looked at at every asking; `0`: as before | `VICTORY_LIGHT_REFRESH` | fixed | all |
| `VICTORY_LAND` | on | — | What shaders wrote is landed into title memory piece by piece (needs exact back); `0`: as before | `VICTORY_SAFE_COPY` and `VICTORY_EXACT_BACK` | fixed | all |
| `VICTORY_LAND_ANYTIME` | on | — | A piece is put through a view of ours while the runtime changes a mapping; `0`: through the title's address | — | fixed | all |
| `VICTORY_LAND_BESIDE` | on | — | Views of the title's pages are written through one of ours; `0`: through the title's | — | fixed | all |
| `VICTORY_LAND_CARD` | off: a small gain, a cost on the card (run landab2) | — | `1`: what shaders wrote over the title's physical pages is merged into title memory on the card (needs `VICTORY_PULL=1`). See [What shaders wrote lands on the card](../topics/core1-memory.md) | `VICTORY_PULL=1`, `VICTORY_CARD_BUFFERS` and the relay | fixed | all |
| `VICTORY_LAND_CARD_USE` | on with `VICTORY_LAND_CARD=1` | — | Whether flights are landed on the card now (the merge pass) or on the CPU by the relay, as before; it changes only with nothing in the air | `VICTORY_LAND_CARD=1` | A/B | all |
| `VICTORY_LAND_ECHO` | on | — | A refresh that finds only what a landing put there sends nothing up; `0`: copies and sends it | — | A/B | all |
| `VICTORY_LAND_SKIP` | off: not measured (counted either way) | — | `1`: pieces an earlier fetch holds as they are now are left out (counted either way) | — | fixed | all |
| `VICTORY_LAND_TAKEN` | on | — | A copy a landing went through counts as up to date with it; `0`: the next refresh copies and sends the 64 KiB again | — | fixed | all |
| `VICTORY_LAND_THREADS` | a quarter of the logical processors, 1 to 4 | — | Threads that put what shaders wrote into title memory, the relay's own counted | The relay | fixed | all |
| `VICTORY_LEAN_SPLIT` | as `VICTORY_KERNEL_LEAN` | — | `1`: a submission's run of ranges is cut where the reservations end, one asking each | Turned on by `VICTORY_KERNEL_LEAN`; its own value wins | A/B | all |
| `VICTORY_LIGHT_REFRESH` | on | — | Refreshes of host copies go the light way (unwritten view memory known by its bits, unchanged copies told before a thread wakes); `0`: as before | — | fixed | all |
| `VICTORY_MAPPED_BY_PAGE` | off: no measured gain on record | — | `1`: whether a texture's memory is mapped is decided by whole pages, without walking the views | — | fixed | all |
| `VICTORY_MAPPED_BY_VIEWS` | on | — | Whether a streamed texture's pages are there is read from the runtime's views; `0`: Windows is asked | — | fixed | all |
| `VICTORY_MAP_LEAN` | on | — | A mapping change asks Windows only for what it needs (no split or commit already done); `0`: both every time | — | fixed | all |
| `VICTORY_MAP_THREADS` | `8` | `1` | Threads that map the title's streamed pages, 1 to 32; `auto` by how much there is to map | — | A/B | all |
| `VICTORY_MEMORY_CARD_MB` | `4096` | — | The most MB of title memory read by address (by the ray-tracing programs) kept in the card's memory; past it the side shaders see lies in the PC's memory | Title memory read by address (`VICTORY_BVH_BUILDER`) | fixed | all |
| `VICTORY_OPEN_ONE_VIEW` | on | — | A write fault opens only the view written, the page's others stay read-only; `0`: opens them all | — | A/B | all |
| `VICTORY_PAGE_PARTS` | on | — | The 4 KiB parts of a page the kernel names are kept and copied; `0`: the 64 KiB page | — | fixed | all |
| `VICTORY_PAGE_WRITES` | built-in | — | What is done with a write the guards do not see (bits: open blocks, placed textures); `0` nothing, `1` all | — | fixed | all |
| `VICTORY_PATCH_CLZERO` | on | — | A `clzero` loop is replaced the first time it faults by the same loop with plain stores; `0`: emulated every time | — | fixed | all |
| `VICTORY_PATCH_WAITS` | on | — | `monitorx` and `mwaitx` are replaced in the title's code the first time they fault; `0`: emulated every time | — | fixed | all |
| `VICTORY_PICKED_WRITES` | `0`: off; no measured gain on record | — | Writes found through textures picked by index: `1` declared, `2` landed too | — | fixed | all |
| `VICTORY_POOL_SMALL` | off: suspected in two device losses (runs steps-ab2, start-3) | — | `1`: textures of 64 KiB and less placed at 4 KiB multiples in their block | — | A/B | all |
| `VICTORY_PORT_CONSTANTS` | off: a loss, the card 28 to 215 ms a frame (run port1run2) | — | `1`: renderer port 1, the title's 32-bit graphics heap opened in place (a loss: card 28 to 215 ms). See [Renderer port #1](../history/core1.md) | — | fixed | all |
| `VICTORY_PULL` | off: it works, no gain (runs pullab1, pullhot1) | — | `1`: the card reads title memory itself (copy engine from host heaps over the title's sections; no frame gain, run pullab1). See [The card reads title memory itself](../topics/core1-memory.md) | Committed sections from the host; needed by `VICTORY_LAND_CARD` | fixed | all |
| `VICTORY_PULL_HOT` | on | — | With `VICTORY_HOT_PAGES` and pulls: a hot block is left open only where every other view of its page is pulled; `0` as without pulls | `VICTORY_PULL=1` and `VICTORY_HOT_PAGES` | fixed | all |
| `VICTORY_PULL_PROBATION` | `8` | — | Frames a page must be a pull candidate without writes of ours or declared shader writes before it is pulled | `VICTORY_PULL=1` | fixed | all |
| `VICTORY_PULL_USE` | on with `VICTORY_PULL=1` | — | Whether refreshes pull title pages with the card's copy engine or copy them on the CPU, now | `VICTORY_PULL=1` | A/B | all |
| `VICTORY_QUERY_CACHE` | off: spares only 7-16 questions a frame on Windows | — | `1`: questions about views and placeholders' holes answered from what the runtime told. See [Asking the kernel less](#what-is-different-from-the-base) | — | A/B | all |
| `VICTORY_QUICK_FIND` | on | — | The last answers of the lookup of host copies by address are kept, by a hash of the ask (the same buffers are asked about draw after draw, from five threads); `0`: every ask goes through the map's lock | — | A/B | all |
| `VICTORY_REFRESH_AHEAD` | on | — | Copies a submission's shaders write are brought up to date together on several threads ahead of its steps; `0`: each before its step | `VICTORY_WIDE_REFRESH` and `VICTORY_LIGHT_REFRESH` | fixed | all |
| `VICTORY_REFRESH_FRONT` | off: no gain on its own (run submit-1); on with `VICTORY_JOIN_PARTS` over 1 | on (through `VICTORY_JOIN_PARTS=8`) | `1`: everything a submission refreshes is brought up to date in one go ahead of its steps | `VICTORY_REFRESH_AHEAD`; on whenever `VICTORY_JOIN_PARTS` is over 1 | fixed | all |
| `VICTORY_RING_HOOK` | off: not measured yet (W5, 2026-12-01) | — | `1`: the title's ring bump, its twin and its clwb helper are replaced by ours (bytes checked; another build is left alone), and the ring's 8 MiB of the 32-bit heap is no longer guarded: what the bumps hand out is noted as written by 4 KiB part, before anyone reads the journal and again at the title's next `ExecuteCommandLists`. Clwb ranges are counted only. See [The ring allocator and its writers](../topics/title.md) | The guards (`VICTORY_SAFE_COPY`); patched at load with `1` or with `VICTORY_AB` naming it, which then turns the use per phase; `VICTORY_CORE=2` turns it on too and takes all three kinds of ranges as exact sources of its page sync | A/B | all |
| `VICTORY_RING_SELF_DRAIN` | on | — | A title thread whose buffer of ring or clwb ranges is full (more than 16,384 ranges, or 4,096 clwb ranges, between two of the title's submissions) drains every thread's buffer itself, as a submission does, so nothing is dropped; `0`: the old way, a full buffer drops the range and the ring goes back to the guards for the rest of the run (runs core2j and core2k lost it so at ~60 s: ~700 more guard faults a frame, the table builder's and the constants' copies) ([core2-sync](../topics/core2-sync.md) "Exact sources: covers, self-drain, seal, check") | `VICTORY_RING_HOOK` (or `VICTORY_CORE=2`); our own stores into the ring still drop when full | fixed | all |
| `VICTORY_SAFE_COPY` | on | — | Copies of title memory are made by our own guarded copy, not the kernel's; `0`: the kernel's | Needed by the guards and `VICTORY_LAND` | fixed | all |
| `VICTORY_SECTION_PAGES` | `256` | — | Pages a section of the title's physical memory holds (16 MiB); `0`: one section | — | fixed | all |
| `VICTORY_SECTION_WINDOW` | on | — | Streamed bytes are written through a window of the section, mapped or not; `0`: through a view mapped each time | — | fixed | all |
| `VICTORY_SEND_BAR` | off: a loss while the card waits for the filling thread (run card-3) | — | `1`: what goes up to copies in the card's memory is written by the CPU into card memory it maps (resizable BAR) | Card memory the CPU maps (resizable BAR) | fixed | all |
| `VICTORY_SEND_CHANGED` | off: harmful, lost title writes (run tile1-0) | — | `1`: a refresh of a card copy sends only the dwords title memory changed (lost writes in run tile1-0) | — | fixed | all |
| `VICTORY_SEND_OWN` | on | — | What goes up to card copies goes as it was when its submission was prepared; `0`: as before | — | fixed | all |
| `VICTORY_SNAPSHOT_POOL` | `1024` | — | How many snapshot buffers (copies before a submission, to find what its shaders wrote) are kept for reuse; `8` was the old value | — | fixed | all |
| `VICTORY_STORE_BESIDE` | off: no measured gain on record | — | `1`: a title store that faults on a guarded block is done here and the thread goes on behind it | The guards (`VICTORY_SAFE_COPY`) | A/B | all |
| `VICTORY_STREAM_LOW` | off: no gain (run ab-prio) | — | `1`: the streaming workers run below normal priority (no gain, run ab-prio) | — | A/B | all |
| `VICTORY_STREAM_NOTICE` | on | — | Pages the title's streaming wrote are told to the write trackers at once; `0`: they find them themselves | — | fixed | all |
| `VICTORY_STREAM_PRIORITY` | on | — | The title's streaming thread is lifted to normal where it maps and submits; `0`: left below normal | — | fixed | all |
| `VICTORY_SWEEP` | on | — | The periodic sweep of the host (with the in place probe and census); `0`: off | — | fixed | all |
| `VICTORY_TAKE_PARTS` | on | — | Of a page a refresh took before, only the 4 KiB parts written since are taken again, where the kernel or the guards say which; `0`: the whole page | — | A/B | all |
| `VICTORY_TITLE_AFFINITY` | on | — | The title pins the threads it makes to processors, as on the console where those cores are its own (its five `Subrender` threads, which record the draw lists, to processors 8-12, mask 0x1f00); `0`: its `SetThreadGroupAffinity` is not made, every title thread may run on every processor (an experiment for core 2's recording threads, C2Q; not measured yet) | — | fixed | all |
| `VICTORY_TITLE_CMD_SEGMENTS` | off: the title's 32 | — | C2REC: the title's pool of command-memory segments (256 KiB each) has this many (8-256); a frame may take the count less 4. With 32 the subrenders slept 3.6-3.7 ms a frame each at title+0x4b06 waiting for a free segment (run core2sp2); with 256 asked (216 made) as much: the segments wait for queue fences that pass when the card finishes their lists, ~1.5 frames behind (run core2rec3, line "core 2 the title's command memory at its sleeps"): more segments do not help. Build 1.0.2.1 only (the instruction that reads the count is checked first). `docs/topics/core2.md` "The subrenders' burst". | — | fixed | all |
| `VICTORY_TITLE_PRIORITIES` | on | — | The title's idle and below-normal threads are lifted so other programs and our workers do not starve them; `0`: as the title sets them | — | fixed | all |
| `VICTORY_UNDER_FUSED` | on | — | The title's bytes under flights' writes go into a card copy's CPU side as they are compared; `0`: runs found first | — | A/B | all |
| `VICTORY_UNDER_THREADS` | `6` | — | Threads that put the title's bytes in beside the flights' writes (1 to 16) | — | fixed | all |
| `VICTORY_UNDER_WIDE` | on | — | The pages under flights' writes are compared on several threads; `0`: on the submitting one | — | A/B | all |
| `VICTORY_UNDER_WORDS` | on | — | The title's bytes under flights' writes go in by whole words; `0`: by the changed bytes | `VICTORY_SEND_OWN` | fixed | all |
| `VICTORY_UNWATCHED_FRAMES` | `1` | — | Frames between whole refreshes of title memory the write watch does not cover (every frame by default: less left streamed geometry stale) | — | fixed | all |
| `VICTORY_UPLOAD_LOW` | on | — | Upload memory of requests comes from low addresses of our own; `0`: from the process heap | — | fixed | all |
| `VICTORY_VIEW_GUARD` | on | — | All the views of a guarded physical page are guarded together, so a write through any view is seen; `0`: only the one asked about | — | fixed | all |
| `VICTORY_VRAM_PLAN` | on | — | Host copies of textures the title fills are kept 10 minutes under 90 % of the card's budget; from 90 % those idle a minute go (down to 88 %), from 95 % those idle 15 s, from 97 % those idle 1.5 s (down to 90 %); `0`: the band before (from 88 % all idle 5 s go, down to 85 %) | `VICTORY_TEXTURE_KEEP` (its `0` or `1` uses the older idle times instead) | fixed | all |
| `VICTORY_WAIT_RESIDENT` | on | — | New memory is made resident, and waited for, before anything can name it; `0`: as before | — | fixed | all |
| `VICTORY_WATCH_KNOWN` | `1` | — | Askings about memory in no reservation told of are skipped; `0` asks as before; `2` asks and counts what `1` would lose (A/B: on `1`, off `2`) | — | A/B (1 against 2) | all |
| `VICTORY_WIDE_BACK` | on | `1` | Snapshots and compares of what shaders wrote run together on several threads across ranges; `0`: range by range | — | fixed | all |
| `VICTORY_WIDE_FILLS` | on | — | A submission's fills of upload memory run on several threads; `0`: one after the other | `VICTORY_WIDE_REFRESH` | fixed | all |
| `VICTORY_WIDE_MERGE` | off: no measured gain on record | — | `1`: what shaders wrote to card copies is merged into title memory on several threads | — | fixed | all |
| `VICTORY_WIDE_MORE` | off: no gain (measured before) | — | `1`: `VICTORY_WIDE_MORE_N` threads do the wide refresh work instead of the default count | — | A/B | all |
| `VICTORY_WIDE_MORE_N` | `6` | — | How many threads do the wide work with `VICTORY_WIDE_MORE` (1 to 32) | `VICTORY_WIDE_MORE=1` | fixed | all |
| `VICTORY_WIDE_REFRESH` | by the processor count | — | A submission's refreshes of host copies run on several threads: `1` forces it, `0` off | — | fixed | all |
| `VICTORY_WIDE_SPIN` | `0` | — | Microseconds a wait for the wide threads spins before it sleeps (woken from sleep costs 50 us and more) | — | fixed | all |
| `VICTORY_WIDE_THREADS` | a quarter of the logical processors, 2 to 6 | — | Threads kept for the wide work (refreshes, snapshots, compares), 1 to 32 | — | fixed | all |
| `VICTORY_WINDOWS_BAR_MB` | `0`: none; the CPU pays for filling them | — | MB of windows outside buffers kept in card memory the CPU fills through the bus | Card memory the CPU maps (resizable BAR) | fixed | all |
| `VICTORY_WINDOWS_OWN` | off: takes the windows' bytes again (3.3 GB, capture replay2) | — | `1`: windows outside buffers have two sides too, so submissions in the air read their own bytes | — | fixed | all |
| `VICTORY_WINDOW_KB` | `4096` | — | KiB grid windows of asks with a length are cut on (a power of two, 64 at least) | — | fixed | all |
| `VICTORY_WINDOW_REFRESH` | off: no gain (run abWin) | — | `1`: a refresh makes the other views' blocks read-only in runs (no gain in run abWin). See [Other views made read-only in runs](#what-is-different-from-the-base) | `VICTORY_GUARD_STRIPES` | A/B | all |
| `VICTORY_WINDOW_TAILS` | off: a shortcut | — | `1`: the window of an ask without a length begins at the ask, not at the 4 MiB line below it | — | fixed | all |
| `VICTORY_WRITE_SITES` | unset | — | `<file>`: places in the title's code that write what is nearly always there already are changed at load to look first | — | fixed | all |
| `VICTORY_WRITE_SKIP` | on | — | A buffer range named through an unordered view is taken as written only if the shader can store to buffers; `0`: always | — | fixed | all |

### Descriptors

| Switch | Default | Launcher | What it does | Needs, conflicts | In a run | Builds |
| --- | --- | --- | --- | --- | --- | --- |
| `VICTORY_BIND_CACHE` | on | — | A draw whose render targets are those bound already binds none again; `0`: binds at every draw | — | fixed | all |
| `VICTORY_CONSTANTS_IN_PLACE` | on with `VICTORY_RAW_CONSTANTS=1` | — | Tables holding a constant buffer read in place through raw views; `0`: made afresh. See [Constant buffers read as raw buffers](../topics/descriptors.md) | `VICTORY_RAW_CONSTANTS=1` (or `VICTORY_SHADER_VIEWS=2`, which turns it on) | A/B | all |
| `VICTORY_DYNAMIC_SLOTS` | 2^19 on a card of 1,000,000 views (since `163f25d`), up to 2^20 on bigger ones; `262144` the old split | — | The most view slots for descriptor tables made per draw (2^18 ran out at the world's first frames) | — | fixed | all |
| `VICTORY_HEAP_PASS_ASIDE` | on | — | The pass over the heap's buffer views runs on a thread of ours while the title records on; `0`: where it is needed | `VICTORY_HEAP_TEXTURES` | fixed | all |
| `VICTORY_HEAP_SYNC` | on | — | The heaps' sync (title descriptor records mirrored into host heaps); `0`: not done | — | fixed | all |
| `VICTORY_HEAP_SYNC_ASIDE` | on | — | A submission's heap sync runs on a thread of its own beside the preparing; `0`: in front of it | `VICTORY_HEAP_SYNC` | fixed | all |
| `VICTORY_HEAP_SYNC_AT_CALL` | off: no gain (run c1ab1) | — | `1`: a submission's heap round is asked for at the title's `ExecuteCommandLists` (no gain in run c1ab1). See [Heap records asked for at the title's call](#what-is-different-from-the-base) | `VICTORY_HEAP_SYNC` | A/B | all |
| `VICTORY_HEAP_SYNC_EARLY` | `1` | — | Ms between rounds of the heaps' sync made ahead of the submissions, so the round a submission waits for has less to do; `0`: none | `VICTORY_HEAP_SYNC` | fixed | all |
| `VICTORY_IN_PLACE_ONCE` | on with constants in place | — | An in-place table entry its list brought up to date since anything changed is left as it is; `0`: done at every draw | `VICTORY_CONSTANTS_IN_PLACE` on (so `VICTORY_RAW_CONSTANTS=1`) | A/B | all |
| `VICTORY_IN_PLACE_ONCE_ALL` | off: not measured | — | `1`: as `VICTORY_IN_PLACE_ONCE`, for the entries of tables read in place that hold no constant buffer (all of them without raw constants): an entry its list brought up to date since anything changed is left as it is | Tables read in place | A/B | all |
| `VICTORY_KEEP_VIEWS` | on | — | A slot written with another view of the placed texture it shows keeps the old view until the new is made; `0`: null at once | — | fixed | all |
| `VICTORY_LIST_VIEWS` | on | — | A list makes each view its descriptor tables hold once per recording and reuses it; `0`: for every table again | Needed by `VICTORY_VIEWS_ACROSS` | A/B | all |
| `VICTORY_PORT_DESCRIPTORS` | off: no gain, misses writers (run port2ab) | — | `1`: renderer port 2, the title's descriptor stores patched to mark the slots they write (no frame gain in run port2ab). See [Renderer port #2](../history/descriptors.md) | `VICTORY_HEAP_SYNC` | fixed | all |
| `VICTORY_PORT_DESCRIPTORS_CHECK` | `16` | — | Pages the port 2 fallback looks at each frame for view records no mark told of; `0`: none | `VICTORY_PORT_DESCRIPTORS=1` | fixed | all |
| `VICTORY_PORT_DESCRIPTORS_EVERY` | `8` | — | Frames between the port 2 fallback's askings of the write watch over the heap pages it watches | `VICTORY_PORT_DESCRIPTORS=1` | fixed | all |
| `VICTORY_PORT_DESCRIPTORS_USE` | on with `VICTORY_PORT_DESCRIPTORS=1` | — | Whether the heaps' sync reads only the slots port 2's patched stores marked, or every changed page as before; `0`: the marks are cleared unread | `VICTORY_PORT_DESCRIPTORS=1` | A/B | all |
| `VICTORY_QUICK_MIRROR` | on | — | A slot already made from its record is told so without the lock; `0`: with it | — | fixed | all |
| `VICTORY_RAW_VIEWS` | on | — | View heaps keep a raw twin of every buffer view of the title's slots for shaders that pick buffers by a computed index; `0`: off | A card that takes view heaps of 2^22 views | fixed | all |
| `VICTORY_READY_ONCE` | on | — | A table a list reads again with nothing changed since is left as it is; `0`: gone through at every draw | — | A/B | all |
| `VICTORY_ROOT_SRV_DIRECT` | off: the older behaviour (reads past a buffer's end reach other memory) | — | Set: the title's root SRVs are bound as root descriptors (no size), not as one-view tables of the copy (reads past its end give zeros) | — | fixed | all |
| `VICTORY_ROOT_UAV_MB` | no limit | — | MB: a root unordered-access view is taken as at most this big (by default all that is left of its buffer) | — | fixed | all |
| `VICTORY_ROOT_VIEW_MB` | no limit | — | MB: a root shader-resource view is taken as at most this big (by default all that is left of its buffer; constant buffers 64 KiB) | — | fixed | all |
| `VICTORY_SAME_RECORDS` | on | — | A descriptor record the title copies onto itself (the same bytes) is left alone instead of being written and mirrored again | — | A/B | all |
| `VICTORY_SHADER_VIEWS` | off: stage 2 round 3 about even with default; round 4 not measured | — | Shaders pick their own descriptors: `1` stage 1 (the tax alone), `2` ring tables resolved in the shader (read once; keys the shader cache). See [Shaders pick their own descriptors](../topics/descriptors.md) | `2` turns on `VICTORY_RAW_CONSTANTS`. A first run with it translates everything again | fixed | all |
| `VICTORY_SHADER_VIEWS_MAPPED` | on | — | Stage 2: the record buffer in card memory the CPU maps, written in place; `0`: copied | `VICTORY_SHADER_VIEWS=2` and card memory the CPU maps (resizable BAR) | fixed | all |
| `VICTORY_SHADER_VIEWS_POOL` | 2^18 | — | Stage 2: host view slots kept in the pools below the null slot (4,096 to 2^20) | `VICTORY_SHADER_VIEWS=2` | fixed | all |
| `VICTORY_SHADER_VIEWS_RING` | on with `VICTORY_SHADER_VIEWS=2` | — | Stage 2: whether draws take their table descriptors through the records now (no descriptor tables made afresh); off, every draw goes today's way, the records still copied | `VICTORY_SHADER_VIEWS=2` | A/B | all |
| `VICTORY_SHADER_VIEWS_TAX` | on with `VICTORY_SHADER_VIEWS` | — | Stage 1: whether the shaders' extra record loads and the record copies run now (same translations either way) | `VICTORY_SHADER_VIEWS`; always on with stage 2 | A/B | all |
| `VICTORY_SHOW_AFTER` | off in code; on through the launcher | `1` | A title slot shows a texture new to it only once the submission with its upload has finished | — | fixed | all |
| `VICTORY_SLOT_HOLDS` | on | — | A dynamic constant buffer slot holds its buffer until it is made again; `0`: not | — | fixed | all |
| `VICTORY_SPANS_QUICK` | on | — | A slot's write of no placed texture view leaves the heap's placed list alone; `0`: its lock for every write | — | A/B | all |
| `VICTORY_STALE_TEXTURES` | by the smallest levels' block | — | When a written view makes older views stale: `0` never, `overlap` wherever their spans overlap | — | fixed | all |
| `VICTORY_SYNC_FINE` | off: no measured gain on record | — | `1`: the heaps' sync hands a thread fewer pages and records at a time, so a round's dozen pages spread over more threads | `VICTORY_HEAP_SYNC` | A/B | all |
| `VICTORY_SYNC_IN_PLACE` | on | — | The heaps' sync reads a changed page's records where they are; `0`: into a copy first | `VICTORY_HEAP_SYNC` | A/B | all |
| `VICTORY_VIEWS_ACROSS` | off: not measured | — | `1`: the views a list's tables hold are kept across its recordings. See [Views kept across a list's recordings](../topics/descriptors.md) | `VICTORY_LIST_VIEWS` | A/B | all |
| `VICTORY_VIEW_BYTES` | on | — | Views that start off their copy's element grid get a copy of their own bytes; `0`: they stay null | — | fixed | all |
| `VICTORY_VIEW_COPY` | on | — | A view of title memory no host copy covers gets a copy of its own; `0`: made in place | — | fixed | all |
| `VICTORY_VIEW_EXTENT` | on | — | A buffer view is brought up to date in the host copy its slot shows; `0`: looked up by its range alone | — | fixed | all |
| `VICTORY_VIEW_INLINE` | on | — | Constant buffer views and views of placed memory are named whole in their records; `0`: every view a table entry | — | fixed | all |
| `VICTORY_VIEW_THREADS` | `4` (`6` for records) | — | Threads that make descriptors (4 for views, 6 for the heaps' records); `1`: on the calling thread alone | — | fixed | all |

### Ray tracing

| Switch | Default | Launcher | What it does | Needs, conflicts | In a run | Builds |
| --- | --- | --- | --- | --- | --- | --- |
| `VICTORY_ACTIVATE_RAYS` | on with the builder, off without | — | Whether `CS_ActivateRays*` programs run. With `VICTORY_BVH_BUILDER=1`, `0` drops them; without the builder they are dropped unless set to something other than `0` | Follows `VICTORY_BVH_BUILDER` | fixed | all |
| `VICTORY_BVH_BOUNDS` | on | — | The structure builder's accesses through its root views stay near them, and an impossible size in a header counts as none; `0`: neither. Keys the shader cache | `VICTORY_BVH_BUILDER` (only the builder's programs change) | fixed | all |
| `VICTORY_BVH_BUILDER` | off in code; on through the launcher since `a700de2` | `1` | Ray tracing: the title's BVH builder runs, its structures are kept as DXR ones and its trace programs use the RT cores (`VICTORY_RT_QUERY=all` follows); unset or `0`: every builder stage and shadow-ray pass dropped (~150 a frame), under `VICTORY_CORE=2` too since C2V5 (core 2 ran the stages, so the title's rays hit and nothing shaded the hits: no indirect light, shadowed surfaces black). Precompile-Caches.bat sets it too | — | fixed | all |
| `VICTORY_BVH_DEAD` | off: not neutral | — | `1`: pages turned down get a page of zeros for 64 frames instead of a fault note at every access; `ab:<seconds>` on and off by turns | `VICTORY_BVH_BUILDER` | by turns with `ab:<seconds>` | all |
| `VICTORY_BVH_FENCES` | on | — | The structure builder's buffer atomics stand between two fences; `0`: not. Keys the shader cache | `VICTORY_BVH_BUILDER` (only the builder's programs change) | fixed | all |
| `VICTORY_BVH_GEOMETRY` | on | — | The buffers of triangle descriptions the builder is given are made ready before its dispatch; `0`: off | `VICTORY_BVH_BUILDER` | fixed | all |
| `VICTORY_BVH_GEOMETRY_PLACE` | off: not measured on its own (round 4 did without it) | — | `1`: a page of a small triangle-description buffer with no place when recorded gets one at submission | `VICTORY_BVH_GEOMETRY` | fixed | all |
| `VICTORY_BVH_QUARANTINE` | off: a check, for a first run of the whole builder | — | `1`: what the builder's stages store stays in host copies, never copied back into title memory (a check) | `VICTORY_BVH_BUILDER` | fixed | all |
| `VICTORY_BVH_SIZES_WAIT` | off: a test of a cause, slow | — | `1` the structures' sizes are waited for; `2` the title's present waits until that frame's sizes have landed (a test of the cause, slow) | `VICTORY_BVH_BUILDER` | fixed | all |
| `VICTORY_BVH_SKINNED` | off: harmful, the blocky light came back (run geo3s0) | — | `1`: triangle descriptions in buffers shaders write are copied on the card into the pages that hold them (blocky light came back with it, run geo3s0) | `VICTORY_BVH_GEOMETRY` | fixed | all |
| `VICTORY_BVH_TRACE` | off | — | `1` logs the builder dispatches that unpack the first 24 static structures and the pages turned down | `VICTORY_BVH_BUILDER` | fixed | diagnostics |
| `VICTORY_FAULTS` | `128` | — | Pages of title memory the ray-tracing programs read by address that are made ready a frame after their shaders faulted on them (1 to 512) | Title memory read by address (the structure builder, `VICTORY_BVH_BUILDER`) | fixed | all |
| `VICTORY_FAULTS_ALL` | `2048` | — | Pages made ready from faults in all (up to 16,384), counted per `VICTORY_FAULTS_WINDOW`; past it the rays read pages that have no copy | As `VICTORY_FAULTS` | fixed | all |
| `VICTORY_FAULTS_WINDOW` | `128` (since 2026-12-01) | — | Frames (16 to 100,000) after which `VICTORY_FAULTS_ALL` counts again; `0` or `off`: once a run, as before (the rays' pages went without copies ~30 s in, run rel-rt) | As `VICTORY_FAULTS` | fixed | all |
| `VICTORY_LENT_HEAP` | on | — | Shaders of a list with no view heap (the structure builder's) get their views from the title's biggest view heap; `0`: such dispatches are dropped | — | fixed | all |
| `VICTORY_MEMORY_BEGINS` | on | — | A page a bigger title buffer begins in reads that buffer's copy; `0`: the CPU's page. See [Title memory by address](#known-issues) | Title memory read by address (`VICTORY_BVH_BUILDER`) | fixed | all |
| `VICTORY_RT_BIND` | on | — | In its off phases the trace programs walk instead of using the RT cores | `VICTORY_AB` naming it; `VICTORY_RT_QUERY` | A/B only | diagnostics |
| `VICTORY_RT_MB` | `1024` | — | The most MB of DXR bottom-level structures (BLASes) kept; past it, instances get no BLAS and their rays walk as before | `VICTORY_RT_STRUCTURES` | fixed | all |
| `VICTORY_RT_PAGES` | `128` | — | Pages of ray-tracing structures made ready a frame ahead of the rays (1 to 512); `0`: from faults only | `VICTORY_RT_STRUCTURES` | fixed | all |
| `VICTORY_RT_PAGES_ALL` | `16384` | — | Pages of ray-tracing structures made ready in all, ahead of the rays (up to 32,768) | `VICTORY_RT_STRUCTURES` | fixed | all |
| `VICTORY_RT_PRUNE` | on | — | A top level forgotten after 600 frames unwalked gives back its extra TLAS sets (up to 128 of four buffers on the card) and its TLASes bound to lists; `0`: they stay for the run, as before | `VICTORY_RT_STRUCTURES` | fixed | all |
| `VICTORY_RT_QUERY` | `all` with the builder, else off | — | Trace programs translated with their traversal loops as inline DXR ray queries: `all` every program of the table, or `<hash,...>`. Keys the shader cache. See [Ray tracing on the RT cores](../topics/ray-tracing.md) | `VICTORY_BVH_BUILDER=1` sets its default; a dispatch takes the ray queries only where `VICTORY_RT_STRUCTURES` built its TLAS, else it walks as before | fixed | all |
| `VICTORY_RT_REFIT` | every dynamic BLAS at every pass | — | Which dynamic BLASes are refit at each pass: all (the default), or `named`, only those a builder dispatch named or whose header changed | `VICTORY_RT_STRUCTURES` | fixed | all |
| `VICTORY_RT_RESOLVE` | off without the builder | — | Without `VICTORY_BVH_BUILDER=1`, `CS_RaytracingResolve` pipelines are left out unless this is `1` | Matters only without `VICTORY_BVH_BUILDER=1` | fixed | all |
| `VICTORY_RT_STRUCTURES` | on with the builder | — | DXR acceleration structures of the title's kept every frame (stage 1); `0` off, `1` on without the builder | `VICTORY_BVH_BUILDER=1` sets its default (on); `1` forces it on without the builder | fixed | all |
| `VICTORY_RT_THROUGH` | on | — | A candidate top level whose header page holds no level is read through the copy its builder's root views write; `0`: never | `VICTORY_RT_STRUCTURES` | fixed | all |

### Shader translation

| Switch | Default | Launcher | What it does | Needs, conflicts | In a run | Builds |
| --- | --- | --- | --- | --- | --- | --- |
| `VICTORY_CORE` | off (core 1) in code | `2` (`Play-VIctory.cmd`, since 2026-12-03; `1` for core 1) | `2`: core 2. Shaders are translated for core 2 ([descriptors](../topics/descriptors.md) "Core 2: records and windows"): descriptors are the records the host writes into the title's slots, and buffers, constant buffers, root views and memory by address are read and written in the arena's 4 GiB windows (`victory_shader::emit::core2`); keys the shader cache (contract `core2-v2`: one window per base address, docs/topics/descriptors.md "The lighter lowering"). Its memory (docs/topics/core2-sync.md, `crates/victory-gpu/src/core2`): the title's graphics memory is placed in one 56 GiB window from 28 GiB, mirrored on the card by the arena (reserved buffers whose tiles map onto VRAM pages the CPU writes through resizable BAR), CPU writes go into it at each `ExecuteCommandLists` (exact ranges, write-watched pages diffed byte-exact, guarded pages), and GPU output lands only at `Map` of READBACK buffers and in CPU-cacheable memory. Its recording (docs/topics/core2-recording.md): lists recorded inline on the title's threads through a table of their own (no list threads), `Create*View` writing the records, the title's barriers as enhanced barriers, indirect arguments read in place with one patch pass per stretch; at `ExecuteCommandLists` the host lists go to the card as they are (no flights, no line: `VICTORY_ASYNC_SUBMIT` and `VICTORY_THIN`'s line are off under it), queue signals set the title's fences when the card gets there, and a queue waiting for a fence not yet signalled holds what it is given next. Any other value, or unset: core 1, and nothing of core 2 runs | A host that implements core 2 (not run in game yet; the title's memory-value waits, texture copies, query resolves and UAV clears are dropped and counted); needs resizable BAR (GPU-upload heaps); turns `VICTORY_SHADER_VIEWS` and `VICTORY_RAW_CONSTANTS` off and `VICTORY_RING_HOOK` on (the ring's and clwb ranges are its exact sources); core 1's copies still run beside it, not told of core 2's write-watched memory (one asking resets what the other would find) | fixed | all |
| `VICTORY_DXIL` | beside the executable, then the Windows SDK | — | Where `dxil.dll`, the DXIL validator and signer every translated shader goes through, is looked for | — | fixed | all |
| `VICTORY_F16_NEAREST` | off: exact, but untried in a game run, and adds instructions | — | `1`: 16-bit float results are rounded to nearest as the console rounds them. Keys the shader cache | — | fixed | all |
| `VICTORY_FIRSTLANE_OWN` | off: a shortcut, exact only where the value is alike across the console wave | — | `1`: a first-lane read takes the host wave's own first lane (exact when the value is alike across the console wave). Keys the shader cache | — | fixed | all |
| `VICTORY_FIRST_HALF` | on | — | A first-half f16 interpolation also read as data is evaluated as the pair it starts; `0`: off. Keys the shader cache | — | fixed | all |
| `VICTORY_FSPX_CONSTANTS` | on | — | Programs that take root constants are translated and handed out (0x218 refuses only those that do not translate); `0`: refused | — | fixed | all |
| `VICTORY_GROUP_SYNC` | `2` | — | Which group barriers wait for the whole group: `2` all, `1` the title's only where every lane runs, `0` none (wrong values; a one-run test). Keys the shader cache | `0` breaks wave64 programs run as two host waves: for one run only | fixed | all |
| `VICTORY_HELPER_OWN` | on | — | A pixel shader's helper lane reads its own value where the console reads the first lane's; `0`: off. Keys the shader cache | — | fixed | all |
| `VICTORY_HOST_MAX_WAVE` | the card's | — | The older name of `VICTORY_HOST_WAVE` (the host's wave width to translate for), still read | `VICTORY_HOST_WAVE` wins when both are set | fixed | all |
| `VICTORY_HOST_RDNA` | off: for AMD hosts | — | `victory shaders` and `victory replay`: `1` translates with an AMD card's (RDNA) float settings | — | fixed | all |
| `VICTORY_HOST_WAVE` | the card's | — | Lanes of the host's waves to translate for (`victory shaders`, `--warm`, replay, tests): 32 on NVIDIA | — | fixed | all |
| `VICTORY_LDS_FLAGS` | on | — | A wave64 region that reads and writes LDS is still taken when it only raises flags; `0`: off. Keys the shader cache | — | fixed | all |
| `VICTORY_MESH_OUTPUT_STRICT` | off: an experiment, refuses programs drivers take | — | Set: mesh shaders whose outputs pass 32 KiB are refused. Keys the shader cache | — | fixed | all |
| `VICTORY_PC_DXC` | the Windows SDK's | — | Path to the Windows SDK's `dxc.exe` (the ray-tracing agreement probe, tests) | — | fixed | diagnostics |
| `VICTORY_RAW_CONSTANTS` | off: no gain yet, the in-place path is dear (run abRaw) | — | `1`: the title's constant buffers reached through the view heap are read as raw buffers (read once; keys the shader cache, a warm-up run first). See [Constant buffers read as raw buffers](../topics/descriptors.md) | Turned on by `VICTORY_SHADER_VIEWS=2`. A first run with it translates everything again | fixed | all |
| `VICTORY_RDNA_FLOAT` | all bits | — | On AMD RDNA hosts: which console float instructions map to the one host operation (bits, decimal or `0x`); `0` none | An AMD RDNA card (or `VICTORY_HOST_RDNA=1` for the tools) | fixed | all |
| `VICTORY_SHADER_FRESH` | off: translates again at start | — | `1`: a run translates again the cache entries an earlier build of the translator made, instead of taking them | — | fixed | all |
| `VICTORY_SHADER_KEY` | the translator's version | — | `source`: cached translations are keyed by the translator's sources (any change of them misses), not by its version number | — | fixed | all |
| `VICTORY_SHADER_LOOP_LIMIT` | built in | — | Iterations after which a translated loop is left, per lane and entry (decimal or `0x` hex, at least 1), to find a loop that never ends; the built-in limit otherwise | — | fixed | diagnostics |
| `VICTORY_SHADER_OPT` | every pass but the last (`63`) | — | The clean-up passes over a translated program (bits); `0` none. For telling a translator fault from a clean-up fault | — | fixed | all |
| `VICTORY_STRICT_JOINS` | off: a shortcut | — | Set: joins only other joins read are marked strictly. Keys the shader cache | — | fixed | all |
| `VICTORY_THREAD_DIMENSIONS` | on | — | Thread counts a program reads are taken per thread, not per group; `0`: per group, as before | — | fixed | all |
| `VICTORY_TWIN_LDS_SYNC` | off: an experiment | — | Experiment: `1` a group sync before each LDS access where a group of one console wave is one host wave | — | fixed | all |
| `VICTORY_VIEW_LIMIT` | the card's | — | `victory shaders`, `--warm`, replay: translate as for a host whose view heap's null slot is this | — | fixed | all |
| `VICTORY_WAVE_DEEP_SKIPS` | on | — | Wave64: the exact forms with every skip left out the code after cannot see; `0`: off. Keys the shader cache | — | fixed | all |
| `VICTORY_WAVE_LOCAL` | on | — | Wave64: each host wave as a wave of its own for programs stopped where not every lane runs; `0` off, `idiom` only the exact allocation idiom. Keys the shader cache | — | fixed | all |
| `VICTORY_WAVE_OWN_BITS` | on | — | Wave64: a wave OR where not every lane runs takes each wave's own bits; `0`: refused. Keys the shader cache | — | fixed | all |
| `VICTORY_WAVE_TWIN` | the named programs (`CS_DefragHeap_*`) | — | Wave64 programs with pair meetings first tried as two console lanes a thread: `1` every one, `0` none. Keys the shader cache | — | fixed | all |
| `VICTORY_WAVE_TWIN_EXEC` | on | — | Every wave64 program with no other exact form takes the twin form with EXEC per lane; `0`: only the named ones. See [Every console wave64 compute program](../topics/shaders.md) | — | fixed | all |
| `VICTORY_WAVE_WIDE` | off: lost the card in runs 121-124 (two named programs and the lane-mask retry are on) | — | `1`: any console wave64 program may run as two host waves (group barriers in branches; lost the card in runs 121-124); `0` also stops the retry of programs refused for their lane mask. Keys the shader cache | — | fixed | all |
| `VICTORY_WAVE_WIDE_ONLY` | unset | — | `<file>` of program digests that take the exact two-wave form (commented out in GTA6_PC_CGBJ.bat: all 35 crashed the game) | — | fixed | all |

### Diagnostics and tools

| Switch | Default | Launcher | What it does | Needs, conflicts | In a run | Builds |
| --- | --- | --- | --- | --- | --- | --- |
| `VICTORY_AB` | unset | — | `<seconds>,<switch>[,<switch>..]` (up to 8) turns the named switches on and off in phases inside one run and logs each phase's frame times (`crate::ab`). The in-run A/B every measurement here uses | A diagnostics build; up to 8 switches, each one this table marks A/B. A switch it names no longer goes by its own variable | fixed (it turns the others) | diagnostics |
| `VICTORY_ALIAS_LOG` | `2b07372c,87bf9e3f` | — | Program hash prefixes that keep a full `CONSTANT_ALIAS` log; `1` or `*` every alias, empty or `0` only the sample | — | fixed | all |
| `VICTORY_ALIAS_LOG_SETS` | off | — | `1` logs every compute `set_constants` on slot 1 while `VICTORY_ALIAS_LOG` is on | `VICTORY_ALIAS_LOG` on | A/B | all |
| `VICTORY_AUDIO_CAPTURE` | unset | — | `<file>`: records the title's audio to that file (a recorder process of ours) | — | fixed | diagnostics |
| `VICTORY_AUDIO_CAPTURE_OF` | unset | — | Internal: set by `VICTORY_AUDIO_CAPTURE` in the recorder's environment to name the process to record | Set by `VICTORY_AUDIO_CAPTURE`; not set by hand | fixed | diagnostics |
| `VICTORY_BARRIER_TEST` | off | — | Experiment: `groups` (barrier groups record no wait for earlier shader writes), `indirect` (the indirect-bound pass without its two waits), `both` | — | fixed | diagnostics |
| `VICTORY_BENCH_DXIL` | unset | — | `victory bench`: `<file>` gets the benchmark's translated shader (DXIL) too, to look at with `dxc -dumpbin` | — | fixed | all |
| `VICTORY_BOOK` | on | — | The fault book: root descriptors given by address lately and what was given, said when the device is lost; kept only with `VICTORY_D3D12_DRED` or `VICTORY_SLOT_CHECK`; `0`: never | `VICTORY_D3D12_DRED` or `VICTORY_SLOT_CHECK` | fixed | diagnostics |
| `VICTORY_CAMERA_LOG` | off | — | `1`: logs the player's camera (position, direction) against the scripted keys' clock, to line camera moves up with `VICTORY_KEYS` | — | fixed | all |
| `VICTORY_CAPTURE` | unset | — | `<folder>`: turns frame capture on; the frames and textures the other `VICTORY_CAPTURE_*` and `VICTORY_SNAP` switches ask for are saved there | — | fixed | diagnostics |
| `VICTORY_CAPTURE_FRAMES` | unset | — | Frame numbers (comma separated) saved too, their draws traced at debug level | `VICTORY_CAPTURE` | fixed | diagnostics |
| `VICTORY_CAPTURE_GO` | unset | — | `<file>,...`: once one exists, three frames from the second after are captured; a file older than the process (an earlier run's) is not taken | `VICTORY_CAPTURE` | waits for its trigger files | diagnostics |
| `VICTORY_CAPTURE_GO_FRAMES` | `3` | 1 to 2000 | How many frames `VICTORY_CAPTURE_GO` captures from the second after its file appears (every frame: pictures, strips, snapshots), e.g. 120 at the trainer's probe view (C2PROBE; docs/topics/core2-textures.md "Recording a probe view") | `VICTORY_CAPTURE_GO` | fixed | diagnostics |
| `VICTORY_CAPTURE_WORLD` | off | — | Set to capture the title's first 3D frames (2nd and 6th after the first of 500+ draws) and the 30th and 80th | `VICTORY_CAPTURE` | fixed | diagnostics |
| `VICTORY_CAPTURE_WORLD_ALSO` | unset | — | More frame numbers (comma separated, counted from the world's first) captured with `VICTORY_CAPTURE_WORLD` | `VICTORY_CAPTURE_WORLD` | fixed | diagnostics |
| `VICTORY_CARD_ACCOUNTING` | off | — | `1` logs the card accounting line (slots due by what their texture has on the card) when the card is full, then every 5 s | — | fixed | all |
| `VICTORY_CARD_CENSUS` | off: a diagnostic (a censused frame is slower) | — | `1`: the card census (C2V2, both cores): one frame in five seconds, every draw, mesh dispatch, dispatch and indirect execution in a pipeline statistics query of its own (vertices, primitives in and out of the clipper, vertex, pixel, compute and mesh invocations, mesh primitives), and for core 2's patched executions the count its patch pass used and read; a `card census` line by kind of call and by render targets eight presents later, and a table of every (kind, pipeline, targets) at `VICTORY_CARD_CENSUS_TABLE` seconds or when a file `card-census-go` appears in `VICTORY_DATA_DIR`: `card-census-c<core>-<frame>.tsv` there, to put a run of each core side by side ([core2](../topics/core2.md) "Measuring core 2"). C2GEO round 22: also a census at each bench segment's middle (where `Run-Bench.ps1` takes its shot), and a line "card census: the widest calls" (graphics calls into colour targets weighed by pixel invocations against their first target's pixels: classes adding up, how many cover a quarter or more, the eight widest with kind, pipeline, targets and primitives; runlog `cw_*`); each call far wider than its (kind, pipeline, targets) in earlier censuses (1 % or more and four times its widest, seen in two censuses) "card census: a call far wider than before" ([picture-faults](../topics/picture-faults.md) "Stretched draws over the picture") | — | fixed | all |
| `VICTORY_CARD_CENSUS_EVERY_MS` | `5000` | — | `<ms>` (at least 200): the card census's period; the segments' middles come besides (C2GEO round 22) | `VICTORY_CARD_CENSUS=1` | fixed | all |
| `VICTORY_CARD_CENSUS_TABLE` | `60` | — | `<seconds>`: how long the card census runs before it writes its table once (`card-census-c<core>-<frame>.tsv` in `VICTORY_DATA_DIR`); a file `card-census-go` there asks for another at the next census | `VICTORY_CARD_CENSUS=1` | fixed | all |
| `VICTORY_METERS` | on | — | on (since C2METER round 2; `0`: off): the picture meters (C2METER, both cores): once a second the title's picture downscaled on the card (344 wide) and measured on a thread of its own; every 5 s a line "picture meters (C2METER, ...)" with near-black and clipped-white shares, the largest dark and white areas with their boxes, luma p5/p50/p95, local contrast, detail by screen ninth, streak score, NaN/Inf (runlog `mt_*`); a dark or white area that appears or grows asks the pixel watch ([picture-meters](../topics/picture-meters.md)); cost a second: ~0.02 ms of the present's thread, 0.1 ms of card | — | fixed | all |
| `VICTORY_METERS_SAVE` | unset | — | `<seconds>`: every n seconds the meters' small image (PNG) and its detail map (16-bit PNG) saved, at most 30 MB a run | the meters on | fixed | all |
| `VICTORY_METERS_DIR` | `E:\VictoryRecord\meters\run-<unix s>` | — | `<folder>` for `VICTORY_METERS_SAVE`'s images | `VICTORY_METERS_SAVE` | fixed | all |
| `VICTORY_PIXEL_WATCH` | off | — | `1`: the pixel watch (C2METER, core 2) by pass: on a watched frame, up to 16 points of the picture copied (1x1) at each render target bind and each recording's close: the values each pass left in its targets and in the textures its calls wrote (unordered access, clears), one layout change a pass, none per call; read 4 presents later, lines "pixel watch N ..." name each point's changes by pass (recording, pass, calls, first and last pipeline, target, old and new value) and who made it dark or white (runlog `pw_*`); then follow-ups at the next presents (at most two) copy that pass's calls (every `stride`-th, about 256 a frame) and name the call (kind, pipeline, views read with NULL views counted). `all`: every call copied at once (slow). Triggers: a 4x4 grid every `VICTORY_PIXEL_WATCH_EVERY` s, the meters' alarm, Scroll Lock (our window in front) or a file `pixel-watch-go` in `VICTORY_DATA_DIR` (centre and a cross); at most one in 5 s ([picture-meters](../topics/picture-meters.md)) | `VICTORY_CORE=2` | fixed | all |
| `VICTORY_PIXEL_WATCH_EVERY` | `10` | — | `<seconds>` between the pixel watch's grids; `0` none (the alarm, key and file still trigger) | `VICTORY_PIXEL_WATCH=1` | fixed | all |
| `VICTORY_CARD_SPANS` | off | — | `1` the card's own timestamps per submission (lines with the card's working ms) | — | fixed | diagnostics |
| `VICTORY_CENSUS` | off | — | `1` adds the census lines (list-call time by kind, table groups, bound stages, raw constants, over-copy probe, landed blocks, the P0-2 `coherence census:` lines). See [CPU profiles](#what-is-different-from-the-base) | — | fixed | diagnostics |
| `VICTORY_CENSUS_LANDED_TRAP` | `0` | — | `<n>`: one block in n that a landing wrote gets a read trap (`PAGE_GUARD`), to count whether the title, ourselves or nothing touches what we land | `VICTORY_CENSUS=1` | fixed | diagnostics |
| `VICTORY_CENSUS_OVERCOPY` | on | — | `0`: the census runs without its over-copy probe (the dirty pages outside every submission's ranges), which costs ~80 ms a frame | `VICTORY_CENSUS=1` | fixed | diagnostics |
| `VICTORY_CENSUS_RECENT` | `8` | — | `<frames>`: how far back a range that met a page counts as having read it lately, for the over-copy probe's "read lately" share | `VICTORY_CENSUS=1` | fixed | diagnostics |
| `VICTORY_CENSUS_VIEW_TRAP` | off | — | `1`: the landing census's read traps also arm landed blocks in physical-page views (garlic and cached placeholders, low32, the windows) at every title address of their pages, so title reads of what the card wrote there are counted too (probe P0-2) | `VICTORY_CENSUS=1`, `VICTORY_CENSUS_LANDED_TRAP=<n>` | fixed | diagnostics |
| `VICTORY_CHECK` | unset | — | Program hashes (comma separated) whose dispatches the in-game checker reruns on the CPU and compares | — | fixed | diagnostics |
| `VICTORY_CHECK_FROM` | `600` | — | The first frame the in-game checker reruns dispatches from, so the title's start-up work is passed over | `VICTORY_CHECK` | fixed | diagnostics |
| `VICTORY_CHECK_GROUPS` | `4` | — | How many thread groups of a checked dispatch the checker reruns on the CPU and compares with the card's writes | `VICTORY_CHECK` | fixed | diagnostics |
| `VICTORY_COPY_MODE` | guarded | — | Experiment: how copies of title memory run: guarded (as always), `plain` without the guards' bookkeeping, `none` not at all (a picture that breaks shows what they carry) | — | fixed | diagnostics |
| `VICTORY_CRASH_SAVE` | unset | — | `<rva>:<len>,...` (hex): those title ranges are written to `crash-<rva>.bin` in the cache folder on a crash | — | fixed | diagnostics |
| `VICTORY_CUTSCENE_LOG` | on | — | Logs `cutscene starts` and `cutscene ends` from the shown picture's bars (probe scripts read them); `0`: off | — | fixed | all |
| `VICTORY_D3D12_DEBUG` | off | — | `1`: turns on the D3D12 debug layer, so the runtime reports bad calls by name (slow) | — | fixed | diagnostics |
| `VICTORY_D3D12_DRED` | off: costs the card time while on, for finding a device loss | `faults` under core 2 (no cost measured) | `1`: turns on device-removed extended data, so a device loss names the command and the page that faulted (a text for each command in diagnostics builds; in release builds as `light`); `light`: breadcrumbs and the faulting address, no texts (which list stopped, at which command; under core 2 with its submission, title queue and frame); `faults`: the faulting address alone (no cost measured); `marks` (CRASH2): breadcrumbs of markers only, core 2 marking each pipeline change, its own passes and each list's head, so a loss names the title pipeline each unfinished list was at (a frame of 3,200 pipeline changes: recording +0.45 ms, the card +0.6 ms; [workflow](../topics/workflow.md) "Debugging a removed device or a hang"). Measured (64,000 copies in 16 lists): `light` recording +10-15 %, the card +7 %; `1` the card +13 %. Core 2 also says a submission on the card for 2 s and 8 s, in every build, whatever this is ([core2-sync](../topics/core2-sync.md) "Page sync") | — | fixed | all |
| `VICTORY_D3D12_GBV` | off | — | `1`: GPU-based validation; out-of-range descriptor indices and the like become messages naming the command instead of page faults (very slow) | `VICTORY_D3D12_DEBUG=1` | fixed | diagnostics |
| `VICTORY_D3D12_WARP` | off | — | `1` the software adapter (a shader's wild access becomes a crash in this process). In `victory-gpu`'s tests, WARP like `VICTORY_WARP=1` | In the game a diagnostics build; in `victory-gpu`'s tests as `VICTORY_WARP=1` | fixed | diagnostics; tests |
| `VICTORY_DESC_WHY` | unset | — | Translator: set to print why a descriptor load was not scalar (`DESC-WHY` lines) | — | fixed | all |
| `VICTORY_DSTORAGE_LOG` | unset | — | `<file>`: the streaming log, a line for every request (queue, file, offset, sizes, times, result) and every status entry written | — | fixed | all |
| `VICTORY_DSTORAGE_TRACE` | `0` | — | The streaming trace: `1` a line for every batch and every odd request, `2` every request | — | fixed | all |
| `VICTORY_DUMP_MATCH` | unset | — | `victory shaders` and the like: `<folder>;<text>\|<text>...` saves the containers whose line holds one of the texts (a name, `#hash`) | — | fixed | all |
| `VICTORY_DUMP_TARGETS` | off | — | With `VICTORY_CAPTURE` and `VICTORY_CAPTURE_FRAMES`, saves every title texture those frames render to as a PNG | `VICTORY_CAPTURE` and `VICTORY_CAPTURE_FRAMES` | fixed | diagnostics |
| `VICTORY_EMIT_DUMP` | unset | — | `<folder>` outside the repository: translated shaders and validator reports are saved there | — | fixed | all |
| `VICTORY_EXEC_TRACE` | unset | — | The CPU executor: hex offsets before which the wave's EXEC, SCC and named registers go to stderr | — | fixed | all |
| `VICTORY_EXEC_TRACE_MAX` | `200` | — | The most lines `VICTORY_EXEC_TRACE` prints before it stops (200) | `VICTORY_EXEC_TRACE` | fixed | all |
| `VICTORY_EXEC_TRACE_REGS` | unset | — | The registers `VICTORY_EXEC_TRACE` prints at each traced instruction (`s24,s25,v0,v1`) | `VICTORY_EXEC_TRACE` | fixed | all |
| `VICTORY_FAIL_DUMP` | unset | — | `victory shaders`: `<folder>` saves the first 3 containers of each failure reason | — | fixed | all |
| `VICTORY_FAULT_BOOK` | unset | — | `<file>` the fault book is written to at the times of `VICTORY_FAULT_BOOK_AT` | — | fixed | diagnostics |
| `VICTORY_FAULT_BOOK_AT` | `150,210,270` | — | Seconds from the start at which the fault book is written to `VICTORY_FAULT_BOOK` | `VICTORY_FAULT_BOOK` | fixed | diagnostics |
| `VICTORY_FRAME_PACE` | off | — | `<ms>` (at least 10, else 100): logs every frame over that with what happened in it, and present intervals every 5 s | — | fixed | all |
| `VICTORY_GAME_SPEED_LOG` | on | — | Every 5 s a `game speed` line (real seconds, game clock, fps, the step); `0`: off | — | fixed | all |
| `VICTORY_GPU_LOAD_MS` | unset | — | Ms: what the title's GPU timestamps are made to say a frame took (a test of its dynamic resolution) | — | fixed | all |
| `VICTORY_GPU_TIMING` | off | — | Each list of a submission runs and is timed alone, slow ones logged with their commands | Set at all, it turns late waits and so the relay off, in every build; the timing itself only in diagnostics builds | fixed | diagnostics (see Needs) |
| `VICTORY_GROWTH_LOG` | on | — | Every 30 s one line of what grows with play (frame, submitting thread, card idle, VRAM and shared, private memory, copies, host textures let go and made again, texture bytes hashed, title memory by address, ray-tracing sets, view tables) is appended to `growth-<start>.log` in `VICTORY_DATA_DIR` (the current folder without it) and logged at info as `growth:`; `0`: none. The fields are listed in `crates/victory-gpu/src/growth.rs` | — | fixed | all |
| `VICTORY_HEAP_SYNC_SOONER` | off | — | With `VICTORY_AB` naming it: heap rounds every 1 ms while on, to see whether rounds made sooner shorten the submitting thread's wait | `VICTORY_AB` naming it; `VICTORY_HEAP_SYNC` | A/B only | diagnostics |
| `VICTORY_HELD_CENSUS` | unset | — | `<from>,<to>,<file>` (seconds): asks 2,000 times a second what every thread is doing and files it by whether something is held up | — | fixed | diagnostics |
| `VICTORY_IMAGE_WATCH` | unset | — | `name=<hex offset>:<bytes>,...`: words of the title's image logged once a second | — | fixed | all |
| `VICTORY_INPLACE_PROBE` | `0` | — | `1`: the in place probe at the first sweep (and card memory the CPU maps), and a census at 30 and 150 s; `2` also opens a part of the title's memory for a moment. See [The in place probe](#what-is-different-from-the-base) | — | fixed | all |
| `VICTORY_INPLACE_PROBE_MB` | `64` | — | MB of memory the in place probe opens as a heap and measures (copy speeds, what the driver makes of it) | `VICTORY_INPLACE_PROBE` | fixed | all |
| `VICTORY_INPUT_TRACE` | off | — | `1`: once a second, a line of every input method the title called (the kinds and devices it asked for, what we answered) and one of what each device's readings held | — | fixed | all |
| `VICTORY_KEYS` | unset | — | Debugging aid: `<seconds>:<key>,...` (or `<from>-<to>:<key>`) holds keys at those times after input starts, with or without focus; `F1` to `F12` go through the keymap (`90:F6` opens the settings menu, whose arrows and Enter then work) | — | fixed | all |
| `VICTORY_LIST_DIGEST` | off | — | `victory shaders`: `1` adds each container's digest to its line, as `VICTORY_WAVE_APPROX_LOG` and `VICTORY_WAVE_WIDE_ONLY` name programs | — | fixed | all |
| `VICTORY_LIST_DIGESTS` | off | — | `victory shaders`: set to print every container's digest beside the name runs' logs give it | — | fixed | all |
| `VICTORY_LIST_SLOTS` | none | — | Pixel shader hash prefixes (comma separated) whose draws get every descriptor slot they read listed in the log | — | fixed | diagnostics |
| `VICTORY_LIVE_SKIP` | unset | — | `<file>` of compute program hashes whose dispatches are dropped; read again when it changes, to find a program that draws wrong in one session | — | the file is read again when it changes | all |
| `VICTORY_MAP_COSTS` | off | — | `1`: logs what the system calls that change a mapping cost (calls, waits, time) | — | fixed | diagnostics |
| `VICTORY_MAP_PROBE` | off | — | `1` (with `VICTORY_MAP_COSTS`) a thread samples what mapping calls wait for | `VICTORY_MAP_COSTS=1` | fixed | diagnostics |
| `VICTORY_MEMORY_CATEGORIES` | off | — | `1`: adds a one-line summary of our memory by category to the memory lines | — | fixed | diagnostics |
| `VICTORY_MEMORY_DUMP` | unset | — | `<folder>`; when a file `go` appears there, the arenas of title memory by address are dumped (several GB) | — | waits for a file `go` | diagnostics |
| `VICTORY_MEMORY_MAP` | `60` | — | Every how many memory lines (5 s each) the address space is walked for the memory map line; `0` never | — | fixed | diagnostics |
| `VICTORY_MESH_TEST` | off | — | Experiment: `skip` issues no mesh draw, `scissor` rasterises one pixel each (tells a hung shader from what it covers) | — | fixed | all |
| `VICTORY_MOUSE_TRACE` | off | — | `1`: logs every pad read's mouse turn and the mouse thread's events once a second | `VICTORY_KBM` | fixed | all |
| `VICTORY_NO_CRASH_DIALOG` | unset | — | `1`: a crash shows no Windows crash window (the process opts out of it; the crash report is written and Windows logs the fault as before), so a crashed unattended run does not stay listed until someone closes the window (run core2b, 2026-12-02); `probes\Probe-Save.ps1` sets it | — | fixed | all |
| `VICTORY_PAIRS` | unset | — | `victory shaders`: `vs+ps,...` (label substrings) pairs of shaders to translate together | — | fixed | all |
| `VICTORY_PIX` | unset: a tool (PIX then follows every object the run makes) | — | `1`: PIX on Windows' capture library (`WinPixGpuCapturer.dll` of the newest PIX under `%ProgramFiles%\Microsoft PIX`) is loaded before the host device is made, so that **F7** or the file **`pix-go`** in `VICTORY_DATA_DIR` (its first line names the capture) has PIX capture the next frames whole into a `.wpix` file that PIX and `pixtool` open and replay, both cores; `<path>`: that library (or its folder). See [docs/topics/replay.md](../topics/replay.md), "PIX captures"; `probes\Run-Core2.ps1 -Pix <seconds>` | Captures go to `VICTORY_PIX_OUT`, `VICTORY_PIX_COUNT` frames each, one at a time; the title's watchdog is held until a capture is written; no capture that could leave under 20 GB free on its drive (core 2: it holds every tile the arena shows the card and the pool heaps); core 2's captures are programmatic with the arena's CPU buffers placed again inside them (`VICTORY_PIX_PLACE`); PIX's 32-bit tile count fixed (`VICTORY_PIX_FIX`); the host pipeline library is neither loaded nor saved (PIX's layer refuses the driver's and serialises its own empty): every pipeline is made | fixed | all |
| `VICTORY_PIX_COUNT` | `1` | — | Frames one PIX capture takes (F7, `pix-go`, `VICTORY_PIX_FRAMES`), from the next host present on; at most 16 | `VICTORY_PIX` | fixed | all |
| `VICTORY_PIX_FIX` | on | — | PIX 2611.19's capture layer counts a reserved resource's mapped 64 KiB tiles in 32 bits when it saves them: a 4 GiB arena buffer mapped whole (65,536 tiles) fails its check with `E_FAIL` and ends the run while the capture is written (run core2pix); on, the ten bytes of that count are made 64-bit in the loaded library (this process only; found by their instructions, left alone in any other PIX); `0` leaves PIX as it is (the tests show the failure with it) | `VICTORY_PIX` | fixed | all |
| `VICTORY_PIX_FRAMES` | unset | — | Frames (counted from the world's first) captured whole by PIX into `VICTORY_PIX_OUT` as `frame-<n>.wpix` | `VICTORY_PIX`, `VICTORY_CAPTURE_WORLD` | fixed | diagnostics |
| `VICTORY_PIX_HOLD` | on | — | Under PIX's layer the title's watchdog is held for the whole run (its pause bit, read by the watchdog alone, set once a second by a thread of ours), and a stall of the title's presents over 10 s is dumped every minute while it lasts (`PIX: stall state`: the texture pool's holder, the sync thread, pipeline waits; a `PIX: stall` line for each place the threads are, 16 frames unwound, ids and names; `PIX: stall dump` with its sum; named offline by `probesstallnames.py <tag> <victory.exe>`): run core2pix2 ended ~1:45 into loading with the watchdog's deliberate crash (write to 0 at image+0x23cf683) after 30 s without a frame while every pipeline was being made under the layer; `0`: held only while a capture is taken | `VICTORY_PIX` | fixed | all |
| `VICTORY_PIX_COMPLETE` | `30` | — | Core 2 under PIX: a capture asked for (F7, `pix-go`) waits for this many presents in a row without a call dropped for a host pipeline still being made ("no host pipeline yet (being made)"), so the captured frame is whole (`PIX: capture asked: it waits for a complete frame`, `PIX: waiting for a complete frame` every 15 s, `PIX: the frame is complete`); `0`: at once, as before | `VICTORY_PIX` | fixed | core 2 |
| `VICTORY_PIX_COMPLETE_CALLS` | `1000` | — | Core 2 under PIX: a present counts toward `VICTORY_PIX_COMPLETE` only with at least this many of the title's drawn calls (draws, dispatches, mesh dispatches, indirect executions) since the last; black and loading frames start the count again (`thin_presents` on the capture lines) | `VICTORY_PIX` | fixed | core 2 |
| `VICTORY_PIX_COMPLETE_MIN` | `12` | — | The most minutes a capture waits for a complete frame; then it is taken anyway (`PIX: the frame is still INCOMPLETE …`, with the calls dropped and the pipelines asked for and not made) | `VICTORY_PIX` | fixed | core 2 |
| `VICTORY_PIX_EARLY` | on | — | Under PIX's capture layer pipelines are started early as without it; `0`: none is (only what draws and dispatches ask for is made). DO NOT USE `0`: run core2pix5 with it dropped loading-screen calls, the card faulted (Xid 13 MMU faults, then Xid 153) and the PC had to be restarted | `VICTORY_PIX` | fixed | all |
| `VICTORY_PIX_PIPELINE_WAIT` | on | — | Under PIX's capture layer, core 2 has a call whose host pipeline is still being made wait for it on the recording thread instead of dropping it (logged: "PIX: a call waited for its host pipeline instead of being dropped"); `0`: dropped, as without the layer | `VICTORY_PIX` | fixed | all |
| `VICTORY_PIX_OUT` | `pix` in `VICTORY_DATA_DIR` | — | The folder PIX captures go to, as `<name>.wpix`: `pix-go`'s first line, else `core<c>-f<frame>-<hhmmss>` (never over an earlier one); core 2's card tests with `VICTORY_PIX=1` and this set each write `<test>.wpix` there (without it they load PIX and capture nothing) | `VICTORY_PIX` | fixed | all |
| `VICTORY_PIX_PLACE` | on | — | Core 2: a PIX capture is programmatic, from the present it is asked at to the one `VICTORY_PIX_COUNT` presents on, with the arena's CPU buffers over its pool heaps let go just before it begins and placed again just after (the CPU's arena addresses wait meanwhile, ~0.3 s): PIX then keeps the arena's tiles once and fast; with a buffer placed over their heap alive as the capture began it keeps them three times and ~25 times slower (a game frame's ~12 GB of tiles: ~36 GB in ~16 minutes); `0`: `CaptureNextFrame` from the next present with the buffers as they are (core 1 always) | `VICTORY_PIX`, core 2 | fixed | all |
| `VICTORY_PROBE_VIEW` | unset | `<x,y,z,yaw,pitch>[/...][@<s>]` | The Z-ROX trainer's probe scene: once play has settled, the player put near the first view (or `VICTORY_PROBE_PLAYER`) and held, invincible, the clock stopped, a fixed script camera (FOV 60) showing each view for `s` seconds (30), the last kept; metres and degrees (yaw 0 north, 90 west); logs "probe view k in place" and writes the marker `probe-view-<k>` into `VICTORY_RUN_DIR` (C2PROBE; docs/topics/trainer.md "Probe views") | `VICTORY_ZROX` | fixed | all |
| `VICTORY_PROBE_PLAYER` | first view's x, y on the ground | `x,y` or `x,y,z` | Where the probe scene holds the player: on the ground at x, y, or exactly at x, y, z | `VICTORY_PROBE_VIEW` | fixed | all |
| `VICTORY_PROBE_WEATHER` | the save's | `clear`, `sunny`, ... or `0x<hash>` | A weather the probe scene holds | `VICTORY_PROBE_VIEW` | fixed | all |
| `VICTORY_TELEPORT_TOUR` | unset | `<seconds per spot>` (16; at least 5) | The Z-ROX trainer's test tour: once play has settled, the free camera goes out by the menu's own switch (its position logged each second; fly it with `VICTORY_KEYS`, e.g. `W` forward, `J`/`L` turn), comes back once it has flown 20 m and stood 4 s (or after 120 s), then every teleport spot in turn by the menu's teleport, the player's landing logged ("tour: ..."; docs/topics/trainer.md "Free camera and teleports") | `VICTORY_ZROX` | fixed | all |
| `VICTORY_BENCH` | unset | — (`probes\Run-Bench.ps1 -Spots -Phases -Passes`) | `<plan>`: the benchmark: the Z-ROX trainer flies the same path through the plan's spots (`all` or slugs/numbers, then `/phases`, then `*passes`, e.g. `downtown,beach/circle*2`; no `;`), the host times every segment and logs `bench: result ...` lines and a summary; the user's input is kept from the game from launch until it ends (docs/topics/benchmark.md) | `VICTORY_ZROX` | fixed | all |
| `VICTORY_BENCH_EXIT` | off | — (`Run-Bench.ps1`: on) | `1`: 3 s after the benchmark is done or aborted (its files written), the game ends as when its window closes | `VICTORY_BENCH` | fixed | all |
| `VICTORY_BENCH_OUT` | unset | — (`Run-Bench.ps1`: `probes\bench-<tag>`) | `<prefix>`: at the benchmark's end, `<prefix>-segments.csv` (the result lines' fields) and `<prefix>-frames.csv` (each present's time and interval by segment) | `VICTORY_BENCH` | fixed | all |
| `VICTORY_BENCH_CLOCK` | `13:00` | — (`Run-Bench.ps1 -Clock`) | `HH:MM`: the clock the benchmark holds (on 2026-06-15) | `VICTORY_BENCH` | fixed | all |
| `VICTORY_BENCH_WEATHER` | `clear` | — (`Run-Bench.ps1 -Weather`) | The weather the benchmark holds (`clear`, `rain`, ... or `0x<hash>`; unknown: left alone) | `VICTORY_BENCH` | fixed | all |
| `VICTORY_BENCH_ABORT` | unset | — | Set by the host (Esc during a benchmark): the trainer stops the benchmark (`bench: aborted`) | `VICTORY_BENCH` | while running | all |
| `VICTORY_BENCH_GO` | unset | — | Set by the host once the trainer is in play and no pipeline has been building for 2 s (`bench: go ...`): the trainer holds the world and starts the flight (without it, 180 s after the trainer's start) | `VICTORY_BENCH` | while running | all |
| `VICTORY_PLAYER_LOG` | off | — | `1`: logs the player's position and state, read from the title's memory, to a file in `VICTORY_RUN_DIR` | — | fixed | diagnostics |
| `VICTORY_PLAYER_REF` | unset | — | `<chain>`: the pointer chain from the title's image to the player that the player log follows, instead of its scan | `VICTORY_PLAYER_LOG=1` | fixed | diagnostics |
| `VICTORY_POKE` | unset | — | Debugging aid: `<rva>:<byte>,...` (hex) writes those title bytes twice a second (holds a watchdog's tick flag) | — | fixed | diagnostics |
| `VICTORY_POP_ALL` | off | — | `1`: every presented frame in `VICTORY_POP_WATCH`'s times is saved, not only those around a pop | `VICTORY_POP_WATCH` | fixed | diagnostics |
| `VICTORY_POP_FOLDER` | unset | — | `<folder>`: the three pictures around each frame with a pop are saved there | `VICTORY_POP_WATCH` | fixed | diagnostics |
| `VICTORY_POP_WATCH` | unset | — | `<from>-<to>,...` (seconds): presented frames read back and compared to count textures that pop | — | fixed | diagnostics |
| `VICTORY_PRECOMPILED_DUMP` | unset | — | `<file>`: each set of shaders 0x1c8 hands out, once, with its register and input layout blocks | — | fixed | all |
| `VICTORY_PROBE_AT` | unset | — | Translator probe: `<hex offset>` of the instruction whose values are stored | — | fixed | all |
| `VICTORY_PROBE_CTR` | unset | — | Translator probe: `<hex offset>` of a loop header whose guard counter is stored | — | fixed | all |
| `VICTORY_PROBE_DISPATCH` | unset | — | A compute program hash whose dispatches are probed (`PROBING`), with the translator's probe switches | — | fixed | diagnostics |
| `VICTORY_PROBE_EXIT` | unset | — | Translator probe: `<hex offset>` of a loop exit given an abort block of its own | — | fixed | all |
| `VICTORY_PROBE_GUARD` | unset | — | Translator probe: set to store each lane's guard of the probed instruction (on, off, none, not lowered) as colours | — | fixed | all |
| `VICTORY_PROBE_PHIS` | unset | — | Translator probe: `<a>,<b>` the two phis whose values are stored at the probed loop exit | `VICTORY_PROBE_EXIT` | fixed | all |
| `VICTORY_PROBE_READLANE` | unset | — | Translator probe: `<hex offset>` of a `v_readlane_b32` whose value is stored (with `VICTORY_PROBE_EXIT`) | `VICTORY_PROBE_EXIT` | fixed | all |
| `VICTORY_PROBE_SHIFT` | `0` | — | Translator probe: how many bits up the stored numbers are shifted, to see their high bits (`0`) | — | fixed | all |
| `VICTORY_PROBE_SLICE` | off | — | Translator probe: `1` (with `VICTORY_PROBE_STORE`) a probed 3D store goes to slice 67 | `VICTORY_PROBE_STORE` | fixed | all |
| `VICTORY_PROBE_STORE` | unset | — | Translator probe: `<hex offset>,...` image stores that store in every lane with its EXEC bit as data | — | fixed | all |
| `VICTORY_PROBE_TEXT` | unset | — | `<text>`: the first 16 draws and dispatches whose description holds it are logged | — | fixed | diagnostics |
| `VICTORY_PROBE_VALS` | unset | — | Translator probe: `(offset, register, second lane)` triples whose values are stored at the probed loop exit | `VICTORY_PROBE_EXIT` | fixed | all |
| `VICTORY_PROBLEMS` | off | — | `1`: every problem the code reports (refused shaders, dropped draws, faults) is journalled once per kind and key to `problems.jsonl`, with counts | — | fixed | all |
| `VICTORY_PROFILE` | unset | — | `<from>,<to>,<ms>,<file>`: samples the busiest threads' stacks between two times and writes them counted | — | fixed | diagnostics |
| `VICTORY_RECORD` | unset | — | Frame recording (Ctrl+F9): `<folder>` it goes to. See [docs/topics/replay.md](../topics/replay.md) | — | fixed | diagnostics |
| `VICTORY_RECORD_ALWAYS` | off | — | `1`: a recording starts at `VICTORY_RECORD_AT` by itself, without Ctrl+F9 | `VICTORY_RECORD` | fixed | diagnostics |
| `VICTORY_RECORD_AT` | unset | — | When a recording starts: seconds from the start, or `f<frame>` for a frame number | `VICTORY_RECORD` | fixed | diagnostics |
| `VICTORY_RECORD_FRAMES` | `1` | — | How many frames one recording takes, for `victory replay` | `VICTORY_RECORD` | fixed | diagnostics |
| `VICTORY_REFRESH_CHECK` | off | — | `1`: after a refresh that trusted the write watch or the guards, the first 256 bytes of every 64 KiB block are compared with title memory; a block that differs three times in a row is logged | — | fixed | all |
| `VICTORY_REMOVAL_WATCH` | on | — | The removal watch: a fence of its own logs the moment the device is removed, and the first of our calls (submit, tile mapping, list close, view writes, resource creation, release, present) that began with the device there and ended with it gone is named in the log, the removal report and `crashes.log`; `0`: off | — | fixed | all |
| `VICTORY_QUEUE_JOURNAL` | on | — | The queue journal (CRASH4): every operation of ours on a host queue (core 2's submissions with each list's passes and first title pipelines, the picture and the pacer's wait, the detiling, the lander, each `UpdateTileMappings` with its title addresses) is numbered and followed by a progress fence; at a removed device the report and `crashes.log` list those the card had not finished, oldest first; a follower thread per queue waits on the fence for each next value, so the report says what each queue held when the device went, by owner, and marks what was sent after (C2FG3); `0`: off | — | fixed | all |
| `VICTORY_REPLAY_GBV` | unset | — | `victory replay`: set for GPU-based validation of every shader access (very slow) | — | fixed | diagnostics |
| `VICTORY_REPLAY_PEEK` | unset | — | `victory replay`: set to look at every command where the replay and the recording differ, not only where several kinds do | — | fixed | diagnostics |
| `VICTORY_RT_OUT` | the temp folder | — | The folder the ray-tracing probes' HLSL is written to and compiled in (the temp folder by default) | — | fixed | diagnostics |
| `VICTORY_RT_CHECK` | off | `1` | Ray tracing's structure checks: the extracted BLAS leaves against their bottom levels' header bounds, and the instances as our descs place them against the title's walk; line `rt structures: check` (runlog `ck_*`). See [Ray tracing on the RT cores](../topics/ray-tracing.md) | `VICTORY_RT_STRUCTURES` | fixed | all |
| `VICTORY_RT_LATE_REFRESH` | on | `0` off | Core 2, RT cores (C2RTFX round 4): with `VICTORY_RT_REFRESH_REFIT`, at submission a list of ours refitting the dynamic BLASes goes right ahead of each ray-query list that would be sent behind builder stages without a refresh (a refresh is decided at recording; the card runs lists as sent: core2water4's reflection extras with 39-46 changed instances on 6 % of frames). Line "core 2 rt cores" (would have gone behind, a late refresh sent ahead of, made, refits, not made); beat field `late`. In diagnostics builds `VICTORY_AB=<seconds>,VICTORY_RT_LATE_REFRESH` turns it on and off in a run (release builds read it once). See [Ray tracing on the RT cores](../topics/ray-tracing.md) "Flicker" | `VICTORY_RT_REFRESH_REFIT=1` | fixed | all |
| `VICTORY_RT_LEAF_RECORDS` | unset (while the probe casts rays) | — | Core 2 (C2CH): the static-leaves probe's records at each leaf rehydration and builder stage's naming (memory queries and card reads on the title's threads: up to ~100 ms a frame while driving in core2drive3). Unset they are kept only while `VICTORY_RT_RAYS` casts rays (their only reader); `1` always (callparts "ray-tracing names: leaf records" measures them), `0` never. See [core2-chain](../topics/core2-chain.md) "Moving" | `VICTORY_CORE=2`, `VICTORY_RT_STRUCTURES` | fixed | all |
| `VICTORY_RT_RAYS` | `256` | — | The ray-tracing agreement probe's rays a frame: `RayQuery` against the emulated walk of the title's own structures, each disagreement put under its first cause; `0` none | `VICTORY_RT_STRUCTURES` and `VICTORY_PC_DXC` (or a Windows SDK's `dxc.exe`) | fixed | diagnostics |
| `VICTORY_RT_REFRESH` | `4` | — | Core 2, RT cores (C2RT): a ray-query recording made after builder stages that followed the frame's stage 1 pass gets a refresh (its TLASes rebuilt; the dynamic BLASes refit first with `VICTORY_RT_REFRESH_REFIT`), at most this many a frame; `0`: none, those lists trace the pass's structures. See [Ray tracing on the RT cores](../topics/ray-tracing.md) | `VICTORY_CORE=2`, `-RtQuery all` | fixed | all |
| `VICTORY_RT_REFRESH_REBUILT` | on | — | Core 2, RT cores (C2RTFX): with `VICTORY_RT_REFRESH_REFIT`, a refresh also refits the dynamic BLASes the frame's pass rebuilt in place for their 16-refit limit (before, those kept the pass's leaves: core2water4's shadow flicker every 17 frames); `0`: left as the pass made them. Beat field `refresh_rebuilt`. See [Ray tracing on the RT cores](../topics/ray-tracing.md) | `VICTORY_RT_REFRESH_REFIT=1` | fixed | all |
| `VICTORY_RT_REFRESH_REFIT` | unset (off) | `1` under core 2 | Core 2, RT cores (C2RT): a refresh refits the dynamic BLASes before its TLASes (`1`), or does so in even 30-second turns of the run and not in odd ones (`turns`, an A/B in one run). Off since core2rq6 (dynamic disagreements 3,757 against 7, cause not named). See [Ray tracing on the RT cores](../topics/ray-tracing.md) | `VICTORY_RT_REFRESH` not `0` | fixed | all |
| `VICTORY_RT_CHURN` | unset (on in diagnostics builds, off otherwise) | `1`, `0` | Stage 1 (C2RT round 23): the frame's pass tells each extracted leaf against the pass before's extraction of its level (the same, a triangle made inactive now or active again, moved with the level's header as before or changed); line `rt structures: churn` (runlog `ch_*`) names the most changed levels with their instances and the programs tracing their top levels. A diagnostic: an atomic a leaf and a word a leaf of the walk pool (64 MiB pool). See [Ray tracing on the RT cores](../topics/ray-tracing.md) "Churn" | — | fixed | all |
| `VICTORY_RT_STRAY` | unset (on) | `0`, `reach` | Stage 1 (C2RT rounds 19-22): stray triangles are present triangles of a bottom level with a vertex outside its header box by more than a thousandth of its size, or a coordinate past 2^20. A level with one is walked from its root (each box node once, 64 layers, 0xffff box nodes at most) once its BLAS is built, its words kept by level after; on, a stray triangle is made inactive (a point at the header box's corner) unless the root reaches its leaf through a box that holds it; `reach` unless the root reaches its leaf at all; `0` keeps them. Line `rt structures: stray triangles` counts them either way (runlog `st_*`, `st_held`, `st_reached_out`, `st_unreached`, `st_unreached_cut`; levels walked or kept `st_lv_*`, cut walks by why `st_cut_*`). See [Ray tracing on the RT cores](../topics/ray-tracing.md) "Stray triangles" | `VICTORY_RT_STRUCTURES` | fixed | all |
| `VICTORY_RUN_DIR` | the working folder | — | A folder for a run's outputs (problem journal, camera, player and frame generation logs) | — | fixed | all |
| `VICTORY_SCISSOR_TEST` | off | — | Experiment: `full` widens every scissor rectangle to the whole target (the room that lost its walls) | — | fixed | all |
| `VICTORY_SHADER_CENSUS` | off | — | Set: the translated modules are counted for a census of what they hold (`victory shaders`) | — | fixed | all |
| `VICTORY_SHADER_SAVE` | unset | — | `<folder>`: each shader as the title gave it (`.cdxil`) and as translated (`.dxil`), by hash | — | fixed | all |
| `VICTORY_SLOT_CHECK` | off | — | `1`: a thread walks the view heap and says which slots name memory that is gone, before anything is lost | — | fixed | diagnostics |
| `VICTORY_SNAP` | unset | — | `<w>x<h>f<format>,...` snapshots after each pass that wrote such a texture (with `VICTORY_CAPTURE`, `VICTORY_CAPTURE_FRAMES`); under `VICTORY_CORE=2` (C2V5) the render targets of such a kind, by the host texture's size and format, when the pass of a pipeline ends (another binds, the targets change, the list closes), also with `VICTORY_CAPTURE_GO`; the depth target too if its kind is listed and a render target was taken, with its stencil plane (labelled "stencil"); depth and stencil planes' most common values on "snapshot plane values" lines, and the depth twins moved at title barriers in those frames on lines with the snapshots' count so far; 3,000 and 4 GiB of copies at most, kept for the run (a list recorded once may run again), 6 pictures saved a present | `VICTORY_CAPTURE` and `VICTORY_CAPTURE_FRAMES` | fixed | diagnostics |
| `VICTORY_SNAP_BUFFERS` | unset | — | Core 2's snapshots: `<root parameter>:<dword>:<field byte>,...`: before each pass of a pipeline `VICTORY_SNAP_PIPES` names, the buffer whose view record lies at that dword of that root parameter's table is copied as the card holds it (64 elements at most) and read from title memory as the CPU holds it; a line "snapshot buffer field" gives each element's dword at that byte both ways (C2V5: the hair's per-instance words) | `VICTORY_SNAP`, `VICTORY_SNAP_PIPES` | fixed | diagnostics |
| `VICTORY_SNAP_VIEWS` | unset | — | Core 2's snapshots: `<root parameter>:<dword>,...`: before and after each pass of a pipeline `VICTORY_SNAP_PIPES` names, the 2D textures whose view records (shader or unordered access) lie at those dwords of those root parameters' tables at the pass's start are copied too, labelled "view <parameter>:<dword>" (what a program reads and writes through its tables; C2V5), with a line "a view the pass's table names" (the host copy's levels and first level, and the written texture a placed view lies over); R9G9B9E5 pictures in colour, and R32_UINT ones also as packed light (`-packed`) | `VICTORY_SNAP`, `VICTORY_SNAP_PIPES` | fixed | diagnostics |
| `VICTORY_SNAP_STRIP` | unset | — | Core 2: `<x0>,<y0>,<x1>,<y1>/...` (fractions of the screen; `;` splits strips too): with `VICTORY_CAPTURE` and listed frames, after every pass the texels under each line or box of every texture of the screen's shape the pass wrote (render targets, textures written through unordered access views) as numbers in `strips.txt` (sequence, frame, list, texture, size, format, strip, box, shaders and program names, texels; a strip the same as its texture's last is not written); at most 65,536 copies, 1 GiB (C2PIC; docs/topics/core2-textures.md "Pass strips") | `VICTORY_CAPTURE` | fixed | diagnostics |
| `VICTORY_SNAP_STRIP_ASPECT` | `2.3889` | — | Width over height of the textures `VICTORY_SNAP_STRIP` takes (within 3 %; 3440/1440 unless set) | `VICTORY_SNAP_STRIP` | fixed | diagnostics |
| `VICTORY_SNAP_STRIP_MOST` | 65536 | a number | The strips' copies at most (up to 1000000; read-back memory 12 KiB a copy, 1-4 GiB) (C2WATER) | `VICTORY_SNAP_STRIP` | fixed | diagnostics |
| `VICTORY_SNAP_STRIP_PROGRAMS` | unset | `<text>,...` | Strips only after passes whose pipeline label (shader hashes and program names) holds one of the texts; `!text` leaves out passes whose label holds it (e.g. `!DeferredTextured,!BatchCull`: the G-buffer draws) (C2WATER; docs/topics/core2-textures.md "Pass strips") | `VICTORY_SNAP_STRIP` | fixed | diagnostics |
| `VICTORY_SNAP_STRIP_STEP` | 1 | a number | `strips.txt` writes every n-th texel of each strip row (C2WATER) | `VICTORY_SNAP_STRIP` | fixed | diagnostics |
| `VICTORY_SNAP_NO_DEPTH` | unset | — | `<hash prefix>,...`: graphics pipelines one of whose shaders' hashes starts with one of them test no depth (`ALWAYS`; depth writes, stencil and the rest as the title made them), made outside the pipeline library (a warning line names each), so snapshots tell pixels a depth test drops from those the pass's shader discards (C2V5: the hair's visibility pass). The picture is wrong for those passes: a diagnostic only | — | fixed | diagnostics |
| `VICTORY_SNAP_PIPES` | unset | — | Core 2's `VICTORY_SNAP` snapshots: `<hash prefix>,...`, only the passes of pipelines one of whose shaders' hashes (the census's 16 hex digits) starts with one of them, before each such pass (labelled "before" in `snaps.txt`) and after it, and the whole host state of those graphics pipelines on a line when made ("host pipeline of a snapshot pipeline"); unset, after every pass (C2V5) | `VICTORY_SNAP` | fixed | diagnostics |
| `VICTORY_STACKS` | unset | — | `<seconds>,...`: every thread's stack is printed at each of those times from the start | — | fixed | diagnostics |
| `VICTORY_STRUCT_EXEC` | off | — | Translator: `1` prints EXEC and branch conditions to stderr while it structures a program's control flow | — | fixed | all |
| `VICTORY_TCAP` | unset | — | Title-side frame capture: `<folder>` a capture goes to (`tcap-<n>`), taken at the trigger file `<folder>\go`, Ctrl+F9 or `VICTORY_TCAP_AT`; played with `victory tplay`. See [docs/topics/replay.md](../topics/replay.md), "Title-side capture" | The written-down list calls (`VICTORY_THIN=1`, the launcher's); the host recorder `VICTORY_RECORD` answers Ctrl+F9 too | fixed | diagnostics |
| `VICTORY_TCAP_AT` | unset | — | When the title-side capture is armed by itself: seconds after it was set up, or `f<presents>` | `VICTORY_TCAP` | fixed | diagnostics |
| `VICTORY_TIMELINE` | unset | — | `<file>` the timeline of the title's and our threads is written to (JSON) | — | fixed | diagnostics |
| `VICTORY_TIMELINE_AT` | `60` | — | Seconds from the start at which the timeline's frames are taken | `VICTORY_TIMELINE` | fixed | diagnostics |
| `VICTORY_TIMELINE_FRAMES` | `3` | — | How many frames the timeline covers, from `VICTORY_TIMELINE_AT` on | `VICTORY_TIMELINE` | fixed | diagnostics |
| `VICTORY_TIMELINE_SAMPLE_OURS` | off | — | `1` with `VICTORY_TIMELINE`, every `victory-*` thread is sampled too. See [CPU profiles](#what-is-different-from-the-base) | `VICTORY_TIMELINE` | fixed | diagnostics |
| `VICTORY_TRAIL` | on | — | Recent host events kept and said once when the device is removed; `0`: nothing kept | — | fixed | all |
| `VICTORY_TRANSLATE_ONLY` | unset | — | `victory shaders`: `<hash prefix>,...` translates those containers alone | — | fixed | all |
| `VICTORY_UPCOPY_CHECK` | off | — | `1` checks whether what goes up to a card copy is older than what the card holds, and names what else lies in its memory | `VICTORY_CARD_BUFFERS` | fixed | all |
| `VICTORY_WALLS_TRACE` | off | — | `1` or `2`: logs what the title's CPU was given while deciding whether the camera is in a room | — | fixed | all |
| `VICTORY_WATCH` | unset | — | Debugging aid: `<rva>,...` (hex) logs the u32 at each title address whenever it changes, every 5 ms | — | fixed | diagnostics |
| `VICTORY_WAVE_APPROX_LOG` | unset | — | `<file>`: a line per wave64 program given a form other than an exact single-wave one | — | fixed | all |
| `VICTORY_WAVE_DUMP` | unset | — | Translator: set to print the LDS flag regions of wave64 programs (`WAVE64-LDS-FLAGS` lines) to stderr | — | fixed | all |
| `VICTORY_WAVE_TWIN_FIRST` | off | — | `1`: a program `VICTORY_WAVE_WIDE_ONLY` names goes straight to the twin form (to compare) | `VICTORY_WAVE_WIDE_ONLY` | fixed | all |
| `VICTORY_WAVE_WHY` | off | — | Translator: set to print why a wave64 program keeps 64-lane waves, one line a reason | — | fixed | all |
| `VICTORY_WAVE_WIDE_FIRST` | off | — | `1`: a program `VICTORY_WAVE_WIDE_ONLY` names goes straight to the wave-wide form (to compare) | `VICTORY_WAVE_WIDE_ONLY` | fixed | all |
| `VICTORY_XMA_DUMP` | unset | — | `<folder>`: context words and input of the first 32 XMA voices, to test the decoder outside the title | — | fixed | diagnostics |

### Tests

| Switch | Default | Launcher | What it does | Needs, conflicts | In a run | Builds |
| --- | --- | --- | --- | --- | --- | --- |
| `VICTORY_BCPACK_CASES` | unset | — | A folder of packed BCPack chunks (`<name>.bc<n>`) with reference outputs (`<name>.out`) for the `victory-formats` bcpack test | `VICTORY_BCPACK_TABLES` | per test run | tests |
| `VICTORY_BCPACK_TABLES` | unset | — | The BCPack table file for the `victory-formats` bcpack test that compares decodes with reference outputs made outside the repository | `VICTORY_BCPACK_CASES` | per test run | tests |
| `VICTORY_BENCH_CS` | unset | — | Ignored measurement of the card-copy passes: `<file>` times another source of the shader | — | per test run | tests |
| `VICTORY_BENCH_FILE` | unset | — | The file the ignored texture and streaming read measurements read from | — | per test run | tests |
| `VICTORY_BENCH_HOLES` | on | — | Ignored measurement of view memory: `0` measures views without holes (by default with them) | — | per test run | tests |
| `VICTORY_BENCH_N` | `3` | — | Ignored measurement of blocks read by index: how many runs of each way (each in a process of its own, as a lost device ends it) | `VICTORY_BLOCK_WAY` runs one way | per test run | tests |
| `VICTORY_BENCH_S` | `5` or `30` | — | Ignored measurements on the card: seconds each way runs (5 or 30 by measurement) | — | per test run | tests |
| `VICTORY_BENCH_THREADS` | `4` | — | Ignored measurement of blocks read by index: threads that make blocks while the card reads | — | per test run | tests |
| `VICTORY_BENCH_WARP` | unset | — | Set: the ignored card measurements run on WARP instead | — | per test run | tests |
| `VICTORY_BLOCK_WAY` | unset | — | Ignored measurement of blocks read by index: the one way this child process runs (set by the measurement itself) | — | per test run | tests |
| `VICTORY_BVH_AT` | walked top levels | — | `bvh_dump_tests`: top-level structure addresses whose instances are checked against their bottom levels (by default the walked ones of the dump) | `VICTORY_BVH_DUMP` | per test run | tests |
| `VICTORY_BVH_DUMP` | unset | — | Tests (`rt::tests`, `bvh_dump_tests`): a dump folder of the title's structures | — | per test run | tests |
| `VICTORY_BVH_GDK` | unset | — | Tests (`rt::*_tests`): folder of the GDK's bottom levels for the test scene | — | per test run | tests |
| `VICTORY_BVH_ORACLE` | unset | — | `core2_leaf_rehydration_matches_the_consoles_cpu_rehydration`: a folder of levels built and rehydrated on the CPU by the GDK's offline BVH tool (`probes\bvh-oracle-mesh.py`) | `VICTORY_REHYDRATE` (the run's saved `5e68767498c57eb6`) | per test run | tests |
| `VICTORY_CONSOLE_DXC` | unset | — | `emit::diff_tests`: the console's `dxc.exe`, to compile the reference HLSL for the console as well as for the PC | — | per test run | tests |
| `VICTORY_DIFF_ONLY` | unset | — | `emit::diff_tests`: the name of the one case to run | — | per test run | tests |
| `VICTORY_DIGEST_DIR` | unset | — | `translation_digests`: a folder of console containers translated as digests, to tell whether two builds of the translator translate them alike | `VICTORY_DIGEST_OUT` | per test run | tests |
| `VICTORY_DIGEST_LIMIT` | all | — | `translation_digests`: translate at most this many containers of `VICTORY_DIGEST_DIR` | `VICTORY_DIGEST_DIR` | per test run | tests |
| `VICTORY_DIGEST_OUT` | unset | — | `translation_digests`: the file the translations' digests go to, compared between two builds | `VICTORY_DIGEST_DIR` | per test run | tests |
| `VICTORY_EXEC_COVERAGE` | unset | — | Ignored test (`exec::tests::coverage`): a folder of containers; lists instructions the executor does not model | — | per test run | tests |
| `VICTORY_EXEC_GROUP` | unset | — | Ignored test: a settings file naming one thread group of a recorded dispatch to run on the executor | — | per test run | tests |
| `VICTORY_EXEC_NOP` | unset | — | Executor tests: hex offsets of `s_cbranch_execz` skips turned into `s_nop`, so the region runs with EXEC as it is | — | per test run | tests |
| `VICTORY_EXIT_CHILD` | unset | — | Internal to a `victory-loader` threads test: marks its child process | Set by its test; not set by hand | per test run | tests |
| `VICTORY_GS_DIR` | unset | — | Tests (`gfx_load_tests`): a folder of the title's geometry and vertex containers | — | per test run | tests |
| `VICTORY_HOST_LOCK_CHILD` | unset | — | Internal to a `victory-hle` host-lock test: marks its child process | Set by its test; not set by hand | per test run | tests |
| `VICTORY_KEY_GLYPHS_DUMP` | unset | — | `keyglyphs` tests: a folder the original and the patched icon movies are written to, to look at | — | per test run | tests |
| `VICTORY_PROBE` | unset | — | Ignored probe (`probe_tests`): a folder of `.dxil` programs run on the card | — | per test run | tests |
| `VICTORY_PROBE_BOOK` | unset | — | Ignored offline probe (`pipeline::known`): the pipeline book folder whose booked pipeline is made on the host | `VICTORY_PROBE_SHADERS`, `VICTORY_PROBE_HASHES`, `VICTORY_PROBE_TARGETS` | per test run | tests |
| `VICTORY_PROBE_DUMP` | unset | — | Ignored offline probe (`pipeline::known`): a `VICTORY_PRECOMPILED_DUMP` file to compare the registers with the title's own state | `VICTORY_PROBE_BOOK` | per test run | tests |
| `VICTORY_PROBE_HASHES` | unset | — | Ignored offline probe (`pipeline::known`): shader hashes (16 hex digits, comma separated) the booked pipeline to make holds | `VICTORY_PROBE_BOOK` | per test run | tests |
| `VICTORY_PROBE_SHADERS` | unset | — | Ignored offline probe (`pipeline::known`): the shader save folder the probe's translations come from | `VICTORY_PROBE_BOOK` | per test run | tests |
| `VICTORY_PROBE_TARGETS` | unset | — | Ignored offline probe (`pipeline::known`): target counts the booked formats are cut to, one pipeline each | `VICTORY_PROBE_BOOK` | per test run | tests |
| `VICTORY_PROBE_TSV` | unset | — | Ignored offline probe (`pipeline::known`): a TSV file of the title's own state beside the registers, to search which register bits predict it | `VICTORY_PROBE_BOOK` | per test run | tests |
| `VICTORY_REF_PS` | unset | — | The translator's reference test: a pixel shader file to use instead of the built-in one | — | per test run | tests |
| `VICTORY_REF_VS` | unset | — | The translator's reference test: a vertex shader file to use instead of a stub | `VICTORY_REF_PS` | per test run | tests |
| `VICTORY_REHYDRATE` | unset | — | `rehydrate_tests`: a folder of the title's containers to rehydrate; the rehydration oracle test takes LeafRehydration from it | — | per test run | tests |
| `VICTORY_REHYDRATE_OUT` | unset | — | `rehydrate_tests`: the folder the rehydrated programs are written to | `VICTORY_REHYDRATE` | per test run | tests |
| `VICTORY_RT_CENSUS` | unset | — | Tests (`family_a_census`, `family_b_census`): a shader save folder for the traversal loops' census | — | per test run | tests |
| `VICTORY_RT_DEBUG` | off | — | Ray-tracing tests and probes: set to print odd rays, what the prologue gives each register, and more | — | per test run | tests |
| `VICTORY_RT_EMPTY` | points | — | `bvh_dxr` tests: `nan` makes empty slots the specification's inactive triangles (WARP then loses real ones); points by default | — | per test run | tests |
| `VICTORY_RT_FIT` | all | — | Tests (`rt_query_wave`): `<name,...>` programs whose recorded unfit walks are checked | `VICTORY_RT_PROGRAMS` | per test run | tests |
| `VICTORY_RT_FIT_TIME` | off | — | `rt_query_wave` tests: `1` times the search the recorded unfit walks stand in for | `VICTORY_RT_PROGRAMS` | per test run | tests |
| `VICTORY_RT_FORMS` | unset | — | Tests (`family_a_census`, with `VICTORY_RT_CENSUS`): emits a wave64 loop replaced for 64- and 32-lane hosts | `VICTORY_RT_CENSUS` | per test run | tests |
| `VICTORY_RT_FOURTH` | the triangle last handed | — | Tests (`rt::query_wave*`): `<vN or sN>` the register stored as the fourth word | — | per test run | tests |
| `VICTORY_RT_FRAME` | the input's | — | `bvh_dxr` tests: `nodes` keeps the BLAS in the nodes' frame, the rejected variant, to compare | — | per test run | tests |
| `VICTORY_RT_HELD` | off | — | Tests (`rt::query_wave_tests`): `1` also the programs held out of the table | — | per test run | tests |
| `VICTORY_RT_LANE_LDS` | on | — | `rt::query_wave_read_tests`: `0` lets WARP's lanes share LDS as WARP runs them; by default each lane its own, as on the card | — | per test run | tests |
| `VICTORY_RT_LIMIT` | all | — | `rt::tests`: at most this many of the listed programs | `VICTORY_RT_PROGRAMS` and `VICTORY_RT_USERS` | per test run | tests |
| `VICTORY_RT_LIST` | unset | — | `program_listing`: the programs (hashes) to write listings of | `VICTORY_RT_CENSUS` and `VICTORY_RT_LIST_OUT` | per test run | tests |
| `VICTORY_RT_LIST_DXIL` | off | — | `program_listing`: `1` also writes each translation as `<stem>.dxil`, for `dxc -dumpbin` | `VICTORY_RT_LIST`; `VICTORY_HOST_WAVE` for the host | per test run | tests |
| `VICTORY_RT_LIST_OUT` | unset | — | `program_listing`: the folder the listings go to | `VICTORY_RT_LIST` | per test run | tests |
| `VICTORY_RT_LOOPS` | unset | — | Tests (`family_a_census`, with `VICTORY_RT_CENSUS`): `<hash>` a program's node-testing loops by register | `VICTORY_RT_CENSUS` | per test run | tests |
| `VICTORY_RT_NO_CULL` | off | — | `rt::query_tests`: set to step without the culling flag, so DXR hands back faces too (to count what the flag saves) | — | per test run | tests |
| `VICTORY_RT_PATCH` | unset | — | Tests (`rt::query_wave_read_tests`): `<offset>:<word>,...` (hex) title words replaced in the test's copy | — | per test run | tests |
| `VICTORY_RT_PROGRAMS` | unset | — | Ray-tracing tests: a run's `VICTORY_SHADER_SAVE` folder holding the title's trace programs | `VICTORY_BVH_DUMP` or `VICTORY_BVH_GDK` for the scene, by test | per test run | tests |
| `VICTORY_RT_QUERY_RAYS` | `8192`, `2048` or `1024` | — | Ray-tracing tests: rays a top level or program (8,192, 2,048 or 1,024 by test) | The ray-tracing tests' variables | per test run | tests |
| `VICTORY_RT_READ` | unset | — | Tests (`rt_query_wave`): `<hash,...>` the role reader's report on those programs | `VICTORY_RT_PROGRAMS` | per test run | tests |
| `VICTORY_RT_READ_TRANSLATE` | unset | — | Tests (`rt_query_wave`): `<hash,...>` or `all`: the read programs the translate tests take | `VICTORY_RT_PROGRAMS` | per test run | tests |
| `VICTORY_RT_ROLES` | unset | — | Tests (`family_a_census`, with `VICTORY_RT_CENSUS`): `<hash,...>` each loop's roles as the template reads them | `VICTORY_RT_CENSUS` | per test run | tests |
| `VICTORY_RT_SHOW` | the first twelve | — | Tests (`rt::query_wave_read_tests`): `<ray,...>` whose stored words to print | — | per test run | tests |
| `VICTORY_RT_STORE` | unset | — | Tests (`rt::query_wave_read_tests`): `<a,b,c,d>` registers stored after the walk instead (no verdict) | — | per test run | tests |
| `VICTORY_RT_STREAMS` | random | — | Tests (`rt::query_wave_read_tests`): `0` the streams a record names all zeros | — | per test run | tests |
| `VICTORY_RT_USERS` | unset | — | Ray-tracing tests and censuses: the list of programs that use the node test | `VICTORY_RT_PROGRAMS` or `VICTORY_RT_CENSUS` | per test run | tests |
| `VICTORY_RT_WALKS` | every read program | — | `rt::query_wave*` tests: `<hash,...>` only those programs' walks (keep a batch under 10 minutes) | — | per test run | tests |
| `VICTORY_RT_WALK_INDEX` | all | — | Tests (`rt::query_wave_read_tests`): `<k,...>` walks by their place in the reader's order | `VICTORY_RT_PROGRAMS` | per test run | tests |
| `VICTORY_SAVE_CHILD` | unset | — | Internal to the `xgamesave` crash test: the save root of its child process | Set by its test; not set by hand | per test run | tests |
| `VICTORY_SAVE_OP` | unset | — | Internal to the `xgamesave` crash test: the save operation its child process runs | Set by its test; not set by hand | per test run | tests |
| `VICTORY_SAVE_STOP` | unset | — | Internal to the `xgamesave` crash test: the step at which the child stops for good | Set by its test; not set by hand | per test run | tests |
| `VICTORY_SKIPS` | unset | — | Executor tests: `<container>` lists the program's `s_cbranch_execz` skips and loops | — | per test run | tests |
| `VICTORY_TEST_CARD` | off | — | Tests: `1` keeps the card even with `VICTORY_WARP=1` (the card is the default) | Overrides `VICTORY_WARP` | per test run | tests |
| `VICTORY_TEST_CONTAINER` | unset | — | `victory-shader`'s ignored test `hair_classify_counts_every_tile_through_core2` (C2V5): the title's `CS_HairTileClassify` container (a file extracted from a shader book) it translates for core 2 and runs on crafted inputs; unset, the test skips | — | per test run | tests |
| `VICTORY_TEST_D3D_DEBUG` | off | — | `victory-gpu`'s replay tests: set to make their device with the D3D12 debug layer | — | per test run | tests |
| `VICTORY_TEST_ROUNDS` | `120` | — | A `victory-gpu` stress test (the title writing on two threads while copies refresh, send and land): rounds (120) | — | per test run | tests |
| `VICTORY_TEST_STRIPES` | 4,096 | — | `victory-gpu` tests: how many guard stripes there are (4,096 in the game), read once, so tests share stripes | — | per test run | tests |
| `VICTORY_TEST_TITLES` | unset | — | Title folders (a path list) for the tests that need a title's files | — | per test run | tests |
| `VICTORY_TILES_TEST_CARD` | off | — | `tiles` tests: `1` runs them on the card even under `VICTORY_WARP=1` | — | per test run | tests |
| `VICTORY_TRAP_LOG` | unset | — | Internal to a `victory-loader` test: the crash log path of its child process | Set by its test; not set by hand | per test run | tests |
| `VICTORY_TWIN_PROGRAMS` | unset | — | Tests (`twin_exec_tests`): a folder of saved wave64 programs that need the twin form | — | per test run | tests |
| `VICTORY_WARP` | off | — | Tests: `1` WARP (the software adapter) for both crates' tests instead of the card. See [Build and run](#build-and-run) | `VICTORY_TEST_CARD=1` overrides it | per test run | tests |
| `VICTORY_XMA_REFERENCE` | unset | — | `xma` tests: a folder of mono and stereo XMA streams with reference decodes (16-bit PCM) made outside the repository | — | per test run | tests |
| `VICTORY_XMA_STREAMS` | unset | — | `xma` tests: a folder of saved XMA input buffers (`*.xma` with `*.ctx`) that must walk and decode | — | per test run | tests |

## Where to read more

| | |
|---|---|
| [docs/INDEX.md](../INDEX.md) | the docs' index: read it first, then the one topic your question belongs to |
| [docs/status.md](../status.md) | where things stand: numbers, what is broken, open problems, who works on what |
| [docs/decisions.md](../decisions.md) | what was decided and is in force, why, and on what evidence |
| [docs/runs.md](../runs.md) | every game run: build, settings, figures, verdict |
| [docs/topics/](../topics/) | how each part works now: core 2, core 1's memory and submission, descriptors, shaders, ray tracing, display, controls, replay and captures, the workflow |
| [docs/history/](../history/) | what was tried, measured and dropped, newest first (the old perf, handoff and design docs are folded in here) |
| [zrox/README.md](../../mods/zrox/README.md) | the Z-ROX mod menu: what is vendored, how it is built and linked, the shared page, what changed from upstream |
| [docs/topics/hle.md](../topics/hle.md) | how the layer is put together |
| [docs/topics/upstream.md](../topics/upstream.md) | the upstream line, the forks it carries, and their credits |

Every `VICTORY_...` switch is listed under [Switches](#switches) and described in a comment
where it is read.

## Credits

This is a tree of other people's work with more on top.

- **[VIctory](https://github.com/Marvisak/VIctory)** by Marvisak and its
  contributors: the loader, the runtime services, the Direct3D 12 back end and
  the shader recompiler.
- **CGBJ** (VIctory for NVIDIA RTX), the team tree this fork is built on: its
  first commit, 2026-11-27, is the base of everything listed above.
- **codec-d/cool_fox** and the forks it carries (fxceless, DexNom, Belobug,
  myokex, Geckomacabre and others): see
  [docs/topics/upstream.md](../topics/upstream.md#credits).
- **Z-ROX** (GPL-3.0-or-later): the mod menu, its runtime and the game's
  layout tables (`zrox/`), and the page it shares with the controller code
  (Zettrox's `cgbj-controller-hold.patch`, ported into `gameinput`).
- This fork's changes were made with [Claude Code](https://claude.com/claude-code).

## License

GPL-3.0-or-later, as VIctory. See [LICENSE](../../LICENSE); the one file that is not
covered is named in [docs/topics/asset-policy.md](../topics/asset-policy.md).
