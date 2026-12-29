# The play of chapter 3 (C3CH3)

The user's play of 2026-12-24 (run `play`, two hours): sound that crackled now and then all along, short freezes, a stop of 18.5 s, a
crash. `larp-hle` `ch3fix.rs`, `drawnlist.rs`. The runs c3ch3run1-8 (2026-12-25, copies of the user's save) have the fixes; the last,
c3ch3run8, is the play build at the user's own settings. No run has played chapter 3 itself: they fly the benchmark's streets.

## The crash: the title's pool of instance data

- Measured (the crash log, the dump, the title's code): null written at title+0x4f3fc13 (`FUN_144f3fad0`) on several job threads.
  Every drawn entity takes an entry of a pool of 20,000 (`gameconfig`), and the taker has no answer to an empty one. Alive at the
  crash: 11,763 buildings, 11,388 objects, 408 vehicles, 239 peds, 23,798 in all; at most 15,578 in the crash logs before.
- Not known: how full the pool is in other places, and how much of it is `lod_scale` 2 (more objects alive at once; inferred).
- Now 40,000 (`LARP_INSTANCE_POOL=0`: the title's). The pool ends a region of 47 MiB of which it leaves 10 MB unused (three
  dumps); the hook adds up what lies before it (`FUN_140cc8170`) and asks for no more than fits. Not more than 40,000: the lists
  that hand entries back hold that many a frame. With fewer than 128 left an entity gets the title's default entry, and a WARN.
- Line `c3ch3 instances`: `in_use`, `peak`, `of`, `refused`. **Seen at work:** 21,930 in use at the user's own settings (c3ch3run8,
  standing in suburbs-north), 25,039 at object distance 4 (c3ch3run4), none refused, no crash there. The title's 20,000 would have ended both.

## A second crash behind it: the list of all that a frame draws

- Found by c3ch3run3, which loaded the pool with object distance 4 (the menu's most) and crashed at title+0xd3118a, 93 s in.
- The visibility scan writes a record of 32 bytes for each entity into one static list (title+0x940bff0) with room for 47,500. The number
  is stored once (`FUN_14080d250`) and read nowhere; the adding (`FUN_144f2aad0`) is a bare `lock xadd` on the list's end pointer, and that
  pointer lies right behind the last record. Record 47,501 writes an entity's address over it.
- Measured in the crash: `rax`, just read from that pointer, was 0x26548de80, a heap address and none in the list; the walk that looks for
  the end (`FUN_140d31110`) was 705,938 records past the list's start.
- The street where it crashed (suburbs-north, the route's start) has 46,572 to 47,494 records in the four runs after it; the user's own
  settings give 44,171 (c3ch3run8). So the play was near this one too (inferred).
- Now 64,000 (`larp_loader::move_data` moves list, piece table and counter, 46 instructions; not more, a record keeps a 16-bit number
  given out once a record), and an end: what does not fit is left out of that frame, with a WARN. `LARP_DRAWN_LIST=0`: the title's place and
  size, still with an end.
- Line `c3ch3 drawn`: `longest`, `peak`, `of`, `past_title` (records the title's list had no room for), `left_out`. **Seen at work:**
  c3ch3run7 (`LARP_SET=lod_scale=8`, which only a run can ask for) had 47,632, `past_title_all=132`, none left out, and flew on to its end.
  At that distance the road's textures come in coarse; at 2 and 4 they do not.

## A third crash: animation records that write over other memory (C3CRASH)

- Found by the frame-rate flights of 2026-12-29: six of them ended in a crash of the title, some seconds after a jump across the map, each time somewhere
  else. The user's add-ons off: the same (c3crash2). The build of 2026-12-28: the same (c3fpsoldsix).
- **The cause, in the title's code:** what an animation passes on lies in a block of records whose used bytes and room are 16-bit numbers.
  `FUN_144da2e30` makes room: it counts in 32 bits and stores 16. The clean-up before it drops what is there twice, but not the marks of
  clips (type 0x1a). With the 1365th (0x30 bytes each) the room is 0x100e0 bytes, stored as 0xe0, and the record is written 65,296 bytes
  before the block.
- **Measured:** three crash dumps (c3fpsturn3, c3crash1, c3crash2) hold a record with the number 1365 in memory of something else:
  over a zone of the map, over an animation object. The title's rules in a test lose exactly that one. The fourth, of the build of
  2026-12-28 (c3fpsoldnight2), holds numbers up to 1376, of a clip that plays backwards (rate -3.767), as c3crash3's full blocks do.
- What fills a block is `FUN_14504e610`, which takes a clip's marks over from other nodes, for two blocks in turn: from 341 records to
  1,280 in half a second. Not known: which character it is and why its nodes go round.
- Now (`larp-hle` `animblock.rs`, at the three calls of `FUN_144da2e30`) a block ends at 0xf000 bytes: all marks but the newest 64 are taken
  out with the title's own function, and its clean-up closes the gaps. `LARP_ANIM_BLOCKS=0`: the title's.
- **Seen at work** (c3crash3, 40 jumps, no crash): 202 times in four incidents. Without it the same flight ended after 12 and 26 jumps.
- Line `c3crash blocks`: `large` (times a block passed 0x4000 bytes), `full` (came to 0xf000), `clips_dropped`, `emptied`, `most_bytes`,
  `past_title` (times the title's own block would have passed its 16 bits: each is one crash's cause prevented).

## The sound

- The way of the sound (the title's code): the audio thread (`FUN_141e95040`) mixes blocks of 256 samples (5.3 ms) into a ring of
  4 blocks (21 ms) whenever one is free, else sleeps 1 ms. The output thread (`FUN_1443adc40`) waits for the device
  (`ISpatialAudioClient`) and copies its period (480 samples if it is 10 ms) from the ring (`FUN_1443adf30`). If no more than those wait
  there it copies nothing: a period of silence, a crackle. The title's XAudio2 hand-over (`FUN_1443ae5a0`) gives 0 bytes: dead code.
- So one mix of about 10 ms can be enough (a model of that rule: 10 ms at 24 of 60 phases; 8 blocks: 30 ms).
- Measured in c3ch3run1, the mix on the audio thread: 3.1 ms on average, 40 of some 19,600 over 5.3 ms, the longest of four windows
  10.7, 12.8, 14.8 and 19.2 ms. In the play one Opus packet took 5 to 20 ms in 63 windows of 5 s.
- **The ring now has 8 blocks** (`LARP_SOUND_RING`, 0: the title's 4; the instruction at title+0x1e7f5bd, from which every size of the ring
  comes). The sound comes 21 ms later.
- **Seen at work** in c3ch3run2-8: no silent period in some 113,000 (`out_silent_all=0` in each), the least left in the ring 8.0 ms. With 4
  blocks c3ch3run8 would have had 51 silent ones in its 2.5 minutes, one every 3 s: the crackling now and then. Nobody has listened yet.
- Before that, and still on: the audio thread mixes itself instead of a job worker, the title's own other way (`LARP_MIX_OWN=0`: a
  worker, `alternate:<s>`: by turns); our XMA decoder is time-critical (`LARP_XMA_FIRST=0`: normal); the cut `opus` is off
  ([bv-ports.md](bv-ports.md)): the longest packet of a window 1.08 -> 0.28 ms (medians, the play and c3ch3run1). Whether the
  first two help is not shown (the longest mixes are up to 19.7 ms with both on).
- Line `c3ch3 sound`: `out_periods` the device asked for (about 500 in 5 s, or the counter is on the wrong path again), `out_silent` of them
  silent (must be 0; else a WARN), `out_silent_title` those that would have been with 4 blocks (above 0: the fault was there and the ring
  took it), `out_left_ms` the least left in the ring; `mix_top_us` the longest mix, `mix_top_off_us` how much of it its thread did not run
  (near the whole: put aside or waiting; near 0: work).

## The short freezes: first draws of new effects

- Measured in the play: seven frames of 303 to 1,108 ms from 13:11 to 14:31 UTC, each the first draw of pipeline sets the driver had no
  code for (chapter 3's new effects). The pass that makes them ahead (C3OPEN, [pipelines.md](pipelines.md)) was still at it: it ended at
  14:30:26 with 9,406 sets, 3,848 of them compiled.
- Nothing to change: the next start finds all of them made. c3ch3run2, on a copy of that cache: 9,344 sets loaded, none compiled, done 80.7 s
  after the start, the longest wait at a first draw 2 ms.

## The stop of 18.5 s: the whole PC, not the game

- Measured: every thread of ours stood from 17:01:45.6 to 17:02:04.1. At 17:02:04.0 Windows wrote 16 events 3 to its log
  `Microsoft-Windows-Kernel-CPU-Starvation/Operational`: 1,174 ticks (18.3 s) at raised interrupt level, on this PC of 16
  processors. The play `c3nort72play` has the same gap (18.6 s, to 23:02:27 on 2026-12-13) with the same events.
- 1,174 ticks are 18.33 s in all thirteen moments of that log: the length at which Windows' own watchdog for raised interrupt level takes
  its profile (from general knowledge, not measured here). So the figure says how long Windows waited, not what held the processors.
- The log has eleven such moments from before this repository's first commit (nine in February 2025, two in January and April 2026).
  So larp is not needed for one; whether it makes them likelier is not known, nor which driver holds the processors.
- Nothing of ours to fix is known. `stall.rs` now says `stood still: no thread of this process ran for ...` (WARN) with what the
  PC's processors did meanwhile, so the next one is told from a stall of the game at once.

## Open: a structure of the ray tracing without a record

- In the play, 13:24:40 UTC: "a structure's host size is larger than the range the title gave it", eight times in 0.3 s (the line stops at
  eight), all for one structure (at 0x23b2b5ee00, 4,137,216 bytes in 2,746,368), all "an update with no structure, a full build". From then on
  it was missing from reflections and shadows (inferred; nobody reported it).
- Read from the code: an update that finds no record becomes a full build, which does not fit a compacted range, so one lost record stays
  lost. What ended the record nothing said, and no run has shown it again, so nothing is fixed. The line now ends with `before=`: whether a
  record stands, or what ended it, how long ago, and a copy's source (`rt.rs` `lost`).
