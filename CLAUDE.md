# Rules for every session and agent working in this repository

These apply to every Claude Code session and every subagent started in E:\CGBJ or one of its
worktrees. They come from things that went wrong here.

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

## Everything lives under E:\CGBJ (the user, 2026-12-06)

Core 3 (larp) is the only system: its workspace is the repository's root. Cores 1 and 2 left the
tree on 2026-12-06 (git history keeps them; their docs are records). No project file is written
outside `E:\CGBJ` (no `E:\VictoryRecord`, no scratch on `C:`), and nothing is written anywhere in
the tree but these gitignored folders ([docs/topics/workflow.md](docs/topics/workflow.md)
"Where things live"):

| Folder | What |
|---|---|
| `Cache\` | the play cache: compiled pipelines, the title's creation lists, shaders, images. **Never delete or copy over it**: it is what makes the next start warm. Runs use a copy in `Work\` |
| `Data\` | the play data: the user's saves and `settings.ini` (`7952987A\`), `save-backups\`, `key-icons\`. Never swap or touch the saves |
| `Logs\` | every run's log (`probe-<tag>.log`), bench CSVs and shots, `build-lock.log` |
| `Work\` | `build.lock`, `device-lost.txt`, build folders per line (`target-<line>`), the bench's cache and data copies, agents' scratch (`tmp\`) |
| `target\` | the play build (`target\release\larp.exe`, the user's warm exe); only `probes\Build.ps1 -TargetDir E:\CGBJ\target` writes it |

Outside the tree and left as they are: `E:\GTA 6` (the game), `E:\CGBJ-deps` (tools, the Ghidra
project), `E:\SDKs`.

## Clean up after yourself

E: ran completely full on 2026-11-30 (0 bytes free). Builds, tests and runs then failed
half-way. Most of the space was build folders and run outputs that agents left behind.

- **Temporary files go to `E:\CGBJ\Work\tmp\`**, never to `C:` (your session's scratchpad
  included: write scripts and outputs you need to keep across tool calls to `Work\tmp\`).
- **Build folders are kept per line of work (the user, 2026-12-05).** Agents build into
  `E:\CGBJ\Work\target-<line>`, named after the line of work, not the round or the agent
  (`target-c3sixty`, `target-c3errors`), and leave it for the next round of that line: deleting
  it gained only disk space and cost every next round a cold build under the lock. Never into a
  worktree's own `target` (xtask included: pass your `--target-dir`), never into
  `E:\CGBJ\target` (the play build). Two lines running at once never share one folder (one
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

- Take `E:\CGBJ\Work\build.lock` (`New-Item -ErrorAction Stop`, removed in a `finally` block)
  before any cargo command, and wait while it exists or any `larp.exe` runs.
- Never build while a game runs.
- Game runs are short: about 2 minutes. Only the orchestrating session launches the game.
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
    the same line with the time taken and released to `E:\CGBJ\Logs\build-lock.log`.

## The title's code is already analysed

A fully analysed Ghidra project of `game_scarlett_master.exe` is at
`E:\CGBJ-deps\ghidra-proj2`. Read the title's code there before guessing at what it does.

- **The query service.** It answers in about a second, needs no lock and writes no files:
  `python E:\CGBJ-deps\ghidra-mcp\gq.py <op> <arg>`.
  - Ops: `decompile`, `disasm`, `xrefs`, `function`, `search`, `bytes`, `symbol`, `strings`.
  - Scans: `scan disp|call|imm <value>` find a structure field's users, calls through a table
    slot, and immediates.

  The `ghidra` MCP server offers the same tools: `mcp__ghidra__decompile`, `disassemble`,
  `xrefs_to`, `function_info`, `search_functions`, `read_bytes`, `symbol`, `scan_operands`,
  `find_strings`. They are deferred tools: load them with ToolSearch
  (`select:mcp__ghidra__decompile,mcp__ghidra__scan_operands,...`). The headless scripts in
  `E:\CGBJ-deps\ghidra-scripts` are no longer needed.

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
- Always the main checkout's runlog: `python E:\CGBJ\probes\runlog.py ...` or the MCP (it runs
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
  `E:\CGBJ-deps\archive\docs-before-restructure-2026-12-02.zip`.
- Code comments cite `docs/topics/<area>.md` and a section name, never line numbers.
- Reading the title, the console runtime and the MCP tools: `docs/topics/title.md` and
  `docs/topics/workflow.md`. `python probes\doccheck.py` checks the tree.
