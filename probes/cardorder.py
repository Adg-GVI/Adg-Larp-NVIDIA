"""cardorder.py <LARP_CARD_ORDER file> [--window n[,n]] [--least us] [--counters sample.sqlite] [--full]

The card's work in the order it ran (crates/larp-gpu/src/cardorder.rs; docs/topics/core3-card.md "The card's work in order"): the mean frame of the
windows kept, as neighbouring stretches of one kind (draws, compute, the layer's own), each with the names that take most of it, and the holes
between stretches (time no list's timestamps cover, a read-back of timestamps included) by what stands before and after them.

--least: a run of one kind is printed from this many us a frame (default 60). --full: every name by its place in the frame.
--counters: a Nsight Systems sample put into sqlite (counters of set gb20x-gfxt) that overlaps a window: each name's time beside how full the
shader units were in it."""
import argparse
import collections
import re
import sqlite3
import statistics

ap = argparse.ArgumentParser()
ap.add_argument("file")
ap.add_argument("--window", default="")
ap.add_argument("--least", type=float, default=60)
ap.add_argument("--counters", default="")
ap.add_argument("--also", default="")
ap.add_argument("--full", action="store_true")
a = ap.parse_args()

names, windows = {}, []
for line in open(a.file, encoding="utf-8", errors="replace"):
    word, _, rest = line.rstrip("\n").partition(" ")
    if word == "window":
        n, _, p, _, frames = rest.split()
        windows.append({"n": int(n), "pass": int(p), "clock": {}, "day": None, "runs": []})
    elif word == "clock":
        q, card, counter, hz = map(int, rest.split())
        windows[-1]["clock"][q] = (card, counter, hz)
    elif word == "day":
        windows[-1]["day"] = tuple(map(int, rest.split()))
    elif word == "name":
        i, _, text = rest.partition(" ")
        names[int(i)] = text
    elif word in "01":
        i, start, ticks, sub = map(int, rest.split())
        windows[-1]["runs"].append((start, start + ticks, int(word), i, sub))
if a.window:
    keep = {int(n) for n in a.window.split(",")}
    windows = [w for w in windows if w["n"] in keep]
PRESENT = "layer: the present's copy"


def kind(text):
    if text.startswith("draws"):
        return "draws"
    if text.startswith(("compute", "dispatches")) or "[compute " in text:
        return "compute"
    return "layer" if text.startswith("layer") else "other"


def short(text):
    return re.sub(r"\b([0-9a-f]{8})[0-9a-f]{8}\b", r"\1", text.removeprefix("draws: "))


def frames_of(w):
    """The window's whole frames: from the end of one present's copy to the end of the next, the graphics queue's clock."""
    out, now, seen = [], [], False
    for r in w["runs"]:
        now.append(r)
        if names[r[3]] == PRESENT:
            if seen:
                out.append(now)
            now, seen = [], True
    return out


frames = [(w, f) for w in windows for f in frames_of(w)]
if not frames:
    raise SystemExit(f"no whole frame in {len(windows)} windows")
n = len(frames)
ms = lambda w, ticks, q=0: ticks * 1e3 / w["clock"][q][2]
print(f"{a.file}: {n} whole frames of {len(windows)} windows (passes {sorted({w['pass'] for w in windows})})")

by_queue, by_kind = collections.Counter(), collections.Counter()
by_name = collections.defaultdict(lambda: [0.0, 0, []])
holes = collections.defaultdict(lambda: [0.0, 0, []])
both, spans, idle_before = 0.0, [], []
for w, f in frames:
    f = sorted(f)
    first = f[0][0]
    # (The pause before a frame's first list is the card waiting for the processor, not a hole in the frame.)
    reach, last, covered = {0: None, 1: None}, {0: "", 1: ""}, 0.0
    ends = max(r[1] for r in f if r[2] == 0)
    spans.append(ms(w, ends - first))
    for start, end, q, i, sub in f:
        d = ms(w, end - start, q)
        by_queue[q] += d
        by_kind[q, kind(names[i])] += d
        s = by_name[q, i]
        s[0] += d
        s[1] += 1
        s[2].append(ms(w, start - first))
        if reach[q] is not None and start > reach[q]:
            h = holes[q, last[q], names[i]]
            h[0] += ms(w, start - reach[q])
            h[1] += 1
            h[2].append(ms(w, reach[q] - first))
        if reach[q] is None or end >= reach[q]:
            reach[q], last[q] = end, names[i]
    if any(r[2] for r in f):
        other = sorted((r[0], r[1]) for r in f if r[2] == 1)
        for start, end, q, *_ in f:
            if q == 0:
                both += sum(ms(w, max(0, min(end, e) - max(start, s))) for s, e in other if s < end and e > start)
print(f"a frame: {statistics.median(spans):.2f} ms from its first stretch to its last, graphics queue {by_queue[0] / n:.2f} ms in stretches, compute queue {by_queue[1] / n:.2f}, both at once {both / n:.2f}")
print("  " + ", ".join(f"{'compute queue ' if q else ''}{k} {v / n:.2f}" for (q, k), v in by_kind.most_common()))

print("\nholes (no stretch of the queue), ms a frame, times a frame, where in the frame, after what, before what:")
for (q, before, after), (t, c, at) in sorted(holes.items(), key=lambda h: -h[1][0])[:24]:
    print(f"  {t / n:6.3f} {c / n:5.1f}x  at {statistics.median(at):5.1f}  {short(before)[:62]:62} | {short(after)[:62]}{'  (compute queue)' if q else ''}")

# The mean frame, in slices of it: neighbouring stretches of one kind, laid out by the frames' own order.
print(f"\nin order (runs of one kind of {a.least:.0f} us or more, of the middle frame):")
w, f = sorted(frames, key=lambda x: x[1][-1][1] - min(r[0] for r in x[1]))[n // 2]
f = sorted(r for r in f if r[2] == 0)
first, runs = f[0][0], []
for r in f:
    k = kind(names[r[3]])
    if k == "other" and runs:
        k = runs[-1][0]
    if runs and runs[-1][0] == k:
        runs[-1][1].append(r)
    else:
        runs.append((k, [r]))
small = [0, 0.0]
for k, rs in runs:
    total = sum(ms(w, r[1] - r[0]) for r in rs)
    if total * 1e3 < a.least:
        small[0] += 1
        small[1] += total
        continue
    c = collections.Counter()
    for r in rs:
        c[names[r[3]]] += ms(w, r[1] - r[0])
    print(f"  {ms(w, rs[0][0] - first):6.2f} {total:6.3f} ms {k:8} {len(rs):5} stretches, {len(c):4} kinds: " + "; ".join(f"{short(x)[:60]} {v:.2f}" for x, v in c.most_common(3)))
print(f"  ({small[0]} shorter runs: {small[1]:.2f} ms)")

if a.full:
    print("\nevery name by its place: ms a frame, times a frame, first place")
    for (q, i), (t, c, at) in sorted(by_name.items(), key=lambda x: statistics.median(x[1][2])):
        if t / n >= 0.02:
            print(f"  {statistics.median(at):6.2f} {t / n:6.3f} {c / n:6.1f}x {'compute queue ' if q else ''}{short(names[i])[:150]}")

if a.counters:
    import numpy as np

    con = sqlite3.connect(a.counters)
    ids = {m: k for k, m in con.execute("select metricId, metricName from TARGET_INFO_GPU_METRICS")}
    WANT = {
        "geometry": "Vertex/Tess/Geometry Warps [Occupancy %]", "pixels": "Pixel Warps [Occupancy %]", "compute": "Sync CS SM Warps [Occupancy %]",
        "issue": "SM Issue Stage Throughput [Throughput %]", "copy": "Sync Copy Engine Active [Throughput %]",
        "code": "GCC Inst Bandwidth [Throughput %]", "missed": "GCC Inst Miss Bandwidth (Pro) [Throughput %]", "hits": "GCC Inst Hit-Rate (Pro) [Ratio %]",
        "front": "Front End Operations [Throughput %]", "inflight": "Sync Compute in Flight [Throughput %]", "draws": "Draw Started [Draw Calls]",
        "pcie": "PCIe RX Bandwidth [Throughput %]",
    }
    WANT |= {f"also{k}": m for k, m in enumerate(a.also.split(";")) if m}
    if missing := [m for m in WANT.values() if m not in ids]:
        raise SystemExit(f"no such counter: {missing}")
    epoch = con.execute("select utcEpochNs from TARGET_INFO_SESSION_START_TIME").fetchone()[0]
    names_in = [r[0] for r in con.execute("select distinct timestamp from GPU_METRICS order by timestamp")]
    times = np.array(names_in, dtype=np.int64)
    table = {k: np.zeros(len(times)) for k in WANT}
    for k, m in WANT.items():
        got = np.array(con.execute("select timestamp, value from GPU_METRICS where metricId = ?", (ids[m],)).fetchall(), dtype=np.float64)
        table[k][np.searchsorted(times, got[:, 0].astype(np.int64))] = got[:, 1]
    full = table["geometry"] + table["pixels"] + table["compute"]
    step = float(np.median(np.diff(times)))
    starts, ends, which, spans = [], [], [], []
    for w in windows:
        (card, counter, hz), (day_counter, counter_hz, ns) = w["clock"][0], w["day"]
        to_ns = lambda t: ns - epoch + (counter - day_counter) * 1e9 / counter_hz + (t - card) * 1e9 / hz
        whole = frames_of(w)
        if not whole:
            continue
        spans.append((to_ns(whole[0][0][0]), to_ns(whole[-1][-1][1]), len(whole)))
        for s, e, q, i, _ in (r for f in whole for r in f):
            if q == 0:
                starts.append(to_ns(s)), ends.append(to_ns(e)), which.append(i)
    order = np.argsort(starts, kind="stable")
    starts, ends, which = np.array(starts)[order], np.array(ends)[order], np.array(which)[order]
    KIND = {"compute": 1, "draws": -1}
    sort = np.array([KIND.get(kind(names[i]), 0) if i in names else 0 for i in range(max(names) + 1)])
    # What the samples say ran: more compute than drawing, more drawing, or nothing.
    seen = np.where(full < 1, 0, np.sign(table["compute"] - table["geometry"] - table["pixels"]))

    def ran(shift, some):
        """The stretch each sample of `some` lies in, its clock moved by `shift` ns: its number, or -1."""
        t = times[some] + shift
        j = np.searchsorted(starts, t, side="right") - 1
        return np.where((j >= 0) & (t < ends[np.maximum(j, 0)]), which[np.maximum(j, 0)], -1)

    def within(shift):
        t = times + shift
        return np.logical_or.reduce([(t >= s) & (t < e) for s, e, _ in spans])

    def fits(shift):
        """How well the two agree: their correlation over the samples inside the windows (card busy or not, and with what)."""
        some = np.nonzero(within(shift))[0]
        if len(some) < 500:
            return 0.0
        i = ran(shift, some)
        said, busy = np.where(i < 0, 0, sort[np.maximum(i, 0)]), i >= 0
        one = np.corrcoef(busy, full[some] >= 1)[0, 1] + np.corrcoef(said, seen[some])[0, 1]
        return 0.0 if np.isnan(one) else one / 2

    rough = max(range(-400_000, 400_001, 100), key=lambda us: fits(us * 1000.0))
    best = max(range(rough - 100, rough + 101, 10), key=lambda us: fits(us * 1000.0))
    some = np.nonzero(within(best * 1000.0))[0]
    i = ran(best * 1000.0, some)
    frames_in = len(some) * step / statistics.mean((e - s) / c for s, e, c in spans)
    print(f"\ncounters: {len(times)} samples of {step / 1e3:.0f} us, {len(some)} of them in the windows, {frames_in:.1f} frames")
    print(f"  clocks {best / 1e3:.2f} ms apart; agreement {fits(best * 1000.0):.3f} (100 ms off {fits(best * 1000.0 + 1e8):.3f}, 5 ms off {fits(best * 1000.0 + 5e6):.3f})")
    if fits(best * 1000.0) < 0.5:
        raise SystemExit("  the two do not lie on each other: no figures by name")
    a_ms = step / 1e6 / frames_in
    thin = full[some] < 5

    def row(mask, text):
        n, m = mask.sum(), some[mask]
        code = table["code"][m].sum()
        print(f"  {n * a_ms:6.2f} {(mask & thin).sum() * a_ms:6.2f} {full[m].mean():6.1f} {table['issue'][m].mean():6.1f} {table['copy'][m].mean():6.1f} "
              f"{table['inflight'][m].mean():6.1f} {table['code'][m].mean():6.1f} {100 * table['missed'][m].sum() / code if code else 0:6.1f} "
              f"{table['front'][m].mean():6.1f} {table['pcie'][m].mean():5.1f} {table['draws'][m].sum() / frames_in:7.0f}"
              + "".join(f" {table[k][m].mean():10.1f}" for k in table if k.startswith("also")) + f"  {text}")

    print("  ms a frame, of it units under 5 % full; then means in %: units full, issue, copy engine, compute in flight, code asked, missed of it, front end, PCIe; draws a frame" + "".join(f"; {WANT[k]}" for k in WANT if k.startswith("also")))
    kinds = np.array([kind(names[x]) if x >= 0 else "no stretch" for x in i])
    for k in ("draws", "compute", "layer", "other", "no stretch"):
        if (kinds == k).any():
            row(kinds == k, k)
    print("  thin time by the copy engine and by code missed (ms a frame):", ", ".join(
        f"{k} {((kinds == k) & thin).sum() * a_ms:.2f} (copying {((kinds == k) & thin & (table['copy'][some] > 50)).sum() * a_ms:.2f}, "
        f"code missed over 3 % {((kinds == k) & thin & (table['missed'][some] > 3)).sum() * a_ms:.2f})" for k in ("draws", "compute", "layer")))
    print()
    lost = {x: ((i == x) * (100 - np.minimum(full[some], 100))).sum() for x in np.unique(i) if x >= 0}
    for x in sorted(lost, key=lost.get, reverse=True)[:60]:
        row(i == x, short(names[x])[:110])
