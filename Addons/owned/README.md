# What you own: Ultimate Edition, Vintage Vice City Pack, GTA+

Three switches for what the player has on their own console account. The game then gives what they hold, by its own code.

- **Switches**: F10, Addons, "What you own"; `addon_ultimate_edition`, `addon_vintage_vice_city`, `addon_gta_plus` in
  `settings.ini`. All off until the player switches them on. Only for what they bought, and GTA+ only while it runs.
- **At once**: a switch counts while the game runs; the row says when the game has it. If the game does not follow within ten
  seconds the row says that it counts at the next start at the latest.
- **For one run**: `LARP_ULTIMATE_EDITION`, `LARP_VINTAGE_VICE_CITY`, `LARP_GTA_PLUS` (`0` or `1`).
- **Before there were switches** the first start asked and wrote `owned_addons`; those answers carry over.
- Switched off, the game gives no more of it; what the pack put into a save is taken out, and comes back when it is switched on again. Nothing is sent to any service.
- **Docs**: `docs/topics/ultimate.md`.
