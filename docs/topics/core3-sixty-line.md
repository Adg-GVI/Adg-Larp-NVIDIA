# Core 3's measurement line (`LARP_SIXTY`, C3SIXTY)

The line that maps where a frame goes, for [core3-sixty.md](core3-sixty.md).

## The line

`crates/larp-gpu/src/sixty.rs`, `apps/larp/src/sixty.rs`, marked hooks in `larp-hle`
`waits.rs`, `larp-gpu` `submitzones.rs` and `framewaits.rs`. Off by default. `LARP_SIXTY=1`: the
line; `=2`: with the sampler (stops each sampled thread every 2 ms for its instruction pointer:
costs frame time). One INFO line every 5 s, target `larp_gpu::sixty`, `key=value` fields, all
`ms` per frame of the window unless named:

```
sixty: window_s= frames= frame_ms= pres_p50= pres_p95= pres_p99= pres_max= pres_sum_s= pres_check=
 | render= render_work= throttle= throttle_render= throttle_n= update= tick= reflex_sleep= submit= execute=
 present_call= rec_n= rec_sum= rec_max= jobs_n= jobs_sum= jobs_max= title_other= title_other_top=+0x..
 sleep_render= sleep_rec= sleep_update= sleep_submit= sleep_jobs= sleep_other= top_sleep=
 | wait_render= wait_rec= wait_submit= wait_update= wait_jobs= wait_other= frame_wait= render_rest=
 update_rest= submit_rest= wait_check= top_render= top_update= top_submit= top_rec=
 | rec_items= rec_item_wall= rec_item_cpu= rec_off= rec_active= rec_par= rec_check= cuts=
 rec_spans= rec_span_items= rec_long= rec_long_share= rec_long_rank= rec_long_start= rec_solo= rec_tail=
 rec_even= span_check= marks= marks_skipped= feed_n= feed_held= feed_mb= rec_long_by=<key>:<ms>,...
 rec_bind_by=<key>:<ms>,... rec_bind= rec_long_bind=
 rec_last_by= rec_items_by= rec_keys= by_check= heap_pass_*= (n, ms, parts, slots by why, copies, ...)
 heap_pass_by=<key>:<ms>,...,none:<ms> heap_pass_mirror_made= made_same= made_seen= off= slices= moves=
 wait= max= sys_busy= sys_other= sys_cpus= heap_pass_check=
 | sub=<place>:<ms>,... sub_sum= sub_queue= sub_check= sub_host= sub_other=
 | prep= card_waits= relay= land= pipelines= larp_other= host= host_top= host_by=<name>:<ms>,...
 prio=<role>:<priority>x<n>,... jobs_low= jobs_again= d3dbg= d3dbg_n= bg=
 | process= seen= unseen_pct= cpu_check= hw_threads=
 | card_idle= card_busy= card_behind= card_stood= card_span_s= card_check= card_title= rec_span_share=
 | pso_title= pso_loaded= pso_made= pso_here= pso_ms=
 [| split_render=a/b/c/d/e/f/g/h/i split_rec= split_submit= split_update= split_d3dbg= park_render=
  park_rec= park_submit= park_update= split_cov= kern=a/b/c/d/e park_check=
  | hot_render=<fn>:<ms>,... hot_rec= hot_submit= hot_update= hot_d3dbg=
  | parks_render=<i|o>/<stub><<caller><...:<ms>,... parks_rec= parks_submit= parks_update= line_rec=larp+0x..:<ms>,...
  line_fn=larp+<fn>/larp+<block>:<ms>,... sysc_rec=<dll>+0x..<<caller><...:<ms>,...]
 | bound=<part|chain> largest= bound_share= flights= flights2_share=
```
(one line in the log; broken here for reading). Read it with `python probes\runlog.py sixty
<tag> [--exe <larp.exe>]` or the runlog MCP's `run_sixty`: medians per state of the in-run
switches, checks that are off, the submit split, the wait places, the sampler's split and hot
functions (`--exe` names `larp+0x..` from the build's PDB).

- **Threads** (`QueryThreadCycleTime` at each line, cycles over the window's TSC rate): the
  title's by the function they run (at its `CreateThread`), the update thread by its tick,
  larp's by name, D3D12's background threads (`d3dbg`), the rest host. `*_max`: the busiest one.
- **Waits:** `throttle` = FUN_142474740's calls; `tick` the hooked game tick; `reflex_sleep`;
  `execute`/`present_call` the title's calls into larp; `sleep_*` the title's `Sleep` loops (call
  plus gaps under 100 µs), `top_sleep` their three heaviest places (Ghidra addresses); the sound's two threads are
  not among them ([chapter3-play.md](chapter3-play.md) "What stops the mixer").
  `wait_*`: the title's blocking waits (`WaitForSingleObject(Ex)`, `WaitForMultipleObjects`,
  served by `waits.rs` only while `LARP_SIXTY` is set) by role, `wait_rec` and `wait_jobs` summed
  over their threads; `top_render`/`top_update`/`top_submit`/`top_rec`: each role's three
  longest waiting places (the first title frame outside the wait wrappers FUN_1400569f0,
  FUN_144e7f340, FUN_140006180, FUN_1401784d0; waits of 20 µs or more). `frame_wait`: larp's
  frame event waits (`frame::wait`). `*_rest` = frame − busy − waits − sleeps − frame_wait for
  the one-thread roles: ready but not running (cores taken), or blocked inside larp.
- **Recording items** (FUN_1443c4370 hooked): `rec_items` a frame, their wall time summed
  (`rec_item_wall`), their processor time (`rec_item_cpu`), `rec_off` = wall − processor (an
  item stood: preempted, or a lock or wait inside larp or the driver), `rec_active` how long at
  least one item ran (the recording's span of the frame), `rec_par` = wall / active (threads at
  work at once).
- **Spans** (round 4; a span is a stretch with at least one item running): `rec_spans` a frame,
  `rec_span_items` items a span; `rec_long` each span's longest item (wall) a frame and
  `rec_long_share` = `rec_long` / `rec_active`; `rec_long_rank` its order among the span's
  items and `rec_long_start` its start in the span (0 first, 1 last; means over spans);
  `rec_solo` the time one item alone ran, `rec_tail` the span's last such stretch;
  `rec_even` = `rec_item_wall` / `rec_n` (the span if the items spread evenly).
- **By draw list** (round 5): an item's key is `title@<function>/<int>/<slot>`, read from the
  ring item's list (`*item`: +8 the function `FUN_1443c3890` calls, +0x18 its int, +0x1c the
  slot); `rec_long_by` the spans' longest items (sums to `rec_long`), `rec_last_by` the items
  that ended a span alone (sums to `rec_tail`), `rec_items_by` every item's wall (sums to
  `rec_item_wall`), heaviest 4/4/6, ms a frame; `rec_keys` (≤256, more under `/*/*`).
- **The bind inside items** (C3PATHS): `draw.rs`'s `BindTimer` adds its cycles to the item that
  runs on the thread; `rec_bind` all items' bind ms a frame, `rec_long_bind` the bind inside the
  spans' longest items (part of `rec_long`), `rec_bind_by` by item key, heaviest first.
- **Cuts** (round 4): `cuts=` the cuts on through the window (`none` or `marks`, `feed`, `jobs`, `defer`, `runs`, `close`, `long`, `pace`
  joined by `+`; `mixed` if a pass began inside); `jobs_low`/`jobs_again` workers lowered/re-lowered; `marks` / `marks_skipped` program markers set and passed over a frame;
  `feed_n` the fed heap's lock sections a frame, `feed_held` ms they held it, `feed_mb` MB copied.
- **Submission** (`submitzones`' places, exclusive): `sub` the submit thread's places over 0.05
  ms (`passes` since C3HUNT: the heap pass made ahead, waited for and brought up to date by a submission, in `queue` and
  `release` before); `sub_sum` all; `sub_queue` inside the title's `ExecuteCommandLists`; `sub_host` larp's own
  D3D12 calls in them; `sub_other` places on other threads (relay, land).
- **larp and card:** `prep`/`card_waits` the frame line's preparing and waits for the card;
  `card_idle` nothing of ours queued (the card clock), `card_busy = frame_ms × (1 − idle / span)`,
  `card_behind` idle while we prepared, `card_stood` we waited for the card, `card_title` = idle −
  behind. `rec_span_share` = `rec_active` / frame.
- **Pipelines** (`pipeline::sixty_counts`): `pso_title`, `pso_loaded`, `pso_made`, `pso_here`, `pso_ms`;
  those made ahead by workers are in loaded, made and ms (`docs/topics/pipelines.md` "One of each other set, ahead").
- **Sampler** (`=2`): render, recording, submit, update, D3D12 background and job workers (`hot_jobs`
  12 functions); each sample's cycles go to the module its instruction pointer is in, `split_*` = title / larp /
  system DLLs / `D3D12Core`+`d3d12`+`dxgi` / NVIDIA's driver `nvwgf2umx` / NVIDIA's compiler
  `nvgpucomp64` / Streamline and NGX / other, as ms of the role's busy time; `split_cov` sampled
  cycles over the census's (≈1). `hot_*`: the six heaviest functions per role (the module's
  function table; `~` marks code outside every entry, by 256-byte block): `title@0x14...`
  (Ghidra), `larp+0x..` (named offline), `<dll>+0x..`.
  - **Parked** (round 3, the 9th class of `split_*`): a sample whose instruction pointer is right
    after a `syscall` (bytes 0F 05) stands in a system call; its cycles since the last look ran
    before it parked, place unknown, so they go to `parked`, not to the stub (nor `hot_*`).
  - **Where the frame threads stand** (`park_<slot>` ms a frame summed over the slot's threads,
    `parks_<slot>` its six heaviest places): render, recording, submit and update threads are
    looked at every 2 ms also when they did not run. Parked: the stub (`ntdll+0x..`) and its
    first three title or larp callers, unwound (x64 unwind codes, `RtlLookupFunctionEntry` after
    the thread runs again) from an 8 KB copy of its stack taken while it was stopped; title
    frames inside the wait wrappers are skipped. Not running and not in a system call: `ready`
    (preempted, or a page in; since round 4 a thread counts as not running when its cycles did
    not grow while it was stopped). `i/` inside a recording item (FUN_1443c4370), `o/` outside.
    runlog names larp frames from the PDB (`--exe`), at the call before each return address.
    The unwinder applies only the prolog codes that ran at the stopped instruction.
  - `sysc_rec` (round 4): a recording thread running in a system DLL, by its function and its
    first three title or larp callers (as `parks_*`): who calls `RtlAllocateHeap`.
  - `kern`: kernel time per slot (render/rec/submit/update/d3dbg, ms of its busy time;
    `GetThreadTimes` every 50 ms). `line_rec`: the recording threads' ten heaviest 32-byte blocks
    of larp's code, named to function and source line by runlog (`--exe`; keep the run's exe:
    a rebuild into the same folder renames every offset). A block starts no earlier than its
    function (round 6). `line_fn` (round 6): the three (round 7) heaviest functions' eight heaviest blocks.
- **Checks:** `pres_check` the presents' intervals sum to the window (±2 % or two frames);
  `cpu_check` the threads' cycles match the process's (unseen ≤ 3 %); `card_check` the card
  clock's seconds span the window and its idle fits in it; `wait_check` a one-thread role's
  busy + waits + sleeps + frame_wait fit in its window (+5 %, 0.5 ms); `rec_check` the items'
  processor time fits in the recording threads' and their span in the window; `sub_check`
  `sub_queue` matches `execute` (±3 %, 0.3 ms); `park_check` a slot's standing fits in its
  threads' windows (+5 %, 1 ms); `span_check` the longest item and the lone time lie inside the
  span, the tail inside the lone time, and the spans' items match `rec_items` (±5 %, 1);
  `by_check` each by-list table sums to its figure (±1 %, 0.1 ms); `heap_pass_check` the pass's parts,
  processor time and items fit in it, its slots by why cover its slots, off and waits fit in the look. A figure whose check reads
  `off` is not reported.
- **`bound`** (inferred): of render_work, update, submit, rec_max, card_busy, the part at 0.85
  of the frame or more holds it (`bound=<part>`); under that `bound=chain`, the frame is the
  chain of waits between them (read the `wait_*`/`top_*`, `rest`, `card_title`,
  `rec_span_share`). `largest=` names the largest part either way, `bound_share` its share.

## The tail line

In dev builds `LARP_BENCH_TAIL=1` with `LARP_SIXTY=1` or `2` adds `-tail.csv` at benchmark end.
Join it to `-frames.csv` by `seq,frame`. The tail index counts host intervals. The benchmark reads its
clock slightly later. For two consecutive indices, `host_us` plus the change in `lag_us` must reproduce
the benchmark interval within 3 µs. Use rows marked `ok` only. A missing sample starts a new sequence.
The same row carries submit wait and texture send times in µs, and completed storage requests and KB.
Those are individual counters. A wait can span more than one present. Recording these rows needs no
extra clock query or file write during the flight.
Use texture deltas only when `tex_check=ok`. Completed stages must equal submissions and their time
must equal mips, remakes, events, flips and lingers together. The drain and early wait are separate
process counters which can overlap. Storage KB count requested destinations rounded down per request.
With `LARP_BENCH_MIPS=1`, use the rows with both `mip_check` and `event_check` equal to `ok`.
The nine mip stages add up to the mip time. Event take and drain add up to the event time.
Metadata-only drains and drains issuing lists partition the total. `C3HUNT hitch` lines use the
same host index. Worker cycle samples and accumulated waits overlap across threads.
Mip lists of 512 through 16,384 operations use a texture identity index by default. Allocation failure
keeps linear lookup. With monitors, `LARP_MIP_BATCH=0` disables the index and `passes:0,1,1,0`
selects the middle two passes. Check the index against the owning list before using the saved step count.

`sixty tail:` (`crates/larp-gpu/src/sixty/tail.rs`, with `LARP_SIXTY` 1 or 2; `LARP_SIXTY_TAIL=0` leaves it out) says every
five seconds what the longest frames have that the others have not; the line above has only medians and sums. At each present
every counter is read, and its growth since the present before is that frame's. A frame over 1.45 times the window's median is
long. `long_by=<counter>:+<more>/<median>` are the counters whose mean over the long frames is most above their median over all
the window's frames (ms; `io.requests`, `io.kb`, `rec.items` and `faults` are counts), `worst_by` the same for the longest frame.
`worst_submit` (C3HUNT) is the longest frame whole, by the submitting threads: their places without those inside them, the title's own waits and
sleeps there, `other` the shorter ones, and `rest`, what no place has. The parts are the frame: a `rest` below 0 is a fault of the figures. (A place counts in the frame in
which it is left, or another begins in it.)

- `cpu.<role>` a role's threads together, `cpu1.<role>` its busiest thread, `cpu.<name>` the layer's, the host's and the
  title's other threads by name or function, `cpu.all` the process;
- `wait.<role>@<place>` and `sleep.<role>@<place>` the title's waits (counted in the frame they end in), `waits.<role>`
  their sum, `throttle.*`, `call.execute`, `call.present`, `tick`;
- `rec.*` the recording's items, wall, span, longest item and lone time; `submit.<place>` the submission's places.

With `LARP_SIXTY=2` a second line, `sixty tail functions:`, names the functions that run longer in a long frame than in another
(the sampler's threads, `<slot>/<function>:+<more>/<others>`, ms a frame; `parked`: before a system call, place unknown).

`python probes\runlog.py tail <tag>` weighs the run's lines by their long frames.

**The sampler was starved on a full processor until C3CPU** (2026-12-25): it had normal priority under the recording threads, and a
thread's registers are read by the thread itself, in the kernel, once it has a processor: so it saw threads at rest. `parked` was
18 % of `split_rec` in c3bench7-14 and 95-97 % in c3bv5 to c3d5d. Read no `split_*`, `hot_*` or `LARP_PCS` file of a run in between; the
cycles by thread, the hooked waits (`top_*`) and `apitime` hold. Now the sampler stands over all threads and lifts the one it stops
for the length of the stop (`Raised`); every slot has a `parked` class; `looks=` in `sixty threads:` says how often it looked.

## Long frames

`crates/larp-gpu/src/stall.rs`, in every build and without `LARP_SIXTY`. A world frame of 150 ms or more (`LARP_LONG_FRAME_MS`, 0: none are
said) is one that long from one present to the next, after a frame of 1,000 draws or more. All that is counted is read once at
each present: the end of one frame is the start of the next, so nothing counts in two frames or in none.

- **WARN `long frame: ...`**, from 300 ms on, four at most in a window: `times` its number among all of the run, `ms` its length, the same figure as
  in "times between presents" (the host's meter gives both), and what was done in it: `pipelines_*`, `mapping_*`, `given_back*`
  ([hle.md](hle.md) "What a frame reset costs"). `stacks=1`: the watch took every thread's stack in it, which is in its `ms`.
- **WARN `long frames: ...`**, beside each "times between presents" line (every 5 s) with some left over: the shorter ones and those past the fourth, their
  number, `ms` together, `longest_ms`, and what was done in them. `gaps` is what the meter counted over the bound: the world frames, those
  after a loading screen's (`loading`) and those we held at the render phases (`held`), or `check=failed`, which is said also with nothing left over.
- **`long frame <n>: no present for ...`** (INFO): the watch thread, which looks ten times a second, found one that has not ended: who waits for
  what, and with no pipeline being made every thread's stack, for the first four and each 16th to the 64th.
- **The stacks hold nobody up.** Each thread stands only while its own is read, and it and the one that reads stand over all
  threads for that time (`larp-loader` `stacks.rs` `Raised`): put off its processor in between, the reader leaves it standing, be it the
  sound's or one that holds what the sound waits for. With every processor at work (test) one stood 2.3 to 2.4 s so, 0.03 ms
  raised. Leaving the sound's threads out would not help in the second case. "the longest any
  one stood" in the line says how long that was; a trial's `dumpraised=0` takes them without raising.
- **Logs before 2026-12-30** have lengths that are too long: the watch thread measured them to its own first look after the frame, and took the
  stacks in between. c3hunt12 said 1,136 ms of 369, c3hunt16 1,244 of 250 and 1,064 of 287; the counts beside them had the next
  frames' in them, a frame between two looks (254 and 250 ms in c3hunt12) was not said at all, and after 64 none was.

## Jobs

`sixty/jobs.rs`, with `LARP_SIXTY`: the title's job workers run every job through one indirect call (title+0x221c297 in
FUN_14221c1f0), so each is timed there by the job's own function: its wall by the clock, its processor time by the thread's cycles.

- `sixty jobs:` every 5 s: `cpu` and `wall` (all jobs, ms a frame), `workers` (the workers' whole processor time), `loop` (what of
  it lies outside jobs: looking for work), `missed` (jobs past the table's 4,096 places), `check`, and `by_cpu`, for each
  function `cpu/wall/runs/longest`.
- `sixty tasks:` beside it: the same time by what a job was run for. Five of the title's functions only call another (a share of a
  parallel loop title+0x2570310, a task of the graph +0x256fa70, +0x4eaa040, the queues' runners +0x48b4600 and +0x48b4670);
  their time goes to the function they call, read from the job before it runs (`WRAPPERS`, `inside`). `check` holds it against `cpu`.
- `sixty threads:`: the whole process by kind of thread (`<ms>x<threads>`), `left` = the process less the kinds' sum.
- `LARP_JOBS=<file>` writes every job, queueing, wait, wake, tick and present of pass `LARP_JOBS_PASS` (1) of a bench.
  `python probes\jobs.py <file>`: the jobs by function, and what the update tick waited for, followed backwards job by job.
- `python probes\runlog.py cpu <tag>` (`run_cpu`): both lines over the bench's segments, their sums checked.

## The trace from outside

`probes/Trace-Cpu.ps1` with Windows' own recorder (`wpr`): a sample of every processor each millisecond, every switch of a thread with
who made it ready, by stack. It sees what our own timers cannot: the kernel, the driver, threads waiting for a free processor.

- It needs administrator rights, one yes of the user's: `Trace-Cpu.ps1 -Ask -Tag <tag> -Seconds 25` beforehand (it then waits up to two
  hours for the run), or `Run-Bench.ps1 -CpuTrace 25`, which asks as it starts.
- `python probes\cputrace.py <etl> <LARP_JOBS file> <larp.exe>` reads it, names our functions by the exe's `.pdb` and Windows' by
  `<deps>\symbols`, and sets it beside the jobs' events by the clocks' pairs in the jobs file's `.txt`. `--owners`: whose code each
  kind of thread runs, the measuring apart; `--tree <n>`: what calls what, n deep. It needs the `.pdb` of the exe that flew: read it before
  the next build.
- A job's `kind` in the jobs file holds, over its lowest byte: bit 8 not done, bits 16-23 how many jobs wait for it, bits 24 on its pool.

## Places

`LARP_PCS=<file>` (with `LARP_SIXTY`; `sixty/places.rs`): from 90 s on, every 3 ms, where each thread that ran since the look
before stands, with the two title or layer functions that called it. A place's weight says only its share of its kind of
thread; what a kind took is its threads' own cycles (`= <kind> <cycles>`), by which the reader scales the shares.
With `LARP_PCS_STATES=1` the looks count from the bench's pass 2 on, each state of the cuts in a file of its own (`<file>.1`, `.2` ...),
so that two states flown by turns stand side by side.
`python probes/pcs.py <file> <larp.exe> [kinds] [--by function|line|from|<text>]` reads it with the exe's `.pdb`. The kinds
`rec:<function>/<int>/<slot>` are one draw list's recording, waits and system calls among them: where its time goes.

## Items one by one

`LARP_ITEMS=<file>` (`sixty/items.rs`): a line for every item recorded (when, how long, its draw list, draws, dispatches) and
every present. `python probes/items.py <file>` shows which lists long frames have more of. A frame is what lies between two
runs of the lighting list; the presents' lengths are not the recording's (frame generation, the queue), so a long present says
nothing of the items beside it.
