# The title's own processor time

What the title's own code costs, which of its functions larp stands in for, and how its numbers and code bytes are tried within one run.
larp's own part and what sets the frame: [core3-cpu.md](core3-cpu.md).

## Darner's replaced functions

Darner (`darner-pc` `render/hooks.rs`, GPL-3.0) takes over or listens to some 85 functions of the title's renderer. All were read against ours
(2026-12-26), 90 places with its ray tracing and patched calls. Times are of c4prof1 (recording threads, a frame), so of one spot.

| What | Functions (title+) | Here |
|---|---|---|
| Draws and dispatches, 16 | bfa70, 274750, 248ce00, 555e640, 248d000, 248d350, 4e33e10, 248d1b0, 248d500, 555e800, 56a20, 248ca90, 248cbe0, 13e340, 94360, 248cd20 | their own code is 0.5 ms. Every one of them goes through four flushes, so those are where larp steps in: 32130, and 248c2a0 and 248c6b0 for compute ([core3-cpu.md](core3-cpu.md) "Root arguments at once"); all three measured: no gain on 16 threads. The rest of 32520 is less than any of them and is not built |
| A list for each group of draws | 50403a0 | in ([core3-cpu.md](core3-cpu.md) "Fewer, longer lists") |
| Tables, views, constants written | 4ecc830, 4fd2b50, 4fd2c60, 4fd2bf0, 4e31bb0, 4fb0580, 4e4b670, 35a3b80, 4e8abe0 | in, by other means ([core3-cpu.md](core3-cpu.md) "Tables read in place", [bv-ports.md](bv-ports.md)) |
| Memory made, freed, turned over | 6dc20, 4fafdb0, 26784b0, 2678250 | in |
| First uses, edited vertices | 4dbd700, 9b1cc0, f833e0, 3361680 | in |
| Labels, waits, cache flushes | 6c6630, 4ed4670, 2484ad0, 7d2150, 248ffd0, 248ff40, 1560960 | in |
| Ray tracing | 2490110, 24908f0, 2490a20, fe4e50, bd96a0, ea6c60, 75440, bfafb0, 5b1a6e0, bfaea0, 55aceb0, and two patched calls | in |
| A video's planes written back | 532f140 | not in: worth something only while a video plays, and not measured with one. `apps/larp` `hooks.rs` `video_planes` detours the entry, so only bytes inside it may change |
| The frame's transient memory in the card's | 247ac20 | not in: larp still reads the records there, which would be slow; the last step, at most 2.35 ms |
| Lists that hold only barriers between segments | 2474f80 | the barriers have to stay; the lists of their own do not. Not built |
| Barrier flushes | 4e34020, 320e0, 4da61a0, 4da61b0 | not wanted: 3.0 ms, of which the driver and the runtime take 2.4 for barriers that are needed |
| Copies, clears, queries, shading rate, frame end, counts | 4f4210, 979650, 50a5eb0, 4f55040, 2482ae0, 2484330, 57130, 570c0, 248c140, 248c1b0, 248c230, 24846d0, 302810, 4fb0a90, 49b0, 291a00 | not wanted: next to no time in them |
| What Darner's memory needs of itself | 2490da0, 2492130, f9f00, 5c5ff00, cc8170, 4e319c0, 4ee17bd | not wanted: larp's constants need no 256 bytes in tables |
| Its own lists' ends and starts | 57300, 4da9fc0, 94460, 4fb3b70, 188430, 2474a90 | not wanted: larp records into the title's lists |

- **Why Darner's draws are cheaper** (from its code): it takes each word from the object bound in the title's context, writes it once into
  the card's memory and keeps the table until it changes. larp let the title copy records of 32 bytes and read them back. The words are
  now written once here too; the title's copy is still made.

## Trying the title's numbers

`LARP_TITLE_TUNE` (`larp-gpu` `titletune.rs`, whose text has the form) writes numbers or code bytes of the title from the first present on, or
with `passes:` a state for each pass of a benchmark in turn, so that one run compares them. An address that no state in force names has the
title's own value again. Each change is a line `title tune: state N`.

- `python probes\tunepairs.py <tag>` sets each odd pass against the even one after it: frames, and the times of the title's calls.
- Code bytes: 1 to 8 within one aligned 8, at a place no hook of ours stands on (`apps/larp` `hooks.rs`, `larp-hle`).

## What the drawn list is for

`LARP_DRAWN_KINDS=1` (`larp-hle` `drawnlist.rs`) counts the records of the title's list of drawn entities by what sees them (the picture, a
shadow, the ray-tracing scene, another view) and by kind. A record's word at +0x10 is a byte and above it a bit for each view; the title
keeps which bits are whose. It is a test's count, off in play.
