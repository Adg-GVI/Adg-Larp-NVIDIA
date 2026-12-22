"""steps.py <steps.csv> <run's log> [phase]: what comes in along a flight, by the metre (LARP_STEPS, larp_hle::steps).

For each pass of the benchmark's phase (default: route): how far the title's streaming focus lay from its camera, in how many of the
frames the focus stood still while the camera moved, and how evenly textures and modules came in over the way:
  burst   the variance over the mean of what came in per 10 m (1: as chance would have it; more: in lumps)
  top10%  the share of all that came in the busiest tenth of the way (0.10: perfectly even)
  every   the distance after which the lumps come again (the autocorrelation's highest peak from 20 m on), and how strong
The passes' frames are checked against each other: metres flown and frames.
"""
import collections
import csv
import datetime
import re
import sys

STEP_M = 10.0


def segments(log):
    """(pass, phase, utc ms from, to) of the benchmark's marks."""
    out = []
    for l in open(log, encoding="utf-8", errors="replace"):
        if "bench: " not in l:
            continue
        m = re.search(r"(\d{4}-\d\d-\d\dT[\d:.]+)Z.*bench: (?:segment (\d+) (\d+) (\S+) (\w+)|end|done)", l)
        if not m:
            continue
        at = datetime.datetime.fromisoformat(m[1][:26] + "+00:00").timestamp() * 1000
        if out and out[-1][3] is None:
            out[-1][3] = at
        if m[2]:
            out.append([int(m[3]), m[5], at, None])
    return [s for s in out if s[3]]


def dist(a, b):
    return sum((x - y) ** 2 for x, y in zip(a, b)) ** 0.5


def again(v):
    """The lag (in steps) from 20 m on at which `v` is most like itself, and how much."""
    mean = sum(v) / len(v)
    d = [x - mean for x in v]
    all_ = sum(x * x for x in d) or 1.0
    best = max(range(2, max(3, len(v) // 2)), key=lambda k: sum(a * b for a, b in zip(d, d[k:])) / all_)
    return best, sum(a * b for a, b in zip(d, d[best:])) / all_


def main():
    rows = list(csv.DictReader(open(sys.argv[1], encoding="utf-8")))
    phase = sys.argv[3] if len(sys.argv) > 3 else "route"
    print("pass frames  metres | focus: from camera mean/most  still% | per 10 m: textures burst top10% every(strength) | modules burst top10% every(strength)")
    for n, name, at, to in segments(sys.argv[2]):
        if name != phase:
            continue
        r = [x for x in rows if at <= int(x["utc_ms"]) < to]
        if len(r) < 20:
            print(n, "too few frames:", len(r))
            continue
        cam = [tuple(float(x[k]) for k in "xyz") for x in r]
        foc = [tuple(float(x["f" + k]) for k in "xyz") for x in r]
        # (No place of its own: the player's, who stands where the flight began.)
        foc = [f if x["focus"] == "2" else cam[0] for f, x in zip(foc, r)]
        way, still, moved = 0.0, 0, 0
        bins = collections.defaultdict(lambda: [0, 0])
        for i in range(1, len(r)):
            step = dist(cam[i], cam[i - 1])
            way += step
            if step > 0.05:
                moved += 1
                still += dist(foc[i], foc[i - 1]) < 1e-3
            b = bins[int(way / STEP_M)]
            b[0] += int(r[i]["new"]) + int(r[i]["raised"])
            b[1] += int(r[i]["made"])
        off = [dist(a, b) for a, b in zip(cam, foc)]
        said = f"{n:4} {len(r):6} {way:7.0f} | {sum(off) / len(off):7.1f} {max(off):7.1f}  {100 * still / max(moved, 1):4.0f}% |"
        for k in (0, 1):
            v = [bins[i][k] for i in range(int(way / STEP_M))]
            mean = sum(v) / len(v)
            var = sum((x - mean) ** 2 for x in v) / len(v)
            top = sum(sorted(v, reverse=True)[: max(1, len(v) // 10)]) / max(sum(v), 1)
            lag, strong = again(v)
            said += f" {sum(v):6} {var / max(mean, 1e-9):7.1f} {top:5.2f} {lag * STEP_M:4.0f} m ({strong:+.2f}) |"
        print(said)


if __name__ == "__main__":
    main()
