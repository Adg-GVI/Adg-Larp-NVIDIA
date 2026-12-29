"""The live line's client against a stand-in of the game (C3LIVE): what hunts, keeps, pins and compares, with no game, no card and
no lock. The stand-in makes pictures of its own: a ramp, and what a few made-up programs draw on it.

  python probes\\test_live.py
"""
import contextlib
import io
import json
import socket
import sys
import tempfile
import threading
import time
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import live  # noqa: E402
import livefilm  # noqa: E402
import livetools  # noqa: E402

live.load()
np = live.np
W, H, MS = 320, 160, 5
# By hash: what it is, what it writes, and the milliseconds of card time it has in the view.
HOLE, GLOW, BUSY, FEEDS, ELSEWHERE = (f"{n:016x}" for n in (0xa1, 0xb2, 0xc3, 0xd4, 0xe5))
PROGRAMS = {HOLE: ("compute", 0), GLOW: ("pixel", 0), BUSY: ("compute", 0), FEEDS: ("compute", 1), ELSEWHERE: ("pixel", 0)}
BOX = (0.5, 0.25, 0.75, 0.5)
COLUMNS = ("number at_us ms making drawn light dark white broken change flicker flicker_most flicker_at dark_area step x y z heading "
           "cam_x cam_y cam_z cam_yaw cam_pitch cam_fov cam_roll clock weather_to slow speed in_car alive menu cutscene health own_cam wanted peds cars").split()

PROGRAM = '''cbuffer b : register(b0) { uint4 at; }
Texture2D<float4> one : register(t3, space1);
[WaveSize(32)] [numthreads(8, 8, 1)] void main(uint3 i : SV_DispatchThreadID) {
    RWTexture2D<float4> to = ResourceDescriptorHeap[at.x];
    Texture2D<float4> from = ResourceDescriptorHeap[NonUniformResourceIndex(at.y + i.x)];
    Buffer<uint> which = ResourceDescriptorHeap[at.z];
    Texture2D<float4> last = ResourceDescriptorHeap[which[i.y]];
    to[i.xy] = from[i.xy] * one[i.xy] + last[i.xy];
}'''


class Stand:
    """The game's side."""

    def __init__(self):
        self.began, self.out, self.left, self.asked, self.options, self.placed = time.perf_counter(), [], 0, [], {"water": "on"}, {}
        self.watched_from, self.at, self.cam, self.slow, self.weather = 0, (0.0, 0.0, 5.0), (0.0, 0.0, 6.0, 0.0, 0.0, 60.0), 1.0, 7
        self.changed, self.more, self.glides, self.forgot = 0, [], [], 0
        self.server = socket.create_server(("127.0.0.1", 0))
        threading.Thread(target=self.serve, daemon=True).start()

    def number(self):
        return int((time.perf_counter() - self.began) * 1000 / MS) + 1

    def picture(self, n):
        rng = np.random.default_rng(n)
        light = np.tile(np.linspace(60, 160, W), (H, 1)) + rng.integers(0, 2, (H, W))
        if GLOW not in self.out:
            light[100:140, 20:60] += 40
        if HOLE not in self.out and self.there():
            light[40:80, 160:240] = 1
        elif HOLE in self.placed:
            light[40:80, 160:240] = 120
        if self.options["water"] == "off":
            light[150:] = 200
        return np.repeat(light.astype(np.uint8)[..., None], 4, -1)

    def there(self):
        return abs(self.cam[3] - 90.0) < 5 and HOLE not in self.placed  # (The fault is seen in one direction alone.)

    def cells(self, n):
        dark = 6.25 if HOLE not in self.out and self.there() else 0.0
        values = dict(number=n, at_us=n * MS * 1000, ms=float(MS), making=0, drawn=n * 100, light=100.0, dark=dark, white=0.0, broken=0, change=0.1, flicker=0.1,
                      flicker_most=0.2, flicker_at=0, dark_area=dark, step=n, x=self.at[0], y=self.at[1], z=self.at[2], heading=0.0, cam_x=self.cam[0], cam_y=self.cam[1],
                      cam_z=self.cam[2], cam_yaw=self.cam[3], cam_pitch=self.cam[4], cam_fov=self.cam[5], cam_roll=0.0, clock=43200, weather_to=hex(self.weather),
                      slow=self.slow, speed=0.0, in_car=0, alive=1, menu=0, cutscene=0, health=100.0, own_cam=1, wanted=0, peds=0, cars=0)
        return " ".join(str(values[c]) for c in COLUMNS)

    def frames(self, numbers):
        text, blob = "", b""
        for n in numbers:
            text += f"{n} {n * MS * 1000} 0 {W} {H} {W} {H}\n{self.cells(n)}\n"
            blob += self.picture(n).tobytes()
        return text, blob

    def events(self):
        self_dark = HOLE not in self.out and self.there()
        n = self.number()
        # (Looking south there is a flash on every glide, looking north on the first alone.)
        glides = [f"{9 + i} flash {at + 5} {(at + 5) * MS * 1000} {(at + 6) * MS * 1000} 1 2.0 0.0 0.5 0.5 0.6 0.6 0 0 6 3" for i, (at, yaw) in enumerate(self.glides)
                  if i >= self.forgot and self.on and HOLE not in self.placed and (yaw == 180 or yaw == 0 and [y for _, y in self.glides[:i]].count(0) == 0)]
        return glides + [f"1 dark {n - 3} {(n - 3) * MS * 1000} {n * MS * 1000} 3 6.25 0.0 {' '.join(map(str, BOX))} 1 0 6 3" for _ in range(self_dark and self.on)]

    on, film = True, None

    def request(self, line):
        op, _, rest = line.partition(" ")
        self.asked.append(line)
        words = rest.split()
        if op == "state":
            n = self.number()
            return f"now_us {n * MS * 1000} picture_w {W} picture_h {H} state_age 5\n{self.cells(n)}", b""
        if op in ("next", "frame"):
            while self.number() <= int(words[0]):
                time.sleep(0.001)
            n = self.number()
            return (self.cells(n), b"") if op == "next" else self.frames([n])
        if op == "frames":
            a, b, most = int(words[0]) // (MS * 1000), int(words[1]) // (MS * 1000), int(words[2])
            all_ = range(max(1, a, b - 60), b + 1)
            return self.frames(all_ if len(all_) <= most else [all_[i * (len(all_) - 1) // (most - 1)] for i in range(most)])
        if op == "log":
            return "\n".join(self.cells(n) for n in range(int(words[0]) + 1, self.number() + 1)), b""
        if op == "still":
            pixels = self.picture(self.number())
            a, b, c, d = (float(v) for v in words[:4])
            pixels = pixels[int(b * H):max(int(b * H) + 1, int(d * H)), int(a * W):max(int(a * W) + 1, int(c * W))]
            return f"{self.number()} 0 0 {pixels.shape[1]} {pixels.shape[0]}", pixels.tobytes()
        if op == "do":
            for one in rest.split(" ", 1)[1].split(";"):
                w = one.split()
                if w[0] == "cam" and len(w) == 8:
                    self.glides.append((self.number(), round(self.cam[3]) % 360))
                if w[0] == "cam" and w[1] != "off":
                    self.cam = tuple(float(v) for v in w[1:7])
                elif w[0] == "tp":
                    self.at = (*(float(v) for v in w[1:3]), 5.0)
                elif w[0] == "slow":
                    self.slow = 1.0 if w[1] == "off" else float(w[1])
                elif w[0] == "weather":
                    self.weather = int(w[1], 16)
            return "", b""
        if op == "leave":
            took = int((time.perf_counter() - self.changed) * 1000 / MS) if self.out and self.out[0] != ELSEWHERE else 0
            self.out, self.changed = rest.replace(",", " ").split(), time.perf_counter()
            return str(took), b""
        if op == "put":
            if not words:
                return f"set {9 if self.placed else 0} refused 0", b""
            self.placed.pop(words[1], None) if words[2] == "off" else self.placed.update({words[1]: words[2]})
            return "", b""
        if op == "programs":
            return "\n".join(f"{stage} {h} 0 {stores} 0 1 8x8x1" for h, (stage, stores) in (PROGRAMS | dict.fromkeys(self.more, ("pixel", 0))).items()), b""
        if op == "card":
            work = [f"0 0.5 1 0.5 compute {HOLE}", f"0 1.25 2 0.7 draws: vertex {'f' * 16} + pixel {GLOW}", f"0 3.0 1 3.0 compute {BUSY}", f"0 0.1 1 0.1 compute {FEEDS}",
                    *(f"0 0.01 1 0.01 draws: pixel {h}" for h in self.more)]
            return "\n".join(["frames 10", "queue 0 4.85 0.4", *work]) if rest == "read" else "", b""
        if op == "watch":
            if "forget" in rest:
                self.forgot = len(self.glides)
            if "all off" in rest:
                self.on = False
            if "all on" in rest:
                self.on = True
            return "measured: areas=on\ntook_us: 900\nmasks: []\ndark on floor=2 times=1.5 plus=2 run=1\nflicker on floor=12 times=0 plus=0 run=8 (camera still)\nflash on floor=2 times=0 plus=0 run=1", b""
        if op == "events":
            return "\n".join(self.events()), b""
        if op == "event":
            n = self.number()
            text, blob = self.frames(range(n - 6, n))
            return f"{([e for e in self.events() if e.startswith(rest + ' ')] or ['1 dark %d 0 0 1 6.25 0 0.5 0.25 0.75 0.5 1 0 6 3' % (n - 3)])[0]}\n{text}", blob
        if op == "film":
            if words and words[0] == "start":
                self.film = (Path(rest.split(" ", 8)[8]), self.number() + 1)
            elif words and self.film:
                file, first = self.film
                numbers = range(first, self.number() + 1)
                # A light that goes on and off every third picture.
                pictures = [self.picture(n)[..., :3].copy() for n in numbers]
                for n, p in zip(numbers, pictures):
                    p[20:40, 200:240] = 230 if n % 3 == 0 else 60
                file.write_bytes(b"".join(p.tobytes() for p in pictures))
                file.with_suffix(".idx").write_text("".join(f"{n} {n * MS * 1000}\n" for n in numbers))
                self.film, on = None, 0
                return f"on 0 frames {len(numbers)} missed 0 w {W} h {H} waited_ms 0", b""
            return f"on {int(bool(self.film))} frames 0 missed 0 w {W} h {H} waited_ms 0", b""
        if op == "code":
            hash, folder = rest.split(" ", 1)
            source = Path(folder) / "it.hlsl"
            source.write_text(PROGRAM)
            livetools.liveshader.build(source, "compute", Path(folder) / f"{hash}.compute.dxil")
            (Path(folder) / f"{hash}.compute.cdxil").write_bytes(b"")
            return "compute", b""
        if op == "setting":
            if words:
                self.options[words[0]] = words[1]
                return f"{words[0]}={words[1]}", b""
            return f"water={self.options['water']} now on|off", b""
        if op in ("feed", "cuts", "mark", "release"):
            return "", b""
        raise ValueError(f"no request {op}")

    def serve(self):
        while True:
            line, _ = self.server.accept()
            threading.Thread(target=self.line, args=(line,), daemon=True).start()

    def line(self, line):
        with contextlib.suppress(OSError), line, line.makefile("rwb") as file:
            file.readline()
            answer = ("ok", " ".join(COLUMNS), b"")
            while True:
                word, text, blob = answer
                file.write(f"{word} {len(text.encode())} {len(blob)}\n{text}".encode() + blob)
                file.flush()
                asked = file.readline().decode().strip()
                if not asked:
                    return
                try:
                    answer = ("ok", *self.request(asked))
                except Exception as e:
                    answer = ("error", f"{type(e).__name__}: {e}", b"")


class Tools(unittest.TestCase):
    def setUp(self):
        self.folder = tempfile.TemporaryDirectory(dir=live.ROOT / "Work" / "tmp")
        self.addCleanup(self.folder.cleanup)
        where = Path(self.folder.name)
        self.stand = Stand()
        info = where / "run-stand.json"
        info.write_text(json.dumps({"port": self.stand.server.getsockname()[1], "key": "k", "pid": 0}))
        self.g = live.Game(info, where / "seen")
        self.addCleanup(self.g.close)
        livetools.FAULTS = livefilm.FAULTS = where / "faults"
        livefilm.FILMS = where / "films"
        self.g.settle = lambda *a, **k: 0.1
        for name in ("_patrol", "_swept", "_pinned"):
            if hasattr(livetools.Tools, name):
                delattr(livetools.Tools, name)

    def quiet(self, call, *args, **more):
        said = io.StringIO()
        with contextlib.redirect_stdout(said):
            out = call(*args, **more)
        return out, said.getvalue()

    def face_the_fault(self):
        self.g.cam(0, 0, 6, 90, 0)

    def test_a_patrol_finds_the_fault_and_a_check_tells_whether_it_is_there(self):
        names, said = self.quiet(self.g.patrol, [(0.0, 0.0)], hours=("12:00",), still=0.2, moving=0, seconds=60)
        self.assertEqual(names, ["dark-001"], said)
        self.assertIn("4 of 4 views seen", said)
        self.assertIn("over", said)
        self.assertNotIn("glide", livetools.faults()["dark-001"])
        card = livetools.faults()["dark-001"]
        self.assertEqual((card["part"], round(card["cam"][3]), card["hour"], card["weather"]), (list(BOX), 90, "12:00", "0x7"))
        self.assertGreater(card["measured"], 90)
        self.assertGreater(len(livefilm.Film("dark-001")), 10)
        self.g.cam(50, 50, 6, 0, 0)
        got, _ = self.quiet(self.g.check, "dark-001", 0.2)
        self.assertEqual(got["verdict"], "there", got)
        # Another build, in which it is mended.
        self.stand.placed[HOLE] = "x"
        got, _ = self.quiet(self.g.check, "dark-001", 0.2)
        self.assertEqual((got["verdict"], got["now"]), ("gone", 0.0))
        self.assertEqual([c["verdict"] for c in livetools.faults()["dark-001"]["checks"]], ["there", "gone"])
        self.assertIn("gone", self.g.faults())
        self.assertIsNotNone(self.g.board())

    def test_what_is_seen_on_a_glide_is_kept_with_its_way_and_only_if_it_comes_back(self):
        names, said = self.quiet(self.g.patrol, [(0.0, 0.0)], hours=("12:00",), still=0.1, moving=0.2, views=2, seconds=60)
        # (One flash on each glide in one view, one on the first glide alone in the other.)
        self.assertEqual(names, ["flash-001"], said)
        self.assertIn("'seen once': 1", said)
        card = livetools.faults()["flash-001"]
        self.assertEqual((card["glide"]["ms"], round(card["glide"]["from"][3]), round(card["glide"]["to"][3])), (200, 180, 200))
        got, _ = self.quiet(self.g.check, "flash-001")
        self.assertEqual((got["verdict"], got["seen"]), ("there", 2))
        self.assertNotIn("now", got)
        self.stand.placed[HOLE] = "x"
        self.assertEqual(self.quiet(self.g.check, "flash-001")[0]["verdict"], "gone")

    def test_a_program_among_many_is_pinned_in_few_tries(self):
        self.face_the_fault()
        self.stand.more = [f"{n:016x}" for n in range(0x1000, 0x1000 + 1200)]
        rows, said = self.quiet(self.g.pin, BOX, "dark", seconds=60)
        self.assertEqual([r["switch"] for r in rows], [f"skip:{HOLE}"], said)
        self.assertIn("1203 of 1203 programs told", said)
        self.assertLess(int(said.split(" tries")[0].split()[-1]), 45, said)

    def test_a_film_is_bit_for_bit_and_says_when_and_where_it_flickers(self):
        film, said = self.quiet(self.g.film, 0.3, "blink")
        self.assertGreater(len(film), 30, said)
        n = int(film.rows["number"][7])
        real = self.stand.picture(n)[..., :3].copy()
        real[20:40, 200:240] = 230 if n % 3 == 0 else 60
        self.assertTrue(np.array_equal(film[7], real))
        f = film.flicker()
        self.assertEqual(f["period"], 3)
        self.assertTrue(all(abs(p[1] - 220 / W) < 0.08 and abs(p[2] - 30 / H) < 0.08 for p in f["places"][:3]), f["places"])
        self.assertTrue("repeats after 3 frames" in said and not (film.folder / "watch.mp4").exists(), said)
        self.assertTrue(np.array_equal(livefilm.Film("blink")[7], real), "read back from the file")
        self.assertGreater(film.watch().stat().st_size, 1000)
        self.assertFalse(list(film.folder.glob("film.raw*")) + list(film.folder.glob("*.idx")))
        self.assertEqual(film.trace((200 / W, 20 / H, 240 / W, 40 / H)).shape, (len(film),))
        fine, text, shown = live.over_films("print(films()); Film('blink').look(9)")
        self.assertTrue(fine and "blink: " in text and len(shown) == 1, text)

    def test_two_switches_filmed_beside_each_other(self):
        (a, b), said = self.quiet(self.g.film_ab, "none", "skip:" + GLOW, 0.2, None, "two", 0.05)
        self.assertEqual((a.name, b.name), ("two-a", "two-b"))
        self.assertTrue((a.folder / "beside-two-b.mp4").exists(), said)

    def test_pin_names_the_program_and_leaves_alone_what_writes_buffers(self):
        self.face_the_fault()
        rows, said = self.quiet(self.g.pin, BOX, "dark")
        self.assertEqual(rows[0]["switch"], f"skip:{HOLE}", said)
        self.assertEqual((rows[0]["was"], rows[0]["meter"]), (100.0, 0.0))
        self.assertGreater(rows[0]["here"], 50)
        self.assertEqual(len(rows), 1, "the glow is elsewhere, the busy one changes nothing")
        self.assertIn("1 that write buffers are not tried", said)
        self.assertFalse([a for a in self.stand.asked if a.startswith("leave") and FEEDS in a])
        self.assertEqual(self.stand.out, [], "all run again")

    def test_a_pin_stopped_by_its_time_goes_on(self):
        self.face_the_fault()
        _, said = self.quiet(self.g.pin, BOX, "dark", seconds=0.01)
        self.assertIn("left: call it again", said)
        for _ in range(4):
            rows, said = self.quiet(self.g.pin, BOX, "dark", seconds=0.01)
        self.assertNotIn("call it again", said)
        self.assertEqual(rows[0]["switch"], f"skip:{HOLE}")

    def test_two_switches_are_compared_with_their_noise(self):
        self.face_the_fault()
        got = self.g.ab("none", f"skip:{HOLE}", "dark", BOX, rounds=3, settle=0.05, n=4)
        self.assertEqual((got["a"], got["b"], got["differ"], got["sure"]), (100.0, 0.0, -100.0, True))
        got = self.g.ab("none", f"skip:{BUSY}", "light", BOX, rounds=4, settle=0.05, n=4)
        self.assertFalse(got["sure"], got)
        self.assertEqual(self.g.ab("none", "none", "ms", rounds=3, settle=0.01, seconds=0.1)["a"], MS)

    def test_a_switch_is_taken_back(self):
        undo = self.g.switch("set:water=off && skip:" + GLOW)
        self.assertEqual((self.stand.options["water"], self.stand.out), ("off", [GLOW]))
        undo()
        self.assertEqual((self.stand.options["water"], self.stand.out), ("on", []))
        with self.assertRaises(RuntimeError):
            self.g.switch("nothing like it")

    def test_a_shader_that_does_not_compile_says_why_and_one_that_does_is_put_in_place(self):
        file = Path(self.folder.name) / "a.hlsl"
        file.write_text("[numthreads(1,1,1)] void main() { nonsense }")
        with self.assertRaisesRegex(RuntimeError, "nonsense"):
            self.g.shader(HOLE, file)
        file.write_text("RWTexture2D<float4> t : register(u0); [numthreads(8,8,1)] void main(uint3 i : SV_DispatchThreadID) { t[i.xy] = 1; }")
        self.assertIn("in its place", self.g.shader(HOLE, file))
        self.assertTrue(self.stand.placed[HOLE].endswith(f"{HOLE}.compute.dxil"))
        Path(self.stand.placed[HOLE]).unlink()

    def test_a_program_is_given_as_hlsl_that_goes_back_in_its_place(self):
        livetools.liveshader.PROGRAMS = Path(self.folder.name) / "programs"
        file, said = self.quiet(self.g.source, HOLE)
        code = file.read_text()
        self.assertIn("compiles again", said)
        for part in ("[WaveSize(32)]", "register(t3, space1)", "ResourceDescriptorHeap[NonUniformResourceIndex(i)]", "_apart("):
            self.assertIn(part, code)
        file.write_text(code.replace("[numthreads", "// mine\n[numthreads"))
        self.assertIn("in its place", self.g.shader(HOLE, file))
        Path(self.stand.placed[HOLE]).unlink()
        self.assertIn("// mine", self.quiet(self.g.source, HOLE)[0].read_text())

    def test_what_a_piece_keeps_works_in_the_next(self):
        was, live.info_of = live.info_of, lambda tag: self.g.info
        try:
            fine, said, _ = live.play("import livetools\nv = livetools.View(g, HOLE_PART)\nprint('made')".replace("HOLE_PART", "(0, 0, 1, 1)"), "t", hold=False)
            self.assertTrue(fine, said)
            fine, said, _ = live.play(f"print(v.under('skip:{HOLE}')['here'] > 0, v.g is g)", "t", hold=False)
            self.assertTrue(fine and "True True" in said, said)
        finally:
            live.info_of = was
            live.SPACE.pop("g").close()
            live.SPACE.clear()

    def test_the_tables_between_two_stages_come_back(self):
        folder = Path(self.folder.name) / "stages"
        folder.mkdir()
        between = "float4 at : SV_Position; float4 far : TEXCOORD0; float3 near : TEXCOORD1; float tone : COLOR3; nointerpolation uint which : TEXCOORD11;"
        shared = f"struct Between {{ {between} }};\nByteAddressBuffer points : register(t3, space1);\n"
        fill = "Between b; b.at = asfloat(points.Load4(i * 16)); b.far = b.at * 2; b.near = b.at.zyx; b.tone = b.at.y; b.which = i; return b;"
        stages = {
            "vertex": shared + f"Between main(uint i : SV_VertexID) {{ {fill} }}",
            "pixel": shared + "float4 main(Between b, bool front : SV_IsFrontFace) : SV_Target { Texture2D<float4> t = ResourceDescriptorHeap[b.which];\n"
                     "  return front ? t.Load(int3(b.at.xy, 0)) * b.tone : b.far; }",
            "mesh": shared + f"Between of(uint i) {{ {fill} }}\n" + '[outputtopology("triangle")] [numthreads(64, 1, 1)]\n'
                    "void main(uint i : SV_GroupIndex, out vertices Between v[64], out indices uint3 t[64]) { SetMeshOutputCounts(64, 64); v[i] = of(i); t[i] = uint3(0, 1, i); }"}
        L = livetools.liveshader
        for stage, code in stages.items():
            (folder / f"{stage}.hlsl").write_text(code)
            made, why = L.readable(L.build(folder / f"{stage}.hlsl", stage, folder / f"1.{stage}.dxil"), folder / f"{stage}.again.hlsl")
            self.assertEqual(why, "", made.read_text())
        # (One that asks for another table is told so.)
        other = L.listing(folder / "1.pixel.dxil").replace("TEXCOORD                 1", "TEXCOORD                 2")
        self.assertIn("input table is another", L.unlike(L.listing(folder / "1.pixel.dxil"), other))

    def test_meters_measure_what_they_say(self):
        flat = np.full((8, 90, 160, 3), 100, np.uint8)
        of = lambda name, p: livetools.METERS[name][1](p, livetools.gray(p))
        blink = flat.copy()
        blink[::2, 20:40, 20:40] = 140
        self.assertAlmostEqual(of("flicker", blink), 80 * 400 / (90 * 160), 2)
        self.assertEqual((of("flicker", flat), of("grain", flat), of("dark", flat), of("specks", flat)), (0, 0, 0, 0))
        dots = flat.copy()
        dots[3, 10, 10] = dots[3, 50, 90] = 255
        self.assertAlmostEqual(of("sparks", dots), 2 * 1e4 / (6 * 90 * 160), 3)
        noisy = np.clip(flat + np.random.default_rng(1).normal(0, 6, flat.shape[:3])[..., None], 0, 255).astype(np.uint8)
        self.assertGreater(of("grain", noisy), 3)
        half = flat.copy()
        half[:, 45:] = 30
        self.assertLess(of("edge", half), 0.01)
        teeth = half.copy()
        teeth[:, 45:49, ::8] = 100
        self.assertGreater(of("edge", teeth), 0.5)


if __name__ == "__main__":
    unittest.main()
