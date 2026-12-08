# Shader census and the resource tracker's forms

Which of the title's programs translate (the census over the book and over shaders.rpf, what
a translation costs), and the console compiler's forms the resource tracker (`resource.rs`)
follows. Translation and pipelines: [shaders.md](shaders.md).

## The census over the book (`probes\Census-Book.ps1`)

- `shaders.rpf` lacks programs runs and warms use: the 480 compute programs `warm --check --used`
  refused ("have no host pipeline: a shader does not translate") are only in the cache's book.
  `probes\Census-Book.ps1 [-Exe ...] [-Out ...]` translates, validates and makes on the card every
  container of `known-shaders.bin` (a copy beside `-Out`, deleted after; the build lock held), as
  core 2 does (`VICTORY_CORE=2`, 32 lanes). (code)
- `victory translate`'s `failed` line counts every stage's refusals; the `emitted of` lines count
  only programs every earlier stage handled (the book's census read 3,966 of 4,229 compute
  programs emitted while 1,508 compute programs did not translate in all, by code hash, main
  at b694dd1). The reasons follow at the end
  (first failure of each program). (code translate.rs)
- The book of `cache-core2-sr` (21,865 programs), translator v20: every vertex, pixel (9,704)
  and mesh (6,687) program validates and makes its pipeline; 4,484 of 5,474 compute programs do
  (v19: 4,052); 990 compute programs do not translate. First reasons: a lane mask holding lanes
  elsewhere read as data 460, a buffer format word read as data 132 (a lane-mask join meeting
  it), an opaque lane mask 71, a hardware SGPR input 68, a mask depending on its own value 58,
  a whole-wave section step 35, a first-lane read 29, a mask exchanged 28, a constant buffer's
  descriptor 25, an LDS address 24, the rest ≤ 16 (census 2026-12-06, C2PIPE 3).
- `the_titles_compute_programs_make_pipelines` (`VICTORY_COMPUTE_DIR`, with `VICTORY_CORE=2`):
  every program there that translates validates and makes its pipeline on the card; the others
  are counted by reason (`VICTORY_COMPUTE_ALL=1` fails on them). (test)

## Descriptors and addresses the tracker follows (`resource.rs`)

The console compiler's forms the tracker reads as the console means them (C2PIPE 2; each one
refused programs of the title's before):
- **A view made raw** (`s_and_b32 w1, 0xC000FFFF`, `w2 = records * max(stride, 1)`,
  `w3 = (w3 & 0xCFFFFFFF) | 0x30000000`) is the loaded descriptor for byte accesses and for
  `tbuffer_*` by offset (the format is the instruction's); by index it is not (a raw view's
  stride is 0). (test a_descriptor_made_raw_is_the_loaded_one)
- **XOR swaps** (`s_xor_b32/b64 a,a,b; b,a,b; a,a,b`) of made-raw words, parked descriptors and
  lane masks become three moves through a code the program never names (`ir::unswap`), when
  the three are in one block and SCC is written again in it before any read; every stage after
  sees copies. (test a_descriptor_made_raw_through_an_xor_swap_is_the_loaded_one)
- **Two computed terms** in a table or heap address (an entry's byte added to the base, an offset
  register on the load): `Address::second`; root descriptors and code tables still refuse.
  The carry `s_add_u32 d, 0, src_scc` is a table's high half (`src_scc` is `Operand::Const(253)`).
  (test a_table_address_with_two_computed_terms_and_a_carry_is_traced)
- **Parked `s105` and `vcc_lo/vcc_hi`** (`v_writelane_b32 v142, vcc_hi, 26`) are scalars
  `ir::unspill` unparks with the others. (test vcc_and_s105_parked_with_sgprs_are_unparked_with_them)
- **XOR swaps read between their XORs**: `b` may be read between them (the old `b` before the
  second XOR, the old `a` after it, as the moves leave it); `a` may not.
  (test a_descriptor_made_raw_through_an_xor_swap_is_the_loaded_one)
- **A waterfall loop that branches on the retry's SCC** (`s_andn2_wrexec_b*`, `s_cbranch_scc1`).
  (test a_waterfall_that_branches_on_the_retrys_scc_is_one)
- **Joins** take one budget of 4,096 joins a program (`MAX_JOIN_WORK`), 32 ways a descriptor
  (`MAX_JOINS`).
- `VICTORY_DESC_WHY=1` prints why a descriptor or a join is refused, each instruction that
  stops (refused) or leaves its results missing (later) with what it reads, each lane-mask join
  that fails, and where a stop is raised (`emit/why.rs`).

## User words no parameter record lists

The FSPX lists only the root parameters a compute program uses (0x41 records); the console
packs every parameter of the title's root signature from user dword 4, each taking its dwords
as `RTS0` says (a table 1, a root view 2, constants their count), then the view heap's address
(flag 0x400) and the sampler heap's (0x800). Of the 1,422 compute programs that failed at v19,
all 43 with gaps between their listed parameters fit only that packing; 234 read user SGPRs past
the listed ones (`s6` the base of indexed `s_load_dwordx8`: the heap address). `native.rs` adds
them as one constants parameter (`UNLISTED_SLOT`); core 2's recorder fills them from the
title's compute root signature (`SetComputeRootSignature`, list slot 33; `root::user_words` over
the blob the title serialized from its shader's `PRIV` part through the host). (code native.rs;
code core2/list.rs; test compute_user_dwords_pack_every_parameter_then_the_heaps)

## What the lowering takes of the title's compute programs (C2PIPE 3)

The forms the title's compute programs use that the lowering takes as the console means them:
- **An image's first half read for its size** (`s_load_dwordx4`, `s_bfe_u32 x, w1, 0x2001e` the
  width's low bits; 370 programs): dwords 1-3 from `getDimensions`; dword 1 holds a format
  unless the view is null, as the title's null test (`s_cmp_eq w1, 0`) expects. A cube's size
  too (six faces: dword 4 is 5, as xg's descriptor of a cube). (code lower.rs `sized_view`)
- **Dead registers at joins**: a spill slot (`v_writelane`/`v_readlane` of one lane) holds what
  was last written into it; where a descriptor dword without a value (`stale`) or a copy of one
  meets numbers or a lane mask at a join, that path does not read it, and it brings 0 / no
  lanes (`Lower::dead`, `moved_from`).
- **Wave32 `s_mov_b64` / `s_or_b64 x, y, 0` of two mask halves** (`ir::unswap`'s moves) are
  masks (`structure.rs`); wave64 prefix sums pick rows with `s_bitreplicate_b64_b32 exec, K`
  and `s_bfm_b64 exec, n, k` (`wave.rs`).
- `clamp` on `v_add/sub/subrev_nc_u32` saturates; `v_cmp*` with DPP reads src0 from the picked
  lane; `v_pk_fmac_f16` takes a literal as the pair it is.
- A value read on a path where it is not made (`Module::forward_reference`) refuses the program
  ("a value read where it is not made") instead of stopping the process.
- The BDD of lane conditions is limited to 2^22 nodes (`structure::MAX_NODES`; 51 programs went
  past 2^21; all pass at 2^22, 45 s for the 51 on four threads).

## What a translation costs: the census (`emit/bitcode/census.rs`)

- `VICTORY_SHADER_CENSUS=<file>` with `victory translate <dir>`: one line a program, the console
  program's instructions by class and the host module's by kind. C2C phase 3 kinds: `win_load`
  (core 2's loads through window handles), `win_load_record` (the descriptor records' reads),
  `win_load_coherent`, `win_write` (stores and atomics through windows), `guard_select_own`.
  (code census.rs)
- **Guard selects** (`guard_select`, `Tag::Guard`, `Lower::write_placed`): a VGPR written under an
  EXEC narrower than its block's lane reach (`Structured::guards`) becomes
  `select(guard, new, old)`, so lanes outside EXEC keep the old value (code structure.rs,
  lower.rs). Which console regions they come from (predicated runs with no branch, or an `execz`
  branch the structuriser does not make the lane's own) is read from the code, not counted
  (unverified). Census of 1,136 core 2
  programs (2026-12-02): 2.0 % of host instructions, up to 18 %; `be6ce5d849d51127` 14.9 %,
  `0a5ecfee6b79e13b` 16.1 %, `191ecaed66eea3b1` 14.4 %. 30 % of them (`guard_select_own`) are read only as
  the new value of selects of the same guard, directly or through plain arithmetic: they could
  be the new value alone. Not built: by instruction count it is at most ~0.1 ms of a detail
  frame's top pipelines (an inference; the census counts instructions, not time). (census
  2026-12-02, C2C phase 3 report)
