# Shaders that are quicker to compile

The translation itself: [shaders.md](shaders.md).

## Fewer instructions for the driver

The driver's compile time follows the instructions it is given (about 150 us each, by a program's size against its time in `cold_bench`).
A finished module is cleaned up before it is written (`larp-shader` `emit/bitcode/opt.rs`; each pass a bit of `LARP_SHADER_OPT`, unset: all,
2047, and mesh programs as vertex programs, 262144: [core3-card.md](core3-card.md); 127: as before C3CPU). The bits are part of the shader cache's key: another value translates and compiles everything again.

- **What an integer can be** (`reach.rs`, 128): the lowering clamps every buffer offset and guards every sum; where the offset is a constant
  or a small index the clamp or guard can never act and goes.
- **Reads side by side are one** (256): up to four dwords of one buffer in a block. It rests on the card bounding each dword of a wide raw
  read by itself, the ones past the view's end being 0 (test `each_dword_of_a_wide_read_has_its_own_bound`).
- **A float rounded to a half** in half the instructions (512).
- **The quad sample mask in the program itself** (1024): [pipelines.md](pipelines.md) "The quad sample mask".
- **What is the same each round of a loop is made once before it** (`loops.rs`, 2048): not among "all" yet. After Darner's ce6bd9ca, with
  rules of ours: no derivative leaves a block that may not run; a buffer read leaves only where the program cannot change the buffer, from
  code that surely runs (reads of our own lists at fixed places from anywhere), at most 16 from one loop.
- Not among "all" either: `LISTS` (4096), `ZEROS` (8192), `ROOTS` (16384), `FAST` (32768) and `SHORT` (65536), changes of the lowering. With
  `LOOPS` they were measured on the card and gain nothing there: [core3-card.md](core3-card.md) "A second form of the programs".

Over 24,534 programs the instructions went from 203.9 million uncleaned to 98.5 million (48 %). On the card (C3CPU, driver's cache off)
compute programs compiled in 9 % and mesh programs in 15 % less processor time than with 127.

**Checked:**
- `emit/bitcode/sameness.rs` runs both forms of every program for one lane on seeded numbers and compares every store, output and sample:
  24,534 programs, six runs each, 1,334,862 effects, none different. Two compute programs' uncleaned form stops the test's interpreter
  ("no value on an edge"); against 127 they compare and do not differ.
- DXC 1.10's validator over all 24,545 containers says the same of 127 and of all passes: what it refuses (71 mesh outputs past 32 KiB, 73
  signature parts, 3 interpolation modes) it refused before. An older `dxil.dll` (the Windows Kits') refuses every module of today's
  shader model: `LARP_DXIL` names the one to use.
- These say what the modules do, not what the game shows; the run that compares both is in `docs/runs.md`.
