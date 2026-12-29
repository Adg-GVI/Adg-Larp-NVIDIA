# Rules for every session and agent working in this repository

These apply to every Claude Code session and every subagent started in this repository or one of its
worktrees. They come from things that went wrong here.

Paths below are the main checkout's (its folder is the first line of `git worktree list`): from a worktree, put that folder
before them. `<deps>` is the tools' folder beside it, its name with `-deps`. (No full paths: the section below.)

## How to work: code first, then confirm (the user, 2026-12-02)

- **Find causes and write fixes from the code**: ours, the title's (the analysed Ghidra project
  below, the REA MCP), the console runtime (the GDK MCP), and how the old cores (git history) handled the same thing.
  The x64dbg MCP is there for live questions about processes you start yourself.
- **Then confirm** the finished fix with card tests and, if needed, one game run. Never test or
  launch to find out what one line does, or to look around: each round costs lock time for
  everyone and the user's tokens.

## Check your tools before you analyse (the user, 2026-12-03)

On 2026-12-03 three rounds of ray-tracing work (C2RT 9-11) and a wasted launch chased the static
leaves from disassembly and in-game counters while the GDK MCP's `bvh` tool, which runs the
console's own BVH build and rehydration on the CPU, sat unused. Nobody had read its schema. That
cost the user's weekly usage.

- **At the start of every task, list the MCP tools that touch it and read their schemas**
  (deferred tools: `ToolSearch "select:<name>,..."`, or a keyword search such as "gdk"). Read
  the descriptions, not just the names. Prefer a tool that gives Microsoft's or the title's
  own answer (an oracle) to reconstructing it by hand.
- **Orchestrators name the oracle tools in every agent brief.** Agents report which tools they
  used, and why any that fit were not used.
- The oracles we have:

| Question | Tool |
|---|---|
| Console BVH: build, dehydrate, CPU rehydrate, decompress, stats, serialized blobs, instance descs | `mcp__gdk__bvh` |
| Console texture layouts: each mip's offset/size/pitch, tile/untile, 8-dword descriptors, DCC decode, DirectStorage shuffle | `mcp__gdk__xg` |
| PIX captures: event lists, screenshots, resources (GPU replay only with the user's OK: bluescreen risk) | `mcp__gdk__pixtool` |
| Console shader compilers (`dxc_xs -dumpbin`, `xdxc`), `shaderrecompiler`, `phso_xs`, `hix` (hang dumps), `xberror` | `mcp__gdk__run_tool` (`list_runnable_tools`) |
| Console D3D12 slots and offsets, GDK headers, docs, samples, DLL exports | `mcp__gdk__table_slot`, `function_table`, `read_header`, `search_docs`, `search_samples`, `lib_exports` |
| Console runtime binaries (`d3d12_xs.dll`, `xgs12*.dll`, `XboxBvhBuilder.dll`) | the `rea` MCP (paths from `mcp__gdk__list_tools('gameKit/symbols', exe_only=False)`) |
| The title's code | the `ghidra` MCP (below) |
| The title's scripts (missions, stores, hubs: not in the executable) | `python Work\title-scripts\scr.py` (`docs/topics/workflow.md` "The title's scripts") |
| What the running game shows, does or measures, right now | the `live` MCP ("Play the game live" below) |
| A run's log | the `runlog` MCP (below) |
| Live processes you started | the `x64dbg` MCP |

## A cause is confirmed only by the game's own data (the user, 2026-12-02)

On 2026-12-02 three picture fixes passed their card tests and changed nothing in the game, and an
8.24 ms queue figure was named async compute when its own list counts said otherwise (it was 2.2).

- **A cause counts once a run's own data names the exact thing**: a counter or log line naming the
  texture, buffer, queue, program or address, with the values that make it the cause. Reasoning
  from the code and a passing test are not enough: a test you wrote from your hypothesis proves the
  code does what you think, not that the game does it.
- **If the data that would confirm it is not in the log, add that first**: the measurement (a
  counter, a watch, a log line naming objects), then ask for a run. Build the fix after the run
  confirms the cause.
- **Every measurement checks itself**: parts add up to the total, counts by kind match the
  objects' own counts (lists per queue against the queues' lists, drops by reason against all
  drops). A figure that fails its check is not reported.
- **Every fix names the counter that must move in the run, and by how much.** If the run does not
  show it, report the fix as unconfirmed, not done.
- **Reports keep measured apart from inferred**: say which figures come from a run (tag and line)
  and which are your reading of the code.

## Picture faults: reproduce, pin, then fix (the user, 2026-12-14)

C3NORT round 77 merged six picture fixes that passed every card test, and the user's next play showed every fault still
there. The glass fix's own counter (`pane_edge`) stayed 0 for the whole 19-minute play: its code never ran. The flicker
fix ran 1.9 million times and changed nothing. The shadow fix moved the line from 101 m to 177 m. Each fix had been
written from reading the code; none was seen to act on its fault before the merge. The indoor faults had had a working
reproduction all along, unused: `Work\data-nort-base`, the user's save in Jason's house. The trail behind Jason has been
open since round 48.

- **Reproduce first.** Before writing a fix, launch a run of your own that shows the fault, both in a picture and in a
  number that measures the fault itself, not a proxy: flicker per tile with the camera still, dark blocks, a shadow's
  edge. If you cannot reproduce it, say so and write no fix.
  - Indoors: never where the save happens to spawn Jason (he spawns anywhere in the house). Use the user's house save
    copy (`-DataBase Work\data-nort-base`), `VICTORY_ZROX=1`, Jason held at an exact x,y,z
    (`VICTORY_PROBE_PLAYER=x,y,7.0`; "on the ground" puts him under the house's stilts), and fixed views
    (`VICTORY_PROBE_VIEW`, whole seconds after `@`). The house's places are in `Work\tmp\c3nort\views78.ps1` and
    `calib.ps1`. Measure with `viewsheet.py` and `flick.py`.
  - Outdoors: `Run-Bench` at the spot and the hour.
- **Pin the fault to a program by switching, not by reasoning.** Turn the suspect off or swap it in one run (an
  `alternate:<s>` switch, or the same scripted run with each set), and the fault must come and go with it.
- **A fix ships only when the same reproduction shows the fault's number drop and the fix's counter above 0.**
  - A counter at 0 means the code never ran: it is not a fix.
  - "Card tests pass" and "no regression seen" do not mean fixed.
- **Remove before adding.** Where a stand-in's heuristic makes the fault, take it out rather than stacking a special
  case on it.
- **Tell the user only what the reproduction showed**, and name each fault it could not show.

## Play the game live, in your own runs (the user, 2026-12-28)

The user: "current scripted tests are not cutting it and taking way too long", "main focus is on SPEED and accurate data collection",
"taking screenshots is not optimal, you need realtime vision". `probes\live.py` plays and watches the running game at the game's own rate: code sees every
present with what was measured in it, steers by it, teleports, makes cars, places the camera, holds the world still. It is
there for every session's own runs. Read `docs/topics/live.md` first.

- **First choice to find, reproduce and pin a fault, and to see that a fix acts.** Scripted runs are for A/B figures
  (`Run-Bench`) and for what must be the same each time.
- **Build with `probes\Build.ps1 -Dev -TargetDir Work\target-<line>`** (the user, 2026-12-28: "current dev builds take ages"): 10 s after
  a change where a release build takes 95, the exe in `Work\target-<line>\quick\larp.exe`, and it alone has the monitors and tools below.
  `-Test <crate>:<filter>` runs tests in the same turn at the lock. Release builds are for frame times and the play: **they have none of the
  live line** (the user, 2026-12-29: "release should be clean"); `-Dev -Full` is the dev build at their speed, in `devrel\`.
- **It finds and pins faults by itself** (`docs/topics/live.md` "Finding a fault by yourself"; `g.help()` lists all): `g.patrol()` hunts and
  keeps what the monitors see, `g.check(fault)` goes back and measures it, `g.pin(fault)` finds the program behind it by leaving out groups,
  `g.source(hash)` gives its code, `g.shader(hash, file)` tries a change without a build, `g.ab(a, b, meter)` compares with the noise, `g.recheck()` proves a build
  against every fault kept; `g.perf()`, `g.cpu()`, `g.card()`, `g.memory()`, `g.errors()` for the rest. Do not write scripted runs or
  scripts of your own for what these do.
- **Flicker and all that lasts a frame: film it.** `g.film(4)` saves every present bit for bit and says where, when and in which rhythm it
  flickers; every fault kept has a film. Look at films after `live_stop` (`live_film`, `live.py film <name>`): that needs no game and no lock.
- **Extend it when your case needs something it cannot do** (the user, 2026-12-28): add the meter, monitor, tool or request in your own
  branch (`docs/topics/live.md` "When it cannot do what you need: extend it"). Additions only: nothing that is there changes its name,
  arguments or answer, and `python probes\test_live.py` passes. Whatever you add is in dev builds alone (features `dev`, `monitors`).
- **How:** the `live` MCP server (`live_start`, `live_join`, `live_run`, `live_stop`, `live_film`; deferred: ToolSearch
  `select:mcp__live__live_start,mcp__live__live_join,mcp__live__live_run,mcp__live__live_stop,mcp__live__live_film`), or by hand
  `python probes\live.py start|wait|run|do|state|stop --tag <t>`, always the main checkout's file.
  - **With your own build:** `live_start` with your tag, your `exe` (`Work\target-<line>\quick\larp.exe`) and your `worktree`.
    It has to be a dev build, with main of 2026-12-28 or later merged in; one without the live line is refused at once.
  - **In a run you script yourself:** `Run.ps1 -Live` or `Run-Bench.ps1 -Live`, then `live_join <tag>`. It is watched and measured,
    never held; a benchmark takes no input from outside.
- **Only your own run.** Runs are reached by their tag: never join, hold or stop another session's, nor the user's own game (`play`)
  unless the user asks.
- **The run holds the build lock.** Come with your questions ready, ask them all in one session, and `live_stop` at once
  (20 minutes at most by default). Who may launch is as below: agents ask the orchestrating session.
- **Let the code watch, not yourself:** a loop over `g.each()`, `g.when(...)` that stops the world at the fault, `g.measure()` for its
  number. The rules on causes and on picture faults hold here too: a number for the fault, a switch that takes it away.
- Afterwards read the run's errors and give it a row in your report, as any other run.

## Everything lives in the main checkout's folder (the user, 2026-12-06)

Core 3 (larp) is the only system: its workspace is the repository's root. Cores 1 and 2 left the
tree on 2026-12-06 (git history keeps them; their docs are records). No project file is written
outside it (no scratch on `C:`), and nothing is written anywhere in
the tree but these gitignored folders ([docs/topics/workflow.md](docs/topics/workflow.md)
"Where things live"):

| Folder | What |
|---|---|
| `Cache\` | the play cache: compiled pipelines, the title's creation lists, shaders, images. **Never delete or copy over it**: it is what makes the next start warm. Runs use a copy in `Work\` |
| `Data\` | the play data: the user's saves and `settings.ini` (`7952987A\`), `save-backups\`, `key-icons\`. Never swap or touch the saves |
| `Logs\` | every run's log (`probe-<tag>.log`), bench CSVs and shots, `build-lock.log` |
| `Work\` | `build.lock`, `device-lost.txt`, build folders per line (`target-<line>`), the bench's cache and data copies, `title-scripts\` (the script reader: kept, never cleaned up), agents' scratch (`tmp\`) |
| `target\` | the play build (`target\release\larp.exe`, the user's warm exe); only `probes\Build.ps1 -TargetDir target` writes it |

Outside the tree and left as they are: the game's folder, `<deps>` (tools, the Ghidra project), the
SDKs' folder.

## No full paths in tracked files (the user, 2026-12-27)

- **No file git tracks holds a full path** (a drive letter and a folder, `/c/...`, a home folder), nor the name of one of the
  user's folders or accounts: code, comments, tests, scripts, documents, run rows, commit messages and pull requests alike.
- Write instead:
  - in documents: the path from the main checkout (`Work\build.lock`), `<deps>\...` for the tools, "the game's folder";
  - in scripts: `probes\paths.ps1` (`$Root`, `$Deps`, `Find-Game`), `probes\roots.py` (`ROOT`, `title()`), or a variable of
    Windows (`$env:ProgramFiles`, `SystemRoot`);
  - in Rust: a `LARP_*` variable; tests ask `larp-testkit` (`root`, `deps`, `title`);
  - a made-up path for a test: a folder `EXAMPLE_FOLDERS` in `xtask/src/policy.rs` lists, such as `D:\Music`.
- `cargo xtask policy` refuses a full path in a file at every commit. Do not add a real folder to its list to get past it. It does
  not know the names of the user's folders and does not read commit messages: look for those yourself before you commit.
- Files git ignores (the launcher, `.mcp.json`, `Work\`, `Logs\`) may hold full paths. Put none of them into git.
- Our edits in larp's files are marked with the line of work alone: `C3MENU3`.

## Clean up after yourself

E: ran completely full on 2026-11-30 (0 bytes free). Builds, tests and runs then failed
half-way. Most of the space was build folders and run outputs that agents left behind.

- **Temporary files go to `Work\tmp\`**, never to `C:` (your session's scratchpad
  included: write scripts and outputs you need to keep across tool calls to `Work\tmp\`).
- **Build folders are kept per line of work (the user, 2026-12-05).** Agents build into
  `Work\target-<line>`, named after the line of work, not the round or the agent
  (`target-c3sixty`, `target-c3errors`), and leave it for the next round of that line: deleting
  it gained only disk space and cost every next round a cold build under the lock. Never into a
  worktree's own `target` (xtask included: pass your `--target-dir`), never into
  the main checkout's `target\` (the play build). Two lines running at once never share one folder (one
  overwrites the other's same-named test programs). A line's folder goes when the
  orchestrating session closes that line, or at once when E: has less than 40 GB free.
- **Before you finish or hand back, delete everything else you made that is not a deliverable:**
  - temporary scripts, test outputs and logs you no longer need;
  - dumps, captures, saved shaders, probe pictures, logs of runs that showed nothing new.
    Delete them once what they showed is written down.
- **Keep only the deliverable** (a patch, a doc, small result files). Say in your report what
  you kept and where.
- **Check free space before anything big.** That means a build, a game launch, a dump or a
  capture. E: must have at least 20 GB free:
  `(Get-PSDrive E).Free / 1GB`. If it has less, clean up your own files first. If that is not
  enough, stop and tell the user; do not go on.
- **Big outputs one at a time:** dumps and captures are several GB each. Make one only when it
  is needed, and remove it as soon as the findings are recorded.
- **Worktrees:** the orchestrating session removes a worktree once its work is merged and its
  checking run is read, and a line's build folder once the line is closed.
- **Never delete what you did not make.** Other sessions share E: and this checkout (for
  example untracked docs, their own `larp.exe` processes). Ask the user instead, and never stop
  a process you did not start.

## Tests run on the card (the user's decision, 2026-12-01)

- **Running on the RTX 5090 is always fine; no approval is needed.** That covers tests,
  pipeline creation, compiles and probes on the card.
- **Use the card, not WARP,** whenever WARP lacks parity with it or a test takes more than a
  minute on WARP. WARP differs from the card (4-lane waves, depth bounds, descriptor bytes):
  a test that fails on WARP and passes on the card is WARP's problem, not a bug.
  - The card is the tests' default: set no variable.
  - WARP only with `LARP_WARP=1` (`larp-shader` `emit/host.rs`), for quick tests that behave
    the same on both.
  - A new test takes its device from the crate's own helper (`larp-shader` `emit/host.rs`,
    `larp-gpu` `ported.rs`). Never `EnumWarpAdapter` of its own, and never a variable check
    that makes it return early and pass without looking.
- Keep runs filtered, with `--test-threads 4` or fewer: a full parallel suite on the card
  bluescreened this PC once (0x10E, 2026-11-27).

## One heavy job at a time

- Take `Work\build.lock` (`New-Item -ErrorAction Stop`, removed in a `finally` block)
  before any cargo command, and wait while it exists or any `larp.exe` runs.
- Never build while a game runs.
- Game runs are short: about 2 minutes; a live session lasts while it is being worked with, then `live_stop` at once. Only the
  orchestrating session launches the game.
- The same lock covers every other job that loads the machine: game launches
  (`probes\Run.ps1`, `Run-Bench.ps1`, `Play.ps1` and the user's `GTA6_Larp.bat` take it for
  you) and headless Ghidra runs (16 GB heap). Several sessions share this PC.
- **Analyse first, then test (the user, 2026-12-02: agents tested one idea at a time without
  analysing it, then queued for the lock again: a constant queue, and it burns the user's
  tokens).** Before any build or test, finish the analysis from the code (ours, the title's in
  Ghidra, the old cores' handling in git history) until you have a complete hypothesis and the
  fix for it. A test round proves a fix; it is not a way to look around.
- **Wait for the lock inside one command** (a loop in your script, as `probes\Build.ps1`
  does), never by checking again and again with separate tool calls: each check costs tokens.
- **Few, full rounds under the lock (the user, 2026-12-02: agents kept locking, failing and
  locking again while others waited).** One round = one lock: build, then every test you will
  need, together. Read failures with the lock released, fix everything you found, then one more
  round. Aim for two or three rounds for a whole task, not one per edit.
  - A test that fails now and passes on a rerun is flaky: do not rerun it until it passes.
    Name it in your report (test, filter, threads, how often) and go on.
  - Before taking the lock, write in it who you are and what for (`Set-Content`), and append
    the same line with the time taken and released to `Logs\build-lock.log`.

## The title's code is already analysed

A fully analysed Ghidra project of `game_scarlett_master.exe` is at
`<deps>\ghidra-proj2`. Read the title's code there before guessing at what it does.

- **The query service.** It answers in about a second, needs no lock and writes no files:
  `python <deps>\ghidra-mcp\gq.py <op> <arg>`.
  - Ops: `decompile`, `disasm`, `xrefs`, `function`, `search`, `bytes`, `symbol`, `strings`.
  - Scans: `scan disp|call|imm <value>` find a structure field's users, calls through a table
    slot, and immediates.

  The `ghidra` MCP server offers the same tools: `mcp__ghidra__decompile`, `disassemble`,
  `xrefs_to`, `function_info`, `search_functions`, `read_bytes`, `symbol`, `scan_operands`,
  `find_strings`. They are deferred tools: load them with ToolSearch
  (`select:mcp__ghidra__decompile,mcp__ghidra__scan_operands,...`). The headless scripts in
  `<deps>\ghidra-scripts` are no longer needed.

## Reading a run

Never read or grep a run's log (`Logs\probe-<tag>.log`, 3-4 MB of long lines) whole. Use
`python probes\runlog.py summary|series|compare|grep|runs|bench|sixty ...`, or the `runlog` MCP
server's tools `mcp__runlog__run_summary`, `run_series`, `run_compare`, `run_grep`, `run_list`,
`run_bench`, `run_sixty` (deferred: load them with ToolSearch):
- the world's medians, frame split, and warnings by kind;
- per 5 s windows;
- two runs side by side;
- matching lines cut short;
- a benchmark's segments, and where a frame's time goes (`sixty`).

Extend `probes\runlog.py` when a new line matters.

**Read every run's errors (the user, 2026-12-05).** Until then runlog's summary showed only the 8
most frequent warning kinds and dropped lines without a timestamp, so fg2's device-removal errors
and the driver compiler's assertion (`first-chance exception ... nvgpucomp64.dll`) never showed.
- `summary` now lists every ERROR kind and every unstamped exception or panic ("RAW (unstamped)"),
  then every WARN kind; `grep` searches unstamped lines too. Read that section for every run
  before calling it clean, and report every line it shows.
- **We want error free (the user, 2026-12-05).** Every WARN, ERROR and RAW kind is a fault to
  fix from its cause; none is "usual" or "known". A run is clean only when that section is empty.
  Never silence one, lower its level or raise its threshold to get there: if one is the title's
  own expected behaviour, prove it from the title's code and the run's data, make our handling
  correct, and only then drop the line.
- Always the main checkout's `probes\runlog.py` or the MCP (it runs
  the file as it is on disk at each call), never a worktree's older copy.

## Documentation

- Read `docs/INDEX.md` first, then the one topic file (`docs/topics/<area>.md`) your question
  belongs to. `docs/status.md` says where things stand; `docs/decisions.md` what is in force.
- Grep `docs/history/` before trying something: failed experiments are recorded there.
- **Agents in worktrees**, when a piece of work is done: rewrite the topic it changed (present
  tense) and add a history entry (`## YYYY-MM-DD <what>`, ≤ 10 lines, newest first), in your own
  branch.
- **`docs/status.md`, `docs/runs.md` and `docs/decisions.md` belong to the orchestrating
  session.** Agents do not edit them: put status, run rows (runs.md's columns) and decisions in
  your report, and the orchestrating session folds them in, so parallel branches do not collide.
- Never create date-named, handoff or prompt files under `docs/`; a plan is a topic section or
  a next step in `docs/status.md`. The old docs (before 2026-12-02) are in
  `<deps>\archive\docs-before-restructure-2026-12-02.zip`.
- Code comments cite `docs/topics/<area>.md` and a section name, never line numbers.
- Reading the title, the console runtime and the MCP tools: `docs/topics/title.md` and
  `docs/topics/workflow.md`. `python probes\doccheck.py` checks the tree.
