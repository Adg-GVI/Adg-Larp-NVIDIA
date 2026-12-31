# What core 3 took from EngineHook (C3EHOOK)

git.gtahub.st/EngineHook/EngineHook at dfd0ad8 (3.2), read against our main 35d53380. It runs the same image of the title as ours and is
GPL-3.0-or-later; each port names its source in its module. Nothing taken needs disk space: its 190 GB are the title's archives converted
ahead of time, and what they save a frame is small here ("What is not taken").

**State: on by default since 2026-12-30, but for `rtsuncopy`, which only counts.** Measured on the Ryzen 7 5800X3D, states every 5 s at the same
places, no frame generation (+- twice the error):

| Run | Against the default before | All | downtown | suburbs-south |
|---|---|---|---|---|
| c3ehook2, 13:00 | `rttops` | -0.30 +- 1.00 ms | -1.23 +- 1.29 | +0.56 +- 0.90 |
| | `rtkeep` and `rtsame` | -0.25 +- 1.10 | -0.98 +- 1.54 | +0.50 +- 1.14 |
| | those, `bvhhead`, `grouponce` | -2.15 +- 1.18 | -4.62 +- 1.39 of 41 | +0.23 +- 0.89 |
| c3ehook3, 23:30 | `grouponce` | -1.27 +- 0.63 | -1.73 +- 0.86 | -0.77 +- 0.74 |
| | all five | -1.68 +- 0.60 of 38 | -2.31 +- 0.91 | -1.01 +- 0.48 |

So the frame's gain is `grouponce`'s: the scene item begins at once (`rec_long_start` 0.14 to 0.02 ms, the recording's last stretch on few threads
`rec_tail` 7.1 to 3.5 by day, 4.1 to 2.4 by night). The other four spare work (below) whose gain in the frame no run has shown.
Both runs without an error line. Picture and stability (c3ehook4): the section "The picture".

## What is in

Words of `LARP_SIXTY_CUTS` (`crates/larp-gpu/src/sixty.rs`); each may change at any moment of a run.

| Cut | What it does | After | Line and counter that must move |
|---|---|---|---|
| `rttops` | The top levels of one build call have their instances in one lent buffer | ours | `c3bv rtread:` `tops_together` up, `buf_made` down |
| `rtkeep` | A structure that takes updates keeps its decoded indices (needs `rtwaits`) | EngineHook `static_indices.rs` | `idx_kept` up, `idx_decoded` down, `idx_differed` 0 |
| `rtsame` | An update that asks what the last one asked takes sizes and place from the record (needs `rtread`) | ours | `sizes_kept` down, `same_differed` 0 |
| `rtsuncopy` | Counts only: whose corners are read | ours | `sun_only`, `held_read` |
| `bvhhead` | Of a prebuilt structure only the header is inflated | EngineHook `packed_bvh`, with a rule of our own | `c3dropit cpu: cut=stream` `bvh4_mb_inflated` down, `bvh4_head` up |
| `grouponce` | The heaviest item of a counter's group goes first also where it once waited inside | ours | `c3dropit order:` `group_once` above 0 |
| `groupall` | Behind it the group's other heavy ones, heaviest first (C3HUNT); like `grouponce` only while `lmb`'s part `group` is on | ours | `c3dropit order:` `group_all` above 0 |
| `fullturn` | The camera's whole turn in the motion vectors (below) | EngineHook `fix_fast_turns` | `c3ehook turns:` `past_limit` above 0 |

Without a cut: sixteen guards against the title's own crashes and freezes and four script faults ([title-update.md](title-update.md)), and the
save store below.

## Ray-tracing structures

Since C3LIGHT some 300 bending trees in the sun's scene have a structure of their own that is updated each frame. Our part of the build calls
took 4.10 ms a frame by day and 3.07 by night, against 0.93 and 0.94 before (`c3bv rtread:`, c3fpsnewday2, c3fpsnewnight, c3fpsoldday2,
c3fpsoldnight), all of it at the end of the title's scene item.

**One buffer for a call's top levels (`rttops`, `rt.rs`, `rt/spares.rs`).** Each top level has a place of its own on 256 bytes. The list holds the
buffer until its reset, which comes after the card has run it, so no two frames share a part. With the cut on, 128 MiB of such buffers are kept
idle instead of 64; at that bound the ones idle longest go first.

**Decoded indices that stay with their structure (`rtkeep`, `rt/kept.rs`).** A bottom level that takes updates keeps the 16-bit indices decoded
from its packed lists. Its updates read them there: no read of the block records, no look-up, no pass.

- They are kept at a full build that takes updates, or at the first update that finds none. A rehydrate keeps none.
- They count only for the same list address, triangle count, winding, first 32 bytes and three samples further in, at every use. One that
  differs is decoded for that very update (`idx_changed`).
- The samples do not read the whole list. Of the first 32 structures kept and one in 64 after them the processor decodes all of it and compares,
  at their first 64 uses together and one in 64 after (`idx_checked`; `idx_differed` must be 0). `LARP_RT_SAME_CHECK=1`: every one at every use.
- No update reads them before the list that writes them has been sent. A compacted copy shares them.
- They lie in 4 MiB chunks, 128 MiB at most, and go with the last record or list that holds them; one empty chunk stays for the next.

**An update that asks what the last one asked (`rtsame`).** The descriptions of a bending tree differ from the last update's only in where the
vertices and transforms lie. The record keeps the descriptions and the host's sizes once two updates in a row are alike; the next takes them
from there and changes the standing record under one lock. Vertices, indices and transforms are looked up and read as for any other update, so
`places_kept` does not fall with it, only `sizes_kept` does. A full build, a rehydrate or a copy ends it. One use in 64 also goes the long way
and is compared (`LARP_RT_SAME_CHECK=1`: every use).

**Whose corners are read (`rtsuncopy`, counts only).** Every update copies its triangles' corners, but only six replaced programs and the path
tracer read them. The copies are not left out for the sun's structures: the title holds some structures over frames without an update, and one
of those can come before the camera when the vertices for its copy are gone. `held_read` counts them. The count itself costs time: leave the cut
off when frame times are compared.

`rtkeep` and `rtsame` are measured together: each takes a lock and makes small holds a call that the other's saving has to pay for.
A frame of c3ehook2, all off against all on: `buf_made` 17.4 to 0.6, `idx_decoded` 907 to 118, `sizes_kept` 425 to 148, the time of our part
(`ms`) 4.45 to 3.96, with 6.4 MB kept.

## Prebuilt structures: the header alone

Cut `bvhhead` (`larp-hle` `dstorage/bvhhead.rs`).

- The archives named `*_bvh4.rpf` hold the console's own bottom levels, up to 16 MB each. The title's processor code reads two sizes of the
  memory's header (+0x20, +0x28) and the first word of the console's header, then hands the address to the rehydrate. Ours builds its structure
  from the title's meshes and ignores the bytes, so with the cut only the first 0x140 bytes are inflated.
- The header does not say whether a second structure follows: one can lie inside the 64 KiB the request is rounded to (11 such files in the
  stretches sampled). The file's root says it. The objects are a zlib stream that ends where the structures' stream begins; the root has the count
  at +0x10, the size words' address at +0x18 (low 38 bits are the size) and the structures' address at +0x20.
- Anything but one whole structure goes the whole way: two structures, a second piece, a start in the middle, a header that asks for no
  rehydrate, up to 16 KiB. Kept blocks are never filled from the short way.
- The whole destination is still announced as written, and the request ends with the same status. What lies past the header is what the memory
  held before; a dev build fills it with 0xB4. A diagnostics build reads the leaves, so there the cut does nothing.
- A structure damaged past its first KiB completes with the cut, where its request fails without it.
- Counters, with the cut on and off: `bvh4_n`, `bvh4_mb_asked`, `bvh4_mb_inflated`, `bvh4_ms`, `bvh4_head`, `bvh4_whole` and its reasons (`off`,
  `kind`, `small`, `root`, `two`, `part`, `odd`). Rehydrates a frame have to stay equal.
- The ignored test `the_titles_own_structures_agree` compares every piece of the title's archives, short against whole (30 s). On 2026-12-30:
  195,377 pieces go by the header (125.2 GB inflated, 96 %), all equal and with nothing but zeros behind the structure; 2,446 hold two (5.1 GB)
  and go whole, as do 32 others and all small ones.

## The scene item

`larp-hle` `rtwalk.rs`, with `LARP_SIXTY` alone, reads and changes nothing. The title's ray-tracing scene item (title+0x93cd10) is one function
on one recording thread, the longest item since C3LIGHT.

- `c3ehook scene:` splits it a frame: `walk` (each scene's objects looked up, their instances written), `child` (a scene's second round), `builds`
  (bottom and top levels, our recording included), and the walk of the sun's scene beside the others'.
- Measured (c3ehook2, downtown and suburbs-south, day): `walk` 10.4 ms a frame, 2.1 of them the sun's scene, `builds` 8.2. No scene had a second
  round there.
- `c3ehook trees:` tells which trees are updated for the sun alone, by distance. A structure is updated where the walk meets the object first,
  so this holds only where the sun's scene comes after the others (`sun_at`).

**Trees by turns** would let far trees of the sun's scene stand for a frame. Not built. With the update left out (the title's mode 0) the copy of
the record's inputs is left out too, and they lie in a ring of two buffers: the next update would read another structure's. Only the title's own
mode 3 carries them on. It would also bring back shadows that step while their leaves move, so it needs films of moving leaves at 60 to 128 m
before it could be on.

## The order of recording (`grouponce`, `groupall`)

`itemorder.rs` sends the heaviest item of a counter's group first, but left out one whose body had once waited 500 us, for its next 512 runs. In
c3fpsturn1 the scene item began a median of 6.75 ms late in the 17 windows where the order line names it as held, and 0.29 ms late in the 13 where
it does not. That is a correlation over one run, not a switch.

**`groupall`** (C3HUNT). The heaviest alone is enough only while the scene of the rays (title+0x93cd10) is that one. It is the fifteenth of the
picture's own group, up to 20 lists: `FUN_140137420` queues title+0xcef7e0, half a millisecond long, and `FUN_140137470` the other 19. **In a dev
build** with objects at twice the console's distance two geometry lists weigh more (c3hunt25, suburbs-south by day):

| dev build | `lod_scale` 1 | 2 |
|---|---|---|
| frame | 43.1 ms | 58.5 ms |
| recording, from the first item to the last's end (`rec_active`) | 35.3 | 47.8 |
| the scene's list; the heaviest others (0xfd2d80, 0xdc0120) | 25.4; 19.7, 20.7 | 27.2; 33.3, 30.4 |
| what ends the recording, and how long alone (`rec_last_by`, `rec_tail`) | 0x1258ad0, 4.9 | the scene's, 4.6 to 6.4 |

- So at 2 the scene's list keeps its place there and begins some 20 ms into the recording, at 1 within 5 (end less length). The run's switch: with
  `rt_directional_shadows=low` it took 18.4 ms for 27.2, the recording 42.2 for 47.7 and the frame 53.2 for 58.2.
- **In the release runs on record the scene's list is the heaviest at 2 already**, so by the code `grouponce` alone sends it first. Of the
  windows with a recording of 33 ms or more, 18 of 19 in c3ehook2 (25 ms, the heavier geometry list 17), 10 of 10 in c3hunt28 (33 and 21).
- In release c3hunt57, four southern suburbs passes with `-Windows -Cuts "now,now+-groupall"` at 13:00 gave 13 stretches per arm
  after warmup. The matched frame change with `groupall` was −0.90 ± 1.06 ms. The interval includes zero. Across the separate
  recording windows including travel, `rec_active` fell from 33.80 to 28.10 ms and `rec_tail` from 5.90 to 1.38 ms.
  The 47 samples of `group_all` ranged from 0 to 1,381. Keep the existing default.
- `grouponce` and `groupall` act only while the cut `lmb` and its part `group` are on (and `order`). So `group_all=0` may mean that the arm has no
  `lmb`: `LARP_SET_TURNS` alone makes such an arm ([lmb-ports.md](lmb-ports.md) "Object distance").
- `group_once` does not say whether the scene's list goes first: it counts only lists whose body waited 500 us within their last 512 runs, and is
  0 in a window at 1 too. `heaviest=` says it.
- With the cut the group's items of 3 ms or more follow the first, heaviest first; the light ones keep their order, all in the group's places. The
  lists are submitted in the title's order as before, so the picture is the same. The earliest item left always has a thread (`must_begin`).
- `c3dropit order:` `heaviest=<list>:<its processor time>ms@<begun>-<ended>` names the ten heaviest lists and when they ran, in ms after the batch was
  sorted: the scene's has to begin early, and the one that ends last is the next to look at. **Its gain in the frame is not measured yet
  in any build.**
- Its risk: several heavy lists begin together and may run out of the command memory all items share. The same line has `memory_ms=` (what items
  waited for it in 5 s, all threads, waits of 0.1 ms or more) and `least_spare=` (the least left as a thread came for an item).
- `ready` (off) takes for ready what once waited inside too, while `grouponce` is on, and says its line also where a live run puts it on.

What else the distance costs is spread: 1.45 to 1.49 times the draws, 1.7 times the records of the title's drawn lists, so 62 ms more of the
recording threads and 65 ms of the job threads in a frame. Small things are little of it: of 18,072 draws of a frame recorded at 2 (c4native5) 520
cover 1 to 4 pixels and 672 5 to 16. 5,060 are emptied on the card before they start, 1,182 lie outside and 6,433 end with no pixel, hidden for the
most part: that only the card knows, one frame late ([core3-cpu.md](core3-cpu.md) "Batches a view shows nothing of").

## The save store (`larp-hle` `modules/xgamesave.rs`)

Before, a damaged newest version had the older ones deleted and then refused every save to its slot.

- A version counts once it is whole: its manifest reads and names a container, every blob is there, and none is shorter than it was written
  (`lengths`, a file of the version; one of an older build has none and is as good).
- Every blob of the newest version is read before the older ones go. One that another program holds open is not damaged: the older versions then
  stay until the next time.
- A version that is not whole is renamed to `v<N>.damaged` and stays until the title deletes the container; the next older whole one is the
  container then, and with none a new save begins. Where another program holds the damaged one open and it cannot be renamed, the older one is
  the container all the same.

## The camera's whole turn (`larp-hle` `fullturn.rs`, cut `fullturn`)

For its motion vectors the title keeps the camera as it was at the last picture (title+0x874e80). Where the camera turned faster than 220
degrees a second since then, it puts one in its place that turned just so far: 8.1 degrees at 27 pictures a second. Every motion vector of that
picture is too short then, and DLSS, Ray Reconstruction and frame generation look their pixels up in the wrong place.

- With the cut the camera is the last picture's own. A new view (a cut of the camera) is unaffected: the title takes no last camera at all there.
- The pad turns the camera by 160 degrees a second at most: only the mouse passes the limit (and cameras of scripts).
- `c3ehook turns: past_limit=` counts such pictures.
- Measured (c3ehook4: DLSS Quality with Ray Reconstruction, the same turn of 150 degrees to and fro, the finest detail of the pictures under way at
  the same angles): +10.8 +- 2.8 % at 330 degrees a second, +22.4 +- 1.8 % at 500, -1.2 +- 1.3 % at 150, where nothing may differ. With motion blur on
  +2.4 +- 9.3 %. What frame generation makes of it was not looked at: the live tool sees the title's pictures alone.
- Found by EngineHook 3.2 (`fix_fast_turns`, GPL-3.0-or-later).

## The picture

Run c3ehook4 (dev build): the held world with all five and without, by turns, against what the picture does by itself (mean difference of 255).

- Downtown by day with DLSS Quality 0.41 (by itself 0.44), DLAA 0.25 (0.43), Ray Reconstruction at Quality 0.23 (0.24) and native 0.34 (0.48); by
  night 0.35 (0.32); suburbs-south by night 0.16 (0.17). Five more places at 13:00, 18:30 and 22:30, two in rain: 0.08 to 0.17 (0.08 to 0.16).
- The world going, 24 films: what goes back and forth from one picture to the next is alike with and without; the peaks looked at were passing cars.
- DLSS (2x, 4x), FSR and XeSS frame generation and the FSR upscaler each ran with all on; the run's warnings lie at the changes from one to the next.
- 35 jumps through ten places at four hours: no crash, `idx_differed` and `same_differed` 0, `bvh4_mb_inflated` 664 of 9,353 MB asked.
- A held world straight after the clock is set to night is black for its first 8 s of running time: the eye has yet to adapt. Wait before `g.hold()`.
- c3ehook5 (the same build with them on by default): Jason's house at 3840 x 2160, Ray Reconstruction at native with raw reflections, frame generation
  2x, three views at 12:00 and 21:30: 0.05 to 0.16 (by itself 0.07 to 0.26).
- Not looked at: HDR, a play of more than 23 minutes, the pictures frame generation puts in between.

## What is not taken, and why

| Part | Why not |
|---|---|
| The converted archives, 190 GB | They save reading, inflating and shuffling while streaming, which runs on other threads than the ones that set the frame. Our kept blocks (some 8 GB) hold what is asked again. Calculated: 0.1 to 0.3 ms, 0.9 at the very most |
| Memory straight on the card | Our fed heap is mapped and written in place already (35 MB a frame, 0.49 ms of it on the recorders, c3fpsnewday2) |
| The record region sent only where it changed | Single announcements and the region's would have to agree under one lock, or old instances stay on the card. Calculated: 0.03 to 0.14 ms |
| Locks on card memory, transient memory on the card | A processor read of the card's memory costs 0.9 us, and we read every table back at each bind. Calculated: 0.05 to 0.25 ms |
| The descriptor heap with the title's own slot numbers | Its item holds no binds while the scene item leads. A slot used again under a list in flight would flash for a frame |
| Lighting recorded in two halves | The recording work spread evenly takes as long as the lighting item alone (17.2 ms each, c3fpsturn1) |
| The scene's walk written anew | Some 5,400 lines whose getters depend on the thread that asks. Measure `walk` first |
| The second job pool behind the first before the world's join | Not theirs, our own lead (the title's link at `FUN_14221c4c0`). Calculated: 0 to 1.5 ms where the update leads, longer culling where the recording leads |

All frame figures are for the Ryzen 7 5800X3D, whose 16 threads are 15 to 16 busy: there 16 to 20 ms of spread thread time are about 1 ms of frame
(inferred). The frame figures EngineHook gives name no place and no settings, so they cannot be set beside ours.
