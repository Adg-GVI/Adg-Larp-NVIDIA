# History: descriptors, views, heaps

Newest first. One entry per item. Grep before trying something.

## 2026-12-05 C2WARN: structure records bounded by their allocation
- rb1a's 5 `c2_views_straddling` lines (size 4294967295) were our own structure records. D3D12's
  structure view has no size, and the record took 4 GiB less a byte from the location. Measured:
  the structures were 992 MiB and 2.6 GiB below the next line, so none really crossed it.
- Now kind 10 (`STRUCTURE_SRV`), bounded by the title allocation and the line; the rt check
  finds structures by the kind. Fields `c2_structure_*`. Expected in a run:
  `c2_views_straddling=0` and `c2_structure_views` about 5. Unconfirmed in a run.

## 2026-12-04 C2POOL: keys no title slot names give their slots back (the sweep)
- core2lake3's census: 74,538 of 114,427 live keys named by no title slot (placed textures
  36,927, placed typed buffers 37,611), 56,567 of them unused 640+ frames; sampled draws read 0
  such keys quiet 64+ frames. Census 20-25 ms under the pool's lock.
- Now (`VICTORY_CORE2_POOL_SWEEP`, on): such keys, unnamed at two censuses in a row and unused
  640 frames, take the null view and give their slot back; keys not made hold no slot; the
  census walks 4,096 slots a lock hold. Unconfirmed in a run.

## 2026-12-04 C2POOL: live keys filled the pool in an 86-minute play; a census first
- growth-20261203-213938 (release e44d4cb): live keys 132,118 → 983,351 (the pool's end) at
  ~9,000 a minute while textures pool slots show (~35,000), title slots with placed views
  (~33,400) and the object view table (~4,700) stayed flat; the run ended on the title's 30 s
  GPU watchdog 10 minutes after the pool filled.
- Draws copy records as bytes from where `Create*View` wrote them, so `used` sees no draw. A
  census every 10 s (`core2/views/census.rs`, runlog `pc_*`) reads every title slot a keyed record
  was written to and splits the live keys by kind, by title slots naming them, by age and by
  texture, with sampled draws reading keys no title slot names. Fix after the run names the class.

## 2026-12-03 C2CH: core 2's view pool took live keys' slots on long play
- core2drive1 and core2explore1 broke when the pool's fresh slots ran out (452 s, 893 s) and the
  clock began taking quiet slots, live keys' included. drive1's checks: "a slot not made" 0 in
  every line until 07:44:12, 2-22 in every line from 07:44:18. Slots the let-go freed
  (~243,000 keys in 983,351 slots by then) were never reused: only fresh slots, then the clock.
- Now: slots whose key went (let-go, released objects) are reused, oldest first, once quiet; a
  live key's slot is never taken (`VICTORY_CORE2_POOL_EVICT=1`: the old clock;
  `VICTORY_CORE2_POOL_SLOTS=<n>`: a smaller pool). Checks count records whose slot holds another
  view, by how the slot was taken. Unconfirmed in a run.

## 2026-12-02 Docs audit: the host heap's cut is at 475,711
- descriptors.md still said a capped heap reserves 2^18 dynamic slots and title slots from
  737,855 on have no host slot. Since 2026-12-01 it reserves 2^19 (`CAPPED_DYNAMIC`): run
  c1nobvh logs `count=1245184 host_slots=475711 dynamic=524288`. 737,855 is the cut only with
  `VICTORY_DYNAMIC_SLOTS=262144`; the open risk's range is 475,711..1,245,183.

## 2026-12-01 The host view heap cap measured (black textures suspect)
- Suspect: title slots past 737,855 have no host slot. Measured on the 5090: the heap cap is
  1,000,000 (`MaxViewDescriptorHeapSize`); `title_slot_past_host_heap` 0 in play;
  `view_written_past_host_heap` ~54,800 (the per-draw table ring, rebuilt per draw from records).
- Not the cause; a remap cannot fit the ring. The real causes of black boxes and missing NPC skin
  were pipeline state (see history/shaders.md 2026-12-01) and two wave32 faults.
- Kept: the counters. Open: computed-index views past the cut, never measured.

## 2026-11-30 Shaders pick their own descriptors (`VICTORY_SHADER_VIEWS`): seven rounds, parked
- Stage 0 svc1 go; stage 1 abSV1b card +1.57 ms, frame −0.24: go. Stage 2 (host index in a
  fourth record word): abSV2b blue noise (long-lived views evicted, VRAM 23.4 GB); abSV2d right,
  −0.97 but even with default (defD); round 4 black on arm (key table entry order); round 5
  bucket copies 55.75 ms a frame; round 6 (ReBAR table in place) abSV2h −1.40, even with defH;
  round 7 memo abSV2j −0.73 with black boxes and flashes the user saw live.
- Why it failed: the per-entry scan (~140,000 entries a frame) costs nearly what per-draw tables
  did. Patches sv2b/sv2e/sv2g/sv2i in `E:\VictoryRecord`. Topic: descriptors.md.

## 2026-11-30 Table-builder hook designed; renderer port #2 measured instead (port2ab)
- Design (`VICTORY_TABLE_HOOK`, never built): patch the two 12-byte builder wrappers, report each
  table (address, size, source keys). Could replace the ring's write-watch asking and draw-time
  record reads, not per-entry obligations (stage 2 showed those cost as much). Best case a few ms.
- Port #2 (`VICTORY_PORT_DESCRIPTORS=1`) already marked slots in the same builders; given an in-run
  use switch (`VICTORY_PORT_DESCRIPTORS_USE`). port2ab: asking 5-7 -> 0.2-0.4 ms, frame +2.17 ±
  0.62 ms, 8-192 records a frame missed. Kept off: no gain, correctness gap.
- Traps kept: coverage (the ring's 8 other callers), reports drained at the title's
  `ExecuteCommandLists`, table reuse across draws, ring wrap needs chunk generations.

## 2026-11-30 Inlined descriptor writes: nothing to hook
- The title calls `create_cbv`/`copy_simple` out of line (device byte +0x18 set). The heaps' watch
  is for the engine's own byte writes (the builders). See topics/title.md.

## 2026-11-29 Root constants (Phase A, `VICTORY_FSPX_CONSTANTS=1`): what was tried
- Canaries `2b07372c798f3cfb` (Constants x3 + `CONSTANT_ALIAS`, `{s7,0}+(s6<<5)`) and
  `87bf9e3f2bf2f052` (Constants + `ResourceHeap`); ~300 computes in `bis-const.txt`; faces and
  hair broke with it on.
- `CONSTANT_ALIAS` misaligned -> `slot<<5` in `draw.rs` did not fix faces. The alias almost never
  rebuilds the console VA (`offset=None`). For `2b` k=2: leftover words `[0x18000020, 17, 9937,
  9936]` or fresh len-2 `[0x18000020, 17]` (Constants wiped by `State::reset` or a Table/View on
  the slot, then 2 dwords rewritten).
- `VICTORY_ALIAS_LOG` (per-draw sets need `VICTORY_ALIAS_LOG_SETS=1`); `VICTORY_ALIAS_ZERO=9937`
  coded, unverified. Dead ends: corrupt `pix\frame-80.wpix`, `VICTORY_LIVE_SKIP` bisects (LIVE_SKIP
  is not a refusal; stale UAVs).

## 2026-11-27 Root constants: two real binding faults fixed, faces still mangled (later: 0x1c8)
- fresh1/fresh-noconst refusals: off 1,469 "unknown root type", 188 two terms, ~117 lane-mask; on
  959 "descriptor changed after loading", 188, 82 high half, ~192 lane-mask, 16 at 0x1c8.
- `2b07372c` read the 174 MB geometry pool (slot 17, an SRV) through a 64 KiB CBuffer view:
  `lower.rs` `slot_word` took only `ResourceHeap`; a `CONSTANT_ALIAS` table is heap-wide now.
- A2: an FSPX program's last inferred Constants dword is the driver's heap pointer (the title
  writes 2 dwords, never 3): `draw.rs` `user_value` `CONSTANT_ALIAS` -> `found.unwrap_or(0)`;
  `slot<<5` fallbacks and `VICTORY_ALIAS_ZERO` removed. Open idea (A4): such an SGPR as `ResourceHeap`.
- heapraw, cutmark: faces still mangled; the causes were the 0x1c8 register block and 0x1b8
  pipelines (history/picture.md). Lesson: two correct non-causal fixes in a row; use a
  producer->consumer differential, not one hypothesis at a time.
