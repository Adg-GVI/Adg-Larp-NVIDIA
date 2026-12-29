# Keep the radio station

The game gives every vehicle a radio of its own, on a station of chance. With this on, the station the player picked last
plays in every vehicle they drive next: after a walk too, and in the first one of the next session. Radio off is kept alike.

- **Switch**: F10, Addons, "Keep the radio station"; `addon_keep_station` in `settings.ini`. On until the player switches it
  off. It counts at once: switched off while playing, nothing more is asked of the game.
- **Left alone**: a vehicle whose station a mission has set, taxis and the passenger's seat, vehicles without a radio.
- **For one run**: `LARP_KEEP_STATION` (`0` or `1`). For a test run `LARP_KEEP_STATION_ALTERNATE=1` leaves every second
  vehicle that would get the station as the game has it, and says so in the log.
- **What it keeps**: `keep-station.ini` beside `settings.ini`: the station last picked, and whether the radio was on.
- **Docs**: `docs/topics/keep-station.md`.
