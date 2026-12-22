"""The title's recording items one by one (LARP_ITEMS=<file>, docs/topics/core3-sixty-line.md "Items one by one").

  python probes\\items.py <file> [--after S] [--top N]

A frame is the run of items between two gaps in the recording; a list comes at most once in it, or a frame's own
number of times. Prints how much more each draw list has in the frames with many draws than in the median frame, and how
often it comes at all.
"""

import collections
import statistics
import sys


def taken(args: list[str], name: str, other: str) -> str:
    if name not in args:
        return other
    i = args.index(name)
    value = args[i + 1]
    del args[i : i + 2]
    return value


def main() -> None:
    args = sys.argv[1:]
    after, top = float(taken(args, "--after", "0")) * 1e6, int(taken(args, "--top", "25"))
    if not args:
        raise SystemExit(__doc__)
    items, presents = [], []
    with open(args[0], encoding="utf-8") as f:
        for line in f:
            w = line.split()
            if int(w[1]) < after:
                continue
            if w[0] == "p":
                presents.append((int(w[1]), int(w[2])))
            else:
                items.append((int(w[1]), int(w[2]), f"{w[3]}/{w[4]}/{w[5]}", int(w[6]), int(w[7])))
    items.sort()
    # The list that comes most evenly once a frame begins one: the first by time of the lists seen about once a present.
    count = collections.Counter(i[2] for i in items)
    once = [k for k, n in count.items() if abs(n - len(presents)) <= 0.02 * len(presents)]
    print(f"{len(items)} items of {len(count)} lists, {len(presents)} presents; lists once a present: {len(once)}")
    if not once:
        raise SystemExit("no list comes once a present")
    order = sorted(once, key=lambda k: next(i for i, x in enumerate(items) if x[2] == k))
    lead = order[0]
    frames: list[list] = []
    for x in items:
        if x[2] == lead:
            frames.append([])
        if frames:
            frames[-1].append(x)
    frames = frames[1:-1]
    print(f"frames by {lead}: {len(frames)}")
    draws = [sum(x[3] for x in f) for f in frames]
    span = [max(x[0] + x[1] for x in f) - f[0][0] for f in frames]
    begin = [f[0][0] for f in frames]
    length = [b - a for a, b in zip(begin, begin[1:])]
    dm, lm = statistics.median(draws), statistics.median(length)
    q = sorted(draws)
    print(f"draws a frame: median {dm:.0f}, p90 {q[len(q) * 9 // 10]}, p99 {q[len(q) * 99 // 100]}; begin to begin median {lm / 1e3:.1f} ms")
    long = [i for i, l in enumerate(length) if l > 1.45 * lm]
    print(
        f"long by the recording's beat: {len(long)}; their draws {statistics.mean(draws[i] for i in long) if long else 0:.0f}, "
        f"their recording {statistics.mean(span[i] for i in long) / 1e3 if long else 0:.1f} ms (others "
        f"{statistics.mean(s for i, s in enumerate(span[:-1]) if length[i] <= 1.45 * lm) / 1e3:.1f})"
    )
    many = [i for i, d in enumerate(draws) if d > 1.3 * dm]
    print(f"frames with over 1.3 times the median's draws: {len(many)}")
    for name, chosen in (("many draws", many), ("long", long)):
        if not chosen:
            continue
        chosen_set = set(chosen)
        rows = []
        per = [collections.defaultdict(lambda: [0, 0, 0]) for _ in frames]
        for i, f in enumerate(frames):
            for _, us, key, d, c in f:
                e = per[i][key]
                e[0] += d
                e[1] += us
                e[2] += c
        for key in count:
            a = [per[i][key] if key in per[i] else (0, 0, 0) for i in chosen]
            b = [per[i][key] if key in per[i] else (0, 0, 0) for i in range(len(frames)) if i not in chosen_set]
            mean = lambda v, j: sum(x[j] for x in v) / max(len(v), 1)
            there = [sum(1 for x in v if any(x)) / max(len(v), 1) for v in (a, b)]
            rows.append((mean(a, 0) - mean(b, 0), key, mean(b, 0), mean(a, 1) - mean(b, 1), mean(b, 1), mean(a, 2) - mean(b, 2), there))
        total = sum(r[0] for r in rows)
        print(f"== {name}: {len(chosen)} frames, {total:.0f} draws more than the others")
        print("   draws more  (others)   ms more (others)  dispatches more  there in: these, others  list")
        for r in sorted(rows, key=lambda r: -max(r[0], r[3] / 10))[:top]:
            print(f"   {r[0]:9.0f} {r[2]:9.0f} {r[3] / 1e3:9.2f} {r[4] / 1e3:8.2f} {r[5]:12.0f} {r[6][0]:13.2f} {r[6][1]:7.2f}   {r[1]}")


if __name__ == "__main__":
    main()
