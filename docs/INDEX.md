# Documentation index

Read this first, then the one topic file your question belongs to. Grep `docs/history/` before
trying something: failed experiments are recorded there. Core 3 (larp) is the only system since
2026-12-06; where every file lives: [topics/workflow.md](topics/workflow.md) "Where things live".

## Now

| File | Answers |
|---|---|
| [status.md](status.md) | Where are we: goal, numbers, what is broken, open problems ranked, agents, next steps? |
| [decisions.md](decisions.md) | What was decided and is in force, why, and on what evidence? |
| [runs.md](runs.md) | Which game runs were made, with what build and settings, and what did each show? |

The docs before this tree (2026-12-02) are archived in `E:\CGBJ-deps\archive\docs-before-restructure-2026-12-02.zip`; their content is in the files below.

## Topics (how it works now)

| File | Answers |
|---|---|
| [topics/hle.md](topics/hle.md) | How do the crates, loader, imports and HLE modules fit together? |
| [topics/title.md](topics/title.md) | What does the title's code do (threads, watchdog, queues, writers), and how do I read it? |
| [topics/console-runtime.md](topics/console-runtime.md) | What does the console promise: memory kinds, visibility points, submission pattern? |
| [topics/core3.md](topics/core3.md) | What is core 3 (larp, the base since 2026-12-06), how do I build and run it, which lines of work, which lessons and additions come over? |
| [topics/core3-additions.md](topics/core3-additions.md) | What of ours runs on core 3 (input, clock, widescreen, meters, the benchmark, the mod menu and Keys page, larpplay3's errors, DLSS 5, the frame generation gate), and what must its first run show? |
| [topics/core3-lessons.md](topics/core3-lessons.md) | Which lessons and fixes of cores 1-2 does larp handle, handle differently, or miss, and what would confirm each in a core 3 run? |
| [topics/card-memory.md](topics/card-memory.md) | What holds the card's memory in core 3 and what bounds it (the kept mips cap, the alias pool shared on every card, retired objects and the threads that drop them), and which lines measure it (C3VRAM)? |
| [topics/core3-sixty.md](topics/core3-sixty.md) | Where does a core 3 (larp) frame go (title threads, the throttle, larp's submission, the card, presents), what bounds 23 fps, which line measures it, which levers toward 60? |
| [topics/core3-sixty-line.md](topics/core3-sixty-line.md) | What does each field of core 3's `LARP_SIXTY` line mean, how is it measured and checked (threads, waits, items, spans, cuts, submission, sampler)? |
| [topics/core3-views.md](topics/core3-views.md) | How does core 3 key views of placed memory, which of the title's view words are junk, and which line shows shapes reused (C3VIEWS)? |
| [topics/descriptors.md](topics/descriptors.md) | How are views, records, tables and heaps translated (core 2 records, core 1 heap and tables)? |
| [topics/shaders.md](topics/shaders.md) | How are programs translated, checked and made into pipelines; the cache, warm and library? |
| [topics/pipelines.md](topics/pipelines.md) | How are all of the title's pipelines made before its world, on a first launch (the seed) and a warm one (the index), what does the driver's cache do, how is it measured (C3COLD)? |
| [topics/shader-census.md](topics/shader-census.md) | Which of the title's programs translate (the census over the book), and which descriptor and address forms does the tracker follow? |
| [topics/ray-tracing.md](topics/ray-tracing.md) | How does the title's ray tracing run here (builder, structures, RT cores, the stand-in)? |
| [topics/ray-tracing-off.md](topics/ray-tracing-off.md) | What runs with the F10 menu's Ray tracing off (C3NORT): the switch, the replacement set without rays, each trace program's stand-in? |
| [topics/display.md](topics/display.md), [topics/ray-reconstruction.md](topics/ray-reconstruction.md) | Game time, frame limiters, window, render size, DLSS and frame generation? DLSS Ray Reconstruction: which build it is from, what it is given, when plain DLSS takes over (C3RR), raw reflections (C3RAW)? |
| [topics/xess-frame-generation.md](topics/xess-frame-generation.md) | How does Intel's XeSS frame generation run here: whose files, its swap chain, XeLL, its lines and tests (C3XEFG)? |
| [topics/hdr.md](topics/hdr.md) | How does the title ask for HDR, and how does larp present HDR10 (the F10 `hdr` switch, off by default)? |
| [topics/controls.md](topics/controls.md) | How do keyboard, mouse, prompts and the settings menu work? |
| [topics/fpv.md](topics/fpv.md), [topics/spotify.md](topics/spotify.md) | First person, the driving camera, mirrors, gauges and manual gears (Villain-FPV built in, C3FPV): keys, settings, hooks, drawing? The user's Spotify on a radio station and in an app on the phone (C3SPOTIFY): set-up, the key, hooks, testing without an account? |
| [topics/trainer.md](topics/trainer.md) | How do heat, money and the trainer's commands work in the title? The free camera and the teleport spots? |
| [topics/ultimate.md](topics/ultimate.md) | What gates the Ultimate Edition and pre-order content (the title's store licences) and GTA+ (its membership record), and how do I name the add-ons I own (`owned_addons`, `LARP_OWNED`)? |
| [topics/benchmark.md](topics/benchmark.md) | How do I run the benchmark flight, what does it hold fixed, what does it log, how do I compare two runs? |
| [topics/benchmark-flight.md](topics/benchmark-flight.md) | Where is the benchmark's code, how does it run in the game without the mod menu, what path does it fly, and where do its spots come from? |
| [topics/benchmark-world.md](topics/benchmark-world.md) | Does the benchmark fly through real traffic and people or a cleared world, how do I compare real runs, and how is the camera kept out of parked vehicles? |
| [topics/picture-faults.md](topics/picture-faults.md) | Which core 2 picture faults are open (water-edge mosaic, black road patch, orange line across the Key Lento road), what the title's programs do there, and what measures each? |
| [topics/picture-meters.md](topics/picture-meters.md) | How does a run measure its picture (meters), which title calls wrote a point (pixel watch), and how do two bench runs' shots compare (FLIP A/B)? |
| [topics/replay.md](topics/replay.md) | How do I record a frame and replay it, capture with PIX, or use the title-side capture? |
| [topics/release.md](topics/release.md) | What is in the release package, how is it made (`probes\Package.ps1`), and what does `larp.exe` do with no arguments (the first start's folders)? |
| [topics/workflow.md](topics/workflow.md) | Where does every file live (cache, data, logs, builds, scratch)? How do I build, take the lock, run the game, test on the card, read logs, debug? |
| [topics/upstream.md](topics/upstream.md) | Where does the code come from (upstream, forks, Whiplash), and how are merges done? |
| [topics/dropit-ports.md](topics/dropit-ports.md) | Which frame-time changes of the sibling fork DropItLikeItsHot could core 3 take, in what order, and which not? |
| [topics/lmb-ports.md](topics/lmb-ports.md), [topics/lamp-shadows.md](topics/lamp-shadows.md) | What did core 3 take from larp-more-better (frame time, texture detail, picture), what did each part measure, and which not? What do the lamps' ray-traced shadows run above Low, and why were they square? |
| [topics/bv-ports.md](topics/bv-ports.md) | What did core 3 take from bandaid and vodka (frame time, processor time), what did it gain, and what is not taken and why? |
| [topics/v9-ports.md](topics/v9-ports.md) | What did core 3 take from vodka 0.9 (frame time, long frames), which counter must move for each, why did the profile reach nothing, what is not taken? |
| [topics/chapter3-play.md](topics/chapter3-play.md) | Why did the play of chapter 3 crash, crackle and stand still for 18.5 s, what was changed, and which counters must the next play show? |
| [topics/asset-policy.md](topics/asset-policy.md) | What may be committed (rule #1), and how is it checked? |
| [topics/zrox.md](topics/zrox.md) | How does Z-ROX link mods into the game, update itself, and warm pipelines? |
| [topics/zrox-mods.md](topics/zrox-mods.md) | How do I write a Z-ROX mod, and what game API does it have? |

## Cores 1-2 (records: their code left the tree on 2026-12-06 and is in git history)

| File | Answers |
|---|---|
| [topics/core2.md](topics/core2.md) | Why core 2, its rules, the arena, the frame model, title threads, how to measure it? |
| [topics/core2-sync.md](topics/core2-sync.md) | How do title pages reach the card in core 2 (placement, page sync, exact sources, read-back)? |
| [topics/core2-readback.md](topics/core2-readback.md) | What card output lands in title memory under core 2, and when (the readback set, shader output the CPU reads)? |
| [topics/core2-read-set.md](topics/core2-read-set.md) | Which title pages may the card read (the card-read set, reach, ray tracing, its census)? |
| [topics/core2-memory-map.md](topics/core2-memory-map.md) | What memory does the title make, who made it, does core 2's card have it, how is it followed? |
| [topics/core2-recording.md](topics/core2-recording.md) | How does core 2 record lists, barriers, indirect work and submit them? |
| [topics/core2-flights.md](topics/core2-flights.md) | With two frames in flight, where does a frame go, what do title threads wait for (read-back reads), and how do early read-back copies land? |
| [topics/core2-chain.md](topics/core2-chain.md) | Where does core 2's chain `C` go, and how do lists reach the card before the present (early sends, the finisher)? |
| [topics/core2-speed.md](topics/core2-speed.md) | Where does a core 2 frame's time go now, and which levers could reach 30 fps, with what gain and risk? |
| [topics/core2-sixty.md](topics/core2-sixty.md) | What bounds 60 fps (the title's CPU, the card, the serial chain), and which core 2 changes and gates lead there? |
| [topics/core2-textures.md](topics/core2-textures.md) | How does core 2 handle textures, detiling and picture faults, and snapshot passes? |
| [topics/core2-card-memory.md](topics/core2-card-memory.md) | What holds the card's memory on a long drive, how are copies let go, where does a moving frame's time go? |
| [topics/core1-memory.md](topics/core1-memory.md) | How does core 1 keep copies of title memory current (guards, refreshes, landing, pulls)? |
| [topics/core1-submit.md](topics/core1-submit.md) | Where does core 1's CPU go, and how is a submission prepared and sent? |

## Archive (whole documents of the removed cores, kept as they were)

| File | Answers |
|---|---|
| [archive/victory-readme.md](archive/victory-readme.md) | The README of cores 1-2 (`victory.exe`): features, switches, building and running as they were |
| [archive/workflow-cores-1-2.md](archive/workflow-cores-1-2.md) | How cores 1-2 were built, run, A/B judged and debugged (their harness and switches) |

## History (newest first; what was tried, measured and why it was dropped)

| File | Answers |
|---|---|
| [history/core3.md](history/core3.md) | What was tried and measured on core 3 (larp)? |
| [history/core2.md](history/core2.md) | What happened in core 2's overview, arena, frame and thread work? |
| [history/core2-sync.md](history/core2-sync.md) | What was tried for core 2's page sync, exact sources and read-back? |
| [history/core2-recording.md](history/core2-recording.md) | What was tried for core 2's recording, barriers, indirect and submission? |
| [history/core2-textures.md](history/core2-textures.md) | Which core 2 picture faults were found and fixed, and how? |
| [history/core1.md](history/core1.md) | What was tried on core 1's memory, guards, landing and submission, and what each gave? |
| [history/descriptors.md](history/descriptors.md) | What was tried with descriptors, views and heaps? |
| [history/shaders.md](history/shaders.md) | What changed in the translator, pipelines, cache and warm, version by version? |
| [history/picture.md](history/picture.md) | Which core 1 picture faults were found, and how each was traced? |
| [history/ray-tracing.md](history/ray-tracing.md) | How did ray tracing get from broken to on by default? |
| [history/title.md](history/title.md) | What was learnt reading the title (hooks, writers, tools)? |
| [history/controls.md](history/controls.md) | What was tried for input, controls, display and menus? |
| [history/upstream.md](history/upstream.md) | Which merges were made, and what came of other trees? |

## Update rules

1. An agent in a worktree that finishes a piece of work rewrites the topic it changed (present
   tense, no narrative) and adds a history entry (`## YYYY-MM-DD <what>`, ≤ 10 lines, newest
   first), in its own branch.
2. status.md, runs.md and decisions.md belong to the orchestrating session, so parallel branches do not collide. Agents put
   status, run rows (the columns of runs.md) and decisions in their reports, and the orchestrating session folds them in.
3. Topics ≤ 300 lines, status.md ≤ 150, decisions.md ≤ 250 (each decision ≤ 8 lines), this file
   ≤ 120. Over budget: split the topic and list both here.
4. No dated, handoff, prompt or plan files outside `history/`; a plan is a topic section or a
   status.md next step (the orchestrating session's).
5. A new file under docs/ gets a line here. Code comments cite `docs/topics/<area>.md` and a
   section name, never line numbers.
6. Mark anything not proven "unverified". Never put GDK text in the docs (NDA).
7. Check with `python probes\doccheck.py` (the pre-commit hook runs it as a warning).
