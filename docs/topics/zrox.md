# Z-ROX: launcher, warm-up and mod menu

Z-ROX (`Addons/zrox/game/`) is the player-facing launcher and mod layer around VIctory. Its own README:
`Addons/zrox/game/README.md`; the menu's: `Addons/zrox/game/crates/zrox/menu/README.md`. Writing a mod:
[zrox-mods.md](zrox-mods.md). In larp the trainer is an add-on ([addons.md](addons.md)), linked by `Addons/zrox/src/addon.rs`
(`addon_zrox` in settings.ini, `VICTORY_ZROX`; off by default) with its own keys:
[core3-additions.md](core3-additions.md) "Mod menu (C3MENU)".

## How a mod gets into the game (no loader, no injector)

- `zrox-patch` links every DLL in the game folder's `mods` (file-name order; the built-in trainer
  when there is none) into a copy of the executable: `game_modded.exe` = the original plus a
  `.zrox` section. The input file is never written. Each mod is a whole image with its own copy
  of the runtime; mods share no state. (unverified)
- **The mod image:** a `cdylib` for `x86_64-pc-windows-msvc`, `no_std`, `panic = "abort"`, no entry
  point, no default libraries, relocations kept, and **no imports**: every OS and CRT function the
  runtime uses is one the game imports, called through the game's own IAT slot whose address the
  patcher records. `zrox::register!` emits the link block (`ZROX_LINK`), the hook entry
  (`zrox_input_hook`), the allocator (the game's CRT heap), the panic handler (log, abort) and
  `memcpy` and friends, `__chkstk`, `_fltused`. Every mod also exports `zrox_queue_action(name,
  len)` (0 queued, -1 unknown, -2 not running, -3 before the first hook call) and `zrox_unload()`. (code zrox)
- **The link block** (`zrox-layout` `Link`, magic `VIPRLNK1`, `ABI_VERSION` 2): `game_base`,
  `hook_resume`, `imports[i]`, `payload_rva`/`payload_size`, `game_timestamp`, `mods` (index low 16
  bits, count high 16), `config` (embedded `zrox.toml`, ≤ 4 KiB). Mods built for another ABI are
  refused. `zrox_layout::game::OPTIONAL_IMPORTS`: further IAT slots (folders, file listing,
  `VirtualAlloc`/`VirtualQueryEx`) checked by the patcher (the import name tables are not intact
  at run time). (code zrox-layout)
- **Several mods:** each at its own page-aligned offset in `.zrox`; the hook site jumps to the first
  mod's hook entry, each mod's `hook_resume` is the next one's, the last one's is the game code
  (the trampoline). Each restores the argument registers. Exception-table entries follow the
  game's in order. With several, each logs to `mods/<package>.log` and reads `mods/<file>.toml` and
  `mods/<package>/settings.toml`. (unverified)
- **The patcher** (`crates/zrox-patch/src/lib.rs`): refuses anything but the supported build
  (headers, signature bytes at every game address used, vtable slots: `zrox_layout::Build::verify`);
  resolves imports; maps the mod into `.zrox` with relocations; fills the link block; rebuilds the
  relocation and exception tables (ASLR and unwinding work through mod code); hooks the input
  dispatch site: the cheat-input handler `Cheat_ProcessPadInput`, whose first 7 bytes (`push rsi;
  push rdi; push rbx; sub rsp, 0x30`) go into a trampoline ending in a jump to byte 8 (the
  handler's unwind data still applies); recomputes the PE checksum and re-reads the output. (unverified)
- **At run time** (`crates/zrox/src/runtime.rs`): the hook stub saves `rcx`, `rdx`, `r8`, `r9`,
  `xmm0`-`xmm3`, runs the dispatcher, restores, jumps on. First call: config, `zrox.log`,
  registration, `[keys]` overrides. Every call: reads the game's double-buffered keyboard table
  (256 bytes by virtual-key code, `0x80` down) and detects presses against its own previous state;
  runs pending work and pressed actions on the **home thread** (the first call's; presses on
  another thread are queued, dropped after 2 s); refuses re-entry. (code runtime.rs)
- **Safety:** `Game` is made only by the dispatcher, neither `Send` nor `Sync`, lent for one call;
  handles store pool slot and generation and re-check (`Error::EntityGone`); raw engine calls
  (`zrox_rt::engine`) only reach addresses the patcher verified (else `Error::Unsupported`). (code zrox)
- **Hot reload** (`zrox::hot`, `mods/hotload` builds `zrox_hotload.dll`, linked when the game folder
  has `hotreload`): a new or changed DLL is copied to a fresh name (VIctory passes a DLL the title
  does not ship to the system loader only when its name is on an allow-list; `vcruntime140*` is),
  loaded with the game's `LoadLibraryExW`, its link block filled from the host's
  (`zrox_rt::hot::fill_link`), the old copy's `zrox_unload` called, then the new copy's hook entry
  run on every host call with `hook_resume` a returning function. Old copies stay mapped. The
  launcher leaves `mods/<name>.dll` out when `hotreload/<name>.dll` exists. (code zrox_rt::hot)
- **The bus between mods** (`zrox_rt::bus`): the first mod commits 256 KiB at one of four fixed
  addresses with the game's `VirtualAlloc` and writes a header (`VIPRBUS1`, layout version); later
  mods find it (checked with `VirtualQueryEx`). `#[repr(C)]` data under an SRW lock: 64 mod slots
  (name, version, generation, heartbeat, call entry `bus::CallFn`), 512 export slots, a ring of 256
  events (≤ 448 bytes of `bus::Args`). Calls refuse a mod whose heartbeat is over 5 s old. (code zrox_rt::bus)
- **Crates:** `zrox-layout` (build description, link ABI, `Build::verify`), `zrox-rt` (sys, log,
  config, keys, hash, math, bus, hot, engine), `zrox` (SDK and dispatcher), `zrox-patch` (PE,
  patching, the mods folder, signed updates and the store, CLI), `zrox-release` (key generation,
  manifests, signing; the maintainer's tool). All but the last two are `no_std`; host tests cover
  each (a full patch of a synthetic game image with a synthetic and the example mod). (unverified)

## The menu on screen

- **Under larp the layer draws it** ([ui.md](ui.md) "The mod menu"): `crates/zrox/src/host_view.rs` writes the open
  page into the block after the shared page (`pad_share`, version 7) and `MenuRuntime::render` makes no movie. The page
  shows as many rows as the host has room for (`menu::visible_rows`); `lang::own_words` are the few words the tables
  lack (select, back, search, set key, close, no matches).
- **Its key** (page version 8): each step the runtime writes the key of its `menu` action on the page
  (`Runtime::share_menu_key`; `Chord::word`: the virtual key, a bit each for Ctrl, Shift, Alt) and takes one the layer asks
  for there, through `bind_key`, so it is saved as from its own Key bindings page. Until the trainer runs (about a minute
  into a start) the layer reads the same files it will read (`Addons/zrox/src/addon.rs` `key_at_start`).
- **Under the F10 menu it keeps still**: the page says when that menu has the keyboard and the mouse, and then every key and
  button is up for the trainer (`zrox_rt::win32::set_input_away`), which reads them from Windows, not from the title.
- **Elsewhere, and for Hindi**, the Scaleform movie `crates/zrox/menu/menu.gfx` draws it: ten rows, letters of the other
  scripts put in from the system's fonts (`lang_font.rs`). `render_by_movie` is that path, unchanged.

## Memory checks under larp (C3STALL)

- **Where the trainer runs:** its dispatcher runs inside the cheat-input handler `0x141bae8b0`,
  a job (`FUN_141bae8a0` through the job thunk `FUN_144eaa040`) on a title worker
  (`FUN_14221c1f0`). The title's main thread waits for that job group at a phase sync point
  (`FUN_1454267a0(&DAT_147127458, phase)` under `FUN_1421b6ca0`; callback `FUN_1406c3940`: the
  group of the system at `DAT_1493f3648`, counter +0x48, event +0x50, `WaitForSingleObject`).
  So every millisecond a trainer task takes is a millisecond of the frame. (ghidra; play 2026-12-07)
- **A region query is slow here:** `sys::query` (`VirtualQueryEx`) walks the page tables to the
  region's end: about 2 ms a call in the title's big pools (measured for larp's own copies,
  `larp-gpu` `host.rs` `copy_mapped`). The body shape keeper (`bodyshape.rs`, every 1.5 s while a
  shape is kept or remembered) checks each address of its chain with one (`store_of`, `dofs_of`,
  `set_float_param`; 300-545 ms a pass / 2 ms is ~150-270 checks: inferred). The play of 2026-12-07 (tag `play`, mod menu on, Lucia's shape remembered)
  had 64 world frames of 300-545 ms (the stall watch's cap) about every 20 frames; three of the
  four stack dumps (70-76 s) show the main thread in that wait and one worker in `VirtualQueryEx`
  under `bodyshape` (store_of `0xeb094`, a readable check `0xeb033`; trainer offsets, image
  +0xb06d000). The fourth (frame 1) showed six workers in title jobs, no trainer frame.
- **`sys::readable(addr, len)`** (zrox-rt) asks the working set (`K32QueryWorkingSetEx`, found
  in the loaded system DLLs: one call per 16 pages, no walk) whether every page is resident and
  readable, and falls back to the region query for a page that is not; bodyshape, heightcap and
  lab_jiggle's `readable` use it. Each minute the trainer logs `memory checks: N in 60 s, F from
  the working set, S by region query (T ms in them, longest L ms)`.
- **What the next play must show:** `long frame` WARNs (`runlog.py grep <tag> "long frame:"`) far
  under 64 in 10 min with the mod menu on, and `memory checks` lines with S and T small (T under
  100 ms a minute). Frames of 150 to 300 ms are in the `long frames:` lines, one a window
  ([core3-sixty-line.md](core3-sixty-line.md) "Long frames"); stacks are saved of the first 4 and each 16th to the 64th.

## Updates and the mod store (in the launcher, before the game starts)

- One Ed25519 key: the public half `keys/update.pub` is built into `zrox-patch`; the private half
  never enters the repository. Downloads go through the system's `curl`; nothing is trusted for
  how it arrived, only for matching signed documents (plain http works for mirrors). (unverified)
- **Updates** (`zrox_patch::update`): `update-v1.toml` (every file's size and SHA-256, the zip's) and
  `update-v1.toml.sig`; checked, newer only, zip and files checked, the new program must pass
  `--self-test`, then swapped in (old kept as `zrox.previous.exe`, offered to go back). The player's
  `zrox.toml` is never replaced; `[zrox] update = false` turns it off. A/B test groups
  (`zrox_patch::ab`): an automatic `ab_group` of four hex digits, never sent; `ffff` (`beta`) only by
  the launcher's "Become Beta Tester" toggle. Both GitHub and the Cloudflare mirror are asked at
  once; the newest copy that passes wins. Every document `expires`; staged installs follow a
  journal; several trusted keys; a store mod can be revoked by hash. (unverified)
- **The store** (`zrox_patch::store`): `store-v1.toml` + `.sig`, a `serial` that only grows;
  `mods/.store.toml` records what the store installed (a player's own DLL is never overwritten). (unverified)
- Opening `zrox.exe` asks before installing (Update, Skip, "Don't ask me again for 7 days"). (unverified)
- Unverified in the game: which thread runs the cheat-input handler (`zrox.log` names the home
  thread and any other); the keyboard table needs GameInput keyboard readings; "never wanted"
  against police already on the scene; the vehicle cheat needs 5 free vehicle-pool slots.

## Pitfalls (warm-up, `zrox-play/src/warm.rs`)

- **Never embed or redistribute `known-shaders.bin`** (the game's shader containers). Embed only
  the filtered `known-pipelines.bin` (state, 32-byte blake3 hashes, stage ids) and
  `early-pipelines.txt`. Stage 1 extracts matching containers from the player's own game files
  into `cache-pareto/pipelines/known-shaders.bin`; Stage 2 compiles PSOs and deletes it after. (unverified)
- **PSO compilation in child processes** (`zrox --warm-pso <indices>`, `AT_ONCE = 40`, `LONGEST =
  180 s` watchdog a pipeline): a driver crash or hang costs one pipeline, written to
  `warm-bad.txt`. (unverified)
- **Warm marker** `zrox-warm.txt` includes `victory_hle::known_pipelines::fingerprint()`, so a
  driver or VIctory update re-warms. (unverified)
- **Flush stdout** in windowed child processes after `phase`, `progress`, `pso_progress`, `at`,
  `made` lines (piped stdout is block-buffered; the progress bar and watchdog stall). (unverified)
- **Keep `VICTORY_CACHE_DIR`** across nested children (`tuned::default_cache_dir()`; default
  `%LOCALAPPDATA%\VIctory\cache-pareto`). (unverified)

## Picking up a VIctory fork

- The runtime must skip what the warm-up found crashing: cool_fox did not; pipeline `0629334f...`
  crashed AMD's compiler (`amdxc64.dll`, `CreateComputePipelineState`) on every start. Fixed in
  `zrox-community/cool_fox` branch `zrox/skip-crashing-pipelines` (`pipeline/make.rs`,
  `crashed_driver`: a key in `warm-bad.txt` beside the library is `left_out`). A new fork needs it. (unverified)
- Escape hatches must exist in a release: cool_fox's `VICTORY_SKIP_PIPELINES` is diagnostics-only.
  Grep a fork for `cfg(feature = "diagnostics")` around what Z-ROX relies on. (unverified)
- Keys must match: `warm-bad.txt` holds `known-pipelines.bin` keys (`Pending::key`: first 32 hex
  digits of blake3 over each stage and hash plus graphics state). (unverified)
- Compute pipelines count: 730 of 2,044 known pipelines. (unverified)
- A player's crash: the launcher's "Open log" report (adapter, driver, `warm-bad.txt`,
  `slow-pipelines.txt`, crash report); symbolize `zrox.exe+0x...` with `llvm-symbolizer --obj
  zrox.exe --pdb zrox.pdb --relative-address`, then `llvm-objdump -d` before the return address
  (e.g. `call *0x58(%rax)` = device slot 11). (unverified)
- Name the built fork: launcher credit (`ui.rs`), `--license` (`main.rs`, `COOL_FOX_REV`),
  `zrox-play/Cargo.toml` comments, attribution headers of `launch.rs`, `warm.rs` (GPL). (unverified)
