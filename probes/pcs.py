"""Where the processor time goes, by place: python probes/pcs.py <file> <larp.exe> [kinds] [--by function|line|from|<text>] [--top n]

<file> is what a run with LARP_SIXTY=1 or 2 and LARP_PCS=<file> wrote (docs/topics/core3-sixty-line.md "Places").
<larp.exe> is the build that ran, its .pdb beside it. Without kinds: the kinds of threads and the modules in each.
kinds: jobs, rec, comp, submit, dstorage, ... joined by commas, or `all`; rec:<function>/<int>/<slot> is one draw list,
its waits among its places; job:0x<function> is one job of the workers (its function as an offset in the title).
--by function (default): the innermost function (the title's and the drivers' by the unwind tables), line: file and
line of the layer's code, from: with the title's or the layer's function that called it, a text: the innermost
inlined frame whose function holds it (`--by draw::`).
"""

from __future__ import annotations

import bisect
import collections
import ctypes
import os
import struct
import sys
from ctypes import wintypes

from roots import title

TITLE = str(title())


class Names:
    """The inlined frames at a place of an exe, innermost first."""

    def __init__(self, exe: str) -> None:
        self.dbg = dbg = ctypes.WinDLL("dbghelp")
        self.proc = proc = wintypes.HANDLE(0x4C41)
        self.met: dict[int, list[tuple[str, str]]] = {}
        u64, u32, p = ctypes.c_uint64, wintypes.DWORD, ctypes.c_void_p
        dbg.SymInitializeW.argtypes = [wintypes.HANDLE, wintypes.LPCWSTR, wintypes.BOOL]
        dbg.SymLoadModuleExW.argtypes = [wintypes.HANDLE, p, wintypes.LPCWSTR, p, u64, u32, p, u32]
        dbg.SymLoadModuleExW.restype = u64
        dbg.SymAddrIncludeInlineTrace.argtypes = [wintypes.HANDLE, u64]
        dbg.SymAddrIncludeInlineTrace.restype = u32
        dbg.SymQueryInlineTrace.argtypes = [wintypes.HANDLE, u64, u32, u64, u64, p, p]
        dbg.SymFromInlineContextW.argtypes = [wintypes.HANDLE, u64, u32, p, p]
        dbg.SymGetLineFromInlineContextW.argtypes = [wintypes.HANDLE, u64, u32, u64, p, p]
        dbg.SymSetOptions(0x2 | 0x10 | 0x200)  # SYMOPT_UNDNAME | SYMOPT_LOAD_LINES | SYMOPT_FAIL_CRITICAL_ERRORS
        if not dbg.SymInitializeW(proc, os.path.dirname(os.path.abspath(exe)), False):
            raise SystemExit("no symbols")
        self.base = dbg.SymLoadModuleExW(proc, None, exe, None, 0x1000_0000, 0, None, 0)

    def at(self, rva: int) -> list[tuple[str, str]]:
        if rva in self.met:
            return self.met[rva]
        dbg, proc, a = self.dbg, self.proc, self.base + rva
        n = dbg.SymAddrIncludeInlineTrace(proc, a)
        ctx, frame = wintypes.DWORD(0), wintypes.DWORD(0)
        out = []
        ok = n and dbg.SymQueryInlineTrace(proc, a, 0, a, a, ctypes.byref(ctx), ctypes.byref(frame))
        contexts = [ctx.value + i for i in range(n + 1)] if ok else [0]
        for c in contexts:
            buf = ctypes.create_string_buffer(88 + 2 * 1024)
            ctypes.c_uint32.from_buffer(buf, 0).value = 88
            ctypes.c_uint32.from_buffer(buf, 80).value = 1000
            disp = ctypes.c_uint64(0)
            if not dbg.SymFromInlineContextW(proc, a, c, ctypes.byref(disp), buf):
                continue
            size = ctypes.c_uint32.from_buffer(buf, 76).value
            name = bytes(buf[84 : 84 + 2 * size]).decode("utf-16-le", "replace")
            line = ctypes.create_string_buffer(40)
            ctypes.c_uint32.from_buffer(line, 0).value = 40
            ldisp = wintypes.DWORD(0)
            where = "?"
            if dbg.SymGetLineFromInlineContextW(proc, a, c, 0, ctypes.byref(ldisp), line):
                at = ctypes.c_void_p.from_buffer(line, 24).value
                file = ctypes.wstring_at(at) if at else "?"
                where = f"{os.path.basename(file)}:{ctypes.c_uint32.from_buffer(line, 16).value}"
            out.append((name, where))
        self.met[rva] = out
        return out


class Functions:
    """The functions of a 64-bit image by its exception directory: the start of the one that holds a place."""

    def __init__(self, path: str) -> None:
        self.starts: list[int] = []
        self.ends: list[int] = []
        try:
            with open(path, "rb") as f:
                head = f.read(8192)
                pe = struct.unpack_from("<I", head, 60)[0]
                sections, optional = struct.unpack_from("<H12xH", head, pe + 6)
                at, size = struct.unpack_from("<II", head, pe + 24 + 112 + 24)
                for i in range(sections):
                    s = pe + 24 + optional + 40 * i
                    vs, va, rs, raw = struct.unpack_from("<IIII", head, s + 8)
                    if va <= at < va + max(vs, rs):
                        f.seek(at - va + raw)
                        rows = sorted(r[:2] for r in struct.iter_unpack("<III", f.read(size - size % 12)) if r[0])
                        self.starts, self.ends = [r[0] for r in rows], [r[1] for r in rows]
        except OSError:
            pass

    def of(self, rva: int) -> int:
        i = bisect.bisect_right(self.starts, rva) - 1
        return self.starts[i] if i >= 0 and rva < self.ends[i] else rva & ~0xFF


class Stubs:
    """Whether a place of a system DLL is the one after its `syscall`: a thread there waits, or is in the kernel."""

    def __init__(self) -> None:
        self.files: dict[str, tuple[bytes, list[tuple[int, int, int]]]] = {}

    def at(self, module: str, rva: int) -> bool:
        if module not in ("ntdll", "win32u"):
            return False
        if module not in self.files:
            with open(os.path.join(os.environ["SystemRoot"], "System32", f"{module}.dll"), "rb") as f:
                b = f.read()
            pe = struct.unpack_from("<I", b, 60)[0]
            n, o = struct.unpack_from("<H12xH", b, pe + 6)
            rows = [struct.unpack_from("<III", b, pe + 24 + o + 40 * i + 12) for i in range(n)]
            self.files[module] = b, [(va, va + size, raw) for va, size, raw in rows]
        b, sections = self.files[module]
        return any(va <= rva - 2 < end and b[rva - 2 - va + raw : rva - va + raw] == b"\x0f\x05" for va, end, raw in sections)


def taken(args: list[str], name: str, other: str) -> str:
    if name not in args:
        return other
    i = args.index(name)
    value = args[i + 1]
    del args[i : i + 2]
    return value


def main() -> None:
    args = sys.argv[1:]
    by, top = taken(args, "--by", "function"), int(taken(args, "--top", "45"))
    if len(args) < 2:
        raise SystemExit(__doc__)
    file, exe = args[:2]
    with open(file, encoding="utf-8") as f:
        head = f.readline().split()
        frames, hz = max(int(head[1]), 1), float(head[3])
        lines = f.readlines()
    took = {k: int(c) for k, c in (r[2:].rsplit(" ", 1) for r in lines if r.startswith("= "))}
    rows = [r.rsplit(" ", 5) for r in lines if not r.startswith("= ")]
    stubs = Stubs()
    # (upd:<place> is the job threads' time while the update thread waits there, by looks. A draw list's own kind, rec:<list>, is its whole time, waits and all, beside the threads' kinds.)
    left = lambda r: not r[0].startswith(("rec:", "upd:", "job:")) and stubs.at(r[1], int(r[2], 16))
    waits = sum(int(r[5]) for r in rows if left(r))
    rows = [r for r in rows if not left(r)]
    # A place's weight is its share of its kind; what the kind took, by its threads' own cycles, is `took`.
    # (C3CPU: a job's places, job:<function>, are the job threads' looks by the job under way: their scale.)
    weight: collections.Counter = collections.Counter()
    for r in rows:
        weight[r[0]] += int(r[5])
    for r in rows:
        of = "jobs" if r[0].startswith("job:") else r[0]
        r[5] = int(int(r[5]) * took.get(of, weight[of]) / max(weight[of], 1))
    unplaced = sum(c for k, c in took.items() if not weight[k])
    print(" ".join(head), f"(kinds seen at no place: {unplaced * 1e3 / hz / frames:.1f} ms a frame) (left out, after a system call: {waits * 1e3 / hz / frames:.0f} ms a frame)")

    def ms(c: float) -> float:
        return c * 1e3 / hz / frames

    kinds: collections.Counter = collections.Counter()
    modules: dict[str, collections.Counter] = collections.defaultdict(collections.Counter)
    for kind, module, _, _, _, c in rows:
        kinds[kind] += int(c)
        modules[kind][module] += int(c)
    if len(args) < 3:
        print(f"all threads: {ms(sum(c for k, c in kinds.items() if not k.startswith(('rec:', 'upd:', 'job:')))):.1f} ms a frame")
        for k, c in kinds.most_common(top):
            print(f"  {ms(c):7.2f}  {k:28}", " ".join(f"{m}:{ms(x):.1f}" for m, x in modules[k].most_common(8)))
        return
    names, title = Names(exe), Functions(TITLE)

    def said(place: str) -> str:
        if place == "-":
            return "-"
        module, rva = place.split("+")
        if module == "title":
            return f"title@{0x1_4000_0000 + title.of(int(rva, 16)):x}"
        fs = names.at(int(rva, 16))
        return f"{fs[-1][0][:70]} {fs[-1][1]}" if fs else place

    for want in args[2].split(","):
        got: collections.Counter = collections.Counter()
        for kind, module, rva, one, two, c in rows:
            if want not in ("all", kind):
                continue
            r = int(rva, 16)
            if module == "larp":
                fs = names.at(r) or [("?", "?")]
                if by == "line":
                    ours = next((x for x in fs if ".rs" in x[1] and "larp" in x[0]), fs[-1])
                    what = f"{ours[1]} {ours[0][:80]}"
                elif by in ("function", "from"):
                    what = next((x[0] for x in fs if "larp" in x[0]), fs[-1][0])[:110]
                else:
                    hit = next((x for x in fs if by in x[0]), None)
                    what = f"{hit[0][:90]} {hit[1]}" if hit else f"(not under it) {fs[-1][0][:60]}"
            elif module == "title":
                what = f"title@{0x1_4000_0000 + title.of(r):x}"
            else:
                what = f"[{module}]" + (f"+{r:x}" if module in ("ntdll", "win32u", "kernelbase") else "")
            if by == "from" or module in ("ntdll", "win32u", "kernelbase", "vcruntime140"):
                what += f"  <- {said(one)}" + (f" <- {said(two)}" if by == "from" else "")
            got[what] += int(c)
        print(f"== {want}: {ms(sum(got.values())):.2f} ms a frame")
        for k, c in got.most_common(top):
            print(f"  {ms(c):6.2f}  {k}")


if __name__ == "__main__":
    main()
