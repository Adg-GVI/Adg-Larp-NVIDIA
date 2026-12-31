"""C3LIVE: what finds, pins and proves a fault by itself over the live line (docs/topics/live.md "Finding a fault by yourself").
`probes/live.py`'s `g` has all of it; `g.help()` lists it. Most needs a dev build (`probes\\Build.ps1 -Dev`): its host has the
monitors, the switches and the samplers. This file has what is made of them: hunts, faults kept, sweeps, comparisons.
"""
import collections
import ctypes
import json
import math
import os
import re
import subprocess
import sys
import time
from pathlib import Path

import livefilm
import liveshader
from livefilm import FAULTS, Film, coloured, films, gray, unrest
from roots import HERE, ROOT

NEEDS_DEV = "the exe is no dev build (probes\\Build.ps1 -Dev makes one; docs/topics/live.md \"The dev build\")"
# What an event's number is measured by when it is looked at again: a meter below. The others are seen again or not.
METER = {"dark": "dark", "white": "white", "blocks": "odd", "colour": "colour", "specks": "specks", "sparks": "sparks", "grain": "grain",
         "flicker": "flicker", "flash": "flicker", "pop": "flicker", "light": "change", "blur": "detail", "hitch": "ms", "draws": "ms", "frozen": "change",
         "broken": "broken"}
# Programs whose loss the picture gets over in some 20 s alone (the eye's own store, c3live11): `pin` leaves them for last. Those it
# meets are added in Work\live\slow-to-heal.json.
SLOW_TO_HEAL = {"5e436c09d90ed218"}
STEADY = {"dark", "white", "blocks", "colour", "specks", "grain", "blur", "broken"}  # Seen in one picture alone.
SLOW_FILE = ROOT / "Work" / "live" / "slow-to-heal.json"
SWITCHES = "none | skip:<hash>,<hash> | put:<stage> <hash> <file> | set:<option>=<value> | cuts:+<word> -<word> | trial:<text> | do:<commands> undo:<commands>"

np = cv2 = Image = ImageDraw = None


def load():
    global np, cv2, Image, ImageDraw
    if np is None:
        import cv2
        import numpy as np
        from PIL import Image, ImageDraw
        livefilm.load()


class Event:
    """Something a monitor saw (docs/topics/live.md "The monitors")."""

    def __init__(self, line):
        c = line.split(" ")
        self.id, self.kind, self.number, self.at_us, self.until_us, self.count = int(c[0]), c[1], *(int(v) for v in c[2:6])
        self.value, self.usual, self.part = float(c[6]), float(c[7]), tuple(float(v) for v in c[8:12])
        self.still, self.making, self.pictures, self.at = c[12] == "1", int(c[13]), int(c[14]), int(c[15])

    def __repr__(self):
        a, b, c, d = self.part
        return (f"event {self.id}: {self.kind} {self.value:.2f} (usual {self.usual:.2f}) at present {self.number}, {self.count} pictures in "
                f"{(self.until_us - self.at_us) / 1e6:.2f} s, part {a:.2f} {b:.2f} {c:.2f} {d:.2f}{', camera still' if self.still else ''}"
                f"{f', {self.making} pipelines being made' if self.making else ''}")


# ---- Meters: a number of pictures one after another (n, rows, columns, RGB) ----

def _blur(f, side):
    return np.stack([cv2.blur(i, (side, side)) for i in f])


def _odd(f):
    """How far the part's light is from the light round it, as a share: for blocks. (Of the whole clip given with its border.)"""
    m = f.mean(0)
    h, w = m.shape
    inner = m[h // 4:h - h // 4, w // 4:w - w // 4]
    border = np.concatenate([m[:h // 8 + 1].ravel(), m[-h // 8:].ravel(), m[:, :w // 8 + 1].ravel(), m[:, -w // 8:].ravel()])
    return abs(float(np.median(inner)) - float(np.median(border))) / max(float(np.median(border)), 4.0) * 100


def _specks(f):
    out = []
    for i in f:
        ring = np.stack([np.roll(i, s, a) for s, a in ((3, 0), (-3, 0), (3, 1), (-3, 1))])
        out.append(((i - np.sort(ring, 0)[2]) > 40).mean() * 1e4)
    return float(np.mean(out))


def _sparks(f):
    if len(f) < 3:
        return 0.0
    now = f[1:-1]
    return float(((now - np.maximum(f[:-2], f[2:])) > 40).mean() * 1e4)


def _colour(pictures):
    c = pictures.astype(np.float32).mean(0) / 255
    chroma = np.stack([c[..., 0] - c[..., 1], c[..., 2] - c[..., 1]], -1)
    middle = cv2.medianBlur(chroma[..., 0], 5), cv2.medianBlur(chroma[..., 1], 5)
    away = np.maximum(np.abs(chroma[..., 0] - np.median(chroma[..., 0])), np.abs(chroma[..., 1] - np.median(chroma[..., 1])))
    del middle
    return float((away > 0.08).mean() * 100)


def _grain(f):
    """Unrest of a pixel against the ones round it in the smooth quarter of the part, percent of its light."""
    lap = np.stack([np.abs(cv2.Laplacian(i, cv2.CV_32F, borderType=cv2.BORDER_REPLICATE)) for i in f]) / 4
    unrest, light = _blur(lap, 8)[:, 4::8, 4::8], _blur(f, 8)[:, 4::8, 4::8]
    of = (unrest / np.maximum(light, 4.0) * 100).ravel()
    return float(np.percentile(of, 25)) if of.size else 0.0


def _edge(f):
    """The edge across the part (light above dark or the other way): how rough its line is, pixels."""
    def crossings(i):
        lo, hi = np.percentile(i, 10), np.percentile(i, 90)
        above = i > (lo + hi) / 2
        if above[:3].mean() < above[-3:].mean():
            above = ~above
        return np.array([np.nonzero(above[:, c])[0].max(initial=-1) for c in range(i.shape[1])], float)
    m = crossings(f.mean(0))
    ok = m >= 0
    if ok.sum() < 12:
        return math.nan
    x = np.arange(len(m))
    return float(np.std((m - np.polyval(np.polyfit(x[ok], m[ok], 3), x))[ok]))


METERS = {
    # name: (what it is, whether a larger one is the fault)
    "light": ("the mean light, of 255", lambda p, f: float(f.mean())),
    "dark": ("pixels under 5, percent", lambda p, f: float((f < 5).mean() * 100)),
    "white": ("pixels over 250, percent", lambda p, f: float((f > 250).mean() * 100)),
    "flicker": ("abs(a - 2b + c) of three pictures, mean", lambda p, f: float(np.abs(f[2:] - 2 * f[1:-1] + f[:-2]).mean()) if len(f) > 2 else 0.0),
    "change": ("the difference of two pictures, mean", lambda p, f: float(np.abs(np.diff(f, axis=0)).mean()) if len(f) > 1 else 0.0),
    "grain": ("fine unrest in the smooth places, percent of their light", lambda p, f: _grain(f)),
    "detail": ("sharpness: the mean of abs(Laplacian)", lambda p, f: float(np.mean([np.abs(cv2.Laplacian(i, cv2.CV_32F)).mean() for i in f]))),
    "specks": ("pixels far lighter than round them, of 10,000", lambda p, f: _specks(f)),
    "sparks": ("those there for one picture, of 10,000", lambda p, f: _sparks(f)),
    "colour": ("pixels with a colour unlike the part's, percent", lambda p, f: _colour(p)),
    "odd": ("how far the middle's light is from the border's, percent", lambda p, f: _odd(f)),
    "edge": ("how rough the one edge across the part is, pixels", lambda p, f: _edge(f)),
}


def grown(part, by):
    """A part with a border of `by` its size round it, inside the picture."""
    a, b, c, d = part
    dx, dy = (c - a) * by, (d - b) * by
    return max(0.0, a - dx), max(0.0, b - dy), min(1.0, c + dx), min(1.0, d + dy)


def at_least(part, size=0.06):
    a, b, c, d = part
    dx, dy = max(0.0, size - (c - a)) / 2, max(0.0, size - (d - b)) / 2
    return max(0.0, a - dx), max(0.0, b - dy), min(1.0, c + dx), min(1.0, d + dy)


def cut_out(pictures, part):
    h, w = pictures.shape[-3:-1]
    a, b, c, d = part
    x0, y0 = min(int(a * w), w - 2), min(int(b * h), h - 2)
    return pictures[..., y0:max(y0 + 2, math.ceil(d * h)), x0:max(x0 + 2, math.ceil(c * w)), :]


def overlap(a, b):
    w, h = min(a[2], b[2]) - max(a[0], b[0]), min(a[3], b[3]) - max(a[1], b[1])
    return max(0.0, w) * max(0.0, h)


class View:
    """The view as it is, the world held and the camera still, to tell what a switch changes in `part` of it and beside it."""

    def __init__(self, g, part=None, meter=None, pictures=4):
        load()
        self.g, self.box, self.meter = g, at_least(part) if part else (0.0, 0.0, 1.0, 1.0), meter
        self.n = max(pictures, 8 if meter in ("flicker", "sparks", "change") else 0)
        self.renew()

    def renew(self):
        p = self.g.clip(12)
        f = gray(p)
        a, b = f[::2].mean(0), f[1::2].mean(0)
        self.base, self.inside = f.mean(0), np.zeros(a.shape, bool)
        h, w = a.shape
        self.inside[int(self.box[1] * h):math.ceil(self.box[3] * h), int(self.box[0] * w):math.ceil(self.box[2] * w)] = True
        self.unrest = [max(float(np.abs(a - b)[m].mean()) if m.any() else 0.0, 0.15) for m in (self.inside, ~self.inside)]
        if self.meter:
            half = self.measured(p[:6]), self.measured(p[6:])
            self.was = self.measured(p)
            self.noise = max(0.1 * abs(self.was), 3 * abs(half[0] - half[1]), 1e-3)

    def measured(self, p):
        crop = cut_out(p, self.box)
        return METERS[self.meter][1](crop, gray(crop))

    def under(self, switch, settle=5):
        """What it is like under a switch, against the view without: a row; None: a program that draws nothing here."""
        g, only_skip = self.g, switch.startswith("skip:") and "&&" not in switch
        undo = g.switch(switch)
        try:
            if only_skip:
                g._presents(3)
                if int(g._dev(f"leave {switch[5:]}")[0]) == 0:
                    return None
            else:
                time.sleep(0.4)
            g._presents(settle)
            p = g.clip(self.n)
        finally:
            undo()
        away = np.abs(gray(p).mean(0) - self.base)
        row = {"switch": switch, "here": round(float(away[self.inside].mean()) / self.unrest[0], 1), "elsewhere": round(float(away[~self.inside].mean()) / self.unrest[1], 1) if (~self.inside).any() else 0.0}
        if self.meter:
            row |= {"meter": round(self.measured(p), 3), "was": round(self.was, 3)}
        return row | {"_picture": p[-1]}

    def back(self):
        """Waits until the view is as it was; where it does not come back (its history, the exposure), a new one to go by. False: the
        light was so far off that it took the world's own time to come back."""
        began, usual = time.perf_counter(), float(self.base.mean())
        while time.perf_counter() - began < 1.0:
            now = gray(self.g.clip(2)).mean(0)
            away = np.abs(now - self.base)
            if float(away[self.inside].mean()) < 2.5 * self.unrest[0] and float(away.mean()) < 2.5 * max(self.unrest):
                return True
        healed = abs(float(now.mean()) - usual) < 0.12 * usual + 2
        if not healed:
            self.g.go()
            last, since = float(now.mean()), time.perf_counter()
            while time.perf_counter() - began < 45 and time.perf_counter() - since < 6:
                light = float(gray(self.g.clip(1)).mean())
                if abs(light - usual) < 0.06 * usual + 2:
                    break
                if abs(light - last) > 1:
                    last, since = light, time.perf_counter()
                time.sleep(0.2)
            self.g.hold()
            time.sleep(0.4)
        self.renew()
        return healed

    def show(self, rows):
        rows = [r for r in rows if "_picture" in r]
        if rows:
            frames = [self.g._framed(r["_picture"], self.box) for r in rows]
            self.g.show(np.concatenate([self.g._framed(np.repeat(self.base[..., None], 3, -1), self.box), *frames], 0), "as it is (grey), then without: " + ", ".join(r["switch"][:80] for r in rows))


def places():
    """The named places: the benchmark's spots (name: x, y, z)."""
    text = (HERE.parent / "Addons" / "benchmark" / "src" / "spots.rs").read_text(encoding="utf-8")
    return {m[1]: tuple(float(v) for v in m.groups()[1:]) for m in re.finditer(r'spot\("([\w-]+)", "[^"]*", "[^"]*", (-?[\d.]+), (-?[\d.]+), (-?[\d.]+)', text)}


def faults():
    """The faults kept, by name (Work\\live\\faults)."""
    return {p.parent.name: json.loads(p.read_text()) for p in sorted(FAULTS.glob("*/fault.json"))}


def table(rows, head):
    rows = [[f"{v:.3g}" if isinstance(v, float) else str(v) for v in r] for r in rows]
    wide = [max(len(str(h)), *(len(r[i]) for r in rows)) if rows else len(str(h)) for i, h in enumerate(head)]
    return "\n".join("  ".join(str(v).ljust(w) for v, w in zip(r, wide)).rstrip() for r in [head, *rows])


class Tools(livefilm.Films):
    """Mixed into live.py's `Game`."""

    # ---- What there is ----

    def help(self, name=""):
        """This list; with a name, all of what is said of it."""
        import inspect
        if name:
            of = getattr(type(self), name)
            print(f"g.{name}{inspect.signature(of)}\n{inspect.getdoc(of)}")
            return
        for k, of in inspect.getmembers(type(self), callable):
            if not k.startswith("_"):
                text = " ".join((inspect.getdoc(of) or "").split())
                print(f"g.{k}: {re.split(r'(?<=[a-z)`]{2})[.;] ', text)[0].rstrip('.')[:230]}" if text else f"g.{k}{inspect.signature(of)}".replace("(self, ", "("))
        print(f"switches (g.switch, g.ab, g.sweep): {SWITCHES}\nmeters (g.meter, g.ab, g.sweep): ms fps card; in a part of the picture: "
              + "; ".join(f"{k}: {v[0]}" for k, v in METERS.items()))

    def _dev(self, request):
        try:
            return self.eyes.ask(request)
        except RuntimeError as e:
            if "Build.ps1 -Dev" in str(e) or "no request" in str(e) or "unknown" in str(e):
                raise RuntimeError(NEEDS_DEV) from None
            raise

    def is_dev(self):
        """Whether the game is a dev build."""
        try:
            self._dev("watch")
            return True
        except RuntimeError:
            return False

    # ---- The monitors ----

    def monitors(self, text=""):
        """How the monitors stand, after changes: "all off; grain on floor=3", "mask 0 0.7 0.2 1", "mask off", "forget"."""
        return self._dev(f"watch {text}")[0]

    def events(self, after=0, kinds=None):
        """What the monitors saw after event `after`: a list of Event (id kind value usual part number still making)."""
        text = self._dev(f"events {after}")[0]
        out = [Event(line) for line in text.splitlines()]
        return [e for e in out if not kinds or e.kind in kinds]

    def event(self, e, words=""):
        """Shows an event's pictures (3 before, the one, 2 after), its place framed. Only the last 48 events have theirs."""
        got = self._event_pictures(e if isinstance(e, int) else e.id)
        of, states = got
        for s in states:
            s.picture = self._framed(s.picture, of.part)
        return self.sheet(states, 3, words=words or repr(of))

    def _event_pictures(self, number):
        text, blob = self._dev(f"event {number}")
        first, _, rest = text.partition("\n")
        return Event(first), self._pictures(rest, blob)

    @staticmethod
    def _framed(picture, part, colour=(255, 0, 255)):
        load()
        image = Image.fromarray(picture.astype(np.uint8))
        w, h = image.size
        a, b, c, d = part
        ImageDraw.Draw(image).rectangle([a * w - 2, b * h - 2, c * w + 1, d * h + 1], outline=colour)
        return np.asarray(image)

    # ---- Numbers ----

    def clip(self, n=8, part=None, whole=False):
        """`n` pictures one after another as an array (n, rows, columns, RGB). `part` (left, top, right, bottom, 0 to 1): of it alone.
        `whole`: pixel for pixel instead of the feed's size; those are some presents apart."""
        load()
        if whole:
            return np.stack([self.still(*(part or (0, 0, 1, 1)), hud=False) for _ in range(n)])
        first = self.state()
        s, began = first, time.perf_counter()
        while s.number < first.number + n and time.perf_counter() - began < 20:
            s = self.picture(s.number)
        got = [s] if n == 1 else self._pictures(*self.eyes.ask(f"frames {first.at_us + 1} {s.at_us} {n + 8}"))[:n]
        out = np.stack([s.picture for s in got if s.picture.shape == got[-1].picture.shape])
        return cut_out(out, part) if part else out

    def meter(self, name, part=None, n=12, whole=False, seconds=1.5):
        """One figure now: "ms", "fps", "card" (ms a frame), or a figure of the picture in `part` over `n` pictures (`g.help()`
        names them). `whole`: from the picture's own pixels."""
        load()
        if name in ("ms", "fps"):
            last = self.state().number
            for _ in self.each(seconds):
                pass
            ms = self.log(last)["ms"]
            return float(np.mean(ms)) if name == "ms" else 1000 / float(np.mean(ms))
        if name == "card":
            return self.card(seconds, quiet=True)["queues"][0]["ms"]
        if name == "broken":
            last = self.state().number
            self.clip(n)
            return float(np.nanmean(self.log(last)["broken"]))
        if name not in METERS:
            raise RuntimeError(f"no meter {name}: ms fps card broken {' '.join(METERS)}")
        part = at_least(part) if part else None
        pictures = self.clip(n, grown(part, 0.5) if part and name == "odd" else part, whole)
        return METERS[name][1](pictures, gray(pictures))

    def unstable(self, seconds=1.5, part=None):
        """How restless the picture is while the camera or the world MOVES: each picture against the two before it, carried along
        by the motion found between them. The mean, the worst places as (figure, u, v), and a picture of it. (Flicker, crawling
        edges and pop-in while driving; `flicker` alone is for a camera that stands still.)"""
        load()
        time.sleep(seconds)
        got = [s for s in self.past(seconds, 40) if s.picture is not None]
        runs = [s for a, s in zip(got, got[1:]) if s.number - a.number == 1]
        f = [gray(cut_out(s.picture, part) if part else s.picture) for s in ([got[0]] + runs)[-24:]]
        mean = np.mean(list(unrest(f, True)) or [np.zeros_like(f[0])], 0)
        h, w = f[0].shape
        side = max(8, w // 40)
        tiles = cv2.resize(mean[:h // side * side, :w // side * side], (w // side, h // side), interpolation=cv2.INTER_AREA)
        order = np.argsort(tiles, axis=None)[::-1][:6]
        worst = [(round(float(tiles.flat[i]), 2), round((int(i) % tiles.shape[1] + 0.5) * side / w, 3), round((int(i) // tiles.shape[1] + 0.5) * side / h, 3)) for i in order]
        self.show(coloured(mean, f[-1]),
                  f"unrest beside the motion over {len(f)} pictures")
        return {"mean": round(float(mean.mean()), 3), "pictures": len(f), "worst": worst}

    # ---- Switches ----

    def switch(self, text):
        """Makes a change while the game runs, and returns what takes it back: `undo = g.switch("skip:<hash>")`, `undo()`.
        none | skip:<hash>,<hash> | put:<stage> <hash> <file> | set:<option>=<value> | cuts:+<word> -<word> | trial:<text> |
        do:<commands> undo:<commands>. Several, between "&&"."""
        undo = []
        for one in (t.strip() for t in text.split("&&")):
            what, _, rest = one.partition(":")
            rest = rest.strip()
            if one in ("", "none"):
                continue
            if what == "skip":
                self._dev(f"leave {rest}")
                undo.append(lambda: self._dev("leave "))
            elif what == "put":
                stage, program, file = rest.split(" ", 2)
                self.shader(program, file, stage)
                undo.append(lambda stage=stage, program=program: self._dev(f"put {stage} {program} off"))
            elif what == "set":
                key, _, value = rest.partition("=")
                was = self.settings().get(key.strip(), {})
                # C3HUNT: "title" says that nothing is named; the word that names nothing again is "default".
                was = "default" if was.get("value") == "title" and "title" not in was["choices"].split("|") else was.get("value")
                self.setting(key.strip(), value.strip())
                undo.append(lambda key=key.strip(), was=was: self.setting(key, was))
            elif what == "cuts":
                self.cuts(rest)
                back = " ".join({"+": "-", "-": "+"}.get(w[0], "") + w[1:] for w in rest.split())
                undo.append(lambda back=back: self.cuts(back))
            elif what == "trial":
                if not hasattr(self, "trial"):
                    raise RuntimeError("no trials in this live.py: they are C3LIGHT's")
                self.trial(rest)
                undo.append(lambda: self.trial("none"))
            elif what == "do":
                there, _, back = rest.partition("undo:")
                self.do(there.strip())
                undo.append(lambda back=back.strip(): back and self.do(back))
            else:
                raise RuntimeError(f"no switch {one!r}: {SWITCHES}")
        return lambda: [u() for u in reversed(undo)]

    def settings(self, like=""):
        """larp's options now: {key: {value, choices, when}}; `when` "start": it needs LARP_SET=key=value at a start."""
        out = {}
        for line in self._dev("setting")[0].splitlines():
            # C3EHOOK: a value may have a space ("dlss rr"); what it stands for comes behind it in brackets ("title (3440x1440)").
            m = re.match(r"([^=]+)=(.*?)(?: \([^|]*\))? (now|start)(?: (.*))?$", line)
            if m and like in m[1]:
                out[m[1]] = {"value": m[2], "when": m[3], "choices": m[4] or ""}
        return out

    def setting(self, key, value):
        """Sets an option for this run alone, while it runs. (Some take a second: the title makes its targets again.)"""
        return self._dev(f"setting {key} {value}")[0]

    def programs(self, stage=None):
        """Each program met in this run: {hash: {stage, replaced, stores (buffers), images, threads}}."""
        out = {}
        for line in self._dev("programs")[0].splitlines():
            of, h, replaced, stores, address, images, threads = line.split(" ")
            if not stage or of == stage:
                out[h] = {"stage": of, "replaced": replaced == "1", "stores": stores == "1" or address == "1", "images": images == "1", "threads": threads}
        return out

    def source(self, program, again=False):
        """A program's code as HLSL to read and change: ours where the build has a replacement (shaders\\replace...), else made from
        what the card runs, into Work\\live\\programs\\<hash>.<stage>.hlsl (names are numbers, bindings and behaviour the program's own;
        kept if it is there already, `again=True` makes it anew). Change it, then `g.shader(hash, file)`. The path."""
        folder = liveshader.PROGRAMS
        folder.mkdir(parents=True, exist_ok=True)
        stage = self._dev(f"code {program} {folder}")[0]
        mine, made = liveshader.ours(stage, program), folder / f"{program}.{stage}.hlsl"
        if mine and not again:
            print(f"our replacement, {stage}: {mine}")
            return mine
        if again or not made.exists():
            made, why = liveshader.readable(folder / f"{program}.{stage}.dxil", made)
            print(f"{stage}, {len(made.read_text().splitlines())} lines" + (f"; to be read only, it does not compile again: {why}" if why else ", compiles again"))
        print(f"{made}\nthe title's own (mcp__gdk__run_tool dxc_xs -dumpbin): {folder / f'{program}.{stage}.cdxil'}")
        return made

    def shader(self, program, file=None, stage=None):
        """Compiles an HLSL file (default: shaders\\replace\\<hash>.<stage>.hlsl beside this script) and puts it in the program's
        place at once: seconds from an edit to the picture. `file="off"`: the build's own again. The bindings have to stay the
        ones of the program the build has (a changed .views or .interface file needs a build). Comes back once it is made and drawn: the
        driver takes up to some seconds for it, in which the frame goes on with the program's own."""
        stage = stage or self.programs().get(program, {}).get("stage")
        if not stage:
            raise RuntimeError(f"no program {program} has been met in this run")
        if file == "off":
            self._dev(f"put {stage} {program} off")
            return "its own again"
        file = Path(file) if file else HERE.parent / "shaders" / "replace" / f"{program}.{stage}.hlsl"
        out = ROOT / "Work" / "live" / f"{program}.{stage}.dxil"
        if file.suffix != ".dxil":
            # As a dev build compiles it: a line `dev counts ...` counts too, there alone (apps/larp/build.rs).
            given = file.with_suffix(".inputs")
            words = [line.split("#")[0].split() for line in given.read_text().splitlines()] if given.exists() else []
            dev = any(w[:1] == ["dev"] for w in words)
            counts = any(w[w[:1] == ["dev"]:][:1] == ["counts"] for w in words)
            defines = ["LARP_COUNTS"] * counts + ["LARP_DEV_COUNTS"] * dev
            file = liveshader.build(file, stage, out, [flag for name in defines for flag in ("-D", name)])
        self._dev(f"put {stage} {program} {file}")
        return self._in_place(program)

    def _in_place(self, program, longest=60.0):
        """C3HUNT: waits until other code is made and drawn, and says how often it is set then, or why it is not. (Half a second after `put`
        said nothing: the frame stood until the driver had made it, 2.8 s for one, and nothing was drawn at all: c3hunt30.)"""
        def counts():
            first, *each = self._dev("put counts")[0].splitlines()
            line = next((line for line in each if line.startswith(program + " ")), first)
            at = {k: int(v) for k, v in re.findall(r"([a-z]+) (\d+)", line)}
            if at["refused"]:
                raise RuntimeError(f"{at['refused']} pipelines with it could not be made: the run's log says why (g.errors())")
            return at

        def presents():
            s = self.state()
            return s.number if s else 0

        began = since = time.perf_counter()
        first = presents()
        while not (at := counts())["set"]:
            now = time.perf_counter()
            if at.get("making"):
                since, first = now, presents()
            elif now - since > 0.5 and presents() - first >= 12:
                why = (f"it was bound {at['variant']} times in a variant of its pipeline, for a quad's sample mask or in a second form, which keeps its own code"
                       if at.get("variant") else "no draw or dispatch of it in this view")
                return f"in its place: set 0 times in half a second ({why})"
            if now - began > longest:
                raise RuntimeError(f"{program}: its pipeline is " + (f"still being made after {longest:.0f} s" if at.get("making") else f"not drawn yet: {presents() - first} presents in {longest:.0f} s"))
            time.sleep(0.05)
        took = time.perf_counter() - began
        time.sleep(0.5)
        return f"in its place: set {counts()['set'] - at['set']} times in half a second" + (f" (after {took:.1f} s)" if took > 1 else "")

    # ---- Comparing ----

    def ab(self, a, b, meter="ms", part=None, rounds=5, settle=0.6, n=12, seconds=1.5, show=True):
        """Two switches by turns (a b b a ...), the same figure measured in each: {a, b, differ, noise, sure}. `differ`: b - a, the
        middle of the pairs. `noise`: how far two measurements of the same one are apart. `sure`: the pairs all go one way and the
        difference is over the noise. In a held world for the picture; on the run for frame times."""
        load()
        got, shown = {0: [], 1: []}, {}
        for i in range(rounds):
            for k in ((0, 1) if i % 2 == 0 else (1, 0)):
                undo = self.switch((a, b)[k])
                time.sleep(settle)
                got[k].append(self.meter(meter, part, n=n, seconds=seconds))
                if show and k not in shown:
                    shown[k] = self.still(*(grown(at_least(part), 0.4) if part else (0, 0, 1, 1)), width=0 if part else 1280, hud=False)
                undo()
        A, B = np.array(got[0]), np.array(got[1])
        pairs = B - A
        noise = float(max(np.median(np.abs(np.diff(A))), np.median(np.abs(np.diff(B)))) if rounds > 1 else math.nan)
        differ = float(np.median(pairs))
        out = {"meter": meter, "a": round(float(np.median(A)), 4), "b": round(float(np.median(B)), 4), "differ": round(differ, 4), "noise": round(noise, 4),
               "sure": bool(rounds > 2 and (np.all(pairs > 0) or np.all(pairs < 0)) and abs(differ) > noise), "pairs": [round(float(v), 4) for v in pairs]}
        if len(shown) == 2 and shown[0].shape == shown[1].shape:
            gap = np.clip(np.abs(shown[0].astype(int) - shown[1]) * 6, 0, 255).astype(np.uint8)
            self.show(np.concatenate([shown[0], shown[1], gap], 0 if shown[0].shape[1] > 700 else 1), f"{a} | {b} | the difference x6")
        return out

    def sweep(self, switches, part=None, meter=None, seconds=80, pictures=4, show=3):
        """Each switch on and off once in a held world with the camera still: which of them change `part` of the picture, and what
        `meter` says there. Rows of {switch, here, elsewhere, meter, was}, the largest change in `part` first: `here` is how many
        times the part's own unrest it changed. Goes on where it stopped when called again with the same switches."""
        key = repr((switches if len(switches) < 40 else (len(switches), switches[0], switches[-1]), part, meter))
        if getattr(Tools, "_swept", (None,))[0] != key:
            Tools._swept = (key, [], list(switches), 0)
        _, rows, left, never = Tools._swept
        view = View(self, part, meter, pictures)
        began = time.perf_counter()
        while left and time.perf_counter() - began < seconds:
            one = left[0]
            row = view.under(one)
            left.pop(0)
            if row is None:
                never += 1
            else:
                rows.append(row)
                rows.sort(key=lambda r: -r["here"])
                for r in rows[12:]:
                    r.pop("_picture", None)
                view.back()
            Tools._swept = (key, rows, left, never)
        print(f"{len(rows)} tried, {never} not used in this view, {len(left)} left" + (": call it again to go on" if left else ""))
        if not left:
            view.show(rows[:show])
        return [{k: v for k, v in r.items() if k != "_picture"} for r in rows]

    def run_here(self, seconds=1.0):
        """The programs that do work in this view, with their card time: {hash: ms a frame}, the dearest first."""
        out = collections.Counter()
        for w in self.card(seconds, quiet=True)["work"]:
            for h in re.findall(r"\b[0-9a-f]{16}\b", w["name"]):
                out[h] += w["ms"]
        return dict(out.most_common())

    def pin(self, part=None, meter=None, seconds=80, everything=False, top=15):
        """Which programs make what is seen in `part`: the programs of this view are left out by groups, and a group that changes
        `part` by halves, down to the single one, in a held world with the camera still (a fault or an event may be given in place
        of the part). The ones that change `part` most, against the rest of the picture; with `meter`, those without which the
        fault's number falls. Programs that write buffers are left out of it (what reads them could hang the card) unless
        `everything`. Goes on when called again."""
        if isinstance(part, dict):
            part, meter = part["part"], meter or METER.get(part["kind"])
        elif isinstance(part, Event):
            part, meter = part.part, meter or METER.get(part.kind)
        meter = meter if meter in METERS else None
        part = tuple(part) if part else None
        self.hold()
        self.feed(640, 1, hud=False)
        job = getattr(Tools, "_pinned", None)
        if not job or job["view"] != (part, meter, everything):
            known, here = self.programs(), self.run_here()
            names = [h for h in here if h in known and (everything or not known[h]["stores"])]
            left_out = [h for h in here if h in known and known[h]["stores"]]
            # The dearest by few, the others by many. (Of a draw's programs one each: its pixel and its mesh program change the same.)
            slow = SLOW_TO_HEAL | set(json.loads(SLOW_FILE.read_text()) if SLOW_FILE.exists() else [])
            last, names = [h for h in names if h in slow], [h for h in names if h not in slow]
            groups = [names[i:i + 8] for i in range(0, min(len(names), 48), 8)] + [names[i:i + 48] for i in range(48, len(names), 48)]
            job = Tools._pinned = {"view": (part, meter, everything), "known": known, "here": here, "rows": [], "tries": 0,
                                   "open": [(math.inf, g) for g in groups] + [(-1.0, [h]) for h in last],
                                   "all": len(names) + len(last), "done": 0}
            print(f"{job['all']} programs work in this view" + ("" if everything else f"; {len(left_out)} that write buffers are not tried: {' '.join(left_out[:12])}"))
        known, here, rows = job["known"], job["here"], job["rows"]
        view = View(self, part, meter)
        began = time.perf_counter()
        def weight(row):
            """How far a row goes towards an answer: the number's fall, or the change here."""
            return (view.was - row["meter"]) / max(abs(view.was), 1e-6) if meter else row["here"]
        while job["open"] and time.perf_counter() - began < seconds:
            job["open"].sort(key=lambda o: -o[0])
            _, group = job["open"][0]
            row = view.under("skip:" + ",".join(group))
            job["open"].pop(0)
            job["tries"] += 1
            best = max((r["_weight"] for r in rows), default=0.0)
            told = row and (weight(row), view.was - row["meter"] if meter else 0.0, view.noise if meter else 0.0)
            # (A change of a fiftieth of the strongest one's is not gone after.)
            healed = row is None or row["elsewhere"] <= 2.0 and row["here"] <= 2.0 or view.back()
            counts = row is not None and (abs(told[1]) > told[2] if meter else row["here"] > max(2.0, best / 50))
            if not counts:
                job["done"] += len(group)
                continue
            if len(group) == 1:
                if not healed and group[0] not in SLOW_TO_HEAL:
                    slow = set(json.loads(SLOW_FILE.read_text()) if SLOW_FILE.exists() else [])
                    SLOW_FILE.write_text(json.dumps(sorted(slow | {group[0]})))
                job["done"] += 1
                rows.append(row | {"_weight": told[0]})
                rows.sort(key=lambda r: -r["_weight"])
                for r in rows[6:]:
                    r.pop("_picture", None)
            else:
                # (What changes this part more than the rest first; what the picture was slow to get over last.)
                first = abs(told[0]) * (row["here"] + 1) / (row["here"] + row["elsewhere"] + 1) if healed else 0.0
                half = len(group) // 2
                job["open"] += [(first, group[:half]), (first, group[half:])]
        found = [r for r in rows if not meter or r["_weight"] > 0.1]
        for r in found:
            h = r["switch"][5:]
            r |= {"stage": known[h]["stage"], "ours": known[h]["replaced"], "ms": round(here.get(h, 0.0), 3)}
        left = sum(len(g) for _, g in job["open"])
        print(f"{job['tries']} tries, {job['done']} of {job['all']} programs told" + (f", {left} left: call it again to go on" if left else ""))
        print(table([[r["switch"][5:], r["stage"], "ours" if r["ours"] else "", r["ms"], r["here"], r["elsewhere"], *([r["was"], r["meter"]] if meter else [])] for r in found[:top]],
                    ["program", "stage", "", "ms", "here", "elsewhere", *([f"{meter} now", "without"] if meter else [])]) if found else "none singled out yet" if left else "none")
        for p, group in sorted(job["open"], key=lambda o: -o[0])[:3]:
            if 0 < p < math.inf:
                print(f"it lies among {len(group)}: {' '.join(group[:8])}{' ...' if len(group) > 8 else ''}")
        if not left:
            view.show(found[:3])
        return [{k: v for k, v in r.items() if k[0] != "_"} for r in found]

    # ---- Faults ----

    def fault(self, event, name="", hour=None, words="", film=True, glide=None):
        """Keeps what an event saw as a fault that can be gone back to: its place, view, hour, weather, number and pictures, in
        Work\\live\\faults\\<name>, with a film of the second round it (`live.Film(name)`). `glide`: the camera's way it is seen on
        ({"from", "to": x y z yaw pitch fov, "ms"}), which `check` goes again. Its card."""
        load()
        of, states = self._event_pictures(event.id if isinstance(event, Event) else event)
        s = next((s for s in states if s.number == of.number), None) or (states[of.at] if len(states) > of.at else None)
        if s is None or s.cells.get("x") is None:
            log = self.log(of.number - 1)
            if not len(log.get("x", [])):
                raise RuntimeError("the present it was seen in is not kept any more")
            where = {k: float(v[0]) for k, v in log.items() if len(v)}
        else:
            where = {k: v for k, v in s.cells.items() if v is not None}
        n = 1 + max((int(p.name.rsplit("-", 1)[1]) for p in FAULTS.glob(f"{of.kind}-*") if p.name.rsplit("-", 1)[1].isdigit()), default=0)
        name = name or f"{of.kind}-{n:03}"
        folder = FAULTS / name
        folder.mkdir(parents=True, exist_ok=True)
        clock = int(where.get("clock", 43200))
        card = {"name": name, "kind": of.kind, "value": of.value, "usual": of.usual, "part": list(of.part), "still": of.still, "making": of.making, "count": of.count,
                "at": [where[k] for k in ("x", "y", "z", "heading")], "cam": [where[k] for k in ("cam_x", "cam_y", "cam_z", "cam_yaw", "cam_pitch", "cam_fov")],
                "hour": hour or f"{clock // 3600 % 24:02}:{clock // 60 % 60:02}", "weather": f"{int(where.get('weather_to') or 0):#x}", "in_car": bool(where.get("in_car")),
                "speed": round(float(where.get("speed", 0)), 1), "run": self.tag, "present": of.number, "words": words, "when": time.strftime("%Y-%m-%d %H:%M"),
                "exe": self._exe(), "meter": METER.get(of.kind), **({"glide": glide} if glide else {})}
        for i, one in enumerate(states):
            Image.fromarray(one.picture).save(folder / f"{i - of.at:+d}.png")
        if states and card["meter"] in METERS:
            crop = cut_out(np.stack([one.picture for one in states]), grown(at_least(of.part), 0.5 if card["meter"] == "odd" else 0.0))
            single = crop[of.at:of.at + 1] if of.kind in STEADY and len(crop) > of.at else crop
            card["measured"] = round(METERS[card["meter"]][1](single, gray(single)), 3)
        (folder / "fault.json").write_text(json.dumps(card, indent=1))
        if film:
            try:
                self.film_past(1.2 + min(2.0, (of.until_us - of.at_us) / 1e6), words=f"{name}: {words}", tell=False, folder=folder, until_us=min(int(self._now()), of.until_us + 400_000))
            except RuntimeError as e:
                print(f"{name}: no film ({e})")
        return card

    def faults(self, kind=""):
        """The faults kept, a line each (Work\\live\\faults); `live.faults()` in a piece of code gives the cards."""
        rows = [[k, c["value"], c["usual"], c["hour"], c["weather"], " ".join(f"{v:.0f}" for v in c["at"][:3]), " ".join(f"{v:.2f}" for v in c["part"]),
                 (c.get("checks") or [{}])[-1].get("verdict", ""), c.get("words", "")] for k, c in faults().items() if kind in k]
        return table(rows, ["fault", "value", "usual", "hour", "weather", "place", "part", "last check", ""])

    def _card(self, fault):
        return fault if isinstance(fault, dict) else json.loads((FAULTS / fault / "fault.json").read_text())

    def goto(self, fault, hold=True):
        """Goes to a fault: its hour, weather, place and view, loaded; in the world held still. Its card."""
        c = self._card(fault)
        self.go()
        self.do("cam off")  # (A camera left far away keeps the world loaded round itself.)
        x, y, z, heading = c["at"]
        self.do(f"god on; never on; time {c['hour']}; freeze on" + ("" if c["weather"] in ("0x0", "0x00000000") else f"; weather {c['weather']}"))
        self.do(f"tp {x:.3f} {y:.3f} {z:.3f} {heading:.1f}")
        self.cam(*c["cam"][:5], fov=round(c["cam"][5], 1))
        self.feed(640, 1, hud=False)
        took = self.settle(25)
        time.sleep(1.0)
        if hold:
            self.hold()
            time.sleep(0.3)
        print(f"at {c['name']}: {'settled after %.1f s' % took if took else 'not settled in 25 s'}")
        return c

    def check(self, fault, seconds=5.0, go=True, film=False):
        """Whether a fault is (still) there: goes to it, lets the monitors look, and measures its number again. "there", "gone" or
        "unclear" with both numbers; kept on its card with the build's name. One that needs motion is looked for with the world going,
        on the camera's way it was seen on, gone twice.
        `film`: two seconds of it are filmed too (`<fault>-<verdict>-<run>`): before and after a fix, for `film.beside(...)`."""
        c = self.goto(fault, hold=False) if go else self._card(fault)
        name, rules = c["name"], self._rules()
        if go and c["kind"] in STEADY | {"flicker"}:
            self.hold()
        self.monitors(f"all on; forget; {c['kind']} floor={max(c['value'] * 0.4, 0.01):.3f} plus=0 times=0 run=1")
        if c.get("glide"):
            got = self._glide(c["glide"]) + self._glide(c["glide"])
        else:
            time.sleep(seconds)
            got = self.events()
        seen = [e for e in got if e.kind == c["kind"] and ( overlap(grown(e.part, 0.2), grown(at_least(c["part"]), 0.2)) > 0 or c["part"] == [0, 0, 1, 1])]
        self.monitors(f"{c['kind']} {rules[c['kind']]}")
        out = {"seen": sum(e.count for e in seen), "most": round(max((e.value for e in seen), default=0.0), 3), "was": round(c["value"], 3)}
        if c.get("measured") is not None and not c.get("glide"):
            out |= {"now": round(self.meter(c["meter"], c["part"], n=8), 3), "measured": c["measured"]}
        out["verdict"] = "there" if out["most"] >= 0.6 * c["value"] else "gone" if out["most"] < 0.4 * c["value"] and not seen else "unclear"
        self.show(self._framed(self.clip(1)[0], c["part"]), f"{name}: {out['verdict']}")
        if film:
            print(self.film(2.0, f"{name}-{out['verdict']}-{self.tag}", words=f"{name}: {out}", tell=False))
        kept = FAULTS / name / "fault.json"
        if kept.exists():
            card = json.loads(kept.read_text())
            card.setdefault("checks", []).append(out | {"exe": self._exe(), "run": self.tag, "when": time.strftime("%Y-%m-%d %H:%M")})
            kept.write_text(json.dumps(card, indent=1))
        return out

    def _rules(self):
        """Each kind's numbers as they stand, to be put back after `check` lowered them."""
        return {m[1]: m[2] for m in re.finditer(r"^(\w+) ((?:on|off) floor=\S+ times=\S+ plus=\S+ run=\d+)", self.monitors(), re.M)}

    def _presents(self, n):
        """Waits for `n` presents more."""
        last = self.state().number
        while self.state().number < last + n:
            self.fresh()

    def recheck(self, names=None, seconds=80):
        """Every fault kept (or those named), gone to and measured again, for a new build: a line each. Goes on when called again."""
        want = list(names or faults())
        exe = self._exe()
        began, rows = time.perf_counter(), []
        for name in want:
            checks = self._card(name).get("checks") or []
            done = checks and checks[-1]["exe"] == exe and checks[-1]["run"] == self.tag
            if not done:
                if time.perf_counter() - began > seconds:
                    print(f"{len(want) - len(rows)} left: call it again to go on")
                    break
                checks = [self.check(name)]
            rows.append([name, checks[-1]["verdict"], checks[-1]["was"], checks[-1]["most"]])
        print(table(rows, ["fault", "", "was", "now"]))

    def patrol(self, where=None, hours=("12:00", "21:00"), weathers=("",), views=4, still=2.0, moving=3.0, kinds=None, seconds=85, most=60, new=False, sure=True):
        """Hunts by itself: goes to each place at each hour and weather, looks round in `views` directions with the world held and
        then with the camera gliding, and keeps what the monitors see as faults with their pictures. A view in which they see something is
        looked at again the same way, and only what is seen both times is kept (`sure=False`: all of it). `where`: names of
        `live.places()` or (x, y[, z]); all the named places without. Works `seconds` at a time: call `g.patrol()` again to go on
        until it says it is over; `new=True` begins another. `kinds`: only these."""
        load()
        job = getattr(Tools, "_patrol", None)
        if new or where or not job:
            named = places()
            stops = [(w, named[w]) if isinstance(w, str) else (" ".join(f"{v:.0f}" for v in w), tuple(w)) for w in (where or named)]
            left = [(hour, weather, name, at, i) for weather in weathers for hour in hours for name, at in stops for i in range(views)]
            job = Tools._patrol = {"left": left, "all": len(left), "found": [], "at": None, "views": views, "still": still, "moving": moving, "kinds": kinds, "rejected": collections.Counter()}
        self.feed(640, 1, hud=False)
        self.do("god on; never on; wanted 0")
        began = time.perf_counter()
        while job["left"] and time.perf_counter() - began < seconds and len(job["found"]) < most:
            hour, weather, name, at, i = job["left"][0]
            if job["at"] != (hour, weather, name) or job.get("tag") != self.tag:
                self.go()
                self.do(f"cam off; time {hour}; freeze on" + (f"; weather {weather}" if weather else ""))
                try:
                    self.do("tp " + " ".join(f"{v:.2f}" for v in at))
                except RuntimeError as e:
                    print(f"{name}: {e}")
                    job["left"] = [l for l in job["left"] if l[2] != name]
                    continue
                self.settle(15)
                s = self.state()
                job["at"], job["tag"], job["eye"] = (hour, weather, name), self.tag, (s.x, s.y, s.z + 1.0)
            x, y, z = job["eye"]
            yaw = 360.0 * i / job["views"]
            fx, fy = -math.sin(math.radians(yaw)), math.cos(math.radians(yaw))
            glide = {"from": [x, y, z, yaw, -4, 60], "to": [round(v, 3) for v in (x + fx * 5, y + fy * 5, z + 0.5, yaw + 20, -4, 60)], "ms": int(job["moving"] * 1000)}
            def wanted(e):
                why = e.kind if (e.kind not in job["kinds"] if job["kinds"] else e.kind in ("hitch", "draws")) else "pipelines being made" if e.making else ""
                job["rejected"].update([why] if why else [])
                return not why
            self.go()
            self.cam(*glide["from"][:5], fov=60)
            self.settle(6)
            time.sleep(0.6)
            for how in (False, True) if job["moving"] else (False,):  # (Held still, then gliding.)
                def look():
                    if how:
                        self.go()
                        return self._glide(glide)
                    self.hold()
                    time.sleep(0.4)
                    return self._watched(job["still"])
                got = [e for e in look() if wanted(e)]
                if got and sure:
                    first, got = got, look()
                    got = [e for e in got if any(e.kind == o.kind and overlap(grown(at_least(e.part), 0.3), grown(at_least(o.part), 0.3)) > 0 for o in first)]
                    job["rejected"].update({"seen once": max(0, len(first) - len(got))})
                for kind in dict.fromkeys(e.kind for e in got):
                    alike = [e for e in got if e.kind == kind]
                    job["rejected"].update({"more of a kind in one view": len(alike) - 1})
                    try:
                        job["found"].append(self.fault(max(alike, key=lambda e: e.value), hour=hour, words=f"{name}, view {i}{', gliding' if how else ''}", glide=glide if how else None))
                    except RuntimeError as e:
                        print(f"{name}, view {i}: {kind} not kept: {e}")
            job["left"].pop(0)
        self.release()
        rows = [[f["name"], f["value"], f["usual"], f["words"], f["hour"], "still" if f["still"] else "moving", " ".join(f"{v:.2f}" for v in f["part"])] for f in job["found"]]
        print(table(rows, ["fault", "value", "usual", "where", "hour", "camera", "part"]))
        print(f"{job['all'] - len(job['left'])} of {job['all']} views seen; {len(job['found'])} faults kept; not kept: {dict(+job['rejected'])}. "
              + (f"{len(job['left'])} left: g.patrol() goes on" if job["left"] else "over"))
        self.board([f["name"] for f in job["found"]][-24:])
        return [f["name"] for f in job["found"]]

    def _glide(self, glide):
        """Goes a camera's way at the world's own speed; what the monitors saw on it."""
        self.cam(*glide["from"][:5], fov=glide["from"][5])
        self._presents(12)
        self.eyes.ask("watch forget")
        last = max((e.id for e in self.events()), default=0)
        self.hands.ask("do 20000 cam " + " ".join(f"{v:.3f}" for v in glide["to"]) + f" {glide['ms']}")
        return [e for e in self._watched(glide["ms"] / 1000 + 0.1, forget=False) if e.id > last]

    def _watched(self, seconds, forget=True):
        if forget:
            self.eyes.ask("watch forget")
        time.sleep(seconds)
        return self.events()

    def board(self, names=None, across=4):
        """The faults' pictures beside each other, their places framed."""
        load()
        cells = []
        for name in names if names is not None else faults():
            c, file = self._card(name), FAULTS / name / "+0.png"
            if not file.exists():
                continue
            image = Image.fromarray(self._framed(np.asarray(Image.open(file).convert("RGB")), c["part"]))
            image = image.resize((1560 // across, round(image.height * 1560 / across / image.width)), Image.LANCZOS)
            draw = ImageDraw.Draw(image)
            draw.rectangle([0, 0, 6 * len(name) + 70, 13], fill=(0, 0, 0))
            draw.text((3, 1), f"{name}  {c['value']:.1f}", fill=(255, 255, 0))
            cells.append(image)
        if not cells:
            return None
        w, h = cells[0].size
        whole = Image.new("RGB", (w * min(across, len(cells)), h * -(-len(cells) // across)))
        for i, cell in enumerate(cells):
            whole.paste(cell, (i % across * w, i // across * h))
        return self.show(whole, f"{len(cells)} faults")

    # ---- Where the time goes ----

    def _info(self):
        return json.loads(self.info.read_text())

    def _exe(self):
        """The running exe's path from the main checkout."""
        try:
            kernel = ctypes.WinDLL("kernel32")
            kernel.OpenProcess.restype = ctypes.c_void_p
            handle = ctypes.c_void_p(kernel.OpenProcess(0x1000, False, int(self._info()["pid"])))
            path, size = ctypes.create_unicode_buffer(1024), ctypes.c_ulong(1024)
            kernel.QueryFullProcessImageNameW(handle, 0, path, ctypes.byref(size))
            kernel.CloseHandle(handle)
            made = time.strftime("%m-%d %H:%M", time.localtime(os.path.getmtime(path.value)))
            return f"{os.path.relpath(path.value, ROOT)} of {made}"
        except (OSError, ValueError, KeyError):
            return "?"

    def card(self, seconds=2.0, top=20, quiet=False):
        """The card's time by program over the next seconds: ms a frame of each queue, what it stood without work, and the dearest
        work. (The marks cost some themselves: compare shares, take frame times without.)"""
        self._dev("card on")
        time.sleep(0.4)
        self._dev("card read")
        time.sleep(seconds)
        text = self._dev("card read")[0]
        self._dev("card off")
        out = {"frames": 0, "queues": {}, "work": []}
        for line in text.splitlines():
            w = line.split(" ")
            if w[0] == "frames":
                out["frames"] = int(w[1])
            elif w[0] == "queue":
                out["queues"][int(w[1])] = {"ms": float(w[2]), "empty": float(w[3])}
            else:
                out["work"].append({"queue": int(w[0]), "ms": float(w[1]), "stretches": float(w[2]), "longest": float(w[3]), "name": " ".join(w[4:])})
        out["queues"].setdefault(0, {"ms": math.nan, "empty": math.nan})
        out["work"].sort(key=lambda r: -r["ms"])
        if not quiet:
            print(f"{out['frames']} frames; " + "; ".join(f"queue {k}: {v['ms']:.2f} ms a frame, {v['empty']:.2f} without work" for k, v in out["queues"].items()))
            print(table([[w["queue"], w["ms"], w["stretches"], w["longest"], w["name"]] for w in out["work"][:top]], ["queue", "ms", "times", "longest", "work"]))
            return None
        return out

    def cpu(self, seconds=3.0, every_us=1000, kinds=None, top=12, waits=()):
        """Where the processor's time goes over the next seconds: each kind of thread in ms a frame, and the functions of the
        busiest (or of `kinds`), larp's by name, the title's as title@<address> (Ghidra knows them). `waits`: kinds whose
        waiting is told as well ("wait:<kind>"): who waits for what."""
        import pcs
        text = self._dev(f"sample {int(seconds * 1000)} {every_us} {' '.join(waits)}")[0]
        head, *lines = text.splitlines()
        h = head.split(" ")
        frames, hz = max(int(h[1]), 1), float(h[3])
        ms = lambda c: c * 1e3 / hz / frames
        took = {k: int(c) for k, c in (line[2:].rsplit(" ", 1) for line in lines if line.startswith("= "))}
        rows = [line.rsplit(" ", 5) for line in lines if not line.startswith("= ")]
        weight = collections.Counter()
        for r in rows:
            weight[r[0]] += int(r[5])
        exe = str(ROOT / self._exe().rsplit(" of ", 1)[0])
        if getattr(Tools, "_names", (None,))[0] != exe:
            Tools._names = (exe, pcs.Names(exe), pcs.Functions(pcs.TITLE))
        _, names, title = Tools._names

        def said(module, rva):
            if module == "title":
                return f"title@{0x1_4000_0000 + title.of(rva):x}"
            if module == "larp":
                fs = names.at(rva)
                return next((x[0] for x in fs if "larp" in x[0]), fs[-1][0] if fs else "?")[:100]
            return f"[{module}]"

        def place(text):
            module, _, rva = text.partition("+")
            return said(module, int(rva, 16)) if rva else ""

        print(f"{frames} frames, {h[5]} looks, {h[7]} threads at work at once; the frame {seconds * 1000 / frames:.1f} ms")
        order = sorted(took, key=lambda k: -took[k])
        print("  ".join(f"{k} {ms(took[k]):.1f}" for k in order[:16] if ms(took[k]) > 0.05) + "   (ms of processor a frame, by kind of thread)")
        want = kinds or order[:4]
        for kind in [*([kinds] if isinstance(kinds, str) else want), *(f"wait:{w}" for w in waits)]:
            got = collections.Counter()
            for k, module, rva, one, two, c in rows:
                if k == kind:
                    what = said(module, int(rva, 16))
                    got[what if module in ("title", "larp") else f"{what} <- {place(one)}"] += int(c)
            whole = ms(took.get(kind, weight[kind])) if not kind.startswith("wait:") else ms(weight[kind])
            print(f"== {kind}: {whole:.2f} ms a frame")
            for what, c in got.most_common(top):
                print(f"  {whole * c / max(weight[kind], 1):6.2f}  {what}")

    def perf(self, seconds=3.0):
        """What the frame waits for: frame times, the card's and the processor's part, and which of them holds it up."""
        load()
        last = self.state().number
        for _ in self.each(seconds):
            pass
        ms = self.log(last)["ms"]
        card = self.card(min(seconds, 2.0), quiet=True)
        q = card["queues"][0]
        text = self._dev("sample 1500 1000")[0]
        head, *lines = text.splitlines()
        frames, hz = max(int(head.split(" ")[1]), 1), float(head.split(" ")[3])
        took = sorted(((int(c) * 1e3 / hz / frames, k) for k, c in (line[2:].rsplit(" ", 1) for line in lines if line.startswith("= "))), reverse=True)
        frame = float(np.mean(ms))
        bound = "the card" if q["ms"] > 0.92 * frame else "the processor" if q["ms"] < 0.8 * frame else "both, nearly"
        return {"frame_ms": round(frame, 2), "p95": round(float(np.percentile(ms, 95)), 2), "worst": round(float(ms.max()), 1), "card_ms": round(q["ms"], 2), "card_empty_ms": round(q["empty"], 2),
                "held_up_by": bound, "cpu_ms_by_thread": {k: round(v, 1) for v, k in took[:8]}, "dearest_on_card": [(round(w["ms"], 2), w["name"]) for w in card["work"][:5]]}

    def heap(self):
        """C3HUNT: the title's write-combined heap, in bytes. Returns a dict. Check valid before using it.
        used, capacity, title_free and largest (ever) are the title's. allocated and count are live requests,
        delta the extra bytes charged. free and gap count raw holes, gap256 the largest after 256-byte alignment.
        large maps each exact live size of at least 250 MiB to its count. A change during the read invalidates it."""
        header, *groups = self._dev("heap")[0].splitlines()
        names = "present count allocated free gap gap256 small_count small_bytes used capacity largest reserved stable".split()
        h = dict(zip(names, map(int, header.split()), strict=True))
        large = dict(tuple(map(int, row.split())) for row in groups)
        n, total = sum(large.values()), sum(size * count for size, count in large.items())
        h.update(large=large, large_count=n, large_bytes=total, title_free=h["capacity"] - h["used"],
                 delta=h["used"] - h["allocated"])
        h["valid"] = (h["stable"] == 1 and h["reserved"] == h["capacity"] > 0
                      and h["allocated"] + h["free"] == h["capacity"] and 0 <= h["allocated"] <= h["used"] <= h["capacity"]
                      and 0 <= h["gap256"] <= h["gap"] <= h["free"] and 0 <= h["largest"] <= h["capacity"]
                      and n + h["small_count"] == h["count"] and total + h["small_bytes"] == h["allocated"]
                      and len(large) == len(groups) and all(size >= 250 << 20 and count > 0 for size, count in large.items()))
        return h

    def texture_holds(self):
        """C3HUNT: live texture charges by creation id. Needs LARP_TEXTURE_HOLDS=1.
        Compare objects across samples from the same run only. A busy read may have incomplete owner information."""
        header, *rows = self._dev("textures")[0].splitlines()
        info = {k: int(v) for k, v in (word.split("=", 1) for word in header.split())}
        objects = {}
        for row in rows:
            key, frame, size, shape, holders, name, notes = row.split("\t", 6)
            key = int(key)
            if key in objects:
                raise ValueError(f"duplicate live texture id {key}")
            objects[key] = dict(frame=int(frame), bytes=int(size), shape=shape, holders=holders, name=name, notes=notes)
        info["valid"] = (info["valid"] == 1 and len(rows) == info["count"]
                         and sum(o["bytes"] for o in objects.values()) == info["bytes"] == info["account"])
        info["objects"] = objects
        return info

    def memory_bytes(self):
        """C3HUNT: the counters behind memory(), as exact bytes. Leaves its previous sample alone.
        layer.card and layer.pc include free space. Reject duplicate counters and impossible totals."""
        now = {}
        for line in self._dev("memory")[0].splitlines():
            key, raw = line.split()
            if key in now or not raw.isdecimal():
                raise ValueError(f"invalid memory counter: {line}")
            now[key] = int(raw)
        for total in ("layer.card", "layer.pc"):
            pools = sum(value for key, value in now.items() if key.startswith(total + "."))
            if total not in now or pools > now[total]:
                raise ValueError(f"invalid {total} total: {now.get(total)}, pools: {pools}")
        return now

    def memory(self):
        """Memory in MB: the process, the PC, the card, larp's pools; and how each moved since the last call."""
        now = {k: int(v) / 1048576 for k, v in (line.split(" ") for line in self._dev("memory")[0].splitlines())}
        was, Tools._memory = getattr(Tools, "_memory", (None, {}, 0)), (self.tag, now, time.perf_counter())
        old = was[1] if was[0] == self.tag else {}
        print(table([[k, round(v), f"{v - old[k]:+.0f}" if k in old else ""] for k, v in now.items() if v > 1], ["MB", "now", f"in {time.perf_counter() - was[2]:.0f} s" if old else ""]))

    def lights(self, x, y, metres=60.0, seconds=2.0, quiet=False):
        """The things within `metres` of x, y that carry a light state (lit rooms behind glass, lit panels) and what it is: each
        one's place in the world, name, effect (0: none was made, so nothing says how bright it is), strength, colour, how often it was
        renewed while the game went on for `seconds`, and what its place in the power grids says. It lists what is loaded, drawn
        or not. A list of dicts."""
        self._dev(f"lights watch {x} {y} {metres}")
        try:
            for _ in self.each(seconds):
                pass
            head, *lines = self._dev("lights")[0].splitlines()
        finally:
            self._dev("lights off")
        names = ("x", "y", "z", "name", "kind", "bits", "place", "effect", "index", "flags", "strength", "colour", "renewed", "power")
        texts = ("name", "bits", "flags", "colour")
        things = [{k: v if k in texts else float(v) if k in ("x", "y", "z", "strength", "power") else int(v) for k, v in zip(names, line.split(" ")[1:])} for line in lines]
        if not quiet:
            made = head.split(" ")
            print(f"{len(things)} within {metres:g} m of {x:g}, {y:g}; in all {made[1]} made with a state, {made[2]} without, {made[3]} not kept")
            print(table([[t[k] for k in names] for t in things], names))
        return things

    def power(self, *names):
        """What the power grids say now of places by name (hex), as a window group's is: {name: {place, class, variant, set, slot
        (of the day), bits (1: has power), strength, colour}}, or None where there is none of that name."""
        out = {}
        for line in self._dev("lights power " + " ".join(names))[0].splitlines():
            _, name, *rest = line.split(" ")
            keys = ("place", "class", "variant", "set", "slot", "bits", "strength", "colour")
            out[name] = None if rest == ["none"] else {k: v if k in ("bits", "colour") else float(v) if k == "strength" else int(v) for k, v in zip(keys, rest)}
        return out

    def hitches(self, seconds=20.0, floor=45.0, each=None):
        """Watches for long frames while the game goes on (`each(state)` drives): every one with what went with it: pipelines being
        made, draws, where he was."""
        self.monitors("forget")
        for s in self.each(seconds):
            if each and each(s):
                break
        log = self.log(s.number - int(seconds * 200))
        at = np.nonzero((log["ms"] >= floor) & (log["at_us"] > s.at_us - seconds * 1e6))[0]
        rows = [[int(log["number"][i]), log["ms"][i], int(log["making"][i]), int(log["drawn"][i] - log["drawn"][i - 1]) if i else 0, f"{log['x'][i]:.0f} {log['y'][i]:.0f}", log["speed"][i]] for i in at]
        print(table(rows[:40], ["present", "ms", "pipelines being made", "draws", "at", "m/s"]) if rows else f"no frame over {floor:.0f} ms in {seconds:.0f} s")

    # ---- The log ----

    def _log_file(self):
        return ROOT / "Logs" / f"probe-{self.tag}.log"

    def errors(self, all=False):
        """The log's WARN, ERROR and unstamped faults by kind since the last call (`all`: since the start), numbers as #."""
        import runlog
        at = {} if all else getattr(Tools, "_read", {})
        start = at.get(self.tag, 0)
        with open(self._log_file(), "rb") as f:
            f.seek(start)
            blob = f.read()
        whole = blob[:blob.rfind(b"\n") + 1]
        Tools._read = getattr(Tools, "_read", {}) | {self.tag: start + len(whole)}
        kinds, stamped = collections.OrderedDict(), start > 0
        for raw in whole.decode("utf-8", "replace").splitlines():
            line = runlog.ANSI.sub("", raw)
            m = runlog.STAMP.match(line)
            stamped |= bool(m)
            if m and m[7] in ("WARN", "ERROR"):
                key = f"{m[7]} {m[8]}: " + re.sub(r"0x[0-9a-fA-F]+|\d+(\.\d+)?", "#", m[9])
            elif not m and stamped and runlog.RAW_HEAD.search(line) and not line.startswith("#"):
                key = "RAW: " + re.sub(r"\d+(\.\d+)?", "#", line)
            else:
                continue
            kinds[key] = kinds.get(key, 0) + 1
        return "\n".join(f"{n}x {k[:400]}" for k, n in sorted(kinds.items(), key=lambda kv: -kv[1])) or "none"

    def said(self, pattern, last=10, width=300):
        """The last lines of the run's log that match (a counter of yours, say)."""
        with open(self._log_file(), encoding="utf-8", errors="replace") as f:
            got = [line.rstrip()[:width] for line in f if re.search(pattern, line)]
        return "\n".join(got[-last:]) or "none"

    # ---- A frame whole ----

    def dump(self, wait=60):
        """The next frame whole: every operation in frame-<n>-ops.txt and every target it wrote as a picture, in
        Work\\live\\dump-<tag>. Hundreds of MB and some seconds in which the game stands: once, then delete it."""
        folder = ROOT / "Work" / "live" / f"dump-{self.tag}"
        frame = int(self._dev(f"dump {folder}")[0])
        until = time.perf_counter() + wait
        while time.perf_counter() < until and self.state().number <= frame + 1:
            time.sleep(0.2)
        size, was = -1, -2
        while time.perf_counter() < until and size != was:
            was, size = size, sum(p.stat().st_size for p in folder.iterdir())
            time.sleep(1.0)
        return {"frame": frame, "folder": str(folder.relative_to(ROOT)), "files": len(list(folder.iterdir())), "mb": round(size / 1048576)}


if __name__ == "__main__":
    print(__doc__)
    sys.exit(0)
