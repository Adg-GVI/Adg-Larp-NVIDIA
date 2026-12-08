# Core 2: two frames in flight, what title threads wait for

Two flights (C2P1, `VICTORY_CORE2_FLIGHTS=2`) as built: [core2-sixty.md](core2-sixty.md) "P1. Two
frames in flight". This file: where a frame goes with two flights, what title threads wait for, and
the early read-back copies. The read-back rings themselves: [core2-readback.md](core2-readback.md)
"The title's read-back buffers".

## Where a frame goes with two flights (run rb5, main 9e221a0, beach + Key Lento bench)

- Bench p50 29.07 ms, avg 32.6, p99 96.8. Frame median 31.2 = `R` 30.8, `s` 0: the render
  thread's own part bounds the frame. The chain `C` 54.9 (pass 17.5, sends 4, card 24.5, finisher
  3.5) runs beside it. (run rb5, `runlog.py summary`)
- Card busy 23.90 ms a frame, idle 9.95, of it waiting for work 8.49. (run rb5, `runlog.py card`)
- `R`'s parts: waiting for the subrenders 21.7; the slowest subrender's burst 23.9 = our list calls
  12.6 + our other work 0.6 + the rest 10.1 (one flight: 4.3). Read-back reads that waited for their
  land 5.2 a frame, 60.9 ms a frame summed over threads (`p1_rb_wait_ms`). (run rb5)

## The title's read of a read-back slot (title code)

- The read FUN_14524dab0 never waits. It takes the newest slot whose stamp is old enough
  (FUN_14524dbf0 moves the read index, +0x4c), else returns false. Threads with TLS +0x12d8 & 6 (the
  render side) count in the render frame number (DAT_14abce2a0, copied from the main thread's
  DAT_14abce29c at the render frame's start, FUN_1408049f0) and need 2 frames; others count in the
  main thread's number and need 3. The stamp FUN_1453f1950 writes `counter * 2 + 1` from the same
  counter. (title 0x14524dab0)
- On the console the throttle at present N waits for token N-1, so render frame N+1 starts with
  frame N-1's work done: a slot 2 frames old is always written. With two flights frame N+1 starts
  with only N-2 landed, so a read of a slot stamped in N-1 waits in `readbufs::wait_fresh` for its
  land (at most 100 ms). The console has no such wait. (inferred from the title's code)
- The readers record: the terrain feedback (FUN_140fbf540) and the particles (FUN_140a9aad0) stamp
  their ring with their thread's graphics context and read it right after, on the same thread. So
  the waits sit in the subrenders' rest. (title 0x140fbf540; the rest's +5.8 ms is inferred to be them)

## Early read-back copies (C2FRAME, `VICTORY_CORE2_EARLY_BACKS`; unset: on with two flights)

- The stamp's context records into its list at +0x127c8 (the console command list: FUN_140056a20
  calls its Dispatch, table slot 0x70). `victory-hle`'s stamp hook passes that list
  (`readbufs::stamped_in`). If it is a core 2 list (`crate::list::is_core2`) recording now, the
  recorder notes the slot and copies it at its close (`readbufs::record_early`): a barrier (shader
  and copy writes before, copy source after), the copies into the READBACK ring, a barrier (copy
  before, later writes after). (code core2/list.rs, core2/readbufs.rs)
- The finisher lands it once that list's submission has run (`Early::land`; once, however often
  the list is sent; the span goes back with the pair). The finisher lands the read-back slots first:
  the early copies, then the presents' copies, then the rest; all before the fences' sets.
- **Picture safety**: an early land makes a slot fresh only on a trusted ring. Each early copy's
  hash is compared with the present's copy of the same stamp (the later present when a slot lands at
  two). A ring is trusted after 8 early copies equal to the present's while the bytes changed from
  what the slot held before (`TRUST_AFTER`). Until then the present's copy lands as before and the
  early one is only compared. One early copy that differs distrusts the ring for the run; if the
  ring was trusted, a WARN says so (its early land may have been read). A slot whose writer runs
  after the stamping list differs at its first changed frame and is never trusted (card test).
- Reads waiting for a land wake at the land (`readbufs::LAND_WAKE`, a condition variable), not at a
  200 µs sleep's next look. A read waits only while a copy of its slot's stamp that makes it fresh
  is on its way (`Slot::recorded`: a present's copy, or an early one of a trusted ring); one whose
  copy was not made is stale at once (`rb_no_copy`), never a 100 ms wait for nothing.
- **The ring's room** (`readbufs::Spans`): a span goes where the last one ended, else into the first
  free room from the start; spans go back in any order. An early copy's span is held until the
  title resets its list, so a ring that freed room only from its oldest span on was held whole by
  one of them. Run rb7a: no room 47 a frame for 5-20 s at a time, presents' copies 0, every read
  stale after its 100 ms wait, frames of 730 ms (`runlog grep rb7a "title read-backs"`). The line
  names the ring's use (`rb_ring_kb`, `rb_ring_most_kb`, of it early copies `rb_ring_early_kb`) and
  `rb_no_room`.
- Line "core 2 early read-back copies (C2FRAME ...)" every 5 s (runlog `rbe_*`): stamps in a core 2
  list, not copied, copied; at the land fresh / compared only / skipped (self-check `rbe_bad`, must
  be 0); against the presents' copies the same with new bytes, the same with the old, differing,
  differing on a trusted ring (`rbe_trusted_differ`, must be 0); rings trusted, learning,
  distrusted; copies in the air. The read-backs' line names, per slot in "most", the reads that
  waited and their ms, and the ring's trust.
- Tests: `core2::tests::read_backs::early_read_back_copies_land_once_their_ring_has_proved_itself`
  (card), `core2::readbufs::tests`.

## R's critical path: the subrenders' reads (runs rb8a / rb8b, main 366fb8a)

- The card waits because the frame is `R` (`s` 0): card waiting for work 9.73 (rb8a, early copies
  on) and 9.95 (rb8b, off) against card busy 23.6. p50 30.72 / 30.23, `R_med` 32 in both. (runs
  rb8a/rb8b, `runlog.py summary`, `card`)
- `R`'s parts (all frames, rb8a): the render thread waiting for the subrenders 19.25, for the main
  thread 3.85, running 9.3. The slowest subrender's burst 21.4 = our list calls ~10 + our other
  work 0.6 + the rest 10.75 (`hz_sr_rest_all`; rb8b 9.3). (run rb8a, hitches line)
- The subrenders' thread lines (medians over the world's windows): busy 10 ms a frame, of it ours
  7.7 and the title's own ~2.3; counted waits 16.5; neither running nor waiting ~9. The sampler on
  Subrender 0: 50 % in the long wait for the render thread (title 0x43c4140), 12 % and 6 % in an
  ntdll wait under title 0xa334d0 and 0x328ef50, the callers of the read FUN_14524dab0 (the
  particles' FUN_140a334d0, and FUN_14328ef50, which reads, stamps and dispatches). (run rb8a,
  thread lines and sampler; callers from the title's code)
- (inferred) So the rest is largely `readbufs::wait_fresh`: a read waits for the early copy's land,
  and that land comes only when the flight of the title's whole submission finishes, behind every
  list after the stamping one. The console does not wait there (above).
- The split, measured from round 3 on: the thread lines say "(of it read-back reads waiting for
  their land X)" after "neither running nor waiting"; the bursts and the hitches line say it of the
  rest (runlog `sb_slow_rb`, `sb_other_rb`, `hz_sr_rb`). Each wait in `wait_fresh` counts on its
  own thread (`threads::read_back_wait`).
- The candidate (`VICTORY_CORE2_EARLY_SPLIT`, default off; `turns` for an in-run A/B): `queue::run`
  ends the host submission right after a list with early copies, so their flight, and their land,
  finishes once that list has run. The early copies' line says the state per window and counts the
  splits and the lists after the stamping lists (`rbe_split_now`, `rbe_splits`, `rbe_after`).
- Test: `core2::tests::read_backs::early_read_back_copies_land_once_their_ring_has_proved_itself`
  (its last two rounds split).

## The next bound: the chain (inferred)

- Two flights let present N go once frame N-2 has landed, so `F >= C / 2`. rb5's `C` 54.9 gives
  `F >= 27.5` once `R` is below it. Reaching the card's own 23.9 needs `C <= 48`: the present's
  pass (median 17.5; the page sync 21.9 on the sync thread, of it the stage's close 4.75,
  `p1_close_ms`) and the finisher (3.5) are what is not the card.

## Runs rb7a (early copies on) / rb7b (`VICTORY_CORE2_EARLY_BACKS=0`), main 9578afb

- rb7a: p50 33.56 against 30.17, 232 frames over 100 ms against 37: the ring's room (above), in the
  beach settle/look/route/climb and Key Lento route segments. Where it had room (Key Lento circle,
  dash) p50 was 6 % and 2 % below rb7b's. (runs rb7a/rb7b, `runlog.py bench-compare`)
- rb7a's trust: 13-15 rings trusted, 5 learning (their slots mostly hold the same bytes as before),
  0 distrusted, `rbe_trusted_differ` 0. The terrain feedback's reads stopped waiting; the 128 KB
  slots of ring 0xd20811300, trusted, still waited ~12 ms a read (rb7b ~18). (run rb7a, read-backs'
  "most")
- (inferred) A read at frame N+1 of a slot written in N-1 waits for N-1's list on the card
  whichever copy lands it: with two flights the card may still be on N-1 then. An early land only
  cuts the time from that list to the frame's end.

## Unconfirmed

- The fixed ring in the game (C2FRAME round 2): `rb_no_room` 0 in every window, no frame over
  200 ms that the off-run lacks, `p1_rb_wait_ms` and bench p50 below the off-run's; `rbe_trusted_differ`
  0, `rbe_bad` 0, `rb_stale` 0.
- Which rings' writers come before their stamping list's close: the run's trust per ring.
- The split (C2FRAME round 3), in an in-run A/B (`VICTORY_CORE2_EARLY_SPLIT=turns`, windows by
  `rbe_split_now`): the slowest subrender's read-back waits `sb_slow_rb` and `R_med` down in the on
  windows; card waiting for work at most 4 and p50 down by as much. First: the off windows'
  `sb_slow_rb` must be most of `sb_slow_rest` (the cause named by the run's own data), and
  `rbe_after` above 0 (lists behind the stamping lists to split off).
