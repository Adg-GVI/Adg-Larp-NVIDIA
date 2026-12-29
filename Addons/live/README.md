# Live line

A program on this PC sees the running game's pictures and state, holds a pad and has the mod menu do things in the world, all
at the game's own rate: for finding a fault at the very spot where it shows.

**In dev builds alone** (`probes\Build.ps1 -Dev`; feature `dev` of `apps/larp`): a release has neither this add-on nor any of its hooks.

- **Switch**: F10, Addons, Live line; `addon_live` in `settings.ini`. Off unless chosen. `LARP_LIVE=<info file>` at launch puts
  it in whatever the switch says; `probes\Run.ps1 -Live` does it for a run. With it the game ends after `LARP_LIVE_IDLE` seconds
  without a request (600; 0 never).
- **The program**: `probes\live.py` (`start`, `wait`, `run`, `do`, `state`, `stop`, or `--mcp`).
- **Who can use it**: programs on this PC alone, with the key in the info file (`Work\live\run-<tag>.json`; switched on in
  F10, `live\live.json` in the data folder), new at each start.
- **The world**: the commands need the mod menu (`addon_zrox`); the pictures, the figures and the pad do not.
- **Docs**: `docs/topics/live.md`. The pictures are `larp-gpu` `livefeed.rs`.
