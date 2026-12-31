"""The title's jobs one by one, and what a frame waits for: python probes/jobs.py <file> [--top n] [--place <place>] [--chain <function>]

<file> is what a run with LARP_SIXTY=1 or 2 and LARP_JOBS=<file> wrote in one bench pass, <file>.txt beside it
(docs/topics/core3-sixty-line.md "Jobs"). Prints
- the jobs by function: processor time, time under way, runs, ms a frame;
- the update thread's tick followed backwards from its end: while it waits, the thread that woke it; while that one runs a
  job, the job; before the job began, the one that queued it; and so on to the tick's begin. Every moment of a tick is in
  one line of that table, so its lines add up to the tick;
- the same by the wait of the update thread it lies in (--place 0x509898d,...: only those, as `probes/items.py` names them).
--chain <function>: of the ticks' chains, what comes before and after that job.
--submit [--top n]: instead trace long waits at the submit semaphore and the longest wait per present back to its start.
"""

from __future__ import annotations

import bisect
import collections
import sys

import numpy as np

JOB, PUT, WAIT, WAKE, TICK, PRESENT, ITEM = range(1, 8)
RECORD = np.dtype([("kind", "<u4"), ("thread", "<u4"), ("function", "<u4"), ("cycles", "<u4"), ("begin", "<u8"), ("end", "<u8"),
                   ("what", "<u8"), ("more", "<u8", (3,))])


def taken(args: list[str], name: str, other: str) -> str:
    if name not in args:
        return other
    i = args.index(name)
    value = args[i + 1]
    del args[i : i + 2]
    return value


def title(f: int) -> str:
    return f"title@{0x1_4000_0000 + f:x}" if f != 0xFFFFFFFF else "(outside the title)"


class Rows:
    """Rows found by a key, in time: the last one of a key at or before a time."""

    def __init__(self, rows: np.ndarray, key: str) -> None:
        self.rows = rows[np.lexsort((rows["begin"], rows[key]))]
        keys = self.rows[key]
        self.key, first = np.unique(keys, return_index=True)
        self.first = np.append(first, len(keys))
        self.of = {int(k): i for i, k in enumerate(self.key)}
        self.times: dict[int, list[int]] = {}

    def last(self, key: int, when: int):
        i = self.of.get(key)
        if i is None:
            return None
        a, b = int(self.first[i]), int(self.first[i + 1])
        if key not in self.times:
            self.times[key] = self.rows["begin"][a:b].tolist()
        n = bisect.bisect_right(self.times[key], when)
        return self.rows[a + n - 1] if n else None


class Run:
    def __init__(self, file: str) -> None:
        self.kinds: dict[int, str] = {}
        self.hz = 1.0
        with open(file + ".txt", encoding="utf-8") as f:
            for line in f:
                w = line.split()
                if w[0] == "thread":
                    self.kinds[int(w[1])] = w[2]
                elif w[0] == "hz":
                    self.hz = float(w[1])
                elif w[0] in ("events", "lost"):
                    print(w[0], w[1], end="; ")
        rows = np.fromfile(file, dtype=RECORD)
        kind = rows["kind"] & 0xFF
        self.jobs, self.puts, self.waits, self.wakes = rows[kind == JOB], rows[kind == PUT], rows[kind == WAIT], rows[kind == WAKE]
        self.ticks, self.presents, self.items = rows[kind == TICK], rows[kind == PRESENT], rows[kind == ITEM]
        self.by_put, self.by_wake = Rows(self.puts, "what"), Rows(self.wakes, "what")
        self.thread_jobs = self.threads(self.jobs)
        self.thread_waits = self.threads(self.waits)
        self.thread_items = self.threads(self.items)
        self.us = self.hz / 1e6

    @staticmethod
    def threads(rows: np.ndarray) -> dict[int, tuple[np.ndarray, list[int], list[int]]]:
        out = {}
        for t in np.unique(rows["thread"]):
            r = rows[rows["thread"] == t]
            r = r[np.argsort(r["begin"], kind="stable")]
            out[int(t)] = (r, r["begin"].tolist(), r["end"].tolist())
        return out

    def kind(self, thread: int) -> str:
        return self.kinds.get(thread, "ended")

    def path(self, thread: int, end: int, begin: int):
        """The stretches from `end` back to `begin` that the thread's being at `end` hung on: (label, from, to, job or None)."""
        out = []
        t, at, steps = thread, end, 0

        def add(label: str, a: int, b: int, job=None) -> None:
            a = max(a, begin)
            if b > a:
                out.append((label, a, b, job))

        while at > begin and steps < 5000:
            steps += 1
            kind = self.kind(t)
            job = None
            floor = begin
            if t in self.thread_jobs:
                rows, begins, ends = self.thread_jobs[t]
                i = bisect.bisect_left(begins, at) - 1
                if i >= 0:
                    if ends[i] >= at:
                        job, floor = rows[i], begins[i]
                    else:
                        floor = ends[i]
            # The last wait before `at` on this thread that held it.
            wait = None
            if t in self.thread_waits:
                rows, begins, ends = self.thread_waits[t]
                i = bisect.bisect_left(begins, at) - 1
                while i >= 0 and ends[i] - begins[i] < 3 * self.us:
                    i -= 1
                if i >= 0 and ends[i] > floor:
                    wait = rows[i]
            if job is not None:
                label = "job " + title(int(job["function"]))
            elif kind == "jobs":
                label = "worker's loop"
            else:
                label = kind
                if t in self.thread_items:
                    rows, begins, ends = self.thread_items[t]
                    i = bisect.bisect_left(begins, at) - 1
                    if i >= 0 and ends[i] >= at:
                        label = f"{kind} item 0x{int(rows[i]['function']):x}/{int(rows[i]['what']) & 0xFFFFFFFF}/{int(rows[i]['what']) >> 32}"
            if wait is not None:
                wb, we = int(wait["begin"]), min(int(wait["end"]), at)
                add(label, we, at, job)
                wake = self.by_wake.last(int(wait["what"]), we)
                if wake is not None and int(wake["begin"]) >= wb:
                    k = int(wake["begin"])
                    add(f"woken late ({kind})", k, we)
                    t, at = int(wake["thread"]), k
                else:
                    place = int(wait["more"][0]) & 0xFFFFFFFF
                    add(f"{label} waits at 0x{place:x}, not for the title", wb, we)
                    at = wb
                continue
            if job is not None:
                add(label, floor, at, job)
                at = floor
                put = self.by_put.last(int(job["what"]), floor)
                # What the thread ran before: a job that it handed on without a queue has none newer.
                rows, begins, ends = self.thread_jobs[t]
                i = bisect.bisect_left(begins, floor) - 1
                before = ends[i] if i >= 0 else 0
                handed = i >= 0 and floor - before < 20 * self.us and int(job["what"]) in rows[i]["more"].tolist()
                if handed and (put is None or int(put["begin"]) < begins[i]):
                    add("worker's loop", before, at)
                    at = before
                elif put is not None and int(put["begin"]) >= begin:
                    p = int(put["begin"])
                    # Queued: until a worker was free, or was woken.
                    add("queued: " + ("another job ran first" if i >= 0 and before > p else "a worker had to wake"), p, at)
                    t, at = int(put["thread"]), p
                else:
                    add("job from before the tick", begin, at)
                    at = begin
                continue
            if kind == "jobs" and floor > begin:
                add(label, floor, at)
                at = floor
                continue
            add(label, begin, at)
            at = begin
        return out


def main() -> None:
    args = sys.argv[1:]
    if "--submit" in args:
        from jobsubmit import report

        args.remove("--submit")
        try:
            top = int(taken(args, "--top", "8"))
            if len(args) != 1:
                raise SystemExit(__doc__)
            print(report(args[0], top))
        except (OSError, ValueError, IndexError, OverflowError) as error:
            raise SystemExit(f"jobs: submit trace unavailable: {error}") from None
        return
    top = int(taken(args, "--top", "40"))
    want = [int(x, 16) for x in taken(args, "--place", "").split(",") if x]
    chain = taken(args, "--chain", "")
    if not args:
        raise SystemExit(__doc__)
    run = Run(args[0])
    frames = max(len(run.presents), 1)
    ms = lambda c: c * 1e3 / run.hz / frames
    span = (int(run.jobs["end"].max()) - int(run.jobs["begin"].min())) / run.hz
    print(f"{span:.1f} s, {frames} frames of {span * 1e3 / frames:.1f} ms, {len(run.ticks)} ticks; jobs {len(run.jobs) / frames:.0f} a frame, "
          f"queued {len(run.puts) / frames:.0f}, waits {len(run.waits) / frames:.0f}, wakes {len(run.wakes) / frames:.0f}")
    wall = run.jobs["end"] - run.jobs["begin"]
    f, inverse = np.unique(run.jobs["function"], return_inverse=True)
    cpu = np.bincount(inverse, weights=run.jobs["cycles"])
    walls, runs = np.bincount(inverse, weights=wall), np.bincount(inverse)
    print(f"\njobs by function: {ms(cpu.sum()):.1f} ms of processor a frame, {ms(walls.sum()):.1f} under way, {len(f)} functions")
    print("   cpu/frame   wall/frame   runs/frame   us a run (cpu)  function")
    for i in np.argsort(-cpu)[:top]:
        print(f"  {ms(cpu[i]):8.2f} {ms(walls[i]):12.2f} {runs[i] / frames:12.1f} {cpu[i] / runs[i] / run.us:14.1f}   {title(int(f[i]))}")
    shown = np.argsort(-cpu)[:top]
    print(f"  {ms(cpu.sum() - cpu[shown].sum()):8.2f}  in {max(len(f) - top, 0)} more")

    # The ticks, but the first and the last (cut off by the recording).
    ticks = run.ticks[np.argsort(run.ticks["begin"])]
    ticks = ticks[(ticks["begin"] > run.jobs["begin"].min()) & (ticks["end"] < run.jobs["end"].max())]
    if not len(ticks):
        return
    total = collections.Counter()
    cpu_on = collections.Counter()
    met = collections.Counter()
    by_place: dict[str, collections.Counter] = collections.defaultdict(collections.Counter)
    held = collections.Counter()
    nexts, befores = collections.Counter(), collections.Counter()
    length = 0
    for tick in ticks:
        thread, a, b = int(tick["thread"]), int(tick["begin"]), int(tick["end"])
        length += b - a
        path = run.path(thread, b, a)
        rows, begins, ends = run.thread_waits.get(thread, (None, [], []))
        for i, (label, x, y, job) in enumerate(path):
            total[label] += y - x
            met[label] += 1
            if job is not None and (w := int(job["end"]) - int(job["begin"])):
                cpu_on[label] += (y - x) * min(int(job["cycles"]) / w, 1.0)
            # Which wait of the update thread it lies in.
            k = bisect.bisect_right(begins, x) - 1
            at = "(not waiting)"
            if k >= 0 and ends[k] > x and ends[k] - begins[k] > 3 * run.us:
                more = [int(v) for v in rows[k]["more"][:2]]
                at = " < ".join(f"0x{v:x}" for v in (more[0] & 0xFFFFFFFF, more[0] >> 32, more[1] & 0xFFFFFFFF) if v)
            by_place[at][label] += y - x
            held[at] += y - x
            if chain and chain in label:
                if i + 1 < len(path):
                    befores[path[i + 1][0]] += path[i + 1][2] - path[i + 1][1]
                if i:
                    nexts[path[i - 1][0]] += path[i - 1][2] - path[i - 1][1]
    n = len(ticks)
    ms = lambda c: c * 1e3 / run.hz / n
    print(f"\nwhat a tick hangs on ({n} ticks of {ms(length):.1f} ms; the lines add up to {ms(sum(total.values())):.1f}):")
    print("   ms/tick  of it cpu   times/tick")
    for label, c in total.most_common(top):
        print(f"  {ms(c):8.2f} {ms(cpu_on[label]):10.2f} {met[label] / n:12.1f}   {label}" if cpu_on[label] else f"  {ms(c):8.2f} {'-':>10} {met[label] / n:12.1f}   {label}")
    print("\nby the update thread's wait it lies in:")
    for at, c in held.most_common(12):
        if want and not any(f"0x{w:x}" in at for w in want):
            continue
        print(f"  {ms(c):7.2f}  {at}")
        for label, x in by_place[at].most_common(8 if not want else top):
            print(f"      {ms(x):7.2f}  {label}")
    if chain:
        print(f"\nbefore {chain}: " + ", ".join(f"{k} {ms(v):.2f}" for k, v in befores.most_common(8)))
        print(f"after {chain}: " + ", ".join(f"{k} {ms(v):.2f}" for k, v in nexts.most_common(8)))


if __name__ == "__main__":
    main()
