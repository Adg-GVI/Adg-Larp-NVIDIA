# The console's promises: memory kinds, visibility points, submissions

What the console promises the title about CPU and GPU memory, and where we may do less than our
conservative emulation. Sources: the GDK through the local `gdk` MCP server (never quoted here:
NDA), the public Windows SDK `winnt.h` for the protection values, and our run logs (cp1,
rel-final, upcheck1/2: the title's `XMemVirtualAlloc` calls logged by `xmem.rs`
`note_protection`). Measured 2026-11-29.

## Memory kinds

A graphics allocation carries a GPU protection beside the CPU's: GPU no-access (0x800), read-only
(0x1000), read-write (0x2000), execute variants; optionally coherent (0x20000, "onion": the GPU
snoops the CPU's caches); optionally GPU-uncached (0x40000, Series only: command buffers, fence
write-back). CPU write-combined (0x400) is "garlic": written uncached, very slow to read. (gdk)

What the title asks for (run cp1; lower bounds):

| CPU / GPU protection | XMem flags | Size | What it is |
|---|---|---|---|
| RW, no GPU bits (0x4) | CPU, mappable (0x21) | 24 GB reserved | CPU-only window for physical pages (run cp1) |
| none / GPU none (0x801) | graphics (0x3) | 24 GB reserved | GPU window, pages mapped later (run cp1) |
| RW + GPU RW + coherent (0x22004) | 0x183 | ≥ 1.7 GB | onion (run cp1) |
| RW + WC + GPU RW (0x2404) | GPU-optimal (0x283) | ≥ 2.2 GB | garlic (run cp1) |
| RW + WC + GPU RW (0x2404) | mappable (0x23) | 3.3 GB placeholder | garlic resource heap (run cp1) |
| RW + GPU RW, cached (0x2004) | 0x23 / 0x283 | 6.2 GB placeholder / ≥ 50 MB | "cached garlic" (run cp1) |
| RW, no GPU bits (0x4) | CPU (0x181) | ≥ 33 MB | CPU only (run cp1) |
| RW + WC + GPU RW + uncached (0x42404) | 0x283 | 64 KB | fence / command memory (run cp1) |
| none (0x1) | 32-bit graphics (0x7) | 185 MB reserved | the driver's 32-bit heap (descriptors, pipelines) (run cp1) |

- The table is `XMemVirtualAlloc` alone. `XMemAlloc`'s graphics heap (committed resources,
  `CreateHeap`, fences) is not in it: the title's hook passes it to `XMemAllocDefault`
  ([core2-sync.md](core2-sync.md) "Placement"). (title 0x146844380)
- Of the `XMemVirtualAlloc` kinds only the CPU-only ones are never GPU-read, and we make no copies
  there; none is GPU read-only: everything the GPU reads is also GPU- and CPU-writable. (run cp1)
- `XMemVirtualAlloc` sees the flags, logs them and drops them (`HOST_PROTECTION` keeps 0x1ff);
  `XMemVirtualQuery` reports every committed page as graphics memory (a stated shortcut). (code xmem.rs)
- cp1's 3,500 named buffer copies: garlic placeholder 127 (506 MB), garlic committed 3,292
  (300 MB), 32-bit heap 1 (174 MB), GPU window 5 (10 MB), onion 75 (1.2 MB). All in GPU-RW memory,
  so guarding or refreshing by memory kind saves nothing (dropped). (run cp1)
- Write-combined memory is memory the title does not read: our write-back CPU copies may be read
  (the assumption behind S4's compares). The title barely uses the coherent path (fences,
  counters): no cross-processor visibility is needed mid-submission. (run landc2)

## Visibility points

The CPU must finish writing before the GPU executes a list that reads it; noncoherent and
write-combined memory needs the CPU's combine buffers flushed and the GPU's caches invalidated;
CPU and GPU must not write the same memory at once. A CPU write after `ExecuteCommandLists` is
not promised to that submission unless the queue waits on a fence the CPU signals afterwards. (gdk)

So the visibility points are the title's `ExecuteCommandLists` and a CPU `Signal` that a queue
`Wait`s on. The title uses only the first: 56 calls a frame from one render thread; queue `Wait`s
none in play; CPU fence signals 0.2 a frame. Its 25 GPU-side memory-value waits a frame are met by
our flights' bottom-of-pipe writes. (run cp1)

Consequences:
- Core 1 already refreshes only at visibility points: ~30 host submissions a frame are the
  title's 56 calls with 26 joined into the one before. (run cp1)
- The title's call is the visibility point, not our prepare step (~0.4 of a frame later): work
  that must see "everything written before the call" may start at the call (the heaps' records
  round, asking the write watch). Exception: memory we write in between (landings, CPU-run steps)
  must still be waited for. Measured: records begun at the call +1.07 ms (c1ab1, applied to one
  submission a frame), see history/core1.md. (run c1ab1)
- Joining submissions is allowed: the title learns completion only through its fence, which we
  set after landing. `VICTORY_JOIN_PARTS` does this across memory-value waits; `refresh_front`
  refreshes once in front; `joinable` refuses where a later part's CPU-run steps (`Copy`, `Run`)
  read an earlier part's shader writes. (unverified)
- Core 2 builds on this: page sync at visibility points (topics/core2-sync.md).

## The title's submission pattern (cp1, per frame)

| | |
|---|---|
| Title `ExecuteCommandLists` | 56, one render thread (run cp1) |
| Prepared together with the one before | 26.3 (run cp1) |
| Host submissions sent | 30.7 (run cp1) |
| GPU-side memory-value waits | 24.8 (run cp1) |
| Fence signals set behind flights | 32 (run cp1) |
| Presents | 1 (run cp1) |
| Lists closed / reset | 135 / 202 (on 5 list threads, `VICTORY_THIN`) (run cp1) |

Between calls the title writes upload memory, descriptors and constants for the next lists:
~6,200 written 4 KiB pages, 317 changed descriptor-heap pages, 31 MB sent up a frame. (run cp1)

## The undeclared card writer (open)

upcheck1: one 24 MB buffer copy (0xe87710000+0x1800000 in that run; the address moves between
runs) inside the 3.3 GB garlic placeholder holds card data (0xbfefffff at +0, changing every
check) that no declared shader write explains. upcheck2: no other copy or host-written texture
shares its memory, so "a second resource over the same pages" is ruled out for what we track.
Likelier: a GPU copy or clear, the copy queue, or a card step (unverified). `Shadow::gpu_writes`
declares a write only on the copy the view resolved to. To settle: a diagnostics line per
"differing at rest" copy listing every overlapping resource and UAV/RTV view, decoded with the
`xg` tool. Once known: declare by address range, then S4 level 2 (−2.5 ms on the submitting
thread, half the bytes sent up). (run upcheck2)

## Known gaps

- Why the title cuts its frame into ~56 submissions with 25 memory-value waits (which are for the
  async compute queue) is unread in Ghidra. (unverified)

## Unconfirmed

- Which `XMemAlloc` memory types the title asks for (any GPU read-only, types 2 and 4?): a count
  by type in `core2::heap::xmem_alloc` on the growth line.
- Joining submissions is invisible to the title (it also polls fence values in memory, title.md
  "The frame throttle"): page check STILL DIFFERING 0 and no frame-time change with
  `VICTORY_JOIN_PARTS` 1 against 8 in one run.
