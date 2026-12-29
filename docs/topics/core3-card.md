# Core 3's card time: what the card waits for, and what changes it

What sets the frame today: [core3-cpu.md](core3-cpu.md).

## The card's work in order

The card is busy 20-22 ms of a frame of 39-45 at suburbs-south. On a faster processor that is what is left. (c4waits1, c4card1, c4skip1)

**What its counters say** (Nsight Systems' sampling at 10 kHz beside the run, 66 whole frames of c4card1; no capture):

| of 21.1 ms in one block | ms |
|---|---|
| dispatches, shader units under 40 % full (17.5 % on average) | 6.8 |
| dispatches, fuller | 1.3 |
| units under 5 % full, no draw starting | 3.7 |
| a pause inside | 1.1 |
| units under 5 % full, draws starting | 1.65 |
| geometry | 3.9 |
| pixels | 2.5 |

- The shader units are held 14.1 % and issue in 13.3 % of their time; 18,004 draws and 1.71 million compute groups a frame. The pattern is
  the same frame after frame, with a hole of 0.6-1.3 ms at one place behind the last geometry (ray-tracing structure builds: inferred).
- So the card mostly waits for work to be started or to end, and is not short of shader power. Its clock is not the reason: 2.94 GHz while
  it works (c4card1's sample).
- By kind (c4order1, with the times' own cost in it): draws 10.2 ms, compute 8.5, ray-tracing builds 0.83-0.91, DLSS 0.88-0.93.
- The eight heaviest programs left out (`LARP_SKIP_PIPELINES`, by pass, c4skip1): 1.75 +- 0.43 ms less of 20.6. Their price is partly real;
  what followed them moved up into part of it.
- The copy queue shown busy 29 % of the time in c4order1 was our own times being read back (`LARP_CARD_TIMES`), not the title's work.

**How to see which work it is.** `LARP_CARD_TIMES=1;LARP_CARD_ORDER=<file>`: the stretches between the card's own times in order, with their
names, 20 frames after each report from bench pass 2 on (`crate::cardorder`; line `card order: window ...`). Read with
`python probes/cardorder.py <file> [--window n] [--counters <sample.sqlite>]`; with a sample of the same run beside it, each name's time
and how full the units were in it. The times themselves cost the card 2-4 ms: compare busy times only between runs that both have them.

**Counter samples** need the user's OK, and access to the counters for all users in the NVIDIA Control Panel (Developer). Sampling only:
`docs/decisions.md` rules captures out. `nsys` needs some 49 s to start and 50 s to write while the game runs.

## What a draw costs, by itself

Card tests, nothing else on the card (`crates/larp-gpu/src/frontbench.rs`: `c4card_front_bench`, `c4card_zero_rule_bench`; run with
`--ignored`):

- A draw with changed constants takes 9.1-9.9 ns, a dispatch 25-35 ns: 18,000 draws are 0.2 ms. Starting work is not what the card waits for.
- So what is left is inside the programs (inferred): each lane lives 30-45 us, most of it in reads that wait for each other: a table's word,
  the view's shift, the view, its data.
- **The title's product where zero times anything is zero** (384 of them a lane; without and with a sum behind each):

| Form | ns |
|---|---|
| a plain product | 7,944 / 10,968 |
| two compares and a select, ours | 18,004 / 21,292 |
| the smaller size compared with zero | 17,294 / 20,546 |
| Darner's factor form, zero added | 23,900 / 27,232 |
| `mad(a, b, 0)`, right only where neither can be infinite or no number | 7,934 / 10,958 |

## What a change of pipeline costs

Little in the game, so draws are not sorted by it.

- Card tests (`c4card_switch_bench`, `c4card_change_bench`): between draws of mesh programs a change costs more the longer their lanes live
  (3.3 us: 15 -> 121 ns a draw; 15.1 us: 104 -> 814; with 48 reads 176 -> 1,619). How many pipelines take turns does not matter; vertex
  programs pay about a fifth, dispatches nothing.
- In the game (c4churn1): 8,500-10,700 more changes a frame, each to a twin of the same pipeline, cost the card 1.25 ms (busy 20.93 +- 0.73
  against 19.68 +- 0.57) and the frame +0.16 +- 0.71: 0.12 us each. All the changes a frame has are then worth about 0.7 ms, those a sort
  could save under 0.4 (inferred). The switch is taken out again.

## The compute work by the length of its runs

A run is what stands between two changes of the compute program (`crate::cardzones::mark`), not between two waits: how many waits lie
between the runs is not in these times. In 540 recorded frames: 9.05 ms a frame in 1,786 runs and 80 blocks (between two draws).

| A run's length | Runs | ms |
|---|---|---|
| under 2 us | 1,277 | 0.45 |
| 2-10 us | | 1.67 |
| 10-50 us | | 3.10 |
| 50-200 us | | 2.30 |
| over 200 us | 3.7 | 1.53 |

Blocks of more than 60 runs: 3.6 a frame with 4.36 ms, their longest runs 0.69 ms together.

**Waits between them taken out: at most 0.8-3.0 ms of these 9, not tried.** The title makes about 690 barrier calls a frame, draws' included
(c3dropit2), against 1,786 runs: most runs have no wait between them already. In a recorded frame (cap62off, each program's time from the
runs above) runs cut only where one needs another's bytes take 7.4 of 8.1 ms by whole buffers, and 5.1 if two that write one buffer never
meet; its lists do not name what programs pick from a heap by themselves. Finding out which waits order nothing would need every dispatch's
reads and writes on the recording threads, which set the frame.

## The title's compute queue

The console runs some passes on a compute queue beside the draws. `LARP_COMPUTE_QUEUE=1` (off by default) gives them a host queue of that kind
(`crate::queues`); the title makes such lists only with its own five recording threads (`LARP_SUBRENDER_WORKERS=5`), as the added
ones switch its async compute off.

- **By name or by the title's fences:** both queues wait where one's lists touch what the other's wrote; with `bytitle` only where the title's own
  fences say so. The first needs every bind noted, which turns the native tables off.
- **No gain (c4async1, 16 passes, on and off in turn).** The compute queue ran 2.78 +- 0.07 ms a frame and both at once 1.38 +- 0.08, yet the
  card was busy just as long: +0.03 +- 0.29 ms, 21 places. Both queues share the same units (inferred). The submission costs 2.26 +- 0.19 ms
  more; the frame +5.75 +- 1.74 ms by name, +0.43 +- 0.84 with `bytitle`. The picture was clean.
- **What the queues wait for** (`q_why_graphics`, `q_why_compute` in the sixty line: reason, ms, waits; `q_compute`, `q_both`: ms at work): the
  compute queue stands 10.4 ms a frame, 8.5-9.8 of it at the title's fences; the graphics queue 0.6 ms, half of it for the copy queue.
- So eight recording threads with async compute, which needs patches in the title, is not built.

## Pieces on 2 MiB: no gain, taken out

The card can map a reserved buffer by whole 2 MiB only where its tiles lie on 2 MiB in the buffer and in the heap. The streamed geometry's
4 MiB chunks lie wherever a heap has room (`crate::heaps`): while loading, 108 of 139 on 2 MiB.

- **In the game nothing changes** (c4big1, 16 passes by turns): all 440-450 chunks of geometry and 125-139 of positions (2.0 GB) moved on 2 MiB and
  64 KiB past it, none left behind. The worse place cost the card +0.16 +- 0.46 ms and the frame +0.28 +- 0.66, 20 places. The picture was clean.
- A card test had promised more: reads all over 16 MB took 501 ns 64 KiB off against 211, over 256 MB 1.4 times as long, over 1 GB 1.06 times.
- Not tried: the ray-tracing structures' 64 KiB chunks (50-54 MB). The builds are 0.85 ms a frame in all.

## A second form of the programs

Darner's changes to the translated programs, beside our own form, so that one run compares both (C4SECOND). `LARP_SECOND_FORM=<passes>`
makes the second pipelines (unset: none), the cut `second` draws with them. **None of these gains on the RTX 5090 at suburbs-south**, so none
is on by default (the one that does is the next section's):

| Passes | Frame, second against first | Card busy, ms | Submitting, ms |
|---|---|---|---|
| `loops+zeros+roots+lists`, some 80 % of the draws (c4second2) | +0.89 +- 0.92 | 19.97 +- 0.53 against 19.46 +- 0.58 | 9.40 against 6.85 |
| `loops+zeros+fast+short`, every pipeline made (c4fast3) | +0.08 +- 0.65 | 19.93 +- 0.50 against 19.80 +- 0.51 | 7.00 against 6.98 |
| `counts` for mesh programs, 19,000-28,000 a frame (c4churn1) | +0.22 +- 0.66 | 19.89 +- 0.65 against 19.68 +- 0.57 | |

The card waits here; programs with less to work out wait as long. (`roots` and `lists` also need the materials' constants copied to
places on 256 bytes: 4,600-6,000 copies a frame.)

- Passes, joined by `+`, or `all` for the first four:
  - `loops`: what is the same each round is made once before the loop ([shader-size.md](shader-size.md); Darner's ce6bd9ca, -2.8 ms on an
    RTX 2080 Ti by its author);
  - `zeros`: the product above as `mad(a, b, 0)` where the program shows that both numbers are finite;
  - `roots`: a table's constants bound as root constant buffers, where the program reads them through a word at a fixed place (Darner's
    075bf172, -1.7 ms on an RTX 5070 by its author). At most 14 in compute, 8 in pixel and 3 in other programs;
  - `lists`: the lists of a program's tables bound as root constant buffers;
  - `fast`: 32-bit sums and products with fast-math flags where nothing can be infinite or is tested for it, positions left exact
    (Darner's 4de3c62e, about 15 % of the card's time by its author);
  - `counts`: a mesh program says the vertices and triangles it makes, not the most it could (`emit::meshexact`). It stays a mesh program;
  - `short`: the card's own minimum, maximum, clamp and rounding to a half in place of written-out ones;
  - `mesh`: the form before the next section's: a mesh program stays one;
  - `steps`: `loops`, and the tables' views and what is read through them too ("A march's unchanging reads");
  - `meets`: the two halves of a console wave of 64 do not wait for each other between writes of one constant to group memory (clearing it);
  - `whole`: `short`, and a half that the next operation widens again stays the float it was.
- `LARP_SECOND_FORM=<passes>:<programs>` for some programs only: `vertex`, `mesh`, `pixel`, `compute`, or hashes, joined by `+`.
- A second pipeline is made at the first draw that asks for it, compute first, by `LARP_SECOND_MAKERS` threads below normal (4; at most
  16); the first form draws until then. Above 4, and with more than 50 waiting, a frame lasts 150 ms: times count from `not_yet=0` on.
  Not for quad mask variants, nor for programs of ours in the title's place.
- Line `c4second:` every 5 s. `second` and `in_place` have to be above 0; `no_word`, `other` and `off_256` have to be 0.
- Code: `larp-shader` `emit::translate_second`; `larp-gpu` `pipeline/make/second.rs`, `draw/rooted.rs`.

## Mesh programs as vertex programs

The title draws nearly everything with mesh programs whose thread `n` writes vertex `n` and triangle `n` and nothing else. They are
translated as vertex programs where the card's waves have 32 lanes. **The first change of the programs that the card gains from: busy
18.9 ms a frame against 21.1, -2.20 +- 0.30 (c4vertex1, 52 pairs); -1.67 to -2.23 in the four runs before it.** The frame, which the
processor sets on eight cores, -0.40 +- 0.52. The processor pays for the form until the driver has compiled its pipelines a second time
(below): recording over all threads +5.89 +- 1.21 ms and the frame +0.71 +- 0.42 in the form's first run (c4mesh1), +1.67 +- 1.27 and
+0.02 +- 0.33 in its fourth (c4finish1), -0.69 +- 2.22 in c4vertex1.
The picture was the same with the camera still.

- **Switches:** `LARP_SHADER_OPT=2047` gives the mesh form back (it translates and compiles everything again); `LARP_SECOND_FORM=mesh:mesh`
  with the cut `second` holds the mesh form against the regular one in one run.

- **Why it gains** (card test `c4card_record_bench`, ns a draw, mesh form against vertex form): one group 276 against 114, eight programs in
  turn 502 against 190, 16 groups 1,891 against 1,280, 64 groups 11,563 against 5,138. The card starts a group of 128 threads as one wave of
  32 that does its vertices in four rounds (inferred).
- **The program** (`larp-shader` `emit/bitcode/unmesh.rs`): a group is a draw of three corners a triangle. The body runs twice for each corner:
  as the thread of the triangle, for the vertex the corner names, then as that vertex' thread. A culled triangle gets one position three times.
- **Several groups in one wave:** nothing asks another lane. What the whole group has alike is the lane's own value; the rest is what thread 0
  has there, for which the program runs a third time first.
- **Which ones:** 8,594 of the game's 8,681; 5 use group memory and 82 read other lanes. Checked by running both forms of each on the same
  input: 268,770 corners, none different; instructions 102 %. The validator refuses 71 of them as mesh programs (over 32 KiB of output)
  and not as vertex programs. Of the 87 that stay none tests for an equal depth (`c4mesh_which_programs_stay`).
- **The draws** (`draw/meshverts.rs`): `DispatchMesh(x)` is `x` instances. For an indirect one the title's record is the *count* of a table of
  draws, so nothing is copied, converted or waited for. The group's number comes by a vertex stream in slot 31. Both tables lie in the
  card's memory, or in the PC's where the processor cannot map the card's (no resizable BAR).
- Line `c3dropit bind:`: `mesh_direct` and `mesh_indirect` have to be above 0 (2,000-3,600 and 7,400-12,200 a frame), `mesh_lost` 0;
  `mesh_left` counts the draws of programs that stay mesh programs (4 a frame at suburbs-south).

**What the recording threads pay is the driver's, at `SetPipelineState`:** 8.47 ms a frame against 6.12 (c4early1, `LARP_PCS_STATES`), in a
few functions that look a variant of the program up by its whole key under a lock. The indirect draws cost no more there (5.80 against 5.67).
It is for pipelines the driver has not compiled a second time yet: with that compiling off both forms cost the same, twice as much (12.0 and
12.5 ms, c4still1), and the difference shrinks as it gets on (`draw_part_sets` +3.3 ms in the form's first run, +3.0 falling to +2.2 in its
second). By itself no form is dearer to set (card test `c4card_cold_recording_bench`, one thread, 512 programs a form, ns):

| | Mesh | Vertex, number by a stream | Vertex, number by the draw (shader model 6.8) |
|---|---|---|---|
| a pipeline set, caches warm | 144-194 | 189-195 | 193-195 |
| a pipeline set, caches empty | 584-592 | 597-738 | 581-586 |
| an indirect draw, caches warm | 114 | 190 | 195 |
| an indirect draw, caches empty | 244 | 363 | 269 |

With the first 16 lines of the pipeline's object asked for four draws ahead, a set with empty caches takes 392-421 in every form. In the game
that gained nothing: asked for as the title sets the pipeline, -0.19 +- 0.50 ms (c4early1). Taken out.

### Each vertex of a group once: slower, taken out

A vertex program of three corners a triangle works each vertex out several times. Built whole (C4SHARE): a compute program made of the title's
own mesh program writes an index buffer ahead of a run of mesh draws, and each vertex is worked out once. All 6,395 programs that can
have it drew the same triangles. In the game (c4share1, 18 passes by turns) the mesh draws gained 0.23 ms (5.39 to 5.16) and writing the
indices cost 0.66: **the card's work +0.47 +- 0.09 ms, the frame +0.52**. The card test (64 groups 4,971 ns against 1,452) had said -1.3 to
-2.5 ms: it draws groups whose vertices all count, and the game's heaviest mesh draws are bound by what comes after the vertices (inferred).

## Programs with more passes of their own

The second-form passes `meets`, `whole` and `steps` gain nothing over all programs, but do for a few heavy ones. Thirteen are translated with them
from the start (`larp-shader` `emit/by_hash/more_passes.rs`); `LARP_MORE_PASSES=0` leaves them as the others.

- c4meets1 (20 passes by turns, windows of equal place paired): all stretches of the card 18.651 to 18.254 ms a frame (-0.397 +- 0.152).
  By program: `f8425d3c` 0.191 to 0.051, `87df9971` 0.169 to 0.150, `fd465200` 0.087 to 0.069, `418f3fdf` 0.156 to 0.139, `71883e40` 0.046 to
  0.030; `eae3498e` unchanged. The frame, which the processor sets, -0.26 ms, inside the noise. Same picture.
- Why (inferred): a console wave of 64 is two of ours, which waited for each other between writes that only clear group memory.
- `eae3498e` is a group of 1,024 threads of which one works: all of them go round its loop. At most 0.1 ms, not built.

## A heavy list's thread first (`heavy`)

On by default since c4group1, in the place of `side`, which holds every recording thread at highest all the time. `heavy` raises one only
while it records a list that took 3 ms or more last time (`crate::weigh`). Line `c4card heavy: cut= raised= refused=`.

- c4group1 (11 stretches each): `heavy` -0.87 +- 0.43 ms against `side`, p99 52.9 against 58.4; `side` -1.22 +- 1.00 against neither.
- c4skip1 (16 and 14 stretches): -0.43 +- 0.75 ms against `side`, p99 51.6 against 53.4. The card's busy time is the same.
- Measured at suburbs-south only.

## Ideas held against the card first

Card tests ahead of a change (`larp-gpu` `frontbench/builds.rs`, ignored; no game). 48 structures of 3 x 2,799 triangles, microseconds in all:

| | Fast build | Fast trace |
|---|---|---|
| updates side by side | 20 | 92 |
| ... in three calls of 16, a wait ahead of and behind each | 53 | 234 |
| ... the same calls joined ("Ray-tracing builds joined") | 20 | 92 |
| ... a wait behind each update | 710 | 3,170 |
| five top levels of 1,700 instances side by side | 112 | 106 |
| one of them | 109 | 102 |

- **The waits are what costs**, not the updates. The compacted size asked for behind each update costs 2.5-5 us in all: not worth a change.
- **The driver leaves unchanging reads in a loop** (`c4card_loop_reads_bench`): a step with 15 views picked and read takes 283 ns, with the
  views picked before the loop 223, with their constants read before it too 144 (2,048 groups: 881, 637, 311).
- **Depth is the same bit for bit** in both forms of a mesh program (`emit/meshexact/tests.rs`): a pass of one form may test for equal depth
  against a pass of the other.

## Ray-tracing builds joined (`rtjoin`)

On by default with `rtwaits` (compute named before the barrier behind a build). The title hands its bottom levels over in batches of 16 and puts no barrier between them
(0x140fe4e50, title); the layer waited ahead of and behind every batch. With the cut a call's builds are held on the list (`rt/join.rs`) and
recorded with the next calls' in one go, with one wait behind them all.

- **They are sent** ahead of whatever is recorded next that could see them: a barrier, a draw, dispatch or copy, a call with top levels, and a
  call one of whose builds has the same destination or scratch as one held.
- **Line `c3bv rtread:`**, part `joined:`. `calls_joined` has to be above 0, `lost` 0, `sets` without a bad one. The part `asks` counts the
  builds by the flags the title gives them.
- Checked on the card: held builds give the compacted sizes direct ones do, whichever way into the list comes next.
- c4steps1 of 27 December (7 passes each, in turns, windows of equal place paired): the ray-tracing builds and position copies 0.817 to
  0.536 ms of the card a frame (-0.281 +- 0.020), all stretches -0.44 +- 0.13; recording a call's builds from 55-127 to some 16 us; no
  build lost. The frame did not move (+0.13 +- 0.49): the processor set it.
- The title builds with fast build or no flag but for one top level a frame, and all its updates (47-58 a frame) with fast build: nothing to
  gain by other flags (part `asks`).

## A march's unchanging reads

The second-form pass `steps` takes out of a loop what each step of the light gathering reads anew though it cannot change: the tables' views,
their shifts and the constants read through them (`emit/bitcode/loops.rs`, `opt::STEPS`). The driver leaves such reads in the loop (the card
test above). **Next to no gain in the game** (c4steps1 of 27 December, 33 programs): `87df9971` 0.168 to 0.150 ms, `9938c251` 0.077 to 0.066,
`915ed81e` 0.390 to 0.382, the rest nothing; all stretches -0.001 +- 0.135. So these reads are not what the marches wait for.

## Things to draw, by pipeline: no gain, taken out

- FUN_140139bb0(list, bucket, ...) records the title's lists of things to draw: count at +0x24, entries at +0x28, 0x20 bytes each, the thing
  at +8, a state word at +0x1c. For each that passes the masks it calls the thing's function at slot 0x30 (0x140139ed2). (title)
- The entries stand as the visibility scan found them: 5,761 runs of draws with one graphics pipeline a frame, where 976 would do by list and
  targets (counted in a recorded frame of c4native5).
- A copy grouped by the pipeline of each thing's first draw (`grouped`): -0.04 +- 0.72 ms of the frame (c4group1).
