# DLAA: every pixel rendered, and the tensor cores

DLAA is NVIDIA's DLSS network with nothing to upscale: the title renders every pixel of the output, and the network only smooths and steadies
it. Sizes and models of all modes: [display.md](display.md). Ray Reconstruction: [ray-reconstruction.md](ray-reconstruction.md).

## Where it is

- F10 > Picture > Render resolution (upscaler): `native (DLAA)` with DLSS and with DLSS Ray Reconstruction, `native (FSR Native AA)` with FSR
  (`dlss::native_name`). Apply is enough, as for every render size: the title makes its targets anew at a frame reset.
- In `settings.ini` it is `upscaler_mode = native`; `dlaa` is read as the same. For one run: `LARP_UPSCALER_SCALE=dlaa` (or `native`, or `1`).
- F3 says "DLAA" as the mode. The log says it as the feature is made: `mode="DLAA"`, `perf_quality=5`, render and output size.
- NVIDIA's mode is DLAA from 98 % of the output a side (`perf_quality` in `crates/larp-gpu/src/dlss.rs`). The render size stands on a grid of 16
  pixels, so 1920x1072 to 1920x1080 is DLAA too.
- **No DLAA above 4096 pixels a side:** the title's tile lists hold no more. 4296x1800 renders 4096x1712 and is upscaled by the rest; the menu says so.

## What it costs the card

The network by itself at 3440x1440, nothing else on the card (card test `dlaa_on_the_tensor_cores`, 2026-12-28, ms a run, two rounds). What the
title itself pays for 2.25 times the pixels comes on top.

| | DLAA (3440x1440) | Quality (2288x960) |
|---|---|---|
| DLSS, model M (the default) | 2.22, 2.27 | 1.18, 1.14 |
| DLSS, model K | 0.75, 0.70 | 0.74, 0.67 |
| DLSS Ray Reconstruction | 4.96, 5.01 | 2.43, 2.39 |

In the game (c3dlaa2, 2026-12-28: suburbs-south, output 3440x1440, Ray Reconstruction with raw reflections, frame generation off, a pass each):

| | DLAA | Quality |
|---|---|---|
| Frame: standing, looking round, moving | 40.8, 37.0, 42.5 ms | 39.8, 35.2, 41.8 ms |
| Card busy a frame (middle of eight 5 s windows) | 33.4 ms | 23.3 ms |
| of it Ray Reconstruction | 4.2 to 4.5 ms | 2.2 ms |

- So DLAA takes 10 ms more of the card and 1 to 2 ms more of the frame: at Quality the processor sets the frame and the card has time over (63 % busy
  on the panel). At DLAA the two are about even: processor-bound looking round, card-bound moving (91 and 99 % busy). With a faster processor, or
  frame generation on, the card sets it (inferred, not measured).
- Changing the size stands the picture still for 2 to 4 s once, while the title makes its targets anew (its frame reset; the run's WARN lines).

## The tensor cores

Where the network runs is NVIDIA's library's choice: it takes no switch for it, and we have none. The driver tells no program of a GeForce card
how busy the tensor cores are (`nvidia-smi` shows "-"); Nsight Systems' counter set `gb20x` has it as "Tensor Active".

Measured 2026-12-28 on the RTX 5090 beside the same card test, 10,000 samples a second, 1.3 s a step:

| Step | Tensor cores busy | Shader units busy |
|---|---|---|
| nothing | 0.00 % | 0.2 % |
| an ordinary program, before and after | 0.00 %, 0.00 % | 84 %, 83 % |
| DLSS DLAA, model M | 42.7 % | 80 % |
| DLSS DLAA, model K | 16.6 % | 60 % |
| DLSS Quality, model M | 32.4 % | 75 % |
| DLSS Quality, model K | 17.4 % | 59 % |
| DLSS Ray Reconstruction, DLAA | 47.3 % | 79 % |
| DLSS Ray Reconstruction, Quality | 39.1 % | 76 % |

- So DLAA's network runs on the tensor cores, with plain DLSS and with Ray Reconstruction. The programs without a network leave them at nothing.
- The share is of the time in which the test ran nothing but the network. In the game it is a share of the few ms the network has in a frame.
- Not sampled in the game: it calls the same library with the same mode (the log's line).

## What has been seen, and what not

- Plain DLSS at 3440x1440 in the game: made as DLAA in December's runs (c3lmb34 to 39, dlss5fix3: `perf_quality=5`).
- Ray Reconstruction at 3440x1440 in the game: c3dlaa2, `mode="DLAA"`, 978 of 978 dispatches in the flight ran, each with its hit distance and raw
  reflections. Its picture is whole, and power lines that are jagged at Quality are clean lines (one daylight place, clear weather).
- c3dlaa1 was meant for it and was none: the benchmark's settings ask for 4296x1800, so it rendered 4096x1712 upscaled. It worked there too, 49 to 50 ms
  moving against 42.5 at Quality. A run for DLAA names its output: `VICTORY_WIDE=3440x1440`.
- Not seen: night, rain, indoors, and frame generation on top.
- The run: `Run-Bench.ps1 -Spots suburbs-south -Passes 2 -Shots` with
  `VICTORY_WIDE=3440x1440;LARP_UPSCALER=3;LARP_DLSS_TURNS=1:M,0.667:M;LARP_CARD_TIMES=1`: the first pass at DLAA, the second at Quality.

## Measuring again

The sample needs the user's OK ([core3-card.md](core3-card.md) "Counter samples"). Run the card test under `nsys profile -t none -s none
--cpuctxsw=none --gpu-metrics-devices=0 --gpu-metrics-set=gb20x --gpu-metrics-frequency=10000` with `LARP_TENSOR_OUT=<file>`, export the sample as
sqlite, then `python probes\tensor.py <file> <sample.sqlite>`. It says "NOT SHOWN" when the steps without a network are not still.
