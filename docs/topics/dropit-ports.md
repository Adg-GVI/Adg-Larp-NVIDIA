# What DropItLikeItsHot has that core 3 could take (frame time)

github.com/RicerBoy/DropItLikeItsHot ("larp-dilih") at 2409bb1 (1.3.2, 2026-12-10), read against
our main 1194ae0. It is a sibling: both trees fork larp, so its modules have the same neighbours
as ours and port file by file. GPL-3.0-or-later, as ours; each port names its author. Only frame
time is judged here, and only changes that leave the picture as it is. **All groups below are ported,
each behind a cut; those that gain together are on by default** ("What is in", "What they gain").

How sure a line is: **both** = its code and ours were read; **notes** = its module or switch notes
were read, and ours was searched for the same thing; **list** = only its switch list or change log.
"Theirs" figures were measured by them on other PCs and scenes: a reason to try, not a forecast.

## Where our frame goes

c3beat1 (2026-12-07, `suburbs-south`, ray tracing on), the passes with our default cuts
(`...+long+pace`), means or medians a frame:

| Part | ms | Note |
|---|---|---|
| Frame | 42.4 | |
| Recording span `rec_active` | 27.4 | spread evenly it would be 17.1 (`rec_even`) |
| Submit thread `submit` | 27.5 | `feed` 9.8, `frame_wait` 8.0 (our `pace`), `textures` 4.8, `execute` 1.2 |
| Heap pass `heap_pass` | 7.5 | once a frame, on a recording or title thread |
| Card busy / idle | 25.4 / 16.8 | the card is not the limit at 42 ms; it is at 16.7 |

- **Long heap passes:** 530 of 16 ms or more in 4.5 min (6,606 frames, all cuts), 48 of 50 ms or more, the longest 202 ms. About half of that time makes host
  copies (`mirror_made`), 38 % is off the processor.
- **Lighting alone at the span's end is mostly gone.** 8.3 ms in c3paths1, which ran without `long`; 1.1 ms with it (all items: `rec_tail` 4.2).
  `core3-sixty.md`'s ranking predates this.
- These are older runs. The first port's run must show the baseline again before it is judged.

## What is in

Every cut is a word of `LARP_SIXTY_CUTS` (`sixty.rs`), so `Run-Bench -Passes N -Cuts ...` turns it on
and off inside one run; `sixty::cut_asked` says whether any pass uses it. Each part writes a line
`c3dropit <name>:` every 5 s, whose `check=` must say ok; `runlog.py dropit <tag> [name]` gives their
medians by pass. **On by default** (`sixty.rs` `CUTS_DEFAULT`): `pass quick slabs ahead order side wake
denorm join bind locks stream audio tex level`, `place` since C3BV and `rtwaits` since C4RTJOIN. Off: `objplace`, `lean`,
`sweep`, `waits`, `ready`.
`LARP_SIXTY_CUTS=marks+feed+jobs+runs+long+pace+picture` runs without any port.

| Cut | Line | Where | Differs from theirs |
|---|---|---|---|
| `pass` | `pass` | `passahead.rs` | No submission of its own: the pass fills a host list that never runs, and the first list that asked takes its steps. Every submission with such a list catches up, changed copies and ended views included. A pass not begun after 20 ms is made by the submitter |
| `quick` | `quick` | `draw/heapquick.rs`, `host/heapspans.rs` | The held copies are one set of layers, made anew every 16 passes; what an ended layer held last is freed on the thread `larp-held-go` (freed by the pass, a jump's thousand buffers stood it for 191-224 ms: c3dropit2) |
| `slabs` | `copies` | `copyslab.rs`, `onemaker.rs` | 1 GB on the card at most as theirs (512 MB until C3HUNT, [card-memory.md](card-memory.md) "Copies past the heaps' bound"), 256 MB in the PC's memory |
| `ahead` | `copies` | `bufahead.rs`, `heapahead.rs` | A copy waits in a table of its own until the first ask, so one let go was never used; at most one empty heap a kind (theirs grew 100-120 MB a minute) |
| `sweep` | `copies` | `host.rs` | - |
| `place`, `objplace` | `place` | `heapfeed/place.rs`, `host/mapped.rs`; `shadow/objdirect.rs` | Rewritten without a lock by C3BV: [bv-ports.md](bv-ports.md) "The fed heap written in place". `objplace` as it was |
| `lean` | `lean` | `host/lean.rs`, `heapfeed/takewait.rs` | - |
| `order` | `order` | `larp-gpu` `itemorder.rs`, `subrender/order.rs` | Weights are each item's own processor time, not a table; an item whose body waits for others keeps its place |
| `side`, `wake`, `denorm` | the same names | `threadset.rs` | `side` takes the `larp-rec-N` companions too |
| `join` | `join` | `larp-hle` `joinwake.rs` | Counts only, in passes without it |
| `bind` | `bind` | `bindfast.rs`, `draw.rs` | - |
| `locks` | `locks`, `cells` | `regions.rs`, `descriptor/*`, `subrender/cells.rs` | - |
| `stream` | `cpu` | `larp-hle` `dstorage/*`, `larp-formats` | Expect little in a warm bench: the store answers most requests |
| `audio` | `cpu` | `dsp.rs`, `apu.rs`, `larp-formats` `xma/*` | No worker threads: the title's mixer (priority 15) would wait for a thread of ours |
| `tex` | `tex` | `texearly.rs`, `texheap.rs`, `wckeep.rs`, `pipeline/make.rs` | Textures are given as their read lands, before detiling; 4,096 may wait for their submission, 256 until C3HUNT (the same, "Textures made ahead at a jump") |
| `waits` | `card` | `barriers/chain.rs` | The host list's `Deref` ends a chain and records what is held: work goes through `list.list`, pure state through `quiet()` |
| `rtwaits` | `card` | `cardwaits.rs` | Compute is named before the barrier after a build that copied positions; on by default with `rtjoin` ([core3-card.md](core3-card.md)) |
| `level`, `ready` | `prio=` of the sixty line; `ready` | `sixty.rs` `jobs_priorities`; `itemorder.rs` `pop`, `subrender/order.rs` `take` | From LarpCeption, next section |

### From LarpCeption (C3READY)

Read in github.com/larpalpatin/LarpCeption at a521335, GPL-3.0-or-later.

- **`ready`:** each time a recording thread comes for an item, under the ring's lock (the call at title+0x43c42ac), it takes the heaviest item that can run if
  the next one still waits, or if it is 3 ms or more and heavier than the next. The rest keep their order; nothing crosses the null that ends a thread's
  batch. Two of the eight threads always take the ring's own next item, the ones `order` sends first counted too, so every item is begun in the end
  (`no_batch_stands_still`); theirs froze without it.
- **Why items wait** (title code): the counter in an item's first word is signalled by a job (`FUN_1425d8000`, `FUN_1400317f0`), once and for all that wait;
  the draw lists of one object share it, up to 20 of them (`FUN_140137420`, `FUN_140137470`). c3dropit4: of ~58 items a batch ~30 still waited when it was sorted. So the job
  workers' priority sets how long the recording threads stand.
- **Differs from theirs:** weights are this run's own; slot 90, whose body waits for such jobs, never goes ahead, nor, without `grouponce`, one whose body waited 0.5 ms in
  its last 512 runs; their first eight takes of a batch are left as they are, ours follow the rule from the first (`order` has sorted them).
- **Command memory:** of the title's 216 pages of 128 KiB items share 46 past what each has by its place (384 pages now, [bv-ports.md](bv-ports.md) "The frame
  ring"); one waits at title+0x4d9f49c when they are gone and gives its own back only once every earlier item is submitted (`FUN_1400049b0`, `FUN_1407d1550`).
  So `ready` sends nothing ahead with under 4 left (`short=`). The order line, `ready` on or off: the least left (`least_spare=`), the waits (`memory_ms=`).
- **The earliest item always has a thread** (C3FREEZE, `itemorder.rs` `must_begin`; with `order` or `ready`): a thread that comes for an item while all others
  are in items later than the earliest one not begun takes that one. The render thread submits in the phase list's order (`FUN_1443c38a0`): it marks an item
  as the one whose turn it is (bit 25 of the item's word at +0x28) and waits for its end; the callback of a submission (`FUN_1450bb3f0`) gives back its
  segments. In the title's own order that item is always begun; sorted, all threads could stand in later ones for its memory. nightwin1 froze so in its first
  world frame: all eight threads at title+0x4a19 (the wait of an item whose turn it is not), the render thread at title+0x43c3d5d. A check of the memory left
  at the sort cannot prevent it, as the items take their segments while they record. Line `c3dropit earliest:`: `earliest_kept` times it went before the
  ring's next, `most_later` threads in later items (always under `threads`; c3freeze1: 1,750 of 234,575 items, 7 of 8).
- **`level`:** with `jobs`, the title's job workers run at normal, not below it; the title's own is 2.
- **Measured** (c3ready1: suburbs-south, 7 passes, the state changed every 5 s, passes 2-7 judged, window in front throughout; `runlog.py windows`): against
  the default set, `level` -1.75 ms a frame (+-0.96), frames over 50 ms 260 -> 200 a minute, the update thread's job waits (title+0x509898d) 25.7 -> 23.9 ms;
  `level+ready` -1.64 (+-0.84), so `ready` adds nothing (+0.12 +-0.93). `ready` does shorten the recording: its wait at title+0x43c433c 22.7 -> 15.5 ms, the
  longest item starts at 0.31 of the span, not 0.36, but the frame does not follow. `level` was faster in all 6 passes (-0.9 to -2.4 ms), a third of it in
  frames over 50 ms; the states' labels shuffled within each pass gave as much in 0.7 % of orders, so its error is +-1.5 ms, not the +-0.96 the fit prints. So
  `level` is on by default and `ready` off.
- **Not taken:** their storage workers below normal. Ours hold the scheduler's lock and buffers' while they unpack; on a full processor one would keep the
  title's threads waiting. Their lighting split and raised lighting thread are not taken either.
- **The crash recorder** (`LARP_D3D12_DRED`) is off unless asked for, and `0` means off: theirs never sets it, ours did in every script
  ([workflow.md](workflow.md) "Debugging a removed device or a hang").

**One maker at a time, behind no cut** (`onemaking.rs`, `heaps.rs`): an upload arena of `texevents.rs` or `pieces.rs`, and a heap of `heaps.rs`, is made by
one thread while the others wait for it. Each thread that met a full one made its own before: 14 heaps at once beside a frame of 1537 ms after a jump
(c3dropit3; the same at two world loads with every cut off). Who asked is read from the code: the streaming threads and the title's `resource::unmap`. The
`copies` line says whether it holds: `heaps_asked` at most 4 where `heaps_waited` is 5 or more, and no `unmap`, `execute_x` or `heaps_top_ms` of 400 ms beside
it. It does not touch the 200-360 ms hitches of other calls after a jump. It acts in every pass, so it shows only between runs.

### Passes over every slot (C3HUNT)

- **What a pass looks at:** the slots the title wrote since the last look, those whose view a release ended (`descriptor::ended_in`) and those whose memory a
  change of host copies meets (`stage::changes_in`). Of the last two it is told by logs (`descriptor/told.rs`). At a heap's first pass, and once a log no
  longer holds all that came since, it looks at every slot. The submission waits for it all the while, and has to: a slot looked at a frame late reads a
  released buffer's copy, or another's bytes.
- **Fault:** the logs held 4,096 changes and 16,384 views. Of 300 runs' logs, 50 runs have 440 such passes past their first 90 s, 212 ms in the middle and 350
  at most, some 110,000 slots nearly all as they were: at changes of upscaler and jumps (c3ehook4, c3hunt12). The
  changes run over, as a texture made at an address or let go tells up to two, and a change of upscaler does both to 1,500. **Seen in c3hunt24:** a jump
  with `heaplog=0` told 6,083 changes, `all_each=changes(6083of4096,...,30238slots,67.7ms)`; one with 1 told 4,120 and no slot was looked at for it.
- **Now** 65,536 each, 1 MB and 256 KB, taken as they fill. A making that asks whether a change met it still looks through 4,096 at most (`met_since`). The
  ranges the changes meet are found in one walk (`Watches::meeting`), not one a change. **Switch:** a trial's `heaplog=0`, the lengths and the walk as they
  were.
- **Line `pass`, dev builds:** `all=` passes over every slot, by the log that lost (`all_first=` `all_changes=` `all_ended=` `all_both=`, `all_each=` with
  what was asked of each log), `all_spared=` the passes told more than the lengths before that looked at the named slots alone, `all_spared_caught=` the
  catch-ups (after one the next pass is told little), `send_top_ms=` the longest at a submission, `all_slots=` (over a run the
  sum of `heap_pass_all`), `told_changes_top=` and `told_ended_top=` against `log_changes=` and `log_ended=`, `told_points=` those of one address,
  `names_top_ms=`, and `picks_wait_top_ms=`: standing behind another thread's look (256 to 333 ms in four runs, beside one over every slot).
- **Who has that lock:** `picks_wait_by=<ms>:<who waited><<who had it>(<ms>,<slots>,<host slots made>,<host copies made>:<ms>,<of them committed>:<ms>)`,
  the longest wait, and `picks_held_top=` the longest hold. `pass`, `catch-up`: the thread `larp-heap-pass`; `submission` a submission's look at the slots written
  since, `submission_takes` its taking of what was found, `submission_makes` the pass it made itself, none begun in 20 ms; `pass_in_a_list` a list's thread.
- **Waits so far:** 70 and 49 ms at a world's start, behind a pass inside a list; 16-46 at frame resets; 93 and 99 at two jumps, holder unnamed ([card-memory.md](card-memory.md)).

### What they gain

`suburbs-south`, the default set against the cuts before it, passes in turns in one run, ms a frame:

| Run | Passes | Settle | Look | Route | All | p99 | Over 100 ms a minute |
|---|---|---|---|---|---|---|---|
| c3dropit4, no frame generation | 3 : 3 | 49.9 -> 45.4 | 45.2 -> 42.1 | 59.6 -> 47.9 | 54.0 -> 46.0 | 109.7 -> 87.2 | 18.4 -> 5.0 |
| c3dropit3, frame generation 2x | 4 : 3 | 46.2 -> 40.5 | 44.2 -> 37.0 | 55.2 -> 44.3 | 50.8 -> 41.8 | 107.2 -> 77.6 | 16.9 -> 2.6 |

- **Size:** 5-8 ms with the phases alike, once the other load on the PC and the window's place are held (a window behind another costs 3-10 ms; c3dropit4's
  was behind in most of passes 3-7). Equal passes differ by up to 7 ms. On a quiet PC expect nearer 5.
- **Where:** the recording's span (-4 to -8 ms), then the submit thread (-3 to -5); the title's render and update threads do not change.
- **No gain seen:** `waits`, `rtwaits` (c4waits1: -0.27 +- 0.95 ms with both, the card busy 21.7 ms either way), `sweep` (never acted). `lean` and `objplace`
  can win 0.5 and 0.7 ms at most, less than a run can show.

Rules that follow:

- **`objplace` in any pass changes every pass of that run:** the buffer objects then lie in mapped card memory throughout and bypass the slabs. Judge it in a
  run of its own. (`place` maps the fed heap for the whole run too; the feed under its lock costs the same there, 0.12 us an announcement in c3bv2 and c3bv5.)
- **`slabs`, `ahead` and `tex` act at first makings,** and what one pass makes stays for the next: judge them by the cost a making in their lines, not by
  frame time at one spot.
- **`waits` is judged by list, queue and frame card time,** not by the zones: a zone's stamp stands before the barriers a chain holds, so a pass's wait is
  booked to the next zone.
- **`pass` with `side`:** the pass's thread runs at normal, and a submission waits for a pass that has begun. Compare `stood_ms` and `stood_max` with and
  without `side`.
- **In `State::heap_pass` the parameter `frame` is a pass's number** with cut `pass`, not a frame's. The pass and its catch-ups leave the persistent tables'
  entries out, and their writes wake no catch-up ([card-memory.md](card-memory.md) "Views of released buffers in the persistent tables").
- **Never send work through `quiet()`:** it would run before the title's barrier.
- **The texture store's identity** is `larp-formats` `bcpack::IDENTITY`: change it with the decoded bytes, or the store keeps the old ones (a test guards it).

Left out, with the reason:

- **`LARP_MESH_WARM`:** 320 first draws of mesh pipelines on the card took 1.51 ms at most, but with no targets and only direct draws. `mesh_direct_over5` and
  `mesh_indirect_over5` in the `tex` line must be 0 in a run; otherwise it comes back (af0f5c3 has it).
- **`LARP_SHORT_SPIN`:** `pace::sleep_until` yields already, and a 250 us tail would be late here.
- **`LARP_OVERLAY_THREAD`:** 1.8 ms at most four times a second, only while a panel shows.
- **`LARP_INDIRECT_CLAMP_FAST`:** our mesh records charge no budget, so there is nothing to speed up, and its shader counts by other rules.
- **Reverb and Opus workers, `LARP_DSTORAGE_ORDER`, `LARP_BARRIER_COALESCE`:** no gain for us, or a wait on the title's audio thread.
- **`LARP_DXIL_EXACT`, `LARP_DXIL_OPT`, `LARP_F16_NATIVE`:** they translate every shader again: the user's decision.

## First: the ones to port

| # | Switch there | What it does | Our side | Theirs | Counter that must move | Size, risk |
|---|---|---|---|---|---|---|
| 1 | `LARP_VIEW_PASS_AHEAD` + `_CATCHUP` (both) | The heap pass for the next frame runs on its own thread from the present on, into a list of its own, sent before the first list that needs it. Catch-up makes the slots written after the look | `State::heap_buffers` runs it inside the first list that asks | the pass was 8-11 ms on the chain | `heap_pass` on title and `larp-rec` threads from 7.5 to near 0; `long heap pass` lines off those threads | 662 lines. Never without the catch-up: theirs showed one-frame T-poses |
| 2 | `LARP_COPY_SLABS` + `LARP_ONE_MAKER` (notes; ours read) | Host copies of small title buffers come from standing heaps, made and zeroed ahead by a worker; one thread makes each new copy | `mirrored` -> `Host::shared_buffer` is a committed buffer made on the asking thread, at first use | 34.7 fps and 7.4 long frames a minute, against 32.7 and 13.8 | `mirror_made` in the long heap passes; `hitch50` | 1,647 lines. Up to 256 MB of the PC's memory |
| 3 | `LARP_HEAP_DIRECT`, then `LARP_OBJECT_DIRECT` (notes) | The fed heap lies in card memory the CPU maps; an announcement is written in place unless a queued copy or a running submission still has its 64 KiB stripe | `heapfeed` queues some 13,000 copies, 34 MB a frame, and each submission waits for the copy queue | 1 % lows 24.3 -> 33.3 fps, long frames 4.6 -> 0 a minute, same average; PR #289: 36.1 -> 35.0 ms | `sub` `feed` 9.8 down; `card_idle` | about 1,100 lines with its lanes. GPU upload heaps: core 2 used them on this PC; `Host::card_mapped_buffer` exists |
| 4 | `LARP_SUBRENDER_LPT` (both) | The workers wake once the batch is queued; the heaviest items that wait on nothing go first. The order on the card stays | `run_phases` (`subrender.rs`) has the detour it needs; add the flush after it | none given | `rec_active` 27.4 towards `rec_even` 17.1; `rec_long_start` 0.21, `rec_tail` 4.2 down | 371 lines, the smallest. Take it without `LARP_LIGHTING_BOOST` |
| 5 | `LARP_FAST_HEAP_PASS` + `LARP_HEAP_HELD_SNAP` (notes) | The pass asks its ~6,000 refreshes under one lock; held copies go as one shared set | `Picks::watches` and `Picked::same` are ours already; the per-copy lock and entry are not | +2 % frames (LarpCeption, both together) | `heap_pass_ask` (1.9 in one window) | 491 lines. Less worth after 1, which takes the pass off the chain |
| 6 | The thread set: `LARP_RECORD_SIDE` (its priority part), `LARP_PRIORITY_BOOST=keep`, `LARP_DENORMALS=flush` (both) | The render and recording threads run at the job pools' priority (highest); Windows' short boost for a waking thread stays on; title threads flush denormal floats | recording threads at 0, job workers lowered to -1 (cut `jobs`); the other two absent | all three: frames over 50 ms 20.6 and 15.5 -> 0.4 and 2.6 a minute | `hitch50`, `pres_p99`, `rec_off` | small: the thread roles are already in `sixty.rs`. "The thread set" below |

**4, checked in the title** (Ghidra, build b99f876b): `FUN_1443c38a0` queues the phases in list
order and wakes the workers at the first push (call at 0x1443c407a); the lock call before the flush
is at 0x1443c3b41. A phase's first word is the counter it waits on, null for none. The bytes of both
calls are those their patch expects. So `core3-sixty.md`'s "larp cannot reorder it without the
dependency graph" is wrong for items that wait on nothing. Open: that lighting's word is null in our
runs. The port logs it.

### The thread set (6): raised priorities are in (the user, 2026-12-11)

The user takes these ports although they raise priorities. They are not what bluescreened this PC:

| | Raised | Where |
|---|---|---|
| Our 0x10E, 2026-11-28 | 8 list threads, the relay and about 20 helpers of ours, above normal | core 1, gone from the tree |
| `LARP_RECORD_SIDE` | 9 threads of the title's: render and recording, to highest | on by default there since 1.2.3 |

Their repository and its issues name no bluescreen (searched 2026-12-11).

- **Part of the gain may be ours already.** There the job workers keep the title's +2 and the
  recording threads are lifted to it. With us the cut `jobs` puts the workers at -1, so recording
  (0) is above them: c3bench15, -3.35 ms. What can still be won is against threads at 0: the
  driver's, the storage workers, the XMA decoder.
- **Our companions need it too.** With `long`, the long items are translated on `larp-rec-N`
  threads, which their class list does not know. Raised without them, the title's threads would run
  ahead of the threads that do their work.
- **Denormals:** the title sets flush-to-zero itself on every thread it starts (`FUN_1443a42e0`, from
  `FUN_142215ea0`), so results are flushed already. `denorm` adds denormals-are-zero for inputs, and
  both on our XMA decoder. Expect little, and only in audio.
- **The parts are separate cuts**, so a run names the one that helps: `side` (priority), `wake`
  (boost), `denorm`. `side` is tried with `jobs` on and off.
- **More raises there:** `LARP_VIEW_PASS_PRIORITY=above` (with 1) and `LARP_RELAY_PRIORITY` (the
  thread that lands flights, and the frame generation pacer): an A/B each after 1 and 6 are in.
  `LARP_LIGHTING_BOOST` last: lighting ends the span alone for only 1.1 ms now.
- The first run with `side` watches for a starved driver: `device-lost.txt`, WARN and ERROR kinds,
  `card_idle`.

## Second: processor time off a full processor

None is on the chain alone. They pay because the recording threads lose 24-52 ms a frame
(`rec_off`, all eight) waiting for a processor or a lock.

| Switch there | What it does | Our side | Theirs |
|---|---|---|---|
| `LARP_INFLATE=fast` (both) | Streamed zlib data by libdeflate in one call | `inflate_into` streams through zlib-rs | about 7 ms of processor a frame |
| `LARP_DSTORAGE_READERS` (both) | A read handle per worker on an SSD | 16 workers share one synchronous handle per archive, which serves one read at a time | 0.54 -> 0.12 ms a request |
| `LARP_BCPACK_BC7=fast`, AVX2 BCPack, `LARP_DETILE_LUT` (list) | Streamed textures unpacked and detiled faster, the same bytes | no SIMD path in any crate of ours | not given |
| `LARP_CELL_CACHE` (both) | Added recording threads look up texture cells and shadow views per thread | `track_cell` and `shadow_view`: one lock each for all | not given |
| `LARP_BIND_FAST` (both) | A pipeline the list already knows skips the name lock and two keep locks | `State::bind` does all three at every change, ~5,000 a frame | not given |
| `LARP_DRAW_DEDUP` (both) | State set again as it stands is not sent; root constants send changed words only | topology, viewports, scissors, blend and stencil go out each time | not given |
| `LARP_COPY_MEMO`, `LARP_TEXTURE_AT_CACHE`, `LARP_OWNED_LOCKFREE`, `LARP_HEAP_RANGES_LOCKFREE`, `LARP_KEPT_LIST_SWEEP`, `LARP_GLOBAL_TABLE_LOCKS`, `LARP_DESCRIPTOR_STRIPES` (list) | Fewer shared locks on the bind path | absent | not given |
| `LARP_DSP_REAL_FFT`, `LARP_DSP_THREAD`, `LARP_APU_WORKERS`, `LARP_XMA_POOL` (list) | Reverb at half the work; audio decoding off the title's audio thread | absent | not given |
| `LARP_JOIN_WAKE` (notes) | A title join wakes workers for work already queued | absent | not given; start with `report`, which only counts |
| `LARP_SUBMIT_LEAN`, `LARP_LAZY_TOUCH`, `LARP_HEAPFEED_WAIT=block`, `LARP_TRIM` (list) | Cheaper `card_before`, touch sets, waits and clock reads in the feed | `wait_pending` yields in a loop; a clock read at each announcement | `TRIM` and unlocked feed, mesh warm and 1 together: +7 % fps |

Counters: `rec_off`, `rec_bind` (39.7 ms over eight threads in one window), `host_by`, `sys_busy`.
`LARP_DSP_REAL_FFT` gives the same sound up to float rounding, not the same bits.

## Third: long frames while the city streams in

| Switch there | What it does | Our side | Theirs |
|---|---|---|---|
| `LARP_BUFFER_AHEAD` (notes) | A buffer's host copy is made when its view is written, not at its first draw | at first use | 6.0 long frames a minute against 13.8 |
| `LARP_HEAP_AHEAD` (both) | The next 128 MiB heap is made on a worker | `heaps::take` makes it on the asking thread | 33.3 fps against 31.7, half the long frames. Its memory once grew 100-120 MB a minute: read their fix too |
| `LARP_TEX_EARLY`, `LARP_TEXHEAP_FAST` (notes) | Streamed textures made on one thread ahead of their upload; sizes remembered | made in the submit thread's `textures` stage (4.8 ms) | not given |
| `LARP_MESH_WARM` (notes) | A mesh pipeline made in play is drawn once into a list that never runs, so the driver compiles it on our worker | C3HITCH keeps the drawn ones; a new one still compiles at its first draw | 0.8 s and 2.9 s frames traced to it |
| `LARP_SWEEP_BEHIND` (both) | Idle copies are let go behind the flights | all flights are settled for the sweep every 5 s (`SWEEP_SETTLE_MS`) | not given |
| `LARP_WC_KEEP`, `LARP_SHORT_SPIN`, `LARP_OVERLAY_THREAD`, `LARP_PLAY_COMPILERS` (list) | Freed pages kept, shorter waits, the panel drawn on its own thread, few compilers in play | absent | `WC_KEEP` with the memory saver: 4.2 long frames a minute against 15.5-20.6 |

Counters: `hitch50`, `low1_fps`, `pres_p99`; `sub` `textures` and `sweep`.

## Fourth: card time, the same picture

At 42 ms the card waits for us, so these gain little now. At 60 fps its 25.4 ms is the limit.

| Switch there | What it does | Our side | Theirs |
|---|---|---|---|
| `LARP_COMPUTE_CHAIN_TEX` + `LARP_SYNC_AFTER_COMPUTE` (notes) | Barriers between compute passes wait for compute only | `barriers.rs` has no such narrowing | -2.23 ms of card time |
| `LARP_RT_ENHANCED_BARRIERS`, `LARP_RT_TOP_BATCH` (both) | Ray-tracing builds wait for the stages involved only | `rt.rs` waits for every shader write around each build call | about 90 full waits a frame gone |
| `LARP_INDIRECT_CLAMP_FAST`, `LARP_F16_NATIVE`, `LARP_DXIL_EXACT`, `LARP_DXIL_OPT` (list) | Shorter programs, the same results by their tests | absent | not given. The last three translate every shader again |

A barrier narrowed too far is a picture fault or a lost device: one at a time, with the picture
meters, D3D12 validation on the card first.

## Looks good, gains us little

- **`LARP_SUBMIT_AHEAD`** (the title's submit calls on our thread; on by default there). With us the
  title's own share of its submit thread is under 2 ms (`submit_rest`): the same serial work would
  move to another thread. Again after 3, if `submit` still bounds the frame.
- **`LARP_HEAPFEED_COALESCE`:** C3MERGE found no neighbouring copies to join.
- **`LARP_HEAPFEED_UNLOCKED`, `LARP_WATCH_INDEX`, `LARP_PICKS_SAME`, the D3D12 background work
  switch:** we have our own (cut `feed`, `Picks::watches`, `Picked::same`, `bg=`).
- **Pipeline packages (Atlas):** we make and keep all pipelines before play.
- **`LARP_COPY_SCATTER`:** saves 1.5 ms of processor, costs 1 ms of card waits; 3 replaces it.

## Not to take

- **Lowers the picture:** variable-rate shading, the Low defaults for ray tracing, soft shadows and
  BVH, `LARP_RT_FAST_TRACE` 3-4, `LARP_TILE_BALANCE_CAP`, DLSS preset E, `LARP_LEGACY_MUL=fast`,
  scratch memory made async (drops a dither).
- **Lost the card or the memory:** `LARP_SHIFT_CLAMP`, `LARP_CLAMP_RANGE` (device removed);
  `LARP_FIRST_DRAW` (+3.7 GB); `LARP_CVV` (slower).

## Authors

Authors to credit, from its CREDITS.md and module notes: dsvk/bandaid (1, mesh warm), LarpCeption by
larpalpatin (4, 5, join wake), cnf-extras (2, buffer and heap ahead), Nipeno (3), the Atlas package
(barriers), GIMZZY (the thread set), DriifterSelf (cell cache), muffincobra (textures early), aptenstudio
(read handles), DelusionFix (lock-free checks), SomeRandomGame (submit lean), gamingwithhomie (copy
memo, real FFT).

## Compute handed to draws (core 3, `barriers/chain.rs` `hands_over`)

- On the console a barrier waits for whole pipeline stages, whatever resource it names (the GDK's enhanced barriers page).
  So where a pass goes from compute to a target or a depth buffer the title may name the textures alone, and count on it for
  the buffers the compute wrote. The host orders what is named, and the draws behind read them too early.
- Seen in the far windows: CS_DistanceWindowEmissivesCulling (a1f6cdf8874960a9) counts the windows in view into two indirect
  records; the title's call behind it names a G-buffer texture and the depth buffer; VS_DistantWindowEmissivesDeferred
  (81749e9de9a48b7b) then drew 0 windows, while the colour pass, much later in the frame, drew all.
- Such a call gets one global entry beside its own (`HANDOVER`: compute's writes, to shading and indirect arguments), if the
  list dispatched since its last global entry for compute's writes. About 17 a frame, none an extra `Barrier` call.
- `LARP_HANDOVER`: on (the default), `off`, `alternate:<seconds>`. The log's line "compute handed to draws" counts both.
  A wait recorded after the title's call came too late (run nightwin2): the entry has to be in it.
  (run nightwin4; test a_call_of_textures_alone_hands_the_buffers_over)
