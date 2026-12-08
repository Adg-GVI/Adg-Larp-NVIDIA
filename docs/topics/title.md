# The title: its code, writers and behaviour

The title is `game_scarlett_master.exe` (1.0.2.1, `E:\GTA 6\`). Addresses below are the image's
(base 0x140000000). Ghidra's names (FUN_...) are its guesses; trust addresses.

## How to read the title's code

**Read the title through the ghidra tools first**, before guessing or launching: the `ghidra`
MCP server (deferred: load with ToolSearch) or `python E:\CGBJ-deps\ghidra-mcp\gq.py`. Tool
list, CLI forms and the service: [workflow.md](workflow.md) "Reading code".

- Project: `E:\CGBJ-deps\ghidra-proj2` (Ghidra 12.2, fully analysed in 54 min on 2026-11-29,
  `analyze.log`; program `/game_scarlett_master.exe`). Never open it read-write or re-analyse it:
  other sessions read it. The service holds a private read-only copy. (title)
- Ghidra's names are guesses (some decompiles misnamed functions); trust addresses. Most of the
  title's own names are hashed: few strings say what code does. Callers of an import: find its
  thunk or IAT slot by demangled name, then list references.
- A structure field's users: `scan disp <offset>`; calls through a D3D12 function table slot:
  `scan call <offset>` (the gdk server's `table_slot` gives a method's offset); image addresses
  are not in the scan index: use `xrefs`.
- Nothing of the title's code is checked in ([asset-policy.md](asset-policy.md)). (code policy.rs)

## Threads and the frame

- **The title's threads are made by FUN_141ad0fd0**(entry, argument, stack, priority, mask, config,
  name): `CreateThread` suspended at a trampoline (FUN_142215ea0, calls `param[0](param[1])`),
  `SetThreadPriority`, `SetThreadGroupAffinity` with the mask, `ResumeThread`. A config hash may
  override priority and mask (FUN_141b67cd0). FUN_141ad0ef0 makes the mask: `1 << n`, or every
  processor for -1. `CreateThread` has one other caller: FUN_1455e86a0 (from FUN_142214c50; it
  also loads a library by name; role not read). (title 0x141ad10ab, 0x1455e88d0)
- **The render thread** (FUN_1423cf210's loop → FUN_1423cf4c0 → FUN_1443c38a0) walks the frame's
  draw lists from a ring of 128. It makes **five `Subrender:%02u` threads** (FUN_1443c4140,
  priority 0, **mask 0x1f00: processors 8-12**). Draw lists marked for the render thread are
  recorded there (FUN_1443c3890); the others go into a queue of 128 behind a counting semaphore,
  subrenders woken by `SetEvent`; a subrender records one (FUN_1443c4370) and sets its event.
  Dependencies are counters waited with `WaitForSingleObject` (FUN_1400569f0). (title 0x1443c397f)
- On this PC processors 8-12 are SMT pairs 8/9, 10/11 and half of 12/13: the five subrenders share
  2.5 physical cores. `VICTORY_TITLE_AFFINITY=0` skips the title's `SetThreadGroupAffinity`. (unverified)
- Two threads at priority 15 with mask 0x3f00 (FUN_1443adb20, FUN_1443adbc0; one a loop paced by
  `QueryPerformanceCounter` and `Sleep`, FUN_141e95040); role not read. (unverified)
- **The job system**: FUN_14221c1f0 is the worker loop (takes a job, runs `job->fn(job)`, counts
  down dependants, waits on its event via FUN_1401784d0). FUN_141ad0d60(pool, id, config) makes a
  pool (`config[1]` workers, priority `config[2]`, a processor each). Pools from
  FUN_14582cab0(id, config) (pool `DAT_1471bfd00 + id * 0x40`) and FUN_145c8fb10 (pool 2, config
  `DAT_146188d70`). In core2r one worker (entry title+0x221c1f0, priority 15) is pinned to
  processor 13 alone and is the busiest title thread (29-53 ms a frame); another pool of five
  (priority 2, mask 0xff) waits most of the frame. (title 0x141ad0e2c; run core2r)
- **The presenting thread** FUN_142481e90 (entry title+0x2481e90, priority 15) consumes a ring of
  96 entries (0x48 bytes at +0x10) behind a counting semaphore (+0x1b38); its wait is
  FUN_1400569f0 under FUN_144e7f340 (pooled semaphores, FUN_140006180). The frame does not wait
  for it. (unverified)
- `Sleep(0)` goes through a thunk (0x14092eca0) from ~90 places and from FUN_144fb0e90. (unverified)
- **The dispatcher** FUN_1443c38a0 walks the frame's draw lists (ring of 128): a subrender's list
  goes into their queue (ring at 0x149c3ba30, semaphore 0x149c3be58); at a list the render thread
  records itself, or the end, it first waits for every list handed out since (each list's event,
  wait at 0x1443c3d58 = title+0x43c3d5d, then FUN_1451706a0). So subrenders' recording is in
  series with the render thread's own lists. Subrenders wait for work at title+0x43c421e. (title 0x1443c3d58)
- FUN_144d9d9f0 (right after the ring's bump) is the job pool's queue pop (queues of 0x6008
  bytes); the worker waits for jobs at 0x14221c3bd (title+0x221c3c2). (title 0x14221c3bd)
- The title's waits are only `WaitForSingleObject(Ex)`, `WaitForMultipleObjects`, `Sleep`,
  `EnterCriticalSection`, `AcquireSRWLockExclusive` (no `WaitOnAddress`, condition variables or
  shared SRW locks). (title imports)

## Streaming and video

- Streaming pool and windows: see [core2-sync.md](core2-sync.md) "Views outside the arena"
  (FUN_140f2c470 page commands, FUN_141e6c110 sets the window bases `[0x149e1dad0]`,
  `[0x149e1dac8]`, CPU window `[0x149e1dac0]`; write-back helper FUN_1450f75c0, 36 callers).
  The 24 GiB GPU window and the 6.1 GiB streaming pool are the title's largest allocations. (run pullhot1)
- **Bink video** decodes on the CPU (`Bink2Scarlett.dll` imports no D3D12; the title imports
  neither `BinkRegisterGPUDataBuffers` nor `BinkGetGPUDataBuffersInfo`). Per frame FUN_1402ef0e0
  calls `BinkNextFrame`, `BinkDoFrameAsyncMulti`, `BinkDoFrameAsyncWait`, then FUN_14532f140
  writes back the five planes (Y, cR, cB, A, H; `clwb`). Frame buffers are title textures
  (player+0x160, five a set; ring of sets: `TotalFrames` +0x58, `FrameNum` +0x6c); FUN_14442f760
  locks each (FUN_145121690: `ID3D12Resource::Map`, method 0x40) and turns a GPU-only window
  address into the CPU window's. A plane is `align256(width) × height` linear bytes
  (FUN_1405ec160). Others: FUN_14442ea70. (unverified)

## The title's watchdog (30 s without a kick)

- Function 0x142215a60, its own thread: `QueryPerformanceCounter`, `Sleep(1000)`, QPC again; a
  countdown from 30, one tick a loop. It resets when byte 0x1471b6331 is set (the game's kick),
  when byte 0x1471b6330 bit 0 is set (pause), or when the 1 s sleep took over 2.0 s of QPC (the
  process was suspended). At 0 it calls the crash callback `[0x1471b6348]` and writes to address
  0 (image+0x23cf683, called from image+0x2215c33/0x2215da7). Byte 0x1471b6340 bit 0 ends its loop. (title 0x142215a60)
- It ends long captures, recordings and PIX captures and frozen games ("write 0x0 at
  image+0x23cf683" in a crash = this watchdog, not the driver). Freezing QPC is wrong (defeats the
  suspend check; tried, reverted). The replay recorder and C2PIX2 hold it with the pause byte,
  guarded by the code bytes `8a 0d 36 06 fa 04` at image+0x2215cf4 (build-specific). (code hold.rs)

## The frame throttle and the submission thread

- FUN_144fb0ad0(fence, value, how, flag) waits for a fence: calls the fence's method at 0x60 (the console fence's GPU address; ours `fence::gpu_address`), reads the 64-bit value there (done when `value − wanted` has bit 55 clear: 56-bit values; `-1` = removed device, FUN_142474870),
  else `monitorx`/`mwaitx` with a timeout, `Sleep(0)` (FUN_144fb0e90, return title+0x4fb0c27) and a 10 s card-hang watchdog over timelines 0-4 (FUN_14010a0c0). (title 0x144fb0b30)
- Reached through FUN_144fb0a50(token, flag): token = timeline index in the top byte, value in the
  other 56 bits. Timelines 5-10 are the CPU's (FUN_144fb0910, event waits); 0-4 are queue objects
  in the table at 0x1468929d0 (timeline 0 = the direct queue, object 0x1475e0e98, fence at +0x10
  made in FUN_141d0b2b0; 1-4 the other queues, objects of 0x6050 bytes from FUN_145a86180). (unverified)
- **FUN_142474740(token), the frame throttle**: keeps the last two tokens, waits for the one
  before (one frame in flight), counts the frame (0x14a9437ac; swap chain index 0x14a9437b0), runs
  a ring of 4,096 deferred releases. Other callers of the wait: FUN_1409796d0, FUN_145eb2a00 (every
  timeline), the render thread's flush when `DAT_147528484` is set and at exit (FUN_1423cf210,
  FUN_1423cefe0). (title 0x142474740)
- FUN_1424846d0 (render thread's end of frame, from FUN_140c9e5e0): back buffer barrier, context
  closed, the direct timeline flushed (FUN_1450bb280), then FUN_140cd72b0, the present: an entry
  whose end signals the direct queue's fence with the next value (0x1475e0ec8), then the throttle. (unverified)
- **The submission thread** FUN_142481e90 takes entries from a ring of 96: lists by
  `ExecuteCommandLists2X` (slot 0x118), the present by `PresentX` (0x100), and at an entry's end
  `Signal(fence, value)` (0x80). (title 0x1424821dd)

## Suspend and resume

- **The suspend handler** FUN_142490080 (registered by FUN_142240da0, run among the suspend routines `victory-hle`'s lifecycle calls at the end): signals an event (FUN_142218930), takes the submission lock (FUN_14248b3f0), calls FUN_142489e80, `SuspendX(0)` on the direct queue (0xb8), waits for the resume event (thunk_FUN_1422188c0), `ResumeX` (0xc0), releases the lock (FUN_14247ab10), then `ScheduleFrameEventX(2, 0, 0, 0)` (device 0x278). (title 0x142490080)
- On the console `SuspendX` saves the GPU's state, flushes presentation and clears the frame schedule (GDK "Direct3D support for suspend and resume"). Ours (`queue::suspend_x`, `resume_x`, C2WARN) note it and answer S_OK: the host's device keeps its state, the frame schedule is the host's (`frame::schedule`). The process ends after the routines, so `ResumeX` is not reached at exit. Before, every exit logged "method not implemented ... slot=0xb8". (test suspend_and_resume_answer_at_their_slots) The queue table holds all 38 of d3d12_xs.h's slots: `EnableLiveDebuggingX` (0x120) answers S_OK (the host's debug layer is its own), `WaitX` (0x128) waits as `Wait` (GDK "WaitX": the params choose which command-processor parts wait and the flushes after; a PC queue's wait holds all of it). Device and list slots left out are found by the runs' "method not implemented" lines (none in rb2, fg2, p1on, fgon): a `call [reg+offset]` scan cannot tell a device call from any other table's at the same offset. (test the_last_two_console_slots_answer)

## Queues, submissions and memory-value waits (P0-3, proven)

- Queues (FUN_142478440, FUN_141e6c110): direct (`CreateCommandQueue`, global 0x148759ff8,
  wrapper 0x1475e0e98, index 0); four compute (`CreateCommandQueueX`, device 0x180: pipes 1-3
  queue 0 and pipe 0 queue 1; globals 0x1475e7038-0x1475e7050, wrappers `[0x1468929d8..f0]`,
  indices 1-4); one copy queue (0x1471bfce8) for page mappings only. (title 0x142478813)
- Jobs: FUN_1401f6330 pushes into a ring of 0x60 jobs of 0x48 bytes (0x1475df2a8); pushers
  FUN_1450bb280 (a queue wrapper's flush; returns a fence token with the wrapper's index in the
  top byte), FUN_1424844d0 (the present), FUN_140cd7320, FUN_142472ff0. Items: list (batched up
  to 256), callback, present, frame-token wait (`WaitFrameEventX`, device 0x280). Lists go out
  in `ExecuteCommandLists2X` at 0x1424821dd; a sync list alone at 0x142482689 (FUN_142482660). (unverified)
- The title's own visibility point: five tiny sync lists (one per queue type and pipe,
  `[0x1475e7300 + i × 8]`), each a full-range `SyncBottomOfPipeX` + `SyncTopOfPipeX`, submitted
  after each frame-token wait and in front of any item whose flag byte +0x28 is set. (unverified)
- Memory-value waits (~25 a frame), direct and compute queues both ways: `Write64BitValueBottomOfPipeX(object
  + 0x50, frame [0x14a9437ac])` in FUN_1407d2150/FUN_1406c6630; `Wait64BitValueX(.., >=, frame)` in FUN_14248ff40
  / FUN_142484ad0 from FUN_144e39d60 (17 sites), FUN_145207e20 (11), FUN_142491cf0, FUN_140056f20. (run cp1)
  The CPU gate: FUN_14031a6f0 waits (direct, PFP) for [0x1475e75d0] (8 bytes, 0x100000000) >= [0x146891a00];
  FUN_140624cb0 counts it up and starts job FUN_142678250 (write-backs, then the store); no CPU wait for it.
- Frame end FUN_142483f40: advances the query ring, reads 3-frame-old query results, presents
  (FUN_142484180 -> FUN_1424844d0), resolves the frame's two query sets. (title 0x140ba3770)

## CPU reads of GPU output (P0-3)

- No `D3DFlushEntireCpuCache` (not imported), no `clflush`/`clflushopt`: nothing on the CPU side
  marks when the title starts reading GPU output; the only cache instructions are `clwb`
  write-backs (CPU to GPU). (title imports)
- Query resolves: query sets by FUN_142481aa0 with a READBACK buffer at set + 0x60, resolved by
  FUN_142484330, read 3 frames later (ring of 4) by FUN_140ba3770 (`Map`, `memcpy`, `Unmap`).
  A third kind is a CPU array that `Write64BitValueBottomOfPipeX` fills with timestamps
  (FUN_142482ae0). (title 0x140ba3770)
- Per-context GPU progress: `Write32BitValueBottomOfPipeX` into an 18-slot array per frame
  (FUN_14248ffd0, FUN_144ed4670; `[0x1475df268]`). (unverified)
- BVH compacted sizes: FUN_142490110, FUN_140fe4e50 (postbuild sizes into `[0x1475e7628]`, then a
  `CopyBufferRegion`). (unverified)
- `CpuReadBackShaderResourceBuffer` (a frame ring of up to three; FUN_141adc2c0 creates,
  FUN_141d40f90 keeps the CPU pointers at +0x58/+0x60/+0x68; 22 creation sites, among them
  FUN_141af3ff0 the GPU particles' set-up and FUN_142496b80): culling and streaming feedback
  candidates; which the GPU writes and their memory kind (callback FUN_14236ee70) not read
  (unverified).
- Fences: the submission thread signals a job's fence after its lists and stores the value;
  FUN_144dad000 decodes a token (indices 0-4 the queue wrappers, others FUN_142474880). (unverified)

## The ring allocator and its writers (P0-3, W5)

- **The ring**: one chunked bump allocator used by every recording context, over a
  write-combined part of the 32-bit heap. It hands out descriptor tables, constants, command
  memory and its own bookkeeping. Leaf FUN_144d9d9a0 (0x45 bytes; range `[RAX, old head)` at its
  `ret`) and its twin 0x144e3cc00 (0x41 bytes). Globals stored by FUN_14247ac20: base
  `+0x75df1b8`, chunk count, chunk size, total `+0x75df1d0`. All paths reach the bodies through
  jump thunks (0x140031b80, 0x1400049a0, 0x1402aadc0, 0x142492114, 0x140494854). Chunks are
  recycled by fence, no per-frame reset; a chunk spans lists, so uploads go by range, not page. (title 0x144d9d9a0)
- A chunk's tail record: FUN_144e9b480 (title+0x4e9b4e2) writes 0x18 bytes at the chunk's end
  when it takes a chunk; the bump's first allocation from it reports them. (run p02b)
- **The clwb helper** FUN_144e4b670 (0x1e bytes; address, size; 33 call sites): title writes
  to cached graphics memory are followed by it, except the free lists below. Other cases not hooked:
  FUN_144ecc830 (single-descriptor write-back), FUN_14532f140 (inlined `clwb` loops). Possible
  visibility-point hook: FUN_1401f6330. (title 0x144e4b670)
- `D3DFlushEntireCpuCache` is never called (not imported; no cache-flush instruction). (title imports)
- Low32 guard-fault writers (p02b, 293 a frame from 118 instructions): title+0x18849c (61,
  FUN_140188430, kind B's list open: the link of a 0x18-byte record from the bump),
  title+0x4e9b4e2 (26, chunk tail), title+0x4d9f059 (21, FUN_144d9efd0 the table builder),
  title+0x2474afc (20, FUN_142474a90 kind A's list open), title+0x5244e6d (19, a slab
  allocator of its own, long-lived, not the ring). (run p02b)

- **The table builder** FUN_144d9efd0 (+0x4d9f059, +0x4d9f117: 32-byte stores) fills the table
  the bind flush (FUN_142484aa0 / FUN_14248ca60: `*out = bump(entries × stride)`) took just
  before; for a changed constant buffer it calls FUN_144d9f1f0 → FUN_144d9f200 (bump, then a
  0x80-byte copy inline at +0x4d9f25f-+0x4d9f26e, or `memcpy` returning at +0x4d9f38b),
  FUN_140004430 and the device's `CreatePlacedRawShaderResourceViewX` (table slot 0x230, device
  global 0x148759d00). FUN_144d9f510 is the root constants' path. (title 0x144d9f363) Every ring
  range is written before its thread's next list call. (run core2ychk)
- **Frame pools**: FUN_140031e30, a lock-free double-ended linear allocator over parts 4 and 5 of
  the 32-bit heap: bones' 3×4 matrices (+0x4e336b1 and neighbours), transforms (+0x4f14845),
  instance data (+0x35a43b0, +0x4da9322). Part 5 (cached) is written back (clwb helper;
  FUN_142678250 writes back whole pool fronts); part 4 (write-combined) has no write-back. (unverified)
- **Free lists in cached garlic** (never written back): FUN_144fb0580 (+0x4fb05b8, pushes onto a
  lock-free free list with `lock cmpxchg`), FUN_145244d50 (+0x5244e6d, frees pooled objects two
  frames late). (title 0x144fb05c6)
- **The general heap** (0xd00000000, 1,172 MB, coherent onion; write-watched): 1 KiB palette
  blocks zeroed every frame with non-temporal stores (FUN_144d9f6c0, ~19 % of samples, same
  zeros), per-object CPU state (FUN_1406d8da0's 0x820-byte objects, ~23 %), a lock-free
  allocator's masks, audio samples, semaphore counters, bitsets. CPU state and card data share
  pages; nothing marks what the card reads. (unverified)
- **Descriptor write-back** FUN_144ecc830 (0x56 bytes, 6 callers): flag 0 writes back
  `[descriptor, descriptor + [+0x75e7000])`, else calls the device's copy (table slot 0xc0). (title 0x144ecc830)

### Descriptor heaps and their writers (2026-11-30)

- **Inlined header methods go out of line.** The console header inlines `CreateConstantBufferView`
  and `CopyDescriptorsSimple` (views); each inlined site tests the device's out-of-line byte
  (device +0x18), which our device sets (`device.rs`, `out_of_line[0] = 1`), so all call the table:
  `descriptor::create_cbv` (0x88) and `descriptor::copy_simple` (0xc0). CBV sites (6 of 6, by the
  view-format immediate): FUN_14006dc20, FUN_142478440, FUN_144d9f510, FUN_144da8e70,
  FUN_144e6d0a0, FUN_144eeccb0. Copy sites with the test (5 of 6 through the device global
  0x148759d00): FUN_144e31bb0, FUN_144fd2b50 (0x144fd2b77, 0x144fd2c1e, 0x144fd2c87),
  FUN_14555eb70; the sixth (no test) probably a sampler copy. Limit: copy sites that hold the
  device another way are not counted. (code device.rs)
- **The one shader-visible view heap**: FUN_145cabb00 creates it (placed in title memory) through
  the heap wrapper FUN_141cf3280, global 0x1475e7378: heap +0x18, CPU start +0x20 (0x1475e7398),
  end +0x28, stride +0x30 (the stride global 0x1475e7000), CPU-to-GPU offset +0x38 (0x1475e73b0). (title 0x145cabb00)
- **Per draw** the bind flush (FUN_14248c6b0 and FUN_140032130 for one context kind,
  FUN_14248c2a0 for the other) takes `entries × stride` from the ring (FUN_14248ca60 /
  FUN_142484aa0, then FUN_144e32460 / FUN_144d9f450), fills it with the builder, takes table +
  [0x1475e73b0] as the GPU address and writes the root table (inline, or list slot 0x118 when full). (unverified)
- **Builders FUN_144eec8e0 and FUN_144d9efd0** (one routine, two context kinds). Binding list: table
  size in entries at +8 (u16); counts at +0xb (SRV), +0xd (UAV), +0xf (CBV); u32 entries from
  +0x18, slot `entry & 0x7ff`, table offset `(entry >> 11) & 0x7fe0`. Each entry stores the bound
  view's 32-byte record (CBVs via the record's +0x38) or a null record from 0x1475e7540,
  0x1475e7570 or 0x1475e7598. The only two functions computing that offset. (unverified)
- **Hook point**: each builder is reached only through a 12-byte wrapper plus 4 of padding (`add
  rcx, 0x12300` or `0x12780`; `jmp` builder): FUN_144eec8d0 (from FUN_14248c6b0, FUN_140032130),
  FUN_144d9efc0 (from FUN_14248c2a0): room for a 14-byte absolute jump. See
  [history/title.md](../history/title.md) for the table-builder hook design. (title 0x144eec8d0)
- Other heap writes: FUN_14555e340 (a free list of slots at pool setup). Not settled: whether the
  ring's 8 other callers (FUN_142474a90, FUN_144e32420, FUN_14555dea0, FUN_140188430,
  FUN_144d9f3e0, FUN_14555df10, sites 0x142492124, 0x140494854) allocate in the view heap. (unverified)
- Renderer port #2 (`VICTORY_PORT_DESCRIPTORS=1`, off; `victory-loader/src/descriptor_sites.rs`,
  `victory-gpu/src/port_descriptors.rs`) patches the builders' six record stores to mark slots. (code port_descriptors.rs)

### The hook (`VICTORY_RING_HOOK`, W5)

- Patches (`crates/victory-game/src/ring.rs` offsets and site bytes;
  `crates/victory-loader/src/whole_sites.rs` compares then writes `jmp qword [rip+0]`;
  `apps/victory/src/run.rs` `ring_hooks`): the bump and twin become `ring::bump`/`ring::bump16`
  (same arithmetic bit for bit, push `[new, old head)`); the clwb helper becomes `ring::clwb`
  (push the range, write nothing back). Both or neither; another build's bytes: nothing patched,
  the launcher says so. (test whole_sites::tests)
- Buffers (`crates/victory-gpu/src/ring.rs`): one per thread and kind, 16,384 entries, lock-free
  for the writer, drained under one mutex. Our own stores into the ring are pushed too
  (`ring::ours`: `descriptor::record`, `copy_simple`, `watch::writing`, ...). A replaced bump
  costs ~62-69 ns (debug). (code ring.rs)
- Core 1 (`VICTORY_RING_HOOK=1`, off; `VICTORY_AB` switch in diagnostics): the ring's 64 KiB
  blocks are adopted at a submission as `EXACT` (`watch::exact_take`), their guards open, their
  writes noted by 4 KiB part (`watch::note_exact`); `ring::catch_up` before any journal read;
  `ring::submitted` at the title's `ExecuteCommandLists` notes new ranges and each thread's
  latest again if its bytes changed. Back to guards for the run (logged) on a full buffer, more
  than 512 buffers, any mapping meeting the blocks, or a ring page at another address.
  Diagnostics lines "ring hook per frame", "ring check per frame" (coverage: guard faults in the
  ring outside the last 256 pushed ranges; must be 0). (code ring.rs)
- Core 2: turned on by `VICTORY_CORE=2`; ranges go to the page sync ([core2-sync.md](core2-sync.md)). (code ring.rs)
- Tests (no GPU): `victory-game` `ring::tests`, `victory-loader` `whole_sites::tests`,
  `victory-gpu` `ring::tests` (the title's own bytes run before and after the patch).

## The wall clock

Read in Ghidra 2026-12-02. Run clk1 (wall-clock imports shifted to 17:30): world clock 12:00
while loading, then the save's 20:05; so the PC's clock does not set it.

- The world clock: statics at image+0xab5cdc0, day, month, year, hour (image+0xab5cdd0),
  minute, second as u32 from +4. FUN_1415120b0 steps it a minute per game-minute's milliseconds
  (FUN_1410344a0 from image+0x7f028e4, set by FUN_1430138d0; 5000 in clk1) of the game clock
  image+0xabbef40. FUN_145d27430 sets the 12:00 default.
- Set by FUN_141ab9b20 (hour, minute, second). Callers: the script native FUN_143cd69a0
  (hour, minute, second, flag) through FUN_143cde5e0; FUN_1430139e0 (advance to a time, a day on
  if earlier); FUN_143013830, FUN_144c3a4c0, FUN_144c3ab40; and the save:
- The save's clock record (a 0x40-byte node, vtable image+0x62fb0c0, made by FUN_142880c60):
  slot 1 FUN_142880cb0 fills it when saving (hour, minute, second at +8/+0xc/+0x10, day, month,
  year at +0x14..+0x1c, then minute length +0x20, a flag, weather +0x28..+0x34, a 64-bit value
  +0x38 from FUN_14220f2f0); slot 2 FUN_142880d50 applies it when loading (FUN_141ab9b20 with
  the time, FUN_143013ae0 the date, then the rest). Only called through the vtable.
  `VICTORY_CLOCK` takes slot 2 ([workflow.md](workflow.md) "A fixed game clock").
- Writers of the world clock statics (all callers of FUN_144ebb720, FUN_1451ad0e0 and
  FUN_1451acd40 on image+0xab5cdc0; the rest work on copies): the minute step FUN_1415120b0, the
  setter FUN_141ab9b20, the move FUN_143013930 (hours, minutes, seconds on; used by the
  time-of-day controller FUN_14334a6f0, which reaches a target time and sets the minute length
  5000), the date FUN_143013ae0, and the defaults FUN_145d27410/FUN_145d27430. Which one put
  the save's time back 5 s after the load (clk2) is not yet measured: `VICTORY_CLOCK` logs them.
- Wall-clock reads (none of them sets the world clock): `GetLocalTime` in FUN_1407877e0 (a
  data-bound date pair at game+0x89948, the world's date and the PC's), FUN_1419a4de0 and
  FUN_143dfd0e0 (script-facing "now" in ms and "today", hashes 0x61179357 and 0xcf8691fc,
  registered in FUN_14209c030), FUN_142213ff0 (a log file's name); `_time64` in seeds, a
  time-zone helper (FUN_14332a6a0) and a posix time with a network override (FUN_1420b7010);
  `GetSystemTimePreciseAsFileTime` in FUN_140b60c60 (`system_clock::now`).

## Unconfirmed

- `CpuReadBackShaderResourceBuffer` (FUN_141adc2c0): which the card writes, their memory type
  (callback FUN_14236ee70), whether the CPU reads them through a pointer mapped once: a log line
  per creation (address, `at::whose`) and `Map` calls per buffer and frame.
- Per-context progress (`Write32BitValueBottomOfPipeX` into `[0x1475df268]`): its memory kind
  (`at::whose`) and the finisher's landed bytes at that address.
- The five sync lists go out every frame without a reset: core 2's count of submissions of a
  closed list (`list::Closed` shares) a frame.
- Card data in the general heap (0xd00000000): the card-read set line's pages in that range.
