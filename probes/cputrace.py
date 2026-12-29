"""Where larp's processor time goes by Windows' own trace: python probes/cputrace.py <etl> <jobs file> <larp.exe> [want] [--top n]

<etl> is what Run.ps1 -CpuTrace wrote, <jobs file> the same run's LARP_JOBS file (its .txt names the threads and holds both
clocks), <larp.exe> the build that ran, its .pdb beside it (docs/topics/core3-sixty-line.md "The trace from outside").

Without `want`: every kind of thread with its exact time on a processor (from the switches), its share by module, and how
long it stood ready without a processor. `want`, joined by commas: a kind (jobs, rec, comp, ...), `job:<function>` for the
places inside one job, or `all`: the places by function. --from: with the functions that called them; --stacks <text>: whole
stacks that hold the text; --under <text>: only samples whose stack holds it. --tree <n>: what calls what, from the job or the
thread's start inwards, n deep (--min <ms>: the least shown). --owners: whose code each kind of thread runs, the measuring apart.

The first reading of a trace takes a minute or two and is kept beside it (<etl>.npz).

python probes/cputrace.py symbols <file>...: Microsoft's own .pdb of system files (System32's ntoskrnl.exe ...), from its
symbol server into <deps>/symbols: without them the kernel's places have only the names it exports.
"""

from __future__ import annotations

import collections
import ctypes
import os
import struct
import sys
from ctypes import wintypes

import numpy as np

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from pcs import TITLE, Functions, taken  # noqa: E402
from roots import ROOT  # noqa: E402

PERF, THREAD, STACK, IMAGE = 0xCE1DBFB4, 0x3D6FA8D1, 0xDEF2FE46, 0x2CB15D1D


def read(etl: str, pid_name: str = "larp.exe") -> dict[str, np.ndarray]:
    """The trace's samples, switches, wakes, stacks and images as arrays (times: the performance counter)."""
    kept = etl + ".npz"
    if os.path.exists(kept) and os.path.getmtime(kept) > os.path.getmtime(etl):
        with np.load(kept, allow_pickle=False) as z:
            return {k: z[k] for k in z.files}
    adv = ctypes.WinDLL("advapi32", use_last_error=True)
    callback = ctypes.WINFUNCTYPE(None, ctypes.c_void_p)
    log = ctypes.create_string_buffer(448)  # EVENT_TRACE_LOGFILEW
    name = ctypes.create_unicode_buffer(etl)
    struct.pack_into("<Q", log, 0, ctypes.addressof(name))
    # Raw time stamps (the performance counter), an event record for each.
    struct.pack_into("<I", log, 28, 0x1000 | 0x10000000)
    out: dict[str, bytearray] = {k: bytearray() for k in ("sample", "switch", "ready", "stack", "frames", "irq", "thread")}
    images: list[tuple[int, int, int, str]] = []
    at = ctypes.string_at
    head = struct.Struct("<HHHHIIq I").unpack_from
    pack = struct.pack
    frames = [0]

    def seen(p: int) -> None:
        h = at(p, 104)
        _, _, _, _, tid, pid, t, g = head(h)
        op = h[45]
        n = h[86] | h[87] << 8
        data = int.from_bytes(h[96:104], "little")
        if g == STACK:
            if op == 32 and n >= 16:
                d = at(data, n)
                k = (n - 16) // 8
                out["stack"] += d[:16] + pack("<QQ", frames[0], k)
                out["frames"] += d[16 : 16 + 8 * k]
                frames[0] += k
        elif g == PERF:
            if op == 46:
                d = at(data, 16)
                out["sample"] += pack("<q", t) + d[:8] + pack("<QQ", int.from_bytes(d[8:12], "little"), h[80] | h[81] << 8)
            elif op in (66, 67, 68, 69) and n >= 8:
                d = at(data, 16 if n >= 16 else 8)
                out["irq"] += pack("<qqQQ", int.from_bytes(d[:8], "little"), t, h[80], op)
        elif g == THREAD:
            if op == 36:
                d = at(data, 24)
                out["switch"] += pack("<q", t) + pack("<QQQ", int.from_bytes(d[:4], "little"), int.from_bytes(d[4:8], "little"),
                                                     h[80] | d[14] << 8 | d[12] << 16 | d[8] << 24 | d[9] << 32)
            elif op == 50:
                d = at(data, 8)
                out["ready"] += pack("<qQQ", t, int.from_bytes(d[:4], "little"), tid)
            elif op in (1, 2, 3, 4):
                d = at(data, 8)
                out["thread"] += pack("<QQ", int.from_bytes(d[4:8], "little"), int.from_bytes(d[:4], "little"))
        elif g == IMAGE and op in (2, 3, 4, 10) and n > 56:
            d = at(data, n)
            base, size, owner = struct.unpack_from("<QQI", d)
            images.append((base, size, owner, d[56:].decode("utf-16-le", "replace").split("\0")[0]))

    cb = callback(seen)
    # EventRecordCallback's place in the 64-bit structure.
    struct.pack_into("<Q", log, 424, ctypes.cast(cb, ctypes.c_void_p).value)
    adv.OpenTraceW.restype = ctypes.c_uint64
    adv.OpenTraceW.argtypes = [ctypes.c_void_p]
    handle = adv.OpenTraceW(log)
    if handle in (2**64 - 1, 2**32 - 1):
        raise SystemExit(f"{etl}: not opened ({ctypes.get_last_error()})")
    adv.ProcessTrace.argtypes = [ctypes.c_void_p, wintypes.ULONG, ctypes.c_void_p, ctypes.c_void_p]
    handles = (ctypes.c_uint64 * 1)(handle)
    code = adv.ProcessTrace(handles, 1, None, None)
    if code:
        raise SystemExit(f"{etl}: not read ({code})")
    adv.CloseTrace(ctypes.c_uint64(handle))
    got = {k: np.frombuffer(bytes(v), dtype=np.uint64) for k, v in out.items()}
    for k, width in (("sample", 4), ("switch", 4), ("ready", 3), ("stack", 4), ("irq", 4), ("thread", 2)):
        got[k] = got[k].reshape(-1, width)
    images = sorted(set(images))
    got["image"] = np.array([i[:3] for i in images], dtype=np.uint64).reshape(-1, 3)
    got["image_name"] = np.array([i[3] for i in images], dtype=np.str_)
    # (LOGFILE_HEADER at 280 in the structure: PerfFreq 8 bytes from offset 256 of it, EventsLost at 24+..: BuffersLost.)
    got["lost"] = np.array([struct.unpack_from("<I", log, 120 + 48)[0]], dtype=np.uint64)
    np.savez(kept, **got)
    return got


class Symbols:
    """Names of places in the images of a process: larp's from its .pdb, a system image's from its .pdb if it is in
    <deps>/symbols, else by its exports."""

    FOLDER = f"{ROOT}-deps/symbols"

    def __init__(self) -> None:
        self.dbg = dbg = ctypes.WinDLL("dbghelp")
        self.proc = proc = wintypes.HANDLE(0x4C42)
        u64, u32, p = ctypes.c_uint64, wintypes.DWORD, ctypes.c_void_p
        dbg.SymInitializeW.argtypes = [wintypes.HANDLE, wintypes.LPCWSTR, wintypes.BOOL]
        dbg.SymLoadModuleExW.argtypes = [wintypes.HANDLE, p, wintypes.LPCWSTR, p, u64, u32, p, u32]
        dbg.SymLoadModuleExW.restype = u64
        dbg.SymAddrIncludeInlineTrace.argtypes = [wintypes.HANDLE, u64]
        dbg.SymAddrIncludeInlineTrace.restype = u32
        dbg.SymQueryInlineTrace.argtypes = [wintypes.HANDLE, u64, u32, u64, u64, p, p]
        dbg.SymFromInlineContextW.argtypes = [wintypes.HANDLE, u64, u32, p, p]
        dbg.SymSetOptions(0x2 | 0x10 | 0x200)
        if not dbg.SymInitializeW(proc, self.FOLDER, False):
            raise SystemExit("no symbols")
        self.next = 0x1000_0000
        self.bases: dict[str, int] = {}
        self.met: dict[tuple[str, int], str] = {}

    def base(self, path: str) -> int:
        if path not in self.bases:
            size = os.path.getsize(path) if os.path.exists(path) else 0
            got = self.dbg.SymLoadModuleExW(self.proc, None, path, None, self.next, 0, None, 0) if size else 0
            self.bases[path] = got
            self.next += (max(size * 4, 0x1000_0000) + 0xFFFF) & ~0xFFFF
        return self.bases[path]

    def at(self, path: str, rva: int) -> str | None:
        key = (path, rva)
        if key in self.met:
            return self.met[key]
        base = self.base(path)
        name = None
        if base:
            dbg, proc, a = self.dbg, self.proc, base + rva
            n = dbg.SymAddrIncludeInlineTrace(proc, a)
            ctx, frame = wintypes.DWORD(0), wintypes.DWORD(0)
            ok = n and dbg.SymQueryInlineTrace(proc, a, 0, a, a, ctypes.byref(ctx), ctypes.byref(frame))
            for c in [ctx.value + i for i in range(n + 1)] if ok else [0]:
                buf = ctypes.create_string_buffer(88 + 2 * 1024)
                struct.pack_into("<I", buf, 0, 88)
                struct.pack_into("<I", buf, 80, 1000)
                disp = ctypes.c_uint64(0)
                if dbg.SymFromInlineContextW(proc, a, c, ctypes.byref(disp), buf):
                    size = struct.unpack_from("<I", buf, 76)[0]
                    text = bytes(buf[84 : 84 + 2 * size]).decode("utf-16-le", "replace")
                    # The innermost of larp's own functions; of a system image the function itself.
                    if name is None or "larp" in text and "larp" not in name:
                        name = text
        self.met[key] = name
        return name


class Trace:
    def __init__(self, etl: str, jobs: str, exe: str) -> None:
        self.t = read(etl)
        self.exe = os.path.abspath(exe)
        kinds, clocks, title = {}, [], (0, 0)
        with open(jobs + ".txt", encoding="utf-8") as f:
            for line in f:
                w = line.split()
                if w[0] == "thread":
                    kinds[int(w[1])] = w[2]
                elif w[0] == "clock":
                    clocks.append((int(w[1]), int(w[2])))
                elif w[0] == "title":
                    title = (int(w[1], 16), int(w[2], 16))
        self.kinds, self.title = kinds, title
        (t0, q0), (t1, q1) = clocks
        self.per_qpc = (t1 - t0) / (q1 - q0)
        self.tsc0, self.qpc0 = t0, q0
        # Threads of larp: the ones the trace says are in its process.
        images, names = self.t["image"], self.t["image_name"]
        mine = [int(images[i][2]) for i, n in enumerate(names) if n.lower().endswith("\\larp.exe")]
        self.pid = mine[0] if mine else 0
        of = self.t["thread"]
        self.tids = {int(t) for t, p in of if int(p) == self.pid} | set(kinds)
        rows = [(int(b), int(b + s), n) for (b, s, o), n in zip(images, names) if int(o) in (self.pid, 0, 4)]
        rows.append((title[0], title[0] + title[1], "title"))
        self.images = sorted({r[0]: r for r in rows}.values())
        self.starts = np.array([r[0] for r in self.images], dtype=np.uint64)
        self.symbols, self.functions = Symbols(), Functions(TITLE)
        self.units: dict[str, Functions] = {}
        self.named: dict[int, tuple[str, str]] = {}

    def kind(self, tid: int) -> str:
        return self.kinds.get(tid, "ended") if tid in self.tids else "-"

    def place(self, address: int) -> tuple[str, str]:
        """(module, function) of an address."""
        if address in self.named:
            return self.named[address]
        i = int(np.searchsorted(self.starts, np.uint64(address), side="right")) - 1
        got = ("?", f"{address:x}")
        if i >= 0 and address < self.images[i][1]:
            base, _, path = self.images[i]
            rva = address - base
            if path == "title":
                got = ("title", f"title@{0x1_4000_0000 + self.functions.of(rva):x}")
            else:
                module = path.rsplit("\\", 1)[-1].lower().rsplit(".", 1)[0]
                file = self.exe if module == "larp" else dos(path)
                name = self.symbols.at(file, rva)
                if name is None or module.startswith("nv"):
                    if path not in self.units:
                        self.units[path] = Functions(file)
                    name = f"+{self.units[path].of(rva):x}"
                got = (module, name)
        self.named[address] = got
        return got


def symbols(files: list[str]) -> None:
    import urllib.request
    os.makedirs(Symbols.FOLDER, exist_ok=True)
    for file in files:
        with open(file, "rb") as f:
            b = f.read()
        # The debug directory's entry of type 2 names the .pdb.
        pe = struct.unpack_from("<I", b, 60)[0]
        n, optional = struct.unpack_from("<H12xH", b, pe + 6)
        va, size = struct.unpack_from("<II", b, pe + 24 + 112 + 48)
        rows = [struct.unpack_from("<IIII", b, pe + 24 + optional + 40 * k + 8) for k in range(n)]
        at = next(va - r[1] + r[3] for r in rows if r[1] <= va < r[1] + max(r[0], r[2]))
        entries = [struct.unpack_from("<IIHHIIII", b, at + 28 * k) for k in range(size // 28)]
        i = next(e[7] for e in entries if e[4] == 2)
        guid, age = b[i + 4 : i + 20], struct.unpack_from("<I", b, i + 20)[0]
        name = b[i + 24 : b.index(b"\0", i + 24)].decode().rsplit("\\", 1)[-1]
        a, c, d = struct.unpack_from("<IHH", guid)
        key = f"{a:08X}{c:04X}{d:04X}{guid[8:].hex().upper()}{age:X}"
        try:
            with urllib.request.urlopen(f"https://msdl.microsoft.com/download/symbols/{name}/{key}/{name}") as r:
                got = r.read()
            with open(os.path.join(Symbols.FOLDER, name), "wb") as f:
                f.write(got)
            print(f"{name}: {len(got) / 1e6:.1f} MB")
        except OSError as e:
            print(f"{name} {key}: {e}")


def dos(path: str) -> str:
    """A trace's path (\\Device\\HarddiskVolumeN\\..., \\SystemRoot\\...) as a file's."""
    low = path.lower()
    if low.startswith("\\systemroot\\"):
        return os.path.join(os.environ["SystemRoot"], path[12:])
    if low.startswith("\\device\\harddiskvolume"):
        rest = path.split("\\", 3)[3]
        for drive in "CE":
            if os.path.exists(f"{drive}:\\{rest}"):
                return f"{drive}:\\{rest}"
    return path


def main() -> None:
    args = sys.argv[1:]
    if args[:1] == ["symbols"]:
        return symbols(args[1:])
    top = int(taken(args, "--top", "40"))
    under, stacks = taken(args, "--under", ""), taken(args, "--stacks", "")
    callers, owners = "--from" in args, "--owners" in args
    depth, least = int(taken(args, "--tree", "0")), float(taken(args, "--min", "0.3"))
    args = [a for a in args if a not in ("--from", "--owners")]
    if len(args) < 3:
        raise SystemExit(__doc__)
    tr = Trace(*args[:3])
    t = tr.t
    switch = t["switch"]
    order = np.argsort(switch[:, 0], kind="stable")
    switch = switch[order]
    begin, end = int(switch[0, 0]), int(switch[-1, 0])
    hz = 10_000_000.0
    span = (end - begin) / hz
    frames = frames_in(args[1], tr, begin, end)
    a_frame = 1e3 / hz / max(frames, 1)
    # On a processor: each processor's switches follow one another.
    cpu = switch[:, 3] & np.uint64(0xFF)
    on: collections.Counter = collections.Counter()
    for c in np.unique(cpu):
        s = switch[cpu == c]
        took = np.diff(s[:, 0].astype(np.int64))
        who = s[:-1, 1].astype(np.int64)
        for tid, x in zip(*sums(who, took)):
            on[int(tid)] += int(x)
    # Ready without a processor: from the wake (or from being put off with the state "ready") to the switch in.
    waited = ready_times(switch, t["ready"], tr)
    samples = t["sample"]
    sampled = collections.Counter(samples[:, 2].astype(np.int64).tolist())
    total = sum(on.values())
    idle, ours = on.get(0, 0), sum(x for k, x in on.items() if k and k in tr.tids)
    print(f"{span:.2f} s, {frames} frames of {span * 1e3 / max(frames, 1):.1f} ms, {len(np.unique(cpu))} processors, "
          f"{len(switch) / span:,.0f} switches a second, {len(samples) / span:,.0f} looks a second, lost {int(t['lost'][0])}")
    print(f"processors: larp {100 * ours / total:.1f} %, idle {100 * idle / total:.1f} %, everything else {100 * (total - ours - idle) / total:.1f} %")
    by: dict[str, list[float]] = collections.defaultdict(lambda: [0, 0, 0, 0])
    for tid in tr.tids:
        k = tr.kind(tid)
        r = by[k]
        r[0] += on.get(tid, 0)
        r[1] += waited.get(tid, 0)
        r[2] += sampled.get(tid, 0)
        r[3] += on.get(tid, 0) > 0
    # Each sample's stack: by its time and thread.
    index: dict[tuple[int, int], list[int]] = collections.defaultdict(list)
    st = t["stack"]
    keep = np.isin(st[:, 1] >> np.uint64(32), np.fromiter(tr.tids, dtype=np.uint64))
    for i in np.flatnonzero(keep):
        index[(int(st[i, 0]), int(st[i, 1] >> np.uint64(32)))].append(int(i))
    fr = t["frames"]
    jobs = job_spans(args[1], tr)
    want = args[3].split(",") if len(args) > 3 else []
    mods: dict[str, collections.Counter] = collections.defaultdict(collections.Counter)
    places: collections.Counter = collections.Counter()
    whole: collections.Counter = collections.Counter()
    per_job: collections.Counter = collections.Counter()
    owned: dict[str, collections.Counter] = collections.defaultdict(collections.Counter)
    tree: collections.Counter = collections.Counter()
    for when, ip, tid, _ in samples:
        tid = int(tid)
        if tid not in tr.tids or tid == 0:
            continue
        kind = tr.kind(tid)
        module, name = tr.place(int(ip))
        mods[kind][module] += 1
        job = None
        if kind == "jobs":
            job = jobs(tid, int(when))
            per_job[job] += 1
        if owners:
            chain = [int(ip)]
            for i in index.get((int(when), tid), ()):
                chain += fr[int(st[i, 2]) : int(st[i, 2]) + int(st[i, 3])].tolist()
            owned[kind][owner([tr.place(int(a)) for a in chain])] += 1
        if not want or not ("all" in want or kind in want or f"job:{job}" in want):
            continue
        chain: list[int] = []
        if under or stacks or callers or depth or module not in ("title", "larp"):
            for i in index.get((int(when), tid), ()):
                o, n = int(st[i, 2]), int(st[i, 3])
                chain += fr[o : o + n].tolist()
        said = [tr.place(a) for a in chain]
        if under and not any(under in x[1] or under == x[0] for x in said):
            continue
        if depth:
            way = [n if m == "title" else f"{m}!{n[:80]}" for m, n in reversed(said or [(module, name)])]
            way = way[max((i + 1 for i, x in enumerate(way) if x.endswith(START)), default=0) :]
            # (A function that calls itself, and inlined parts of one, stand once.)
            way = [x for i, x in enumerate(way) if not i or x != way[i - 1]][:depth]
            for i in range(len(way) + 1):
                tree[tuple(way[:i])] += 1
            continue
        if stacks:
            if any(stacks in x[1] or stacks == x[0] for x in said):
                whole[" < ".join(f"{m}!{f[:60]}" if m not in ("title",) else f for m, f in said[:14])] += 1
            continue
        what = name if module == "title" else f"{module}!{name[:100]}"
        if callers or module not in ("title", "larp"):
            # The first two of the title's or larp's functions above it.
            above = [f[:70] for m, f in said[1:] if m in ("title", "larp") and f != name]
            if above:
                what += "  <- " + " <- ".join(above[: 3 if callers else 1])
        places[what] += 1
    looks = {k: max(sum(c.values()), 1) for k, c in mods.items()}
    print(f"\n{'ms a frame':>10} {'ready':>7} {'threads':>7}  kind, by module (a kind's share of its looks, in ms)")
    for k, r in sorted(by.items(), key=lambda x: -x[1][0]):
        if r[0] * a_frame < 0.05:
            continue
        ms = r[0] * a_frame
        split = " ".join(f"{m}:{ms * n / looks[k]:.1f}" for m, n in mods[k].most_common(9)) if k in mods else "-"
        print(f"{ms:10.2f} {r[1] * a_frame:7.1f} {int(r[3]):7}  {k:28} {split}")
    print(f"{ours * a_frame:10.2f}  all of larp; looks: {sum(looks.values())} of {sum(r[2] for r in by.values()):.0f}")
    if owners:
        names = [o for o, _ in sum(owned.values(), collections.Counter()).most_common()]
        print(f"\n{'ms a frame':>10} " + " ".join(f"{o:>9}" for o in names) + "  whose code")
        whole_of: collections.Counter = collections.Counter()
        for k, r in sorted(by.items(), key=lambda x: -x[1][0]):
            if k in owned and r[0] * a_frame >= 0.05:
                part = {o: r[0] * a_frame * n / looks[k] for o, n in owned[k].items()}
                whole_of.update(part)
                print(f"{r[0] * a_frame:10.2f} " + " ".join(f"{part.get(o, 0):9.2f}" for o in names) + f"  {k}")
        print(f"{sum(whole_of.values()):10.2f} " + " ".join(f"{whole_of[o]:9.2f}" for o in names) + "  all of larp")
        return
    if not want and per_job:
        ms = by["jobs"][0] * a_frame / max(sum(per_job.values()), 1)
        print("\nthe job threads' looks by the job under way (ms a frame):")
        for job, n in per_job.most_common(top):
            print(f"  {n * ms:7.2f}  {job}")
    if want:
        shown = whole if stacks else places
        scale = ours * a_frame / max(sum(looks.values()), 1)
        if depth:
            print(f"\n== {args[3]}: {tree[()] * scale:.2f} ms a frame, {tree[()]} looks")
            grow(tree, (), least / scale, scale)
            return
        print(f"\n== {args[3]}{' under ' + under if under else ''}: {sum(shown.values()) * scale:.2f} ms a frame, {sum(shown.values())} looks")
        for what, n in shown.most_common(top):
            print(f"  {n * scale:7.2f}  {what}")


# Where the way to a sample begins to tell: below the workers' call of a job, or below a thread's own start.
START = ("sixty::jobs::job", "BaseThreadInitThunk", "RtlUserThreadStart", "title@14221c1f0", "title@142215ea0", "thread_start")
# The recorder's own work in the kernel: it walks the stack of each sample, switch and wake.
RECORDER = ("Etw", "RtlpWalkFrameChain", "RtlWalkFrameChain", "RtlpUnwindPrologue", "RtlpxVirtualUnwind", "ForStackWalks", "KiStackProtect")


def owner(way: list[tuple[str, str]]) -> str:
    """Whose work a sample is, by its stack from the inside out: the measuring's (Windows' recorder, our timers), the
    driver's (with its Direct3D), Windows' for whom, larp's or the title's."""
    first = next(((m, n) for m, n in way if m in ("title", "larp")), None)
    if any(m == "ntoskrnl" and any(r in n for r in RECORDER) for m, n in way):
        return "recorder"
    if first and first[0] == "larp" and ("larp_gpu::sixty" in first[1] or "larp_gpu::apitime" in first[1]):
        return "timers"
    m = way[0][0]
    if m.startswith("nv") or m.startswith("d3d") or m.startswith("dxg"):
        return "compiler" if m == "nvgpucomp64" else "driver"
    if m in ("title", "larp"):
        return m
    drv = next((x for x, _ in way if x in ("title", "larp") or x.startswith("nv") or x.startswith("d3d")), None)
    if m in ("vcruntime140", "ucrtbase"):  # A copy is its caller's.
        return {"title": "title", "larp": "larp", None: "other"}.get(drv, "compiler" if drv == "nvgpucomp64" else "driver")
    return "windows"


def grow(tree: collections.Counter, at: tuple, least: float, scale: float) -> None:
    below = [(k, n) for k, n in tree.items() if len(k) == len(at) + 1 and k[: len(at)] == at]
    for k, n in sorted(below, key=lambda x: -x[1]):
        if n >= least:
            print(f"  {'  ' * len(at)}{n * scale:7.2f}  {k[-1]}")
            grow(tree, k, least, scale)


def sums(keys: np.ndarray, values: np.ndarray) -> tuple[np.ndarray, np.ndarray]:
    u, inverse = np.unique(keys, return_inverse=True)
    return u, np.bincount(inverse, weights=values).astype(np.int64)


def ready_times(switch: np.ndarray, ready: np.ndarray, tr: Trace) -> dict[int, int]:
    since: dict[int, int] = {}
    out: collections.Counter = collections.Counter()
    events = [(int(t), 0, int(tid), 0) for t, tid, _ in ready if int(tid) in tr.tids]
    for t, new, old, bits in switch:
        new, old = int(new), int(old)
        if new in tr.tids and new:
            events.append((int(t), 2, new, 0))
        # (State 1: ready, put off its processor by another; 2..: it waits.)
        if old in tr.tids and old and int(bits) >> 8 & 0xFF == 1:
            events.append((int(t), 1, old, 0))
    events.sort()
    for t, what, tid, _ in events:
        if what < 2:
            since.setdefault(tid, t)
        elif tid in since:
            out[tid] += t - since.pop(tid)
    return out


RECORD = np.dtype([("kind", "<u4"), ("thread", "<u4"), ("function", "<u4"), ("cycles", "<u4"), ("begin", "<u8"), ("end", "<u8"),
                   ("what", "<u8"), ("more", "<u8", (3,))])


def frames_in(jobs: str, tr: Trace, begin: int, end: int) -> int:
    rows = np.fromfile(jobs, dtype=RECORD)
    at = tr.qpc0 + (rows["end"][(rows["kind"] & 0xFF) == 6].astype(np.float64) - tr.tsc0) / tr.per_qpc
    return int(((at >= begin) & (at < end)).sum())


def job_spans(jobs: str, tr: Trace):
    """Which job a thread is in at a time of the trace."""
    rows = np.fromfile(jobs, dtype=RECORD)
    rows = rows[(rows["kind"] & 0xFF) == 1]
    of: dict[int, tuple[np.ndarray, np.ndarray, np.ndarray]] = {}
    for tid in np.unique(rows["thread"]):
        r = rows[rows["thread"] == tid]
        r = r[np.argsort(r["begin"], kind="stable")]
        q = [tr.qpc0 + (r[k].astype(np.float64) - tr.tsc0) / tr.per_qpc for k in ("begin", "end")]
        of[int(tid)] = (q[0], q[1], r["function"])

    def at(tid: int, when: int) -> str:
        if tid not in of:
            return "(no jobs seen)"
        b, e, f = of[tid]
        i = int(np.searchsorted(b, when, side="right")) - 1
        return f"title@{0x1_4000_0000 + int(f[i]):x}" if i >= 0 and when <= e[i] else "(the loop)"

    return at


if __name__ == "__main__":
    main()
