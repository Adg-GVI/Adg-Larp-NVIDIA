# Benchmark

The same flight through ten places of the game in every run, each frame timed, to compare two versions or two settings.

- **Switch**: F10, Addons, Benchmark; `addon_benchmark` in `settings.ini`. On unless chosen; off, nothing of it is put into
  the game. `VICTORY_BENCH` or `VICTORY_AUTOSTART=1` at launch put it in whatever the switch says.
- **Run**: the first row of its page; the rows under it pick the places, the parts of the flight, how often, the world, the
  hour and the weather. Esc in the game's window stops it.
- **By script**: `probes\Run-Bench.ps1`; `VICTORY_BENCH=<plan>` at launch, with `VICTORY_BENCH_WORLD`, `_CLOCK`, `_WEATHER`,
  `_OUT`, `_EXIT`.
- **Results**: `bench\bench-<time>-segments.csv` and `-frames.csv` beside `settings.ini`, or where `VICTORY_BENCH_OUT` says.
- **Docs**: `docs/topics/benchmark.md`, `docs/topics/benchmark-flight.md`. The timing is `larp-gpu` `benchrun.rs`.
- **Credits**: KLVS and Z-ROX found the game's functions it calls.
