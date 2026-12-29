# How many pipelines the title has

What larp does with them: [pipelines.md](pipelines.md).

## How many, and when the title creates them

From the play cache's list (89,035 creations, 15,036 sets of programs):

| When the title creates them | Pipelines |
|---|---|
| on the way to its menu | 60,629 |
| on its loading screen (its render phases) | 22,639 |
| once its renderer is reset: the sun's shadow pipelines with half the depth bias | 5,000 |
| in play | 767 |

It draws with more than it creates: a fading object takes the quad mask variant of its pipeline
(`Pending::quad_of`), which larp makes. With the variants of the eight target sets that fades draw
to (`GraphicsState::fades`) the whole is about 102,800.

**That list is not all of them** (C3CPU, 2026-12-26): a play knows only what the title has shown it so far. The title's own files name
17,354 graphics sets of programs and 2,682 compute programs; 4,708 of the graphics sets no play had asked for (4,260 of materials, 448 of
the interface; besides them 294 with geometry programs, which the title never asks for).

- A material's set is drawn in the states of the sets known beside it in the same file and pass: 3,767 of the 4,260 have such a
  neighbour and give 10,406 pipelines. The interface's 448 are listed with their eight commonest states, 3,584.
- 681 states were left out, whose input does not fit the program. An input layout must have every input its program declares, read or
  not, or the host refuses the pipeline: 257 of the predicted sets lacked one and were corrected.
- Every predicted pipeline that the first run was refused is made now (`named_pipelines_are_made`: 2,028 tried, none refused; 48 before).
  The last 48 were mesh programs that declare an output channel and never write it, which the host refuses where the pixel program reads
  it: larp writes 0 there (`larp-shader` `emit/lower.rs` `export`).
- 493 material sets have no neighbour to go by: made when first asked for.
- The whole list is now 107,400 pipelines. The seed holds 101,288 of them with 23,722 programs (6,080 of the others are shadow pipelines larp makes from these), and a
  first launch made 121,593 with the fade variants and the shadow pipelines (c3cpu12).
- These are predictions from the files, not creations seen: one with a wrong state costs its compile and is never drawn, and a state
  nobody predicted still compiles at its first draw (`made_without`).

Without the seed ([pipelines.md](pipelines.md) "The first launch") a first launch learned each batch only when the title created it: the
menu's count left out all the others, and the reset's, the play's and the variants were compiled
at their first draws.

## Pipelines and `shaders.rpf`

- `shaders.rpf` holds SGD5 files; besides its programs each names the sets drawn together (17,354 graphics sets and 2,682 compute programs
  in all). The title creates 12,355 of the graphics sets on the way to its menu and more in play. (title, files)
- It creates a pipeline in FUN_142479760, finds or creates one by key in FUN_140b5a5d0, and goes through its list ahead of time in
  FUN_141d655d0; the files are read from FUN_142499630, FUN_14247b6c0 and FUN_142499e50 to FUN_14249a300; the groups' names are at
  FUN_14374f390, the render phases at FUN_140cba630. (title)
- What larp makes of it: above.
