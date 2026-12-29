# Z-ROX mod menu

The Z-ROX trainer's menu inside the game: player, character, vehicles, weapons, money and police, teleport, world,
camera. Its source is `game/` (Z-ROX plus5 and what we changed, GPL-3.0-or-later, `game/LICENSE`, `game/README.md`); the
build script builds it for the game, and larp links it into the game's program at each start, in memory.

- **Switch**: F10, Addons, Z-ROX mod menu; `addon_zrox` in `settings.ini`; `VICTORY_ZROX=1` or `0` for one run. Off
  unless chosen. It counts from the next start.
- **Open**: F4 (another key: F10, Addons, Z-ROX, "Opens with"), the Xbox button, or RB + D-pad left. Its hotkeys are off until set in its own Settings, Key bindings.
- **Settings**: `zrox.toml` here is linked in; a `zrox.toml` beside the game's executable wins over it. The trainer looks for
  music in the game's `mods\zrox-trainer\music`: that folder is its own, not larp's.
- **Building**: `VICTORY_ZROX_DLL=<path>` takes a trainer built elsewhere, `VICTORY_ZROX_BUILD=0` builds none.
- **Docs**: `docs/topics/trainer.md`, `docs/topics/zrox.md`, `docs/topics/zrox-mods.md`. Host tests:
  `cargo test --manifest-path Addons/zrox/game/Cargo.toml`.
- **Credits**: KLVS and Z-ROX.
