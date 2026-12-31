"""C3HUNT. Follow the consumer semaphore at FUN_142481e90 back through one present.

A WAKE is the call to signal a handle, not the kernel's scheduling decision.
A link is an inference only when a single observed signal agrees with the wait.
No signal, competing signals, reused jobs and uncovered thread time stay unknown.
"""

from __future__ import annotations

from collections import Counter
import heapq
import numpy as np

from jobs import JOB, PUT, WAIT, WAKE, ITEM, title
from jobwindow import Capture, Index, SITE, check

MIN_US = 100  # recording items' wait threshold in sixty/items.rs


def name(row):
    return title(int(row["function"]))


def place(row):
    return title(int(row["more"][0]) & 0xFFFFFFFF)


def item(row):
    bits = int(row["what"])
    return f"item {name(row)}/{bits & 0xFFFFFFFF}/{bits >> 32}"


class Frame:
    def __init__(self, rows, threads):
        kinds = rows["kind"] & 255
        self.work = {k: Index(rows[kinds == k], "thread") for k in (WAIT, JOB, ITEM)}
        self.jobs = Index(rows[kinds == JOB], "what")
        self.puts = Index(rows[kinds == PUT], "what")
        self.wakes = Index(rows[kinds == WAKE], "what")
        self.waits = Index(rows[kinds == WAIT], "what")
        self.threads = threads

    def role(self, tid):
        return self.threads.get(tid, "unidentified")

    def signal(self, wait, start, end):
        handle = int(wait["what"])
        if not handle:
            return None, "unknown handle"
        wakes = self.wakes.before(handle, end + 1, start)
        if len(wakes) != 1:
            return None, "unknown multiple wakes" if len(wakes) else "unknown no wake"
        wake = wakes[0]
        tid, when = int(wake["thread"]), int(wake["begin"])
        other = self.waits.before(handle, when + 1, 0)
        if np.count_nonzero(other["end"] >= when) != 1:
            return None, "unknown competing waiters"
        if tid == int(wait["thread"]):
            return None, "unknown self wake"
        sender = self.role(tid)
        parent = int(wake["more"][0])
        if parent:
            job = self.work[JOB].before(tid, when + 1)
            if (job is None or int(job["end"]) < when or int(job["what"]) != parent
                    or job["function"] != wake["function"]):
                return None, f"unknown unpaired {sender} wake in {name(wake)}"
            sender += " job " + name(job)
        return wake, sender

    def queue(self, job, start):
        """One PUT since the previous observed use of this address, same function."""
        key, when = int(job["what"]), int(job["begin"])
        if key == 0:
            return None
        prior = self.jobs.before(key, when)
        if prior is not None:
            start = max(start, int(prior["end"]))
        puts = self.puts.before(key, when + 1, start)
        if len(puts) != 1 or puts[0]["function"] != job["function"]:
            return None
        put = puts[0]
        if put["more"][0]:
            parent = self.work[JOB].before(put["thread"], int(put["begin"]) + 1)
            if (parent is None or parent["what"] != put["more"][0]
                    or parent["end"] < put["begin"]):
                return None
        return put

    def chain(self, root, floor, nested):
        """Partition [floor, wait.end] in descending time, following unique edges."""
        at, tid = int(root["end"]), int(root["thread"])
        parts = []
        sender = None

        def emit(start, label):
            nonlocal at
            start = max(floor, start)
            check(start <= at, "non-monotone chain")
            if start < at:
                parts.append((start, at, label))
                at = start

        for step in range(5000):
            if at <= floor:
                break
            before = at
            wait = root if not step else self.work[WAIT].before(tid, at)
            job = self.work[JOB].before(tid, at)
            rec = self.work[ITEM].before(tid, at)
            if wait is not None and int(wait["end"]) >= at:
                wb = int(wait["begin"])
                if wb < floor or int(wait["end"]) > at:
                    wake, link = None, "unknown clipped wait"
                else:
                    wake, link = self.signal(wait, wb, at)
                if not step:
                    sender = link
                elif wb >= int(root["begin"]):
                    nested[f"{self.role(tid)} wait at {place(wait)} from {link}"] += at - wb
                if wake is None:
                    emit(wb, f"{link} at {place(wait)} ({self.role(tid)})")
                else:
                    emit(int(wake["begin"]), f"signal to return at {place(wait)} ({self.role(tid)})")
                    tid = int(wake["thread"])
            else:
                # A nested item or wait can end partway through this job.
                boundary = max([floor] + [int(r["end"]) for r in (wait, job, rec)
                                          if r is not None and int(r["end"]) < at])
                doing = job is not None and int(job["end"]) >= at
                recording = rec is not None and int(rec["end"]) >= at
                if doing:
                    boundary = max(boundary, int(job["begin"]))
                if recording:
                    boundary = max(boundary, int(rec["begin"]))
                if recording:
                    label = f"{self.role(tid)} {item(rec)}"
                elif doing:
                    label = f"{self.role(tid)} job {name(job)}"
                else:
                    label = f"unknown gap ({self.role(tid)})"
                emit(boundary, label)
                if doing and at > floor and at == int(job["begin"]):
                    put = self.queue(job, floor)
                    if put is None:
                        # The runtime records the first three waiting successors.
                        # A direct successor on this worker needs no queue event.
                        prev = self.work[JOB].before(tid, at)
                        if (prev is not None and 0 < int(prev["end"]) <= at and int(job["what"])
                                and job["what"] in prev["more"][:(int(prev["kind"]) >> 16) & 255]
                                and not int(prev["kind"]) & 256
                                and not len(self.puts.before(job["what"], at + 1, int(prev["begin"])))):
                            emit(int(prev["end"]), "unknown direct handoff gap")
                        else:
                            emit(floor, f"unknown origin before job {name(job)}")
                    else:
                        emit(int(put["begin"]), f"queued {name(job)}")
                        tid = int(put["thread"])
            if before == at:
                emit(floor, "unknown simultaneous timestamps")
                break
        if at > floor:
            emit(floor, "unknown chain limit")
        check(sum(y - x for x, y, _ in parts) == int(root["end"]) - floor, "chain partition")
        return sender, parts


def report(path, top=8):
    check(1 <= top <= 100, "--top must be 1..100")
    run = Capture(path)
    ms = lambda ticks: 1000 * ticks / run.hz
    totals, senders, nested = Counter(), Counter(), Counter()
    count = duration = short = small = frames = 0
    worst = []
    for index, begin, end, waits, rows in run.windows():
        waits = sorted(waits, key=lambda w: int(w["end"] - w["begin"]), reverse=True)
        frame, here, active = None, 0, 0
        for w in waits:
            wb, we = int(w["begin"]), int(w["end"])
            if (we - wb) * 1000000 < MIN_US * run.hz:
                short += we - wb
                small += 1
                continue
            if frame is None:
                frame = Frame(rows, run.threads)
            sender, chain = frame.chain(w, begin if not active else wb, nested)
            classified = 0
            pieces = []
            for x, y, label in chain:
                n = max(0, y - max(x, wb))
                if n:
                    totals[label] += n
                classified += n
                if not active:
                    pieces.append(f"{ms(y-x):.3f} {label}")
            check(classified == we - wb, "wait partition")
            if not active:
                trail = pieces if len(pieces) <= 12 else pieces[:7] + [f"... {len(pieces)-11} more ..."] + pieces[-4:]
                anchor = (f"longest {ms(we-wb):.3f} ms from {sender}, before {ms(wb-begin):.3f}, after {ms(end-we):.3f}\n"
                          f"    back to start, ms: " + " <- ".join(trail))
            active += 1
            here += classified
            senders[sender] += classified
            check(len(totals) + len(senders) + len(nested) <= 100000, "too many distinct trace labels")
        if active:
            duration += here
            count += active
            frames += 1
            heapq.heappush(worst, (here, index, end-begin, active, anchor))
            if len(worst) > top:
                heapq.heappop(worst)
    raw = sum(int(w["end"] - w["begin"]) for w in run.waits)
    excluded, outside = run.excluded()
    check(len(run.waits) == excluded + small + count and duration + short + outside == raw, "site wait accounting")
    check(duration == sum(totals.values()) == sum(senders.values()), "total chain partition")
    unknown = sum(n for k, n in totals.items() if k.startswith("unknown"))
    lines = [f"events={len(run.rows)} lost=0 bytes={run.rows.nbytes} checked: {run.events}",
             f"submit {title(SITE)}: {len(run.waits)} waits {ms(raw):.3f} ms, "
             f"boundary/excluded {excluded} ({ms(outside):.3f} ms), "
             f"under {MIN_US} us {small} ({ms(short):.3f} ms)",
             f"traced {count} waits in {frames} present intervals, {ms(duration):.3f} ms, "
             f"unknown {ms(unknown):.3f} ms, partitions checked",
             "Links are inferred. Signal calls precede OS completion. The writer can omit thread tails even at lost=0.",
             "Present numbers are chronological trace ordinals. The first interval and straddling waits are excluded."]
    for heading, groups in [("root signal source, by wait duration", senders), ("time inside submit waits", totals)]:
        lines.append(heading)
        shown = groups.most_common(top)
        lines.extend(f"  {ms(n):9.3f} ms  {label}" for label, n in shown if n)
        rest = duration - sum(n for _, n in shown)
        if rest:
            lines.append(f"  {ms(rest):9.3f} ms  other")
    if nested:
        lines.append("nested wait sites in these paths (overlap, do not add)")
        lines.extend(f"  {ms(n):9.3f} ms  {label}" for label, n in nested.most_common(top))
    for wait, index, span, n, anchor in sorted(worst, reverse=True):
        lines.append(f"present {index}: {ms(span):.3f} ms, {n} waits {ms(wait):.3f} ms, {anchor}")
    return "\n".join(lines)
