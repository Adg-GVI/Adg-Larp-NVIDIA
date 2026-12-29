# What bandaid and vodka have that core 3 took (frame time)

github.com/dasidk/bandaid at c42c70b (2026-12-18) and github.com/skuza-oss/vodka at da4549a (v0.8.1, 2026-12-19), read
against our main 27a1316 (C3BV). Both are sibling forks of larp, GPL-3.0-or-later as ours; each port names its source in
its module. Only frame time and processor time are judged here, and only changes that leave the picture as it is. Most of
what makes them fast was in our tree already (dropit-ports.md, lmb-ports.md, core3-sixty.md): of 78 parts looked at, 17 were
new, exact and worth a try.

## What is in

Each is a cut of `sixty.rs`, a word of `LARP_SIXTY_CUTS`, and may change at any moment of a run. `bv` stands for all of them,
`base` for the set without them, `-word` takes one away. Each writes a line `c3bv <name>:` every 5 s in a run that has it
in any state (`runlog.py dropit <tag> [name]`), whose `check=` must say ok.

| Cut | What it saves | After | On |
|---|---|---|---|
| `weigh` | The longest recording items are the ones whose binds a companion takes | ours | yes |
| `place` | The fed heap's bytes written straight into the card's memory, without a lock | bandaid | yes |
| `rtread`, `gap` | A ray-tracing build's description read whole, its sizes kept; the question whether memory is the card's answered without a lock | bandaid; vodka | yes |
| `binder`, `plain`, `spans` | A bind names buffers and plain views from what the thread keeps | bandaid; bandaid; vodka | yes |
| `diff` | Only the changed blocks of a buffer object go up | bandaid | yes |
| `slots`, `held` | No lock for slots without a texture; no waiting for another thread's pass | vodka; bandaid | yes |
| `xma`, `reverb`, `scratch` | Sound decoding, the convolution reverb, the storage workers' buffers | vodka; vodka; both | yes |
| `opus` | Opus packets that come again | bandaid | no since C3CH3: bursts of decoding inside the sound's mix |
| `blocks`, `near`, `rtpool` | A lock for each global table; what a bind reads of a translation beside the stage; ray-tracing buffers used again | bandaid | yes |
| `boost`, `still` | A thread raised for the longest item; the driver's background compiling stopped | bandaid | no gain |

Without a cut: the frame ring's pages (`LARP_FRAME_RING_PAGES=0` for the title's own), the audio blocks' zeroing
(`LARP_MIX_ZERO=0`), ray tracing's counters off the bus, the flight tables' hasher, the globals on lines of their own, no wake
of the storage workers for an empty submit, and the process kept out of Windows' power saving while its window is behind
(both bandaid's).

## What they gain

suburbs-south, frame generation off, 2144x896 enlarged to 4296x1800 (the data copy of the benchmark: DLSS Performance), `lod_scale` 2; the states change every 5 s within one run. The error is
twice the standard error.

| Run | State | Frame | 99th percentile | Frames over 100 ms |
|---|---|---|---|---|
| c3bv5, 8 passes | `base` | 52.42 ms | 85.1 ms | 3.3 a minute |
| | the ports without `place` | 51.01 ms (-1.41 ± 0.90) | 91.0 ms | 5.9 a minute |
| | with `place` | 49.29 ms (-3.13 ± 0.97) | 75.4 ms | 1.4 a minute |
| c3bv6, its first 392 s | `base` | 52.39 ms | 89.0 ms (presents) | |
| | all of `bv` | 50.47 ms (-1.92 ± 1.79) | 77.8 ms (presents) | |

| c3bv7, 9 passes, no warnings | `base` | 52.51 ms | 91.3 ms | |
| | without `blocks near rtpool` | -3.46 ± 1.60 | 79.1 ms | |
| | all of `bv` | -4.19 ± 1.33 | 81.1 ms | |

What moved in c3bv5 and c3bv6, in milliseconds a frame (c3bv5, `base` to all of `bv`): preparing a submission 18.9 to 6.6, the
submitting thread 26.3 to 20.8, the title's present call 7.0 to 3.2, recording on all threads 135.6 to 104.8, the longest item
21.0 to 14.4, binds 48.0 to 32.1, announcements that go through the feed 18,399 to 9, the whole process 635 to 587. The frame
falls by far less than its parts: the title's update tick and its jobs lead it (dropit-ports.md).

`side` (dropit-ports.md) was suspected in c3bv3 (+1.50 ± 1.14 ms); c3bv6 compared the ports with and without it: 0.11 ± 1.80 ms.
It stays on.

## Which items `long` queues (`weigh`)

`crates/larp-gpu/src/weigh.rs`, ours (idle while `long` is off, core3-cpu.md); found while reading how the forks queue every list. `long` gives eight slots to the
recording items that took longest. It counted an item's wall time and gave the slot marked longest ago to a newcomer. Lighting
begins first of all, so its mark was always the oldest: marked in 30 % of the lines of run c3lmb31, one that only waits in
59 %. Now an item is weighed by its own thread's processor time, and only a heavier one takes a slot. A queued item weighs
what it took before it was queued, scaled by how what is left of it has changed since.

Line `c3bv weigh:`: `marked=` names the eight with their weights; `nothing_off` and `again` stay near 0.

**`boost`** (off) raises the thread of lighting's item or the ray-tracing instances' to the highest level while it runs, after
bandaid's `LARP_LPT_BOOST`. It gained nothing (c3bv2: 0.5 ms slower than without it, within the error).

## The frame ring

`apps/larp` raises the title's frame ring from 216 to 384 pages of 128 KiB (after bandaid's `LARP_FRAME_RING_PAGES`). The title's
threads stood 1.1-3.5 ms a frame for a page the card had not let go yet; with 384 none does.

## Audio blocks' zeroing

The title clears its mixing blocks with stores past the caches and then reads them. A patch of 32 bytes clears them in the
cache (after bandaid's recompiled function). No figure of its own: it is part of the mixer's fall in "What they gain".

## The fed heap written in place

Cut `place`, `crates/larp-gpu/src/heapfeed/place.rs`; written for C3DROPIT, never flown, and rewritten here after bandaid's
`LARP_REBAR_FED_HEAP`. The fed graphics heap lies in card memory the processor maps, and an announcement writes its bytes there
itself: no copy on the copy queue, no upload memory and none of the feed's lock.

- Where the heap lies is chosen as it is made: mapped if any state of the run asks for the cut. The cut then chooses for each
  announcement.
- Ranges the card itself writes keep going through the feed, as does whatever a queued copy still covers. A word for each
  4 KiB holds the newest submission with a queued copy there; of two threads that announce the same bytes the later one waits, so it
  reads the title's memory after the other wrote. (bandaid leaves that race open.)
- **Only ranges that meet wait** (cut `apart`, C3CPU). Each 4 KiB had a lock, held until the bus had taken the bytes; 17,600 announcements a
  frame of 2.1 KB lie side by side in them, so threads stood for each other with nothing to wait for. Now each 4 KiB has eight places for
  the ranges being written, a thread waits only for one that has a byte of its own, and a store fence (not a wait for the bus) keeps what
  it tells afterwards behind the bytes. c3cpu14, off against on: the title's threads in these writes 23.25 to 10.65 ms a frame
  (+- 1.28), the recording threads 1.31 to 0.49, the packet job `0x1425d7f80` 12.6 to 8.0 (+- 1.0); 0.11 waits a frame (`met=`), never for
  a place (`full=`).
- An announcement returns when its bytes are written, and the title tells the card to go on only after that, so a submission
  waits for no writer. The file's head has the whole argument; its test tries every order of the steps.
- Line `c3dropit place:`: `inplace` against `queued`, `why_copy`, `write_rec_ms`, `write_other_ms`, `heap=mapped`.

## Globals apart

`crates/larp-gpu/src/apart.rs`, ours. The recording and job threads ask some globals at every bind, draw and announcement that
change once a second or never (the cuts on now, the fed heap's range, the frame's number). The linker had laid them beside
counters every thread writes, so each write took the line from all readers. Each now has 128 bytes of its own.
Run c3bv3's places: 14.2 ms of threads' time a frame at loads and stores of our globals, 2.65 of it at the cuts alone.
Run c3bv5, the same measure: 9.1 ms, and the cuts are no longer among the ten dearest.

## A card that stands

A removed device's fences read as the highest value before the device names its removal. The relay took that for done, landed
flights the card never ran and told the title so; `lost::gone` asks first now. (Seen as the user's remote desktop session
connected under the running game in c3bv6 and the display switched. That loss is not a fault of ours: the user, 2026-12-22.)

What a card that stands or is lost says (`crates/larp-gpu/src/host/lost.rs`, every build, silent in a clean run):

- `card wait:` after 4 s, before Windows resets the card (10 s here): per host queue what was sent and done, the pictures' four
  numbers (`shown` behind while `ready` and `beat` are not: a Present stands), then the flights in the air with their pipelines.
- `card watch:` at the removal, from a thread that sleeps on a fence value no signal has: first what the fences say, then
  the device's reason; the run then ends at once. `probes\Run.ps1` knows Windows' own words for a removal too, and puts
  Windows' records of the hang and the reset into `device-lost.txt`.
- `window: the display is now WxH` at each change of the display. A run that has one does not count.

## The driver's background compiling (`still`, off)

`SetBackgroundProcessingMode` with measurements off stops NVIDIA's threads that compile the pipelines again in the
background: 39 to 6 ms of processor time a frame (c3bv4). The frame stays the same (48.16 against 48.25 ms, four passes each). Two
things weigh against each other there: the processor is free of that work, and a pipeline the driver has not compiled a second
time costs twice as much to set (12.0-12.5 ms a frame in `SetPipelineState` against 6.1 for the same pipelines, c4still1 and c4early1).
- The work goes on through every run (0.4-2 processors in each of the c4 runs) and is not to be ended by asking: with
  `COMMIT_RESULTS_HIGH_PRIORITY` (developer mode) the driver answered after 11, 25 and 94 s that it was done and wanted to measure more
  each time (c4finish1); the ask is taken out.
- What is made seems to last: a new form of the programs costs less to set from one run to the next (c4mesh1, c4early1, c4finish1).
- Turned on and off every 5 s it looked like a gain (c3bv3), and three seconds after it was allowed again six recording threads stood
  676 ms inside the driver, once; no run that leaves it alone has a driver call over 150 ms. So `still` stays off and is not to be
  turned on and off in a run.

## Ray-tracing builds (`rtread`, `rtpool`)

`crates/larp-gpu/src/rt/reads.rs`, `rt.rs`; after bandaid's `rt/opt.rs` and vodka's `rt/prebuild.rs`. The title's build calls
run on the recording item a frame waits for longest (c3lmb31: 8-11 calls a frame, 589-745 us each).

- **Whole reads:** a description (80 bytes), its inputs (24), a geometry (56) and a post-build ask (12) are one guarded read each.
  Where that fails the fields are read one by one in the old order, so a refusal keeps its reason.
- **Kept prebuild sizes**, by everything D3D12 lets the prebuild look at: level, flags, count and, per geometry, flags, formats,
  counts, stride and whether each address is null; compared whole, 16 shards of 1024 shapes. The first 64 kept answers and one in
  256 after are asked of the driver too; a difference takes the driver's answer, warns once and ends the keeping.
- **The kept place:** a structure built again at its record's size goes where the record says, without asking the title's arena;
  only while the title's range stands (`rt::freed`).
- **Line** `c3bv rtread:`: a call's time by part; `sizes_kept` and `places_kept` above 0, `differed=0`.

**`rtpool`** (`rt/spares.rs`, after bandaid's `LARP_RT_TRANSIENT_POOL`): the decoded inputs, the instances' descriptions and the
scratch of a call go back to a pool as their list is reset, when they were destroyed before; at most 64 MB kept. Same line:
`buf_again` against `buf_made`; c3bv7: 9 of 9 buffers a frame come from it, the calls 1.59 to 1.41 ms.

**Its counters off the bus** (no cut): only diagnostics builds read the ray-tracing programs' counters, so the others keep that
buffer in the card's memory (`rt::make_ready`; line `c3bv rtcounts:` once).

## The gap between taken buffers (`gap`)

`crates/larp-gpu/src/regions/gap.rs`, after vodka's `TakenGap`. Every read of title memory asks whether it meets a buffer the card
owns. A look at the map that meets none finds the stretch between its two neighbours; the thread keeps its last four with the
number of the last publish, read before the map, and answers a later ask inside one with one atomic load. Every take and release
publishes a new number before the map's lock goes, so a stretch is never older than the map. Line `c3bv gap:`: `by_gap`, `by_map`.

## The bind path: `binder`, `plain`, `spans`, `near`

None changes a byte of what is bound. `LARP_PLAIN_CHECK=1` takes both ways for every entry and compares them (`different=0`).

- **`binder`** (`descriptor/binder.rs`, after bandaid's `placed_buffer`): the title's binder (`0x144d9dce0`), its compute twin
  (`0x144e32500`) and its maker of pending views (`0x144d9f200`) build a buffer's descriptions in one pattern: besides the address
  only seven words vary (resource words 4, 5, view words 0, 6, 7, 8, 12), the rest is fixed or padding. A thread keeps 512 shapes' numbers
  by those seven where the general way hashes 29. Off the pattern: the general way. Line: `kept` is nearly all of `views`.
- **`plain`** (`draw/plain.rs`, `descriptor/stage/plainviews.rs`, after bandaid's plain views and `stand_idle`): a staged view is
  judged once, as it is made, and is plain where a list that reads it has nothing else to do: a view of nothing, of a buffer in
  the fed heap, of a texture the card never writes, of a texture the registry took. A build of a transient table names those from one read
  of the record; a list that stands under the bind's own counts is read where it lies. A plain texture is not noted by name, so
  the order between queues waits for the whole flight there. Line: `slots bytes constants` against `other_way`, `idle` against `lent`.
  And (cut `holds`, C3CPU) a buffer view whose copy the list has only to hold: `other_way` 42,800 to 19,200 a frame, the draws' table build
  30.7 to 27.9 ms by the metered clocks (c3cpu13); with `LARP_PLAIN_CHECK=1` about 15 million entries compared every 5 s, none different (c3cpu14).
- **`spans`** (`shadow/spanned.rs`, `draw/spans.rs`, after vodka's `Memo` ranges): the table of title buffers answers with the span
  its answer holds for, and a list keeps 16 of them; they go with the memo's other answers (`stage::seq`, the frame, the list). Only
  a registered buffer whose copy is made gets one. Line: `a_frame`, the look-ups under the table's lock: 6,664 to 734 (c3bv2).

**The bind's reads** (`near`, `pipeline/host.rs` `Near`, after bandaid's `LARP_BIND_PLAN`): a bind read four fields of a stage's
translation, behind the shader's allocation and cold at each of some 36,000 stages a frame; they are copied beside the stage.
bandaid counts 1.3 ms a frame of its recording threads for it. Theirs also lays the root views out flat, which our kinds of
root view (openings, inputs, counters) do not fit. c3bv7: `checks` of the draws 2.74 to 2.48 ms
of threads' time a frame, `user` not lower (6.36 and 6.59): no gain shown.

## Global tables, a lock each (`blocks`)

`apps/larp/src/hooks.rs`, after bandaid's `LARP_LOCK_SHARD`. The title writes a block's shared table at its first bind of a frame, with
no lock; ours kept every other thread out of all 62 blocks meanwhile (c3bv5: 41.5 first binds and 12-13 waits a frame, 0.6-1.8 ms
of the recording threads parked). Now a block has its own lock. No block's setter binds another (763 functions under the 60
setters walked in the title's code; calls through pointers are not in that walk), so none waits inside another. Line
`c3dropit locks:`, c3bv7: `global_waited` 14.5 to 1.4 a frame, `global_wait_ms` 4.46 to 0.82, `global_inside` 0. The three
newest together: -0.73 ± 1.53 ms of the frame, within the noise.

## Buffer objects, small tables and locks on the submit side

- **`diff`** (`shadow/changed.rs`, after bandaid's `LARP_BUFOBJ_DIFF`, `_WATCH`): as a write lock closes, the object's bytes are compared
  with a copy of what last went up, and the blocks of 256 bytes that differ go up, taken from that copy.
  - At most 256 MB of copies; past that, after an upload made elsewhere, an unreadable page or no upload memory: whole. More than half
    changed 4 times in a row: whole for 32 closes.
  - Uploads keep their order on the copy queue; bytes that change while theirs waits are written into it.
  - Over 128 pages the kernel's write watch names the pages to read. Every 64th such close reads the rest too: a change the
    watch did not name is sent, warned about, and ends the watch's use. Line: `missed` must be 0, `sent` against `asked`.
- **`slots`** (`texevents/shown.rs`, after vodka's `shown`): a count per slot of the registry entries that name it; at 0 the registry's
  lock is not taken. An entry is counted before it goes in and until after it is out, so a 0 is never wrong.
- **`held`** (`queue/held.rs`, after bandaid's `LARP_OPT_RELEASE_HELD`): a queue call, the thread after a landing and the memory watcher
  leave a word when another thread runs the held work, and go on; the holder looks again after it lets go. Signals of a
  fence, presents and a queue's release still wait. Line: `went_on` above 0, `waited_us` near 0.
- **Flight tables** (no cut, after vodka): `Pending` and `Flights` of `shadow.rs` use `host::FastMap`; nothing walks them.

## Background processor work: `xma`, `reverb`, `opus`, `scratch`

The same bytes and samples as without them. Counters and lines: `larp-hle` `modules/bv_cpu.rs`.

### xma

`larp-formats` `xma/wide.rs`, after vodka's `xma.rs`: samples rounded and windowed eight at a time, no fused operations; bits from a
64-bit reservoir; a frame's number in its packet known from the frame before (`Walk`), counted anew after a change of packet, buffer or
header. 15.9 to 11.5 us a frame (c3bv2). Left out: vodka's rule for packets in which no frame begins (it changes behaviour).

### reverb

`larp-hle` `dsp/wide.rs`, after vodka's `group`: four partitions added while the sum stays in a register, the 1024-point transform's
butterflies four at a time (AVX2), the operations and their order as in `real.rs`. 149 to 118 us a block. Works with the cut `audio`.

### opus

`larp-hle` `apu/repeat.rs`, after bandaid's `opus_cache`. A decoder's samples follow from the packets since its start and the thread's
denormal bits; each stream keeps a 128-bit chain of those, and a packet that comes after a known chain with the same bytes is
answered with the samples kept (256 MB at most). The decoder gets the answered packets late, in order, at most 32 behind. Saved are those still
late at a reset (`spared`): 39.8 to 33.9 us a packet. **Off by default since C3CH3**: a packet it cannot answer pays for up to 32
at once inside one mix (about 1 ms of its 5.3), to spare 3.5 % of one core ([chapter3-play.md](chapter3-play.md)). Its line is in every run: `worst_us_old` is the longest packet.

### scratch

`larp-hle` `dstorage/scratch.rs`, after both: a storage worker keeps its source and intermediate buffers (1 MB each at most)
instead of making and zeroing them for each request; a request sees only bytes read or written for it. About 95 % reused.

`larp-gpu` `mips/readpool.rs`, after vodka's `Memory::for_read`: the buffers mip levels are read into (70-85 MB a second while
streaming) come from blocks earlier reads gave back, 64 MB at most, and a plain read goes straight into one. A buffer is looked
at only once each of its bytes has landed without a failed request; what a request leaves of its bytes is cleared. In the line:
`mips_reused`, `mips_not_zeroed_mb`, `direct_mb`.

## What is not taken, and why

Read in both trees; "theirs" is a claim of theirs, on other PCs and scenes.

| Item | Whose | Why not |
|---|---|---|
| Tables' words at the records' own places (native tables, their persistent tables once a version, fill words, flush in one run) | bandaid | The largest thing left: about 20-30 ms of the recording threads' summed time a frame by their design (inferred). Our translated programs read tables another way, so every shader would be translated again |
| Mesh programs that say their own counts; exact rules on translated instructions; root signatures with fewer rights or one shape | both | Card time or a small part of the bind; each makes pipelines again, up to all of them (about 38 minutes). The first two measured since: no gain ([core3-card.md](core3-card.md) "A second form of the programs") |
| Decompressed zlib blocks kept on the disk | vodka | Needs 32-64 GB of disk for a drive's worth; `keep` (lmb-ports.md) holds 2 GB of them in memory |
| Lighting's item split into three or four | both | About 1,000 lines on the title's inner globals. With `weigh` lighting is no longer what a frame waits for |
| Deferral by list on a shared pool | vodka | Their own notes show two of its forms losing a frame a second; our companions' waits are 2-3 ms already |
| Executes joined in one submission; our lists inside the submission's own; one clock mark a submission; large submissions split | both | 0.2-2.5 ms of the submit thread each (inferred), which the frame does not wait for: it hides behind the recording |
| Audio decoded ahead on helper threads; a helper for the mixer | both | Moves the work to a processor that is full; the title's mixer would wait at priority 15 |
| Our own job queue in place of the title's futexes; spinning waits | both | They ship it off or took it back. In our samples those waits are not processor time |
| A real compute queue for our second queue | vodka | Built and measured since: no gain ([core3-card.md](core3-card.md) "The title's compute queue") |
| Vector copies in place of `rep movsb` for reads in place and writes to the card | both | Measured on the card: 2 KB from six threads take 530-550 ns every way (`rep movsb`, vectors, streaming stores, any fence): the bus sets the pace |
| A stage's own table lists kept; plain slots for textures the card writes | bandaid | Not counted how often the first is made (`own`, 7.0 ms of threads' time, is mostly the loop over 67,600 tables), nor why 40,600 entries a frame go the other way. The two to count first in a next round |
| Pieces found faster; small refreshes on one thread; copy sends joined | bandaid | 0.1-0.4 ms of the submit thread each (inferred), which the frame does not wait for |
| The ray-tracing instances' table kept between calls | bandaid | At most 0.1-0.2 ms (inferred); how long it stays the same is not counted |
| The process above normal; large pages | bandaid | Raises whole worker pools; needs a right of the user's account. No figure in either tree |
| Narrower barriers, faster acceleration-structure flags, depth twins only when out of step | both | Card time, which the frame does not wait for (idle 21 of 52 ms); a missed case shows in the picture |
| About thirty of the title's functions rewritten | bandaid | The hottest takes 0.4 ms of one thread; some are not exact to the bit |
| Replacements of foliage, people, hair, fog, light march | vodka | Inexact, or taken back there for faults |
| Fast hints on floating point, no bound on offsets | bandaid | Inexact, or a device loss (dropit-ports.md) |

Leads that are not about frame time: both patch title+0x5267747 so the audio mixer never leaves a lock taken (a hang of
theirs, not seen here); a write into a persistent table while a queued draw of ours still names it is not looked for here
(bandaid saw hair lit wrongly by it).
