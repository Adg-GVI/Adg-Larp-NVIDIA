# History: upstream merges and other trees

Newest first. One entry per item. Grep before trying something.

## 2026-12-30 C3EHOOK: EngineHook 3.2 read, its parts behind cuts, on by default
- Taken: indices kept with their structure, prebuilt structures by their header, sixteen guards, four script faults, the save store's rules, the
  camera's whole turn. Ours, found on the way: `rttops`, `rtsame`, `grouponce`, which has nearly all of the gain (c3ehook2-3).
- Refused after a second reading: far trees by turns with the title's mode 0 (the next update reads another structure's inputs), the record
  region sent by its changes (single announcements would be lost), positions left out for the sun's trees (`held_read`).
- Its 190 GB of converted archives were not taken: calculated 0.1 to 0.3 ms here. See topics/enginehook-ports.md.
- Three faults of our tools on the way: with `LARP_SIXTY` each line took back the cuts changed live; `runlog.py windows` set two spots' places
  against each other; the live tool read `dlss rr` as `dlss`, and its undo put that.

## 2026-12-06 C3BENCH: the bench flight on core 3; real world by default (the user)
- The Z-ROX trainer is linked by larp (`apps/larp/src/zrox.rs`, only for `VICTORY_ZROX=1` or a
  bench), `larp-gpu/src/benchrun.rs` times the title's frames (plus swap chain presents per frame
  and window in front), `larp-hle/src/bench.rs` holds input, auto-start, window front, crash
  dialog off, and the F10 menu's Benchmark page.
- `VICTORY_BENCH_WORLD` real (the default, the user: "like in real world") resets the density
  caps to the game's 1.0 and clears nothing; clean is the old plan. Runs before this are clean.
- Scripts: Build-Core3, Run-Core3, Run-Bench `-Core 3 -World`; runlog reads larp's lines.
  Built and tested on the card, not yet run in the game.

## 2026-12-06 larp imported as core 3; rule #1 narrowed (the user)
- larp (a VIctory fork, GPL-3.0; zips from its author: src.zip, then src (1).zip with the NVIDIA
  shader heap profile that ended its device losses) is in `core3/`; branch `larp-upstream` holds
  one commit per zip (fb7ab1f, 4ba69d9), read in by 577ac92.
- Rule #1 now forbids only the dump's files and their bytes; decompiled title code is allowed
  (larp's replacement shaders start from decompiled translations). policy.rs: `CORE3_*` (4f97980).
- Building an extracted zip: set its files' times to now first, or cargo keeps stale crates
  (the zip's 2026-12-05 times are older than the last build).

## 2026-11-30 Whiplash features tried (wl1, wl2): no gain, deleted
- Ported behind switches: `VICTORY_BUFFERS_AHEAD`, `VICTORY_ASYNC_PSO_SAVE`, `VICTORY_EARLY_DEPTH`,
  their ambient stand-in. No gain (CPU-bound frame); deleted at the user's word. See
  topics/upstream.md "Whiplash".

## 2026-11-27 Upstream merge (codec-d/cool_fox)
- Three-way merge (base = cool_fox zip, ours, upstream); CRLF normalised to LF first (`*.cmd`,
  `*.ps1` stay CRLF). 57 files took upstream, 17 new, 21 merged. Rule from the user: on a real
  conflict upstream wins. Backup and `merge-report.txt` in `backup\pre-upstream-merge-20261127\`.
- In: precompiled pipelines (0x1c8, 0x218, 0x1b8), the cache keyed by `TRANSLATOR_VERSION`
  (`VICTORY_SHADER_FRESH`, `VICTORY_SHADER_KEY=source`), `VICTORY_PROBLEMS`, `VICTORY_FAULTS[_ALL]`,
  `VICTORY_SKIP_MOVIES`, `VICTORY_CAMERA_LOG`/`_PLAYER_LOG`, `VICTORY_HELD_CENSUS`, renderer ports
  (`VICTORY_PORT_CONSTANTS`/`_DESCRIPTORS`, off), `VICTORY_TABLED_TEXTURES=1`.
- Lost: `VICTORY_NATIVE_COMPUTE*`/`_PATCH` (our FSPX path for 0x218), `VICTORY_UNKNOWN_PIPELINE_DUMP`,
  `VICTORY_TRANSLATOR_PIN`/`VICTORY_RETRANSLATE`, the per-128-frame fault window (restored 12-01).
- Black boxes on characters (in pure upstream too) fixed the same evening (history/picture.md).
