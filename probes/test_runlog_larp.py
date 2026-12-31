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
# (C3OPEN) What the frame line ends with since the calls left out as asked are counted apart from the drops.
LEFT_OUT = ", {n} more left out as asked (LARP_SKIP_PIPELINES)"
PRESENTS = ("{t}  INFO larp_gpu::host: times between presents over 248 frames: shortest 7.1 ms, median 16.7, 95th percentile 25.4, "
            "99th 177.9, longest 576.6; change from one to the next: median 1.1 ms, 95th percentile 27.6, largest 523.9")


def stamp(s: int) -> str:
    return f"2026-12-06T01:{s // 60:02d}:{s % 60:02d}.039480Z"


def log(lines: list[str]) -> str:
    fd, path = tempfile.mkstemp(prefix="probe-c3test-", suffix=".log")
    with os.fdopen(fd, "w", encoding="utf-8") as f:
        f.write("\n".join(lines) + "\n")
    return path


class DeviceRemoval(unittest.TestCase):
    def evidence(self, lines, limit=4):
        path = log([f"{stamp(2)} INFO start: loading", *lines])
        self.addCleanup(os.remove, path)
        return runlog.gpu_loss(path, limit)

    def test_gpu_loss_preserves_driver_reason_distinct_from_dred_failure(self):
        report = ("host GPU device removed after 11 submissions sent ahead of 124 lists; tile mappings: "
                  + " [maps geometry ranges 1 tiles 64]" * 64 + "; no breadcrumbs (unsupported (0x887A0004))")
        end = report + "; device removed: GPU unresponsive (0x887A0006); no debug layer messages (unavailable)"
        text = self.evidence([
            f"{stamp(66)} WARN larp_gpu::host::lost: card wait: the relay has waited 4 s; graphics: sent 16505, "
            "done 16490: stands in or before 16491, copy: sent 655, done 654: stands in or before 655",
            f"{stamp(75)} ERROR larp_gpu::host: the run ends: {report}",
            f"{stamp(75)} ERROR larp_gpu::host: device removal: the submitting thread was between submissions, "
            "of 0 lists, for 13172.8 ms; pipelines: no creation running; objects let go at once 1",
            f"{stamp(75)} ERROR larp_gpu::host: {end}", "larp: host GPU failure: " + end])
        self.assertIn("GPU failure at 73 s", text)
        self.assertIn("Reason: GPU unresponsive (0x887A0006)", text)
        self.assertIn("DRED: no breadcrumbs (unsupported (0x887A0004))", text)
        self.assertIn("stands in or before 16491", text)
        self.assertIn("13172.8 ms", text)
        self.assertNotIn("maps geometry", text)
        self.assertEqual(text.count("0x887A0006"), 1)

    def test_gpu_loss_checked_execution_order_and_closest_marker(self):
        head = f"{stamp(8)} ERROR larp_gpu::host: "
        phase = head + "landing at the removal"
        lines = [
            phase + ": 2 flights, oldest first (the order they land in): submissions [72, 73]",
            phase + ", submission 72 (graphics queue, fence 301), list 7 (1 of 2 as they run): pipelines {}",
            phase + ", submission 72 (graphics queue, fence 301), list 3 (2 of 2 as they run): pipelines {}",
            phase + ", submission 73 (copy queue, fence 99), list 0 (1 of 1 as they run): 2 commands noted, pipelines {}",
            head + 'host GPU device removed after 2 submissions sent ahead of 3 lists; page fault at 0x1234; '
            'inside freed ["lost target (type 9)"]; breadcrumbs (done/count, list) ["2/2 Some(0)", '
            '"0/4 None", "8/18 Some(1)"]; a list stopped at command 0 of 4 (op 4), its pipelines {"idle"}; '
            'a list stopped at command 8 of 18 (op 5), commands 5..10 between its barriers:; '
            'command 6 (op 7): draw; command 8 (op 5): dispatch cs 0xabcdef; device removed: 0x887A0005; '
            'debug layer: invalid descriptor']
        text = self.evidence(lines, limit=1)
        self.assertIn("order checked", text)
        self.assertIn("GPU page fault at 0x1234", text)
        self.assertIn('inside freed ["lost target (type 9)"]', text)
        self.assertIn("list 1 (submission 72 graphics fence 301 list 3) 8/18 op 5", text)
        self.assertIn("command 8 op 5: dispatch cs 0xabcdef", text)
        self.assertIn("Debug layer: invalid descriptor", text)
        self.assertNotIn("idle", text)
        for incomplete in [lines[:1]+lines[2:], lines[:-1]+[lines[-1].replace("0 of 4", "1 of 4")],
                           lines[:-1]+[lines[-1].replace("ahead of 3", "ahead of 4")]]:
            text = self.evidence(incomplete)
            self.assertNotIn("(submission 72", text)

    def test_gpu_loss_dred_probe_and_refusal_are_not_removals(self):
        h = f"{stamp(5)} INFO larp_gpu::host::dred: C3HUNT DRED: "
        text = self.evidence([h + "settings before device required=true forced=true hr=0x00000000",
                              h + "device probe required=true ready=false data1=true hr=0x00000000 "
                                  "breadcrumbs=0x887a0004 page_fault=0x887a0004",
                              h + "startup refused (LARP_DRED_REQUIRED=1): DRED settings forced=true"])
        self.assertIn("No GPU device removal", text)
        self.assertIn("ready=false", text)
        self.assertIn("startup refused", text)
        self.assertNotIn("GPU failure at", text)

    def test_gpu_loss_dred_wrap_marker_and_missing_counter(self):
        report = ('host GPU device removed after 1 submissions sent ahead of 2 lists; DRED device state 3; '
                  'DRED page fault data unavailable (unsupported (0x887A0004)); '
                  'breadcrumbs (done/count, list) ["?/2 Some(0)", "65539/65542 Some(1)"]; '
                  'DRED list missing completion counter; DRED submission 72 fence 301 list 3 recording 18: '
                  'first unfinished command 65539 of 65542 (op 5), commands 65537..65540 between its barriers: '
                  'last marker at 65537: compute abc; command 65538 (op 5): compute abc; '
                  'command 65539 (op 5): no marker; device removed: 0x887A0006')
        head = f"{stamp(8)} ERROR larp_gpu::host: "
        phase = head + "landing at the removal"
        lines = [phase + ": 1 flights, oldest first (the order they land in): submissions [72]",
                 phase + ", submission 72 (graphics queue, fence 301), list 7 (1 of 2 as they run): pipelines {}",
                 phase + ", submission 72 (graphics queue, fence 301), list 3 (2 of 2 as they run): pipelines {}"]
        text = self.evidence(lines + [head + report])
        for fragment in ("DRED device state 3", "page fault data unavailable", "progress list 0 ?/2",
                         "list 1 (submission 72 fence 301 list 3 recording 18) 65539/65542 op 5",
                         "last marker at 65537: compute abc", "command 65539 op 5: no marker"):
            self.assertIn(fragment, text)
        self.assertNotIn("locations disagree", text)
        conflict = self.evidence(lines + [head + report.replace("list 3 recording", "list 4 recording")])
        self.assertIn("locations disagree", conflict)
        self.assertNotIn("list 1 (submission", conflict)

    def test_gpu_loss_dred_missing_history_and_unmatched_recording(self):
        text = self.evidence(['larp: host GPU failure: host GPU device removed after a submission of 2 lists; '
                              'breadcrumbs (done/count, list) ["0/70000 Some(0)", "2/7 None", "8/9 Some(1)"]; '
                              'DRED list 0 recording 24: first unfinished command 0 of 70000 (overwritten in breadcrumb ring); '
                              'DRED unmatched list Some(0xab): first unfinished command 2 of 7 (no command history); '
                              'DRED list 1 recording 25: first unfinished command 8 of 9 (op 12) '
                              '(DRED markers 6, notes 1, association unavailable)'])
        self.assertIn("list 0 recording 24) 0/70000 overwritten in breadcrumb ring", text)
        self.assertIn("unmatched list Some(0xab)) 2/7 no command history", text)
        self.assertIn("8/9 op 12 (DRED markers 6, notes 1, association unavailable)", text)

    def test_gpu_loss_distinguishes_empty_missing_wait_and_no_removal(self):
        self.assertIn("No GPU device removal", self.evidence(["nothing unusual"]))
        wait = f"{stamp(5)} WARN larp_gpu::host::lost: card wait: graphics: stands in or before 77"
        self.assertIn("No GPU device removal recorded. Last wait", self.evidence([wait]))
        raw = "larp: host GPU failure: host GPU device removed after a submission of 3 lists"
        self.assertIn("Reason: not reported", self.evidence([raw]))
        self.assertIn("DRED: empty breadcrumb list", self.evidence([raw + "; breadcrumbs (done/count, list) []"]))
        text = self.evidence([raw + "; no device-removed data from this D3D12; list 2 of 3, of its 1: sample program"])
        self.assertIn("no device-removed data", text)
        self.assertIn("recorded only: list 2", text)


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

    def test_calls_left_out_as_asked_are_read_and_older_lines_still_are(self):
        frame = {"fps": "22.0", "ms": "43.0", "draws": 5000, "making": 0}
        path = log([FRAME.format(t=stamp(5), **frame), FRAME.format(t=stamp(10), **frame) + LEFT_OUT.format(n=0),
                    FRAME.format(t=stamp(15), **frame) + LEFT_OUT.format(n=2)])
        try:
            larp = [d for _t, n, d in runlog.Run(path).records if n == "larp"]
            series = runlog.series(path, 0)
        finally:
            os.remove(path)
        self.assertEqual([d.get("left_out") for d in larp], [None, 0, 2], "an older line has no figure, which is not 0")
        self.assertEqual([d["indirect"] for d in larp], [12, 12, 12])
        self.assertRegex(series, r" indirect +left_out")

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


class Light(unittest.TestCase):
    """(C3NORT) The exposure's, the meter's and the openings' lines, as larp-hle and larp-gpu write them."""

    def setUp(self):
        gpu, hle = "INFO larp_gpu::shader_replace:", "INFO larp_hle::openings:"
        lines = [f"{stamp(0)}  INFO larp: start",
                 f"{stamp(20)}  INFO larp_hle::gameclock: clock: the save's world clock 09:00:00 applied as 12:00:00 (VICTORY_CLOCK, load 1)"]
        for s in range(21, 81):
            ev = 1.0 if s < 60 else 2.5
            lines.append(f"{stamp(s)}  INFO larp_hle::exposure: exposure: {s - 20}.0 s after the load, world clock 12:{s % 60:02d}, EV {ev:.3f} "
                         f"({'low' if s < 40 else 'high'}er is brighter), multiplier {0.5 * 2 ** -ev:.4e} (times 2^EV 0.5000), scene light 1.0000e0 2.0000e0 3.0000e0, "
                         + (f"EV the same bits for {s - 59} s, " if s >= 60 else "")
                         + ("checks FAILED" if s == 70 else "checks passed"))
        dark, lit = " ".join(["1.0000e1"] * 10), " ".join(["-"] + ["8.0000e1"] * 19)
        means = "; ".join(f"{name}: {dark} {lit}" for name in runlog.LIGHT_COLS[5:])
        lines.append(f'{stamp(80)}  {gpu} replacement counters: the rooms\' cells, about once a second since the last line (x) n=2 jumps=3 '
                     'values="2/176/25/0x123/0.5000/4500.0000 1/90/0/0x0/0.0000/0.3000"')
        lines.append(f'{stamp(80)}  {gpu} replacement counters: the room\'s mean light, about once a second since the last line (ray '
                     f'tracing off: the luma) n=3 values="0.5 0.6 0.7"')
        lines.append(f'{stamp(80)}  {gpu} replacement counters: the light on the screen, about once a second since the last line (C3NORT '
                     f'meter.hlsli: geometric means) n=30 means="{means}" points="10/11/12/13/14"')
        lines.append(f'{stamp(81)}  {gpu} replacement counters: the room\'s mean light, about once a second since the last line (x) n=4 values="9 9 9"')
        lines.append(f'{stamp(81)}  {gpu} replacement counters: the rooms\' cells, about once a second since the last line (x) n=0 jumps=5 far=2 '
                     'values=""')
        lines.append(f"{stamp(22)}  {hle} ray tracing off: the rooms' openings to the outside (the nearest to the camera first) n=1 used=false "
                     "instances=2 title_list=3 in_title_list=1 against_centre=0 differ=0 openings=instance 12 room 3 number 0x1a3 area 6.24 m2 "
                     "flags 0x0 state 0x4 place 0 tag 1")
        lines.append(f"{stamp(60)}  {hle} ray tracing off: the rooms' openings are used from now on (LARP_NORT_OPENINGS_AFTER) at 40.0 s after the load")
        self.path = log(lines)

    def tearDown(self):
        os.remove(self.path)

    def test_light_by_seconds_after_the_load(self):
        s = runlog.light(self.path)
        row = {int(line.split()[0]): line.split()[1:] for line in s.splitlines() if line.split()[0].isdigit() and len(line.split()) == 14}
        self.assertEqual(row[35][:1], ["1"])
        self.assertEqual(row[40][:1], ["2.5"])
        # phone59: the seconds the EV held its bits, the most of 5 s; none in the lines before the tail.
        self.assertEqual((row[35][1], row[40][1], row[55][1]), ("-", "5", "20"))
        # The meter's 30 values end at 60 s after the load: 31 to 40 s dark, one second without the pass, then lit.
        self.assertEqual((row[35][8], row[45][8], row[55][8]), ("10", "80", "80"))
        self.assertEqual(row[60][6], "0.7", "the room's mean: its last value at the line's time")
        self.assertEqual(row[35][6], "-")
        # The rooms' cells: the line's two values at 59 and 60 s; the camera in no room the second time.
        self.assertEqual((row[55][2:6], row[60][2:6]), (["291", "176", "0.5", "4500"], ["-", "90", "-", "0.3"]))
        # ghost59: a line without far= as before, one with it.
        self.assertIn("the camera's cuts since the start, by line: 60 s 3, 61 s 5 (far 2) (far: those over 4 m, which alone stop "
                      "34fb's seed)", s)
        self.assertIn("exposure: 60 lines, 1 with checks FAILED, EV 1 to 2.5 after the load, the EV the same bits for 21 s at most", s)
        self.assertIn("room_mean has 3 values, the line says 4: left out", s)
        self.assertIn("40 s ray tracing off: the rooms' openings are used from now on", s)
        self.assertIn("2 s openings: n=1 used=false instances=2 title_list=3 in_title_list=1 against_centre=0 differ=0: instance 12 room 3", s)

    def test_room_light_spread_by_window(self):
        # sky74: in one room at one clock, max / min of a 5 s window's seconds; a window of one second is left out.
        lines = [f"{stamp(0)}  INFO larp: start",
                 f"{stamp(20)}  INFO larp_hle::gameclock: clock: the save's world clock 09:00:00 applied as 12:00:00 (VICTORY_CLOCK, load 1)"]
        lines += [f"{stamp(s)}  INFO larp_hle::exposure: exposure: world clock 12:00, EV 1.000 (higher is brighter), checks passed"
                  for s in range(21, 81)]
        light = [20, 20, 20, 20, 20, 30, 20, 25, 20, 20]
        outside = [5000, 5000, 5000, 5000, 5000, 6000, 5000, 5500, 5000, 5000]
        values = " ".join(f"2/176/25/0x121/{a:.1f}/{b:.1f}" for a, b in zip(light, outside))
        lines.append(f'{stamp(80)}  INFO larp_gpu::shader_replace: replacement counters: the rooms\' cells, about once a second since '
                     f'the last line (x) n=10 jumps=3 values="{values}"')
        path = log(lines)
        try:
            s = runlog.light(path)
        finally:
            os.remove(path)
        self.assertIn("sky74: in one room at one clock, max/min of a 5 s window (2 windows): room_light median 1.25, 90 % 1, "
                      "at most 1.5 (55 s); outside median 1.1, at most 1.2", s)

    def test_summary_has_the_exposure_and_the_screen_s_light(self):
        s = runlog.summary(self.path, after=61)
        self.assertRegex(s, r"(?m)^  ev +2\.5 \[")
        self.assertRegex(s, r"(?m)^  scr_room_lit +80$")


class Counters(unittest.TestCase):
    """(ghost59) `runlog.counters`: a check across two blocks of one hash (34fb's 0x478 and 0x638)."""

    LINE = ("{t}  INFO larp_gpu::shader_replace: replacement counters since the start (C3NORT): the sums a replacement "
            "added, by name, and its self-checks hash=34fb51b8a0312e82 stage=\"compute\" byte={byte} binds=215 sums={sums} "
            "checks=none stated")

    def run_(self, blocks: list[tuple[int, str, str]], which: str) -> str:
        path = log([self.LINE.format(t=stamp(t), byte=byte, sums=sums) for t, byte, sums in blocks])
        try:
            return runlog.counters(path, which)
        finally:
            os.remove(path)

    def test_the_pairs_of_both_blocks_at_one_second(self):
        blocks = [(60, "0x478", "resolve_unsettled=10"), (60, "0x638", "resolve_now=9"),
                  # across a second's edge: +20 asked, +20 answered
                  (90, "0x478", "resolve_unsettled=30"), (91, "0x638", "resolve_now=29"),
                  # +1 asked, +2 answered (more than asked): a true CHECK
                  (120, "0x478", "resolve_unsettled=31"), (120, "0x638", "resolve_now=31")]
        for which in ("0x638", "0x478", "34fb51b8a0312e82"):
            s = self.run_(blocks, which)
            checks = [line for line in s.splitlines() if "CHECK" in line]
            self.assertEqual(checks, ["       CHECK resolve_now growth 2 > resolve_unsettled growth 1"], which)

    def test_no_check_where_one_block_is_absent(self):
        s = self.run_([(60, "0x638", "resolve_now=500"), (90, "0x638", "resolve_now=1500")], "0x638")
        self.assertIn("resolve_now=1500 (+1000)", s)
        self.assertNotIn("CHECK", s)


class Windows(unittest.TestCase):
    """(C3READY) `runlog.windows`: states that change every 5 s, compared at the same places."""

    def test_a_state_is_told_from_the_place_and_the_pass(self):
        import csv
        import tempfile
        # The path costs 30 to 50 ms, each pass 2 ms more than the last; state 2 is 3 ms faster.
        folder = tempfile.mkdtemp()
        old = runlog.LOGS
        runlog.LOGS = folder
        try:
            with open(os.path.join(folder, "bench-w-frames.csv"), "w", newline="") as f:
                w = csv.writer(f)
                w.writerow("seq pass phase ms interval_ms front cuts".split())
                for p in range(1, 8):
                    at = 0.0
                    while at < 40_000:
                        bits = 1 + (int(at // 5000) + p) % 3
                        ms = 30 + at / 2000 + 2 * p - (3 if bits == 2 else 0)
                        w.writerow([p, p, "route", f"{at:.3f}", f"{ms:.3f}", 1, bits])
                        at += ms
            with open(os.path.join(folder, "probe-w.log"), "w") as f:
                f.write(f"{stamp(1)}  INFO larp_gpu::sixty: sixty: cuts for bench pass 2: none (job workers lowered 13 to -1)\n")
            s = runlog.windows("w")
        finally:
            runlog.LOGS = old
            for name in os.listdir(folder):
                os.remove(os.path.join(folder, name))
            os.rmdir(folder)
        rows = {line.split()[0]: line.split() for line in s.splitlines() if line.strip().startswith("0x")}
        two, three = rows["0x2"], rows["0x3"]
        self.assertAlmostEqual(float(two[9]), -3.0, delta=0.25)
        # State 3 against 1 and 2.
        self.assertAlmostEqual(float(three[9]), 0.0, delta=0.25)
        self.assertAlmostEqual(float(three[12]), 3.0, delta=0.25)

    def test_two_spots_are_two_places(self):
        """(C3EHOOK) The same second of the same leg at another spot is another place: there a frame costs 20 ms more, and state 2 gains
        nothing. The states do not fall alike on both."""
        import csv
        import tempfile
        with tempfile.TemporaryDirectory() as folder:
            old, runlog.LOGS = runlog.LOGS, folder
            try:
                with open(os.path.join(folder, "bench-w-frames.csv"), "w", newline="") as f:
                    w = csv.writer(f)
                    w.writerow("seq pass spot phase ms interval_ms front cuts".split())
                    for p in range(1, 8):
                        for spot, more, gain in (("near", 0, 6), ("far", 20, 0)):
                            at = 0.0
                            while at < 25_000:
                                bits = 1 + (int(at // 5000) + p + (more > 0)) % 2
                                ms = 30 + more + at / 2000 - (gain if bits == 2 else 0)
                                w.writerow([p, p, spot, "route", f"{at:.3f}", f"{ms:.3f}", 1, bits])
                                at += ms
                with open(os.path.join(folder, "probe-w.log"), "w") as f:
                    f.write(f"{stamp(1)}  INFO larp_gpu::sixty: sixty: cuts for bench pass 2: none (job workers lowered 13 to -1)\n")
                s = runlog.windows("w").splitlines()
            finally:
                runlog.LOGS = old
        whole = next(line.split() for line in s if line.strip().startswith("0x2"))
        self.assertTrue(-6.0 < float(whole[9]) < 0.0, whole)
        for spot, gain in (("near", -6.0), ("far", 0.0)):
            i = next(i for i, line in enumerate(s) if line.strip() == f"at {spot} alone:")
            self.assertAlmostEqual(float(s[i + 1].split()[2]), gain, delta=0.25)


class Dropit(unittest.TestCase):
    """(C3DROPIT) `runlog.dropit`: the ports' lines, medians per bench pass."""

    def test_numbers_by_pass_and_failed_checks(self):
        lines = []
        for p, ms in ((1, 8.0), (2, 1.0)):
            t = 100 * p
            lines.append(f"{stamp(t)}  INFO larp_gpu::sixty: sixty: cuts for bench pass {p}: {'none' if p == 1 else 'pass'}")
            lines.append(f"{stamp(t + 5)}  INFO larp_gpu::dropit: c3dropit pass: frames=9 rec_ms=99.0 check=ok")
            for i in (20, 25, 30):
                lines.append(f"{stamp(t + i)}  INFO larp_gpu::dropit: c3dropit pass: frames=100 rec_ms={ms} late=0 check={'bad' if (p, i) == (2, 30) else 'ok'}")
            lines.append(f"{stamp(t + 30)}  INFO larp_hle::dropit: c3dropit cpu: cut=audio on={p - 1} xma_ms={ms} check=ok")
        path = log(lines)
        try:
            s = runlog.dropit(path)
        finally:
            os.remove(path)
        row = next(line.split() for line in s.splitlines() if line.strip().startswith("rec_ms"))
        self.assertEqual(row, ["rec_ms", "8", "1"])
        self.assertIn("cpu audio:", s)
        self.assertNotIn("late", s)
        self.assertIn("did not say ok: 1", s)

class Where(unittest.TestCase):
    """C3LIGHT: a picture's time names its place."""

    def test_a_picture_s_time_names_its_place(self):
        line = ("{t}  INFO larp_hle::exposure: exposure: no load's clock, world clock 08:00, EV -11.205 (higher is brighter), multiplier 1; "
                "the override's weights 0 0; camera {x},2.00,3.00,90.0,-5.0 fov 50.0")
        path = log([line.format(t=stamp(s), x="1.00" if s < 8 else f"{s * 10}.00") for s in range(1, 12)])
        try:
            said = runlog.where(path, ["03:00:05"], offset=7200)
            self.assertIn("VICTORY_PROBE_VIEW=1.00,2.00,3.00,90.0,-5.0 fov 50.0, world clock 08:00", said)
            self.assertIn("03:00:05 (4 s)", said)
            self.assertIn("s off: no line nearer", runlog.where(path, ["03-10-00"], offset=7200))
            self.assertIn("11 places, 1 stops", runlog.where(path, [], offset=7200))
        finally:
            os.remove(path)


if __name__ == "__main__":
    unittest.main()
