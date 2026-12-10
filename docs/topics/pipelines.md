# The title's pipelines: the first launch, the warm start, the driver's cache

How larp makes all of the title's pipelines before its world, on a first launch and on the ones
after it (C3COLD, 2026-12-10). Code: `crates/larp-gpu/src/pipeline/` (`make.rs` the queue and its
workers, `seed.rs` what is known ahead, `created.rs` the PC's own lists, `blobs.rs` the compiled
pipelines on disk, `ready.rs` which are there, `coldbench.rs` the measuring).

## How many, and when the title creates them

From the play cache's list (89,035 creations, 15,036 sets of programs):

| When the title creates them | Pipelines |
|---|---|
| on the way to its menu | 60,629 |
| on its loading screen (its render phases) | 22,639 |
| once its renderer is reset: the sun's shadow pipelines with half the depth bias | 5,000 |
| in play | 767 |

It draws with more than it creates: a fading object takes the quad mask variant of its pipeline
(`Pending::quad_of`), which larp makes. With the variants of the eight target sets that fades draw
to (`GraphicsState::fades`) the whole is about 102,800.

Without the seed (below) a first launch learned each batch only when the title created it: the
menu's count left out all the others, and the reset's, the play's and the variants were compiled
at their first draws.

## The first launch

- **The seed** (`pipeline/seed/`, in the program): every pipeline of the list as hashes and D3D12
  state. `programs.txt`: the programs, 12 hex digits of each container's hash, by stage;
  `pipelines.txt`: state values, states, lists of states, and the sets of programs made with
  each list (format: `seed.rs` `parse`); `drawn.txt`: the keys of the 5,911 pipelines draws asked for.
- **The programs come from the player's own game**: `shaders.rpf` beside the executable (SGD5
  records, `larp-game` `sgd5.rs`) has 19,088 of the 19,092, the executable the other 4. Read and
  hashed on up to 16 threads: 273 ms (test `the_game_has_every_program`). Nothing of them is in
  the repository or the program.
- `make::listed` queues the PC's own list first, then what the seed has beyond it, each with
  what goes with it (`make::queue_others`): its fade variant, and the shadow pipeline it has after
  a renderer reset (`GraphicsState::shadow_after_reset`). The title is held at its menu until none
  is left to compile, so the count there is the whole one.
- Programs the player's game does not have (another version of the title) are passed over
  (`seed_without_a_program`); the title's own creations then bring the rest as before the seed.
- `LARP_PIPELINES_SEED=0` leaves the seed out, for a comparison.
- **Keys:** `drawn.txt` holds keys that are the same on every PC (`Pending::key_anywhere`): a host
  that does not render to a 16-bit format has a stand-in in its own key. The seed's test pins
  `GraphicsState::describe`: after a change of it write the seeds anew (below).

### Writing the seeds anew

After a new version of the title, or once play found more: play until `Cache\pipelines` has it,
then (under the build lock) `LARP_CENSUS_DIR=E:\CGBJ\Cache\pipelines cargo test --release -p larp-gpu
--lib -- --ignored write_the_seeds --nocapture`. It only reads the cache, checks that the files
read back give the list's own keys, and writes the three files.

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
- **Measured, run c3cold2** (5090, 32 threads, empty cache, an exe the driver had not seen): 102,843
  queued 1.5 s after the programs were read, all made at the menu in 38 min 13 s; the compute
  programs about 11 minutes, the first pipeline of each set (nearly all of it mesh programs) 25 and
  a half, the other 80,000 one and a half. Nothing was compiled after the hold: `made_without`
  stayed at 89,592 through the loading screen and the flight.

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
  programs, with the title held, and writes the file anew.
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
7.3 s. What makes a load slow at one start and not at another is open.

## The driver's own cache

- NVIDIA's driver keeps compiled code per program in `D3DSCache`, beside our blobs. Loading 400
  pipelines from blobs on 12 threads took per pipeline, with that cache off and warm: compute
  102-115 against 4.4-6.3 ms, vertex 29-48 against 2.0-2.5, mesh 229-238 against 6-8. An exe in a
  new folder starts without it; one rebuilt in its place kept it (c3warm3).
- `ID3D12ApplicationIdentity` (the same name for every build) was taken by the runtime and did not
  share the cache: a second program with the name compiled as cold as the first. Not used.

## Measuring

`coldbench.rs`, run by hand under the lock, on samples of a cache's list (only read):
- `cold_bench`: compile times by kind. `LARP_CENSUS_DIR` the cache's `pipelines`, `LARP_COLD_THREADS`,
  `LARP_COLD_COMPUTE|GRAPHICS|MESH|TWINS` how many of each, `LARP_COLD_CACHES=1` the driver's cache on.
- `warm_bench`: loading from blobs. `LARP_WARM_CACHE` (a copy: it replaces blobs its runtime refuses,
  which the game then refuses), `LARP_WARM_THREADS`, `LARP_WARM_EACH`.
- Built with `LARP_TEST_SDK=1` the test program runs on the Agility runtime as `larp.exe` does; it
  then needs `D3D12\` beside it.

Cold, driver's cache off, a second: vertex 257-325 on 12 threads, 372 on 16; mesh 12.8-13.1 and
16.8; compute 11.4-11.7 on 12 (a sample without the slowest).
