"""runlog on core 3's (larp's) logs (C3BENCH): synthetic lines in larp's format.

  python probes\\test_runlog_larp.py
"""
from __future__ import annotations

import os
import sys
import tempfile
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import runlog  # noqa: E402

FRAME = ("{t}  INFO larp_gpu::host: {fps} fps, {ms} ms/frame (0.1 ms preparing: copies 0.0 ms 0.0 MB; 0.2 ms on the GPU; "
         "0.0 ms copying back 0.0 MB), {draws} draws/frame; dropped per frame: 0 without a host pipeline ({making} being made), "
         "12 indirect executions")
PRESENTS = ("{t}  INFO larp_gpu::host: times between presents over 248 frames: shortest 7.1 ms, median 16.7, 95th percentile 25.4, "
            "99th 177.9, longest 576.6; change from one to the next: median 1.1 ms, 95th percentile 27.6, largest 523.9")


def stamp(s: int) -> str:
    return f"2026-12-06T01:{s // 60:02d}:{s % 60:02d}.039480Z"


def log(lines: list[str]) -> str:
    fd, path = tempfile.mkstemp(prefix="probe-c3test-", suffix=".log")
    with os.fdopen(fd, "w", encoding="utf-8") as f:
        f.write("\n".join(lines) + "\n")
    return path


class LarpLog(unittest.TestCase):
    def setUp(self):
        lines = ["build          unknown (b99f)", "mod menu       Z-ROX trainer linked (100 KiB at +0x1000, hook at +0x2000): F4"]
        # The pipeline load and the loading screen (a few draws), then the world from 20 s.
        lines += [FRAME.format(t=stamp(5), fps="61.9", ms="16.1", draws=3, making=39591),
                  FRAME.format(t=stamp(10), fps="60.0", ms="16.7", draws=14, making=0)]
        for k, s in enumerate(range(20, 60, 5)):
            lines.append(FRAME.format(t=stamp(s), fps=f"{22 + k % 3}.0", ms="43.0", draws=5000 + k, making=0))
            lines.append(PRESENTS.format(t=stamp(s)))
        lines += [
            f"{stamp(30)}  WARN larp_gpu::streamline: frame over 100 ms: 120.5 ms",
            f"{stamp(35)}  WARN larp_gpu::streamline: frame over 100 ms: 133.0 ms",
            f"{stamp(40)} ERROR larp_gpu::regions: a window of title memory made partly over a buffer the card owns at 0x1234",
            f"{stamp(41)}  INFO title: zrox: [  41.000] bench: segment 1 1 downtown travel 0",
            f"{stamp(45)}  INFO title: zrox: [  45.000] bench: end 1 bumps=0 off=0 player=(1.0, 2.0, 3.0)",
            f"{stamp(45)}  INFO title: zrox: [  45.000] bench: segment 2 1 downtown look 10.0",
            f"{stamp(55)}  INFO bench: result seq=2 pass=1 spot=downtown phase=look secs=10.0 frames=230 span_ms=10000.0 sum_ms=10010.0 "
            "check=ok avg_ms=43.48 p50_ms=42.00 p90_ms=50.00 p99_ms=80.00 max_ms=120.00 low1_fps=10.0 low01_fps=8.3 hitch50=12 hitch100=1 "
            "unshown=0 flips_pct=60 change_ms=3.00 card_p50_ms=- card_flips_pct=- card_change_ms=- card_unknown=230 step_flips_pct=- "
            "step_change_ms=- step_card_ms=- step_lag=- loading_frames=0 paced_pct=0 shown_per_frame=2.00 front_pct=100 gpu_ms=- draws=5003 "
            "drops=- vram_gb=20.10 vram_delta_gb=0.10 vram_budget_gb=30.00 ram_gb=18.00 ram_delta_gb=0.00 pipelines_building=0/0 plan=as_planned",
            f"{stamp(58)} ERROR larp_gpu::host: host GPU device removed after 3 submissions sent ahead of 40 lists; device removed: 0x887A0006",
            "thread 'render' panicked at crates/larp-gpu/src/host.rs:1360:5:",
            "the device was removed",
        ]
        self.path = log(lines)

    def tearDown(self):
        os.remove(self.path)

    def test_frame_and_presents_lines_are_read(self):
        run = runlog.Run(self.path)
        larp = [d for _t, n, d in run.records if n == "larp"]
        self.assertEqual(len(larp), 10)
        self.assertEqual(larp[0]["fps"], 61.9)
        self.assertEqual(larp[0]["being_made"], 39591)
        self.assertEqual(larp[2]["draws"], 5000)
        self.assertEqual(larp[2]["gpu_ms"], 0.2)
        self.assertEqual(larp[2]["indirect"], 12)
        pres = [d for _t, n, d in run.records if n == "presents"]
        self.assertEqual(len(pres), 8)
        self.assertEqual((pres[0]["pr_n"], pres[0]["pr_med"], pres[0]["pr_p99"], pres[0]["pr_chg_max"]), (248, 16.7, 177.9, 523.9))
        # The world: 5 s after the first window drawing 1,000 or more a frame (20 s from 01:00:05).
        self.assertEqual(run.world_start(None), 20)

    def test_summary_lists_every_error_raw_and_warn_kind_and_the_removal(self):
        s = runlog.summary(self.path)
        self.assertIn("windows of 5 s", s)
        self.assertRegex(s, r"\n  fps +2[234]")
        self.assertIn("DEVICE REMOVED at 53 s", s)
        self.assertIn("ERROR larp_gpu::regions: a window of title memory", s)
        self.assertIn("ERROR larp_gpu::host: host GPU device removed after #", s)
        self.assertIn("RAW (unstamped): thread 'render' panicked", s)
        self.assertIn("2x (first at 25s) WARN larp_gpu::streamline: frame over # ms", s)
        # Errors before warnings.
        self.assertLess(s.index("ERROR larp_gpu::regions"), s.index("WARN larp_gpu::streamline"))

    def test_series_and_bench_read_larp_lines(self):
        series = runlog.series(self.path)
        self.assertIn("pr_med", series)
        self.assertIn("draws", series)
        b = runlog.bench(self.path)
        self.assertIn("downtown", b)
        self.assertIn("43.48", b)


SIXTY = ("{t}  INFO larp_gpu::sixty: sixty: window_s=5.00 frames=100 frame_ms={ms} pres_check=ok | rec_n=8 rec_max=16.0 "
         "wait_render=20.0 render_rest=3.0 wait_check=ok top_render=0x1443c3d5d:12.0,0x142474740:2.0 | rec_items=300.0 "
         "rec_active=30.0 rec_check=ok | sub=steps:6.0,execute:3.0 sub_check=ok | d3dbg={bg_ms} bg={bg} | cpu_check=ok "
         "| card_check=ok card_title=13.5 rec_span_share=0.82 | pso_title=0.00 pso_loaded=0.00 pso_made=0.00 pso_here=0.00 "
         "pso_ms=0.00 | split_d3dbg=0.0/0.0/1.0/20.0/100.0/60.0/0.0/9.0 split_rec=10.0/40.0/8.0/5.0/15.0/0.0/0.0/2.0/25.0 "
         "park_rec=180.0 split_cov=0.98 kern=0.5/9.0/1.0/0.1/5.0 park_check=ok | hot_d3dbg=nvgpucomp64+0x1000:50.0,"
         "nvwgf2umx+0x2000:30.0 | parks_rec=o/ntdll+0x161dc0<title@0x1443c421e:150.0,i/ntdll+0x1659b0<larp+0x10:4.0 "
         "line_rec=larp+0x3c4420:2.0 line_fn=larp+0x3c4000/larp+0x3c4420:1.50,larp+0x3c4000/larp+0x3c4440:0.50,larp+0x500000/larp+0x500020:0.25 | bound=chain largest=card bound_share=0.50 flights=1 flights2_share=0.00")


class SixtyLines(unittest.TestCase):
    """(C3SIXTY) `runlog.sixty`: medians per switch state, the parts and the checks."""

    def setUp(self):
        lines = [FRAME.format(t=stamp(5), fps="20.0", ms="50.0", draws=5000, making=0)]
        for k, s in enumerate(range(10, 50, 5)):
            off = k % 2 == 1
            lines.append(SIXTY.format(t=stamp(s), ms="40.0" if off else "50.0", bg="off" if off else "normal",
                                      bg_ms="5.0" if off else "190.0"))
        self.path = log(lines)

    def tearDown(self):
        os.remove(self.path)

    def test_states_parts_and_checks(self):
        s = runlog.sixty(self.path, after=0)
        self.assertIn("8 sixty lines", s)
        self.assertIn("checks off: none", s)
        head = next(line for line in s.splitlines() if line.startswith("field"))
        self.assertIn("bg=normal flights=1", head)
        self.assertIn("bg=off flights=1", head)
        frame = next(line for line in s.splitlines() if line.startswith("frame_ms")).split()
        self.assertEqual(frame[1:], ["50.00", "40.00"])  # normal, off (sorted by name)
        self.assertIn("steps 6.0, execute 3.0", s)
        self.assertIn("0x1443c3d5d 12.0", s)
        self.assertIn("nvcomp 60.0", s)
        self.assertIn("nvgpucomp64+0x1000 50.0", s)
        # (round 3) the chain and its largest part, the parked class, where threads stand, kernel time.
        self.assertIn("bound: chain 8; largest part: card 8", s)
        self.assertIn("other 2.0 parked 25.0", s)
        self.assertIn("o/ntdll+0x161dc0<title@0x1443c421e 150.0; i/ntdll+0x1659b0<larp+0x10 4.0", s)
        self.assertIn("kernel time (ms a frame): render 0.5 rec 9.0", s)
        self.assertIn("larp+0x3c4420 2.0", s)
        # (round 6) the heaviest functions' blocks, the heaviest function first.
        fn_lines = [line for line in s.splitlines() if " line_fn " in line and line.startswith("[bg=normal")]
        self.assertEqual(len(fn_lines), 2)
        self.assertIn("line_fn larp+0x3c4000", fn_lines[0])
        self.assertIn("2.0 ms of them", fn_lines[0])
        self.assertIn("larp+0x3c4420 1.50; larp+0x3c4440 0.50", fn_lines[0])
        self.assertIn("larp+0x500020 0.25", fn_lines[1])
        card_title = next(line for line in s.splitlines() if line.startswith("card_title")).split()
        self.assertEqual(card_title[1:], ["13.50", "13.50"])


ROUND4 = (" cuts={cuts} rec_spans=1.00 rec_span_items=58.0 rec_long={long} rec_long_share=0.20 rec_long_rank=0.90 "
          "rec_long_start=0.70 rec_solo=4.0 rec_tail=3.0 rec_even=24.7 span_check=ok marks=900 marks_skipped={skipped} "
          "feed_n=40 feed_held=0.30 feed_mb=1.20 sysc_rec=ntdll+0x32750<larp+0x20<title@0x1443c4370:4.0")


class SixtyCuts(unittest.TestCase):
    """(C3SIXTY round 4) `runlog.sixty`: the cuts' state groups the lines; span fields; sysc_rec."""

    def setUp(self):
        lines = [FRAME.format(t=stamp(5), fps="20.0", ms="50.0", draws=5000, making=0)]
        for k, s in enumerate(range(10, 50, 5)):
            on = k >= 4
            lines.append(SIXTY.format(t=stamp(s), ms="45.0" if on else "50.0", bg="none", bg_ms="5.0") +
                         ROUND4.format(cuts="marks" if on else "none", long="8.0" if on else "9.0",
                                       skipped="700" if on else "0"))
        self.path = log(lines)

    def tearDown(self):
        os.remove(self.path)

    def test_cuts_group_and_span_fields(self):
        s = runlog.sixty(self.path, after=0)
        self.assertIn("checks off: none", s)
        head = next(line for line in s.splitlines() if line.startswith("field"))
        self.assertIn("cuts=marks", head)
        self.assertIn("cuts=none", head)
        frame = next(line for line in s.splitlines() if line.startswith("frame_ms")).split()
        self.assertEqual(frame[1:], ["45.00", "50.00"])  # marks, none (sorted by name)
        long = next(line for line in s.splitlines() if line.startswith("rec_long ")).split()
        self.assertEqual(long[1:], ["8.00", "9.00"])
        skipped = next(line for line in s.splitlines() if line.startswith("marks_skipped")).split()
        self.assertEqual(skipped[1:], ["700.00", "0.00"])
        self.assertIn("sysc_rec", s)
        self.assertIn("ntdll+0x32750<larp+0x20<title@0x1443c4370 4.0", s)


class SixtyPasses(unittest.TestCase):
    """(C3SIXTY round 5) `runlog.sixty_passes`: one cuts state a pass, the same segments paired."""

    def setUp(self):
        states = ["none", "marks+feed", "marks+feed", "none"]
        # avg ms of look and route by pass: the cut 4-5 ms faster, the last baseline pass 1 ms slower.
        avg = {1: (40.0, 50.0), 2: (36.0, 45.0), 3: (36.0, 45.0), 4: (41.0, 51.0)}
        lines, seq = [], 0
        for p in range(1, 5):
            t = 100 * p
            lines.append(f"{stamp(t)}  INFO larp_gpu::sixty: sixty: cuts for bench pass {p}: {states[p - 1]}")
            seq += 1
            lines.append(f"{stamp(t)}  INFO title: zrox: [ 1.0] bench: segment {seq} {p} downtown travel 0")
            for phase, at, ms in (("look", t + 5, avg[p][0]), ("route", t + 20, avg[p][1])):
                seq += 1
                lines.append(f"{stamp(at)}  INFO title: zrox: [ 1.0] bench: segment {seq} {p} downtown {phase} 10.0")
                lines.append(f"{stamp(at + 12)}  INFO larp_gpu::sixty: sixty: window_s=5.00 frames=100 frame_ms={ms} "
                             f"rec_item_cpu={ms * 3} cuts={states[p - 1]}")
                lines.append(f"{stamp(at + 14)}  INFO bench: result seq={seq} pass={p} spot=downtown phase={phase} check=ok "
                             f"avg_ms={ms} p50_ms={ms - 1} p99_ms={ms * 2} plan=as_planned")
        lines.append(f"{stamp(500)}  INFO title: zrox: [ 1.0] bench: done")
        self.path = log(lines)

    def tearDown(self):
        os.remove(self.path)

    def test_segments_are_paired_by_pass(self):
        s = runlog.sixty_passes(self.path)
        self.assertIn("cuts by pass: 1 none, 2 marks+feed, 3 marks+feed, 4 none; baseline none", s)
        # look: 36 against (40 + 41) / 2; route: 45 against 50.5; the median of -4.5 and -5.5.
        avg = next(line for line in s.splitlines() if line.strip().startswith("avg ") and "-5.00" in line)
        self.assertIn("(n 2)", avg)
        frame = next(line for line in s.splitlines() if line.strip().startswith("frame_ms") and "-5.00" in line)
        self.assertIn("-5.50..-4.50", frame)
        floor = s.split("noise floor:", 1)[1]
        self.assertIn("+1.00", floor.splitlines()[1])


if __name__ == "__main__":
    unittest.main()
