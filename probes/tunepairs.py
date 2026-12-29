"""A benchmark whose title numbers change by pass (LARP_TITLE_TUNE=passes:<state>|<state>), its passes compared in pairs:
python probes/tunepairs.py <tag>  (docs/topics/title-cpu.md "Trying the title's numbers").

The first state holds in the odd passes, the second in the even ones; each pass is set against the one after it, phase by phase, once from
the first pass on and once from the second: the first pass may have the end of the load in it, and always the first state.
Below the frames, where the run timed the title's calls (without LARP_APITIME=0): ms and calls a frame of each, medians by state.
"""
import csv
import math
import re
import sys

from roots import ROOT

LOGS = ROOT / "Logs"
# The 95 % points of Student's t for 1, 2, .. pairs less one.
T = [12.71, 4.30, 3.18, 2.78, 2.57, 2.45, 2.36, 2.31, 2.26, 2.23, 2.20, 2.18, 2.16, 2.14, 2.13, 2.12, 2.11, 2.10, 2.09, 2.09]


def median(v: list) -> float:
    return sorted(v)[len(v) // 2] if v else float("nan")


def frames(tag: str) -> None:
    by: dict = {}
    with open(rf"{LOGS}\bench-{tag}-segments.csv", encoding="utf-8") as f:
        for s in csv.DictReader(f):
            if s["phase"] != "travel":
                by[(s["spot"], s["phase"], int(s["pass"]))] = (float(s["avg_ms"]), float(s["p99_ms"]))
    for start in (1, 2):
        pairs = []
        for (*at, n), one in sorted(by.items()):
            other = by.get((*at, n + 1))
            if n >= start and (n - start) % 2 == 0 and other:
                pairs.append((one, other) if n % 2 == 1 else (other, one))
        if len(pairs) < 2:
            print(f"from pass {start}: {len(pairs)} pairs of passes: too few")
            continue
        print(f"from pass {start}, {len(pairs)} pairs:", " ".join(f"{b[0] - a[0]:+.2f}" for a, b in pairs))
        for i, what in enumerate(("mean", "p99")):
            d = [b[i] - a[i] for a, b in pairs]
            m = sum(d) / len(d)
            sd = math.sqrt(sum((x - m) ** 2 for x in d) / (len(d) - 1))
            first, second = (sum(p[n][i] for p in pairs) / len(pairs) for n in (0, 1))
            error = T[min(len(d) - 2, len(T) - 1)] * sd / math.sqrt(len(d))
            print(f"  {what:5} first {first:6.2f} second {second:6.2f} ms, second less first {m:+.2f} +- {error:.2f}")


def calls(tag: str) -> None:
    lines: dict = {}
    state, world, states = None, False, set()
    with open(rf"{LOGS}\probe-{tag}.log", encoding="utf-8", errors="replace") as f:
        for line in f:
            m = re.search(r"title tune: state (\d)", line)
            if m:
                state = int(m.group(1))
                states.add(state)
            if state is None or "apitime: role=" not in line:
                continue
            role = re.search(r"role=(\S+)", line).group(1)
            v = {n: tuple(map(float, x.split("/")[:2])) for n, x in re.findall(r"((?:list|queue|descriptor|resource)::\w+)[ =:]([\d./]+)", line)}
            if role == "rec":
                # (The benchmark's own frames have over 10,000 indirect draws; those of the load and the travel have not.)
                world = v.get("list::execute_indirect", (0, 0))[1] > 10_000
            if role in ("rec", "render", "submit") and world:
                for name, (ms, n) in v.items():
                    lines.setdefault((role, name), {}).setdefault(state, []).append((ms, n))
    if states != {0, 1}:
        print(f"the log tells of the states {sorted(states)}: expected 0 and 1")
    if not lines:
        print("no times of the title's calls in this run (LARP_APITIME=0?)")
        return
    print(f"{'role name':42} {'first ms':>9} {'calls':>9} | {'second ms':>10} {'calls':>9}  lines")
    for (role, name), s in sorted(lines.items(), key=lambda x: -median([a for a, _ in x[1].get(0, [(0, 0)])])):
        a, b = s.get(0, []), s.get(1, [])
        print(f"{role + ' ' + name:42} {median([x for x, _ in a]):9.2f} {median([x for _, x in a]):9.1f} | "
              f"{median([x for x, _ in b]):10.2f} {median([x for _, x in b]):9.1f}  {len(a)}/{len(b)}")


if __name__ == "__main__":
    if len(sys.argv) != 2:
        raise SystemExit(__doc__)
    frames(sys.argv[1])
    calls(sys.argv[1])
