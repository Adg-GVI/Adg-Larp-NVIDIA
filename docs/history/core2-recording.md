# History: core 2 recording, barriers, indirect, submission

Newest first. One entry per item. Grep before trying something.

## 2026-12-05 C2GEO round 18: the projected decals' indirect executions watched (measurement)
- check27's turns: leaving out `ProjDecalResolve` shows the black road patch. It is in 7 of 22 Key
  Lento route runs.
- From the dumpbins: the classification's atomic adds into indirect records (tables 0x60, 0x80) are
  the resolve's group counts. The reduce and the resolve exit on a -1 tile entry.
- `VICTORY_CORE2_XWATCH` (every build) copies each named execution's words after it: what the card ran
  (`xw_no_work`, `xw_not_run`, `xw_x_zero`). It also gives title memory's record against the card's,
  and the record's last writer by recording order (`xw_w_*`, `xw_cpu_put`). Unconfirmed until a run.
## 2026-12-04 C2GEO: core 2's bind drops named by program
Run check2 (main d5d98d6) shows a black road patch in bench-5-key-lento-route (terrain darkened
inside it, so a road piece missing or drawn black, not a texture) while the panel says DROPPED 0.5
(NO PIPELINE 0.5). Its log counts core 2's drops by reason only ("no host pipeline yet (being
made)", 0.1-0.9 a frame in the key-lento route segment, other 1 s windows none); no line named the
programs, since only core 1 fed `crate::drops`. Core 2's bind drops now feed it too
(`Recorder::drop_named`), so the five-second line names the shaders. Not yet confirmed as the
patch's cause: the next run's line must name a road program at the shot's time.

## 2026-12-03 C2CH: guards after core2pix5's card fault (cause not confirmed)
The dropped call was a loading-screen draw ([vertex 0602c238, pixel a78d088f], dropped 41.147 to
43.47 s while made in 2,320 ms); the card faulted on frame 564's submission ~2.3 s after the last
drop, with no dispatch or indirect execution logged before; the run names no faulting work.
Guards: under PIX's layer a call waits for a pipeline being made instead of being dropped
(`VICTORY_PIX_PIPELINE_WAIT`); the indirect patch pass always keeps group counts within D3D12's
limits (mesh X past 65,535 runs none; dispatch Y, Z at most 65,535), as core 1's clamp does.

## 2026-12-03 PIX without early pipelines took the PC down (core2pix5)
Run core2pix5 (release of 5e06f90, `-Pix 20`) with no pipeline started early under PIX's layer:
the loading screen dropped ~1 call a frame for a pipeline being made (core2pix3/pix4: none),
and at 11 s the device was removed (0x887A0006). nvlddmkm logged Xid 13 (SM warp MMU faults on 34
SMs, 14:12:46) and Xid 153 until 14:15:32; both screens stayed black and the PC needed a restart
(Kernel-Power 41). Measured: the drops and the faults; inferred: a dropped call left later work
reading what it never wrote. `VICTORY_PIX_EARLY` is on again by default; never set it to `0`.

## 2026-12-03 C2CH: PIX captures wait for a complete frame; PIX's library tried
core2pix4 captured at frame 4918 with ~1,450 pipelines still being made (11.9 GB, 210 s). Now,
under the layer, no pipeline starts early (`VICTORY_PIX_EARLY=1` restores it), and a capture asked
for waits for 30 presents in a row without a "being made" drop (`VICTORY_PIX_COMPLETE`, at most
`VICTORY_PIX_COMPLETE_MIN` 12), logging what is still missing. Tried: PIX's own pipeline library
as a file for PIX runs. Card test: it serialises to 848 bytes (header and zeros) whatever it
holds, and recreating it from those bytes gives 0x887E0002, so no PIX library file or PIX warm.
`Run-Core2 -Pix` waits up to 1800 s. Unconfirmed until a -Pix run shows the lines (replay.md
"PIX captures").

## 2026-12-03 C2CH: the stall under PIX's layer: texture pool release vs PIX's lock

core2pix3 stood still from 52 s for good. Its stall dump (named offline: `probes\stallnames.py`)
had one thread waiting for `pool::TEXTURES` above a PIX frame that destroys an object's wrapper,
and one in PIX's recursive global lock; the "xmem hooks" waiters were idle page-mapping workers
(statics' addresses in a scan). The pooled texture's release took the pool's lock inside PIX's
layer while the pool holds it through `CreateHeap`; now it never waits
(`VICTORY_POOL_GIVE_LATER`), and the stall dump unwinds 16 frames, names threads and the pool's
holder, repeats each minute and adds up. Cause unconfirmed until a run's `released_held_*` or
dump names the holder (replay.md "PIX captures").

## 2026-12-03 C2CH: what the barriers wait for (measurement, no fix)
- core2ch5 card split: title 53.4 ms, ray queries 23.9; the rest is many small calls (9,723 under
  10 µs a call: 9.3 ms) and 1,447 host barrier calls a frame.
- Code: every title pipeline sync is a full `ALL` flush whatever its flags (core 1 records a
  null UAV barrier); legacy UAV barriers and buffer transitions are global `ALL` barriers.
- Built: the line "core 2 barrier waits per frame (C2CH)" (runlog `bw_*`) and the bench
  `core2::tests::barrier_cost`: a barrier adds 1-6 µs between small dispatches and ~9-10 µs
  before an indirect execution; a flush costs what a compute-only barrier costs. No run yet
  ([core2-recording](../topics/core2-recording.md) "What the barriers wait for").

## 2026-12-02 C2REC: lost card under `turns` measured, DRED loss report, filter 0x11 own root
- core2rec6 (`turns`): `host_stale` 0 and shots clean, so round 6's stale constants were not the
  cause of core2rec5's shards. The card was lost again (83 s, core2rec5 85 s), both a few seconds
  after the first in-world change from sharing to own roots. DRED was armed but gave no fault and
  no breadcrumbs (reason DEVICE_REMOVED). Not named. Now logged: each change of turn (number,
  frame, sampler blocks, video memory); at a loss, the reason, the DRED device state and video
  memory; at start, whether both DRED interfaces answer.
- Card test: state 24 (filter 0x11) still differed with anisotropy 1. Such stages keep their own
  root now (`heap_reads_otherwise`); no logged heap state of the game had 0x11.

## 2026-12-02 C2REC: root constants by parameter under shared roots; heap anisotropy
- core2rec5 (`turns`): geometry broke in both turns and the card was lost at 85 s. From the code:
  the recorder kept root constants by plan place; under one shared root a place is not always one
  parameter, so a pipeline's words could be taken for set while another's were there. Now each
  place keeps its parameter and a set forgets the other places of it; the old check's skips are
  counted ("set where the check before skipped them") and the first 8 told. Unconfirmed.
- Card test: decoded state 24 (filter 0x11, anisotropy 16) read otherwise from the heap; heap
  samplers now take anisotropy only with an anisotropic filter. Not passed yet: a static root of
  states 32-63 was refused (E_INVALIDARG, not named); the test now names refused states and leaves
  them out (the game refuses such pipelines too). Sharing turns: roots 339-360.

## 2026-12-02 C2REC: roots one per kind, by turns; checks' queries skipped in the view heap
- core2rec4 (shared roots `1`, powers of two): root sets 1,415 (clk2 2,086), 64 distinct roots in
  16 shapes: padding per count left too many. Now one root per kind and stages (constants 60 / 28,
  tables of 16). `turns` makes each pipeline both ways for an in-run A/B.
- core2rec4 checks 1.31 ms = memory queries 1.28: walks' entries in the list's view heap now skip
  the VirtualQuery.
- One probe shot showed the far island's trees glowing (shared roots, a later hour): not named.
  States now logged. A card test of 80 decoded states (static against heap) is written but has
  not passed: its first form's sampler array was refused (E_INVALIDARG); single samplers since.

## 2026-12-02 C2REC: checks split by user; shared root signatures (off)
- core2rec3: checks 1.50 ms (core2rec2 1.66) with the builder question only for calls not
  recorded: the builder question was not the cost. The parts line now splits checks into the
  builder part and `rtcheck::walk`'s own, program look-up, memory queries and candidates; the
  rtcheck line counts builder asks. Fix after a run names the part.
- Built `VICTORY_CORE2_SHARED_ROOTS=1` (off): constants padded to a power of two, static samplers
  a heap-sampler table, so same-shape roots are one object (core2rec3: 77 % of sets the same
  shape). Card test: the same texels as static samplers. No run yet
  ([core2-recording](../topics/core2-recording.md) "Shared root signatures").

## 2026-12-02 C2REC: builder checks only for calls not recorded; root-signature census
- core2rec2: indirect executions 31.71 ms in 7,823; checks 1.66 ms (core2ch2 1.71): the
  per-recorder builder cache of round 2 missed (the title changes pipeline between most calls).
- Built: `BuilderCall` asks `is_builder` only when the call was not recorded (checks should go
  to ~0); the census of root signatures made and, per set, the same layout but for static
  samplers and the same shape (sizes root-signature sharing). Card tests; no run yet
  ([core2-recording](../topics/core2-recording.md) "Root signatures", "Builder checks").

## 2026-12-02 C2REC: joins dead in this form; the census gated
- core2ch2: 7,086 patched executions, 0 joinable (other root words 4,447, other pipeline or root
  signature 2,251, a call between 275, another pass 9). Joins stay off; the census (`look` on
  every patched execution) runs only while `VICTORY_CORE2_JOIN` is set. Pipelines replaced 695
  a frame (1,928 in core2sp2), pipe check 0 ANOTHER of 1,175.

## 2026-12-02 C2REC: pipelines 1,024 a recorder, joined indirect executions, host call counts
- core2sp2: indirect executions 30.29 ms a frame (D3D12 16.91) in 7,693; 1,927.9 pipelines
  replaced a frame with 256 a recorder indexed by title pipeline alone (every miss searched all).
- Built: `list::Pipes` up to 1,024, indexed by (title pipeline, targets), a full recorder
  replaces entries not bound in the recording now; `note_reads` only when arguments or the
  pipeline changed; D3D12 split in five parts; host call counts in the recording line;
  `VICTORY_CORE2_JOIN` (off, `turns`) joins consecutive same-pipeline, same-words patched
  executions into one host `ExecuteIndirect`, with a census of why the rest cannot join.
  Card test `joined_executions_run_what_each_would`. Not yet run in the game.

## 2026-12-02 C2PIC: a check of the recorders' pipeline cache
- core2sp2's gray sky came with C2RS's cache (f44c146). Read for a way to hand out a wrong
  pipeline or binding: none found. `VICTORY_CORE2_PIPE_CHECK=<n>` compares every nth cache hit
  with a fresh look-up; ANOTHER in the recording line names a wrong hand-out. Card test
  `a_pipeline_found_again_is_checked_against_a_fresh_look_up`. Not yet run in the game.

## 2026-12-02 Docs audit: the host compute queue is built
- topics/core2-recording.md said "Not built: host compute queues" twice and that memory-value
  waits are met by ordering alone. C2C phase 2 (ba1b58d) built one host compute queue
  (`VICTORY_CORE2_COMPUTE_QUEUE=1`, off by default); with it the two host queues order by host
  fence waits (queue.rs `send_on`). core2cq: compute 2.17 ms on 4 queues, overlap 0.83.

## 2026-12-02 C2R: the recording's cost
- Branch `worktree-agent-ac706c55726475dbc`. core2idred: list calls 74-82 ms of 91-121 ms
  frames (indirect ~5 µs each, 4-6x W3's offline figure). Causes: a committed upload buffer per
  jobs table (200-310 µs each, ~7 a frame), reference counts on shared objects per call,
  SipHash and locks per execution, resets on the title's thread (7-15 µs, ~225 lists a frame).
- Benchmark (5 threads cold): list calls 126.7 → 87.6 ms; indirect 2.36 → 1.55 µs, of which
  D3D12 1.11. Expected in game ~14-30 ms less of 74-82 (not measured at the time).
- Left: D3D12's own part dominates; `Close` stays on title threads; target binds wait on the
  textures' lock (C2T made it an `RwLock`).

## 2026-12-01 W3 as built: inline recording, barriers, indirect, submission
- Branch `worktree-agent-ac528e17562fba65e`; 50 `core2::`/`fence::`/`queue::` tests pass on the
  card, W3's 28 also under the debug layer.
- First runs: core2a a host list did not close (a refused barrier sync); core2b (debug layer)
  62 s at ~11 fps, then `indirect::job` set a table before any heap (fix `Recorder::heaps`); core2c
  `AccessAfter UNORDERED_ACCESS` on a non-UAV texture (fix `barriers::allowed`); core2dbg
  `SyncBefore RENDER_TARGET` with `AccessBefore UNORDERED_ACCESS` (fix: `ACCESS_SYNC` table).
- Found: a raw UAV of a whole 4 GiB buffer bound through a table reads 0 in a read-only program
  (driver 621.24); the patch pass reads through 512 MiB piece views.
- Kept: memory-value waits met by submission order on one host queue (no host fence waits).

## 2026-12-01 W2 as built: the core 2 lowering (`core2-v1`)
- Branch `worktree-agent-a188f8a594854cdfb`. Records decoded on the card, title memory through
  4 GiB UAV windows, root constants only. Corpus: 26,084 of 26,084 translated; mesh 8,694 of
  8,765 validated (the 71 over 32 KiB of outputs fail in core 1 too); "core 2: binds" 0.
- Tests on the card (6), including core 2 reading equal to core 1 dword for dword.
