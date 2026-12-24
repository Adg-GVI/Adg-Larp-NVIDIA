# What vodka 0.9 has that core 3 took (frame time, long frames)

github.com/skuza-oss/vodka at e71f45a (v0.9.0), read against v0.8.1, which [bv-ports.md](bv-ports.md) covers, and against our
main dae2854 (C3V9). GPL-3.0-or-later as ours; each port names its source in its module or at its switch in `sixty.rs`. bandaid had nothing new. Taken is
what is exact, touches no shader or pipeline and could move our frame; the figures vodka gives are of other PCs.

**Seven of the eight cuts are on by default**; `surplus` is not, as it had nothing to do. "What the runs show" has the figures.

## The cuts

Words of `LARP_SIXTY_CUTS`, free to change within a run: `now` is the default set, `v9` all eight, `now+-v9` the default without
them, `now+-warm` without one.
Counters and lines: `crates/larp-gpu/src/v09.rs`, `c3v9 <name>:` every 5 s in a run that has the cut in any state
(`runlog.py dropit <tag> [name]`); `check=` must say ok.

| Cut | What it does | Where | Counter that must move |
|---|---|---|---|
| `clwb` | The title's loop that writes a fed range's cache lines back is left out; its answer (`lea rax, [rdx+rcx-1]`) is given | `apps/larp` `heap_events.rs`, title+0x4e4b670 | `loops`, `mb` |
| `pieces` | A streamed buffer's system copy is read where it lies; the kernel's read only where that faults | `pieces.rs` | `in_place` for `kernel` |
| `warm` | A freed block of streamed memory stays committed for the next of its size | `pager.rs` `Warm` | `commits`, `decommits`, `ms`, `top_ms` fall |
| `once` | A table entry's record is read once for all that ask it; the staged entries ahead are fetched | `draw.rs`, `descriptor/stage.rs` | `entries` |
| `depth` | A depth texture shaders read stays ready until the list writes a texture | `draw.rs` `steady_depth` | `stays` (`would` with it off) |
| `sig` | An indirect call borrows its command signature and argument buffer | `draw.rs` | `lent` for `counted` |
| `readers` | At most three eighths of the processor's threads run storage reads at once (6 of 16) | `larp-hle` `dstorage.rs` | `at_once` ≤ `most`; `held_back` |
| `surplus` | Scratch chunks the pool has no room for wait 90 frames for a taker, then go on a thread of their own | `host/surplus.rs` | `made`, `free_top_ms` fall |

### `warm`

Without it the title's streaming thread pays for each block handed out and given back, under the pager's lock (c3v9a, medians a
frame: 18.2 commits, 11.7 decommits, 1.34 ms, up to 27.7 ms in one call). A kept block is out of the buddy, so it cannot be handed out twice, and what
it holds is its last owner's bytes, as a pool page on the console. At most 512 MB, 128 MB with under 8 GB of memory or commit
free, none under 4 GB; more again only 1 GB past a step. What is past the bound goes back eight blocks a call, as the title's lock
is held; all of it goes when the system refuses a commit or no address room is left. Pages past what was asked for a live block
(`over_mb`) stay under a quarter of the bound. With the cut off nothing is kept or taken, and what is kept stays: given back
then, the windows without the cut would pay for it.

### `readers`

The storage's workers are as many as the processor has threads and inflate at the title's own priority, so a burst of reads takes
every thread from the frame. In c3bvmain1 half of the longest frames lie in the windows with the most storage time; that is a
coincidence in time, not a proven cause. A worker over the bound goes back to wait; each that is done takes the next read, so none is left
behind (`LARP_STORAGE_READERS` for another bound). What it may cost is `wait_ms`, a read's wait from its submit to its start.

### `depth`

Two depth uses that only read are one class in our barriers (`host.rs` `use_class`), and a list counts each write after another
use (`texture_writes`). While that count stands, what was made ready stays ready. Read in the code, with a test of the rule; no test
drives a whole list of the title's, so the picture with `once`, `depth` and `sig` on is for the first run to show (`runlog.py summary`
for refused lists, then the shots of both states).

## Without a cut

- **Record counters by groups** (`LARP_RECORD_GROUPS=0`: by slot, as before; one answer for the run). A view's record is read
  under a counter its writers raise (`descriptor.rs` `Stripe`). There were 64, so writers of slots far apart shared one; now 4,096,
  one for eight slots in a row, and a table's copy counts once a group. A reader that has looked 64 times in vain gives up its
  place on the processor. Line `c3v9 records:`.
- **A pipeline's first bind** is alone (`pipeline/host.rs` `FirstBind`): NVIDIA's 621 drivers fault when two threads bind a new
  pipeline at once, by vodka's reports; never seen in a run of ours.
- **The frame's batches** (`bvpatch::frame_batches`, `LARP_FRAME_BATCHES=0`): 12 contexts for the title's 3; one asked for when all
  are taken crashes the title (`FUN_1408f65b0`). Line `c3v9 batches:` once. Their handler that asks again is not taken.
- **A texture released with flag 0x40 and memory** (`mips.rs`): the title asserts and goes on (`int3; jmp`); we stopped the process.
- **A read refused for want of memory** is asked again for up to 1.5 s (`dstorage.rs` `read_whole`), and said once.
- **The decoded store** stops at 32 GB, not 256, and when its disk has under 20 GB free (`LARP_DSTORAGE_CACHE_GB`). Ours holds 8.

## The profile that reached nothing

Found while reading vodka's build: `Build.ps1 -Collect` gave cargo `--target`, `-Fast` did not, and cargo makes a crate's id from that
too. A profile knows a function by its crate's id. `pgo_ids.py` on the fast build of 2026-12-22: eleven of our crates, none with the
id the profile has. So the play build and v2026.12.22 were laid out without their profile: speed only, nothing else. Now both are built alike
and the build says which crates the profile knows ([lmb-ports.md](lmb-ports.md) "Built from a profile"). The first such build (e26e01c)
was known to nine of eleven: the first-person mod came in after the profile's flight. The line's own profile (flight c3v9pgo, both
states of the cuts, `E:\CGBJ-deps\pgo\larp-c3v9.profdata`, main's `larp.profdata` since the merge) is known to all eleven; larp.exe went from 46.6 to 37.8 MB.

## What the runs show

Frame generation off, states every 5 s, every `check` ok; **c3v9a** suburbs-south, 9 passes, no warning, no error; **c3v9b** the build
with the seven as its default, suburbs-south and downtown, 5 passes:

| Run, state | Frame | Against without, at the same places | p99 | Frames over 50 ms a minute |
|---|---|---|---|---|
| c3v9a without | 46.27 ms | | 72.0 | 311 |
| with the eight | 44.86 | -1.09 +- 1.03 ms | 66.3 | 256 |
| with them, without `pace` | 44.89 | -0.65 +- 1.13 | 70.8 | 385 |
| c3v9b without | 43.36 | | 70.9 | 296 |
| with the seven | 42.25 | -1.00 +- 2.38 | 66.2 | 239 |

About 1 ms of 45, then, and fewer long frames; each run alone is at or inside its error, both point the same way.

- The counters (c3v9a), medians without and with: arena calls 1.34 -> 0.12 ms a frame; copies through the kernel 27,773 -> 29 a window; looks at depth
  textures 3,055 -> 114 a frame; storage reads at once 16 -> 6, a read's wait 2.4 -> 3.1 ms; indirect calls lent 12,940 a frame;
  write-back loops left out 13,157 a frame (19.8 MB). The title's recording item 1443c433c: 10.98 +- 1.16 -> 8.40 +- 0.92 ms a frame.
- `surplus`: the pool turned no chunk away. Its line is written beside the others', so a log of real play tells if it ever would.
- The picture: brightness, dark, white and coloured areas, contrast and detail are the same at the same places of both routes (59 and 74
  windows), no tile of the still view tells the states apart, and pairs looked at in full size match. `mt_streak` is 0.07 +- 0.05 and 0.03 +-
  0.04 higher with them, more than chance gives; the same view at the same moment has it equal (0.788 and 0.784, 0.844 and 0.849, 0.823 and
  0.820; 7 shots each), and an older run's exact port moved it by -0.05. No fault seen; look at the roads if one is reported.
- c3v9b's one warning (the window's thread silent for 5.0 s, 16 s after the start) is the title's main thread waiting for threads of its own
  (`FUN_1400569f0`), with all cuts off then; c3fpv3 has the same wait from before these ports.
- Other programs take 3.9 of the PC's 16 threads while the game flies (c3v9b, 60 s; larp 11.6), all 16 being busy; `sys_other` reads 3.9 to 4.9
  in every run since c3bv5. What the frame would be without them is not measured.
- Which of the seven gain is not split: each is below what a run can show.

## What is not taken, and why

| Item | Why not |
|---|---|
| Binds in one unified pass, a cache of table layouts, small announcements in shards | Large; `once` takes the part that is a read repeated |
| The third place that puts off a wake | One waiter in our runs; the first two are in |
| The unlock's copy outside its lock | `diff` ([bv-ports.md](bv-ports.md)) sends only what changed |
| Changed runs found eight words at a time | 0.1 ms (inferred) of a thread the frame does not wait for |
| A larger cache of inflated blocks | No code: `LARP_INFLATE_CACHE_MB` |
| Their new pacer | Ours is asked first, by the state `-pace` |
| Submissions split where the card writes what the processor reads (#4089) | Off by default there too |
| Retry of a batch that found no context; indirect flags; a look at the driver's shader cache | A fault or cost not seen here |
| Shader rules, picture fixes | Make pipelines again (about 38 minutes), or are picture work of their own |

Faults of theirs that our tree may share, none seen in a run of ours: a flash of quads while pipelines are made (da0e088), and
529f808, 9606f07, 3d4510e, 3bf6b12, 259f05c, b3f0dd0, 2757e8c, de38e0d, d1f9ef4, be53e45, f00685b, 8f6d27d, eebb4cc.
