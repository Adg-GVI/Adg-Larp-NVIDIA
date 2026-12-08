# Core 1: translation, binding and submission costs

Core 1 (the default, `VICTORY_CORE` unset) translates the title's command lists on our threads
and keeps title memory and card copies in step. Memory and Track A:
[core1-memory.md](core1-memory.md). Why core 2 replaces this model: [core2.md](core2.md).

## Where the CPU goes (run prof1, 2026-11-30)

- Release: 9.4-10.2 of 16 hardware threads busy at 60-64 ms frames: ~580 ms of CPU a frame
  (title ~220, ours ~360). 30 fps would need ~440 ms a frame: ~140 ms has to go. (run prof1)
- Measuring: diagnostics build; `VICTORY_TIMELINE_SAMPLE_OURS=1` samples every `victory-*` thread
  (up to 48) every ~0.25 ms; census counters opt-in (`VICTORY_CENSUS=1`). Samples weighted by
  processor time; blocked leaves (`ZwWaitForAlertByThreadId`, `ZwWaitForSingleObject`) left out. (code)
- `check_dispatch` once unpacked every dispatch's program before asking whether a check was due
  (~24 ms a frame); it asks first now. (unverified)

| Thread group | ms CPU a frame | Largest leaves |
|---|---|---|
| list translation (5) | 181.6 | `State::bind` 10.9, d3d12 9.2, `HostHeap::keep` 9.2, `descriptor::view_at` 9.1, address hashing 5.7, `ListViews::made_for` 4.6, `resource::hosted` 4.1, B-trees ~9, `planes_before_bind` 3.3, `shadow::lookup` 3.3 (run prof1) |
| submitting | 39.6 | `GetWriteWatch` 5.4, `Host::prepare` 3.2, copies 2.7, texture digests (run prof1) |
| wide refresh (4) | 35.2 | copies 5.5, texture digests 4.7, `QueryVirtualMemory` 3.3 (run prof1) |
| landing pool | 16.7 | byte merges 10.3, block diffs 3.0 (run prof1) |
| relay | 12.5 | byte merges 4.7 (run prof1) |
| aside, views pool, heap sync, records pool | 9.1, 9.1, 7.0, 6.1 | heap-buffer pass 5.2; thread-local lookups 6.3; `Tracked::take` 2.6 (run prof1) |

- No single lever: a flat tail of lookups (slot to view, address to copy), texture placement,
  keeping host objects alive, hashing and byte merges, re-resolved for ~8,000 pieces of GPU work a
  frame at 25-45 µs each. Cross-frame reuse is nil (census2: ~45 of ~10,900 bound stages match one
  of the two frames before; ~34 % repeat within a frame). Lines: "list-call translation by kind",
  the timeline's thread table. (run census2)

## The submitting thread's critical path (run cp1, 2026-11-29)

`victory-submit` has no idle time inside a frame: every ms comes straight off the frame. Run cp1
(diagnostics, a58cebe, defaults; `VICTORY_TIMELINE=85+115,5,<path>`): frame 64.3-67.5 ms; title's
stage 35.5-37.2 (it waited 28.4-30.3 at presents); submitting thread busy 57.0-63.3. (run cp1)

| Kind of work | ms a frame | Notes |
|---|---|---|
| Refreshes of copies and textures | 23.4 | 88-90 fan-outs over 4 wide threads; 7,200-9,600 refreshes, ~87 % copy nothing; 78 MB copied; `VirtualProtect` 14 ms over all threads (run cp1) |
| Waiting for the heaps' records | 8.4 | `descriptor::sync_heaps` round on `victory-heap-sync` + 6 `victory-records` (22.3 ms of their CPU; 8,556 records mirrored, 317 heap pages) (run cp1) |
| Card copies | 5.2 | sync list 31 MB in 809 runs; compare list (run cp1) |
| Asking the write watch | 5.2 | 580 askings over ~1.7 GB; 281 refused every time (`VICTORY_WATCH_KNOWN=1` skips them, not measured live) (run cp1) |
| The lists' own steps | 4.6 | copies, fills, CPU runs of lists (run cp1) |
| Title bytes under flights' writes | 3.6 | 266 pages, 110,000 runs merged (run cp1) |
| Sending | 3.3 | ~30 host `ExecuteCommandLists` a frame (run cp1) |
| Line, presents, flights; other pools; close/reset | 3.1, 2.3, 2.1 | (run cp1) |

- Earlier, by the console's promise (CPU writes visible at the title's `ExecuteCommandLists`):
  the heaps' round and the write watch could start at the visibility point. 30 fps needed −29 ms
  here and −5 ms on the title's stage (~14 ms title code, waking 3.7-4.9, landing 3.5-4.8,
  tables 1.1-2.5, lists' close waiting for the heap-view pass 3.5-10.5). (run cp1)

## The CPU budget (what-if on cp1, 2026-11-30)

- Replaying the submitting thread with W preparing threads and one in-order sender: 37-39 ms (W=1,
  a sender of its own) to 26-37 ms (W=4, by dependency and SMT assumptions). (run cp1)
- But the whole process uses ~645 ms of CPU a frame (without the recorder): list translation
  238.5, title 224.3, submitting 48.6, landing/views/records/under 45.0, relay/late-wait/aside/
  heap-sync 36.9, wide refresh 36.0, services 18.1. 30 fps = 19.4 hardware threads; the CPU has 16.
  **No schedule reaches 30 fps with core 1's work per frame**; ours (~410 ms) must drop below half. (run cp1)
- The list threads' 238 ms: descriptor tables ~120 (made afresh 71.2, bound 19.3, read in place
  15.7), indirect calls ~42, other list calls ~95, heap-view pass and close ~12. Lines: 18,500
  table views made afresh a frame, 48,500 copied again, 15,000 raw twins, ~25,500 new records. (run cp1)
- Conclusion: translating console descriptors into host tables draw by draw is the largest CPU
  consumer; shaders that read the title's descriptors themselves led to core 2's records
  ([descriptors.md](descriptors.md)).

## Per piece of GPU work (run census1, 2026-11-30)

- **List-call translation by kind** (`list::thin::ops_log`, diagnostics line "list-call
  translation by kind"): 267 ms a frame over all list threads. `ExecuteIndirect` 5,936 calls 150
  ms (~25 µs each); `Dispatch` 1,489 / 65 ms (~43 µs); mesh dispatch 511 / 15 ms; close/reset/
  copies 23 ms; draws and ~30,000 setters ~10 ms (< 1 µs). The cost is binding a piece of work. (run census1)
- **Why tables are made afresh** (`draw::census`): 8,120 groups read in place; 14,840 made afresh
  because they hold a constant buffer; 750 for a snapshot; 63,100 records written; ~6,100
  distinct contents. The console allows 16-byte-aligned constant buffers, a host CBV needs 256, so
  each such table is rebuilt per draw with its constants copied to upload memory (`draw.rs`
  `tables`). Only constant buffers go through `cbufferLoadLegacy` (`emit/lower.rs`); everything
  else is read through raw views. That led to `VICTORY_RAW_CONSTANTS` (constant buffers as raw
  buffers) and in the end to core 2's records. (run census1)

## The frame's shape: what the title waits for (2026-11-30)

- Release-safe stage lines: default title's stage 34-37 ms, of it ~20 ms waiting at presents;
  submitting thread busy 50-53 ms. A present returns once the present before it was sent
  (`VICTORY_SUBMIT_FRAMES=1`; AB switch, on = `VICTORY_SUBMIT_FRAMES_ON`, 2). abFrames: at 2 the
  title's present wait shrinks and its stage grows by as much (frame +0.69 ± 0.34): the title is
  held by our line through its fences. Not kept. (run abFrames)
- `VICTORY_LIST_LOW=1` (list threads below normal; off): submitting thread −12.55 ± 0.31 ms, frame
  +3.05 ± 0.42 (abLow). ~12 ms of the line's 51 is the processor taken by others, and the title
  waits on the list threads. The processor is full: only less work shortens the frame. (run abLow)
- Timeline tldef (47.3 ms frames): list threads ran 161 ms (`indirect: prepared and bound` 106,
  `bind: tables` 103 of it tables made afresh 63, read in place 20); submitting thread ran 28 ms,
  waited 14 inside its spans; title threads ~25 ms of "a fault looked at" (~490 guard faults);
  write-tracker lock waits: guard stripes 16.8, journal read 8.0, journal noted 5.7, guards 5.0;
  `VirtualProtect` 901 calls, 14.2 ms. "Woken, not running yet" 6-13 ms of the chain. (run tldef)

## The submission in two stages (`VICTORY_SUBMIT_STAGES`, on)

- The line's thread (`victory-submit`, `Lane::serve`) **prepares** submission k+1 (title memory
  read, copies refreshed, fills, textures, up to the declaration of what its shaders may write:
  `picked::declare`, `Shadow::writing`) while a second thread **sends** k (`card_before` =
  `card_take` + `card_record`: card copies' dirty ranges, placed copies' references, the compare
  list, the heaps' records wait, `ExecuteCommandLists` + `Signal`, the flight in `LINE`, `land()`).
  `Host::submit` = `prepare` then `send_prepared`; the hand-off is a `Prepared` value through a
  FIFO of depth 1. At hand-off the flight enters `LINE` at once as a pending flight, so prepare(k+1)
  sees what k may write. (code)
- Rule: nothing the title or the card sees changes (same queue calls, bytes, fence values, never
  told earlier). The take gate (`shadow::CardGate`): with `VICTORY_SUBMIT_STAGES_GATE=order` every
  writer of a card copy's CPU side puts its bytes in before it marks them and the send's take
  swaps the marks out before reading, so prepare waits only once its own lists' steps began
  (1.3 ms a frame). (code shadow.rs)
- With stages on the line's thread keeps normal priority (the old way, `=0`, raises it).
  Landing on the card decides "lands on the card" at the first declaration, not at the take
  (core1-memory.md). Measured: abD4 −2.74 ms on the submitting thread, frame −0.81
  (history/core1.md 2026-11-30). Halves measured before: prepare 42-44 ms, send 9-11 ms. (run abD4)
- Tests: `pending_tests::every_touched_range_is_taken_once_across_two_stages`, the gate's tests
  in `shadow.rs`; the design listed 40 pieces of state the single thread serialised implicitly
  (`LINE`'s view of flights, card copies' CPU sides, send-side waits bounded to "up to k", the
  present path needed new code). (test every_touched_range_is_taken_once_across_two_stages)
