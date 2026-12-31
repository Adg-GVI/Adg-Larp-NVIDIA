# Card memory (core 3)

What holds the card's memory in larp, what bounds it, and the lines that measure it. The
budget's handling (target, classes, the limit on kept textures) is `cardmem.rs`' and `mips.rs`'
module comments; this topic is the C3VRAM work toward the user's 12 GB.

## The lines and the three changes (C3VRAM)

The user's aim is the card's memory down to 12 GB (c3bench16: `vram_gb` 16.8-17.0 of a budget of
30.68 GB). Three parts, each with an INFO line every 30 s (`crate::hostmem`'s cadence), in every
build:
- **"card memory (C3VRAM)"** (`hostmem.rs` `vram_line`): the system's count of the card's own
  memory in use against its budget, the alias pool's heaps, the streamed textures' heaps and the
  kept mip textures (`vram_mb=`, `alias_pool_mb=`, `streamed_heaps_mb=`, `kept_mb=`): a run's own
  VRAM figure where the benchmark's `vram_gb` is not.
- **Kept mip textures** (`mips.rs`, module comment "The cap"): the store keeps a streamed-out mip
  texture for the title's next read of it, and drops kept ones for the card's budget only near the
  target, which a card of 32 GB never reaches. So the kept side also has a cap,
  `LARP_KEPT_MIPS_MB` (default 768 MiB; 0 keeps nothing), dropped least recently kept first at
  each texture kept; a texture with a user is never on the kept side. Why 768: the middle of the
  user's 512 MB-1 GB; a miss costs a read, a detile on the processor (full, `core3-sixty.md`) and
  an upload, so the cap is not the range's floor; `from_kept` against `not_found` in the line says
  whether to move it. The line "kept mip textures (C3VRAM)" says the cap, what is kept now, the
  moves since the last line and since the start by way (found again, replaced, the budget, the
  cap: `evicted_n=`/`evicted_mb=`), and `adds_up=` (entered = kept now + every way out).
- **Alias pool shared** (`poolheap.rs`, `cardmem.rs` `share_pool`): the title's render targets
  and pass buffers share physical pages; their host copies are placed in one heap per kind and
  overlap only where the title has them share a page. On by default on every card since C3VRAM
  (before: only under a 10 GB budget); `LARP_ALIAS_SHARE=0` gives each its own memory. The line
  "alias pool (C3VRAM)" says the live layouts' bytes with memory of their own each, their heaps'
  and the difference (`share_saved_mb=`), with the copies placed and those made with memory of
  their own after all (`share_own_after_all=`, expected 0).
  - **A pixel no pass wrote this frame holds another picture's or buffer's bytes here**, not last frame's: a program that reads such pixels shows them
    (C3HUNT: [grain.md](grain.md) "Coloured rain drops, violet blotches"). How the members lie changes at a frame reset, so such a fault can be gone at
    a fresh start and there after a changed setting.
  - **To find one** (dev builds, trials, each acts from the next frame reset on): `poolshare=0` gives every member its own memory; if the fault goes,
    `poolown=<from>+poolownto=<to>` does so for the members of these ranks alone, so halves lead to the one. While `poolown` has a value the log lists the
    members (`pool member (C3HUNT)`: rank, size, place, the title's object and address, the pages in common with each other). A frame written down
    (`g.dump()`) then names the programs that write and read it.
  - Asking for more than one page in common before two overlap is no fix: at 90 % the drops' colours were gone, at 75 % 1,121 and 1,519 pixels were left,
    and the heaps grew from 1,290 to about 2,000 MB (c3hunt36).
- **Retired objects** (`host.rs` `retire`/`bury`): host objects the title lets go of while a
  submission may still read them wait for it and are dropped by the thread that sees it finish:
  `larp-relay` (submissions sent ahead; kept at normal priority, `keep_normal_priority`) or the
  submitting thread. There is no reaper thread. The line "retired host objects (C3VRAM)" says
  which threads dropped them at what priority (`retire_by=name@priority xN`,
  `retire_lowest_priority=`), the longest wait and the oldest waiting, and `retire_adds_up=`.
- **c3vram1** (measured; Run-Bench downtown, suburbs-north, suburbs-south, one pass, against
  c3bench16's pass 1): `vram_gb` 9.3-10.3 GB, flat over the flight, against 11.5 growing to
  16.6 GB. The alias pool saves 1833 MB (2835 MB as a copy each, 1001 MB of heaps); the kept side
  stays at its cap (767 MB) while about 2 GB in 30 s is dropped for it, with 16-33 thousand
  changes answered from it and 17-48 thousand not found in 30 s. Retired objects are all dropped
  on `larp-relay` at priority 0. The picture matches c3bench8's shots at the same views. Frame
  times were 4.4 ms worse on average, but that run started on a new exe path, cold in the
  driver's cache (world entry 157 s, not 73 s). The cap's own share is in the A/B below.
- Card tests (`cargo test -p larp-gpu --lib -- kept_ alias_ job_keeper retired_objects`):
  the cap drops the oldest kept textures, releases their card memory, never one in use, and the
  moves add up; the packing overlaps only sharers and the card places every member at its offset
  in a heap smaller than a copy each; the switches; the keeper never lowers a `larp*` thread;
  `bury` drops on the calling thread, counted with its priority.

## The cap's A/B (c3vram2)

`LARP_KEPT_MIPS_MB=passes:<MiB|none>,...` sets the cap per benchmark pass (`mips.rs` `bench_pass`,
from the trainer's segment marks, as `LARP_SIXTY_CUTS=passes:`); each pass's start says the cap
with the store's counts since the start (`cap for bench pass <n>`, `at_*=`), so a pass's moves
are the difference of two lines. c3vram2 (measured; warm exe, Run-Bench downtown,
suburbs-north, suburbs-south, 4 passes, `passes:768,none,none,768`):
- **Frames:** per segment (settle, look, route of 3 spots), uncapped (passes 2-3) less capped
  (1, 4): median -0.13 ms, mean +0.57 (one segment +6.1, suburbs-south settle in pass 3),
  quartiles -0.59..+0.67, worse in 4 of 9; the noise between like passes 2.7-3.0 ms. No
  difference the run can see. Pass averages 42.8, 43.9, 44.6, 45.6 ms rise through the run in
  order, whatever the cap.
- **Misses:** in 30 s, `not_found` 19-37 thousand with the cap, 13-32 thousand falling to
  0.4-2 thousand uncapped once the flight repeats; the misses cost no frame time measured here.
- **VRAM:** capped pass 1 9.0-10.4 GB; uncapped the kept side grows to 5.4 GB and `vram_gb`
  to 14.1-14.7 GB; back at the cap (pass 4) 11.1-11.9 GB. Pass 4 is 1.5 GB over pass 1 because
  the streamed textures' heaps keep space after the drop: 3.2 GB of heaps for 2.0 GB taken (pass
  1: 2.4 for 2.0). With the cap from the start that space never builds up.
- **Kept:** the cap is kept: 768 MiB by default.
- **Alias sharing, a pair of runs** (c3vram3 `LARP_ALIAS_SHARE=0`, c3vram4 on; taken back to
  back on the same exe, 2 passes): on less off median +0.87 % a segment, either sign, so no frame cost;
  `vram_gb` about 0.9-1.0 GB lower with sharing; the shots are the same.
- **Against c3bench16** (39.39 ms, the fastest bench of the line): c3vram2-4 are 8-10 % slower
  over the same segments, with sharing off as well as on and with the cap off as well as on, so
  not these changes. Frame prep is the same (c3vram2 pass 1 16.0 ms, c3bench16 15.9), so the
  difference lies in the waits (the card or the title), which no run of these measured (`gpu_ms`
  0, no `LARP_SIXTY`). c3bench16 is the only bench whose window was behind others all run
  (`front_pct` 0); c3bench7-15 and c3vram1-4, in front, ran 39.8-50.2 ms.
- The picture is the same in all four passes (36 shots). The run's WARNs: Streamline "Frame rate
  over 100ms" 105, long frame 6 (4 with pipeline loads by title threads, 161 s 541 ms and 675 s
  438 ms with none), DLSS-FG one frame a present 2 (500 s uncapped, 558 s capped).

## Level sets that come back (C3WALLGUNS)

- **The fault** (the user, 2026-12-08, play run `play`): in the Goodwin gun store "the guns on
  the wall keep glitching ... periodically over few seconds".
- **What the run shows** (measured, `play`, entering the store about 1812 s, at the counter to
  about 1885 s, a still view: meters' l50 55-59, detail 34-37): the "kept mip textures" line of
  1867 s (30 s from 1837 s) has 9222 textures kept and 9107 changes answered from a kept one,
  about 300 a second. A change is answered from a kept texture only when the texture held that
  first level before and left it, so the title keeps putting textures back to level sets it
  showed seconds earlier: sharp, coarse, sharp. The rate outside is alike (1837 s: 16587 / 12020
  while driving), so it is not the store's own; a close, still view of detailed props shows it.
  No line names which textures, or their period: the cause of the guns is unconfirmed.
- **The line** (`mipreturns.rs`, on in every build, `LARP_MIP_RETURNS=0` off): every level-set
  change of a named texture (`mips.rs` `open_change`: a whole range's hand-out, an in-place
  `set_levels`) is noted with its first level. Back to the level held before the last change,
  within 30 s of leaving it, is a return (A > B > A); its period is the time from leaving to
  coming back. Every 5 s with changes: INFO "mip level returns (C3WALLGUNS): in N s, level-set
  changes C (... without a name), of textures T; returns R (whole, in place) by M textures; again
  at the level held; answered from the store; seconds from leaving a level set to coming back
  median [p10, p90]; adds_up=; most returns: | key= path= index= WxH levels= kind firsts=a>b>a
  returns= again= changes= from_store= period_s=" (8 textures), with `mipret_changes=`,
  `mipret_returns=`, `mipret_textures=`, `mipret_period_s=`. `key` is the title's 64-bit key of
  the texture in its mip file (record +0x10 at the texinfo's offset, `tex_mip_texinfo_name_hash`
  0x1450E2130), `path` the file record's +0x24 (FUN_144fc21d0 of the file's path at its
  registration, FUN_143bdd340). `adds_up` checks returns by kind and by texture against the
  total. Unit tests `mipreturns::tests`.
- **What the next run must show**, standing in the store looking at the wall for a minute:
  `mipret_returns` in the hundreds per 5 s with periods of a few seconds, and the top textures'
  sizes those of weapon textures; then the title's reason for each change (the vote, the
  ticket's age against its lifetime, the pool's room: [core2-readback.md](core2-readback.md)
  "The title's streamer") is the next step. `mipret_returns` near 0 there rules mips out.

## Windows asked before a take (C3REGIONS)

- A taken buffer (`wcheap.rs`: GPU-owned, its bytes only in its copy on the card) can be created
  under a window of title memory outside buffers (`shadow.rs` `loose`, 4 MiB). From then on an ask
  in the buffer finds its copy (`stage::changed` re-resolves staged views); one meeting both is
  the ERROR `window_over_taken`. What the window's asks read before is judged at the take
  (`judge_take`), by each window's asks by range with their latest frame and submission (512 a
  window; the old ones dropped first, the latest dropped one remembered):
  - none met the buffer's bytes: INFO "... whose asks meet none of it" (`taken_beside_window`);
  - all that did ran (more than `ASK_FLIGHT_FRAMES` = 8 frames back, and a submission started
    after them finished): they read the memory before the buffer, as the console did. INFO "...
    met its bytes only in frames whose lists have run" (`taken_after_window_asks`, `since=`);
  - one may not have run: its list reads title memory where the console reads the buffer. WARN
    "... asked for its bytes in frames whose lists may not have run" (`Refused::WindowBefore`).
  Each line names the asks (range, frame, asker), the frame, the take's title chain and
  `released=`: the buffers let go under the asks (range, frames registered and let go, taken;
  `regions::buffer_gone`, 16384 kept, write-combined and coherent heaps). The window lines carry
  `released=` for their ask.
- C3TAKES: `host::buffer_copy*`, `make`, `buffer_srv` and `buffer_uav` pass their caller down
  (track-caller), so an ask's `by` is the layer's line that asked: `stage.rs` a staged view made
  (it asks again after `make`, which overwrites make's record), `host.rs` 2092/3617 lines a
  heap's slot made, `draw.rs` `heap_pass` the look at the views shaders pick by index (it adds
  `slot=`, the title's view-heap slot, as the ERROR does), and in diagnostics builds also
  `draw.rs` checks and log text (`resolved_check`, `bytes_of`, `where_text`, placements). One
  record a range keeps the last asker and the other before it ("before it by"). Let-gos are
  numbered (`released=` "... as #N"); an ask says the let-go before it that held all of it
  ("after the let-go #N of ...") or how many came before it. An ask reaches a window
  only when no live buffer holds it, so "after the let-go" says the ask read a buffer already gone,
  not when in the frame; the asker is the evidence.
- c3ready1's 7 WARNs (292-475 s) each asked exactly a buffer let go that frame (asker unknown:
  `host.rs` itself), then the title's blend-set builder (`FUN_1427bf6c0` > `FUN_1410d5320` >
  `FUN_140ad09d0`) took a buffer there 0-6 frames on. The title reuses the memory in the frame of
  the release, so its own lists no longer read it (inferred): an ask then is a stale view, a
  pick of a heap holding one, or a diagnostics check, not a read the console makes. Open until a
  run names the asker.
- Cause (play run 2026-12-07, 12 WARNs of the old check): 10 takes lay between a window's asks
  (span 0x15ce47be0..0x15cec8e42, no ask on the buffer): the old check judged by the span. nth=1:
  the ask 0x15ceb18f0+0x8e (frame 6311, `host.rs` `buffer_copy_watched`) was of the mirrored buffer
  0x15ceb18f0+0x8e let go in that frame, the taken buffer 0x15ceb1740+548 came in frame 6350;
  nth=5: asked in 6795, taken in 6918. c3pic4 211 s (asked in frame 7800 by a draw's fill,
  FUN_14325b4f0 < FUN_1402ec470) gave no frames. The 8-frame bound is inferred, not in the code.
- C3NORT errors71: an ask in flight made after the let-go of a buffer that held all of it, at
  most `ASK_FLIGHT_FRAMES` frames after it (a view of a buffer just gone;
  `regions::held_by_let_go`), does not keep a take in flight: INFO "...
  whose recent asks of its bytes were of buffers already let go" (`taken_after_gone_asks`,
  `AtTake::AfterLetGo`). c3nort70play's two WARNs (530, 623 s) were such asks by `draw.rs`'s
  `heap_pass` in the frame of their let-go, 2 and 6 frames before the take. The title's lists do not read a released buffer;
  its memory goes back to the heap through `gbuf_release_parts` (0x144FAFE10), called from the
  present (`FUN_1424846d0`) over an 8-slot ring of deferred releases (its length: inferred).
- A host copy never reads title memory in a taken buffer (`Shadow::copy` copies
  `regions::outside_taken`): a window's refresh joins a submission's asks into one span
  (`host.rs` `Batch::add`), which can lie over taken buffers between them (inferred). c3nort70play
  116 s: ERROR "title memory read inside a buffer the GPU owns", 0x15c7ea140+89644 over seven
  taken buffers of the window 0x15c400000. So from a take on, the window's bytes there stay as
  its lists read them.

## Views of released buffers in the persistent tables

- **The tables.** The title's 124 persistent tables (62 passes, two copies each) lie right behind its
  view pool, in a region that holds nothing else (0x145CABE50, 0x14156C1C0): slots 327,680..341,783 of
  the view heap (c3d5a: the heap at 0xc940000, the tables at 0xd340000..0xd3ae2e0). A pass fills its
  table (`CopyDescriptorsSimple`) and binds it by address (0x140102830, 0x1404D5880). No index names an
  entry (inferred): the title's index is the number of a view's own pool slot (0x144DA1480).
  After a frame reset they let go of what they show of the old targets ([hle.md](hle.md) "What a frame reset costs").
- **The fault (C3OPEN).** At a buffer's release the title clears the buffer's own pool slot
  (0x144FAFE10), not the tables' copies of its view: they stay until the pass fills the table again, on
  the console without harm. The heap pass (`State::heap_pass`) took these entries for views that shaders
  pick by index. No buffer held the range any more, so its ask got a window of title memory, and once
  the GPU owned a new buffer there, every ask was the ERROR `window_over_taken` (measured: the play nth
  128, c3dlss3 256, c3reg4 1024; c3reg4 names slots 330028, 330228 and 341620, all of them in the tables).
- **What the pass does.** It leaves the tables' slots out (`tablefill::persistent_slots`, the range taken
  once a pass), as do its catch-ups and the diagnostics sweep, and their writes alone wake no catch-up
  (`crate::passahead`). A draw that binds a table readies what it reads of it itself
  (`State::list_entry`), under no title slot number.
- **The lines.** INFO "buffer views picked by index: entries of the title's persistent tables left out"
  at the first pass and at each doubling (`slots=`, `lowest=`, `highest=`, `tables=`, `total=`). Every
  5 s, off the title's threads (`threadset::each_step`), INFO "persistent tables: entries that hold views
  of placed buffers, ..." (`tablefill::stale`): `released=` those of a buffer let go, `over_taken=` those
  that meet a buffer the GPU owns (each would have been the ERROR), up to 4 `named=` by slot, `left_out=`
  the total, `us=` its time. `released` above 0 says the run had the fault's condition.
- **Seen (c3open11):** suburbs-south with three changes of the picture's size: up to 8 entries released, up to 4 over a
  buffer the GPU owns (330028 and 330228 among them, as in c3reg4), 11.9 million left out, no ERROR and no WARN of the
  regions; its pictures are those of c3bvmain1.
- **What to read.** The ERROR and the WARN (`taken_over_window`) name `slot=` where the pass asked. A
  slot outside `tables=` is another case, which this does not cover: the per-slot check of C3REGIONS
  round 3 (674fd04, 87b1e80, d7cd839; never merged) works wherever the slot lies. Not known: whether the
  asks for 524,288 bytes at 0x175a00000 (c3dlss3) and 0x177820000 (c3lmb34) were of table entries.

## Thread priorities

- No whole pool of workers above normal (0x10E, 2026-11-27; `docs/decisions.md` "Safety of the PC"). The
  title's reading threads go up to normal ([lmb-ports.md](lmb-ports.md) "The reading threads"). Lowered are the layer's pipeline workers and blob
  writer to below normal; with `LARP_SIXTY_BG=low` the D3D12 runtime's background threads to
  lowest; the jobs cut (above) the title's job workers at 0..2 to below normal.
- The jobs keeper lowers only threads its registry names job workers (the title's
  `FUN_14221c1f0`, by start address), and never one whose name starts with `larp` (C3VRAM,
  `keeper_lowers`: a thread id the registry kept may be one of the layer's once the title's thread
  is gone).
- Retired host objects are dropped by `larp-relay` or the submitting thread (`host.rs` `bury`),
  not a thread of their own; `larp-relay` sets itself back to normal if anything left it under
  (`keep_normal_priority`, never above). The "retired host objects (C3VRAM)" line names the
  dropping threads' priorities (above).

## Two bounds that made frames long at jumps (C3HUNT)

### Copies past the heaps' bound (C3HUNT)

- **Fault:** the card's heaps for host copies (`slabs`) stopped at 512 MB, half the reference's. At the doubled object distance play reaches that in seconds
  (`card_mb=511` from 17:19:02 on in c3hunt24, from 17:42:49 in c3hunt25), and from then on what the stock has not is a buffer of its own: `over_bound` in 48 of 210
  and 45 of 400 windows of five seconds, 566 at most, at jumps and in plain driving. One out of a heap takes 8 us (22,280 in 170 ms), one of its own 1.4
  and 0.9 ms on average, 19 at most (4,425 in 6.0 s, 4,302 in 3.9 s). Of these 4,302 and 3,081 met the bound. The others had no
  class (from 1 MB on), may not have a piece or found their class's lock held (`stock_busy=`, 22 and 5): nearly all in c3hunt25, some 34 at each frame reset.
- **Inferred, until a run's `picks_wait_by=` names the holder:** the heap pass makes some of them with the passes' lock held, and that made a submission wait 93
  and 99 ms at two jumps of c3hunt24. Against it: beside the most of them (566 and 395 there, 357, 336 and 309 in c3hunt25) no wait was longer than some 20 ms, and the
  windows of the two long ones had 265 and 233.
- **Now** 1 GB, as the reference has it, still only while the card's use stays under the layer's target. A copy in use takes what it took as a buffer of its own; what
  comes on top is what lies idle after the most there ever were at once, as the heaps stay for the run.
- **Switch:** a trial's `slabroom=0`: no heap past 512 MB is made, and a piece of one made before is not handed out. Seen in no run yet.
- **Pass marks, line `copies`, off to on at jumps:** `past_was=` above 0: pieces of heaps past the old bound, which go out only where no other is free, so each is
  a copy that bound had refused. `over_bound=` some 200 to 560 a window to about 0, `made_longest_ms=` from 6 to 19 to about 1. `object_committed=` and
  `owned_committed=` fall to what they have beyond `over_bound=`, not to 0. `slab_heaps=`, `slab_heaps_ms=`, `slab_heaps_top_ms=` are the heaps made, each with
  its 256 buffers or fewer: made at jumps now, they must bring no long frame of their own.

### Textures made ahead at a jump (C3HUNT)

- **Fault:** the thread that makes the streamed textures ahead (`tex`) left all to the submission past 256 that waited for theirs. In the windows with 10,000
  given and more (23 of c3hunt24, 8 of c3hunt25) the submitting thread made 31 and 41 % of the textures itself (`at_drain` of `at_drain` and `early`), 4,500 and
  9,200 in the middle one, in 116 and 153 ms (`at_drain_ms`), 250 at most: a quarter of its texture stage, the dearest thing it does at a jump (470 and 575 ms
  in the middle window, 800 at most, against 38 to 150 in calm ones). `left_count` (40 and 51 % of `given`) counts refusals, not textures: one refused as its
  read lands is given again, and refused again, as its change is complete.
- **Now** 4,096 wait. The bound in bytes stays, 64 MB, and holds as many of the usual 15 KB; no more of the card is taken than was allowed.
- **Switch:** a trial's `texroom=0`: 256 may wait again, and no more than that in the maker's queue. Seen in no run yet.
- **Pass marks, line `tex`, off to on at jumps:** `early_past=` (made ahead while 256 or more waited) above 0; `at_drain=` from those shares to about 0 and
  `at_drain_ms=` under 20, `left_count=` with them, unless `left_mb=` rises: then the bytes bind. `drain_waits=` and `drain_wait_ms=` may rise, as the
  submission meets the maker at work more often (46 and 54 waits, 3 ms in the middle window, 8 at most), but by far less than `at_drain_ms=` falls.
- **The mark for both is the worst frame,** as those are sums over a window's hundred frames and more: `worst_submit=` of the tail line, its `textures` and `passes`
  smaller with both on than with both off at the same jumps ([core3-sixty-line.md](core3-sixty-line.md) "The tail line").
- **Left of the stage:** 20 to 25 us a texture for its barriers, copies and slots; `mips_send` looks each texture up among all of the submission's one after
  another (up to 13 ms in a window). And a look at some thousands of slots takes 9 us each on one thread, 7 of them outside what the lock is for (`mirror`
  and the look-up of the copy): some threads together could do those.
