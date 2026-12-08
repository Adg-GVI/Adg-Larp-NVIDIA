# The runtime: crates, loader, HLE and title memory

How VIctory runs the title's native x86-64 code on Windows: the crates, how imports resolve,
files, TLS and crashes. The GPU side: [core2.md](core2.md) and [core1-submit.md](core1-submit.md).
The console runtime's promises: [console-runtime.md](console-runtime.md).

## Data flow

The user's game assets go through `victory-pipeline` + `victory-game` (with `victory-formats`,
`victory-shader`) into `cache_dir`. The game executable goes through `victory-loader` (prepare,
map, bind) and runs natively; its imports land in `victory-hle` (or the host's shared APIs); its
D3D12.X calls in `victory-gpu` (host D3D12); shaders are translated at pipeline creation by
`victory-shader`, cached in `cache_dir`. (code)

## Crates

| Crate | Role |
|-------|------|
| `victory-core` | config, asset-policy guard, logging (code) |
| `victory-pe` | read-only PE32+ and import-library analysis (code) |
| `victory-loader` | prepare, map, bind and start the title image (code) |
| `victory-hle` | console API implementations, host pass-through policy (code) |
| `victory-gpu` | D3D12.X objects, command lists and GPU memory to host D3D12 (code) |
| `victory-shader` | Xbox shader containers to host shaders (code) |
| `victory-formats` | GPU texture layouts (sizes, tiling, detiling), BCPack, audio codecs (code) |
| `victory-pipeline` | converter trait, content-addressed cache (code) |
| `victory-game` | the title's formats, build identities, hooks (code) |
| `apps/victory` | command-line front end (code) |
| `xtask` | asset-policy check, git hooks, `switches` (code) |
| `tests/fixtures/hle-probe` | a stand-in "title" (our code) for loader tests (code) |

Everything except `victory-game` is platform-level and testable with any Xbox Series title. (unverified)

## Import resolution

For every `dll!function` the title imports, in order:
1. our implementation in `victory-hle::modules` (always wins); (code)
2. the host's own function, if `HostPolicy` allows that DLL; (code)
3. an export of a DLL the title ships beside its executable, mapped like the executable; (code)
4. a generated stub that names the import when called (`--unimplemented trap` breaks and aborts;
   `zero` logs once and returns 0). (code)

- `LoadLibrary*` of a console-only DLL we implement (e.g. `xgameruntime.dll`) returns a pseudo
  handle; `GetProcAddress` on it finds ours. `LoadLibrary*` of a title DLL returns its mapped
  image. By name as by import, a title gets only host DLLs `HostPolicy` passes, with our overrides. (code)
- `QueryApiImpl` hands out our runtime objects by provider and interface id
  (`victory-hle::modules::xgameruntime`); online areas answer as an offline console. Saves are
  files under `VICTORY_DATA_DIR`. (code xgameruntime)
- Title storage is a drive on the console: `victory-hle::modules::files` binds every path-taking
  import (kernel32, C/C++ runtime) and rewrites virtual-drive paths to host folders; persistent
  local storage is a folder under `VICTORY_DATA_DIR`. (code files)
- An exe's static TLS is slot 0; mapped as a DLL it gets another slot, so the loader redirects
  those loads (`victory-loader::tls`). (code tls)
- `victory run --execute` installs a crash reporter naming faults as `module+rva` and unwinding
  the faulting thread (`victory-loader::crash`). `victory census` shows the import classification
  without running. (code crash)
