"""C3HUNT. Bounded indexes for the title's 64-byte jobs trace, one present at a time."""
from __future__ import annotations

import os
import numpy as np

from jobs import RECORD, JOB, PUT, WAIT, WAKE, TICK, PRESENT, ITEM

SITE = 0x02481F73
CHUNK = 131072
MAX_FRAME = 400000


def check(ok, reason):
    if not ok:
        raise ValueError(reason)


def chunks(rows):
    for at in range(0, len(rows), CHUNK):
        yield at, rows[at:at + CHUNK]


class Capture:
    def __init__(self, path):
        meta, self.threads = {}, {}
        with open(path + ".txt", encoding="utf-8-sig") as src:
            for line in src:
                w = line.split()
                if not w:
                    continue
                if w[0] == "thread":
                    self.threads[int(w[1])] = w[2]
                elif w[0] in ("hz", "events", "lost"):
                    check(w[0] not in meta, "duplicate " + w[0])
                    meta[w[0]] = int(w[1])
        check(len(meta) == 3 and meta["hz"] > 0, "missing or invalid hz/events/lost")
        check(meta["lost"] == 0, f"lost={meta['lost']}, incomplete trace")
        self.hz, n = meta["hz"], meta["events"]
        # Writer checks MOST at the start of a handover of at most 1024 events.
        check(0 < n <= 30000000 + 1023, "invalid event count")
        check(os.path.getsize(path) == n * RECORD.itemsize, "file length differs from events × 64")
        self.rows = np.memmap(path, dtype=RECORD, mode="r")
        totals = np.zeros(ITEM + 1, dtype=np.int64)
        frames, waits, count = [], [], 0
        for _, r in chunks(self.rows):
            kind = (r["kind"] & 255).astype(np.intp)
            check(np.all((kind >= JOB) & (kind <= ITEM)), "unknown event kind")
            check(np.all(r["end"] >= r["begin"]), "backward record")
            check(np.all((r["end"] == r["begin"]) | ((kind != PUT) & (kind != WAKE))), "non-point PUT/WAKE")
            totals += np.bincount(kind, minlength=ITEM + 1)
            mask = (kind == WAIT) & ((r["more"][:, 0] & 0xFFFFFFFF) == SITE)
            count += int(mask.sum())
            check(totals[PRESENT] <= 100000 and count <= 500000, "too many presents or site waits")
            frames.append(r[kind == PRESENT])
            waits.append(r[mask])
        check(int(totals.sum()) == n, "event count mismatch")
        self.events = " ".join(f"{k}={v}" for k, v in zip("job put wait wake tick present item".split(), totals[1:]))
        self.frames = np.concatenate(frames)
        self.frames.sort(order="end")
        ends = self.frames["end"]
        check(len(ends) >= 2 and np.all(ends[1:] > ends[:-1]), "need distinct consecutive presents")
        self.waits = np.concatenate(waits)
        self.waits.sort(order="begin")
        tids = np.unique(self.waits["thread"])
        check(len(tids) == 1 and self.threads.get(int(tids[0])) == "submit",
              f"need a single identified submit thread at {SITE:#x}, found {tids[:8].tolist()}")
        check(np.all(self.waits["begin"][1:] >= self.waits["end"][:-1]), "overlapping submit waits")

    def excluded(self):
        # Independently assign by wait start, while windows() assigns by end.
        ends = self.frames["end"]
        slots = np.searchsorted(ends, self.waits["begin"], side="right")
        # A zero-duration wait exactly at an end belongs to that interval.
        zero = self.waits["begin"] == self.waits["end"]
        slots[zero] = np.searchsorted(ends, self.waits["begin"][zero])
        within = (slots != 0) & (slots < len(ends))
        frames = self.frames[slots.clip(max=len(ends)-1)]
        within &= (self.waits["begin"] >= frames["begin"]) & (self.waits["end"] <= frames["end"])
        outside = self.waits[~within]
        return len(outside), sum(int(w["end"] - w["begin"]) for w in outside)

    def windows(self):
        # Record batches are not globally ordered. Bucket only uint32 offsets,
        # not millions of Python timestamps, handles or copies of the records.
        ends = self.frames["end"].copy()
        bins = [[] for _ in ends]
        parts = 0
        for base, r in chunks(self.rows):
            kind = r["kind"] & 255
            ids = np.flatnonzero((kind != TICK) & (kind != PRESENT) & (r["end"] >= ends[0]))
            frame = np.searchsorted(ends, r["begin"][ids])
            order = np.argsort(frame, kind="stable")
            starts = frame[order]
            indexes = (ids[order] + base).astype(np.uint32)
            keys, offsets = np.unique(starts, return_index=True)
            parts += len(keys)
            check(parts <= 500000, "excessive frame fragmentation")
            for key, group in zip(keys, np.split(indexes, offsets[1:])):
                if key < len(ends):
                    bins[key].append(group)
        carry = np.empty(0, dtype=np.uint32)
        stop = np.searchsorted(self.waits["end"], ends, side="right")
        visited = 0
        for i, end in enumerate(ends):
            size = len(carry) + sum(map(len, bins[i]))
            visited += size
            check(size <= MAX_FRAME, f"present {i+1} exceeds event budget")
            check(visited <= 4 * len(self.rows) + MAX_FRAME, "too many spanning records")
            ids = np.concatenate([carry] + bins[i])
            bins[i].clear()
            rows = self.rows[ids]
            carry = ids[rows["end"] > end]
            if not i or stop[i] == stop[i-1]:
                continue
            # PRESENT.begin is reconstructed from elapsed microseconds. Never
            # cross a pause in recording or assign overlapping time twice.
            begin = max(int(ends[i-1]), int(self.frames[i]["begin"]))
            waits = self.waits[stop[i-1]:stop[i]]
            waits = waits[waits["begin"] >= begin]
            if len(waits):
                yield i+1, begin, int(end), waits, rows


class Index:
    """Search one frame by key and timestamp. Keys never pass through floating point."""

    def __init__(self, records, name):
        self.rows = records[np.lexsort((records["begin"], records[name]))]
        self.keys = self.rows[name].copy()
        self.times = self.rows["begin"].copy()

    def before(self, key, time, first=None):
        k = self.keys.dtype.type(key)
        a = self.keys.searchsorted(k)
        b = self.keys.searchsorted(k, "right")
        times = self.times[a:b]
        hi = times.searchsorted(np.uint64(time))
        if first is None:
            return self.rows[a + hi - 1] if hi else None
        lo = times.searchsorted(np.uint64(first))
        return self.rows[a + lo:a + hi]
