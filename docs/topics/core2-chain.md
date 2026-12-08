# Core 2: the chain (where `C` goes, the part after the present, the finisher)

How a frame's lists get from the title's calls to the card, and what lies on the chain `C` between a present's token
being put and set. Frame model: [core2.md](core2.md) "Frame model" (`F = (C + R) / 2` while `C > R`). The passes
themselves: [core2-sync.md](core2-sync.md); the line, submit thread and finisher: [core2-recording.md](core2-recording.md) "Threads", "Submission".

## Where `C` goes (run core2ch2, main 65af2d6, read set applied, RT on, walks emulated)

- `C` 67.4 ms (median; mean 70.9) = waiting for its pass 0.0 (6.8) + the pass 7.3 (9.3) + sends 2.9 (4.6) + the card
  44.8 (47.3) + the finisher 2.6 (2.9); "chains whose parts do not add up to C" 0. `R` 34.8, frame 49.8 median, 18.1
  fps. Card busy 42.3 a frame, waiting for work 11.8. (run core2ch2, 149 s frame split line; `runlog.py summary`)
- **The title gives its work at the frame's end**: of the title lists' card time, 20.56 ms a frame came less than 5 ms
  before their present, 3.52 at 5-10 ms, 1.19 at 10-20, 2.08 earlier (card split, 145 s). So passes before the present
  cannot send much (early sends: `sent_early` 0.62 ms off against 0.66 on). (run core2ch2)

## After the present: what is on the chain that is not the card (core2ch2)

Median ~12.8 ms (waiting + pass + sends + finisher), mean ~17.

- **Waiting (median 0, mean 6.8)**: core2ch3: 1.1 ms a chain taken along, 5.45 waiting for a pass to begin (below).
- **The pass**: a present's pass 14.33 ms to sync (window 145-149 s; 14.3-23.5 over the run): write watch 1.88 (844 MB
  asked in 30 chunks), guards 2.10 (875 faults a frame), diffs 4.65 on 6 threads over 7,203 pages (5,722 hot, 710
  guards', 591 write watch, 181 kept; 4,867 put nothing), exact ranges 1.06 (15.6 MB), textures 3.91 (head list 2.79
  for 169 textures). Late work after the sends 1.27. ("core 2 time per frame", 149 s)
- **A pass before the present does not shorten the present's**: with mid passes 14.3-17.5 ms against 15.5-23.5 without,
  over about the same pages; most of a pass recurs at every pass (inferred: hot pages, the same chunks). (run core2ch2)
- **Sends 2.9 (mean 4.6)**: the submit thread's calls a pass 3.30 ms (`ExecuteCommandLists` 1.31 in 25.1, read-backs
  retiled 0.25, the picture 0.86, ...), before the token was issued. The finisher 2.6 (mean 2.9): read-back textures
  landed 2.90 ms a frame on 4 threads, lands 0.58, fences 0.20. (run core2ch2)

## Measured in every build (C2CH)

- **The chain's five parts** ("core 2 the title's frame split"): waiting for its pass, the pass, the sends, the card's
  run until the finisher's look that sets the token began, and the finisher's work before the set. Self-check: "chains
  whose parts do not add up to C" must be 0. runlog `card_med`, `fin_med`, `fin_mean`, `chain_not_adding`. (code
  core2/threads/frame.rs)
- **The wait by kind** (same line, ms a chain; the two add up to the wait's mean): "put while the pass that took it
  ran (taken along)" and "waiting for a pass to begin"; "kinds not adding up to the wait" must be 0. runlog
  `wait_along`, `wait_behind`, `wait_kinds_bad`. (test the_frame_is_split_into_the_render_thread_s_part_and_its_wait)
- **Frame places** (the card split line, `core2/gputime.rs` `place`): each title list's card time by how long before
  its frame's present it was given (`put_ge30` ... `put_lt5`, `put_unknown`, `put_waiting`, `sent_early`);
  `put_check=ok|FAILED`. (test core2::gputime::tests::title_lists_are_placed_in_their_frames)
- The present's pass alone: runlog `present_pass_ms` ("passes begun by the present ... ms to sync").

## Change times (C2CH, `core2/changes.rs`; `VICTORY_CORE2_CHANGE_TIMES=1`, off)

- After each pass begun by the present, 24 of its hot guard pages and 24 of the pages it put
  something into are hashed (read through the kernel: a page unmapped meanwhile is counted
  "unreadable", never faulted on) and polled about every millisecond until the next present. The
  timing line's "change times" bins each by how long before that present it changed (`<2`, `2-5`,
  `5-10`, `10-20`, `>=20` ms), not changed, or unreadable; "kinds whose bins do not add up" must
  be 0. runlog `ct_hot_*`, `ct_put_*`, `ct_bad`. A page changed in the last 2-5 ms cannot be put
  by a pass before the present; one changed ≥ 10 ms before could. (A write right after the pass,
  before the sample's first read, is missed.) (test core2::changes::tests)

## Sends (C2CH, `core2/fifo.rs` `do_calls`; `VICTORY_CORE2_TOKEN_FIRST`, on)

- The title's frame token right behind a present goes on the queue after the read-backs are retiled and before the
  picture's copy is handed to the present thread. The title's next lists still follow the copy (the submit thread
  waits for it before them); the title's CPU never reads the picture. Counted: "issued before its picture's copy" a
  frame (runlog `token_first`). (test core2::tests::sync_thread::the_signal_behind_a_present_goes_with_its_pass)

## Early sends (C2CH, `core2/fifo.rs` `mid_due`; `VICTORY_CORE2_EARLY`, off: keep it off)

- `1`: a mid-frame pass at the latest start that ends before the next present, or at once when the card runs out of
  work with ≥ 4 submissions lined; at most 3 a frame; `turns` (`early=`). core2ch2: no gain (the title's work comes in
  its last 5 ms). (test early_sends_go_when_the_card_runs_out_of_work_or_at_the_latest_start)

## The finisher's lands (C2CH, `core2/queue.rs` `in_parts`; `VICTORY_CORE2_LAND_THREADS`, 4)

- The present's read-back textures land on up to `VICTORY_CORE2_LAND_THREADS` threads (at most 8; the finisher one of
  them; under 1 MiB or `1`: the finisher alone), all before the fences are set (test
  `read_backs_land_the_same_bytes_before_the_fence`). Test `read_backs_landed_on_threads_put_the_same_bytes`: 46 x 256
  KiB in 5.93, 3.65 and 2.13 ms on 1, 2 and 4 threads. In core2ch2 the finisher's part went 4.7 → 2.6 ms.

## When the pages a present's pass diffs change (run core2ch3, change times)

- Hot pages sampled 2,328: not changed until the next present 1,690 (73 %), changed ≥ 20 ms before it 517, 10-20 102,
  5-10 3.5, 2-5 1.5, < 2 0. Pages the present's pass put 2,131: not changed 1,674, ≥ 20 ms 244.5, 10-20 139, 5-10
  35.5, 2-5 8, < 2 0 (`ct_bad` 0). So nearly everything a present's pass puts was written 10 ms or more before the
  present, and most hot pages are diffed for nothing. Present pass 18.98 ms (median of windows). (run core2ch3, timing
  lines)
- Measured too in core2ch3: `token_first` 1.0 a frame with `sends_med` 2.85 (2.9 before: the token first gave nothing
  measurable); `fin_med` 2.65 with 8 land threads (2.6 with 4: keep 4).

## Passes before the present and the tail (C2CH, `fifo::pre_due`, `sync` `Guarded::tail`; `VICTORY_CORE2_PRE_PASS`, off)

- `VICTORY_CORE2_PRE_PASS=<ms>` (or `turns`: 12 ms by turns of 15 s, `pre=`/`pre_judged=` on the split lines;
  `runlog.py summary` "passes before the present by turn"): once a frame, that long before the next present as the
  median of the last 8 frames says, the sync thread begins a pass with or without submissions in the line
  (`BEGUN_PRE`). It syncs and sends what the line holds.
- **The tail**: that pass guards the hot pages (not pages open for kernel writes, nor aliases) once it has found them,
  then diffs them (a write before the protection is in its diff, one after faults). The pass after it diffs only the
  tail pages that faulted; the others are skipped. Their opening (writable again: hot, diffed at every pass) is late
  work after that pass's sends, or at the next pass's start. A page guarded again for quiet meanwhile stays guarded.
  Self-check: "tails whose pages do not add up" (each tail page faulted, skipped or no longer hot; the pages taken out
  of the pass's hot list are the skipped and the faulted still hot) must be 0. runlog `pre_passes`, `pre_ms`,
  `pre_pages`, `tail_guarded`, `tail_faulted`, `tail_skipped`, `tail_gone`, `tail_opened`, `tail_bad`. (test
  core2::sync::tests::a_tail_pass_guards_the_hot_pages_and_the_next_diffs_only_those_written;
  core2::tests::sync_thread::a_pass_before_the_present_syncs_with_the_line_empty)
- What the present's pass still does after it: the write watch's ask (its walk is per chunk asked, not per page
  written), the faulted guards, the pages kept written, the exact ranges told since, the textures over what it put.
  (code reading)

## Hot pages (C2CH; `VICTORY_CORE2_HOT_QUIET`, 8)

- A guarded page faulted at two passes in a row goes hot (writable, diffed at every pass); after
  `VICTORY_CORE2_HOT_QUIET` passes whose diff of it put nothing it is guarded again. Counted a frame: made, guarded
  again for quiet, made hot again within 16 passes of that (the rule's misses). runlog `hot_made`, `hot_ended`,
  `hot_again`.

## The wait for a pass to begin, by what the sync thread did (C2CH)

- The frame split line: the wait of tokens not taken along, ms a chain, by what the sync thread did when the token was
  put: nothing (waiting for the line), the present's pass, a pass begun by a CPU wait or look, a mid-frame pass, a
  pass before the present, another pass, the late work after a pass's sends, handing a pass to the submit thread;
  "doings not adding up to the wait" must be 0. runlog `wait_behind_*`, `wait_doing_bad`. (code fifo.rs `SYNC_DOING`)

## The pass's fixed cost (C2CH, `core2/cuts.rs`; `VICTORY_CORE2_HOT_EARLY`, `_TEX_PARTIAL` off; `_TEX_LISTS` on since core2move1)

- **Verdict (run core2ch5, in-run A/B off/on, 4 turns each): the cuts move their own counters, not the frame.** Frame
  60.2/60.6 ms, chain 88.85/89; diffs 3.85/3.65 ms, textures 4.75/3.8, head recording 3.52/1.66. The pass was not on
  the frame's path standing; the card was. Driving it is (core2move1): the head lists are on since then ("Moving").
  `TEX_PARTIAL` fails its own check (units differing since the start 27,239 in 69 read): not to be turned on. (run
  core2ch5, the coordinator's reading)

- Run core2rec7 (main 8e9c574, windows 134-149 s): the sync thread 17.8 ms a frame = watch 2.0 + guards 1.7 + diffs
  4.6 over ~7,600 pages + textures 6.7.
  - Textures 5.6-7.9 ms = views remade 0.24-0.48 + refits 0.54-1.06 + marking 0.36-0.50 + the head
    4.47-5.85 for 215-286 textures, ~20 µs a texture. Every marked texture was detiled whole, all
    levels, for a 4 KiB page. (measured; the per-texture cost being CPU recording is inferred)
  - Diffs ~7,600 pages = 647 write watch + 626 kept + 978 guards' + 5,367 hot; 4,298 put nothing.
    The hot pages were handed to the workers only after the write watch and the guards. (measured)
- **Hot pages from the start** (`VICTORY_CORE2_HOT_EARLY`, `Syncer::early_hot`): hot pages handed to the workers
  before the write watch and the guards; not those quiet for `hot_quiet` passes, open for kernel writes, aliases,
  covered spans, nor while a tail is held. No cut (round 6 bench).
- **Levels by what changed** (`VICTORY_CORE2_TEX_PARTIAL`): `Detiled` keeps the changed ranges since its last head
  (`changed`, from `mark_from` before the dirty flag; whole after `shader_wrote`, `mark_all`, registration, or past 32
  ranges). The head skips each job whose `Job::span` (the tiled bytes the program's own `tiled_at` may read: slabs,
  block rows and columns, the block's inside up to its highest equation bit, pipe XOR, +16) meets no range; a texture
  with every job skipped is not recorded. A dirty texture with no range is detiled whole.
- **Head lists on the workers** (`VICTORY_CORE2_TEX_LISTS`): a head at a point with one scratch group is recorded into
  N lists (shares of about equal jobs, each self-contained with its own barriers) on `core2::workers`, sent in one
  `ExecuteCommandLists`. With fewer shares than lists the shares are padded with empty lists (main 418c260; core2ch5's
  sync thread panicked without it), so "lists a point" overstates the parallelism.
- **The check** (`VICTORY_CORE2_TEX_CHECK=1|N`): every Nth head at a point detiles whole, copies out the skippable
  subresources' host rows beside the scratch's and compares them on the card (`detile::Compare`); units differing
  since the start must be 0, in on and off turns alike.
- Turns: one clock for the three (15 s, the first off, 2 s settle); `cut=` / `cut_judged=` on the frame split and the
  timing line; `runlog.py summary` "the pass's fixed cost by turn".
- The timing line's part "the pass's fixed cost (C2CH)": hot pages a pass, diffed, put, "not diffed nor covered" (must
  be 0), handed at the start; diff threads' busy and copy ms, the workers' tail after the guards; textures taken = no
  longer dirty + detiled + no arena page + no level met (self-check), marked by source (self-check), subresources all
  / recorded / skippable / skipped; the head's ms by part, lists a point; the check. runlog `d_*`, `tex_*`, `head_*`,
  `check_*`.
- Tests: `detile::tests::a_change_outside_a_levels_span_leaves_its_rows` (CPU, every layout);
  `core2::textures::tests::a_change_to_one_level_detiles_that_level_alone`,
  `the_check_counts_a_skipped_level_that_differs`, `head_lists_on_the_workers_detile_as_one`;
  `core2::sync::tests::hot_pages_handed_at_the_pass_start_are_put` (card).

## Moving at check4-16 (C2PACE rounds 8-16; `VICTORY_CORE2_WRITTEN_EXACT`, off)

- check2 moving / standing: `C` 117.7 / 58.1, the card 56.9 / 34.2; the pacer's hold its own part (`held_mean|_n`).
  `_TEX_HEAD_AHEAD` off (`ha_*`), `_TEX_EARLY`, `_KERNEL_FINAL` on; check9's synced pass moving 42.1 (standing 10.9),
  textures 18.0 of it (runlog `ar_*`).
- check16 `C` by 5 s window (means): routes 120-180 = wait 9-24 + pass 36-50 + sends 8-16 + card 42-68 + finisher 5-9
  + held 9-35; circles 43-61 (card 19-27). The pass on routes: watch 2-7 + guards 5-8 + diffs 7-15 + textures 13-24; a
  write marks every texture over its 64 KiB tile (~1,000 a point).

## Moving at check19 (C2PACE round 17; `_WRITTEN_EXACT` off, `VICTORY_CORE2_AWAY_WAITS` off)

- `WRITTEN_EXACT` (turns): marks follow the turn's way; off since routes judged worse on. The census looks at the
  registry once (`we_outside` 1.5-2.5 was its two looks).
- The heads' textures on routes (`dt_*`): 600-1,100 a point = shown 370-760 + away 210-610; again within 1 s 260-530,
  mostly shown, so no settle lever. `AWAY_WAITS` keeps away textures with idle host slots (`views::slots_idle`, the
  let-go's test) dirty on a waiting list until a slot shows or uses them. check23: it held 3-13 % of 568-1,298 detiles
  a point at 8.3-11.2 µs each (≤ ~1.6 ms). Off.

## The loading screens (C2PACE rounds 21-25, `core2/pagemaps.rs`, `arena.rs` `flush`)

- START GAME ~14-15 s is followed by one long frame: the render thread parks at the title's hand-off (FUN_14011fa50;
  FUN_143239250 frees it) while FUN_142473850 maps its pools a page a call. check29 6.9 s; check30 (joined) 1.54 s;
  check31 1.50 s: its thread 700 ms in 45,401 calls (core 2 411: guards 272; host views 287), 776 ms after the last.
- check33 1.48 s, 849 ms after the last call, of it core 2 making views 254. The rest is the title's: FUN_142473e20's
  search for pages two resources share (page lists compared pair by pair; ~11 % of the thread's samples, ~600 ms), then
  list walks that recreate views (a free-list pop each). A view of a new texture makes a committed host texture:
  `MakeResident` ~226 µs and the mapping wait (`host::mapped`) ~100 µs. `VICTORY_CORE2_RESIDENT_MADE=1` (off since
  round 26) makes them resident: check36 1.51 s, 514 made in 236.6 ms, views 267.2 (the making pays the paging). The
  freeze is mostly the title's own work; parked. Counted per thread: `mf_made`, `mf_made_ms`, `mf_resident_ms`, `mf_mapped_ms`.
- The 12 s window's 1,777 ms "longest frame" is the first two presents' interval (no mapping calls in it).
- Joined (round 22, `VICTORY_CORE2_JOIN_MAPS` on): GPU map changes wait for core 2's next submission (`arena::flush`). A flush that finds another thread's send in progress waits for it (C2WARN round 2: before, a submission could reach the queue between that send's calls, one per buffer and heap).
- "core 2 mapping parts" (`mp_*`, `mp_bad`) and the longest frame's calls by thread (`mf_*`: after the last call, ours
  to the frame's end); "core 2 the longest frame laid out" (`lf_*`). Round 24: new views find their regions by
  `guards::meeting`, one `VirtualProtect` each; a call's views going share one lock and one faulted-page walk.

## The card's part (C2PACE round 18, `core2/queue.rs` `finisher_card`, `threads/frame.rs`)

- check23 routes: the card part (token issued → the finisher's look) 40-60 ms a chain, circles ~21.
  The split takes it apart in every build (`cp_*`, adding up to `card_mean`): held in the title
  queues' holds (until `issue`), the card running our stamped submissions (`card_busy`, on our clock
  by `GetClockCalibration`) or idle until it ends the one before the signal, the finisher late.
- check25: running 34-43 (Key Lento route) / 21-23 (circles), holds 0, finisher ≤ 0.5. `runlog
  card-phases`: route title lists 36.4 / 23.8 = xmesh +6.4 (6,153 / 2,663 calls) + xdispatch +4.9
  (1,096 / 616) + our rt +1.6 (builds 52 / 33); beach route = its circle; the title's draws (bench)
  11,402 / 6,121. Every pipeline per window: "core 2 card pipelines" (round 19).

## What an indirect execution costs (C2PACE round 5; pace2 291 s, callparts 1 in 16)

- 25.1 ms a frame in 5,008 executions (4.8 µs each; parts 24.7): rt cores 8.0 (about 16 hooks a frame; 4-20 ms in the
  windows with ray tracing, 1-1.9 before), D3D12 `ExecuteIndirect` 4.5 (0.75-0.95 µs a call in every window), binding
  2.8, D3D12 pipelines 2.4, D3D12 root constants 1.7, our root constants 1.5, the indirect code 1.2, lookup 0.9, the
  rest 2.2. (measured)
- **Per call, not per byte** (code): the CPU never reads the arguments (the patch pass does, on the card); signatures
  are kept per recorder; mesh records cost the card's pass. Joins stay dead (core2ch2: 0 of 7,086). Cuts: root
  constants by their changed span ([core2-recording](core2-recording.md) "Root constants by their changed span"), no
  forgetting after pieces whose signature sets no word, no pipeline crumb copied with crumbs off. runlog `lcp_ind_*`;
  the indirect line's patched executions by kind `ind_meshes`, `ind_mesh_records`, `ind_pieces`, `ind_pieces_base`
  ("adds up").

## The subrenders' bursts (C2PACE round 5, `core2/threads/frame.rs` `bursts`)

- A long wait (≥ 0.2 ms) keeps the thread's counts (list calls by kind and time, our other work, waits, rt hooks, the
  stage-1 pass); a burst between two is their difference plus the rest. Line "core 2 the subrenders' bursts" (runlog
  `sb_*`): the slowest subrender a frame against the others, by part; check2: 15-19 ms against 9-12, more list calls,
  not the hooks. Test `core2::threads::frame::tests::the_subrenders_bursts_are_split_and_the_slowest_named`.

## Frames over 50 ms (C2PACE rounds 26-29, `core2/threads/frame.rs` `hitches`)

- "core 2 frames over 50 ms by cause" (`hz_*` hitches', `_all` all): frame = R + s, the chain, R's waits, the slowest
  subrender, mapping calls / faults; the pass's parts (`hz_p_*`, lock waits `sync::lock_as`); the diffs' inside
  (`hz_d_*`); the bookkeeping after the diffs by call (`hz_post_*`: sorts, views outside the arena with their locks,
  alias snapshots by part, kept written, hot counts, clean counts, sample; the sync thread's lock waits and CPU time in
  it). Self-checks: `hz_bad` 0 (the calls add up to the bookkeeping exactly).
- check41 steady hitches / all: diffs 26-37 / 2.3, of it the bookkeeping 25-37 / 1.5-2, rising with the mapping calls
  during the sync; p1fixb 5.7-6.7 / 1.7-1.8. Which call: the next run's `hz_post_*`.

## Two flights: the read-backs and the frame split (C2PACE round 30)

- **The present's read-backs**: `VICTORY_CORE2_BACK_COPY` is on again ([core2-textures](core2-textures.md)
  "Read-backs of textures"). C2P4's merge had made it off unsaid: p1fixa/p1fixb spent 23.3 ms a pass of the submit
  thread at the present ("read-backs retiled"; check41 0.41), sends before each token 26 ms (3.2), the finisher 18 ms a
  frame busy (3.3), backs made 0 (so `VICTORY_CORE2_BACKS_PRIORITY` did nothing).
- **The frame split**: with two flights the throttle lets present N's wait through once token N-1 is issued and N-2's
  work landed, long before the set. `s` now ends there (`flights::throttle_wait` → `frame::let_through`; "frames whose
  wait ended when the throttle let it through"). p1fixb's `s` 36 / `R` 9.4 came from the sets while the throttle
  waited 4.9-5.6 ms a frame; its slowest subrender's rest 20.6-23.7 (p1fixa 4.6) beside read-back reads waiting 126 ms
  a frame for their lands (inferred: the subrenders read them).

## The textures beside the page sync (C2PACE round 4, `VICTORY_CORE2_TEX_AHEAD`, on)

- A point's **prelude** (`Textures::prelude`: views remade, card memory, copies let go, the arena's changed tiles,
  `remapped`, the refits) needs none of the page sync's writes: `sync::pass_putting` takes it from `textures::Ahead`
  (`core 2 textures ahead`, normal priority), begun at the present or before the page sync, after the page sync; the
  head is recorded there too ("Moving at check5 and check6"), and the old copies are quarantined after its send.
- Tiles written after the prelude are marked at this point; mapping changes go to the next point whole (`carry`), so no
  copy is detiled from levels its mapping no longer holds before its refit.
- Timing line: "the views and refits beside the page sync ... at P% of the synced passes, the sync thread waited W ms"
  (runlog `tx_ahead_pct`, `tx_ahead_wait_ms`).
- The back and forth (runlog `cm_shrunk_slots`, `cm_shrunk_map`, `cm_regrown*`): copies shrunk by the slots or the
  mapping and grown again within 10 s. Test `core2::tests::the_textures_views_and_refits_run_beside_the_page_sync`
  (card).

## Moving (C2CH; runs core2drive1-3, core2move1, core2long1 standing)

- **Driving (core2move1):** chain 112-153 against 46-74 ms standing; probe leaf records only while it casts rays
  (`VICTORY_RT_LEAF_RECORDS`). **Head lists on the workers** (`_TEX_LISTS`, on): the head 11.2 → 4.6 µs a texture
  driving, 14.5 → 7.1 standing.

## Refits while moving (C2PACE rounds 11-12; check9, check11, `core2/textures.rs` `refit`)

- A copy is made again (`resource::rebase`: a new committed texture, detiled whole, its views made again) when the
  first level its slots or the card's mapping show (the later of the two) differs from its own. check9 moving, a 5 s
  window (measured): 6,600-12,600 made again, grown 3,000-8,300, shrunk 2,200-11,100 (by the slots 1,300-3,200, by the
  mapping 400-9,100), grown again within 10 s of a shrink 1,000-2,400; in use 25.0-28.0 GB of 30.0, never over. Still
  ~1,500.
- **Grown by why** (card memory line, runlog `cm_grown_slots|map|both|seen|other`, adding up to `cm_grown`;
  `cm_made_small` the copies of 1 MiB or less, `cm_made_soon` within 2 s of their making; `cm_capped`): against the
  slots' and mapping's first levels at the copy's making.
- **Small copies kept** (`VICTORY_CORE2_KEEP_SMALL`, on since check11; `0` off, `turns`): a copy of 1 MiB or less is
  not made smaller while no slot shows a level it would drop (a level the mapping dropped and a slot shows is dropped
  as before, `cm_keep_refused`), nor while the card is over its budget. check11's judged turns off/on (medians): frame
  80.1/69.5 ms, textures 13.1/11.2, ahead wait 4.71/1.43, made again 7,287/4,940, shrunk 4,044/67, kept 2,513 MB, over
  0.
- **15 s turns locked to the bench's 27-33 s cycle** (check11): `VICTORY_CORE2_CUT_TURN_S` (e.g. 11 s).
- **A slot showing levels the mapping dropped** (round 12; runlog `cm_shown_dropped`, `_kept`, `_ended`, `_ms`):
  copies holding such a level (detiled as zeros, alpha 0) until made smaller after `SHRINK_AFTER_MS`. If
  `cm_shown_dropped_kept` is not 0 while moving, make such a copy smaller at once.
- The time and card memory lines carry `cut=` / `cut_judged=`; runlog's "the pass's fixed cost by turn" holds the A/B
  (`cm_refit_*`, `textures_ms`, `tx_*`, `cm_shrunk_slots`, `cm_used_mb`).
- **The diffs while moving**: [core2-read-set](core2-read-set.md) "The set while moving".
- **Two frames in flight** (C2P1, `VICTORY_CORE2_FLIGHTS=2`, off): the throttle's wait goes on a frame earlier; [core2-sixty](core2-sixty.md) "P1. Two frames in flight".

## Unconfirmed

- Why `TEX_PARTIAL`'s check differs (27,239 units, core2ch5); off (it would skip ~30 % at check16).
- Stage 1's programs are kept compiled across runs (`rt-programs`, round 20): the "are made" line from 48.5-50 s to
  under 5 s on a run after the first ("kept=8"); not yet seen in a run.
- Passes before the present (judged on windows against off, `VICTORY_CORE2_PRE_PASS=turns`): `present_pass_ms` 19 → ≤
  5, `tail_skipped` ≈ the hot pages less those written in the last 12 ms, `pass_med` + `wait_mean` + `sends_med` +
  `fin_med` ≤ 6; page check MISSED 0.
