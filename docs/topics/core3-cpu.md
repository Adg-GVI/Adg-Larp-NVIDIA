# Core 3's processor time: where it goes, what sets the frame, what is left

Measured at suburbs-south with frame generation off and `lod_scale` 2 (Ryzen 7 5800X3D, 8 cores, 16 threads). How it is measured:
[core3-sixty-line.md](core3-sixty-line.md) "Jobs", "The trace from outside". The frame model and the cuts' older
figures: [core3-sixty.md](core3-sixty.md).

## Where it goes (c3cpu2)

Windows' trace of 571 frames of 47.5 ms, nothing lost; our own timers agree within 5 %. All figures are ms of processor time a frame; 16
threads have 760 of them in 47.5 ms. larp's process took 614 (1.9 not told apart; by thread the largest are named).

| Whose code | ms | | By thread | ms |
|---|---|---|---|---|
| the title's | 261.6 | | job workers x15 | 259.7 |
| larp's | 157.2 | | recording x8 | 108.6 |
| NVIDIA's compiler, in the background | 53.6 | | the D3D runtime's background threads | 70.3 |
| the driver and D3D12 | 46.6 | | companions x8 (cut `long`, off since) | 58.6 |
| Windows, for the process | 33.1 | | audio mixer | 27.6 |
| the measuring (not there in play) | 59.6 | | submit, storage, render, loader | 21.9, 20.5, 9.4, 9.1 |

- **larp's own by work:** binding resources 76.3, watched writes to title memory 20.1, the rest of a draw 18.0, Opus and effects 15.5,
  streaming 15.0, handing calls to the companions 14.9, lists 11.0, descriptor heaps 9.9, XMA 3.0 (with the driver's share of each).
- **No single place stands out.** The title's time lies in 16,000 functions, the largest 3.1 ms, none of them spinning. Ours is flat too:
  `stage_lists` is 20.3 ms over 1,366 instructions, then `bind` 10.4, inflating 7.2, the fed heap's writes 6.7.
- The exe is already built with the profile, whole-program optimisation and AVX2 (`Build.ps1 -Fast`).

### By thread and by function, the companions off (c3cpu13)

Samples of the instruction pointer over 1,049 frames, 543 ms a frame of all threads (`probes/pcs.py`):

| Threads | ms | whose |
|---|---|---|
| job workers | 233.9 | title 207.6, larp 16.3, copies 4.2, Windows 2.8 |
| recording | 182.8 | larp 98.5, title 44.2, NVIDIA's driver 28.4, copies 4.4, D3D12 4.0 |
| the D3D runtime's background threads | 24.6 | the driver's compiler |
| the sound's thread | 24.1 | larp 11.8 (Opus 9, effects 2), title 12.3 |
| storage | 16.3 | inflating and copies |
| the title's loader, submit, render | 11.0, 10.2, 9.4 | |

- **The title's jobs are as flat by task as by function.** The largest (`sixty tasks`, medians over the run): the object loop
  `0x143d972b0` 9.3 ms in 6 runs, culling `0x1423e00f0` 7.9 in 83, the draw packets `0x1425d7f80` 6.1 in 55; the rest under 3.
- **larp's 98.5 ms on the recording threads are flat too**: 5.7 us for each of 17,300 draws and dispatches. Tables about 40 (76,800
  a frame looked at, 27,600 built with 157,000 entries, 100,000 of them named anew: 580 cycles each), the rest of a bind 12; no line of
  code has more than 1.5 ms but the inlined table build, whose 12.4 ms lie on 589 instructions. 5.6 are the measuring's own
  clocks, not there in play.
- Locked instructions, fences and clocks in larp's recording code come to 10.0 ms, 3.3 of it clocks of the measuring.

## What sets the frame

**The update tick's chain of jobs**, not the recording. Of the 47.5 ms, by what happened on the processors:

| ms | |
|---|---|
| 18.5 | a job of the chain runs |
| 10.9 | a job of the chain was put off its processor |
| 9.9 / 2.6 | it stood in the queue of pool 0 / pool 1 |
| 2.7 | a job from before the tick |
| 1.4 | its worker was woken late |
| 0.7 | the update thread itself |

- The chain is never the same: 8,338 of 201,773 jobs were ever on it. Putting its jobs first gains nothing worth having (simulated on 60
  recorded ticks of 47.3 ms, 40.7 in the simulation: 40.2 with what was learnt from the ticks before, 37.5 knowing the future).
- The same simulation, optimistic: no job put off 26.7, no wait in a queue 34.7, neither 20.4.
- **So the frame follows the processor time of the whole process**, about 1 ms for each 16 ms saved (arithmetic). The title's own code
  alone is 16 ms a frame with all 16 threads busy with nothing else.

## What C3CPU gained

One run, states every 5 s, 113 s in all (c3cpu15): the cuts as they were (`now+long+-holds+-apart`) against `now`, both with the new shaders.

| | before | now |
|---|---|---|
| a frame, matched by place | 44.66 ms | -2.66 +- 1.31 ms |
| p99 | 65.9 ms | 57.8 ms |
| frames over 50 ms a minute | 249 | 126 |

- The new shaders' part is not in it. Across runs the card was busy 21.2 to 22.7 ms a frame with the old ones (c3cpu4 to 9) and 20.0 to 20.6
  with the new (c3cpu12 to 14, all at `now`); the picture's meters are the same. Different runs, so a hint and no pair.
- **larp's own part is not halved**: 168 of 543 ms a frame (c3cpu13, all threads), 98.5 of it on the recording threads and flat.

## Tables read in place

The title fills a table of 32-byte records for nearly every draw. larp's shaders read one word an entry, and larp made those words
at each bind as a list of its own: looked up, compared, noted, copied. Now one buffer in the card's memory that the processor maps
holds the words of all tables, each written once a fill from its record alone, and a table is named by its place
(`crates/larp-gpu/src/draw/native.rs`, whose text has the rules). Four cuts, all on by default, each switched while the run goes:

| Cut | What it does | Measured, states every 5 s |
|---|---|---|
| `native`, `tallies` | filled tables as above; the counts of writes in place without locked instructions | -1.28 +- 0.68 ms a frame, frames over 50 ms 59 to 24 a minute (c4tables2) |
| `persist`, `rest` | the title's 60 or so persistent tables too, standing until the title writes them; the null constants by one slot, and constants outside the fed heap copied once while a list would copy the same | table work of all threads 46.0 to 32.6 ms a frame; the frame -0.77 +- 0.98, not shown (c4tables3) |

- **Sound:** `LARP_NATIVE_CHECK=lead` finds every word the old way too until a benchmark's second pass. 102 million fresh and 862 million
  standing words, 0 different (c4tables3). The line is `c3cpu native:`; `other`, `different`, `standing_different` have to be 0.
- **Persistent tables:** about 12,600 looked through a frame before, 350 after; 28,000 of 28,900 binds of them are one compare.
- **Out:** one set of views for all lists, for bytes of the fed heap off 16 bytes (part of `rest` in c4tables3). Expected at 9,500 entries
  a frame from the reason `per_frame`, it met 1,145 and made 800 views a frame. `per_frame` are placed records that carry nothing;
  bytes off 16 bytes are `bytes_off`, 800 to 2,000 a frame.
- **What is left in it:** by the rate of this PC (16 to 20 ms of thread time for 1 ms of frame) binds that cost nothing would give 3 to 4 ms
  more (inferred).

## Fewer, longer lists

The title ends a command list wherever the next draws are of another group (`FUN_1450403a0`), about 130 lists a frame. A list of the host's
begins with nothing bound and has its own allocator and its own place in a submission. `crates/larp-hle/src/listcuts.rs` makes the function
return at once; its caller stores the group itself. On by default; `LARP_TITLE_LISTS=title` leaves the title's lists.

- c4prof4, passes in turn: resets and closes 130 to 65 a frame, submissions 8 to 5 (5.72 to 4.55 ms), draws the same,
  frames **-1.39 +- 0.73 ms** over 10 pairs.
- The same run skipped the write-back of a video's planes too. No video played, so the gain is put down to the lists.
- c4-lists, the lists alone: -0.85 +- 1.10 ms over 10 pairs from the second pass on (the first had the end of the load in it): the same
  direction, not shown by itself.

## A pipeline's steps

Cut `steps`, off: no gain here (c4steps1: 0.00 +- 0.56 ms over 11 pairs; `steps=17951` a frame). A bind walks each stage's plan, translation and parameter lists: some ten small allocations a
stage, each cold at most of the 20,000 binds a frame, as a list goes from pipeline to pipeline (c4prof4: the time is spread over the first
touch of each). `crates/larp-gpu/src/draw/steps.rs` lays the same out in one run of 64-byte lines when a pipeline is made, asks for them when
the title sets the pipeline, and looks at the tables of all stages under one reading of the counts.

- Pipelines with more to do at a bind (title memory by address, structures, a replacement's inputs) go the old way:
  `pipelines=[with_steps=.. <why>=..]` in the line `c3cpu native:`.
- With `LARP_NATIVE_CHECK` the old bind follows each; `steps_different` has to be 0. In c4steps1 it was not, in up to a tenth of the binds
  while the city loaded: constants alone, tables built again at another place because another thread moved what they stand by between the
  two ways. Those count as `steps_moved` now: 1 to 30 a frame in c4unseen1, with `steps_different=0` in all its 28 lines.
- Why it gains nothing (c4steps1's profile): the time of a bind lies on hundreds of instructions, none with 0.5 ms a frame.

## Root arguments at once

Cuts `roots` and `compute`, off: no gain here (c4steps2, 13 stretches each: `roots` +0.10 +- 0.68 ms, `compute` on top +0.10 +- 1.02;
17,400 and 4,100 binds a frame taken over, all compared ones the same). The title binds the tables, views and constants of its draws in one function, `FUN_140032130`,
with a list call for each: some 39,000 tables, 16,000 views and 16,000 blocks of constants a frame (c4prof4, dispatches with them), each
finding the list and taking its lock. `crates/larp-gpu/src/titleroots.rs` stands there: it makes the title's decisions from the same fields,
has the title's own functions allocate and fill the tables, and puts everything into the draw state under one lock.

- `compute`: the same for its dispatches (2,100 a frame on the recording threads), which have one flush for everything,
  `FUN_14248c2a0`, and one on the list of the async queue, `FUN_14248c6b0`: pipeline, root signature, the barriers kept back, arguments.
- Both leave to the title what is queued for a companion, a context without an open list, and lists that are not ours.
- `LARP_SIXTY` times every call of the title, some 50 ns each, which these cuts save too: with the timer on `roots` seemed to give
  -0.82 +- 0.56 ms (c4steps1). Measure what saves calls with `LARP_APITIME=0`.
- So the calls themselves are not what the draws cost: a call is some 20 ns, a bind's tables, words and the driver behind it 5 us.
- The line is `c4steps roots:`. With `LARP_NATIVE_CHECK` the title's function runs and what it bound is compared; `different` has to be 0.

## Batches a view shows nothing of

Of the 6,299 draws of instance batches recorded in one frame 3,902 are empty (`InstanceCulling`, a program on the card, finds no instance for
them; settle-list.txt of c4native5). The processor cannot leave them out for a gain:

- **Tried and taken out**: the card's own tests made before a batch's packet (`FUN_144dd1ea0`): planes, distance, levels of detail, first by
  the batch's bounds and by each instance up to 32. A run that left nothing out compared them with the card's counts (c4unseen2, 13 samples
  of the city): **494 of 9,529 draws and 92 of 3,577 packets a frame** found, for 2.7 ms of thread time; with every instance looked at 597.
  Four times what was called empty was drawn, in the main view: one batch of trees twice, one of props, and one level of another. The title
  has culled by batch before.
- **In the picture's own view** the rest is hidden behind something, which the card alone knows: 1,361 of 1,988 batches of the g-buffer pass
  empty in one frame, 840 in the next one of the same camera. The last frame's answer would let objects appear late.
- **In the shadow cascades** a batch is recorded for each of the four, and some 690 of 854 are empty. The cascades' boxes (view constants
  `+0x1e8 + 0x78*c`) against a batch's bounds would find a part, at `FUN_1435a4d50`. Their lists take 20.4 ms of thread time a frame
  (c4steps1), the empty batches at most 5 of it: 0.3 ms a frame on eight cores. Not built.
- A packet's arguments may be read back one or two frames later only while their other words are the packet's: the title uses the memory again
  after two frames (c4unseen1's 40 cases with impossible counts were that).

The card's side, and the cut `heavy`: [core3-card.md](core3-card.md).

## Two halves

The user's next processor is a Ryzen 9 9950X3D2: 32 threads, two halves with 96 MB of third-level cache each. Nothing here is measured on it.
`LARP_CORES=fast` binds nothing there, as the halves are alike (on a 9950X3D it would keep the title on one).

- **What sets the frame there** (inferred from c4tables3's two chains, recording 38.1 ms and update 41.7): free processors shorten the update
  much more, whose chain stands 10.9 ms a tick put off its processor and 12.5 ms in queues (c3cpu2). Then the recording sets the frame, and
  after it the card, which is busy 20 to 23 ms a frame at this spot whatever the processor does.
- **By role** (`crates/larp-gpu/src/threadsides.rs`): the job workers, the update and the title's other threads on one half (255 ms a frame of
  c4tables3), the recording threads with render, submit, sound, companions and the host D3D12's on the other (257). Cut `sides`: an ideal
  processor each, a full half spills over. Cut `halves`: bound to the half. The line is `c4steps halves:`; `held` has to be the sum of both sides.
  `LARP_HALVES=swap`, or `0-7/8-15` to name them (that also tries the cuts on a processor of one half).
- **The title's job workers** are constants, 8, 5, 1 and 1. `LARP_JOB_WORKERS=8` gives the second pool 8 (`larp-hle` `jobpools.rs`). The first
  cannot have more: tables by a worker's number have 8 places.
- **`long`** ("`long`, off") took processors from the jobs, which is what 32 threads have to spare: 33.0 to 19.05 ms of recording span.
- **First benchmark:** `probes\New-Cpu.ps1 -Step check`, then `place`, `chains`, `binds`, `lists`, `pool`, `forms` and `flights`, one run each: the threads' places;
  `long`, `ready` and `side` on the best of them; `roots`, `compute`, `steps` and the card's waits on the best of them; the title's many lists against the joined ones
  (less work, but a longer longest list, which is what may set the frame there); `LARP_JOB_WORKERS=8` against 5;
  mesh programs as vertex programs against mesh programs ([core3-card.md](core3-card.md)); two frames in flight. `-More LARP_UPSCALER_SCALE=0.5`
  makes the card the limit of any step.
- Its power plan has to stay High performance: on others AMD's driver can put one half to sleep while a game runs.

## 20 ms a frame at this spot

Not to be reached with cuts of ours (inferred from the figures above): the title's own work is 16.4 ms with perfect use of every thread,
its longest chain 18.5 ms without a single wait, and the card itself is busy 20 to 26 ms a frame (c3cpu3-7). What would bring it nearer: a
faster processor; `lod_scale` 1 (-6.9 ms; the user keeps 2, 2026-12-21); frame generation, which shows twice the pictures.

## Tried here

| What | Result |
|---|---|
| Recording on the title's threads again (`long` off) | in: next section |
| Fed heap: threads wait only where their bytes meet (`apart`) | in: 12.6 +- 1.3 ms a frame less of the title's threads in larp's writes (c3cpu14; [bv-ports.md](bv-ports.md) "The fed heap written in place") |
| Buffer views a list only holds named in one place (`holds`) | in: entries by the long way 42,800 to 19,200 a frame (c3cpu13), none different (c3cpu14) |
| The beat off (`-pace`, `-pace+-picture`) | out: +0.34 +- 1.13 and +0.19 +- 1.02 against it on (c3cpu7), and the change from frame to frame 2.24 to 3.7 ms: it costs nothing and evens the frames |
| `side` off (render and recording threads at normal) | +5.82 +- 1.02 (c3cpu6), +5.82 +- 1.20 (c3cpu8), +5.7 (c3cpu5); with the longer lists and `native` in only +1.22 +- 1.00 (c4group1). `heavy` stands in its place ([core3-card.md](core3-card.md)) |
| A woken thread moved to processors with room (`spread`) | out: -0.79 +- 0.73 (c3cpu4), -0.04 +- 0.99 (c3cpu5); its own counter, the wait after a wake, stayed at 48.5 ms a frame |
| The job pools wake a worker for 4 units of work, not 16 (`FUN_144da4200`) | out: +0.39 +- 1.10 (c3cpu4). A signal finds hundreds of units queued, so the title wakes nearly all already (8.4 workers, 9.2 with it) |
| The job workers at the title's own priority (2, `-jobs`) | no gain shown: c3cpu3's -2.22 was `side`'s ("States every 5 s"). It would also put a whole pool above normal (decisions.md "Safety of the PC") |
| 64 KiB pages (`MEM_64K_PAGES`, no right needed, write watching too) | no faster at random reads over 4 MB to 1 GB (test program, twice): not built in |
| The driver's background compiling off | no gain, three times (bv-ports.md "The driver's background compiling") |
| Object distance by the view that asks (shadow and reflection views at the console's distance, the picture at 2x) | no gain: +0.01 +- 1.91 and +0.18 +- 2.21 ms (c3cpu9); taken out |
| Look-ahead in the title's two loops over objects and draw packets (`fetch`: larp's own loops with prefetches in their place) | out: the tasks -0.59 +- 1.26 and -0.25 +- 1.08 ms (c3cpu13). Only 7,000 objects and 3,400 packets a frame, 2.7 and 5.3 us each: the time is the work inside, not the first touch |
| The title's heaps and its program on 2 MiB pages, as on the console | out: -0.38 +- 0.48 ms over three runs ("2 MiB pages") |
| Far shadow cascades every second frame | not built: cascade 3 has 254 draws a frame (cap62off), little to save |

- **Windows and a woken thread** (test program, Windows 11 26100): the ready threads of four processors share one queue. With its four
  taken a woken thread waits there (0.8 ms on average) though the other twelve run threads of lower priority; moving its ideal processor first
  makes it 6 us. In the game most of those others are of the same priority, which gives nothing (inferred).

### `long`, off

The companions (core3-sixty.md "Translation off the title's threads") gained 7 ms while the recording set the frame (c3beat1). Now they
take processors from the jobs, and handing them the calls costs 15 ms of processor time a frame. Three runs, states every 5 s, off against on:

| | c3cpu4 | c3cpu6 | c3cpu8 (2 passes) |
|---|---|---|---|
| a frame, matched by place | -1.91 +- 0.89 ms | -2.55 +- 0.84 ms | -1.96 +- 1.01 ms |
| p99 | 61.3 to 56.0 | 65.3 to 56.6 | 58.5 to 53.6 |
| frames over 50 ms a minute | 180 to 80 | 202 to 101 | 133 to 58 |
| median change from one frame to the next | 3.25 to 2.23 ms | 3.45 to 2.30 ms | not read |

The longest item ends the recording later (`rec_tail` 1.2 to 5.9 ms), which the frame no longer waits for. `LARP_SIXTY_CUTS=now+long` has
the companions back.

## 2 MiB pages

The title asks for 2 MiB pages for its general heaps itself: three of 1,172, 563 and 596 MiB (`XMemVirtualAlloc(0, size, 0x20003000, 0x183,
0x22004)` in `FUN_141e1cf60`). On the console it has them. Here they lie on 4 KiB pages, and so does its program (185 MiB, 100 of them code). Put
on 2 MiB pages they gain nothing that can be told from the noise, so they stay as they are (2026-12-26). Large against small, 3 s left out
after each change of state:

| | On large pages | States held | A frame, matched by place |
|---|---|---|---|
| c3cpu17 | the program, the first heap | 5 s, 4 passes | -0.49 +- 1.12 ms |
| c3cpu18 | the same | 10 s, 6 passes | -0.54 +- 0.85 ms |
| c3cpu19 | the program, all three heaps | 10 s, 6 passes | -0.25 +- 0.67 ms |
| together | | | -0.38 +- 0.48 ms |

- All pages were large by Windows' own record of each (87 of the program, 586 + 281 + 298 of the heaps), none refused, in every turn.
- **With 1 s left out c3cpu17 showed -1.37 +- 0.99**: the way back to small pages takes twice as long (0.5 against 0.25 s for the first heap), and
  the frames after it are slow. A state whose change costs something needs long holds: name it twice in `-Cuts`.
- **Where the title's code stands** (the memory operand of the instruction each running thread was stopped at, c3cpu19): 70.0 % of its looks at an
  instruction without one, stack 8.0, first heap 7.5, third heap 5.8, the program's own data 4.2, streaming pool 2.6, others 1.9. So little of its
  time stands at the heaps, and the size of their pages can change only a part of that (inferred).
- What it takes, should it be tried again: the right "Lock pages in memory" (`SeLockMemoryPrivilege`; without it error 1300; a new sign-in after it
  is given; an account that is not started as administrator holds it too). The pages are taken whole, locked, and without write watching.
  Windows puts the program at any multiple of 64 KiB, and only its whole 2 MiB pieces can be large; its section `.retplne` may not even be read
  (c3cpu16 died of that). It must not move while a thread reads a file into it.
- The streaming pool (64 KiB pages, mapped one by one as the title streams) cannot have them: it is mapped so on the console too.

## Culling: which objects a view draws

Job FUN_1423e00f0, then FUN_144f2aa50 and FUN_144f2b980, 19 ms of processor time a frame at suburbs-south (c3cpu9). (title)

- It walks groups of objects in columns: class and distance at +0x20, the distance at +0x90, the culled mask at +0xb0 (FUN_144f2ea90 loads
  them, FUN_140096f50 tests a group against a view, FUN_144f2e420 and FUN_144f2da60 write what passes).
- A view is a bit of a mask, given out by FUN_142607b90. Class 5 is tested apart from the others.
- A distance for each kind of view was built into the test and flown (c3cpu9): no gain ("Tried here").

## The loops over objects

Each frame the title's jobs walk two arrays whose entries name something far away in memory. Both are a chain of waits for it: the entry, the
object, its handler, the handler's table of functions. (title)

- **Objects.** Task FUN_1426777b0 shares the frame's visible objects out: FUN_144eea9a0(range) takes entry after entry with a locked add on
  `range[0]` up to `range[1]`. The list is at `[0x1477ae168]`, 32 bytes an entry: the object, +0xc bit 0 that it is there, +0x10 a word for
  the handler above eight bits. The object's draw handler is at +0x28, its function +0x10 is called with (handler, object, the frame's number
  at 0x1477ae494, the word). Usual ones: 0x1400792d0, 0x14008eee0, 0x144eeaa70, 0x1435b6ad0.
- **Packets.** Task FUN_1425d7f80 makes a view's draw packets: FUN_144eb1340(view, from, to) goes through the list
  `[0x148563b90 + i32 [view+0x184] * 16]`, 16 bytes an entry: the handler and three 16-bit numbers. The handler's function +0x198 (usual:
  0x1400699b0, 0x140069cd0) counts its packets up under a lock at handler+0x2b0.
- larp's own loops in their place, asking for the entries ahead, gained nothing (c3cpu13, "Tried here"; taken out).
- FUN_145129810 only calls on: its object is a function's argument and, at +8, the function. The jobs' line names what it calls.

## States every 5 s: what they could not show

Until 2026-12-26 `side` and `wake` were switched one window late with `Run-Bench -Windows` (`threadset::step` ran before the cuts changed),
so a window held the priorities of the state before it. By passes they were right, and so was `jobs` in both. Read again:

- c3cpu3 (`now`, `now+-jobs`, `now+-jobs+-side`): its `now` had `side` off, the other two had it on. It says nothing of `-jobs`.
- c3bv3 (`side` and `still` by turns) showed `side` 1.5 ms slower; c3bv6 found nothing. No default was set by either.
- Now the lines are written for the 5 s that end, then the cuts change, then the priorities. `c3dropit side:` shows it: with `on=1` every
  thread of the side at highest but those that came to it in these 5 s (`new=`; raised right after the line), with `on=0` none raised (`check=ok`).
