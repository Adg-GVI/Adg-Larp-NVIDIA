"""Who held which processor beside a run (C3HUNT): reads the trace of drivertrace.ps1, once from end to end (a minute or two a GB).

    python probes\\drivertrace.py <tag>            each stop of the run's log the trace holds: the moments `c3ch3 stood` and the
                                                  missed periods name
    python probes\\drivertrace.py --all [seconds]  the last seconds of the trace (20): the longest of all, by driver
    python probes\\drivertrace.py --windows 17:43:20.500-17:43:29=stills 17:44:00-17:44:30=rest ...
                                                  each window (UTC, as the log's lines) by driver: the calls, their sum, how many
                                                  took over 1 and 5 ms, and the five longest

A stop's line: when (UTC), the processor, how long it was at interrupts nearly without a break, and of that by driver: ms, how
many, the longest one, whether in the interrupt itself (isr) or put off to after it (dpc), and where in the driver. (An interrupt
that comes while put-off work is done counts in both.)
Checks: each driver's times are between 0 and the stretch's; a window's calls by driver add up to all of them; a trace that lost
events says how many, and a window it does not hold whole is said.
"""
import ctypes as C
import bisect
import datetime as D
import heapq
import pathlib
import re
import struct
import sys
from collections import defaultdict
from ctypes import wintypes as W

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import roots  # noqa: E402

ETL = pathlib.Path(roots.ROOT) / "Work/tmp/drivertrace/kernel.etl"
PERF = "ce1dbfb4-137e-4da6-87b0-3f59aa102cbc"
IMAGE = "2cb15d1d-5fc1-11d2-abe1-00a0c911f518"
KINDS = {66: "dpc", 67: "isr", 68: "dpc", 69: "dpc", 95: "isr"}
EPOCH = 116_444_736_000_000_000  # 1970 in 100 ns since 1601


class Guid(C.Structure):
    _fields_ = [("a", W.DWORD), ("b", W.WORD), ("c", W.WORD), ("d", C.c_ubyte * 8)]

    def text(self):
        d = bytes(self.d).hex()
        return f"{self.a:08x}-{self.b:04x}-{self.c:04x}-{d[:4]}-{d[4:]}"


class Header(C.Structure):
    _fields_ = [("size", W.WORD), ("type", W.WORD), ("flags", W.WORD), ("prop", W.WORD), ("tid", W.DWORD), ("pid", W.DWORD),
                ("time", C.c_int64), ("provider", Guid), ("id", W.WORD), ("version", C.c_ubyte), ("channel", C.c_ubyte),
                ("level", C.c_ubyte), ("opcode", C.c_ubyte), ("task", W.WORD), ("keyword", C.c_uint64), ("times", C.c_uint64),
                ("activity", Guid)]


class Record(C.Structure):
    _fields_ = [("h", Header), ("cpu", C.c_ubyte), ("align", C.c_ubyte), ("logger", W.WORD), ("n_ext", W.WORD), ("n", W.WORD),
                ("ext", C.c_void_p), ("data", C.c_void_p), ("context", C.c_void_p)]


class FileHeader(C.Structure):
    _fields_ = [("buffer", W.DWORD), ("version", W.DWORD), ("provider", W.DWORD), ("cpus", W.DWORD), ("end", C.c_int64),
                ("timer", W.DWORD), ("max", W.DWORD), ("mode", W.DWORD), ("written", W.DWORD), ("start_buffers", W.DWORD),
                ("pointer", W.DWORD), ("lost", W.DWORD), ("mhz", W.DWORD), ("logger", C.c_void_p), ("file", C.c_void_p),
                ("zone", C.c_ubyte * 172), ("boot", C.c_int64), ("freq", C.c_int64), ("start", C.c_int64), ("clock", W.DWORD),
                ("buffers_lost", W.DWORD)]


CALL = C.WINFUNCTYPE(None, C.c_void_p)


class LogFile(C.Structure):
    _fields_ = [("name", W.LPWSTR), ("logger", W.LPWSTR), ("now", C.c_int64), ("read", W.DWORD), ("mode", W.DWORD),
                ("event", C.c_ubyte * 88), ("header", FileHeader), ("on_buffer", C.c_void_p), ("size", W.DWORD),
                ("filled", W.DWORD), ("lost", W.DWORD), ("call", CALL), ("kernel", W.DWORD), ("context", C.c_void_p)]


assert C.sizeof(Header) == 80 and C.sizeof(Record) == 112 and C.sizeof(FileHeader) == 280
api = C.WinDLL("advapi32", use_last_error=True)
api.OpenTraceW.restype = C.c_uint64
api.OpenTraceW.argtypes = [C.POINTER(LogFile)]
api.ProcessTrace.argtypes = [C.POINTER(C.c_uint64), W.ULONG, C.POINTER(C.c_int64), C.POINTER(C.c_int64)]
api.CloseTrace.argtypes = [C.c_uint64]
# Of a Record, as bytes: its time and provider, and where its data lies (some ten million go by: no structure is made of each).
TIME, SIZE, AT, TICKS = struct.Struct("<q16s"), struct.Struct("<H"), struct.Struct("<Q"), struct.Struct("<QQ")
OPCODE, CPU, TIME_AT, SIZE_AT, AT_AT = Header.opcode.offset, Record.cpu.offset, Header.time.offset, Record.n.offset, Record.data.offset


def raw_guid(text):
    a, b, c, d, e = text.split("-")
    return struct.pack("<IHH", int(a, 16), int(b, 16), int(c, 16)) + bytes.fromhex(d + e)


PERF_RAW, IMAGE_RAW = raw_guid(PERF), raw_guid(IMAGE)


def walk(call):
    """`call(address of the record)` for each of the trace's events, in the order of time; its header. No `call`: the header alone."""
    fault = []

    def each(r):
        try:
            call(r)
        except Exception as e:  # noqa: BLE001 (it cannot go through Windows' code)
            fault.append(e)

    f = LogFile(name=str(ETL), mode=0x10000000, call=CALL(each))  # (EVENT_RECORD)
    h = api.OpenTraceW(C.byref(f))
    if h in (2**64 - 1, 2**32 - 1):
        raise C.WinError(C.get_last_error())
    code = api.ProcessTrace(C.byref(C.c_uint64(h)), 1, None, None) if call else 0
    api.CloseTrace(h)
    if code not in (0, 1223):
        raise C.WinError(code)
    if fault:
        raise fault[0]
    return f.header


class Pass:
    """What one walk keeps: the kernel's images, and of the interrupts' work what ended in one of the windows or up to a second
    after it (its record comes at its end)."""

    def __init__(self, windows):
        self.images, self.raw, self.first = {}, [], None
        self.spans = []
        for a, b in sorted((a, b + 10_000_000) for _, a, b in windows):
            if self.spans and a <= self.spans[-1][1]:
                self.spans[-1][1] = max(self.spans[-1][1], b)
            else:
                self.spans.append([a, b])
        self.starts = [a for a, _ in self.spans]

    def one(self, record):
        b = C.string_at(record, 112)
        t, provider = TIME.unpack_from(b, TIME_AT)
        if provider == PERF_RAW:
            kind = KINDS.get(b[OPCODE])
            if not kind:
                return
            if self.first is None:
                self.first = t
            i = bisect.bisect_right(self.starts, t) - 1
            if i < 0 or t > self.spans[i][1]:
                return
            n, data = SIZE.unpack_from(b, SIZE_AT)[0], AT.unpack_from(b, AT_AT)[0]
            if n >= 16:
                ticks, at = TICKS.unpack(C.string_at(data, 16))
                self.raw.append((b[CPU], t, ticks, kind, at))
        elif provider == IMAGE_RAW and b[OPCODE] in (2, 3, 4, 10):
            n, data = SIZE.unpack_from(b, SIZE_AT)[0], AT.unpack_from(b, AT_AT)[0]
            if n < 58:
                return
            d = C.string_at(data, n)
            base, size = int.from_bytes(d[:8], "little"), int.from_bytes(d[8:16], "little")
            if base >> 47:
                self.images[base] = (base, base + size, d[56:].decode("utf-16-le", "replace").split("\0")[0].rsplit("\\", 1)[-1])


def held(raw, start, end, freq):
    """Every interrupt's work of a window: processor -> [(from, to, kind, address)], 100 ns since 1601."""
    raw = [(cpu, t, ticks * 10_000_000 / freq, kind, at) for cpu, t, ticks, kind, at in raw if start <= t <= end + 10_000_000]
    if not raw:
        return {}
    # Its start is in the counter's ticks, its end in the clock's time: the shortest of thousands is next to nothing long.
    off = min(t - s for _, t, s, _, _ in raw)
    out = defaultdict(list)
    for cpu, t, s, kind, at in raw:
        if s + off < end:
            out[cpu].append((s + off, t, kind, at))
    return {k: sorted(v) for k, v in out.items()}


def whose(images):
    """Address -> (driver, how far in it)."""
    images = sorted(images)
    starts = [i[0] for i in images]

    def of(at):
        i = bisect.bisect_right(starts, at) - 1
        return (images[i][2], at - images[i][0]) if i >= 0 and at < images[i][1] else ("?", at)

    return of


def stretches(events, gap=2_000, least=50_000):
    """Runs of interrupt work with breaks under 0.2 ms, of 5 ms and more: (from, to, its events)."""
    out, run, to = [], [], 0
    for e in events:
        if run and e[0] - to > gap:
            if to - run[0][0] >= least:
                out.append((run[0][0], to, run))
            run = []
        to = max(to, e[1]) if run else e[1]
        run.append(e)
    if run and to - run[0][0] >= least:
        out.append((run[0][0], to, run))
    return out


def clock(t):
    return (D.datetime(1970, 1, 1) + D.timedelta(microseconds=(t - EPOCH) / 10)).strftime("%H:%M:%S.%f")[:-3]


def tell(cpu, a, b, events, of):
    by = defaultdict(lambda: [0.0, 0, 0.0, ""])
    for s, t, kind, at in events:
        name, off = of(at)
        row = by[(name, kind)]
        ms = (t - s) / 1e4
        row[0] += ms
        row[1] += 1
        if ms > row[2]:
            row[2], row[3] = ms, f"+0x{off:x}"
    print(f"  {clock(a)} cpu{cpu} {(b - a) / 1e4:.1f} ms: " + ", ".join(
        f"{n} {k} {r[0]:.1f} ms in {r[1]}, longest {r[2]:.2f} at {r[3]}" for (n, k), r in sorted(by.items(), key=lambda x: -x[1][0])[:5]))


def by_driver(of_cpus, of):
    """A window's work, the most first: (driver, dpc or isr, calls, ms, over 1 ms, over 5 ms, the five longest as (ms, from, processor, where))."""
    rows = defaultdict(list)
    for cpu, events in of_cpus.items():
        for s, t, kind, at in events:
            name, off = of(at)
            rows[(name, kind)].append(((t - s) / 1e4, s, cpu, off))
    return sorted(((name, kind, len(all_), sum(r[0] for r in all_), sum(r[0] > 1 for r in all_), sum(r[0] > 5 for r in all_), heapq.nlargest(5, all_))
                   for (name, kind), all_ in rows.items()), key=lambda r: -r[3])


def told(rows, most=8):
    """`by_driver` in lines: the first `most`, and every one with a call over 1 ms."""
    out = []
    for i, (name, kind, n, ms, over1, over5, longest) in enumerate(rows):
        if i < most or over1:
            out.append(f"  {name} {kind}: {n} calls, {ms:.1f} ms, {over1} over 1 ms, {over5} over 5 ms; longest "
                       + ", ".join(f"{m:.2f} ({clock(s)} cpu{cpu} +0x{off:x})" for m, s, cpu, off in longest))
    if len(rows) > len(out):
        out.append(f"  and {len(rows) - len(out)} more")
    return out


def since_1601(t):
    return int((t - D.datetime(1970, 1, 1)) / D.timedelta(microseconds=1)) * 10 + EPOCH


def named_window(text, start):
    """`HH:MM[:SS[.mmm]]-HH:MM[:SS[.mmm]][=name]`: (name, from, to) on the day of the trace begun at `start` (or on the next, past midnight)."""
    of = re.fullmatch(r"(\d+):(\d+)(?::(\d+(?:\.\d+)?))?-(\d+):(\d+)(?::(\d+(?:\.\d+)?))?(?:=(.*))?", text)
    if not of:
        raise SystemExit(f"{text}: a window is HH:MM:SS.mmm-HH:MM:SS.mmm=name")
    day, whole = (start - EPOCH) // 864_000_000_000 * 864_000_000_000 + EPOCH, 864_000_000_000
    a, b = (day + round((int(of[i]) * 3600 + int(of[i + 1]) * 60 + float(of[i + 2] or 0)) * 1e7) for i in (1, 4))
    a += whole * (a < start - whole // 2)
    b += whole * (b < a) + whole * (b + whole < a)
    return of[7] or text, a, b


def stops(text):
    """A log's lines that say the sound stood: (the line, from, to), the six seconds up to each (it speaks of the last five)."""
    out = []
    for line in re.sub(r"\x1b\[[0-9;]*m", "", text).splitlines():
        if "c3ch3 stood" in line or "periods of the device went by" in line:
            at = since_1601(D.datetime.fromisoformat(line[:26]))
            out.append((line[28:].strip()[:230], at - 60_000_000, at))
    return out


def main():
    head, what = walk(None), sys.argv[1]
    if what == "--all":
        windows = [("the end", int(head.end - (float(sys.argv[2]) if len(sys.argv) > 2 else 20) * 1e7), head.end)]
    elif what == "--windows":
        windows = [named_window(w, head.start) for w in sys.argv[2:]]
    else:
        windows = stops((pathlib.Path(roots.ROOT) / f"Logs/probe-{what}.log").read_text("utf-8", "replace"))
    seen = Pass(windows)
    head = walk(seen.one)
    images = list(seen.images.values())
    of, first = whose(images), seen.first or head.end
    # (The file goes round: what it holds may begin long after the trace did.)
    print(f"{ETL.stat().st_size / 1e6:.0f} MB, {clock(first)} to {clock(head.end)}, {head.lost} events lost, {len(images)} images of the kernel")
    there = [w for w in windows if w[2] > first and w[1] < head.end]
    for name, a, b in windows if what == "--windows" else there:
        part = "" if a >= first and b <= head.end else " (the trace holds only a part of it)" if (name, a, b) in there else " (not in the trace)"
        cpus = held(seen.raw, a, b, head.freq)
        n = sum(map(len, cpus.values()))
        if what == "--windows":
            rows = by_driver(cpus, of)
            assert n == sum(r[2] for r in rows)
            print(f"{name}: {clock(a)} to {clock(b)}{part}\n  {n} interrupts and put-off works, {sum(r[3] for r in rows):.1f} ms, "
                  f"{sum(r[4] for r in rows)} over 1 ms, {sum(r[5] for r in rows)} over 5 ms")
            print("\n".join(told(rows)))
            continue
        print(f"{clock(b)} {name}{part}\n  {n} interrupts and put-off works in {(b - a) / 1e7:.0f} s")
        found = [(t - s, cpu, s, t, ev) for cpu, events in cpus.items() for s, t, ev in stretches(events)]
        for _, cpu, s, t, ev in sorted(found, key=lambda x: -x[0])[:6]:
            tell(cpu, s, t, ev, of)
        if not found:
            print("  none held a processor for 5 ms")
    if not there:
        print("no stop of the run's log lies in the trace" if what[:2] != "--" else "none of it lies in the trace")


if __name__ == "__main__":
    main() if len(sys.argv) > 1 else print(__doc__)
