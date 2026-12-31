# The runtime: crates, loader, HLE and title memory

How VIctory runs the title's native x86-64 code on Windows: the crates, how imports resolve,
files, TLS and crashes. The GPU side: [core2.md](core2.md) and [core1-submit.md](core1-submit.md).
The console runtime's promises: [console-runtime.md](console-runtime.md).

## Data flow

The user's game assets go through `victory-pipeline` + `victory-game` (with `victory-formats`,
`victory-shader`) into `cache_dir`. The game executable goes through `victory-loader` (prepare,
map, bind) and runs natively; its imports land in `victory-hle` (or the host's shared APIs); its
D3D12.X calls in `victory-gpu` (host D3D12); shaders are translated at pipeline creation by
`victory-shader`, cached in `cache_dir`. (code)

## Crates

| Crate | Role |
|-------|------|
| `victory-core` | config, asset-policy guard, logging (code) |
| `victory-pe` | read-only PE32+ and import-library analysis (code) |
| `victory-loader` | prepare, map, bind and start the title image (code) |
| `victory-hle` | console API implementations, host pass-through policy (code) |
| `victory-gpu` | D3D12.X objects, command lists and GPU memory to host D3D12 (code) |
| `victory-shader` | Xbox shader containers to host shaders (code) |
| `victory-formats` | GPU texture layouts (sizes, tiling, detiling), BCPack, audio codecs (code) |
| `victory-pipeline` | converter trait, content-addressed cache (code) |
| `victory-game` | the title's formats, build identities, hooks (code) |
| `apps/victory` | command-line front end (code) |
| `xtask` | asset-policy check, git hooks, `switches` (code) |
| `tests/fixtures/hle-probe` | a stand-in "title" (our code) for loader tests (code) |

Everything except `victory-game` is platform-level and testable with any Xbox Series title. (unverified)

## Import resolution

For every `dll!function` the title imports, in order:
1. our implementation in `victory-hle::modules` (always wins); (code)
2. the host's own function, if `HostPolicy` allows that DLL; (code)
3. an export of a DLL the title ships beside its executable, mapped like the executable; (code)
4. a generated stub that names the import when called (`--unimplemented trap` breaks and aborts;
   `zero` logs once and returns 0). (code)

- `LoadLibrary*` of a console-only DLL we implement (e.g. `xgameruntime.dll`) returns a pseudo
  handle; `GetProcAddress` on it finds ours. `LoadLibrary*` of a title DLL returns its mapped
  image. By name as by import, a title gets only host DLLs `HostPolicy` passes, with our overrides. (code)
- `QueryApiImpl` hands out our runtime objects by provider and interface id
  (`victory-hle::modules::xgameruntime`); online areas answer as an offline console. Saves are
  files under `VICTORY_DATA_DIR`. (code xgameruntime)
- Title storage is a drive on the console: `victory-hle::modules::files` binds every path-taking
  import (kernel32, C/C++ runtime) and rewrites virtual-drive paths to host folders; persistent
  local storage is a folder under `VICTORY_DATA_DIR`. (code files)
- An exe's static TLS is slot 0; mapped as a DLL it gets another slot, so the loader redirects
  those loads (`victory-loader::tls`). (code tls)
- `victory run --execute` installs a crash reporter naming faults as `module+rva` and unwinding
  the faulting thread (`victory-loader::crash`). `victory census` shows the import classification
  without running. (code crash)

## Shader reads during a preset change

The title's 142479f10 workers run five shader stages through 14086f8e0. They serialize file reads under 1475e7600.
In c3hunt69 the first four changes requested 25,596 reads for 4,218 distinct keys. All 21,378 repeats matched byte for byte.
In 72 all 7,004 duplicates left over after simple reuse began before another worker finished reading the same stage.

C3HUNT shares a decoded copy for one reset, using the title's resident branch. `LARP_RESET_JOIN=0` opts out.
The exact title build and destinations of the original calls must match before the cache can arm.
It keeps an owner per pending key. A late worker waits up to 4 ms and can always use the original file path.
In c3hunt75 at 80–98 s the four groups needed 1,218, 1,403, 1,403 and 194 reads, with no timeouts. The bytes
read and saved matched each original group. First three peaks in ms across the same five-preset cycle, screen size
and rays on were 2,391/2,563/2,665 in 64, 1,241/1,420/1,343 with reuse in 71 and 829/814/841 with joining in 75.
These are live dev runs. Repeat peaks still ranged from 521 to 575 ms, and second frames from 154 to 239 ms.
The shared implementation in `psobytes.rs` adds shader record identity and starts at the size callback.

## What a frame reset costs (`larp-hle` `xmem::give_back`, C3HUNT)

- The title makes its targets anew on its Render thread (FUN_142473560). It gives its alias pool back (FUN_142473690: `VirtualFree` of
  the whole reservation), reserves another of 3 to 3.7 GB, and maps it a 64 KiB page a call, some 50,000 calls of
  `XMemMapPhysicalPages` (FUN_142473e20). Then it compares the pages of every two targets to list which share memory.
- **A pool given back leaves its pages.** Windows refuses to release a range with views in it, so `modules/memapi.rs` serves the
  title's `VirtualFree` of a reservation that takes physical pages: its views go, its range stays reserved and empty, and the next pool
  lies at new addresses, where nothing finds a copy of the last one's. Ranges kept go when a reservation finds no room. Every
  other `VirtualFree` is the host's.
- Without that each reset took 152 to 178 ms more than the one before, among resets to the same upscaler (c3hunt10, 11; how long one takes
  also goes by the upscaler and the size): all earlier pools were still mapped, and each page mapped goes over every address that
  shows it (`watch::views_mapped`, for the write guards). The lines lead back to 2.1 to 2.4 s for DLSS performance with no pool
  left behind, 2.5 s for Ray Reconstruction, 2.7 s for the title's own upscaler. With the fix, 16 resets (c3hunt15): 2.1 to 2.3 s for DLSS
  performance after a first of 3.1 s, 2.6 to 3.0 s for the title's own, `other_addresses` the same at each, 5 views left.
- In the log, once a reset: `title memory given back (C3HUNT)` with the views taken away and those left. The "long frame" WARN
  has the reset's parts: `mapping_changes`, `mapping_ms` (`given_back_ms` of it), `other_addresses` (what grew). The rest of `ms` is the
  title's own work and D3D12's.
- c3hunt15: 16 resets and no growth, 2.1 to 3.1 s each, 5 views left behind each time. 1.2 to 1.6 s of it (2.0 at the first) was `mapping_ms`:
  Windows cannot make a view longer, so every page took the view before it away and mapped it one page longer (`other_addresses` 3.2
  million for 48,441 and 58,029 pages: each page told of again some 30 times).
- **A run of the pool's pages is mapped once** (`xmem::room`, `goes_on`, `settle`): where a second page follows the first, the view is mapped at once
  as far as it may grow (64 pages, the next view, the reservation, the section); the pages after it are there when the title asks, and asking
  is a note. What must hold, and does by the way it is made: a page is mapped, with its own bytes, when the call returns (mapping a run
  when it ends could not promise that: the last run has no call after it, and the system reads a page that is not there without
  asking any handler of ours); `views` and the card's side know only the pages asked for; every other change first cuts the view to
  them; one view at most is mapped ahead. The pool's section alone: it is reserved and never committed, so a page ahead costs nothing.
- By the test `a_pool_of_the_games_size_is_placed` (48,432 pages, a dev build, three times each): 1,050 to 1,114 ms before, 64 to 71 ms now, 966 views
  both ways. `a_page_of_the_pool_is_there_...` compares 600 changes at random with a plain table. In the game (c3hunt20, 8 resets):
  `mapping_ms` 62 to 85 (c3hunt15: 1,242 to 1,601), `other_addresses` 124,000 to 149,000, a reset 0.84 to 1.34 s (2.12 to 3.06). The title's comparing alone takes 0.63 to 0.75 s.
- **On the card:** a pool given back leaves its heap for as long as one copy placed in it lives. In c3hunt20 only slots of the title's
  persistent tables held any ([card-memory.md](card-memory.md) "Views of released buffers in the persistent tables"): 36 copies kept the
  first pool's 1,317 MB for good, 27 a later one's 1,014 MB for minutes, 5,041 MB at the most. A pass writes its table anew in each frame it runs in, just
  before it binds it (0x144FD29E0, 0x140102830); one that does not run any more, as another upscaler's, never does again. Its slots' records
  name no view once the title released the objects, or still name memory that is gone, and a host slot is made again only at a
  write or a bind.
- **Those slots let go** (`staleslots.rs`). For 10 s after a give-back the tables' slots are looked at once a second. One that holds a
  resource its record has no use for reads null once three frames have begun since and every submission of then has finished
  (`slotfree::Wait`), unless the title wrote it again meanwhile; a later write makes it as any other. No draw reads such a slot itself:
  one that binds a table names staged views by its records. In the log, once a round: INFO `title memory given back (C3HUNT): <n> slots of the title's
  persistent tables let go ...`, with `slots_let_go=`, `_ended` and `_memory` (the two kinds), `_again`, `_us`. In the game
  (c3hunt22, 8 resets): 618 slots after the first, `share_old_mb` 0 from 10 s after the last one on (c3hunt20: 2,331 for good).
- **What to read:** `share_old_mb` (the "alias pool (C3VRAM)" line, every build, every 30 s) is what is left over: 0 some seconds after a reset. Above that a dev
  build says what holds it: `poolheld.rs` writes a line for each such heap with its copies by holder (`held_<holder>=`,
  `held_only_<holder>=`), a total and up to 40 single copies. It checks itself: `held_sum` = `held_copies`, `held_old_mb` = `held_account_mb`,
  and `held_unseen`, copies with more holds than were found, is 0. Ranges kept empty hold no card memory: they are addresses.

### The follow-up frame during a preset change

With room in the adapter budget the reset sends one bounded batch of old descriptor references
to a worker. The existing fence test decides eligibility. Any reference still needed by the GPU takes
the usual retirement path. The limit is 8,192 references and 4 GiB summed over distinct allocations in
one batch. A busy worker, an unknown size or a failed handoff leaves destruction on the original thread.
The dev check at shutdown compares all references sent to all references released. Within a batch
the first reference keeps its identity alive for subsequent allocation queries. In c3hunt85, with rays on,
13,455 queries covered 52,363 references. At 460 s all 52,363 had been released.

The automatic check reserves the entire batch limit, alias and streaming heap capacities and the streamer's
reserve above the greater of current and cached usage. A missing reading keeps the work inline.
`LARP_RESET_DROP=0` disables the worker. The diagnostic override `1` bypasses only the budget check.
In c3hunt88 all 22 budget checks passed. The worker released all 104,217 references by shutdown.

The dev switch `LARP_RESET_PREWARM=1` with `LARP_RESET_SPAN=1` and `LARP_SIXTY=2` predicts
committed depth allocations from consecutive resets. It creates fresh resources within a 64 MiB cap.
Only exact matches that are ready in time are consumed. The render thread never waits for a prediction.
The `C3HUNT reset warm` line reconciles requests with hits and misses, and creations with hits,
late and unused entries in counts and bytes. Mode `2` separates histories by local shadow quality when
two resets of the same quality have completed, with a 128 MiB cap. Both modes are experimental.
The dev span also accounts for secondary depth allocations and successive virtual mapping calls.

In c3hunt80, the seven frames two presents after a change took 161–221 ms. In c3hunt82 those frames
took 23–32 ms over nine changes. The worker released 45,904 references in 13 batches and had none
outstanding at shutdown (328 s). The largest measured submit begin was 22.593 ms. The original freeze
lasted 480–813 ms in these nine turns and remains open.

The dev switch `LARP_RESET_SPAN=1` with frame timing marks the adjacent render steps and actual
present boundaries on one clock. It reports the union of texture creation intervals separately from
thread totals. In c3hunt84 at 310–347 s the seven warm gaps had a median of 528 ms. Median overlap
with texture creation was 207 ms. The render thread made 109 textures in the reset step and 322 in
the next. The latter spent a median of 99 ms in committed resource creation. Other threads created
textures at the same time. Neither their sum nor the union estimates the possible speedup.

### Render target aliases

The title fills one list of 64-bit physical page numbers per resource. From title+0x2474220 to
title+0x24742b5 it searches for an equal pair between this list and each later one. `aliaspages.rs`
indexes the left list once per row. A contiguous interval needs no allocation. Gaps use at most
8 KiB of bits for short spans or a sorted list for wider spans. Page zero is a valid key.
The same build hash and instruction bytes must match. The title still resolves earlier resources,
allocates the output and publishes it. Later slots are appended in order, even for repeated handles.

`LARP_ALIAS_PAGES=off` retains the title loop. The default is `fast`. In a dev build, `check` repeats
the nested search on the same lists and compares every ordered suffix, falling back to the reference
on disagreement. In c3hunt66 at 90–133 s the seven checks matched on all 4,638 rows (1,538,824 pairs).
The index took 12.0–13.9 ms per reset. Reference time includes the replay and its comparison.

At the house table at noon, rays on and screen size, the second cycle in c3hunt64 at 116–140 s spent
721–903 ms after the final map. In c3hunt67 at 114–139 s it spent 69–76 ms. The median of five peak
present intervals fell from 1,364 to 552 ms. Before the first map the first three switches still spent
1,123–1,290 ms in waits. The timed render-token interval excludes part of the present gap.

### Depth arrays held after a frame reset

The shared heap count cannot account for committed texture objects. In c3hunt52, 17 live snapshots covered the same
two cycles of five presets as c3hunt49. None missed a holder. At frame 4200, before the first change, no depth
resource was held only by slots whose views had ended. At frame 4467, after the second change, 18 were, together
40.5 MiB. At 5902 the count was 72 (162 MiB), and at 8578 it was 162 (364.5 MiB). All 72 from the first cycle
remained. This is nine sets of nine R16 depth arrays with nine colour twins each. The 486 slots were below the
persistent tables. Raising the time spent looking at those tables would miss them.

`descriptor/depthslots.rs` remembers the slots of direct device writes for depth arrays with colour twins.
When the title releases the object the old slot waits through the same submission boundary as a returned slot.
Only a matching record, generation and host view below the first persistent table can be cleared. A copied record
is never added by the copy. A rewrite, returned slot or concurrent write prevents a clear. The title still owns
the slot. Each report checks `depth_slots_ended` against `depth_slots_cleared` plus `depth_slots_skipped`.

The repeat, c3hunt54, used the same output, camera, time and switches. Across ten reports 28,280 writes ended,
486 cleared and 27,794 were skipped. The first reset cleared none, each later one cleared 54. All 17 samples
balanced and none showed a texture held only by an empty slot. The final texture total was 1,780.25 MiB versus
2,157.50 MiB in c3hunt52. Attribute 364.5 MiB to the measured orphan sets. The rest of the difference is unassigned.
The first change still left ten initial 2864×1200 format 42 objects (140 MiB total) held only by memory slots.
Their creation frames were 470 and 471. After each cycle the count was ten old and ten current. These are separate
from empty slots, and the cleanup leaves them alone.

### Views of replaced light textures

The ten old R32_UINT textures in c3hunt54 had 43 memory slots between them. The title reads this format
through R9G9B9E5 views at the same address. A placed record can stay the same when the texture changes.
The persistent table sweep now checks for an existing compatible replacement at the address. It waits for
the submissions open at the first check, then compares the replacement identity, host description, held
resource, 32-byte record and view key again. A busy maker or missing target prevents retirement. Clearing
the host mirror preserves the title record so a later use makes a view of the current texture.

In c3hunt58 all 17 samples balanced. At frames 4126, 5800, 7678 and 8532 the ten active textures held
140 MiB and the old set held zero. Texture charges were 1,624, 1,609, 1,609.125 and 1,609.25 MiB.
Across sizes, format 42 objects held only by memory slots fell from 28 (183.625 MiB) at the end of 54
to four (12.375 MiB). A matching replacement for those four is unproven. Across ten switches the sweep
cleared 1,221 slots (119 ended, zero old pool, 554 + 548 displaced), skipping 23,376 changed candidates.
These are cumulative remakes, not a simultaneous count. The first release took 28.51 ms vs 19.59 in 54.
Depth clearing again accounted for 486 of 28,280, with the remaining 27,794 skipped.
The ten long frames took 1,181–2,618 ms each, with mapping accounting for 60–84 ms. At 121 s the two
exposure products read 10.9423 and 10.9470 against 11.2. The check failed once. Its cause is still open.
