# Core 3 toward 60 fps: the frame model, the bound, the levers

Native 60 in real play (traffic, driving, 15-40 min; the user, 2026-12-06) on core 3 (larp,
[core3.md](core3.md)). Figures name their run; "inferred" marks a reading of the code or
arithmetic. What bounded 60 under core 2 is [core2-sixty.md](core2-sixty.md); core 1's CPU is
[core1-submit.md](core1-submit.md). larp is core 1's lineage (lists translated on the title's
threads, title memory copied into host copies at submission), with its own memory feeds.

## The frame model (code; title addresses from the Ghidra project)

### The title's threads and where they wait

| Thread | Made at | What it does in a frame | Where it waits |
|---|---|---|---|
| Update (the game tick) | larp's hook of `frame_game_state_ingame_tick_q` (title+0x812620) | Reflex's sleep (`reflex::tick_begin`), the tick's job graph (pads, game update), waits for the render thread, builds the frame's draws | Reflex's sleep (Streamline), the render thread |
| Render | FUN_1423ceed0 → entry FUN_1423cefb0 | walks the frame's draw lists (FUN_1443c38a0), hands lists to the recording threads and records its own, posts the frame token (`post_frame_token`), presents | each handed-out list's event; **the throttle FUN_142474740** at the end of its frame: the frame before's fence (one frame in flight) |
| Recording × 8 (5 in the build) | FUN_1443c38a0 → entry FUN_1443c4140 (mask 0x1f00, not passed on) | the loop below: takes one item at a time from a shared ring and records it (FUN_1443c4370); every list call is a call into larp (the title's list limits are 0), so larp's translation (`draw.rs`, `list.rs`) runs here | its start event (`WaitForSingleObject` through FUN_1401784d0), then the ring's counter (FUN_140006180, a pooled semaphore: FUN_144e7f340 → FUN_1400569f0 → `WaitForSingleObject`); `Sleep(1)` where the command-memory pool runs out |
| Job workers × 15 | FUN_141ad0d60 → entry FUN_14221c1f0 | the job system (the tick's graph) | their event |
| Submit | FUN_145caba60 → entry FUN_142481e90 | a ring of 96 items: `ExecuteCommandLists` → larp's `Host::submit` (the preparing and the send, on this thread), `Signal` → larp's `late_signal`, `PresentX` → larp's present, the origin wait (`frame::wait`) | the ring's semaphore; the flip wait before each present (larp's clock, `frame.rs`) |

- **The recording loop** (FUN_1443c4140): after its start event a thread takes items from one ring
  of 128 (`DAT_149c3ba30`, counter `DAT_149c3be58`, lock `DAT_149c3be30`) shared by all recording
  threads, runs FUN_1443c4370(item, context, async context) and sets the item's event
  (`item[3]`). So the work is balanced across the threads item by item; the render thread waits
  for the items' events. FUN_1443c4370 has one caller (this loop).
- larp makes 8 recording threads (5 in the build, 3 added; `apps/larp` `subrender.rs`,
  `LARP_SUBRENDER_WORKERS` 5-8) and turns the title's async compute off for them. The added
  threads need the title's per-thread arrays moved (`larp_loader::move_data`), which refuses if
  any code of the image could reach an array by an offset from the image base. **With the Z-ROX
  trainer linked** (every bench, `VICTORY_BENCH`; `mod_menu`) the trainer's section `.zrox` was
  searched too, and a field of its code refused the move: c3bench1-3 logged "the title's arrays
  not moved: the operand at title+0xb0ef00f may address range 6 from the image base; the title
  keeps its 5" (the trainer's 5256 KiB at +0xb06d000), so **every bench ran 5 recording threads
  while play runs 8** (larpplay3: "recording threads: 8"). Since C3SIXTY round 2 the search
  skips the `.zrox` section (`larp-loader` `relocate.rs`, its tests); its absolute pointers are
  still checked.
- On this PC (8 cores alike, 16 hardware threads) `LARP_CORES=fast` binds nothing and drops the
  title's masks ("nothing is bound processors=0-15").
- The title's threads start at the trampoline FUN_142215ea0, whose parameter's first word is the
  function they run (FUN_141ad0fd0); larp's `CreateThread` (`placement.rs`) sees both. No title
  thread has a name (FUN_142215ef0 keeps a 4-byte hash).
- **The D3D12 runtime's background threads** ("D3D Background Thread %d", `D3D12Core.dll`):
  c3bench4 (measured) 106 of their 115 ms a frame in NVIDIA's compiler `nvgpucomp64`, gone one
  window after `DISABLE_BACKGROUND_WORK`; no frame thread runs it. The driver's own background
  recompiling (inferred); turning it off gains no frame (lever 2).

### The frame throttle: one frame in flight

FUN_142474740(token) (the render thread at its present) keeps the frame's token in a ring of two
and waits (FUN_144fb0a50: `monitorx`/`mwaitx`, then `Sleep(0)`) for the older one: the frame
before's fence. Under larp that fence is set by `late_signal` when the flight that holds the
frame before's lists has **landed**: the card ran it and the relay thread (`larp-relay`) merged
what its shaders wrote. After the wait it counts the frame and runs a ring of 4,096 deferred
releases. c3bench3 measured it at 0.0 ms a frame: one flight costs nothing now.

### larp's recording and submission (`host.rs`, `queue.rs`, `queues.rs`, `submitzones.rs`)

- **Translation inline:** each draw, dispatch and setter is translated on the recording thread
  that records it (core 1's model). Pipelines are made before the game, so a draw never waits
  for one in play ("dropped 0 without a host pipeline (0 being made)").
- **The preparing, on the title's submit thread:** `Host::submit` takes the submission lock,
  plans the card order, refreshes host copies of title memory (one write-watch asking), runs the
  lists' deferred steps and preludes, sends pieces, textures, small buffers, the fed heap's copies
  (copy queue) and tile mappings ahead, then `ExecuteCommandLists` + `Signal` on host queue 0
  (graphics) or 1 (the title's compute queues). Its stages are `submitzones`' places (lock, plan,
  blocked, sweep, begin, ask_once, steps, preludes, flush, snapshots, pieces, textures, small,
  card_before, execute, after, sync; outside it queue, join, most, land, release, present,
  signal, wait, frame_wait), which the profiler build shows as zones and the sixty line times.
- **Sent ahead (`late`):** nothing waits for the card at a submission. Flights join a line;
  `larp-relay` lands them in order when their fence passes; `larp-land` resets their lists. A
  submission **settles** (waits for flights) only at six points (`host.rs` `late`), plus one
  settle every 5 s for the sweep. The frame line's "on the GPU" is these waits: 0.0 in c3bench3.
- **The card's clock** (`CARD_CLOCK_US`, every build): how long the card had nothing of ours
  queued, of it while our working thread prepared, and our thread standing for the card.
- **Card times by what ran (`LARP_CARD_TIMES`):** timestamps at every pipeline change, sums by
  program, the gaps between lists by cause (`cardzones.rs`, `framewaits.rs`).

### Presents and Streamline pacing (`frame.rs`, `pace.rs`, `dlssfg.rs`, `reflex.rs`)

The title's frame interval (16.667 ms asked) is a clock of larp's; with DLSS-G 2x the title's
present goes to Streamline's proxy swap chain on the submit thread; Reflex sleeps the update
thread before each tick as Streamline says. The title's flip wait before each present is held on
an even beat (cut `pace`, on by default; "Translation off the title's threads", "The beat").

## Earlier rounds in short (c3bench3-16, C3SIXTY rounds 1-11; details in history)

- **The recording span** (c3bench7): frame 46.2, items' span 38.8; `split_rec` larp 49.4, title
  18.7, nvumd 16.3. The title's ring (FUN_1443c4140: 128 items, each waits on its list's
  dependency counter; FUN_140527b80 takes up to 0x38 objects' locks) is the title's own order:
  larp moves only items that wait on nothing (cut `order`, dropit-ports.md); it shortens its time in items.
- **The cuts** (`LARP_SIXTY_CUTS`, words joined by `+`, `none` for none; one state a bench pass
  with `Run-Bench -Passes N -Cuts <s>,...`, read with `runlog.py sixty-passes <tag>`; default `marks+feed+jobs+
  runs+pace+picture` and the ports of [dropit-ports.md](dropit-ports.md) "What is in"): `marks` a draw's DRED marker only when the program changes (risk: a
  DRED report drops repeats); `feed` the fed heap's announcement copies after its lock, the send
  waits for reserved copies (`Pending`); `jobs` (below); `runs` the copy queue's runs by a sort
  (C3RUNS: submit -3.7 ms, frame unchanged); `defer` and `long` (next section, off); `pace` and `picture` (next section, on).
- **The heap pass** (`State::heap_buffers`): once a frame, at the first bind of a program that
  picks buffers by index, inside item 65 (`title@0x141353d40/0/65`): looks at the named slots (not
  the persistent tables': card-memory.md; `mirror`, `find`, kept in `Picks`), then asks the list to
  refresh every copy (~6,400); the bytes move at submission (`Step::Refresh`). 10-19 ms a frame
  (c3bench11-12); round 9 dropped its echo (`same` 604 -> 123, time unchanged).
- **The processor is full** (5800X3D, 8 cores / 16 threads; c3bench13): 13 of 16 busy, the
  process 427 ms a frame (jobs 197, items 145, host 39, submit 17), `rec_off` 81 of 225. The job
  workers (priority 2 x13, set by FUN_142240da0 from the "%i_%i" config) preempt the recording
  threads (0 x8; on the console those have their own cores). The `jobs` cut: a keeper
  (`larp-jobs-priority`, every 5 s) sets workers at 0..2 to below normal (with `level`, on by default since
  c3ready1: to normal), never raises; c3bench15 avg -3.35 ms on all 9 segments, `rec_off` -57. XMA: enabled contexts only, twiddles once.

## Translation off the title's threads (cut `defer`, C3DEFER, c3defer1-3)

- **What** (`defer.rs`): each title thread that records gets a companion thread, `larp-rec-N`.
  The rest of a list call (larp's translation and the D3D12 call into NVIDIA's driver) is queued
  for it in a chunked queue of closures (256 KiB chunks, closures stored in place, big ones boxed),
  in the title's order. The title's thread goes on at once. Each list has a `Deferral` (calls
  pending, owner thread). A call that must see the list as recorded so far drains it first: it
  waits for the companion (spins, then `WaitOnAddress`).
- **Read at the call, not later:** pointer arguments (viewports, rects, constants, vertex views,
  barrier groups with their records, copy locations and boxes), the RTV and DSV records behind
  the title's handles (the title reuses the slots), the pipeline's root sizes, the value write's
  memory note (`list_writes`) and whether a value wait has named it. `tablefill`'s note goes
  through `thread_op`, in order with the thread's list calls.
- **Drains** (the `defer:` line names them by reason, ms and count a frame): submission (every
  list of an `ExecuteCommandLists`, before the queue's lock), release, reset, ray tracing
  (`with_recording`), the upscaler (DLSS and FSR record through `with_state`), value waits and
  resolves; a list handed to another thread drains on the hand-over.
- **Switch:** the cut `defer` (`LARP_SIXTY_CUTS`, `-Cuts ...+defer` one state a bench pass); off
  by default. Off, a call runs at once as before (after draining anything still queued).
- **c3defer3** (A B B A, `marks+feed+jobs` / `+defer`, everything queued but the above):
  - avg -5.23 ms on all 9 segments (quartiles -5.83..-4.39; noise floor -1.78);
  - recording span -14.6 ms, longest item -7.7 ms, title item CPU -95 ms, item wall -81 ms;
  - left on the title's threads: 13-17 ms of drains a frame (submission 5-11 ms, the DLSS
    dispatch 4-6 ms once a frame).
- **Why not on by default yet:** frames over 100 ms rose from 10-24 a pass to 33-43 with the cut
  on (c3defer1-3, p99 +11 ms). c3defer6's long drains named the cause: 30-130 ms behind backlogs of
  7,000-37,000 calls, the companion running 23-80 % of the wait (the processor took it away).
- **Help** (C3HELP, `defer::help`): a drain past its spins takes the companion's queue (its
  `Consumer` lock, once the call it runs has ended) and runs it in order until its list's calls
  have run, carrying `tablefill`'s note (`note_swap`). c3help1: drains run 10-13k calls a frame;
  `defer` avg -5.33 ms (noise +1.04), frames over 100 ms 10 and 18 a pass against the off passes'
  10 and 5; the rest are submission drains of ~5,000 calls run one list after another (30-90 ms).
- **Close** (cut `close`, C3TRIM, `defer::trim`): the title thread closing a list runs its queue
  until no more than `LARP_DEFER_CLOSE_KEEP` (default 0) of the list's calls are left. c3help2
  (keep 0): frames over 100 ms 2 and 1 a pass against off's 2 and 6 and `defer`'s 11 and 19, avg
  -2.2 ms against `defer`'s -6.9 (noise +0.4); the closes ran ~50,000 calls a frame on the title
  threads (208 closes). c3trim1 (keep 512): 5 and 13 against off's 1 and 3: on the 8-core bench
  PC (15.3-15.6 of 16 processors busy) whatever the companions still run competes with the
  frame. The `defer:` line (each second) counts closes by calls still queued (`closes=`) and `trims`,
  with `long_items` (items deferred a frame) and `long_keys` (the marked keys).
- **`defer` (everything queued): off.** c3trim2 (`defer+close`, keep 0, against off, three
  passes each): frames over 100 ms 10 against 11, avg -0.75 ms inside the noise (-7.4..+1.5).
  With `defer` on, use `close`. On this 8-core PC the processor is full: moving all the work
  between threads gains little.
- **Only the long items** (cut `long`, C3LONG, `sixty::rec_item`; **off since C3CPU**: the jobs set the frame now, [core3-cpu.md](core3-cpu.md)):
  an item (of ~60 a frame) that ran 8 ms+ marks its key (`title@<fn>/<int>/<slot>`, 8 slots, the
  oldest replaced); while marked (16,384 items, ~270 frames, renewed by runs of 4 ms+) its list
  calls are queued (`defer::on`), every other item's run at once. The item's detour (`apps/larp`
  `sixty.rs`) is installed in every run. c3long2 (A B B A B A, window in front): avg -6.86 ms
  (noise +0.13), p99 +6.7, `rec_long` -6.3, `submit` +10.4; 7.6 items deferred a frame.
- **The frames alternate without a beat.** With the queue left to the companions past a list's
  close (`defer`, `long`), presents take turns short and long (`runlog.py pacing`, off / on:
  lag-1 +0.1..+0.4 / -0.1..-0.4, reversals 3-23 / 30-49 %, change 3-8 / 9-18 ms; c3long2,
  c3help2); drained at the close (`defer+close`) they do not, and the gain goes too. It is the
  title's pair (one frame in flight, display.md "Even pacing"): deferral moves work from the
  render thread's part into the chain after it, and the split of each pair wanders.
- **The beat** (cut `pace`, C3BEAT, `pace.rs`): the title's flip wait (`frame::wait` kind 2,
  title+0x142482405, before `PresentX`) is held to the last let-go plus the median of the last 24
  natural pair costs `(this wait unheld − the let-go two before) / 2`; `pace:` line every 5 s.
  c3beat1 (off, long+pace, long, long+pace, off, long; off/off noise +2.5): long+pace avg -7.03
  ms against off, `long` -8.86 (the beat costs ~1.8); change 3.9-8.9 ms (off 2.7-7.4, `long`
  7.7-16.1); over 50 ms 319 / 551 / 420, over 100 ms 5 / 3 / 16; 60 % of waits held 5-10 ms.
  c3beat2 (play path; old, new, new, old): avg -6.1/-5.6/-6.7 ms settle/look/route, over 100 ms
  9 against 15, change 3.8-9.2 against 2.6-6.4. Shots clean in both.
- **The picture** (C3EVEN, refuted: presents reach `Host::present` as even as the flips, c3even1):
  the card's picture is uneven; cut `picture` (C3PICTURE, `picpace.rs`, on) holds it to the beat on
  a present queue of its own: display.md "Even pacing" (core 3's pacer at the picture).
- **c3defer1 and 2:** value writes and copies drained on the title's thread cost 63-77 ms a frame
  of drains (frame -0.9 ms); queued, queries were left (17 ms; frame -2.7).

## The frame's map (C3MAP, c3defer5, c3defer7, c3map1)

What each thread does in a world frame, ms a frame. Measured: c3defer5's pass with the defer cut
off (warm exe, frame 49.1 ms, `run_sixty` after 260 s) and c3map1's call timers (`apitime:`
lines, suburbs-south settle and look, 169-183 s; that run's exe was the Tracy build with a cold
driver cache: frame 57 ms, the driver's compiler 113 ms a frame, so its per-call figures are an
upper bound). The chain and the ranking under it are a reading of those figures.

| Thread (count) | Works | Waits (title place) | Where the work goes |
|---|---|---|---|
| update (1) | 0.9 | 25.4 at 0x14509898d, 11.2 at 0x1423cf735 | the game tick |
| render (1) | 9.7 | 34.1 at 0x1443c3d5d (the recording items), 3.5 | walks the draw lists, hands 58.6 items a frame to the recording threads |
| recording (8) | items' processor time 155; span 38.7, 4.7 at once | idle 0x1443c421e, items' dependencies 0x1443c433c | title 16-20, larp 45-55, NVIDIA's driver 18-21, D3D12 5, not on a processor in an item 23-30 (`rec_off`) |
| submit (1) | 23.3 | 24.2 at 0x142481f73 | `Host::submit` 20.5: `small` 12.6-14.1, `textures` 5.6-6.8, the rest about 5; present 2.4-2.8 |
| job workers (15) | 207-228 processor | | title 62-69, larp 15-21 (audio decoding), 116-135 in wake-and-park bursts under the sampler's 2 ms |
| D3D12 background (8) | 50-146 processor | | NVIDIA's shader compiler (`nvgpucomp64`) |
| the card | busy 25-26 | idle 14-31 | |

The process takes 488-675 ms of processor a frame (12-13 hardware threads); 15 of 16 are busy
(`sys_busy`). **The recording threads' calls into larp** (c3map1, 131 ms a frame over 8 threads):
`list::execute_indirect` 72.9 (8,699 calls, 8.4 us a call), `list::dispatch` 16.2 (1,346, 12.0
us), `list::dispatch_mesh` 11.5 (1,564, 7.3 us), `descriptor::create_placed_srv` 5.8 (19,712, 0.3
us), `bvh::build` 3.0 (3.8, 0.8 ms), `barrier_groups` 2.8, `reset_x` 2.8 (22 us), `copy_simple`
2.4, `graphics_table` 2.0 (20,329, 0.1 us), `close` 1.6. A draw's or dispatch's cost is `bind`
(`table_lists` 7.5 ms a frame sampled, `bind` 4.8, `list_entry` 1.8, `stage::quick` 1.4): no 32-byte
block over 0.8 ms a frame; the cost is spread over the bind's checks. Of a span's 38.7 ms, the
longest item (title@0x1415b4aa0/0/1, lighting) takes 19-22 ms and runs alone at the end for 8-12.
Submit: 8 `ExecuteCommandLists` a frame, 2.5 ms each.

- **The chain** (reading): the update tick, the render thread's walk, the recording span (its
  longest item), the submission (`small` most of it), the card. `bound`: the chain in every line;
  largest part the card in 17 of 27 lines, the submission in 9 (c3defer5).
- **The bottlenecks, ranked** (reading): (1) the recording span: its longest item alone and the
  items' time off a processor (the processor is full); (2) the submission's `small` stage, 12.6-14
  ms on one thread on the chain; (3) the processor taken by the job workers' bursts and the
  driver's compiler; (4) the card's 25 ms, under the frame.
- **The call map** (code, with the measured figures above; `swap` = a faster method that does
  the same work):

| Part | What it calls | Measured | Swap |
|---|---|---|---|
| a draw or dispatch (11,600 a frame) | `list::execute_indirect` -> `signature::layout`, `resource::buffer_bytes`, `with_state` (pointer reads, the list's own lock) -> `State::execute_indirect`: `pipeline::host_pipeline`, `Memo::find` of the arguments (64-slot hash, `shadow::find` on a miss), `Shadow::refresh` (asked for the submission), `prepare_for` -> `bind`, `input_buffers`, `targets_used` -> the host `ExecuteIndirect` | 8.4 us a call (73 ms a frame); larp 45-55, driver 18-21 | no single swap: each piece already skips what stands (built lists, memo, input keys, sent root arguments); a whole-bind skip has no hits (c3skip1: no bind unchanged; section below) |
| `bind` | `cardzones::mark`; `SetDescriptorHeaps`, root signature, `SetPipelineState` on change (about 5,000 pipeline and 2,500 root signature sets a frame, `C3FPS` line: half the draws change pipeline); per stage `table_lists` -> `stage_lists` -> `stand` (a table's list found or built: `list_entry`, `stage::take_entry`, `stage::quick`) -> `put`/`place` (scratch chunk); user data (`sent.constants`); root CBV/SRV/UAV (`root_view`, `root_srv`: `Memo::find` each; `sent.set` sends changes only); `heap_buffers` (the heap pass, once a frame, 6-10 ms in item 65) | timed (c3parts1): draws 54.2 ms a frame (tables 34.1), dispatches 26.0 (tables 10.2, views 9.8); section below | the transient tables' lists built each bind; a root signature change resends every root argument (2,500 a frame) |
| the longest item (title@0x1415b4aa0/0/1, lighting) | its dispatches (12 us a call against a draw's 8.4) | 19-22 ms, alone 8-12 at the span's end | a cheaper dispatch bind, or its binds left to a companion (`long`, [bv-ports.md](bv-ports.md) `weigh`); bandaid and vodka split it into parts (about 1,000 lines, not ported) |
| submit `small` | `small_send` (taken buffers' and objects' bytes), `heapfeed::send` (`wait_pending`, then `copy_send`: `copy_runs_sorted` cuts runs where ranges share bytes, one `CopyBufferRegion` a range, ~11,000 a frame, 33 MB, ~12,300 queued of which ~1,800 left out as written again), `sparse::send` (tile mappings); places `small`, `feed`, `sparse` | c3runs1: `feed` 9.2-9.3 (send ms: runs 1.7, record 6.0-6.5, execute 0.75, the rest under 0.5) | joining copies: no (the write-backs' destinations lie scattered over the 174 MB heap, C3MERGE); one compute dispatch copying every range from a table would take the 6 ms of calls; the submit thread is not what holds the frame (c3runs1) |
| submit `textures` | `mips_send` (mip handles' copies), the texture events' uploads (`CopyTextureRegion` each), `descriptor::mirror_now` for due handles, lingered slots | 5.6-6.8 | unknown until split |
| job workers (15) | the title's jobs; between jobs `WaitForSingleObject` on events and `SetEvent` (passed to Windows) | samples 118 in `NtWaitForSingleObject`, 7.4 `NtWaitForAlertByThreadId`, 2.1 `NtSetEvent`; kernel 17.9 | the wake and park are the title's design; larp's audio in them (`dsp::conv::Convolver::process` 2.2-2.9, opus 3-4) can take a faster transform; fewer workers only with the title's thread config (not analysed) |
| D3D12 background (8) | NVIDIA's compiler | 50-146 | turning the runtime's background work off gained nothing (history); what it compiles in the world is not known |

- **Call timers** (`apitime.rs`, with `LARP_SIXTY`; `LARP_APITIME=0` leaves them out): every `extern "system" fn` larp gives the title
  opens `api!("<file>::<fn>")`, summed by name and thread role every line (`apitime: role=...
  name:ms/n/avg us/most ms`; `check=` is the names' sum); a call inside another counts once; the
  defer companions' calls count by their closure's name (`q:`). `Work\tmp\api_agg.py <tag> <from
  s> <to s>` sums them. With the Tracy build each call is a fine zone too (`LARP_TRACY_FINE=1`).
- **Tracy** (tools 0.14.1 in `<deps>\tracy-0.14.1`; `Run-Bench -Flavor tracy -Tracy
  route:20`): c3map1's capture held about 2 frames (the fine zones slow the client) and the
  window showed white the whole run while the in-host picture meters read normal (white 0 %,
  luma p50 122, detail 42); its front end took 90 s longer (the driver's cache cold for the new
  exe path). Cause not found; the Tracy build is not used for runs until it is.

## The bind's parts (C3SKIP, c3skip1, c3parts1)

`draw.rs` `State::bind` timed by part (`rebind per frame:` line at info every 5 s: binds by what
changed since the list's last bind, bind ms, parts, the driver's own `Dispatch` ms; parts sum to
the bind). Medians a frame, c3parts1 (suburbs-south A B B A, all passes alike):

| | binds | none changed | constants only | tables | pipeline or heaps | bind ms | tables | views | sets | user | the rest |
|---|---|---|---|---|---|---|---|---|---|---|---|
| dispatches | 2,396 | 0 | 21 % | 13 % | 65 % | 26.0 | 10.2 (4.3 us) | 9.8 | 4.8 | 0.8 | 0.3 |
| draws | 10,216 | 0 | 0.5 % | 67 % | 32 % | 54.2 | 34.1 (3.3 us) | 6.9 | 6.0 | 4.9 | 1.9 |

- The driver's `Dispatch` is 2.0 ms a frame: a dispatch's cost is our bind. Dispatch `views`
  hold the heap pass (once a frame, 6-10 ms).
- `tables` = `table_lists` -> `stage_lists` -> `stand`: a transient table freshly filled is
  built each bind (per entry `bytes_word` or `list_entry`: `take_entry`, `stage::quick`,
  `create_placed_srv`) or carried from the fill before. `table lists per frame:` (info, every 5 s;
  `Work\tmp\tables.py <tag>`) splits it: pre, build, stood, own, place, the build's entries found
  anew (`entry_ms`), and counts. c3recall1 draws: 15-16k builds a frame of 5.9 entries (2.3
  carried, 2.2 `list_entry`, 1.5 `bytes_word`), build 21-23 ms of which entries 14-16 (0.27 µs
  each), 26-28k stood lists 6-6.6 ms, own 4.5, place 1.6; dispatches: builds of 20 entries, 7.6 ms.
  Lists kept per slot for a refill of the same records (C3RECALL) hit 1.4 % of builds: removed.
- Skipping constants-only binds is unsafe: `memory_ready` passes the constants (they can hold
  addresses) to `memory::ready`.
- **Entry paths and the bind on the critical item** (C3PATHS, c3paths1, default cuts): the table
  line's `paths` time each built entry by `list_entry`'s return. Draws a frame: found 10,777 /
  5.37 ms (0.50 µs), made 657 / 1.93 (2.94 µs), constants 8,476 / 2.37, bytes 15,330 / 1.10,
  repeat 2,447; dispatches: found 6,403 / 2.57, repeat 9,435 / 0.63, constants 2,608 / 1.16. The
  sixty line's `rec_bind`, `rec_long_bind` and `rec_bind_by` give the bind's share of each item:
  the longest item 17.82 ms of which bind 10.86 (61 %); by item `title@0x1415b4aa0/0/1` 8.28,
  `title@0x141353d40/0/65` 6.64 ms.

## The measurement line

`LARP_SIXTY` (`sixty.rs`): its fields, checks and the sampler are in
[core3-sixty-line.md](core3-sixty-line.md).

## The levers, ranked (gain and risk)

Settled (history): 8 recording threads on the bench (c3bench4); the D3D12 background work off/low: no gain.

| # | Lever (switch) | Counts when | Counter that must move | Risk |
|---|---|---|---|---|
| 2b | Where the recording items stand (`rec_off` 61 ms of 200): the place `parks_rec` names `i/` with the most ms | a larp lock or wait named there | that place's ms in `parks_rec`, `rec_off`, `rec_max` | per place |
| 3 | Two frames in flight (`LARP_SIXTY_FLIGHTS=2`, `turns`) | `throttle` large | `throttle` < 2 ms in the on turns, frame_ms down | the title assumes one frame in flight (unverified); c3bench3's throttle is 0.0, so not now |
| 4 | Card size: DLSS ultra performance (`LARP_UPSCALER_SCALE`), frame generation off | `bound=card` with share ≥ 0.85 | card_busy and frame_ms down together | picture |
| 5 | Translation off the title's threads (cut `defer`, C3DEFER; core 2's P2) | `rec_active` near the frame and `split_rec` larp ≥ half | c3help2: avg -6.9 ms alone, -2.2 with `close` (whole tail); `defer` **off by default** (with `close` -0.75 ms in c3trim2, inside the noise); **`long+pace` on by default**: -7.03 ms in c3beat1, frames as even as without | `long` alone alternates short/long (`runlog.py pacing`): only with `pace`; hitches (section above); the DLSS dispatch drains once a frame |
| 5b | larp's per-draw recording: the lines `line_rec` names in `State::table_lists` / `State::bind` | a line or two holding most of their 13 ms (8 threads) | c3bench10 `line_fn`: 3104 (heap pass) and 4956 (`stand`); round 7: watch index, `viewed` scratch; `heap_pass_named`, 3104 and 4968 down | per line |
| 5c | The cuts `marks` and `feed` (`Run-Bench -Passes 4 -Cuts none,marks+feed,marks+feed,none`) | DRED on; `i/…heapfeed::written` large | c3bench9: warm p4 - mean(p2, p3) +1.39 ms (7 of 9 segments): **on by default** (round 6) | the cuts table's risks |
| 5d | The jobs cut (`-Cuts marks+feed,marks+feed+jobs,...`) | `prio=` jobs above rec | c3bench15: avg -3.35 ms, all 9 segments: **on by default** (round 11) | the 15 worker kept: untested |
| 5e | The bind's tables (`table_lists`: 44 ms a frame on the recording threads, c3parts1) | the `tablefill` split names one path most of it | `rebind per frame` tables ms, `rec_item_cpu`, `rec_max` | per path |
| 6 | The submit thread's heaviest stage (from `sub`) | `submit_rest` small and `sub` names one stage | that stage's ms | per stage |
| 7 | The title's simulation (traffic) | `jobs_max` near the frame | not ours to cut | none of ours |
| 8 | larp's code on the job workers (audio DSP, opus, the heap feed) and host threads (XMA) | `split_jobs` larp, `host_by` | those figures; `sys_busy` and `rec_off` down | per function |

## How to run the measurement

The bench (`probes\Run-Bench.ps1`) with a build of this line
(`Work\target-c3sixty`, or merged) and `LARP_SIXTY=2` (round 3: no `LARP_SIXTY_BG`, c3bench4 settled it);
the cuts are on by default (rounds 6, 11); to compare, `-Passes 4 -Cuts none,marks+feed,marks+feed,none`
(not `turns`, which falls on different spots). Read with `runlog.py sixty <tag> --exe <larp.exe>` (every check `ok`;
the `rec_*_by` keys) and `runlog.py sixty-passes <tag>` (a cut counts when its per-segment `avg`
delta's quartiles lie outside the noise floor's range); shots and every WARN/ERROR as for any run.
