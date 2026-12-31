"""C3LIVE: films of the running game, frame by frame (docs/topics/live.md "Films").

The host writes every present into the film, whole or a part of it pixel for pixel, and waits rather than leave one out. A film is
a folder (Work\\live\\films\\<name>): `film.mkv` bit for bit, `frames.csv` with each present's figures (camera, times, what the
monitors measured), `film.json`, and once it is opened later `watch.mp4` for people: slowed down, with where it flickers beside it. It is
looked at with or without the game: `g.film(4)` returns one, `live.py film <name>` and the MCP tool `live_film` open one later.
"""
import collections
import csv
import itertools
import json
import math
import shutil
import subprocess
import time
from pathlib import Path

from roots import ROOT

FILMS = ROOT / "Work" / "live" / "films"
FAULTS = ROOT / "Work" / "live" / "faults"  # (A fault kept has its film in its folder.)
WIDEST = 1560  # Of a picture shown.
KEPT = 1_500_000_000  # Bytes of a film held decoded.

np = cv2 = Image = ImageDraw = None


def load():
    global np, cv2, Image, ImageDraw
    if np is None:
        import cv2
        import numpy as np
        from PIL import Image, ImageDraw
        cv2.setNumThreads(4)  # (Beside a running game.)


class Shows:
    """Pictures for whoever asked."""

    now = None  # The one a film opened by its name shows its pictures to.

    def __init__(self, out):
        load()
        self.shown, self.out = [], Path(out)
        Shows.now = self
        self.out.mkdir(parents=True, exist_ok=True)

    def show(self, image, words=""):
        """Puts a picture (array or Image) before whoever asked."""
        if isinstance(image, np.ndarray):
            image = Image.fromarray(image.astype(np.uint8))
        if image.width > WIDEST:
            image = image.resize((WIDEST, round(image.height * WIDEST / image.width)), Image.LANCZOS)
        path = self.out / f"{time.strftime('%H%M%S')}-{len(self.shown):02}.png"
        image.save(path)
        self.shown.append((path, words))
        return path


class Writer:
    """A video file written picture by picture (RGB): bit for bit, or small for people."""

    def __init__(self, file, size, fps, exact=True):
        w, h = size
        self.ffmpeg = shutil.which("ffmpeg")
        if self.ffmpeg:
            how = (["-c:v", "libx264rgb", "-preset", "ultrafast", "-qp", "0", "-g", "12", "-pix_fmt", "rgb24"] if exact else
                   ["-vf", "pad=ceil(iw/2)*2:ceil(ih/2)*2", "-c:v", "libx264", "-preset", "veryfast", "-crf", "14", "-g", "12", "-pix_fmt", "yuv420p", "-movflags", "+faststart"])
            self.to = subprocess.Popen([self.ffmpeg, "-v", "error", "-y", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", f"{w}x{h}", "-r", f"{fps:.3f}", "-i", "-",
                                        "-threads", "6", *how, str(file)], stdin=subprocess.PIPE, stderr=subprocess.PIPE)
        else:
            self.to = cv2.VideoWriter(str(file), cv2.CAP_FFMPEG, cv2.VideoWriter_fourcc(*("FFV1" if exact else "mp4v")), fps, (w, h))
            if not self.to.isOpened():
                raise RuntimeError(f"no encoder for {file} (ffmpeg is not on the path)")

    def write(self, picture):
        if not self.ffmpeg:
            return self.to.write(np.ascontiguousarray(picture[..., ::-1]))
        try:
            self.to.stdin.write(np.ascontiguousarray(picture).tobytes())
        except OSError:
            raise RuntimeError(f"ffmpeg: {self.to.stderr.read().decode(errors='replace')[:400]}") from None

    def close(self):
        if not self.ffmpeg:
            return self.to.release()
        _, said = self.to.communicate()
        if self.to.returncode:
            raise RuntimeError(f"ffmpeg: {said.decode(errors='replace')[:400]}")


def gray(pictures):
    return pictures.astype(np.float32) @ np.array([0.2126, 0.7152, 0.0722], np.float32)


def unrest(f, moving):
    """What each picture has that neither the one before nor the change towards it explains: for each from the third on, its map
    (abs(a - 2b + c) for a still camera). `moving`: carried along by the motion found between them, places without one left out."""
    if not moving:
        for i in range(2, len(f)):
            yield np.abs(f[i] - 2 * f[i - 1] + f[i - 2])
        return
    flow = cv2.DISOpticalFlow_create(cv2.DISOPTICAL_FLOW_PRESET_FAST)
    h, w = f[0].shape
    grid = np.stack(np.meshgrid(np.arange(w, dtype=np.float32), np.arange(h, dtype=np.float32)), -1)
    # (The motion of a large picture is found at half its size: a quarter of the work, beside a game that fills the processor.)
    half = w > 900
    small = [cv2.resize(i, (w // 2, h // 2), interpolation=cv2.INTER_AREA).astype(np.uint8) if half else i.astype(np.uint8) for i in f]
    def motion(a, b):
        m = flow.calc(a, b, None)
        return cv2.resize(m, (w, h), interpolation=cv2.INTER_LINEAR) * np.array([w / (w // 2), h / (h // 2)], np.float32) if half else m
    last = None
    for a, b, sa, sb in zip(f, f[1:], small, small[1:]):
        back, forth = motion(sb, sa), motion(sa, sb)
        at = grid + back
        agree = np.linalg.norm(back + cv2.remap(forth, at, None, cv2.INTER_LINEAR), axis=-1) < 1.0
        inside = (at[..., 0] > 1) & (at[..., 1] > 1) & (at[..., 0] < w - 2) & (at[..., 1] < h - 2)
        diff = b - cv2.remap(a, at, None, cv2.INTER_LINEAR)
        if last is not None:
            yield np.where(agree & inside, np.abs(diff - cv2.remap(last, at, None, cv2.INTER_LINEAR)), 0)
        last = diff


def tiles_of(m, side):
    h, w = m.shape
    return cv2.resize(m[:max(1, h // side) * side, :max(1, w // side) * side], (max(1, w // side), max(1, h // side)), interpolation=cv2.INTER_AREA)


def coloured(m, base):
    """A map of unrest over a dark picture: red 20, yellow 40 and more."""
    base = base * 0.35
    return np.stack([np.maximum(base, np.clip(m * 12.75, 0, 255)), np.maximum(base, np.clip(m * 12.75 - 255, 0, 255)), base], -1).astype(np.uint8)


def named(image, text):
    """A picture with a line of words over its top."""
    image = image if isinstance(image, Image.Image) else Image.fromarray(np.ascontiguousarray(image).astype(np.uint8))
    draw = ImageDraw.Draw(image)
    draw.rectangle([0, 0, 6 * len(text) + 6, 13], fill=(0, 0, 0))
    draw.text((3, 1), text, fill=(255, 255, 0))
    return image


def grid_of(cells, across):
    w, h = cells[0].size
    whole = Image.new("RGB", (w * min(across, len(cells)), h * -(-len(cells) // across)))
    for i, cell in enumerate(cells):
        whole.paste(cell, (i % across * w, i // across * h))
    return whole


def folder_of(name):
    """Where a film is: a film's name, a fault's, or a folder."""
    for at in (FILMS / name, FAULTS / name, Path(name)):
        if (at / "film.json").exists():
            return at
    raise RuntimeError(f"no film {name}; there are: {', '.join(films()) or 'none'}")


def films():
    """The films saved, by name."""
    return {p.parent.name: json.loads(p.read_text()) for at in (FILMS, FAULTS) for p in sorted(at.glob("*/film.json"))}


def save(folder, pictures, rows, about):
    """Makes a film of pictures one after another (any iterable of RGB arrays) and of their rows ({name: values})."""
    load()
    folder = Path(folder)
    folder.mkdir(parents=True, exist_ok=True)
    ms = [v for v in rows.get("ms", [])[1:] if v == v and v > 0]
    fps = min(240.0, max(1.0, 1000 / float(np.median(ms)))) if ms else 60.0
    to, n, size = None, 0, None
    for picture in pictures:
        if to is None:
            size = [picture.shape[1], picture.shape[0]]
            to = Writer(folder / "film.mkv", size, fps)
        to.write(picture)
        n += 1
    if to is None:
        raise RuntimeError("a film without a picture")
    to.close()
    with open(folder / "frames.csv", "w", newline="") as file:
        out = csv.writer(file)
        out.writerow(["frame", *rows])
        out.writerows([i, *(f"{v:.10g}" for v in one)] for i, one in enumerate(zip(*rows.values())))
    (folder / "film.json").write_text(json.dumps({"name": folder.name, "frames": n, "size": size, "fps": round(fps, 2), **about}, indent=1))
    return folder


class Film:
    """A film saved. Frames count from 0; `film.rows["ms"]` and the like have a value for each."""

    def __init__(self, name, shows=None):
        load()
        self.folder = folder_of(name)
        self.about = json.loads((self.folder / "film.json").read_text())
        self.name = self.about["name"]
        self.show = (shows or Shows.now or Shows(ROOT / "Work" / "live" / "seen")).show
        with open(self.folder / "frames.csv", newline="") as file:
            head, *lines = csv.reader(file)
        self.rows = {k: np.array([float(l[i]) for l in lines]) for i, k in enumerate(head)}
        self._all, self._flicker = None, {}

    def __len__(self):
        return self.about["frames"]

    def __repr__(self):
        a = self.about
        ms = self.rows["ms"][1:]
        gone = f", {a['missed']} presents MISSED" if a.get("missed") else ""
        gone += f", {len(self.others)} OF ANOTHER SIZE (film.others)" if self.others else ""
        return (f"film {self.name}: {a['frames']} frames in {np.nansum(ms) / 1000:.2f} s ({np.nanmean(ms):.1f} ms a frame{gone}), {a['size'][0]} x {a['size'][1]}"
                f"{' of part ' + ' '.join(f'{v:.2f}' for v in a['part']) if a.get('part') else ''}, camera {'moving' if self.moving else 'still'}"
                f"{'; ' + a['words'] if a.get('words') else ''}; {self.folder}")

    @property
    def moving(self):
        """Whether the camera moves in it."""
        cam = [self.rows[k] for k in ("cam_x", "cam_y", "cam_z", "cam_yaw", "cam_pitch") if k in self.rows]
        return bool(cam) and any(np.nanmax(np.abs(np.diff(c)), initial=0) > 2e-3 for c in cam)

    # ---- Its pictures ----

    def pictures(self, first=0, n=None, part=None):
        """Frames as an array (n, rows, columns, RGB), bit for bit. `part` (left, top, right, bottom, 0 to 1 of the film)."""
        last = len(self) if n is None else min(len(self), first + n)
        w, h = self.about["size"]
        if self._all is not None:
            out = self._all[first:last]
        else:
            whole = len(self) * w * h * 3 <= KEPT
            a, b = (0, len(self)) if whole else (first, last)
            video = cv2.VideoCapture(str(self.folder / "film.mkv"), cv2.CAP_FFMPEG)
            out = np.empty((b - a, h, w, 3), np.uint8)
            try:
                for _ in range(a):
                    video.grab()
                for i in range(b - a):
                    ok, picture = video.read()
                    if not ok:
                        raise RuntimeError(f"{self.name}: frame {a + i} of {len(self)} cannot be read")
                    out[i] = picture[..., ::-1]
            finally:
                video.release()
            if whole:
                self._all, out = out, out[first:last]
        if part:
            x0, y0, x1, y1 = self._pixels(part)
            out = out[:, y0:y1, x0:x1]
        return out

    def __getitem__(self, i):
        """One frame."""
        return self.pictures(i % len(self), 1)[0]

    @property
    def others(self):
        """C3HUNT: the frames of another size than the film's (a frame reset): {frame: (width, height, file)}, the file bit for bit. In the
        film itself they are drawn to its size, so what they flicker is the change's own."""
        return {int(i): (w, h, self.folder / f"frame-{i}-{w}x{h}.png") for i, (w, h) in self.about.get("others", {}).items()}

    def _pixels(self, part):
        w, h = self.about["size"]
        x0, y0 = min(int(part[0] * w), w - 2), min(int(part[1] * h), h - 2)
        return max(0, x0), max(0, y0), min(w, max(x0 + 2, math.ceil(part[2] * w))), min(h, max(y0 + 2, math.ceil(part[3] * h)))

    def _words(self, i, more=""):
        at = (self.rows["at_us"][i] - self.rows["at_us"][0]) / 1e6
        return f"frame {i}  {at:.3f} s  #{self.rows['number'][i]:.0f}  {self.rows['ms'][i]:.1f} ms{more}"

    # ---- What is wrong in it ----

    def flashes(self, part=None, step=32, percent=1.0):
        """One-frame brightness excursions in the source picture. Count pixels at least `step` grey levels above or below
        BOTH neighbours. Returns candidates largest first, their present numbers and the number of triples checked or skipped
        across gaps. Use a fixed camera. Motion can make a candidate. The first and last frame cannot be checked."""
        if not (0 < step <= 255 and 0 <= percent <= 100):
            raise ValueError("step must be in (0,255], percent in [0,100]")
        numbers = self.rows["number"]
        if len(numbers) != len(self) or len(self.rows["ms"]) != len(self):
            raise ValueError("film and present counts differ")
        # A long film can exceed the decode cache. Keep one decoder and three grey frames.
        video = None
        if self._all is None:
            video = cv2.VideoCapture(str(self.folder / "film.mkv"), cv2.CAP_FFMPEG)
        before = middle = None
        events, skipped = [], 0
        others = self.others
        try:
            for i in range(len(self)):
                if video is None:
                    rgb = self._all[i]
                else:
                    ok, bgr = video.read()
                    if not ok:
                        raise RuntimeError(f"{self.name}: frame {i} of {len(self)} cannot be read")
                    rgb = bgr[..., ::-1]
                if part:
                    x0, y0, x1, y1 = self._pixels(part)
                    rgb = rgb[y0:y1, x0:x1]
                after = gray(rgb)
                if i >= 2:
                    j = i - 1
                    if numbers[j] - numbers[j-1] != 1 or numbers[i] - numbers[j] != 1:
                        skipped += 1
                    else:
                        up = float((middle - np.maximum(before, after) >= step).mean() * 100)
                        down = float((np.minimum(before, after) - middle >= step).mean() * 100)
                        if up + down >= percent and up + down > 0:
                            events.append(dict(frame=j, present=int(numbers[j]), ms=round(float(self.rows["ms"][j]), 3),
                                               bright=round(up, 4), dark=round(down, 4), area=round(up + down, 4),
                                               resized=any(k in others for k in (j-1, j, i))))
                before, middle = middle, after
        finally:
            if video is not None:
                video.release()
        return dict(checked=max(len(self) - 2, 0) - skipped, skipped=skipped,
                    events=sorted(events, key=lambda e: -e["area"]))

    def flicker(self, part=None, moving=None):
        """How restless each frame is against the two before it (`film.flicker()`): "mean" and "most" (its worst tile) for each frame, "worst": the worst
        frames as (frame, figure, u, v), "places": where it flickers most over the whole film (figure, u, v), "period": after how
        many frames the worst place repeats, if it does. `moving`: beside the motion (by default: if the camera moves)."""
        moving = self.moving if moving is None else moving
        key = (tuple(part) if part else None, moving)
        if key in self._flicker:
            return self._flicker[key]
        f = gray(self.pictures(part=part))
        h, w = f[0].shape
        side = max(4, w // 80)
        mean, most, where, total = np.zeros(len(f)), np.zeros(len(f)), [(0.0, 0.0)] * len(f), None
        a, b, c, d = part or (0, 0, 1, 1)
        spot = lambda i, tiles: (round(a + (int(i) % tiles.shape[1] + 0.5) * side / w * (c - a), 3), round(b + (int(i) // tiles.shape[1] + 0.5) * side / h * (d - b), 3))
        for i, m in enumerate(unrest(f, moving), 2):
            tiles = tiles_of(m, side)
            mean[i], most[i], where[i] = m.mean(), tiles.max(), spot(tiles.argmax(), tiles)
            total = m if total is None else total + m
        out = {"mean": mean.round(3), "most": most.round(2), "where": where, "worst": [], "places": [], "period": None}
        if total is not None:
            for i in np.argsort(most)[::-1]:
                if len(out["worst"]) == 6 or most[i] <= 0:
                    break
                if all(abs(i - o[0]) > 2 for o in out["worst"]):
                    out["worst"].append((int(i), round(float(most[i]), 2), *where[i]))
            tiles = tiles_of(total / max(1, len(f) - 2), side)
            for i in np.argsort(tiles, axis=None)[::-1][:6]:
                out["places"].append((round(float(tiles.flat[i]), 2), *spot(i, tiles)))
            j = int(tiles.argmax())
            y, x = j // tiles.shape[1] * side, j % tiles.shape[1] * side
            out["period"] = self.period(f[:, y:y + side, x:x + side].mean((1, 2)))
        self._flicker[key] = out
        return out

    @staticmethod
    def period(light):
        """After how many frames a row of figures repeats; None: it does not."""
        x = np.asarray(light, float)
        x = np.diff(x)
        if len(x) < 8 or x.std() < 0.05:
            return None
        x = x - x.mean()
        like = [float((x[k:] * x[:-k]).mean() / x.var()) for k in range(1, len(x) // 2)]
        best = max(like)
        # (The first that is nearly as good: its multiples are as well.)
        return next(k + 1 for k, v in enumerate(like) if v > best - 0.1) if best > 0.5 else None

    def look(self, frame=None, part=None, n=5, times=8):
        """A moment step by step: `n` frames round `frame` (by default the worst one) and under each what changed to it, `times`
        as strong; round the worst place, or `part`. A sheet."""
        if frame is None or part is None:
            f = self.flicker()
            if frame is None:
                frame = f["worst"][0][0] if f["worst"] else len(self) // 2
            if part is None:
                u, v = f["where"][frame]
                part = (max(0, u - 0.1), max(0, v - 0.12), min(1, u + 0.1), min(1, v + 0.12))
        first = min(max(1, frame - n // 2), max(1, len(self) - n))
        got = self.pictures(first - 1, n + 1, part)
        wide = WIDEST // n
        def cell(picture, text):
            image = Image.fromarray(np.ascontiguousarray(picture))
            return named(image.resize((wide, max(1, round(image.height * wide / image.width))), Image.NEAREST if image.width < wide else Image.LANCZOS), text)
        top = [cell(p, f"{first + i}{'  <-' if first + i == frame else ''}  {self.rows['ms'][first + i]:.1f} ms") for i, p in enumerate(got[1:])]
        under = [cell(np.clip(128 + (b.astype(np.int16) - a) * times, 0, 255).astype(np.uint8), f"change x{times}: {np.abs(b.astype(np.int16) - a).mean():.2f}") for a, b in zip(got, got[1:])]
        return self.show(grid_of(top + under, n), f"{self.name}: frames {first} to {first + n - 1}, part {' '.join(f'{v:.2f}' for v in part)}")

    def sheet(self, first=0, n=12, part=None, across=4, step=1):
        """Frames one after another (or each `step`-th) beside each other."""
        cells = []
        for i in range(first, min(len(self), first + n * step), step):
            image = Image.fromarray(np.ascontiguousarray(self.pictures(i, 1, part)[0]))
            wide = WIDEST // across
            cells.append(named(image.resize((wide, round(image.height * wide / image.width)), Image.LANCZOS if image.width > wide else Image.NEAREST), self._words(i)))
        return self.show(grid_of(cells, across), f"{self.name}: frames {first} to {first + (len(cells) - 1) * step}")

    def trace(self, part, show=True):
        """The mean light of a part in each frame, drawn as a line; with after how many frames it repeats. The figures."""
        light = gray(self.pictures(part=part)).mean((1, 2))
        if show:
            image = Image.fromarray(plot(light, 1500, 200))
            again = self.period(light)
            self.show(named(image, f"{self.name}: light of {' '.join(f'{v:.2f}' for v in part)}: {light.min():.1f} to {light.max():.1f}, {f'repeats after {again} frames' if again else 'no period'}"), "light by frame")
        return light

    # ---- For people ----

    def watch(self, fps=10, part=None, marked=True, file=None):
        """Makes `watch.mp4`: `fps` frames a second (0: the speed it was played at), each frame with its number, time and flicker, the
        line of flicker under it, and beside it where it flickers (`marked`). The file."""
        f = self.flicker(part)
        moving = self.moving
        got = self.pictures(part=part)
        maps = unrest(gray(got), moving) if marked else None
        # A small part is made larger, whole pixels.
        times = max(1, min(6, 960 // got.shape[2]))
        w, h = got.shape[2] * times, got.shape[1] * times
        beside, under = marked and w / h < 1.4, marked and w / h >= 1.4
        size = (w * (2 if beside else 1), h * (2 if under else 1) + 46)
        line = plot(f["most"], size[0], 30)
        real = not fps
        ticks = np.maximum(1, np.round(np.nan_to_num(self.rows["ms"]) * 60 / 1000)).astype(int) if real else np.ones(len(self), int)
        file = Path(file) if file else self.folder / "watch.mp4"
        to = Writer(file, size, 60 if real else fps, exact=False)
        try:
            for i, picture in enumerate(got):
                whole = np.zeros((size[1], size[0], 3), np.uint8)
                big = lambda p: np.repeat(np.repeat(p, times, 0), times, 1)
                whole[:h, :w] = big(picture)
                if marked:
                    m = coloured(next(maps, 0) if i >= 2 else np.zeros(picture.shape[:2]), gray(picture))
                    whole[h if under else 0:, w if beside else 0:][:h, :w] = big(m)
                whole[size[1] - 30:] = line
                x = min(size[0] - 1, int(i * size[0] / max(1, len(got) - 1)))
                whole[size[1] - 30:, max(0, x - 1):x + 1] = (255, 255, 255)
                image = Image.fromarray(whole)
                u, v = f["where"][i]
                ImageDraw.Draw(image).text((4, size[1] - 45), self._words(i, f"  flicker {f['mean'][i]:.2f}, worst {f['most'][i]:.0f} at {u:.2f} {v:.2f}"), fill=(255, 255, 0))
                for _ in range(ticks[i]):
                    to.write(np.asarray(image))
        finally:
            to.close()
        return file

    def beside(self, other, fps=10, part=None, file=None):
        """This film and another beside each other in one `watch.mp4`-like file, frame by frame, each with its name and flicker."""
        other = other if isinstance(other, Film) else Film(other)
        both = [(film, film.pictures(part=part), film.flicker(part)) for film in (self, other)]
        h, w = both[0][1].shape[1:3]
        if both[1][1].shape[1:3] != (h, w):
            raise RuntimeError(f"films of two sizes: {both[0][1].shape[1:3]} and {both[1][1].shape[1:3]}")
        times = max(1, min(6, 960 // w))
        file = Path(file) if file else self.folder / f"beside-{other.name}.mp4"
        to = Writer(file, (w * times * 2 + 4, h * times), fps, exact=False)
        try:
            for i in range(min(len(self), len(other))):
                cells = [np.asarray(named(np.repeat(np.repeat(p[i], times, 0), times, 1), f"{film.name}  {i}  flicker {f['mean'][i]:.2f}")) for film, p, f in both]
                to.write(np.concatenate([cells[0], np.zeros((h * times, 4, 3), np.uint8), cells[1]], 1))
        finally:
            to.close()
        return file

    def tell(self, watch=False):
        """What is in it, in words, with the worst moment step by step. `watch`: makes `watch.mp4` too (some seconds)."""
        f = self.flicker()
        print(self)
        print(f"flicker: mean {f['mean'][2:].mean() if len(self) > 2 else 0:.3f}; worst frames (frame, figure, u, v): {f['worst']}; most restless places (figure, u, v): {f['places'][:3]}"
              + (f"; the first of them repeats after {f['period']} frames" if f["period"] else ""))
        self.look()
        if watch:
            print(f"for people: {self.watch()}")
        return self


def plot(values, w, h):
    """A row of figures as a line in a picture."""
    v = np.nan_to_num(np.asarray(values, float))
    lo, hi = float(v.min()), float(v.max())
    out = np.full((h, w, 3), 24, np.uint8)
    x = np.linspace(0, w - 1, len(v))
    y = (h - 3) - (v - lo) / max(hi - lo, 1e-6) * (h - 6)
    cv2.polylines(out, [np.stack([x, y], -1).round().astype(np.int32)], False, (90, 220, 120), 1, cv2.LINE_AA)
    return out


class Films:
    """What `g` makes films with."""

    def film(self, seconds=4.0, name="", part=None, width=0, hud=False, during=None, words="", tell=True, *, minimum=False):
        """Films every present of the next seconds, none left out, the world as it is (held or going); needs a dev build. Without `part` the
        whole picture, `width` wide (1280; up to 2560); with `part` (left, top, right, bottom, 0 to 1) that part pixel for pixel. `during`: a function that plays meanwhile
        (`lambda: g.drive((x, y))`). By default the film ends with the function. To keep recording for at least four seconds through a reset,
        use `film(4, during=lambda: g.setting("upscaler", "dlss"), minimum=True)`. Pictures of another size are listed in `film.others`.
        The Film: its flicker frame by frame, `look()`, `watch()`."""
        load()
        if shutil.disk_usage(ROOT).free < 24e9:
            raise RuntimeError("less than 24 GB free: no film")
        a, b, c, d = part or (0, 0, 1, 1)
        name = name or f"{self.tag}-{time.strftime('%H%M%S')}"
        folder = FILMS / name
        folder.mkdir(parents=True, exist_ok=True)
        raw = folder / "film.raw"
        self._dev(f"film start 20000 {width or (0 if part else 1280)} {a} {b} {c} {d} {'hud' if hud else 'bare'} {raw}")
        try:
            began = time.perf_counter()
            if during:
                during()
            # C3HUNT: a setting can return before the reset it triggers.
            if not during or minimum:
                while time.perf_counter() - began < seconds and self._film_at()["on"]:
                    time.sleep(min(0.1, max(0.0, seconds - (time.perf_counter() - began))))
        finally:
            at = self._film_at("film off")
        if at.get("error"):
            print(f"the film ended early: {at['error']}")
        index = [[int(v) for v in line.split()] for line in raw.with_suffix(".idx").read_text().splitlines()]
        n = len(index)
        if not n:
            raise RuntimeError(f"no picture came: {at}")
        # C3HUNT: each picture's own size; the film's is the one most have.
        sizes = [tuple(i[2:4]) or (int(at["w"]), int(at["h"])) for i in index]
        w, h = collections.Counter(sizes).most_common(1)[0][0]
        others = {i: size for i, size in enumerate(sizes) if size != (w, h)}
        starts = [0, *itertools.accumulate(a * b * 3 for a, b in sizes)]
        got = np.memmap(raw, np.uint8, "r")
        one = lambda i: got[starts[i]:starts[i + 1]].reshape(sizes[i][1], sizes[i][0], 3)
        here = None
        try:
            for i, (a, b) in others.items():
                Image.fromarray(np.array(one(i))).save(folder / f"frame-{i}-{a}x{b}.png")
            every = (cv2.resize(one(i), (w, h), interpolation=cv2.INTER_AREA) if i in others else one(i) for i in range(n))
            if n * w * h * 3 < KEPT // 2:
                here = np.empty((n, h, w, 3), np.uint8)
                for i, picture in enumerate(every):
                    here[i] = picture
            save(folder, every if here is None else here, self._rows_of([i[0] for i in index]), self._about(part, words)
                 | {"missed": index[-1][0] - index[0][0] + 1 - n} | ({"others": others} if others else {}))
        finally:
            got._mmap.close()
            raw.unlink(missing_ok=True)
            raw.with_suffix(".idx").unlink(missing_ok=True)
        film = Film(name, self)
        film._all = here
        return film.tell() if tell else film

    def _film_at(self, request="film"):
        words = self._dev(request)[0].split(None, 14)
        at = dict(zip(words[:12:2], (int(v) for v in words[1:12:2])))
        return at | ({"error": " ".join(words[13:])} if len(words) > 13 else {})

    def film_past(self, seconds=4.0, name="", words="", tell=True, until_us=None, folder=None):
        """Films what was just seen: the feed's pictures of the last seconds (some 10 s at 640 wide are kept), in any build."""
        load()
        got, last = [], None
        end = until_us or int(self._now())
        for s in self.past(seconds, 2000, end):
            if s.picture is not None and (last is None or s.picture.shape == last.picture.shape):
                got.append(s)
                last = s
        if not got:
            raise RuntimeError("no pictures of that time are kept")
        folder = Path(folder) if folder else FILMS / (name or f"{self.tag}-{time.strftime('%H%M%S')}-past")
        numbers = [s.number for s in got]
        save(folder, (s.picture for s in got), self._rows_of(numbers), self._about(None, words) | {"missed": numbers[-1] - numbers[0] + 1 - len(numbers)})
        film = Film(folder, self)
        return film.tell() if tell else film

    def film_ab(self, a, b, seconds=2.0, part=None, name="", settle=0.6):
        """The same view filmed under two switches (`g.switch` words), and both beside each other in one video. The two Films."""
        out, name = [], name or f"{self.tag}-{time.strftime('%H%M%S')}"
        for which, text in (("a", a), ("b", b)):
            undo = self.switch(text)
            try:
                time.sleep(settle)
                out.append(self.film(seconds, f"{name}-{which}", part, words=text, tell=False))
            finally:
                undo()
        for film in out:
            print(f"{film.about['words']}: flicker {film.flicker()['mean'][2:].mean():.3f}; {film}")
        print(f"beside each other: {out[0].beside(out[1])}")
        return tuple(out)

    def films(self):
        """The films saved, a line each; `live.Film(name)` opens one."""
        return listed()

    def _rows_of(self, numbers):
        log = self.log(numbers[0] - 1)
        at = {int(n): i for i, n in enumerate(log["number"])}
        order = [at.get(n, -1) for n in numbers]
        return {k: [float(n) for n in numbers] if k == "number" else [float(v[i]) if i >= 0 else math.nan for i in order] for k, v in log.items()}

    def _about(self, part, words):
        s = self.state()
        return {"part": list(part) if part else None, "words": words, "run": self.tag, "when": time.strftime("%Y-%m-%d %H:%M"), "exe": self._exe(),
                "state": {k: v for k, v in s.cells.items() if v is not None} if s else {}}


def listed():
    rows = [f"{k}: {a['frames']} frames, {a['size'][0]} x {a['size'][1]}, {a.get('when', '')}, run {a.get('run', '')}{'; ' + a['words'] if a.get('words') else ''}" for k, a in films().items()]
    return "\n".join(rows) or "no films"
