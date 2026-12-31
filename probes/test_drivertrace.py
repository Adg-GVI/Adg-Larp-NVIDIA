"""drivertrace.py on made-up events (C3HUNT): no trace, no administrator, no lock.

  python probes\\test_drivertrace.py
"""
import contextlib
import ctypes as C
import datetime as D
import io
import struct
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))
import drivertrace as T  # noqa: E402

FREQ = 24_000_000  # (Not the clock's 100 ns, so that a mix-up shows.)
START = T.since_1601(D.datetime(2026, 12, 30, 17, 40))
MS, S = 10_000, 10_000_000
NET, GPU = 0xFFFF_F800_1000_0000, 0xFFFF_F800_2000_0000


class Trace:
    """A trace's events, given out as Windows gives them: by the address of a record."""

    def __init__(self):
        self.events, self.kept = [], []

    def image(self, base, size, name, t=START):
        data = struct.pack("<QQ", base, size) + bytes(40) + f"\\SystemRoot\\System32\\drivers\\{name}\0".encode("utf-16-le")
        self.events.append((t, 3, T.IMAGE_RAW, 0, data))

    def work(self, began, ms, at, cpu=3, opcode=66):
        # (Its record comes at its end; its beginning is in the counter's ticks, which began 5 days before the trace.)
        ticks = (began - START + 5 * 86_400 * S) * FREQ // S
        self.events.append((began + int(ms * MS), opcode, T.PERF_RAW, cpu, struct.pack("<QQ", ticks, at) + bytes(4)))

    def walk(self, call):
        head = T.FileHeader(start=START, end=START + 600 * S, freq=FREQ, lost=0)
        for t, opcode, provider, cpu, data in sorted(self.events, key=lambda e: e[0]) if call else ():
            buffer = C.create_string_buffer(data, len(data))
            record = T.Record(cpu=cpu, n=len(data), data=C.addressof(buffer))
            record.h.time, record.h.opcode = t, opcode
            C.memmove(C.addressof(record) + T.Header.provider.offset, provider, 16)
            call(C.addressof(record))
        return head


class Drivertrace(unittest.TestCase):
    def setUp(self):
        self.trace = trace = Trace()
        trace.image(NET, 0x30_0000, "tcpip.sys")
        # (An image may be told of at the trace's end alone.)
        trace.image(GPU, 0x100_0000, "nvlddmkm.sys", START + 599 * S)
        self.at = START + 200 * S
        for i in range(1000):  # (Short ones all the time, one of them next to nothing long: by it the two clocks are laid together.)
            trace.work(START + 190 * S + 10 * MS + i * 20 * MS, 0.0001 if i % 100 == 0 else 0.05, GPU + 0x40 + i % 3, cpu=i % 8, opcode=67)
        for i, ms in enumerate((44.0, 6.0, 1.5, 0.4, 75.0, 5.5, 2.0)):
            trace.work(self.at + i * 100 * MS, ms, NET + 0x1000 + i)
        trace.work(self.at + 2 * S, 0.7, 0x1234, opcode=69)
        trace.work(START + 300 * S, 30.0, NET + 0x2000)

    def run_with(self, *words, log=""):
        said = io.StringIO()
        with tempfile.TemporaryDirectory(dir=T.roots.ROOT / "Work" / "tmp") as folder, contextlib.redirect_stdout(said):
            etl = Path(folder) / "kernel.etl"
            etl.write_bytes(bytes(10))
            (Path(folder) / "Logs").mkdir()
            (Path(folder) / "Logs" / "probe-t.log").write_text(log, "utf-8")
            with mock.patch.object(T, "ETL", etl), mock.patch.object(T, "walk", self.trace.walk), \
                    mock.patch.object(T.roots, "ROOT", folder), mock.patch.object(sys, "argv", ["drivertrace.py", *words]):
                T.main()
        return said.getvalue()

    def test_a_window_by_driver(self):
        said = self.run_with("--windows", "17:43:20-17:43:21=pictures", "17:43:10-17:43:20=rest", "18:43:10-18:43:20")
        pictures, rest = said.index("pictures: 17:43:20.000 to 17:43:21.000"), said.index("rest: 17:43:10.000 to 17:43:20.000")
        self.assertIn("tcpip.sys dpc: 7 calls, 134.4 ms, 6 over 1 ms, 4 over 5 ms; longest 75.00 (17:43:20.400 cpu3 +0x1004), "
                      "44.00 (17:43:20.000 cpu3 +0x1000), 6.00 (17:43:20.100 cpu3 +0x1001), 5.50 (17:43:20.500 cpu3 +0x1005), 2.00", said[pictures:rest])
        self.assertIn("57 interrupts and put-off works", said[pictures:rest])
        self.assertIn("nvlddmkm.sys isr: 50 calls", said[pictures:rest])
        self.assertNotIn("tcpip", said[rest:])
        self.assertIn("500 interrupts and put-off works, ", said[rest:])
        self.assertIn("0 over 1 ms, 0 over 5 ms", said[rest:])
        self.assertIn("18:43:10-18:43:20: 18:43:10.000 to 18:43:20.000 (not in the trace)", said)

    def test_one_that_ends_after_the_window_counts_where_it_began(self):
        said = self.run_with("--windows", "17:43:19.900-17:43:20.010=a", "17:43:20.010-17:43:20.090=b", "17:39:00-17:43:20.020=c")
        a, b, c = said.index("a: "), said.index("b: "), said.index("c: ")
        self.assertIn("44.00 (17:43:20.000", said[a:b])
        self.assertNotIn("tcpip", said[b:c])
        self.assertIn("(the trace holds only a part of it)", said[c:])

    def test_the_stops_of_a_run_s_log(self):
        log = ("2026-12-30T17:43:24.000000Z  INFO larp_hle::dropit: c3ch3 stood: who=watch why=all ms=61.5\n"
               "2026-12-30T17:43:14.000000Z  WARN larp_hle::ch3fix: c3ch3 sound: 3 periods of the device went by in 5 s and\n"
               "2026-12-30T17:20:14.000000Z  INFO larp_hle::dropit: c3ch3 stood: before the trace\n"
               "2026-12-30T17:43:14.000000Z  INFO something else\n")
        said = self.run_with("t", log=log)
        self.assertEqual(said.count("interrupts and put-off works in 6 s"), 2, said)
        self.assertNotIn("before the trace", said)
        self.assertIn("17:43:20.400 cpu3 75.0 ms: tcpip.sys dpc 75.0 ms in 1, longest 75.00 at +0x1004", said)
        self.assertIn("none held a processor for 5 ms", said)
        self.assertIn("no stop of the run's log lies in the trace", self.run_with("t", log="nothing\n"))

    def test_the_last_seconds(self):
        self.assertIn("tcpip.sys dpc 30.0 ms in 1", self.run_with("--all", "400"))
        self.assertIn("none held a processor for 5 ms", self.run_with("--all"))

    def test_one_walk_whatever_is_asked(self):
        with mock.patch.object(self.trace, "walk", wraps=self.trace.walk) as walk:
            self.run_with("--windows", *(f"17:43:{s:02}-17:43:{s + 1:02}" for s in range(10, 30)))
        self.assertEqual([c.args[0] is None for c in walk.call_args_list], [True, False])

    def test_a_window_s_words(self):
        def of(text, start=START):
            name, a, b = T.named_window(text, start)
            return name, T.clock(a), T.clock(b), (a - start) // (86_400 * S), b > a

        self.assertEqual(of("17:43:23.833-17:43:25=stills by shared"), ("stills by shared", "17:43:23.833", "17:43:25.000", 0, True))
        self.assertEqual(of("17:43-17:44"), ("17:43-17:44", "17:43:00.000", "17:44:00.000", 0, True))
        night = T.since_1601(D.datetime(2026, 12, 30, 23, 58))
        self.assertEqual(of("23:59:30-00:00:30=over midnight", night)[1:3], ("23:59:30.000", "00:00:30.000"))
        self.assertEqual(T.named_window("00:01-00:02", night)[1] - night, 3 * 60 * S)
        with self.assertRaises(SystemExit):
            T.named_window("17:43:20=stills", START)

    def test_the_addresses(self):
        of = T.whose([(200, 300, "b.sys"), (100, 150, "a.sys")])
        self.assertEqual([of(at) for at in (99, 100, 149, 150, 299, 300)], [("?", 99), ("a.sys", 0), ("a.sys", 49), ("?", 150), ("b.sys", 99), ("?", 300)])


if __name__ == "__main__":
    unittest.main()
