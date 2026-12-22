"""pops.py: surfaces that turn sharp all at once while the camera moves, measured in the picture itself.

  pops.py record <tag> <folder> [minutes]   while the run <tag> flies: the middle of its window ten times a second,
                                            <folder>/<pass>-<utc ms>.jpg, during the benchmark's `route`
  pops.py read <folder> <steps.csv> [arms]  what popped, a line a pass; `arms`: a letter a pass (abbaab), then a line an arm
  pops.py show <folder> <steps.csv> <out.jpg> <pass> [n]  the n pairs with the most of it, before and after, the tiles marked

Each picture is brought back onto the one before by the optical flow between the two (OpenCV's DIS): what is nearer now is
made smaller, with an area filter, so that both hold a surface at the size it had first, and the fine detail (the mean of
the Laplacian's size) of each tile of 32 pixels is compared. Detail that was there to be seen and was not, a tile more than
SHARPER times as detailed, has popped; as many turn softer by the same factor through noise alone (traffic,
shadows, the upscaler), so the figure is the one less the other; the picture's median is taken out first. Tiles the flow
cannot follow (there and back over 1.5 pixels apart) are left out and counted.

By band of the picture (BANDS): `gain`, how much more detail the same surface shows ten metres on, in doublings (a surface that
is as sharp as it can be from afar gains little), and `detail`, how much there is.
"""
import collections
import csv
import datetime
import re
import sys
import time
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

import cv2
import numpy as np

# Of the window: without the panel at the left and the benchmark's line at the bottom.
PART = (0.15, 0.85, 0.30, 0.92)
EVERY_S = 0.1
TILE = 32
SHARPER = 1.3
# Rows of tiles: where the road lies in the benchmark's route, by how far off it is.
BANDS = {"far": (1, 8), "middle": (8, 13), "road ahead": (13, 21), "near": (21, 26)}
AT_LEAST = 1.0  # A tile's detail, in grey levels, below which it is sky or plain.


def utc_ms(line):
    m = re.search(r"(\d{4}-\d\d-\d\dT[\d:.]+)Z", line)
    return int(datetime.datetime.fromisoformat(m[1][:26] + "+00:00").timestamp() * 1000) if m else None


class Window:
    """The visible window of larp.exe, drawn into memory by Windows (it may lie behind others)."""

    def __init__(self):
        import ctypes as c
        import ctypes.wintypes as w

        self.c = c
        self.u, self.g, k = c.WinDLL("user32"), c.WinDLL("gdi32"), c.WinDLL("kernel32")
        u, g = self.u, self.g
        u.SetProcessDPIAware()
        for f in (u.GetWindowDC, g.CreateCompatibleDC, g.CreateCompatibleBitmap, g.SelectObject, k.OpenProcess):
            f.restype = c.c_void_p
        u.GetWindowDC.argtypes = [c.c_void_p]
        u.PrintWindow.argtypes = [c.c_void_p, c.c_void_p, c.c_uint]
        g.CreateCompatibleDC.argtypes = [c.c_void_p]
        g.CreateCompatibleBitmap.argtypes = [c.c_void_p, c.c_int, c.c_int]
        g.SelectObject.argtypes = [c.c_void_p, c.c_void_p]
        g.GetDIBits.argtypes = [c.c_void_p, c.c_void_p, c.c_uint, c.c_uint, c.c_void_p, c.c_void_p, c.c_uint]
        k.OpenProcess.argtypes = [w.DWORD, w.BOOL, w.DWORD]
        k.QueryFullProcessImageNameW.argtypes = [c.c_void_p, w.DWORD, c.c_wchar_p, c.POINTER(w.DWORD)]
        k.CloseHandle.argtypes = [c.c_void_p]
        best = [0, None]

        @c.WINFUNCTYPE(w.BOOL, w.HWND, w.LPARAM)
        def each(h, _):
            pid = w.DWORD()
            u.GetWindowThreadProcessId(w.HWND(h), c.byref(pid))
            p = k.OpenProcess(0x1000, False, pid.value)
            if p:
                name, n = c.create_unicode_buffer(500), w.DWORD(500)
                k.QueryFullProcessImageNameW(p, 0, name, c.byref(n))
                k.CloseHandle(p)
                r = w.RECT()
                if name.value.lower().endswith("larp.exe") and u.IsWindowVisible(w.HWND(h)) and u.GetWindowRect(w.HWND(h), c.byref(r)):
                    area = (r.right - r.left) * (r.bottom - r.top)
                    if area > best[0]:
                        best[:] = [area, (h, r.right - r.left, r.bottom - r.top)]
            return True

        u.EnumWindows(each, 0)
        if not best[1]:
            raise SystemExit("no window of larp.exe")
        self.h, self.x, self.y = best[1]
        dc = u.GetWindowDC(self.h)
        self.dc = g.CreateCompatibleDC(dc)
        self.bmp = g.CreateCompatibleBitmap(dc, self.x, self.y)
        self.old = g.SelectObject(self.dc, self.bmp)
        self.head = (c.c_ubyte * 40)()
        size = (40).to_bytes(4, "little") + self.x.to_bytes(4, "little") + (-self.y).to_bytes(4, "little", signed=True)
        c.memmove(self.head, size + b"\x01\x00\x20\x00" + bytes(24), 40)
        self.data = np.empty((self.y, self.x, 4), np.uint8)

    def shot(self):
        self.u.PrintWindow(self.h, self.dc, 2)
        self.g.SelectObject(self.dc, self.old)
        self.g.GetDIBits(self.dc, self.bmp, 0, self.y, self.data.ctypes.data, self.head, 0)
        self.g.SelectObject(self.dc, self.bmp)
        x0, x1, y0, y1 = PART
        return self.data[int(y0 * self.y) : int(y1 * self.y), int(x0 * self.x) : int(x1 * self.x), :3]


def record(tag, folder, minutes=15.0):
    until, begun = time.time() + 60 * minutes, time.time()
    log = Path(__file__).resolve().parents[1] / "Logs" / f"probe-{tag}.log"
    if not log.parent.exists():  # A worktree in Work\: the runs' logs are the main checkout's.
        log = Path("E:/CGBJ/Logs") / log.name
    out = Path(folder)
    out.mkdir(parents=True, exist_ok=True)
    while time.time() < until and not (log.exists() and log.stat().st_mtime > begun):
        time.sleep(1)
    f = open(log, encoding="utf-8", errors="replace")
    n, win, rest, last = None, None, "", None
    while time.time() < until:
        rest += f.read()
        *lines, rest = rest.split("\n")
        for line in lines:
            m = re.search(r"bench: segment (\d+) (\d+) (\S+) (\w+)", line)
            if m:
                n = int(m[2]) if m[4] == "route" else None
                win = win or (Window() if n else None)
            if "bench: done" in line:
                return
        if n is None:
            time.sleep(0.05)
            continue
        t = time.time()
        p = win.shot()
        small = p[::16, ::16].tobytes()
        if small != last:  # (The same frame again.)
            last = small
            cv2.imwrite(str(out / f"{n}-{int(t * 1000)}.jpg"), p, [cv2.IMWRITE_JPEG_QUALITY, 95])
        time.sleep(max(0.0, EVERY_S - (time.time() - t)))


def tiles(a):
    h, w = a.shape[0] // TILE, a.shape[1] // TILE
    return a[: h * TILE, : w * TILE].reshape(h, TILE, w, TILE).mean(axis=(1, 3))


def pair(paths):
    """Of two pictures: log2 of how much more detail each tile has in the second, less the picture's median; not a number where
    the flow does not hold or there is nothing to see."""
    a, b = (cv2.imread(str(p), cv2.IMREAD_GRAYSCALE) for p in paths)
    half = [cv2.resize(i, None, fx=0.5, fy=0.5, interpolation=cv2.INTER_AREA) for i in (a, b)]
    dis = cv2.DISOpticalFlow_create(cv2.DISOPTICAL_FLOW_PRESET_MEDIUM)
    forth, back = dis.calc(half[0], half[1], None), dis.calc(half[1], half[0], None)
    h, w = half[0].shape
    gx, gy = np.meshgrid(np.arange(w, dtype=np.float32), np.arange(h, dtype=np.float32))
    there = cv2.remap(back, gx + forth[..., 0], gy + forth[..., 1], cv2.INTER_LINEAR, borderValue=(1e3, 1e3))
    apart = np.hypot(*(np.moveaxis(there + forth, -1, 0))) * 2
    H, W = a.shape
    # Read at four points a pixel and averaged: both alike, the first where it is.
    full = cv2.resize(forth, (2 * W, 2 * H), interpolation=cv2.INTER_LINEAR) * 2
    gx, gy = np.meshgrid((np.arange(2 * W, dtype=np.float32) - 0.5) / 2, (np.arange(2 * H, dtype=np.float32) - 0.5) / 2)
    at = [(gx, gy), (gx + full[..., 0], gy + full[..., 1])]
    same = [cv2.resize(cv2.remap(i, *g, cv2.INTER_LINEAR), (W, H), interpolation=cv2.INTER_AREA) for i, g in zip((a, b), at)]
    detail = [tiles(np.abs(cv2.Laplacian(i, cv2.CV_32F))) for i in same]
    apart = tiles(cv2.resize(apart.astype(np.float32), (W, H), interpolation=cv2.INTER_NEAREST))
    use = (apart < 1.5) & (np.minimum(*detail) > 0.3) & (np.maximum(*detail) > AT_LEAST)
    ratio = np.log2(np.maximum(detail[1], 0.1) / np.maximum(detail[0], 0.1))
    ratio = np.where(use, ratio, np.nan)
    if use.sum() < 50:
        return np.full_like(ratio, np.nan)
    return ratio - np.nanmedian(ratio)


def pictures(folder):
    by = collections.defaultdict(list)
    for p in Path(folder).glob("*-*.jpg"):
        n, at = p.stem.split("-")
        by[int(n)].append((int(at), p))
    return {n: sorted(v) for n, v in sorted(by.items())}


def pairs(shots, where=None):
    """Neighbours at most three tenths of a second apart, up to the first jump of the camera (the next pass's landing: the
    recorder hears of the route's end a little late)."""
    out = []
    for a, b in zip(shots, shots[1:]):
        if where is not None and np.linalg.norm(where(b[0]) - where(a[0])) > 60 * (b[0] - a[0]) / 1000 + 1:
            break
        if b[0] - a[0] <= 300:
            out.append((a, b))
    return out


def place(rows):
    at = np.array([int(r["utc_ms"]) for r in rows], dtype=np.float64)
    xyz = np.array([[float(r[k]) for k in "xyz"] for r in rows])
    return lambda t: np.array([np.interp(t, at, xyz[:, i]) for i in range(3)])


def read(folder, steps, arms=""):
    where = place(list(csv.DictReader(open(steps, encoding="utf-8"))))
    limit = np.log2(SHARPER)
    names = "  ".join(f"{b:>10}" for b in BANDS)
    print(f"pass arm pairs  metres  followed | popped (of 1000 tiles a metre)  both ways | gain, doublings per 10 m: {names} | detail: {names}")
    sums = collections.defaultdict(list)
    line = lambda v: "  ".join(f"{x:10.3f}" for x in v)
    with ProcessPoolExecutor(8) as pool:
        for n, shots in pictures(folder).items():
            ps = pairs(shots, where)
            if len(ps) < 10:
                print(n, "too few pictures:", len(shots))
                continue
            way = sum(np.linalg.norm(where(b[0]) - where(a[0])) for a, b in ps)
            r = np.array(list(pool.map(pair, [(a[1], b[1]) for a, b in ps], chunksize=8)))
            seen = np.isfinite(r).sum()
            popped = 1000 * len(ps) * float((r > limit).sum() - (r < -limit).sum()) / max(seen, 1) / max(way, 1e-6)
            # As many tiles that turn sharp as turn soft: flicker, whatever makes it.
            ways = 1000 * len(ps) * float(min((r > limit).sum(), (r < -limit).sum())) / max(seen, 1) / max(way, 1e-6)
            detail = np.mean(list(pool.map(sharp, [a[1] for a, _ in ps[::3]])), axis=0)
            gain = [float(np.nanmedian(r[:, slice(*BANDS[b])])) * 10 * len(ps) / max(way, 1e-6) for b in BANDS]
            arm = arms[n - 1] if n <= len(arms) else "-"
            sums[arm].append((popped, ways, *gain, *detail))
            print(f"{n:4}   {arm} {len(ps):5} {way:7.0f}  {100 * seen / r.size:7.0f}% | {popped:30.2f} {ways:10.2f} | {'':25} {line(gain)} | {'':7} {line(detail)}")
    for arm, rows in sorted(sums.items()) if arms else []:
        for what, v in (("mean", np.mean(rows, axis=0)), ("least", np.min(rows, axis=0)), ("most", np.max(rows, axis=0))):
            k = 2 + len(BANDS)
            print(f"arm {arm} ({len(rows)}) {what:5} {'':17} | {v[0]:30.2f} {v[1]:10.2f} | {'':25} {line(v[2:k])} | {'':7} {line(v[k:])}")


def sharp(path):
    d = tiles(np.abs(cv2.Laplacian(cv2.imread(str(path), cv2.IMREAD_GRAYSCALE), cv2.CV_32F)))
    return [float(d[slice(*rows)].mean()) for rows in BANDS.values()]


def show(folder, steps, out, n, most=4):
    limit = np.log2(SHARPER)
    ps = pairs(pictures(folder)[n], place(list(csv.DictReader(open(steps, encoding="utf-8")))))
    with ProcessPoolExecutor(8) as pool:
        r = list(pool.map(pair, [(a[1], b[1]) for a, b in ps], chunksize=8))
    best = sorted(range(len(ps)), key=lambda i: -int((r[i] > limit).sum()) + int((r[i] < -limit).sum()))[:most]
    rows = []
    for i in sorted(best):
        two = [cv2.imread(str(p[1])) for p in ps[i]]
        for y, x in zip(*np.where(r[i] > limit)):
            cv2.rectangle(two[0], (x * TILE, y * TILE), ((x + 1) * TILE, (y + 1) * TILE), (0, 255, 255), 1)
        cv2.putText(two[0], f"{ps[i][0][0] - ps[0][0][0]} ms", (10, 30), cv2.FONT_HERSHEY_SIMPLEX, 1, (0, 255, 255), 2)
        rows.append(np.hstack(two))
    sheet = np.vstack(rows)
    k = 2400 / sheet.shape[1]
    cv2.imwrite(out, cv2.resize(sheet, None, fx=k, fy=k, interpolation=cv2.INTER_AREA), [cv2.IMWRITE_JPEG_QUALITY, 88])


if __name__ == "__main__":
    cv2.setNumThreads(1)
    what, *rest = sys.argv[1:] or [""]
    if what == "record":
        record(rest[0], rest[1], *map(float, rest[2:3]))
    elif what == "read":
        read(*rest)
    elif what == "show":
        show(*rest[:3], int(rest[3]), *map(int, rest[4:5]))
    else:
        raise SystemExit(__doc__)
