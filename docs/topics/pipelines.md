# The title's pipelines: the first launch, the warm start, the driver's cache

How larp makes all of the title's pipelines before its world, on a first launch and on the ones
after it (C3COLD, 2026-12-10), and one of each set of programs no run has drawn with (C3OPEN). Code:
`crates/larp-gpu/src/pipeline/` (`make.rs` the queue and its workers, `seed.rs` what is known ahead,
`created.rs` the PC's own lists, `blobs.rs` the compiled pipelines on disk, `ready.rs` which are there,
`coldbench.rs` the measuring).

How many there are, and what the title's files say of them: [pipeline-count.md](pipeline-count.md).

## The first launch

- **The seed** (`pipeline/seed/`, in the program): every pipeline of the list as hashes and D3D12
  state. `programs.txt`: the programs, 12 hex digits of each container's hash, by stage;
  `pipelines.txt`: state values, states, lists of states, and the sets of programs made with
  each list (format: `seed.rs` `parse`); `drawn.txt`: the keys of the 6,698 pipelines draws asked for.
- **The programs come from the player's own game**: `shaders.rpf` beside the executable (SGD5
  records, `larp-game` `sgd5.rs`) has nearly all of the 23,722 (19,088 of the 19,092 the seed had before), the executable the others. Read and
  hashed on up to 16 threads: 273 ms (test `the_game_has_every_program`). Nothing of them is in
  the repository or the program.
- `make::listed` queues the PC's own list first, then what the seed has beyond it, each with
  what goes with it (`make::queue_others`): its fade variant, and the shadow pipeline it has after
  a renderer reset (`GraphicsState::shadow_after_reset`). The title is held at its menu until none
  is left to compile, so the count there is the whole one.
- **While it is held the title draws its menu four times a second** (`pipeline/held.rs`): its threads stand above the workers' and took their
  processors for a picture nobody plays. `LARP_HOLD_FPS`: `0` its own pace, a number the frames a second, `alternate` by turns. The line
  "compiling while the title is held" says every 30 s what was made and how many processors the workers and the rest had.
- Programs the player's game does not have (another version of the title) are passed over
  (`seed_without_a_program`); the title's own creations then bring the rest as before the seed.
- `LARP_PIPELINES_SEED=0` leaves the seed out, for a comparison.
- **Keys:** `drawn.txt` holds keys that are the same on every PC (`Pending::key_anywhere`): a host
  that does not render to a 16-bit format has a stand-in in its own key. The seed's test pins
  `GraphicsState::describe`: after a change of it write the seeds anew (below).

### Writing the seeds anew

After a new version of the title, or once play found more: play until `Cache\pipelines` has it, then (under the build lock)
`LARP_CENSUS_DIR=Cache\pipelines cargo test --release -p larp-gpu --lib -- --ignored
write_the_seeds --nocapture`. It only reads the cache and the game, adds the list's pipelines to what the files have already (those
predicted from the title's files stand in no cache's list; one whose program the game no longer has goes), checks that the files read back
give the same keys, and writes the three files.

## Order and workers

- The driver keeps the code it made for a set of programs: another pipeline of the same set took
  36 ms after the first's 958, a set with the quad mask variant the full 989 (`cold_bench` with the
  driver's cache on). So the queue hands out the first pipeline of each set before the others
  (`Queue::first_of_its_set`); 12 workers in list order would have compiled 9,400 sets twice (a
  model over the list, not a run).
- One worker per logical processor while the title is held, three quarters of them in play
  (`make::worker_count`), all below normal priority (never above: 0x10E bluescreens).
- Compute programs are the slowest: 1,723 took 2.9 s each on 16 threads, the longest 31 s (run
  c3cold1).
- **Measured, run c3cold2** (5090, 16 threads, empty cache, an exe the driver had not seen): 102,843
  queued 1.5 s after the programs were read, all made at the menu in 38 min 13 s; the compute
  programs about 11 minutes, the first pipeline of each set (nearly all of it mesh programs) 25 and
  a half, the other 80,000 one and a half. Nothing was compiled after the hold: `made_without`
  stayed at 89,592 through the loading screen and the flight.
- **With C3CPU's changes, run c3cpu12**: 121,593 pipelines, a fifth more than c3cold2, in 16 min 47 s. What makes the difference: fewer
  instructions a program (shader-size.md "Fewer instructions for the driver"), the menu at four pictures a second, the driver's disk
  flushes put off (below). It flatters a little: the driver still knew the compute programs and about 10,000 pipelines of a run before,
  and against it every fourth half minute had the slow flush. With nothing known it is about 25 minutes (inferred, not run).

## Saved before the end

Four threads write the blobs (one wrote 340 a second where a first launch makes thousands), and
the end of the title waits for them while they get on, at most 25 s (`blobs::end`; a larp started
again waits 30 s for the old one). The lists are written first. A first launch that is closed
early goes on from there at the next.

## The warm start

- **The menu waits for compiles only** (`make::TO_COMPILE`): a pipeline known to have its blob on disk
  is queued behind all others (`Queue::stored`) and is loaded after the title has its input, behind
  its loading screen; `make::wait_until_all_made` (the end of the render phases) waits for what is
  left. The panel says "Compiling pipelines" while there may be some to compile and one was
  translated or compiled in this run, else "Loading pipelines".
- `ready-pipelines.bin` (`ready.rs`): each title pipeline's key and its blob's name, behind a tag
  over the sources that make the name, the translator, the replacement shaders and the host (a
  build that changes none of them keeps it). One nothing has drawn with is left alone without
  reading its translations or hashing its code; the translations are read on two threads after the
  hold. `LARP_PIPELINES_INDEX=0` off. After a change of the tag the start finds each blob by its
  programs, with the title held (some 90 s, c3live1), and writes the file anew. The other build's file is then set aside
  under its own tag (`ready-pipelines.<tag>.bin`, the six newest; C3LIVE), so builds that take turns on one cache all
  start warm; a worktree always has a tag of its own (its replacement shaders' times).
- **`shader_cache.rs` is part of its own key**: any edit of it, a visibility included, has all 19,092
  stored translations made anew at the next start (run c3play1, stopped; undone before any play).
- `host.txt`: the card and driver the blobs are for, and since when. After a driver update the old
  blobs count as none and are made anew at the menu; before this they were passed over there
  and compiled at their first draws. One the host takes after all counts again.
- The hold ends 0.5 s after the last compile where the creations are known, 3 s where not.

Measured, in seconds from the workers' start (5090; "a press taken": the title asks the store for
its add-ons 0.8 s after it; the auto-start presses every 4 s):

| Run | Input given | A press taken | World begins |
|---|---|---|---|
| c3nort14, c3benchend1 (before C3COLD) | 19.4, 20.6 | | 45.0, 46.3 |
| c3warm1 (the first after the cold one) | 83.9 | | 109.9 |
| c3warm2 (index, all loaded at the menu) | 13.8 | | 43.8 |
| c3warm3 (a new index tag) | 17.8 | 17.8 | 43.9 |
| c3warm4 (the menu waits for compiles only) | 3.8 | 15.8 | 42.0 |

In c3warm4 the 51,109 still to load took 7.3 s after the input was given and held nothing
(`queued_at_its_start=0` at the render phases). The title did not take the presses at 3.8, 7.8 and
11.8 s: its own start comes before the pipelines' now. From the add-ons' line to the world took
25.4 s in c3warm3 and in c3warm4: the title's own loading, not looked into yet.

c3warm1 loaded the same 8,597 blobs at about ten times the cost (compute 643.7 s of the threads'
time against 66.5 in c3warm2). The reading: the driver's cache was cold for loads. With the present
hold the play build on the bench's cache (c3play3, 3,408 pipelines kept there for the second time) gave
input after 2.8 s, but its loads took 55 s and the world came at 57.9 s: c3warm4 had loaded as many in
7.3 s. Mesh loads took 466 to 671 ms each in the first run from a folder (c3lmb37base1, c3bv1, c3xefg1,
c3shad10) and 11 to 17 in a later one: the driver's own cache, below.

## The quad sample mask

A fading object's pipeline has a variant that leaves out samples by the quad (`Pending::quad_of`). A depth test after the pixel program, which
such a program has anyway if it kills pixels or writes its own depth, lets the program take the mask itself from a constant: one
translation and one pipeline for both (`emit::masks_itself`, `HostPipeline`; `LARP_SHADER_OPT` bit 1024). Of the pixel programs 3,041 do, 5,502 keep a variant;
in the first launch 4,011 variants fewer are made. Test `a_program_that_masks_itself_is_its_variant`.

## The driver's own cache

- NVIDIA's driver keeps compiled code per program in `D3DSCache`, beside our blobs. Loading 400
  pipelines from blobs on 12 threads took per pipeline, with that cache off and warm: compute
  102-115 against 4.4-6.3 ms, vertex 29-48 against 2.0-2.5, mesh 229-238 against 6-8. An exe in a
  new folder starts without it; one rebuilt in its place kept it (c3warm3).
- **A second store, with one lock and a disk flush in it.** The driver's `NvMemMapStoragex.dll` keeps the code of single programs in a file
  it maps (`%USERPROFILE%\AppData\LocalLow\NVIDIA\DXCache\*.nvph`, one for each exe path, up to 4 GB). It stores one shader at a time under
  one lock, and calls `FlushViewOfFile` and `FlushFileBuffers` before it lets go: 33 to 45 ms a shader with larp's 4 GB file, under 1 ms
  with a small one. In a first launch 13 of 16 workers stood at that lock (stacks of the live workers, c3cpu10).
  `ShaderCacheControl` does not stop it: with every implicit cache off it stores and flushes as before.
- **So its two calls are answered at once** (`pipeline/driverstore.rs`, through the library's import table in our process alone) and a thread
  of ours makes the same calls every 30 s. In one run by turns of 30 s (c3cpu12) the workers had 13.3 to 14.2 processors busy with the
  flushes put off and 5.5 to 8.6 with them as they are, and made 1.7 times as many pipelines. A later process loads as fast as before
  (11 to 13 ms a pipeline either way, `another_state_in_a_later_process`).
  - Not to be done there: `VirtualQuery` of the mapping walks all its pages, 30 ms, which cost all the gain in the first version (c3cpu11).
  - The end of the game loses nothing. If the PC goes down within those 30 s the file may be half written: a mark in the pipelines'
    folder (`driver-flush.txt`) says so to the next start, which warns and names the file. It is never removed by larp.
  - `LARP_DRIVER_FLUSH=1`: the calls as the driver has them; `alternate`: so in every fourth window of the hold's line.
- `ID3D12ApplicationIdentity` (the same name for every build) was taken by the runtime and did not
  share the cache: a second program with the name compiled as cold as the first. Not used.
- `LARP_DRIVER_CACHE=off` turns it off for our process alone, for a test; the files are left as they are.

## One of each other set, ahead

A start creates what an earlier run drew with. Of the play list's sets of programs 9,625 (7,928 mesh,
1,697 vertex) have no such pipeline: their blobs are only known to be there, and the driver is given
the first of them at its first draw.

- **What that costs depends on the set, not on the blob.** c3xell3, Jason's death by explosion: three
  first draws of such sets held world frames of 511, 913 and 1,535 ms, two of them loaded from their
  blobs. c3xell2: seven new states of sets the driver had, compiled from nothing, 196 ms together. The
  play of 2026-12-23: of 552 first draws of a set loaded before, none was a load over 100 ms on a title
  thread; of 26 of the others, 5 (188 to 1,323 ms).
- **It is the driver's code for the set, and the driver keeps it.** Card test, two processes
  (`another_state_in_a_later_process`): of 50 sets the first process had given it, the second's pipelines in another
  state took 8.9 ms on average, none over 100 ms; those of 50 other sets 945 ms, 47 of them over.
- **In the game**, the same start twice from one folder (`LARP_PIPELINES_KEEP_DRAWN=0`: no pipeline loaded ahead by its
  own name): before the pass (c3open5), of 691 first draws of sets not loaded 320 waited over 100 ms, the longest 3.4 s.
  After a run that had made 8,284 of 9,406 sets (c3open7), none of 168 did, the longest 44 ms (c3open8), and of 747 of
  sets loaded 2 (195 and 171 ms). In c3open9 and c3open10 no long frame came of a pipeline.
- **So one pipeline of each such set is created and released** (`make::others_ahead`), once the stored
  ones are loaded: the one with the smallest key, so each start makes the same. Sets that share a program
  with a kept pipeline come first. No compute pipelines (all are kept), and no quad mask variants: theirs
  is a pixel program of its own, so the first draw of a new one still costs a compile.
- One with only a blob of the older sampler order is compiled anew, once, and has a right one from then
  on; the finished pipelines' index gets its name.
- Two at a time, by the workers, after everything else there is to make, within the limit in play and
  never while the title is held. `LARP_PIPELINES_AHEAD=<n>` is how many at once (0 off; more than the
  limit in play if it says so: 12 to do a new folder at the menu, below); `<n>:<s>` has it at work and at rest by turns
  of `<s>` seconds, to measure what it costs in frame time.
- **The cost**, two at a time, a still scene, turns of 20 s (c3open6): 24.4 ms a frame at rest, 25.3 at work, no long
  frame in 7 minutes. Twelve at once beside the running game make few more (3.5 a second against 2.8) and are not for
  play: c3open7 had two long frames, one of 8.6 s (what held it is not known).
- **They are counted apart** (`make::AHEAD_NOW`): the menu's hold, the wait at the render phases, frame
  generation's steady stretch, the stall watch and the stats' "now" ("Compiled by the driver") do not see them. One a draw
  asks for while it is made is an ordinary one from then on, and kept. The totals over all creations do
  have them: the stats' "Pipelines", the blobs' line, the sixty line's `pso_loaded`, `pso_made`, `pso_ms`.
  The long frames' warning names them (`of_them_ahead`, `ahead_ms`).
- With less than 25 GB free where the driver's cache (`%LOCALAPPDATA%\D3DSCache`, a junction counts as
  the disk it leads to) or the blobs lie, looked at every 30 s, the pass ends.
- **Limits.** Until the pass has first come to a set its first draw stalls as before. A program copied to a new folder
  with an old cache has some 9,400 to make: about an hour of play at 2.8 a second (c3open6), or 5 minutes standing at the
  menu with `LARP_PIPELINES_AHEAD=12` (c3openwarm, 32 a second). From then on a set is covered from the start, before
  the pass has loaded it again (c3open8); that takes 69 s, two at a time (c3openplay). Not covered: a new quad mask variant (its
  first draw 168 and 256 ms in c3open8).
- **A benchmark** holds the pass from its being asked for until it has ended (`benchrun::active`), so its figures do not
  tell how far the pass had got. In any other run that is measured set `LARP_PIPELINES_AHEAD=0`, or wait for `left=0`.

In the log: `one of each other set of programs is made ahead` every 30 s and at the end (`done` of `sets`;
done, not_made, asked_meanwhile, passed_over, no_room and left add up to sets). `a first draw waited`: each
first draw or dispatch that waited 50 ms or more, with its programs, who made it, whether its set was loaded
before and how many others of the set were being created. `first draws that waited`, every 30 s: how many,
those over 100 ms and the longest, for `set_loaded`, `set_not_loaded` and `quad_or_compute`. The cause above
holds while `set_loaded` has none over 100 ms; the pass works if `set_not_loaded` has none once it is done.

## Static samplers in a kept pipeline

- **The driver numbers a device's static samplers in the order their root signatures are made, and a
  pipeline's blob holds those numbers.** It takes the blob in any process. Where the samplers were
  made in another order, the code samples with whatever has that number: a comparison sampler became a
  linear one and gave the filtered depth. Card test, two processes: 256 of 256 compares right with the
  same order, 0 with one other sampler made before. The driver's own cache has the right code and is
  asked first, so the fault shows only where it is cold (an exe in a new folder, a cleared cache).
- Threads make the title's root signatures side by side, so the order changed from start to start, and
  with it which kept pipelines were wrong. This is not bound to ray tracing.
- `pipeline/samplers.rs`: every sampler known is made in one root signature right after the device, in
  a fixed order, and a pipeline's name on disk has its samplers' places in it. A blob from before has no
  such name. 17,556 of the 88,562 pipelines have a static sampler: 1,666 compute and 1,173 drawn ones
  are compiled once more at the menu, with those drawn on other PCs (`drawn.txt`): 10 min 19 s in
  c3nort33, some 450 of them being there already. The 14,717 no run has drawn with stay as they are
  (`blobs::older_serves`): drawn later, one is loaded from its old blob, and the next start, which knows
  it as drawn, compiles it.
- The samplers known: `seed/samplers.txt` (57; `write_the_samplers` with `LARP_CENSUS_DIR` writes it,
  only adding at the end), then `static-samplers.txt` beside the blobs, where one met in play is added.
  Until the next start a pipeline with a new one is neither read nor kept.
- In the log: "static samplers: made first", and `static_samplers` in the blobs' line: made first, new,
  pipelines not kept, and the order the run met them in (what would have numbered them).
- **Measured** (ray tracing off, where it was the sun's shadow): c3nort27, 582,787 of 582,828 compares in
  b48d48f8304e5bd3 gave the raw depth; c3nort30, the cascade sampler 191ecaed66eea3b1's. With the fix,
  c3nort34 (the driver's cache off, 8,619 loaded, none compiled): 140 of 621,510, and the cascade's
  sampler was met 14th where c3nort33, which kept the blobs, had met it 13th.

## Measuring

`coldbench.rs`, run by hand under the lock, on samples of a cache's list (only read):
- `cold_bench`: compile times by kind. `LARP_CENSUS_DIR` the cache's `pipelines`, `LARP_COLD_THREADS`,
  `LARP_COLD_COMPUTE|GRAPHICS|MESH|TWINS` how many of each, `LARP_COLD_CACHES=1` the driver's cache on.
- `warm_bench`: loading from blobs. `LARP_WARM_CACHE` (a copy: it replaces blobs its runtime refuses,
  which the game then refuses), `LARP_WARM_THREADS`, `LARP_WARM_EACH`.
- `another_state_in_a_later_process` (`LARP_CENSUS_DIR`; two processes, the driver's cache on): the first
  creates one state of each of 50 sets of mesh programs, the second another state of those and of 50 others.
- Built with `LARP_TEST_SDK=1` the test program runs on the Agility runtime as `larp.exe` does; it
  then needs `D3D12\` beside it.

Cold, driver's cache off, a second: vertex 257-325 on 12 threads, 372 on 16; mesh 12.8-13.1 and
16.8; compute 11.4-11.7 on 12 (a sample without the slowest).

## Programs left out

`LARP_SKIP_PIPELINES` leaves out, in a game run, every draw, dispatch and indirect execution whose
pipeline has one of the programs it names (16 hex digits each). Four forms:

- `<hash>,<hash>,...`: for the whole run; their pipelines are not made. Said once, at the title's
  first pipeline ("these programs' pipelines are not made ..., as asked"). The play launcher switches
  the title's depth of field off with it (the user, 2026-12-22): `03c01507703d7449` CS_MainBlur, one
  indirect dispatch a frame, and `456f02b52910aabc` PS_CompositeIndirectDrawBlend, one indirect draw.
- `passes:<hash>+<hash>,none`: one list a benchmark pass, for an A/B of what a pass costs.
- `cycle:<s>:<list>,<list>,...` (a list `<hash>+<hash>` or `none`; C3NORT round 79): window k of
  `<s>` seconds from the world's first frame (the windows of `LARP_NORT_FLAGS`,
  `shader_replace::world_since_ms`) skips the draws and dispatches of list k mod n; the pipelines are
  still made. Each window's start is logged (`LARP_SKIP_PIPELINES: cycle window w (s s each, list i of
  n) skips [...]; d draws and dispatches skipped in window w-1`: the switch's self-check). Picture
  faults are pinned to a program with it (`docs/topics/ray-tracing-off.md` "The fixes' switch").
  (test pipeline::skip_tests::a_cycle_skips_its_lists_by_world_window_in_turn)
- `trial:<hash>,<hash>,...` (C3LIGHT): for the whole run, but for the states of `LARP_TRIAL` that say `skipped=1`
  ([live.md](live.md) "A change beside the picture without it"); their pipelines are made. Without a trial they are left out throughout.

**Left out as asked is not dropped** (C3OPEN). A drop is a fault to look for, so the two are counted
apart (`HostPipeline::skipped_as_asked`, `list::note_skipped`):

- The frame line ends with "N more left out as asked (LARP_SKIP_PIPELINES)" (runlog's `left_out`),
  beside its drops: those without a host pipeline (`dropped`) and the indirect executions
  (`indirect`). Without the switch it is 0. In a cycle, N times a window's frames must be about the
  count its own line gives.
- Each pipeline left out is said once (INFO "a pipeline's work is left out as asked", with its
  programs), so a run's own log names what is missing from its picture.
- Every other call that does not run is a drop as before, an indirect one with its warning: no
  pipeline set, no host pipeline, the structure builder's, arguments not in a known buffer.
- A diagnostics build's list of drops by reason still has them, as "skipped shader <hash>".

(test pipeline::make::left_out_tests)
