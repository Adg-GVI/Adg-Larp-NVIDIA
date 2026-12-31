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

- The way of the sound (the title's code): the audio thread (`FUN_141e95040`) goes round. Where the ring of 4 blocks (21 ms) has room it mixes a
  block of 256 samples (5.3 ms) and then sleeps 4.33 ms less what the mix took, cut to whole milliseconds, however empty the ring is; where there
  is no room it sleeps 1 ms. The output thread (`FUN_1443adc40`) waits for the device (`ISpatialAudioClient`) and copies its period (480 samples
  if it is 10 ms) from the ring (`FUN_1443adf30`). If no more than those wait there it copies nothing: a period of silence, a crackle. The title's
  XAudio2 hand-over (`FUN_1443ae5a0`) gives 0 bytes: dead code.
- So with 4 blocks one mix of about 10 ms can be enough, and a ring that ran low fills slowly: 1.1 to 1.3 blocks mixed for each played (a model of
  those rules). With 8 blocks at least 28 ms are left after a copy, with 12 at least 49, as long as the thread comes round.
- Measured in c3ch3run1, the mix on the audio thread: 3.1 ms on average, 40 of some 19,600 over 5.3 ms, the longest of four windows
  10.7, 12.8, 14.8 and 19.2 ms. In the play one Opus packet took 5 to 20 ms in 63 windows of 5 s.
- **The ring now has 8 blocks** (`LARP_SOUND_RING`, 0: the title's 4; the instruction at title+0x1e7f5bd, from which every size of the ring
  comes). The sound comes 21 ms later.
- **Seen at work** in c3ch3run2-8: no silent period in some 113,000 (`out_silent_all=0` in each), the least left in the ring 8.0 ms. The number of
  crackles the title's 4 blocks would have had in those runs was counted 2 to 5 times too high until 2026-12-30.
- Before that, and still on: the audio thread mixes itself instead of a job worker, the title's own other way (`LARP_MIX_OWN=0`: a
  worker, `alternate:<s>`: by turns); our XMA decoder is time-critical (`LARP_XMA_FIRST=0`: normal); the cut `opus` is off
  ([bv-ports.md](bv-ports.md)): the longest packet of a window 1.08 -> 0.28 ms (medians, the play and c3ch3run1). Whether the
  first two help is not shown (the longest mixes are up to 19.7 ms with both on).

### What stops the mixer (C3HUNT): in runs with the live line, its own pictures

- **Measured (the logs of all runs with 8 blocks, their first minute left out):** a click is left about once in 50 minutes of live runs: 32 windows of
  5 s with silence among 28,522. In 13 of them the audio thread alone came late, in 7 our decoder as well, in 6 every time-critical thread stood
  (30 to 125 ms), in 6 mixes were slow. The stops fall into a mix as often as the mixes' share of the time says: they have nothing to do with
  the mixing. In 223 more live windows, about one in 7 minutes, the output thread itself missed 2 to 11 of the device's periods, which nothing
  counted. That a missed one is heard is inferred.
- **What stopped them** (c3hunt25, with Windows' own trace of the interrupts beside it, `probes\drivertrace.ps1`): the tool that watched. A still of up to 18 MB went to `live.py` in one write
  over the loopback socket, and Windows hands that on in the network stack's put-off work (`tcpip.sys`), on one processor and in one call: up to 75 ms, 44, 37 and 18 of them over 5 ms in 8.5 s
  (with a receive window of 64 KB 12, 10 and 6, up to 63 ms still; of 256 KB 78 and 40). At rest, 30 s, 2.4 ms at most and none over 5.
  The run's log has ten `c3ch3 stood ... why=all` of 26 to 62 ms, those of the traced seconds among them, one processor at put-off work for as long: the timers that processor serves wait, and
  every timed sleep of the process ends late.
  Now such answers lie in shared memory ([live.md](live.md) "The line"), and nothing of them goes over the socket.
- Inferred: c3hunt24's three such stops (35, 43 and 53 ms, processor 8 at interrupts for 31, 47 and 47 ms), and most of the 223 windows above, were the same; none of them was
  traced. Without the live line: c3hunt26, a release exe, 4.7 minutes, no such stop, no silence and one period missed. Too short to say that a play has none; its log tells (`out_missed`,
  `stood`), as these counters are in every build.
- How it was seen: the whole way round is kept by `soundloop.rs`, and in dev builds a watch (`soundwatch.rs`, `LARP_SOUND_WATCH=0`: none), time-critical itself, asks Windows what a thread is
  at while it stands. One more stop of c3hunt24 was a mix of 14 ms that worked all the while, and heard by nobody. The ring of 8 blocks held each time there (`out_silent=0`), and all but once
  in c3hunt25; the device's own periods are lost all the same, as its thread stands too, and no ring of ours mends that.
- **Three remedies, by turns in a running game** (each acts, c3hunt24: 45 ms left for 23, 962 mixes without a sleep, 519 wakings in 5 s; none is shown to help) (`g.trial(...)`, [live.md](live.md); only a run with a trial has them, else the title's loop is as it was):
  - `soundring=<4..12>`: the blocks the ring may hold (with a trial it is made for 12). 12: the sound comes 43 ms later than the title's own, 21 more than now.
    The model: silent from stops of some 50 ms on, not of 30.
  - `soundfill=1`: no sleep after a mix, so that an emptied ring is full again at once. It shortens the time at risk and cures no long stop.
  - `soundwake=1`: the output sets an event after each copy, and the thread's sleep ends with it: a timer that comes late no longer matters.
- `python probes\runlog.py sound <tag>`: all of it by the switches' state, each stop with its reason, warnings and checks.
- The sound's two threads sleep in `ch3fix.rs` `sound_sleep`, not in the sixty line's timing, whose lock threads of less priority hold.

### The lines

- `c3ch3 sound`, every 5 s: `out_periods` the device asked for (about 500, or the counter is on the wrong path again), `out_silent` of them silent (must be
  0; else a WARN with the time before it as mix, sleep asked for, asleep past that, and the rest), `out_silent_title` those a ring of 4 blocks beside ours
  would have had, `out_low` those that found under 31 ms, `out_left_ms` the least left after a copy (at 10 ms or less the next period would have been
  silent), `out_missed` the periods asked for while the output thread stood, `out_gap_top_us` its longest time between two.
- `out_anew` / `out_anew_asked`: streams the title made anew because its own wait for the device ended (four in c3live10, some 160 ms without sound each), and
  because its code asked for one. 290 of 300 runs make one 38 to 100 s in (of the second kind, by the code), so a run's first is no WARN; every later one of the
  first kind is. `out_away_ms` how long there was none, `out_drained_blocks` what was mixed and never played.
- `loop_*`: the audio thread's turns: mix, sleep asked for and taken, the rest; `loops_long` turns of 20 ms and more, `sleeps_late` sleeps 10 ms over;
  `sleep_over_top_us`, `wake_to_mix_top_us` the longest; `mix_top_us` the longest mix, `mix_top_off_us` how much of it its thread did not run
  (near the whole: put aside or waiting; near 0: work); `filled`, `woken`, `woken_late` the remedies at work; `xma_dry` rings of our decoder that stood empty
  for longer than a mix lasts.
- `stood`: `mixer`, `output`, `away` (no stream), joined by `+`. `check`: `periods` + missed against the asks' time, `blocks` mixed against played and thrown away,
  `loop` the turns against the window.
- `c3ch3 watch` (dev builds): its own late wakings (`late`: the whole process or PC stood), the two threads' stops, all by reason; `c3ch3 stood` one stop each: `why=no_processor`
  (ready and not run), `timer`, `waits` (a lock or an event: with the stack), `suspended` (our own samplers), `page`, `runs` (work, or an interrupt on top), and what the processors did meanwhile: `most_interrupts` the one with the most time at interrupts, `deferred` its share of
  that in the work drivers put off to after the interrupt itself.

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
