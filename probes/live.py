"""C3LIVE: plays and watches the running game in real time (docs/topics/live.md; Addons/live is the game's side of it).

  python probes\\live.py start --tag c3x1 --exe path [--worktree dir] [--minutes 20] [--data-base dir] [--env "A=1;B=2"] [--tp x,y[,z[,h]]]
  python probes\\live.py wait c3x1                joins a run already asked for, or one begun with Run.ps1 -Live, Run-Bench.ps1 -Live
  python probes\\live.py run <file.py | "code">   --tag c3x1 [--most 100] [--free]
  python probes\\live.py do "tp -1067 140; car banshee" --tag c3x1
  python probes\\live.py state | stop             --tag c3x1
  python probes\\live.py film [name ["code"]]    the films saved; one looked at (its flicker, its worst moment, watch.mp4): no game needed
  python probes\\live.py --mcp                    the same as MCP tools, with the pictures in the answer (stdio)

A piece of code gets `g` (class Game below), np, math and time. It runs beside the game: a loop over `g.each(...)` turns once
a picture, sees that picture and where everything stood when it was made, and moves the pad before the next one. What the code
prints comes back, and so does each picture it shows (`g.show`, `g.see`, `g.strip`, `g.heat` ...). `g.help()` lists all `g` can
do; the monitors, hunts, sweeps and samplers are in probes/livetools.py. Between two pieces of code
the world is held (its speed at 0.001) unless --free, so nothing drives on while nobody looks; a run that `start` did not begin
is never held.

Every run is reached by its tag, so no session plays another's by mistake. The game's side is off unless LARP_LIVE names the
info file (Run.ps1 -Live does) or the add-on "Live line" is on in the F10 menu: then `--play` finds it, on the data in Data\\.
Dev builds alone have all of this (probes\\Build.ps1 -Dev): no release and no play build, so not the game as the user plays it.
"""
import ast
import ctypes
import datetime
import io
import json
import math
import os
import re
import secrets
import socket
import subprocess
import sys
import threading
import time
import traceback
from pathlib import Path

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import livefilm  # noqa: E402
import livetools  # noqa: E402
from roots import HERE, ROOT  # noqa: E402

FOLDER = ROOT / "Work" / "live"
PLAY = ROOT / "Data" / "live" / "live.json"
HELD = 0.001
WIDEST = livefilm.WIDEST
WHOLE = {"step", "since_ms", "alive", "in_car", "own_cam", "clock", "frozen", "wanted", "teleporting", "cutscene", "mission", "menu",
         "peds", "cars", "number", "at_us", "making", "drawn", "broken", "flicker_at", "lightning", "strikes"}


np = Image = ImageDraw = None


def info_of(tag):
    """Where the run `tag` says how it is reached (probes\\Run.ps1 -Live names the file to the game); `play`: a dev build on Data\\, switched on in F10."""
    if tag == "play":
        return PLAY
    if not re.fullmatch(r"[\w.-]+", tag):
        raise Gone(f"no tag: {tag!r}")
    return FOLDER / f"run-{tag}.json"


def put_trial(tag, text):
    """C3LIGHT: what a run's changes are at now (`Game.trial`): the file its LARP_TRIAL names."""
    now = FOLDER / f"trial-{tag}.txt"
    new = now.with_suffix(".new")
    new.write_text(text + "\n")
    for left in range(9, -1, -1):
        try:
            os.replace(new, now)
            break
        except PermissionError:  # (The game has it open: it looks twenty times a second.)
            if not left:
                raise
            time.sleep(0.005)
    return now


def load():
    """The two big libraries: seconds to load beside the running game, so only the worker (and the MCP server) does, once."""
    global np, Image, ImageDraw
    if np is None:
        import numpy as np
        from PIL import Image, ImageDraw
        livetools.load()


def stamp():
    """What the code of this file and its tools is: a worker with another is not used."""
    return max(os.stat(f).st_mtime_ns for f in (__file__, livetools.__file__, livefilm.__file__, livetools.liveshader.__file__))


class Gone(Exception):
    """The game cannot be reached."""


def wrap(degrees):
    """An angle from -180 to 180."""
    return (degrees + 180.0) % 360.0 - 180.0


def bearing(x, y, to_x, to_y):
    """The heading from one point to another: 0 north (+y), 90 west (-x)."""
    return math.degrees(math.atan2(-(to_x - x), to_y - y))


def ahead(heading):
    """The direction of a heading, on the ground."""
    return -math.sin(math.radians(heading)), math.cos(math.radians(heading))


def look(yaw, pitch):
    """The direction a camera looks along."""
    c = math.cos(math.radians(pitch))
    x, y = ahead(yaw)
    return np.array([x * c, y * c, math.sin(math.radians(pitch))])


class State:
    """One present: what was measured in it and where everything stood (docs/topics/live.md names the fields)."""

    def __init__(self, columns, line):
        self.cells = {}
        for name, cell in zip(columns, line.split(" ")):
            if cell == "-":
                value = None
            elif cell.startswith("0x"):
                value = int(cell, 16)
            else:
                value = int(cell) if name in WHOLE else float(cell)
            self.cells.setdefault(name, value)
        self.picture = None

    def __getattr__(self, name):
        try:
            return self.__dict__["cells"][name]
        except KeyError:
            raise AttributeError(name) from None

    @property
    def pos(self):
        return np.array([self.x, self.y, self.z])

    @property
    def cam(self):
        return np.array([self.cam_x, self.cam_y, self.cam_z])

    @property
    def time(self):
        return f"{self.clock // 3600:02}:{self.clock // 60 % 60:02}"

    def far(self, x, y, z=None):
        """Metres to a point (without z: over the ground)."""
        d = [x - self.x, y - self.y] + ([] if z is None else [z - self.z])
        return math.sqrt(sum(v * v for v in d))

    def __repr__(self):
        if self.cells.get("x") is None:
            return f"present {self.number}: the trainer has said nothing yet"
        who = f"car {self.car:#x} body {self.car_health:.0f}" if self.in_car else "on foot"
        seen = "" if self.light is None else f"; light {self.light:.0f} dark {self.dark:.1f}% flicker {self.flicker:.2f} (most {self.flicker_most:.1f})"
        return (f"{self.x:.2f} {self.y:.2f} {self.z:.2f} heading {self.heading:.0f}, {self.speed:.1f} m/s, {who}, health {self.health:.0f}; "
                f"cam {self.cam_x:.2f} {self.cam_y:.2f} {self.cam_z:.2f} yaw {self.cam_yaw:.1f} pitch {self.cam_pitch:.1f} fov {self.cam_fov:.0f}"
                f"{' (ours)' if self.own_cam else ''}; {self.time}, weather {self.weather_to:#x}, speed x{self.slow:g}, wanted {self.wanted}, "
                f"{self.peds} people {self.cars} cars; {self.ms:.1f} ms{seen}"
                f"{'; CUTSCENE' if self.cutscene else ''}{'; MENU' if self.menu else ''}{'' if self.alive else '; DEAD'}"
                f"{f'; {self.making} pipelines being made' if self.making else ''}")


class Memory:
    """C3HUNT: the memory a line of the game's lays its big answers in (docs/topics/live.md "The line"), looked at by its name."""

    def __init__(self):
        api = self.api = ctypes.WinDLL("kernel32", use_last_error=True)
        api.OpenFileMappingW.restype = api.MapViewOfFile.restype = ctypes.c_void_p
        api.OpenFileMappingW.argtypes = [ctypes.c_uint32, ctypes.c_int, ctypes.c_wchar_p]
        api.MapViewOfFile.argtypes = [ctypes.c_void_p, ctypes.c_uint32, ctypes.c_uint32, ctypes.c_uint32, ctypes.c_size_t]
        api.UnmapViewOfFile.argtypes = api.CloseHandle.argtypes = [ctypes.c_void_p]
        self.name = self.at = None

    def read(self, name, *sizes):
        """Copies of the pieces that lie there one after another, so many bytes each."""
        if name != self.name:
            self.close()
            # (Opened, never made: `mmap` with a tag name would make an empty one where there is none.)
            handle = self.api.OpenFileMappingW(4, 0, name)
            at = handle and self.api.MapViewOfFile(handle, 4, 0, 0, 0)
            error = ctypes.get_last_error()
            if handle:
                self.api.CloseHandle(handle)
            if not at:
                raise OSError(f"the game's memory is not to be had: Windows' error {error}")
            self.name, self.at = name, at
        out, at = [], self.at
        for n in sizes:
            out.append(ctypes.string_at(at, n))
            at += n
        return out

    def close(self):
        if self.at:
            self.api.UnmapViewOfFile(self.at)
        self.name = self.at = None


class Line:
    """One connection: a request and its answer at a time."""

    def __init__(self, info):
        try:
            where = json.loads(info.read_text())
            self.socket = socket.create_connection(("127.0.0.1", where["port"]), timeout=5)
        except (OSError, ValueError, KeyError) as e:
            raise Gone(f"no game to play ({info.stem}: {type(e).__name__})") from None
        self.socket.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
        self.socket.settimeout(150)
        self.file = self.socket.makefile("rb", buffering=1 << 20)
        self.lock, self.memory = threading.Lock(), Memory()
        self.columns = self.ask(f"hello {where['key']}")[0].split(" ")
        self.shared()

    def shared(self, on=True):
        """Big answers by memory the game shares, or by the socket. False: by the socket (also where the game is an older build)."""
        try:
            name = self.ask("shared on" if on else "shared off")[0].split(" ")[0]
        except RuntimeError:
            return False
        try:
            with self.lock:
                if on and self.memory.read(name, len(name)) == [name.encode()]:
                    return True
                self.memory.close()
        except OSError:
            pass
        if on:
            self.ask("shared off")
        return False

    def ask(self, request):
        with self.lock:
            try:
                self.socket.sendall(request.replace("\n", ";").encode() + b"\n")
                head = self.file.readline().split()
                if len(head) == 6:
                    text, blob = self.memory.read(head[5].decode(), int(head[3]), int(head[4]))
                elif len(head) == 3:
                    text, blob = self.file.read(int(head[1])), self.file.read(int(head[2]))
                else:
                    raise Gone("the game has gone")
                text = text.decode()
            except OSError as e:
                raise Gone(f"the game has gone ({e})") from None
        if head[0] != b"ok":
            raise RuntimeError(text)
        return text, blob


    def close(self):
        try:
            self.socket.shutdown(socket.SHUT_RDWR)
        except OSError:
            pass
        with self.lock:  # (A request under way ends first: the game has hung up.)
            self.file.close()
            self.socket.close()
            self.memory.close()


class Game(livetools.Tools, livefilm.Shows):
    def __init__(self, info, out=None):
        load()
        self.info, self.tag, self.gone = info, info.stem.removeprefix("run-"), False
        self.eyes, self.hands = Line(info), Line(info)
        self.columns = self.eyes.columns
        livefilm.Shows.__init__(self, out or FOLDER / "seen")

    def close(self):
        """Lets the line go: code still running finds the game gone and ends."""
        self.gone = True
        for line in (self.eyes, self.hands):
            line.close()

    # ---- What is there ----

    def state(self):
        """The last present."""
        first, _, row = self.eyes.ask("state")[0].partition("\n")
        words = first.split(" ")
        self.about = {k: None if v == "-" else float(v) for k, v in zip(words[::2], words[1::2])}
        return State(self.columns, row) if row else None

    def fresh(self, ms=3000):
        """The next present."""
        last = self.state()
        return State(self.columns, self.eyes.ask(f"next {last.number if last else 0} {ms}")[0])

    def each(self, seconds=None, picture=False):
        """Once a present (the newest; none is waited for twice), with its picture in `.picture` (rows, columns, RGB) if asked."""
        until = time.perf_counter() + (seconds or 1e9)
        after = 0
        while time.perf_counter() < until:
            if picture:
                s = self.picture(after)
            else:
                s = State(self.columns, self.eyes.ask(f"next {after} 5000")[0])
            after = s.number
            yield s

    def _pictures(self, text, blob):
        lines, at, out = text.splitlines(), 0, []
        for head, row in zip(lines[::2], lines[1::2]):
            n, at_us, read_us, w, h = (int(v) for v in head.split(" ")[:5])
            pixels = np.frombuffer(blob, np.uint8, w * h * 4, at).reshape(h, w, 4)[:, :, :3]
            at += w * h * 4
            s = State(self.columns, row) if row else State(["number", "at_us"], f"{n} {at_us}")
            s.picture, s.read_us = pixels, read_us
            out.append(s)
        return out

    def picture(self, after=0, ms=5000):
        """The newest picture of the feed after present `after`, with its state."""
        return self._pictures(*self.eyes.ask(f"frame {after} {ms}"))[0]

    def past(self, seconds=2.0, n=12, until_us=None):
        """`n` pictures of the last seconds (some 5 to 10 s are kept), evenly spread, with their states."""
        end = until_us or int(self._now())
        return self._pictures(*self.eyes.ask(f"frames {max(0, int(end - seconds * 1e6))} {end} {n}"))

    def _now(self):
        self.state()
        return self.about["now_us"]

    def log(self, after=0):
        """Every present since number `after` (ten minutes are kept) as arrays by name."""
        rows = [line.split(" ") for line in self.eyes.ask(f"log {after}")[0].splitlines()]
        def value(cell):
            return math.nan if cell == "-" else float(int(cell, 16)) if cell.startswith("0x") else float(cell)
        return {name: np.array([value(r[i]) for r in rows]) for i, name in reversed(list(enumerate(self.columns)))}

    def still(self, left=0.0, top=0.0, right=1.0, bottom=1.0, width=0, height=0, hud=True, screen=False):
        """A part of the next present (0 to 1), pixel for pixel or `width` wide, as an array. `screen`: the finished screen, with
        larp's own menu, stats and gauges over it."""
        text, blob = self.eyes.ask(f"still {left} {top} {right} {bottom} {width} {height}{' screen' if screen else '' if hud else ' bare'}")
        w, h = (int(v) for v in text.split(" ")[3:5])
        return np.frombuffer(blob, np.uint8).reshape(h, w, 4)[:, :, :3]

    def feed(self, width=640, every=1, hud=True):
        """The feed's pictures: how wide, of each how many-th present."""
        self.eyes.ask(f"feed {every} {width}{'' if hud else ' bare'}")

    # ---- What to look at ----

    def see(self, width=1280, **part):
        """The picture as it is now; `screen=True` with larp's own menu and stats (F10, F3)."""
        return self.show(self.still(width=width, **part), repr(self.state()))

    def zoom(self, u, v, size=0.12, width=900):
        """What is at u, v (0 to 1), pixel for pixel, made larger."""
        half = size / 2
        image = Image.fromarray(self.still(u - half, v - half, u + half, v + half))
        scale = max(1, width // image.width)
        return self.show(image.resize((image.width * scale, image.height * scale), Image.NEAREST), f"round {u:.2f} {v:.2f}, x{scale}")

    def sheet(self, states, across=4, part=None, words=""):
        """Pictures beside each other, each with its present, time and figures. `part`: only that part of each (0 to 1)."""
        states = [s for s in states if s.picture is not None]
        if not states:
            print("no pictures to show")
            return None
        across = min(across, len(states))
        first = states[0].at_us
        cells = []
        for s in states:
            image = Image.fromarray(s.picture)
            if part:
                image = image.crop([round(v * k) for v, k in zip(part, (image.width, image.height) * 2)])
            wide = WIDEST // across
            image = image.resize((wide, round(image.height * wide / image.width)), Image.LANCZOS if image.width > wide else Image.NEAREST)
            text = f"{(s.at_us - first) / 1e6:.3f} s  #{s.number}"
            if s.cells.get("ms") is not None:
                text += f"  {s.ms:.1f} ms"
            if s.cells.get("flicker") is not None:
                text += f"  fl {s.flicker:.2f}/{s.flicker_most:.0f}"
            draw = ImageDraw.Draw(image)
            draw.rectangle([0, 0, 6 * len(text) + 6, 13], fill=(0, 0, 0))
            draw.text((3, 1), text, fill=(255, 255, 0))
            cells.append(image)
        w, h = cells[0].size
        whole = Image.new("RGB", (w * across, h * -(-len(cells) // across)))
        for i, cell in enumerate(cells):
            whole.paste(cell, (i % across * w, i // across * h))
        return self.show(whole, words or f"{len(cells)} pictures over {(states[-1].at_us - first) / 1e6:.2f} s")

    def strip(self, seconds=2.0, n=12, across=4, part=None):
        """The last seconds as a sheet."""
        return self.sheet(self.past(seconds, n), across, part)

    def burst(self, n=8, across=4, part=None):
        """The next `n` pictures one after another: what changes from one to the next."""
        last = self.picture()
        until = last.number + n
        while self.picture(self.state().number).number < until:
            pass
        kept = [s for s in self.past(5.0, 200) if s.number > last.number][:n]
        return self.sheet(kept, across, part)

    def heat(self, seconds=2.0, settle=0.3):
        """Where the picture flickers with the camera still: the mean flicker of each pixel over the next seconds, as a
        picture (black 0, red 20, yellow 40 and more), and its worst places as (flicker, u, v)."""
        time.sleep(settle)
        self.eyes.ask("flicker reset")
        time.sleep(seconds)
        text, blob = self.eyes.ask("flicker")
        w, h, n = (int(v) for v in text.split(" "))
        mean = np.frombuffer(blob, np.float32).reshape(h, w)
        side = max(8, w // 40)
        tiles = mean[:h // side * side, :w // side * side].reshape(h // side, side, w // side, side).mean((1, 3))
        order = np.argsort(tiles, axis=None)[::-1][:8]
        worst = [(round(float(tiles.flat[i]), 2), round((int(i) % tiles.shape[1] + 0.5) * side / w, 3), round((int(i) // tiles.shape[1] + 0.5) * side / h, 3)) for i in order]
        base = np.asarray(Image.fromarray(self.picture().picture).convert("L"), float) * 0.35
        red, green = np.clip(mean * 12.75, 0, 255), np.clip(mean * 12.75 - 255, 0, 255)
        self.show(np.stack([np.maximum(base, red), np.maximum(base, green), base], -1), f"flicker over {n} pictures, mean {mean.mean():.3f}")
        return {"mean": round(float(mean.mean()), 3), "pictures": n, "worst": worst}

    def measure(self, seconds=5.0, stop=None):
        """The next seconds in figures; ends early once `stop(state)` is true, and says at which present."""
        first, stopped = None, None
        for s in self.each(seconds):
            first = first or s.number
            if stop and stop(s):
                stopped = s
                break
        log = self.log(first - 1)
        ms = log["ms"]
        out = {"presents": len(ms), "seconds": round(float((log["at_us"][-1] - log["at_us"][0]) / 1e6), 2),
               "fps": round(1000 / float(ms.mean()), 1), "ms": {k: round(float(np.percentile(ms, p)), 1) for k, p in (("median", 50), ("p95", 95), ("p99", 99), ("most", 100))}}
        for name in ("light", "dark", "white", "change", "flicker", "flicker_most"):
            of = log[name][~np.isnan(log[name])]
            if len(of):
                out[name] = {"mean": round(float(of.mean()), 2), "most": round(float(of.max()), 2)}
        out["broken"] = int(np.nansum(log["broken"]))
        out["making"] = int(log["making"].max())
        if stopped:
            out["stopped"] = stopped
        return out

    def when(self, true, seconds=30.0, before=1.0, after=0.3, hold=True, each=None):
        """Watches each picture until `true(state)` (what was measured in it is there); then holds the world and shows the pictures from `before` s before it to `after` s
        after. `each(state)` is called at every present meanwhile (to drive). The state it was true in, or None."""
        for s in self.each(seconds, picture=True):
            if each:
                each(s)
            if true(s):
                time.sleep(after)
                kept = self.past(before + after, 12, s.at_us + int(after * 1e6))
                if hold:
                    self.release()
                    self.hold()
                self.sheet(kept, words=f"seen at present {s.number}")
                return s
        return None

    def pick(self, u=0.5, v=0.5, far=1000.0):
        """What stands at u, v of the picture (0 to 1): the game's own line from the camera through it."""
        s = self.state()
        shape = self.about["picture_w"] / self.about["picture_h"]
        up = math.tan(math.radians(s.cam_fov) / 2)
        forward, right, over = self._axes(s)
        line = forward + right * (2 * u - 1) * up * shape + over * (1 - 2 * v) * up
        line /= np.linalg.norm(line)
        a, b = s.cam + line * 0.1, s.cam + line * far
        return self.do("ray " + " ".join(f"{c:.3f}" for c in (*a, *b)))

    # ---- The world ----

    def do(self, text, seconds=70.0):
        """Commands of the trainer (`g.do("help")`), one a line or between `;`, followed to their end."""
        return self.hands.ask(f"do {int(seconds * 1000)} {text}")[0]

    def tp(self, x, y, z=None, heading=None):
        words = [x, y] if z is None else [x, y, z] if heading is None else [x, y, z, heading]
        return self.do("tp " + " ".join(f"{w:.3f}" for w in words))

    def cam(self, x, y, z, yaw, pitch, fov=60, ms=None):
        """A camera of ours, at once or gliding there in `ms`; `g.do("cam off")` gives the game's back."""
        return self.do(f"cam {x:.3f} {y:.3f} {z:.3f} {yaw:.2f} {pitch:.2f} {fov}{'' if ms is None else f' {int(ms)}'}")

    def cam_at(self, x, y, z, tx, ty, tz, fov=60, ms=None):
        return self.do(f"cam look {x:.3f} {y:.3f} {z:.3f} {tx:.3f} {ty:.3f} {tz:.3f} {fov}{'' if ms is None else f' {int(ms)}'}")

    def cam_here(self):
        """Our camera where the picture is taken from now: still from here on."""
        s = self.state()
        return self.cam(s.cam_x, s.cam_y, s.cam_z, s.cam_yaw, s.cam_pitch, round(s.cam_fov, 1))

    def hold(self):
        """The world all but stands still (its speed at 0.001); the game goes on presenting."""
        self.do(f"slow {HELD}", 5)

    def go(self):
        """On, at the normal speed."""
        self.do("slow off", 5)

    def settle(self, seconds=25.0, within=0.01):
        """Waits until a place has been loaded: as many draws a present as the second before, no pipeline being made. How long
        it took, or None: it was not still in that time."""
        seen, began = [], time.perf_counter()
        for s in self.each(seconds):
            seen.append((s.at_us / 1e6, s.drawn, s.making))
            now = seen[-1][0]
            if now - seen[0][0] < 2.0:
                continue
            seen = [v for v in seen if now - v[0] <= 2.2]
            draws = [(b[0], b[1] - a[1]) for a, b in zip(seen, seen[1:])]
            new, old = ([d for t, d in draws if low < now - t <= low + 1.0] for low in (0.0, 1.0))
            if len(new) > 4 and len(old) > 4 and not any(v[2] for v in seen):
                a, b = float(np.median(old)), float(np.median(new))
                if abs(a - b) <= within * max(a, b):
                    return round(time.perf_counter() - began, 2)
        return None

    def cuts(self, words=""):
        """larp's recording cuts now (`+word -word` changes those)."""
        return self.eyes.ask(f"cuts {words}")[0]

    def trial(self, text="none"):
        """C3LIGHT: a change's switches from the next frame on ("water=0", "rtangle=1.5+water=0", "none"): larp_gpu::trial has
        the names. Needs LARP_TRIAL, which `start` sets."""
        put_trial(self.tag, text)
        time.sleep(0.15)
        self.mark(f"trial {text}")

    def shared(self, on=True):
        """C3HUNT: pictures and other big answers by memory the game shares with this program (from the start on), or, for a
        comparison, by the socket as before: what goes over that holds a processor for up to 75 ms and the game's sound stands.
        True: by memory. `g.about["big_shared"]`, `["big_socket"]` after `g.state()`: how many went which way."""
        way = all([line.shared(on) for line in (self.eyes, self.hands)])
        self.mark(f"big answers by {'memory' if way else 'the socket'}")
        return way

    def mark(self, text):
        """A line in the run's log, with the present it was said at."""
        self.eyes.ask(f"mark {text}")

    # ---- The hands ----

    def pad(self, ms=250, buttons="", **parts):
        """Holds the pad so for `ms`, in place of what was held: lx ly rx ry (-1 to 1), lt rt (0 to 1), buttons "a+rb"."""
        words = [f"{k}={float(v):.3f}" for k, v in parts.items()] + ([f"buttons={buttons}"] if buttons else [])
        self.hands.ask(f"pad {int(ms)} {' '.join(words)}")

    def tap(self, buttons, ms=120, wait=0.15):
        self.pad(ms, buttons)
        time.sleep(ms / 1000 + wait)

    def key(self, *names, ms=120, wait=0.15):
        """Keys of a keyboard, together: "F10", "W", "Esc"."""
        self.hands.ask(f"key {int(ms)} {' '.join(names)}")
        time.sleep(ms / 1000 + wait)

    def pointer(self, text):
        """The F10 menu's pointer: "mouse 0.5 0.4 left", "mouse off", "wheel 3"."""
        self.hands.ask(f"pointer {text}")

    def release(self):
        self.hands.ask("release")

    def turn(self, s, yaw=None, pitch=None, quick=1.0):
        """The right stick that takes the game's own camera to a yaw and pitch: {"rx", "ry"} for `pad`. The title's stick turns
        it by nothing below 0.4, 7 degrees a second at 0.5, 42 at 0.75 and 160 at 1 (measured on foot, c3live1)."""
        push = lambda e: 0.0 if abs(e) < 0.4 else math.copysign(float(np.interp(abs(e) * 3.0 * quick, (0, 7, 42, 160), (0.42, 0.5, 0.75, 1.0))), e)
        return {"rx": 0.0 if yaw is None else -push(wrap(yaw - s.cam_yaw)), "ry": 0.0 if pitch is None else push(pitch - s.cam_pitch)}

    def look_at(self, x, y, z=None, seconds=5.0, within=1.0):
        """Turns the game's own camera onto a point with the right stick. The degrees left at the end."""
        left = None
        for s in self.each(seconds):
            yaw = bearing(s.cam_x, s.cam_y, x, y)
            flat = math.hypot(x - s.cam_x, y - s.cam_y)
            pitch = None if z is None else math.degrees(math.atan2(z - s.cam_z, flat))
            left = max(abs(wrap(yaw - s.cam_yaw)), 0.0 if pitch is None else abs(pitch - s.cam_pitch))
            if left < within:
                break
            self.pad(120, **self.turn(s, yaw, pitch))
        self.pad(50)
        return round(left, 1)

    def walk(self, *points, run=False, within=1.2, seconds=60.0, each=None):
        """Walks through points (x, y) with the left stick, or runs ("a" held); steps aside where he is stuck. True: there."""
        points, stuck, aside, side = list(points), None, 0.0, 1.0
        for s in self.each(seconds):
            while points and s.far(*points[0][:2]) < within:
                points.pop(0)
            if not points:
                self.pad(50)
                return True
            now = time.perf_counter()
            stuck = None if s.speed > 0.5 else stuck or now
            if stuck and now - stuck > 1.0:
                aside, side, stuck = now + 0.9, -side, None
            yaw = bearing(s.x, s.y, *points[0][:2])
            e = math.radians(wrap(yaw - s.cam_yaw) + (75.0 * side if now < aside else 0.0))
            view = {} if s.far(*points[0][:2]) < 3.0 else self.turn(s, yaw, None, 0.7)
            self.pad(200, "a" if run else "", lx=-math.sin(e), ly=math.cos(e), **view)
            if each and each(s):
                break
        self.pad(50)
        return False

    def project(self, x, y, z, s=None):
        """Where a point of the world stands in the picture: u, v (0 to 1) and its distance along the view; behind it: None."""
        s = s or self.state()
        up, shape = math.tan(math.radians(s.cam_fov) / 2), self.about["picture_w"] / self.about["picture_h"]
        forward, right, over = self._axes(s)
        d = np.array([x, y, z]) - s.cam
        deep = float(d @ forward)
        if deep <= 0.01:
            return None
        return round(0.5 + float(d @ right) / deep / up / shape / 2, 4), round(0.5 - float(d @ over) / deep / up / 2, 4), round(deep, 2)

    def _axes(self, s):
        forward, right = look(s.cam_yaw, s.cam_pitch), np.array([*ahead(s.cam_yaw - 90), 0.0])
        over = np.cross(right, forward)
        roll = math.radians(s.cam_roll)
        return forward, right * math.cos(roll) + over * math.sin(roll), over * math.cos(roll) - right * math.sin(roll)

    def drive(self, *points, speed=15.0, within=6.0, seconds=120.0, each=None):
        """Drives through points (x, y) with stick and triggers, `speed` m/s where it is straight; backs off what it is stuck
        at. `each(state)` true ends it. True: there, stopped."""
        points, stuck, back = list(points), None, 0.0
        for s in self.each(seconds):
            if not s.in_car:
                print("he is in no car")
                return False
            while points and s.far(*points[0][:2]) < within:
                points.pop(0)
            now = time.perf_counter()
            if not points:
                if s.speed < 0.5:
                    self.pad(50)
                    return True
                self.pad(200, lt=1.0)
                continue
            fx, fy = ahead(s.heading)
            forward = s.vx * fx + s.vy * fy
            e = wrap(bearing(s.x, s.y, *points[0][:2]) - s.heading)
            if now < back:
                self.pad(200, lt=1.0, lx=max(-1.0, min(1.0, e / 30.0)))
            else:
                far = s.far(*points[0][:2])
                aim = min(speed, max(4.0, speed * (1.0 - abs(e) / 70.0)))
                if len(points) == 1:
                    aim = min(aim, max(3.0, far * 0.7))
                gas = max(-1.0, min(1.0, (aim - forward) / 4.0))
                self.pad(200, lx=max(-1.0, min(1.0, -e / 28.0)), rt=max(0.0, gas), lt=max(0.0, -gas) if forward > 1.0 else 0.0)
                stuck = None if abs(forward) > 0.6 else stuck or now
                if stuck and now - stuck > 1.6:
                    back, stuck = now + 1.4, None
            if each and each(s):
                break
        self.pad(50)
        return False


SPACE = {}  # What pieces of code leave behind: the next one finds it.


def run_code(game, code, name="code"):
    """Runs a piece of code; a last expression is printed as at a prompt."""
    space = SPACE
    space.update({"g": game, "live": livetools, "np": np, "math": math, "time": time, "Image": Image, "bearing": bearing, "wrap": wrap, "ahead": ahead, "look": look})
    tree = ast.parse(code, name)
    last = tree.body.pop() if tree.body and isinstance(tree.body[-1], ast.Expr) else None
    exec(compile(tree, name, "exec"), space)
    if last is not None:
        value = eval(compile(ast.Expression(last.value), name, "eval"), space)
        if value is not None:
            print(value)


def play(code, tag="live", hold=None, most=100.0):
    """One piece of code against the run `tag`: whether it ran through, what it printed, and the pictures it showed. `hold`: the
    world stands still afterwards (by default where `start` began the run)."""
    said, game, fine = io.StringIO(), None, True
    hold = ours(tag) if hold is None else hold
    if SPACE.get("__run__") != tag:  # (What another run's code left behind is not this one's.)
        SPACE.clear()
        SPACE["__run__"] = tag
    old, sys.stdout = sys.stdout, said
    try:
        info = info_of(tag)
        game = kept(info)
        before = game.state()
        if before and before.cells.get("slow") is not None and before.slow <= HELD * 2:
            game.go()
        worker = threading.Thread(target=lambda: guarded(game, code), daemon=True)
        worker.start()
        worker.join(most)
        if worker.is_alive():
            fine = False
            print(f"NOT OVER after {most:.0f} s: ended there")
            game.close()
    except Gone as e:
        fine = False
        print(f"{e}{others(tag)}{last_said(tag)}")
    finally:
        try:
            if game:
                end = Game(info)
                end.release()
                if hold:
                    end.hold()
                    time.sleep(0.1)
                print(end.state())
                if game.gone:
                    print("(what earlier pieces kept in variables asks an ended line: make it again)")
                if hold and (left := minutes_left(tag)) is not None and left < 5:
                    print(f"THIS RUN ENDS BY ITSELF IN {max(0.0, left):.1f} MIN: what you need of it now; a next one can be longer (minutes)")
                end.close()
        except (Gone, RuntimeError) as e:
            print(e)
        sys.stdout = old
    text = said.getvalue()
    return fine and "Traceback" not in text, text, list(game.shown) if game else []


def kept(info):
    """The game of the pieces before this one, as long as it is there: what they left in variables (a view, a film) goes on with it."""
    game = SPACE.get("g")
    if isinstance(game, Game) and not game.gone:
        try:
            game.state()
            game.shown.clear()
            return game
        except (Gone, RuntimeError, OSError, ValueError):
            game.close()
    return Game(info)


def over_films(code):
    """One piece of code over films saved, with no game: `Film(name)`, `films()`, `show(picture)`. As `play`."""
    load()
    said, shows = io.StringIO(), livefilm.Shows(FOLDER / "seen")
    old, sys.stdout = sys.stdout, said
    SPACE.update(Film=livefilm.Film, films=livefilm.listed, show=shows.show)
    try:
        guarded(shows, code)
    finally:
        sys.stdout = old
    text = said.getvalue()
    return "Traceback" not in text, text, shows.shown


def guarded(game, code):
    try:
        run_code(game, code)
    except Gone as e:
        print(e)
    except Exception:  # Whatever the piece of code raised is its answer.
        lines = traceback.format_exc().splitlines()
        first = next((i for i, l in enumerate(lines) if '"code"' in l), 1)
        print("\n".join(["Traceback:"] + lines[first:]))


def alive(pid, name):
    """Whether process `pid` runs, and is a `name`."""
    kernel = ctypes.WinDLL("kernel32")
    kernel.OpenProcess.restype = ctypes.c_void_p
    handle = ctypes.c_void_p(kernel.OpenProcess(0x1000, False, int(pid)))
    if not handle.value:
        return False
    try:
        path, size, code = ctypes.create_unicode_buffer(1024), ctypes.c_ulong(1024), ctypes.c_ulong()
        kernel.GetExitCodeProcess(handle, ctypes.byref(code))
        return code.value == 259 and bool(kernel.QueryFullProcessImageNameW(handle, 0, path, ctypes.byref(size))) and path.value.lower().endswith(name)
    finally:
        kernel.CloseHandle(handle)


def environment():
    """Ours, with every variable Windows gives the user's programs: an MCP client may start its servers with a few only, and
    NVIDIA's driver then does not find its settings (Run.ps1 refuses the launch)."""
    kernel, advapi, userenv = ctypes.WinDLL("kernel32"), ctypes.WinDLL("advapi32"), ctypes.WinDLL("userenv")
    kernel.GetCurrentProcess.restype = ctypes.c_void_p
    token, block, given = ctypes.c_void_p(), ctypes.c_void_p(), {}
    if advapi.OpenProcessToken(ctypes.c_void_p(kernel.GetCurrentProcess()), 0x000A, ctypes.byref(token)):
        if userenv.CreateEnvironmentBlock(ctypes.byref(block), token, False):
            at = block.value
            while text := ctypes.wstring_at(at):
                name, _, value = text.partition("=")
                if name:
                    given[name.upper()] = value
                at += 2 * (len(text) + 1)
            userenv.DestroyEnvironmentBlock(block)
        kernel.CloseHandle(token)
    return given | dict(os.environ)


def ours(tag):
    """Whether `start` began the run `tag`, and it still waits or runs: only such a one is held between two pieces of code."""
    try:
        return alive((FOLDER / f"start-{tag}.pid").read_text().split()[0], "powershell.exe")
    except (OSError, ValueError, IndexError):
        return False


def minutes_left(tag):
    """Of a run `start` began, until it ends by itself; `None`: not known."""
    try:
        launched = re.search(r"^launch (\S+),", (FOLDER / f"start-{tag}.txt").read_text(errors="replace"), re.M)
        most = float((FOLDER / f"start-{tag}.pid").read_text().split()[1])
        return most - (time.time() - datetime.datetime.fromisoformat(launched[1]).timestamp()) / 60
    except (OSError, ValueError, IndexError, TypeError):
        return None


def last_said(tag):
    """How a run `start` began ended."""
    try:
        return f"\nits run: {(FOLDER / f'start-{tag}.txt').read_text(errors='replace').strip().splitlines()[-1]}"
    except (OSError, IndexError):
        return ""


def reached(tag):
    try:
        if not alive(json.loads(info_of(tag).read_text())["pid"], "larp.exe"):
            return False  # (Asked first: a port nobody listens at takes 2 s to say so.)
        Line(info_of(tag)).close()
        return True
    except (Gone, RuntimeError, OSError, ValueError, KeyError):
        return False


def others(tag):
    """What to say where the run `tag` is not there: the ones that are."""
    there = [t for t in (p.stem[4:] for p in FOLDER.glob("run-*.json")) if t != tag and reached(t)]
    return f". Running with the line on: {', '.join(there)} (another session's, unless you started it)" if there else ""


def start(tag, exe="", minutes=20.0, data_base="", env="", tp="", worktree="", patience=540.0):
    """Starts the game to be played by us and waits until it is in play. What it says of it. `worktree`: whose Run.ps1 and
    replacement shaders (the main checkout's or this file's own without)."""
    if tag == "play":
        return "'play' is the user's own game: another tag"
    if ours(tag) or reached(tag):
        return f"a run {tag} waits or runs already: join it (wait {tag}), or take another tag"
    if not exe:
        return "name your dev build with exe (probes\\Build.ps1 -Dev -TargetDir Work\\target-<line> makes Work\\target-<line>\\quick\\larp.exe): the play build has no live line"
    path = ROOT / exe
    if not path.exists():
        return f"no {path}"
    if b"LARP_LIVE" not in path.read_bytes():
        have = [str(p) for kind in ("quick", "devrel") for p in (ROOT / "Work").glob(f"target*/{kind}/larp.exe") if b"LARP_LIVE" in p.read_bytes()]
        return (f"{path} has no live line, dev builds alone do: probes\\Build.ps1 -Dev -TargetDir Work\\target-<line> makes <that folder>\\quick\\larp.exe "
                f"(-Dev -Full: \\devrel\\, at a release build's speed), with main of 2026-12-28 or later merged in{'; these have it: ' + ', '.join(have) if have else ''}")
    probes = Path(worktree) / "probes" if worktree else HERE
    # (It ends once nobody has asked anything for ten minutes: a session that is gone does not keep the PC.)
    FOLDER.mkdir(parents=True, exist_ok=True)
    switches = "VICTORY_AUTOSTART=1;LARP_FRAME_GENERATION=off;LARP_LIVE_IDLE=600" + f";LARP_TRIAL={put_trial(tag, 'none')}" + (f";{env}" if env else "")
    if "FRAME_GENERATION" not in env and "STREAMLINE" not in env:
        switches += ";LARP_STREAMLINE_DIR=none"  # (Its set-up takes 7 s of a start, for frame generation alone.)
    call = ["powershell", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", str(probes / "Run.ps1"), "-Live", "-Tag", tag, "-Exe", str(path),
            "-Wait", str(int(minutes * 60)), "-Extra", switches] + (["-DataBase", data_base] if data_base else [])
    with open(FOLDER / f"start-{tag}.txt", "w") as said:
        how = {"stdout": said, "stderr": subprocess.STDOUT, "stdin": subprocess.DEVNULL, "env": environment()}
        # (Out of the job of whoever started us, where that is allowed: a run ended with its session would leave the build lock.)
        try:
            runner = subprocess.Popen(call, creationflags=0x09000000, **how)
        except OSError:
            runner = subprocess.Popen(call, creationflags=0x08000000, **how)
    (FOLDER / f"start-{tag}.pid").write_text(f"{runner.pid} {minutes:g}")
    return in_play(tag, tp, patience=patience)


def in_play(tag, tp="", most=300.0, patience=540.0):
    """Waits until the run `tag` is in play: `patience` s for the PC (another run, a build, a Parsec session), and at most
    `most` s from its launch. One that `start` did not begin (Run.ps1 -Live, Run-Bench -Live) is only looked at."""
    load()
    said, mine = FOLDER / f"start-{tag}.txt", ours(tag)
    began, launched, there, scene, skipped, quick = time.perf_counter(), None, None, False, 0.0, None
    while True:
        text = said.read_text(errors="replace") if mine else ""
        if mine and not ours(tag):
            return f"the run ended before play\n{said.read_text(errors='replace')}"
        if launched is None:
            at = re.search(r"^launch (\S+),", text, re.M)
            launched = datetime.datetime.fromisoformat(at[1]).timestamp() if at else None
        if launched and time.time() - launched > most:
            return f"not in play {most:.0f} s after the launch\n{text}"
        try:
            game = Game(info_of(tag))
            if not mine and launched is None:
                launched = info_of(tag).stat().st_mtime
            s = game.state()
            age = game.about["state_age"]
            if mine and quick is None:  # (The world's load waits by the title's clock; a dev build has that pass quicker.)
                try:
                    game.eyes.ask("clock 0.1 60")
                    quick = True
                except RuntimeError:
                    quick = False
            # (At a start the title puts him at the map's middle, 2 s later somewhere else, 2 s later where the save has him, and
            # 3 s later plays its opening scene for 11 s, c3live6; until that is over it takes him back from every teleport,
            # c3live3, 5. So: that scene is over, or none came for 6 s.)
            there_now = s and s.cells.get("step") and s.alive and age is not None and age < 1000
            if there_now and mine and s.cutscene:
                there, scene = None, True
                if time.perf_counter() - skipped > 1:
                    skipped = time.perf_counter()
                    game.do("skip")
            elif not there_now or (mine and (s.own_cam or np.linalg.norm(s.cam - s.pos) > 60)):
                there = None
            elif there is None or (mine and np.linalg.norm(s.pos - there[1]) > 20):
                there = (time.perf_counter(), s.pos.copy())
            elif time.perf_counter() - there[0] > (6 if mine and not scene else 1):
                if quick:
                    game.eyes.ask("clock 0 0")
                if mine:
                    game.do("god on; never on")
                if mine and tp:
                    print(game.do("tp " + tp.replace(",", " ")))
                since = time.time() - launched if launched else 0
                return f"in play, {since:.0f} s after the launch; log Logs\\probe-{tag}.log\n{game.state()}"
        except (Gone, RuntimeError):
            pass
        if time.perf_counter() - began > patience:
            if mine:
                last = (text.strip().splitlines() or ["the PC is taken"])[-1]
                return f"not in play yet, it goes on waiting ({last}); the build lock: {lock_line()}. Join it: wait {tag}"
            return (f"no run {tag} with the live line on (started with -Live? its exe a dev build, of main since 2026-12-28?); the build lock: "
                    f"{lock_line()}{others(tag)}")
        time.sleep(0.5)


def lock_line():
    try:
        return (ROOT / "Work" / "build.lock").read_text(errors="replace").strip()
    except OSError:
        return "free"


def stop(tag="live"):
    """Ends the game of the run `tag` as its own menu does, and waits for the run's end."""
    try:
        game = Game(info_of(tag))
    except Gone as e:
        raise Gone(f"{e}{others(tag)}") from None
    try:
        game.do("slow off", 3)
    except RuntimeError:
        pass
    pid = json.loads(info_of(tag).read_text())["pid"]
    game.eyes.ask("quit")
    until = time.perf_counter() + 60
    while time.perf_counter() < until:
        if not alive(pid, "larp.exe") and not ours(tag):
            return "ended"
        time.sleep(0.5)
    return "still ending after 60 s"


# (One for each checkout: a worktree's own file is not another session's.)
WORKER = FOLDER / f"worker-{HERE.parent.name}.json"


def worker():
    """Runs pieces of code for `run`, each asked for on a line with the key: the libraries are loaded once and what the code
    leaves behind stays. Ends after half an hour without one."""
    load()
    key = secrets.token_hex(16)
    server = socket.create_server(("127.0.0.1", 0))
    server.settimeout(1800)
    FOLDER.mkdir(parents=True, exist_ok=True)
    WORKER.write_text(json.dumps({"port": server.getsockname()[1], "key": key, "stamp": stamp()}))
    while True:
        try:
            line, _ = server.accept()
        except TimeoutError:
            return
        with line, line.makefile("rwb") as file:
            try:
                asked = json.loads(file.readline())
                if asked.pop("key", None) != key:
                    continue
                if asked.get("end"):
                    return
                fine, text, shown = play(**asked)
                file.write(json.dumps([fine, text, [[str(p), w] for p, w in shown]]).encode() + b"\n")
            except (OSError, ValueError) as e:
                print(e, file=sys.stderr)


def have_run(**asked):
    """The same from outside: by the worker there is, or a new one (also when this file has changed since)."""
    def at(where, asked):
        with socket.create_connection(("127.0.0.1", where["port"]), timeout=5) as line, line.makefile("rwb") as file:
            line.settimeout(asked.get("most", 0) + 60)
            file.write(json.dumps({"key": where["key"], **asked}).encode() + b"\n")
            file.flush()
            answer = file.readline()
            return json.loads(answer) if answer else None

    try:
        where = json.loads(WORKER.read_text())
        if where["stamp"] == stamp():
            answer = at(where, asked)
            if answer:
                return answer
        else:
            at(where, {"end": True})
    except (OSError, ValueError, KeyError):
        pass
    begin_worker()
    until = time.perf_counter() + 60
    while time.perf_counter() < until:
        if WORKER.exists():
            try:
                return at(json.loads(WORKER.read_text()), asked)
            except (ConnectionError, ValueError):
                pass
        time.sleep(0.05)
    return False, "no worker came up in 60 s", []


def begin_worker():
    WORKER.unlink(missing_ok=True)
    FOLDER.mkdir(parents=True, exist_ok=True)
    with open(FOLDER / "worker.txt", "w") as said:
        subprocess.Popen([sys.executable, os.path.abspath(__file__), "--worker"], stdout=said, stderr=said, stdin=subprocess.DEVNULL, creationflags=0x08000000)


def mcp_main():
    from mcp.server.fastmcp import FastMCP
    from mcp.server.fastmcp import Image as Picture

    load()  # (Before the server reads its input: numpy's libraries wait for ever on Windows while a thread sits at that pipe.)
    app = FastMCP("live", instructions=(
        "The running game (GTA VI under larp) played and watched in real time, in your own runs, by a dev build alone (probes\\Build.ps1 -Dev): live_start with its exe, "
        "or live_join a run of yours started with Run.ps1 -Live or Run-Bench.ps1 -Live; then live_run with Python code that gets `g` "
        "(probes/live.py class Game, probes/livetools.py). g.help() lists it all. It finds and pins faults "
        "by itself: g.patrol() hunts places and hours and keeps what its monitors see, g.check(fault) goes "
        "back to one and measures it, g.film(4) films every present bit for bit and tells where and when it flickers, g.pin(fault) names the program that makes it, g.source(hash) gives a program's code as HLSL, g.shader(hash, file) puts it changed in its place while the game runs, "
        "g.ab(a, b, meter) compares two switches with the noise, g.perf()/g.cpu()/g.card()/g.memory() say where time and memory go, "
        "g.errors() the log's faults. Code loops at the game's own rate over g.each(), steers with g.pad/g.drive/g.walk, does "
        "things in the world with g.do('tp x y; car banshee; time 22:00; cam ...') and shows pictures (g.see, g.strip, g.burst, "
        "g.heat, g.zoom, g.when). A run of live_start is held between calls, one joined never is. Read docs/topics/live.md first. End "
        "with live_stop as soon as you are done: the run holds the PC's build lock. Never join or end another session's run."))
    last = [""]  # The run of this session: the last one started or joined.

    def mine(tag):
        if not (tag or last[0]):
            raise RuntimeError(f"which run? live_start or live_join one first{others('')}")
        return tag or last[0]

    def answer(text, shown):
        out = [text]
        for path, words in shown:
            picture = io.BytesIO()
            Image.open(path).save(picture, "JPEG", quality=92)
            out += [f"{path.name}: {words}", Picture(data=picture.getvalue(), format="jpeg")]
        return out

    @app.tool()
    def live_start(tag: str, exe: str = "", worktree: str = "", minutes: float = 20, data_base: str = "", env: str = "", tp: str = "") -> str:
        """Starts the game (waits its turn for the build lock) and returns once it is in play; after 4 minutes of waiting it says so
        and the start goes on: live_join. tag: your line's, as for any run (c3x1). exe: your build
        (Work\\target-c3x\\quick\\larp.exe of Build.ps1 -Dev, or \\devrel\\ of -Dev -Full; no release build has the line), with main since 2026-12-28 merged in. worktree: your worktree's folder, for its
        Run.ps1 and replacement shaders. env: 'A=1;B=2'. tp: 'x,y[,z[,heading]]'."""
        said = start(tag, exe, minutes, data_base, env, tp, worktree, patience=240)
        if ours(tag):
            last[0] = tag
        return said

    @app.tool()
    def live_join(tag: str) -> str:
        """Waits (4 minutes at most) until your run `tag` is in play: one live_start still waits for, or one of your own started with
        Run.ps1 -Live or Run-Bench.ps1 -Live. The latter is only watched and played, never held."""
        said = in_play(tag, patience=240)
        if said.startswith("in play"):
            last[0] = tag
        return said

    @app.tool(structured_output=False)
    def live_run(code: str, tag: str = "", hold: bool | None = None, seconds: float = 100) -> list:
        """Runs Python code beside the game: `g` (Game; g.help() lists what it can do, g.help("pin") one of it), np, math, time, live
        (livetools). What it prints and the pictures it shows come back. Long jobs (g.patrol, g.pin, g.sweep, g.recheck) work some
        80 s and go on when called again.
        tag: the run, by default the one started or joined last; 'play': a dev build on the user's own data (its add-on Live line on), only
        when the user asks. hold: the world stands still afterwards; by default in a run of live_start only."""
        _, text, shown = play(code, mine(tag), hold, seconds)
        return answer(text, shown)

    @app.tool(structured_output=False)
    def live_film(code: str = "films()") -> list:
        """Looks at films saved (g.film, and one with every fault kept), frame by frame, with no game running and no lock: Python
        code that gets Film(name), films(), show(picture) and np. `films()` lists them; `Film("x").tell(watch=True)`: where and when it flickers,
        with the worst moment step by step; `.look(frame)`, `.sheet(first, n)`, `.trace(part)`, `.flicker()`, `.pictures(first, n, part)`,
        `.watch(fps)` (a video for people), `.beside(other)`. docs/topics/live.md "Films"."""
        _, text, shown = over_films(code)
        return answer(text, shown)

    @app.tool()
    def live_stop(tag: str = "") -> str:
        """Ends the game and lets the build lock go. tag: the run, by default the one started or joined last."""
        try:
            return stop(mine(tag))
        except Gone as e:
            return str(e)

    app.run()


def main(argv):
    if not argv or argv[0] in ("-h", "--help"):
        print(__doc__)
        return 0
    if argv[0] == "--mcp":
        mcp_main()
        return 0
    if argv[0] == "--worker":
        worker()
        return 0
    what, rest = argv[0], argv[1:]

    def option(name, default):
        if name in rest:
            i = rest.index(name)
            value = rest[i + 1]
            del rest[i:i + 2]
            return type(default)(value)
        return default

    def flag(name):
        there = name in rest
        if there:
            rest.remove(name)
        return there

    tag = "play" if flag("--play") else option("--tag", "live")
    try:
        if what == "start":
            said = start(tag, option("--exe", ""), option("--minutes", 20.0), option("--data-base", ""), option("--env", ""), option("--tp", ""), option("--worktree", ""))
            print(said)
            return 0 if said.startswith("in play") else 1
        if what == "wait":
            said = in_play(rest[0] if rest else tag)
            print(said)
            return 0 if said.startswith("in play") else 1
        if what == "run":
            most, hold = option("--most", 100.0), False if flag("--free") else None
            code = open(rest[0], encoding="utf-8").read() if os.path.isfile(rest[0]) else rest[0]
            fine, text, shown = have_run(code=code, tag=tag, hold=hold, most=most)
            print(text, end="")
            for path, words in shown:
                print(f"PICTURE {path}  {words}")
            return 0 if fine else 1
        if what == "film":
            fine, text, shown = over_films(rest[1] if len(rest) > 1 and not rest[0] else f"film = Film({rest[0]!r})\n{rest[1] if len(rest) > 1 else 'film.tell(watch=True)'}" if rest else "films()")
            print(text, end="")
            for path, words in shown:
                print(f"PICTURE {path}  {words}")
            return 0 if fine else 1
        if what == "do":
            fine, text, _ = have_run(code=f"g.do({rest[0]!r})", tag=tag, hold=False, most=100.0)
            print(text, end="")
            return 0 if fine else 1
        if what == "state":
            fine, text, _ = have_run(code="g.state(); g.about", tag=tag, hold=False, most=10.0)
            print(text, end="")
            return 0 if fine else 1
        if what == "stop":
            print(stop(tag))
            return 0
    except (Gone, RuntimeError) as e:
        print(e)
        return 1
    print(f"no {what}: start, wait, run, do, state, stop, film, --mcp")
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
