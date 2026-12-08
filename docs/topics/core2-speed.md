# Core 2: the frame budget and the levers toward 30 fps

Where a core 2 frame's time goes now, by the runs' own figures, and what each remaining lever
could give, worked out from the frame model. Figures name their run; "inferred" marks arithmetic
or reading of the code, not a measurement. Frame model: [core2.md](core2.md) "Frame model";
the chain's parts: [core2-chain.md](core2-chain.md).

## The budget (check2 and check3, release, downtown, key-lento and beach, world medians)

- Frame 45.5-47.9 ms (19.6-21.1 fps). `R` 26.9-27.4, `C` (the chain) 61.3-64 median,
  68.5 mean. (runs check2, check3)
- The chain, as means (check3): waiting for its pass 9.5 + the pass 16.7 + sends 3.9 + the card's
  run 34.6 + the finisher 1.8 = 66.5 against `chain_mean` 68.5. (run check3)
- The card is busy 25.2 ms a frame and idle 24.5, of which 23.7 waiting for work (check3 card
  split). The title's lists are 24.3 of the busy time; ours 4.6 in all. 74 % of the frame's card
  work is given in the last 5 ms before the present (check2). The card is not the limit; the
  chain feeds it late and in series. (runs check2, check3)
- The pass: 23 ms when synced (watch 4.6, guards 4.3, diffs 8.3 over ~21,700 pages of which
  ~12,600 put nothing, exact ranges 1.6, textures 4.6). Beside busy threads a pass is 3.7 times
  slower than alone: the resets' and protections' TLB flushes reach every busy core (C2PACE
  round 6, release bench). (run check2)
- `R`: the render thread's main part ~4, the subrenders' bursts ~20 (ours ~11: list calls), the
  slowest subrender is whichever pulls the heaviest phase (the title's ring, FUN_1443c4140).
- Recording cost: 4.7 us an indirect execution (check2: 4,128 a frame), of it D3D12 ~1.9 us
  (the driver's) and rt cores 4-20 ms a frame in RT windows. (runs pace2, check2)

## What 30 fps needs (inferred from `F = (C + R) / 2` while `C > R`)

- 33 ms a frame needs `C + R <= 66`: with `R` at 27, `C` at most ~39, about 27 ms off today's
  mean chain. Once `C <= R`, `R` bounds the frame and the subrenders' list calls come next.

## The levers, ranked by what they could give (inferred unless a run is named)

1. **The chain's wait, 9.5 ms mean** (median 0): tokens put while the sync thread waited behind
   held submissions (core2-chain.md). C2PACE round 6 split it by size (`wait_ge10`) and added the
   sync thread's lag behind a present (`present_lag_ms`); the next run names it. Up to ~9 ms of `C`,
   ~4.5 of `F`. Low risk.
2. **The card's run in the chain, 34.6 ms against 25.3 executing**: ~9 ms between the sends and the
   finisher's look that the card is not executing the title's lists (check3). Candidates to
   measure first: the pacer's `Wait` for the beat's fence is on the host's direct queue
   (`core2/present.rs` `execute`), so every list sent after a held picture waits behind it; but
   pace2's in-run turns put the pacer's whole cost at ~1 ms a frame (6.5 on routes), so it is at
   most a small part. Then our read-back and picture lists ahead of the title's, and the
   finisher's polling period. Up to ~9 ms of `C`. Low to medium risk.
3. **The pass, 16.7 ms mean**: fewer pages under the watch and guards (pages that put nothing for
   many frames). C2PACE round 7's release benches beside 12 busy threads: joining protections
   saves under 0.1 ms, and moving them after the sends (`VICTORY_CORE2_LATE_GUARDS`, off) took
   0.6 ms off the pass but added 6.9 to the late work. The write watch's cost is its walk: 48
   chunks 2.46 ms against 0.48 for only the card-read set's 77 blocks of 2 MiB; the run's `kc_*`
   line (`kc_set_blocks` against `kc_asked_blocks`) says what that would give in the game.
   Halving the pass: ~8 ms of `C`. Medium risk (the page check must stay 0).
4. **Levers 1-3 together**: `C` ~66 → ~40, frame ~33 ms (inferred). That is the 30 fps line
   without changing what the title is promised.
5. **A second frame in flight (largest, highest risk)**: set the title's frame token when a
   frame's lists are sent instead of when the card finished them, so the next frame's pass runs
   while the card runs this one; `C` would lose the card's ~34 ms (inferred `F` ~27-30 ms, bound
   by `R` and the card). What it would take, from the code and the title:
   - the pass writes title pages into arena pages the card reads in place (GPU-upload heaps,
     core2-sync.md "The arena"), so pages put while the card still reads the frame before would
     need a staged copy queued behind it (in queue order), not a write in place;
   - the throttle's ring of 4,096 deferred releases (title.md "The frame throttle") frees memory
     when the token says the frame is done: every arena page, view and pool page freed that way
     would need our own hold until the card passes it (as CRASH3 and CRASH7 hold theirs);
   - read-backs would land a frame later than the title expects (terrain feedback, particle
     counts): each ring would need checking.
   Not to be tried before levers 1-3 are measured: a fault here is a device loss.
6. **The card's own time, 25 ms busy**: the ray-query and lighting compute programs lead
   (776d835d, 6d7fe774, f22a76fc, 191ecaed: 0.4-1.3 ms a call, check3). Matters once the chain no
   longer hides it. Render size is 2580x1080 for a 3440x1440 window; DLSS SR exists in core 1 only
   (display.md).
7. **`R`, 27 ms**: our ~11 ms of list calls in the subrenders' bursts (4.7 us an indirect
   execution); bounds the frame only after `C <= R`.

## Smoothness (check3)

- Hitches: 148 frames over 100 ms and 666 over 50 ms in 136 s of segments; most in travel and
  route segments (teleports and streaming). Drops while pipelines are made: 0.0-0.4 draws a frame,
  a different program each window (the Key Lento road patch of check2 was one, gone in check3).
  The pipeline book (`VICTORY_PIPELINE_BOOK=1` in a run, then a warm) puts those pipelines in the
  library; 1,549 of the early list were missing from it at the last warm.
- No shader that fails to translate (2,880 refused keys, all compute) was bound in check3.
