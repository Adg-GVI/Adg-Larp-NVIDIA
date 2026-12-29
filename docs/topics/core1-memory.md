# Core 1: title memory, copies, guards and landing

Core 1 is the default core (`VICTORY_CORE` unset or `1`). While core 2 is underway, core 1
regressions are lowest priority; core 1 stays the oracle for core 2. This file: how core 1
keeps the card's copies of title memory current and lands GPU output back. Submission and
threads: [core1-submit.md](core1-submit.md). Descriptors: [descriptors.md](descriptors.md).

## Guards and write watch (`crates/victory-gpu/src/watch.rs`)

- A host copy learns of title writes two ways: the write watch (`GetWriteWatch`, asked per
  submission) and guards (blocks of 64 KiB, `BLOCK = PAGE`, made read-only after a copy took
  them; the title's first write faults, the vectored handler `on_write` opens the block and
  notes it in the journal). The one outcome ruled out is a **lost write**: a copy counts a block
  current (`Guards::clean`, or its `PUBLISHED` bit) while title memory differs and the journal
  holds no later write. (code watch.rs)
- Per-block state is lock-free bit sets (`Bits`): `PUBLISHED` (read-only, unwritten, every earlier
  write journaled; `writes`/`nothing_new` answer with no lock), `PROTECTED` (read-only by our hand
  or about to be), `BESIDE` (title bytes put in beside the guard, `titlewrite.rs` `put_beside`),
  plus `clean`, `absent`/`held` (copied as zeros), `foreign`, `aliased` (other views of the page),
  `opened` (rest times), `viewed`. `kernel_writing` and `Remapping` mark ranges left alone
  (`left_alone`). (code watch.rs)
- **Guard stripes (`VICTORY_GUARD_STRIPES`, S1, on by default since 2026-11-29):** the global
  `GUARDS` mutex is gone. `WIDE` (`RwLock<()>`) is taken shared by faults and refresh chunks and
  exclusively by the rare wide changes (unmapping, remapping, `kernel_writing`, frees and
  allocations, `look_at_holes`); 4,096 stripe mutexes by block number cover one chunk (≤ 64
  blocks) and its `VirtualProtect`. Mode `0` takes `WIDE` exclusively everywhere (the old
  protocol, same steps); the two modes exclude each other, so the switch can flip in-run (A/B).
  "Decide, then act" pairs the old lock made atomic are Dekker pairs (SeqCst intent, fence, look
  at the other side's mark). Lock order and handler rules: the design (archive), invariants I1-I6. (run stripes1)
- Measured: before, 34.8 ms a frame waiting for `GUARDS` and 10.8 ms in `VirtualProtect` (perfab1);
  stripes1: guard-lock waits 154-198 -> 13-41 ms a frame over all threads, submitting thread ~80
  -> ~63 ms. Tests: the 43 `watch::` tests pass in both modes. (run stripes1)
- Open risks (unverified): the kernel may serialise `VirtualProtect` anyway (address-space lock;
  under Proton Wine's memory lock); wide changes under `WIDE` exclusive may be hundreds a frame
  while streaming; a partial `VirtualProtect` failure would leave blocks read-only with
  `PROTECTED` cleared (an access violation, not a lost write; today's exposure too); chunk and
  stripe sizes are guesses; the `MANY_VIEWS` crossing gap and stale `VIEWED` after a free predate
  the stripes and are not fixed. "Happens before" for plain memory rests on x86-TSO.
- `VICTORY_HOT_PAGES` (blocks written every frame left open) is a loss (guarded benchmark): off. (run perfab2)

## Landing: shader output back into title memory

- Declared writes are pending: `HostList::defer_gpu_write` -> `Shadow::writing` adds the range to
  `Shadow::pending`; with the relay `Flights` counts the flights that declared it; a copy in PC
  memory snapshots (`before`) the parts no other declared range holds. (code shadow.rs)
- While pending: `Shadow::update` refreshes only the gaps around it; `stale_under_flights` ->
  `Shadow::merge_under_writes` puts the title's changed bytes into the copy and its reference. (code shadow.rs)
- The relay lands flights in line order (`Host::relay_land`): card-memory copies by the card's
  compare of 64 KiB pieces (`relay_card_back`, `Shadow::land_card` -> `land::piece` on the
  landing pool); PC-memory copies by `find_all` against the snapshot (`Shadow::land_back`);
  `copy_back_done` per flight; then read-backs, bottom-of-pipe writes (`Late::Write`) and fence
  signals (`Late::Signal`). Title memory is complete before the title is told anything. (code shadow.rs)
- In write-watched memory a landing writes through the title's address; `VICTORY_LAND_ECHO` (on)
  compares those pages so the next refresh sends nothing that is the landing's alone.
  `VICTORY_LAND_TAKEN` covers landings beside the guards (physical-page views),
  `VICTORY_LAND_BESIDE` writes through a second view of ours. (code)
- Cost (landc1/landc2): "a landing's job" ~75 ms a frame over all threads; the relay's card part
  ~15 ms; copy engine 20-26 ms. Landed a frame: garlic committed ~15 MB, garlic placeholder ~18,
  low32 ~3, onion ~0.2. Of ~57 sampled garlic-committed landings a frame the title touched none
  before the block was landed again or released. (run landc2)

### Lazy landing (`VICTORY_LAND_LAZY`): designed, not built

Holding shader output on the card and landing on demand fits our own readers (a hold is a pending
range whose flight is not given back; ~10 reader sites would land first), but not the title's:
private garlic memory has one mapping, so a trap (`PAGE_GUARD`/`PAGE_NOACCESS`) must be opened
before the landed bytes go in, and a second title thread that saw the fence can read old bytes in
that window (`WriteProcessMemory` has the same window; a second view means sections, which
cannot be write-watched). Landing at the title's first observation (fence values, bottom-of-pipe
writes) is exact but lands on the title's thread at every poll. Options left: accept the window
(predicted −10 to −15 ms thread time, frame −1 to −2, unverified), a census of card/PC split first,
or land more flights together (exact; needs an A/B). Decision pending; core 2 superseded it. (unverified)

## Refresh costs by kind of title memory (runs wl2, prof1; per frame)

| Kind | Refreshed | Refresh time (threads) | of it asking | Sent up | Landed |
|---|---|---|---|---|---|
| gpu window (physical pages) | 21.9 MB | 26.0 ms | 15.1 + 6.1 other views | 0 (one-sided windows) | 0 (run wl2) |
| garlic placeholder (physical pages) | 18.7 MB | 8.6 ms | 0.1 | 18.1 MB | 31.8 MB (run wl2) |
| low32 (the 174 MB heap) | 15.0 MB | 8.8 ms | 3.5 | 14.2 MB | 3.9 MB (run wl2) |
| garlic committed (private) | 20.1 MB | 9.7 ms | 0.6 | 3.0 MB | 22.6 MB (run wl2) |

The chain of a copy with a card side: title -> CPU side (`safecopy`) -> upload memory
(`send::take`) -> card (`CopyBufferRegion`); a one-sided copy (every window): title -> CPU side,
read by shaders over the bus. Kinds per frame come from the diagnostics line "title memory costs
by kind per frame" (`crate::kinds`). (code)

Rates (tldef): the gpu window ~1.2 ms per MB refreshed, 2-3x the other kinds. Of its ~26-29 ms a
frame (~215 calls): copying ~12, asking ~15-17 (`VirtualProtect` 5.3, journal waits 4.9, `WIDE`
1.4, stripes 1.1, walking 4.6), looks at other views 6.2 (~330). `VirtualProtect` takes ~15.7 µs
a call in the game against ~0.9 µs offline: the process's other threads make it slow.
`VICTORY_WINDOW_REFRESH` (abWin +0.96 ± 0.67: no runs to batch) and `VICTORY_ASK_LEAN` (abLean
+0.42 ± 0.52) are off. The lever would be fewer guard faults on physical-page views (~500 a frame). (run tldef)

- **Compare instead of guard (`VICTORY_PHYS_COMPARE`, patch `physcmp.patch`, not
  committed): no-go.** physcen1: ranges submissions read in physical-page memory are ~3.9 GB
  distinct per submission (gpu window 1,701 MB counted once a frame), 85-195 ms of compares against
  the guards' ~40-50 ms. The guards make a refresh cheap. (run physcen1)
- **Over-copy census** (landc1/landc2, `VICTORY_CENSUS=1;VICTORY_CENSUS_LANDED_TRAP=8`): dirty pages
  a frame 462 MB distinct (414 MB gpu window, mostly never read: never clean); outside every
  refresh range but read by some submission in the last 8 frames only ~14 MB. Landed garlic
  committed blocks: the title read 0, wrote 0; our next landing (41.9) or refresh (12.4) touched
  them first. (run landc2)

## Copy compare (`VICTORY_COPY_COMPARE`, level 1 on)

- Refreshes copied ~96 MB a frame (s0diag1): 35-47 MB guard blocks taken whole at 64 KiB, ≤ 29.6 MB
  write-watched 4 KiB pages, ~20-30 MB pages never taken before or copied once per copy holding
  them; ~510 guard blocks are written in 3+ frames in a row. (run s0diag1)
- Every copy's CPU side is a `Host::shared_buffer` (custom heap, write-back, L0), so a compare may
  read it; `cpu_side_readable()` (one `VirtualQuery`, `Shadow::readable`) refuses write-combined,
  BAR-mapped (`VICTORY_WINDOWS_BAR_MB`) and in-place copies. (code shadow.rs)
- Levels: `count` (diagnostics; counts only), `1` (`shadow.rs` `take_compared`: whole 64 KiB pages
  compared 4 KiB at a time, only differing pages copied; card side and dirty list exactly as a
  copy; on by default since 2026-11-29), `2` (also sends only differing pages; off and unsafe:
  `VICTORY_SEND_CHANGED` broke the picture the same way (run tile1-0), and an undeclared card
  writer exists; `VICTORY_COPY_COMPARE_KEEP` ranges cannot name it since its address moves). (code shadow.rs)
- `VICTORY_UPCOPY_CHECK=1` (diagnostics): checks sends and copies at rest for card words an older
  value would overwrite (line "up-copy check"; topics/console-runtime.md "The undeclared card
  writer"). (code)
- Line: `... MB of whole pages compared, r of them alike` (`copystat.rs`). Tests
  `shadow::compare_tests`, `parts_tests`, `copystat::source_tests`. Guarding in 16 KiB pieces was
  rejected (more faults and `VirtualProtect`, the expensive part). (code copystat.rs)

## Pulls: the copy engine reads title pages (`VICTORY_PULL`, off)

- `VICTORY_PULL=1` (read at start; `xmem` `allocate_physical` makes page sections `SEC_COMMIT`)
  opens the title's physical-page sections as D3D12 heaps (`OpenExistingHeapFromFileMapping`)
  and refreshes queue GPU copies from them instead of CPU copies; `VICTORY_PULL_USE` (on; an AB
  switch) picks pull or copy. Shaders still read the copies. (code pull.rs)
- Safe because the console reads memory when the card runs; pages our preparing writes
  (`Step::Copy`, `Step::Run`, descriptor writes) or shaders are declared to write are `NOPULL`
  (sticky); a page must be a candidate `VICTORY_PULL_PROBATION` (8) frames first. A pull wins
  over a send of the same take; stale CPU-side pages (`pull_stale`) are copied plainly. (code pull.rs)
- Code: `crates/victory-gpu/src/pull.rs`, `shadow.rs` (`PullState`, `take_pulls`, `cut_out`,
  `pull_declared`), `host.rs` `card_take`/`card_record`, `inplace.rs` `physical_runs`. Tests
  `pull::tests`, `shadow::card_tests`, `inplace::tests::warp_the_card_copies_title_pages_out_of_their_sections_heap`.
- Measured (pullab1, pullhot1): 340 sections opened, picture right; only gpu-window windows are
  pullable (~17 MB a frame); private memory has no section, the 174 MB heap and garlic
  placeholder copies are declared shader-written. Frame −0.38 ± 1.01 and +0.80 ± 0.43 ms: the
  removed copying was off the critical chain. With `VICTORY_HOT_PAGES` (`pull::hot_ok`,
  `VICTORY_PULL_HOT`) no hot block qualified. Off by default; the code is the base for card landing. (run pullhot1)
- What the frame waits for in title memory is finding the writes (asking, guard faults on the
  title's threads) and landing. Diagnostics line `pulls per frame`. (unverified)

## Landing on the card (`VICTORY_LAND_CARD`, off)

- For card-memory copies over committed physical-page sections (needs `VICTORY_PULL=1` and the
  relay), a merge pass `M` on the card after each flight's compare puts what its shaders wrote
  into title memory (through the section heap) and into the CPU side; the relay only reads the
  `landed` bits and notes pages (`crate::watch::landed_beside`). `VICTORY_LAND_CARD_USE` (on; AB
  switch) picks card or CPU mode, changed only with nothing in the air (`Host::settle`). (code landcard.rs)
- The rule that makes it exact: every write into such a copy's CPU side inside ranges declared by
  flights in the air happens on the card's queue in order. `merge_under_writes` only names pages;
  an under pass `U_p` before submission p's lists takes title bytes where they differ from the CPU
  side. Then at `M_N` the CPU side equals the card side as N began, so differences are exactly
  N's writes. (Naively, the merge undoes title bytes put in on the CPU: test
  `a_title_byte_put_in_on_the_cpu_is_undone_by_the_merge_on_the_card`.) (test a_title_byte_put_in_on_the_cpu_is_undone_by_the_merge_on_the_card)
- Which copies: `Shadow::card_lands`, decided once at the first declaration in card mode (needed by
  the two-stage submission, `VICTORY_SUBMIT_STAGES`); declared ranges widened to dwords; pieces
  shared by two spans compared without storing the hash except the last. Code
  `crate::landcard::MERGE`, tests `landcard::tests`. (code landcard.rs)
- Fixed trap (2026-12-01): HLSL `&&` does not short-circuit; the merge read the compare's results
  at offset 0xFFFFFFFC through a root UAV and hung the card where nothing was mapped (device hung,
  nvlddmkm 153). Now behind `[branch] if (flags_at != ~0)`; test
  `the_merge_reads_the_compares_results_only_when_told_where`. (test the_merge_reads_the_compares_results_only_when_told_where)
- Run landab2 (4 pairs): relay landing −3.2 ms, ~16 ms CPU gone, frame −0.78 ± 0.34 ms, picture
  right; the card holds our work ~10 ms longer (merges read the CPU side over the bus, 64 dwords
  a thread in sequence). Off until wider loads are tried and the passes timed (unverified).
  Private memory (garlic committed) has no section and stays on the CPU. Line `landing on the
  card per frame`. (run landab2)

## The 20-minute decline (Track A)

Fresh RT frames ~111-125 ms (run a0); after ~20 min of play 164 ms (user's screenshot,
2026-12-01). Bytes moved a frame do not grow; bookkeeping per object kept does. (run a0)

Suspects (read from code; unmeasured unless noted):
1. Copies reached by address are numbered (`Memory::number`, up to 4,095) and never removed;
   the number's `Arc` keeps the idle sweep (`strong_count == 1`) from freeing them;
   `Memory::bring_up` refreshes every numbered copy for every list with a by-address dispatch. (unverified)
2. RT arenas kept for the run, up to 3 GiB (48 × 64 MiB, each private + shared CPU side + card
   side); `look_again` asks write watch per page under the global `MEMORY` mutex. (unverified)
3. Texture eviction churn at the VRAM line (fixed by A3a). (unverified)
4. TEXTURES on the panel is bytes hashed (8-frame hash turns), not uploaded (eased by A2). (unverified)
5. Copies forced into PC memory near the budget (title-buffer copies one-sided past 80 %,
   arenas past 97 %): likely the 12.5 GB SHARED. (unverified)
6. Never pruned: `PLACED_TEXTURES`; RT `BOUND` TLAS buffers and `State::extras` (A3b fixes RT). (unverified)
7. Nothing manages residency (no `Evict`, no `SetResidencyPriority`). (unverified)

Built (switches; see [victory-readme.md](../archive/victory-readme.md) "Switches"):
- `VICTORY_GROWTH_LOG` (on; `0` off; `crates/victory-gpu/src/growth.rs`): every 30 s a line of
  `name=value` fields to `growth-<start>.log` in `VICTORY_DATA_DIR` (launcher: `Data`)
  and at info as `growth: ...`. Fields: `frame_ms`, `submit_ms`, `list_ms`, `title_ms`,
  `card_idle_pct`, `vram_mb`/`budget_mb`, `shared_mb`, `private_mb`, copies, textures
  (`tex_gone`/`tex_again`, `tex_read_mb_f`, `blind_mb_f`), by-address (`ba_copies`,
  `ba_dead`, `ba_arenas`, `ba_pages`, `bringups_f`), RT (`rt_tops`, `rt_extras`, `rt_pruned`),
  views. What rises with `submit_ms` over a long play is the cause. (code growth.rs)
- `VICTORY_VRAM_PLAN` (on; `host.rs` `vram_plan_keep`): textures the title fills kept 10 min
  under 90 % of budget; from 90 % only copies idle 1 min go (down to 88 %); from 95 % idle 15 s
  (down to 90 %); from 97 % idle 1.5 s. `0`: the old band (from 88 % all idle 5 s, to 85 %). (code host.rs)
- `VICTORY_RT_PRUNE` (on; `rt.rs` `forget_top`): a top level unwalked 600 frames drops its
  extra TLAS sets and `BOUND` TLASes too. (code rt.rs)
- `VICTORY_TEXTURE_HASH_BACKOFF` (32; `0` = every 8th frame; `texture.rs` `hash_every`): four
  unchanged turns halve a texture's hash turns, down to 1 in 32 frames; a write restarts at 8. (code texture.rs)

Not built (why): see [history/core1.md](../history/core1.md), 2026-12-01 Track A.

## Residency budget and texture re-uploads (2026-11-28)

- "The card has no room" (`resource::room`) gates at 90 % of the DXGI local budget plus up to
  3,072 MB of targets and 1,024 MB of card buffers not made yet, minus pooled free bytes. The
  5090's budget: 31,418 MB at startup, ~29,900-30,050 under load, never 32,768. After held levels
  the gate does not close (check19: 16,489 of 31,418 MB). Textures due wait on the per-frame
  staging budget (384 MB, tripled while ≥ 1,024 are due), not on a full card; the frame line's
  "waiting" is the upload queue. (run check19)
- "Textures changed after upload with nothing to tell" (diagnostics stamps on 4 KiB pages:
  `texback::land`, `LANDED`, `title_memory_written`, `descriptor::host::remapped`, guard faults,
  write-watch journal; `texture::sample_spans`). Boat probe texchg5: 32 real re-uploads, 50 MB,
  12 KB and 0.007 ms a frame. 48 MB were 13 textures whose pages are committed and writable, last
  stamped by `remapped` before the upload, and refused by `GetWriteWatch` page by page: the watch
  does not cover views, an open guard does not fault again. The re-upload is how the copy
  catches them; not worth avoiding. (run texchg5)
