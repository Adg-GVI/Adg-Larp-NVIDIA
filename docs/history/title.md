# History: the title (reading its code, hooks, writers)

Newest first. One entry per item. Grep before trying something.

## 2026-12-27 C3TU: stuck weather and a standing clock in the scripts of 1.0.2.1
- From the notes of Rockstar's later updates back to the title's code: four ways a script's weather stays or keeps changing, and a hub
  that leaves the time of day stopped ([title-update.md](../topics/title-update.md)).
- Runs c3tu1-3 showed nothing of the weather: c3tu1 stood at the start screen (no `VICTORY_AUTOSTART=1`), in c3tu2-3 the trial waited in the
  pending weather's step, which the title calls only while a weather is pending. c3tu4: all four states with ours off, none with it on.
- Taken for wrong on the way: `shared.story000` `694BF`, six weathers in turn, is the weather cheat.
- Then the other notes, script by script: 20 changes, each read again by a second reader and run old against new in an emulator of the script
  machine. Refuted: the weapon wheel's prompt (the native calls its release itself).
- Power Play, first try: a remark that ends with code 5 counts too. Useless: the title sends 6 right after every 5. The cause is a remark
  that the mission pauses and forgets. A clock that ticks the item off after 45 s was refused: it also acts where the title means to wait.
- c3tu5: the changed programs load and play; no counter moved in its four minutes.

## 2026-12-05 C2WARN round 2: queue slots 0x120 and 0x128
- The queue table had 36 of d3d12_xs.h's 38 slots. EnableLiveDebuggingX (0x120) answers S_OK,
  WaitX (0x128) waits as Wait (GDK "WaitX").
- A ghidra `call` scan over the device's unwritten slots found 10-1556 calls each: every table's
  calls at that offset, so it cannot tell. The runs' "method not implemented" lines are the
  check: only 0xb8 (fixed in round 1) in rb1b, waterx2 and tree2; none in rb2, fg2, p1on, fgon.

## 2026-12-05 C2WARN: SuspendX and ResumeX answered
- Every exit logged "method not implemented object=command queue slot=0xb8". The title's suspend
  handler (FUN_142490080) calls SuspendX(0), waits for resume, then calls ResumeX and
  ScheduleFrameEventX ([title.md](../topics/title.md) "Suspend and resume").
- `queue::suspend_x` and `resume_x` (old slots 21 and 22, new 0xb8 and 0xc0) note the call and
  answer S_OK. Expected: no "method not implemented" line in a run.

## 2026-12-02 A fixed game clock (`VICTORY_CLOCK`, C2CLK)
- Runs drifted from day to night over the day. First try (fed8390): the title's wall-clock imports shifted to the set time. Run clk1: world
  clock 12:00 while loading, then 20:05 (the save's): the imports do not set it.
- The cause: every run autosaves (`SARC0015`, ~1 min after the load), and the save's clock record
  is applied at load (FUN_142880d50, vtable image+0x62fb0c0 slot 2): each run starts where the
  last left the world.
- Second try (be1688e): that slot rewrites the record. clk2, core2rq4, core2rec4: 17:30 applied,
  then the save's time again within 5 s (20:31 after 20:30:22), with no second record load.
- Now also: the setter FUN_141ab9b20 and the move FUN_143013930 hooked; their calls logged with
  callers for 60 s after a load, and held for 30 s if they would move the clock >= 10 minutes.
  Unit tests (no card) `clock::tests`; not yet seen in a run (clk3 requested).

## 2026-12-02 Docs audit: three title.md claims corrected in Ghidra
- "Every title thread is made by FUN_141ad0fd0": `CreateThread` has a second caller,
  FUN_1455e86a0 (0x1455e88d0, from FUN_142214c50; loads a library by name, role not read).
- The table builder's constant path calls device slot 0x230, `CreatePlacedRawShaderResourceViewX`
  (0x144d9f363, device global 0x148759d00), not `CreateConstantBufferView` (0x88).
- The clwb helper has 33 call sites, not 34; and not every write to cached graphics memory is
  followed by it: the free lists FUN_144fb0580/FUN_145244d50 call nothing and hold no `clwb`.

## 2026-12-01 W5 as built: the ring hook (`VICTORY_RING_HOOK`)
- Branch `worktree-agent-a84471acc752f25a2`. Bump, twin and clwb helper patched; per-thread
  lock-free buffers; core 1 adopts the ring's 8 MiB as `EXACT` blocks off the guards.
- Covers 4 of the 5 top low32 writers of p02b (title+0x5244e6d is a slab allocator, stays
  guarded). In-run A/B `VICTORY_AB=6,VICTORY_RING_HOOK` planned; no result recorded here.
- Tests pass (no GPU): `ring::tests` in victory-game, victory-loader, victory-gpu.
