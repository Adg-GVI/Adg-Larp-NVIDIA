# Z-ROX mods: writing one, the game API, the interface plan

A Z-ROX mod is a small `no_std` Rust crate that registers **actions** (named closures with a
default hotkey); Z-ROX runs them inside the game's cheat-input handler, which it hooks. How the
linking, the hook and updates work: [zrox.md](zrox.md). Start from `mods/examples/trainer`; the
examples under `mods/examples/` show each area (named below). The SDK's doc comments in
`Addons/zrox/game/crates/zrox` are the full reference; this file is the map.

## The crate

- `Cargo.toml`: its own `[workspace]`, `crate-type = ["cdylib"]`, `zrox = { path = ".../Addons/zrox/game/crates/zrox" }`,
  `panic = "abort"` in both profiles; release `opt-level = "s"`, `lto`, `codegen-units = 1`, `strip`. (code zrox)
- `.cargo/config.toml` (copy from the example): target `x86_64-pc-windows-msvc`, linker `rust-lld`,
  link args `/NOENTRY`, `/NODEFAULTLIB`, `/DYNAMICBASE`. (code zrox)
- `src/lib.rs`: `#![no_std]`, `zrox::register!(register);`, `fn register(m: &mut Mod)`. `alloc` works
  (`extern crate alloc;`), backed by the game's heap. (code zrox)
- Build `cargo build --release` (or `./build.sh <mod>`), copy the DLL into `<game>/mods/` (optional
  `<name>.toml` beside it). Next start links every DLL there in file-name order and chains them;
  with none, the built-in trainer is linked. By hand: `zrox-patch game_scarlett_master.exe -o
  game_modded.exe --mod <dll>`. `zrox mods` lists the folder. (unverified)
- **Hot reload while working:** a `hotreload` folder beside the game, start with `zrox.exe`, copy
  each build there; it replaces the running copy within a second (`Mod::on_unload` cleans up). (unverified)

## Actions, timers, errors

- `m.action(name, Key::F5, |g| ...)`, `Chord::new(Key::K).ctrl().shift()`, `m.unbound_action(..)`.
  Names: lower-case letters, digits, `_`. **Never bind `Key::F1`**: VIctory's settings overlay takes
  it. Closures are `FnMut`, run on one thread in the hook, return `zrox::Result<()>` (errors logged
  with the action's name); a panic ends the game process. No continuous callback: everything
  starts from an action, a timer or `Mod::on_start`. (code zrox)
- Timers: `g.after(ms, f)`, `g.every(ms, f)` (until `Flow::Stop`), `g.when(timeout, cond, f)`,
  `g.sequence(name).then(..).wait(ms).until(ms, cond).start()`, `g.cancel(id)`. They fire on the
  first hook call at or after their time (late by up to a few hundred ms, never early).
  `Mod::author`/`description`/`url` describe the mod (`Game::mod_info`). (code zrox)
- `zrox::Error`: `NotInGame`, `EntityGone`, `UnknownModel`, `WrongModelKind`, `ModelStreaming`,
  `ModelNotLoaded`, `UnknownWeapon`, `NoInventory`, `NotFound`, `InvalidArgument(_)`, `Refused(_)`,
  `Unsupported(_)`, `Busy`. `ModelStreaming` returned from an action reruns it on later calls until
  the model is in or `zrox.model_wait_ms` (5000) passed (then `ModelNotLoaded`). (code zrox)

## The game API (`g: &Game`, lent to one action call)

Handles borrow from `g`, re-check their entity (`EntityGone`), and cannot outlive the action.
Headings are radians (0 north, counter-clockwise); `Vec3` x east, y north, z up, metres.

| Area | Calls (all on `g` unless named) | Example mod |
|---|---|---|
| Player, spawning | `player()`, `spawn_vehicle/ped/object(model, at, heading)`, `spawn_object_on_ground`, `request_model`/`is_model_loaded`/`release_model`, `request_asset`/`is_asset_loaded`/`release_asset`/`assets(kind)` (`Asset::anim_dict`, `particle_asset`, `texture_dict_hash`), `spawn_vehicle_cheat` (counts as a cheat; the game sometimes went down within 30 s: prefer `spawn_vehicle`), `ped_models()`, `object_models()`, `vehicle_models()`, `find_vehicle_models(text)`, `weapons()` | trainer (unverified) |
| Streaming, cutscenes | `set_streaming_focus(Some(at), ms)` (experimental, ≤ 5 s; far focus may stall), `focus_on(&e)`, `is_focus_overridden()`, `request_collision_at`, `cutscene_active()`, `cutscenes()`, `skip_cutscene()` | cutscene-skip (code zrox) |
| Entities | `Entity`: `kind()`, `is_alive()`, `position/heading/rotation/basis`, `set_position/set_heading`, `velocity/speed/set_velocity`, `health()`, `is_ambient()`, `delete()`, `handle()` (16-byte `ScriptHandle`) and `g.entity_from_handle`, `as_ped/as_vehicle/as_object`, `is_pickup`, `address()`, `interior` | (code zrox) |
| World queries | `peds/vehicles/objects/pickups/entities(kind)`, `nearby_*(r)`, `closest_*(r)`, `entities_near(kind, c, r)`, `peds_near`, `objects_near`, `nearest_vehicle`, `pool_stats()` | (code zrox) |
| Physics, effects | `raycast(from, to, Hits::.., ignore)`, `water_height(at)`, `activate_physics`, `apply_force(Force::Impulse, ..)`, `set_alpha` (≤ 96 entities), `play_particle_effect[_on]`, `start_looped_effect[_on]` and its colour/alpha/scale/offsets/evolution/stop/remove | (code zrox) |
| Peds | `teleport`, `model`, `vehicle`, `health/max_health/set_*`, `death_state/damage/kill/resurrect`, `set_proof(DamageType::..)`, `set_damage_multiplier`, `set_can_ragdoll`, `config_flag(n)` (0-1115, unnamed), `set_combat_attribute`, `set_accuracy`, `put_in_vehicle(&v, seat)`; `set_player_model`, `restore_player_model`, `switch_player_to(&ped)` | (code zrox) |
| Player | `give_weapon`, `enter(&v)`, `teleport_to_waypoint`, `teleport_to_ground(x, y)`, `wanted_level/set_wanted_level/clear_wanted_level`, `set_ignored_by_police`, `never_wanted(on)`, `max_wanted_level/set_max_wanted_level` (0-6) | (unverified) |
| Vehicles | seats (`Seat::Driver`, `occupant`, `occupants`, `is_seat_free`), `set_power_percent`, `set_dirt`, doors, `set_engine_on`, `set_tint`, `parts()`, custom items, tyres (`burst_tyre`, `fix_tyre`, `set_tyres_can_burst`) | (unverified) |
| Tasks and AI | `go_to`, `go_to_entity`, `follow`, `wander`, `stand_still`, `turn_to`, `face`, `flee_from[_point]`, `fight`, `fight_nearby`, `enter_vehicle`, `leave_vehicle`, `drive_to`, `cruise`, `clear_tasks`, `task_of(TaskKind)`; a `Task`'s `status(g)`; `g.task_sequence(&ped)`; relationship groups (`set_relationship[_both]`; no new groups); `g.squad(&leader)` | bodyguard (code zrox) |
| Weapons, items | `weapon_in_hand`, `has_weapon`, `select/holster/drop/remove_weapon`, `ammo/set_ammo/clip/set_clip/fill_clip`, `set_weapon_slot_limit(false)`; `give_item(Item::BODY_ARMOR, n)`, `item_count`, `remove_item`, `set_item_count`, `items()`, `g.item_info` (transactions land a moment later) | loadouts, unlimited-carry (code zrox) |
| UI text, blips | `notify`, `help_text[_until_cleared]`, `subtitle`, `big_message`, `add_blip`, `add_radius_blip`, `add_blip_on_vehicle/ped`, `set_blip_name/style/type` (`BlipType::named("BLIP_STYLE_..")`), `set_waypoint`, `text(label)`, `replace_text` (not longer), `ask_text(title, initial, f)` | marker (code zrox) |
| Scaleform | `load_movie(bytes)` (uncompressed `GFX`/`FWS`), `request_movie[_hash]`, `movie.ready/show/hide/call/get/set/release`, `game_movies()`, `hide_game_movie`, `game_movie_get/set` | hud_widgets (code zrox) |
| World | `clock/set_clock/advance_clock`, `date/set_date`, `set_minute_length`, `freeze_clock`, `weather_types/set_weather/blend_weather/weather_state`, `hold_rain/held_rain/rain_state` (the rain that falls, C3HUNT), `set_rain_level` (how wet the ground is: [rain.md](rain.md)), `set_snow_level`, `lightning_flash`, `set_traffic_density`, `set_slow_motion`, timecycle modifiers, `add_explosion`, `interior_by_name`, `set_entity_set`, `clear_area(r)`; fires (`start_fire`, `fires()`, `extinguish_*`; 32 slots) | (code zrox) |
| Sound, clothes, stats | `audio::play_frontend`, radio stations; `appearance::Outfit` (`of`, `add`, `apply`, `release`); `stats::Stat`, `stats::autosave` (sounds in the world not supported) | outfit-editor (code zrox) |
| Cameras | `gameplay_camera()`, `rendered_camera()`, `create_camera`, `render_cameras`, `move_camera(.., Ease::..)`, `blend_cameras`, `attach_to`, `point_at`, `shake` | photo-mode (code zrox) |
| Files, textures | `load_data_bytes(DataFileKind::TimecycleModifiers, ..)`, `mount_game_folder("mymod:/", ..)`, `load_data_file`, `unload_data_file`, `file_exists`; `texture_dict`, `create_texture`, `replace_texture`, `show_image` | filters, billboard (code zrox) |
| Commands, scripts | `zrox::commands::*` (verified per build); `unsafe g.call(&COMMAND, ..)`, `g.call_by_hash(..)`; `scripts()`, `script(hash)`, statics `read_u32/write_f32`, `script.run_as(|| ..)` (never block inside) | stopwatch (code zrox) |
| Controls | `zrox::controls` `pressed/just_pressed/value`, `control!("INPUT_JUMP")`, `controls::disable` (one input update only) | (code zrox) |

## Timecycle modifiers (verified GTA VI tags, from `common.rpf`)

- Format: `<timecycle_modifier_data version="1.000000">`, `<modifier name=.. groupApplyTag="final"
  (or "animpostfx") localApplyIndex="0" userFlags="0">`, children `<tag>value 0.000000</tag>`.
  Unknown tags are ignored silently: **do not guess GTA V names** (`postfx_vignetting_intensity`,
  `postfx_dof_blur_near/mid/far` do not exist). Only timecycle modifiers load after start. (unverified)
- Vignette: `postfx_vignette_intensity` (0 disables), `_inner_radius`, `_outer_radius`,
  `_axis_scale_x/y`, `_tint_r/g/b`, `_bloom_intensity`. (unverified)
- Depth of field (a physical lens, no enable flag): `postfx_dof_fnumber` (default 8; 64 to suppress),
  `_focal_length`, `_focus_distance[_bias]`, `postfx_dof_override_fnumber_blend` (1 to override),
  `_override_focal_length_blend`, `_override_focus_distance_blend`, `postfx_dof_max_plane_coc` (0),
  `_max_plane_start_dist` (0), `_max_plane_end_dist` (10000), `postfx_ptfx_dof` (0). (unverified)
- Exposure: `postfx_exposure` (EV shift), `_tweak`, `_min`, `_max`, `postfx_contrast_amount`,
  `postfx_local_exposure_dt_contrast`, `postfx_local_exposure_enabled`. Colour:
  `postfx_desaturation` (1 grey), `postfx_vibrancy_amount`, `postfx_color_grading_enabled`,
  `postfx_white_balance_dst_color_temp`. Bloom and flares: `postfx_intensity_bloom`,
  `postfx_lens_flares_intensity`. Grain: `postfx_noise`, `postfx_noise_size`. Chromatic
  aberration: `chrom_aberration_coeff[2]`. Distortion: `lens_dist_coeff`, `lens_dist_cube_coeff`.
  Motion blur: `postfx_motionblurlength`, `postfx_motionblur_strength_scale` (0 disables). (unverified)

## Settings, storage, events, the console

- Settings: `mods/<name>.toml` (embedded at patch time) and `zrox.toml` beside the game (overrides).
  `[zrox]` `log_file`, `model_wait_ms`, `enabled`, `profile_ms`, `profile_actions`; `[keys]` one line
  per action (key, chord or `"none"`; modifiers must match exactly); `[mod]` free-form, read while
  registering (`m.setting_u64/bool/setting`), and while running through `g.settings()` (`get_f32`,
  `set`, `set_vec3`, `keys`, `sections`, `save()` to `mods\<package>\settings.toml`). Key names:
  `A`-`Z`, `0`-`9`, `F1`-`F12`, `Numpad*`, navigation keys, `Ctrl`/`Shift`/`Alt`. Problems are
  reported in `zrox.log` at start. (code zrox)
- Storage: `g.store()` (`store.txt` in `mods\<package>\`, saved ~1 s after a change; `get_i64`,
  `set`, `set_vec3`, `with_prefix`, `remove`, `save`); files `read_mod_file`, `read_mod_text`,
  `write_mod_file` (temp then swap), `delete_mod_file`, `mod_files`; `..`, drives, absolute paths
  refused. Example: teleports. (code zrox) A scripted run (`zrox::host::scripted()`: `VICTORY_BENCH` or
  `VICTORY_PROBE_VIEW`) does not save it, and the trainer does not put its saved switches back there: flights ran
  at the player's frozen noon, and left their outfits in the player's file (C3SHAD).
- Events (Z-ROX compares state itself: the player every 100 ms, asked-for pools every 250 ms):
  `m.on_game_event` (`PlayerDied`, `EnteredVehicle`, `ZoneEntered`, model, weapon, wanted level,
  interior, waypoint), `m.zone(name, Zone::circle(..))`, `m.on_entity_created/removed(kind, ..)`;
  `g.watch_game_events(false)`, `g.watch_entities(false)`. (code zrox)
- Between mods (the bus, [zrox.md](zrox.md)): `m.on(name, ..)` (`"*"` all), `g.emit(name, Args)`
  (≤ 448 bytes), `m.export(name, usage, f)`, `g.call_export(package, name, args)` (`Busy` when the
  other mod is busy), `g.exports()`, `g.mods()`. Example: deathcounter. (code zrox)
- Console: `m.console(Key::F2)`, `m.command(name, usage, f)` (a command is also an export);
  built-ins `help`, `mods`, `exports`, `emit`, `call`, `profile`. Profiling: `g.profile("scope")`,
  `g.time(..)`, `g.log_profile()`. Logging: `zrox::log!` to `zrox.log`, or `mods/<package>.log`
  when several mods are linked. Example: console. (code zrox)

## Publishing in the mod store

`zrox store install <id>` downloads a listed DLL into `mods` and keeps it updated. To list one:
publish source and a release DLL built against the current link ABI, add a `[[mod]]` entry to
`store/mods.toml` (`id`, `name`, `version` (semver), `author`, `description`, `file`, `url` (https,
this exact build), `sha256`, `size`, `abi` (2), `source`, `license`). The index is signed with the
release key. Example: `mods/examples/waypoint` (built with each release). (unverified)

## Not confirmed in the game

- Tasks: `stand_still` may stay `Running` (use `then_for` in sequences); `follow` lasts up to a
  minute a call; `enter_vehicle` (refused at once in every test, all during story missions),
  `leave_vehicle`, `drive_to`, `cruise`, a squad following into a vehicle. The game's own task
  sequences and ped groups need a running script and are not used.
- `select_weapon` and `drop_weapon` on screen, `holster_weapon`.
- The hook's thread (zrox.md); hotkeys need the platform to deliver keyboard input to the game's
  table. The trainer's "Never wanted" clears stars each frame and leaves the game's limits alone
  (trainer.md); the library's `Player::never_wanted` (the bench) caps the level and sets the flag.

## The interface plan (WP1-WP18, from GTA V frameworks' surfaces)

Work packages in priority order; once P0 is done the rest should be thin wrappers. The plan's
"have/part" marks predate much of the API above (commands, timers, events, storage now exist):
read them as the original order, not the state.

- **P0:** WP1 command invocation (a spike first: can a command run from the hook; `call` by hash,
  the command table verified by the patcher, a name database and typed wrappers, script globals);
  WP2 entities and handles (pools, a common entity surface, lifecycle, a raw escape hatch); WP3
  scheduler and mod lifecycle.
- **P1:** WP4 streaming and spawning, WP5 input and controls, WP6 game UI, WP7 player and ped
  state, WP8 vehicles, WP9 weapons.
- **P2:** WP10 world state, WP11 queries and physics, WP12 tasks and AI, WP13 camera, WP14 events.
- **P3:** WP15 assets and data files (patch-time, independent), WP16 storage and settings, WP17
  developer tooling, WP18 audio, appearance, stats.
- Order: WP1 spike; WP1-3 together; WP4+WP6 (first visible mods); WP5/7/8/9 in parallel; P2 with
  WP14 once handles and the scheduler are stable; P3.
