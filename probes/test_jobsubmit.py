"""Offline jobs trace checks using synthetic events in the runtime's on-disk format."""
import contextlib
import io
import sys
import tempfile
import unittest
from unittest.mock import patch
from pathlib import Path

import numpy as np
import jobs
import jobsubmit
import jobwindow
from jobs import JOB, PUT, WAIT, WAKE, ITEM, PRESENT, TICK, RECORD
from jobwindow import SITE
from roots import ROOT


def event(kind, tid, a, b=None, what=0, f=0, more=()):
    return (kind, tid, f, 0, a, b if b is not None else a, what, more + (0,) * (3 - len(more)))


def wait(a, b, handle=8):
    return event(WAIT, 11, a, b, handle, more=(SITE | (44 << 32),))


def example():
    job = 2**59 + 91
    return [
        event(PRESENT, 11, 0, 1000), event(PRESENT, 11, 1000, 3000),
        event(PRESENT, 11, 3000, 5200), event(PRESENT, 11, 5200, 8200),
        event(TICK, 44, 1500, 2000), wait(1800, 2900),
        event(JOB | 0x02010000, 22, 2400, 2950, job, 10),
        event(WAKE, 22, 2800, what=8, f=10, more=(job,)),
        event(PUT, 33, 2200, what=job, f=10),
        event(PUT, 33, 2201, what=job+1, f=10),  # different even above 2**53
        event(ITEM, 33, 1300, 2250, 8 | (2 << 32), 90),
        event(WAIT, 33, 1900, 2100, 80, more=(0x25,)),
        event(WAKE, 44, 2000, what=80), event(ITEM, 44, 1200, 2050, 6, 40),
        wait(3200, 3650), wait(3800, 4300), wait(4500, 4550),
        event(WAKE, 22, 3900, what=8), event(WAKE, 33, 4100, what=8),
        wait(5150, 5650), wait(200, 400),
    ]


class Submit(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory(dir=ROOT / "Work" / "tmp")
        self.addCleanup(tmp.cleanup)
        self.path = str(Path(tmp.name) / "trace")
        self.write(example())

    def write(self, records, lost=0, delta=0):
        np.array(records[::-1], dtype=RECORD).tofile(self.path)
        Path(self.path + ".txt").write_text(
            f"hz 1000000\nclock 1 1\nclock 10000 10000\nevents {len(records)+delta}\nlost {lost}\n"
            "thread 11 submit 1 s\nthread 22 jobs 1 j\nthread 33 rec 1 r\nthread 44 render 1 g\n", encoding="utf-8")

    def test_backwards_and_accounting(self):
        with patch.object(jobwindow, "CHUNK", 3):
            out = jobsubmit.report(self.path, 10)
        for expected in ["lost=0", "6 waits 2.800 ms", "boundary/excluded 2 (0.700 ms)",
                         "under 100 us 1 (0.050 ms)", "traced 3 waits in 2 present intervals, 2.050 ms",
                         "0.400 ms  jobs job title@14000000a", "0.200 ms  queued title@14000000a",
                         "0.100 ms  rec item title@14000005a/8/2", "0.200 ms  render item title@140000028/6/0",
                         "0.450 ms  unknown no wake", "0.500 ms  unknown multiple wakes",
                         "present 2: 2.000 ms", "before 0.800, after 0.100"]:
            self.assertIn(expected, out)
        self.assertLess(out.index("present 2:"), out.index("present 3:"))

    def test_trace_does_not_follow_unverified_edges(self):
        records = example()
        records[8] = event(PUT, 33, 2200, what=2**59+91, f=11)
        self.write(records)
        self.assertIn("unknown origin before job", jobsubmit.report(self.path))
        records[7] = event(WAKE, 22, 2800, what=8, f=11, more=(2**59+91,))
        self.write(records)
        self.assertIn("unknown unpaired jobs wake", jobsubmit.report(self.path))

    def test_competing_waiters_and_frame_edges(self):
        self.write(example() + [event(WAIT, 55, 2710, 2910, 8), wait(8200, 8200)])
        out = jobsubmit.report(self.path)
        self.assertIn("unknown competing waiters", out)
        self.assertIn("under 100 us 2 (0.050 ms)", out)
        self.assertIn("unknown 2.050 ms", out)
        # The writer is disabled between flight segments. Do not span a pause.
        records = example()
        records[1] = event(PRESENT, 11, 2200, 3000)
        self.write(records)
        out = jobsubmit.report(self.path)
        self.assertIn("boundary/excluded 3 (1.800 ms)", out)
        self.assertIn("traced 2 waits in 1 present intervals, 0.950 ms", out)

    def test_memory_limit_and_missing_submit_role_fail_closed(self):
        with patch.object(jobwindow, "MAX_FRAME", 2):
            with self.assertRaisesRegex(ValueError, "exceeds event budget"):
                jobsubmit.report(self.path)
        sidecar = Path(self.path + ".txt")
        sidecar.write_text(sidecar.read_text(encoding="utf-8").replace("submit", "other"), encoding="utf-8")
        with self.assertRaisesRegex(ValueError, "identified submit"):
            jobsubmit.report(self.path)

    def test_carry_a_job_across_present_and_keep_exact_wait_partition(self):
        records = example()
        records[6] = event(JOB, 22, 800, 3600, 2**59+91, 10)
        self.write(records)
        out = jobsubmit.report(self.path)
        self.assertIn("1.000 ms  jobs job title@14000000a", out)
        self.assertIn("1.800 jobs job title@14000000a", out)
        self.assertIn("partitions checked", out)

    def test_corrupt_captures_fail_closed(self):
        for records, lost, delta, why in [
                (example(), 2, 0, "lost"), (example(), 0, 1, "length"),
                (example() + [event(9, 1, 6)], 0, 0, "unknown event"),
                (example() + [wait(5000, 4999)], 0, 0, "backward"),
                (example() + [wait(3650, 3900)], 0, 0, "overlap")]:
            self.write(records, lost, delta)
            with self.assertRaisesRegex(ValueError, why):
                jobsubmit.report(self.path)

    def test_cli_and_default(self):
        for switches, yes, no in [(["--submit"], "partitions checked", "jobs by function"),
                                  ([], "jobs by function", "partitions checked")]:
            out = io.StringIO()
            args = ["jobs.py", self.path, "--top", "4", *switches]
            with patch.object(sys, "argv", args), contextlib.redirect_stdout(out):
                jobs.main()
            self.assertIn(yes, out.getvalue())
            self.assertNotIn(no, out.getvalue())


if __name__ == "__main__":
    unittest.main()
