"""C3LIVE: a program's code as HLSL that can be read, changed and put back (docs/topics/live.md "A program's code").

  python probes\\liveshader.py <file.dxil> [out.hlsl]     the host's compiled code as HLSL that compiles to the same bindings

dxil-spirv and SPIRV-Cross (both in <deps>) turn it into HLSL, and what they lose is put back: the views taken from the descriptor
heap (they come out as arrays without an end, all at one register), the wave size, the tables of inputs and outputs. What is made is
compiled again and held against the program: of 160 programs of all kinds 149 come back whole (2026-12-28), the others say why not
(mostly a table packed as dxc packs none).
"""
import array
import itertools
import os
import re
import struct
import subprocess
import sys
from pathlib import Path

from roots import ROOT

DEPS = next(iter(sorted(ROOT.parent.glob(f"{ROOT.name}-deps"))), ROOT)

PROGRAMS = ROOT / "Work" / "live" / "programs"
PROFILE = {"compute": "cs_6_6", "pixel": "ps_6_6", "vertex": "vs_6_6", "mesh": "ms_6_6"}
FLAGS = ["-nologo", "-HV", "2021", "-O3", "-Qstrip_reflect"]


def compiler():
    return os.environ.get("DXC") or next((str(p) for p in sorted(DEPS.glob("dxc-*/bin/x64/dxc.exe"), reverse=True)), "dxc")


def run(*words):
    done = subprocess.run([str(w) for w in words], capture_output=True, text=True, errors="replace", creationflags=0x08000000)
    return done.returncode, done.stdout + done.stderr


def build(source, stage, out, more=()):
    """Compiles HLSL as the build does our replacements, with what a first line `// dxc: ...` adds; an error says what the compiler said."""
    with open(source, encoding="utf-8", errors="replace") as file:
        first = file.readline()
    more = [*more, *(first.split(":", 1)[1].split() if first.startswith("// dxc:") else [])]
    code, said = run(compiler(), *([] if "-T" in more else ["-T", PROFILE[stage]]), "-E", "main", *FLAGS, *more, "-Fo", out, source)
    if code:
        lines = [l for l in said.splitlines() if l.strip()]
        first = next((i for i, l in enumerate(lines) if "error" in l), 0)
        raise RuntimeError(f"{Path(source).name} does not compile:\n" + "\n".join(lines[first:first + 12]))
    return Path(out)


def stage_of(dxil):
    """What a compiled file is: a mesh program of the title's may run as a vertex program here."""
    data = Path(dxil).read_bytes()
    for at in struct.unpack_from(f"<{struct.unpack_from('<I', data, 28)[0]}I", data, 32):
        if data[at:at + 4] == b"DXIL":
            return {0: "pixel", 1: "vertex", 5: "compute", 13: "mesh"}.get(struct.unpack_from("<I", data, at + 8)[0] >> 16)
    return None


def listing(dxil):
    return run(compiler(), "-dumpbin", dxil)[1]


def closing(text, at):
    """Where the bracket opened at `at` closes."""
    depth = 0
    for i in range(at, len(text)):
        depth += {"[": 1, "]": -1}.get(text[i], 0)
        if depth == 0:
            return i
    raise ValueError("a bracket without an end")


def plain(spirv):
    """Puts what SPIRV-Cross has no HLSL for in other words: the first and the last lane of a ballot (of 32 lanes at most, the card's), the
    number of waves (dxil-spirv's own question before a mesh program ends early: answered 1), images of 64-bit words."""
    words = list(memoryview(Path(spirv).read_bytes()).cast("I"))
    out, at, bound, std = words[:5], 5, words[3], None
    waves, unit, one_of = set(), None, {}
    while at < len(words):
        op, n = words[at] & 0xffff, words[at] >> 16
        one = words[at:at + n]
        if op == 11 and std is None:  # OpExtInstImport
            std = one[1]
        elif op == 71 and one[2:] == [11, 38]:  # OpDecorate BuiltIn NumSubgroups: the wave's size, which there is a word for.
            waves.add(one[1])
            one[3] = 36
        elif op == 21 and one[2:] == [32, 0]:  # OpTypeInt 32 0
            unit = one[1]
        elif op == 43 and one[1] == unit and one[3] == 1:  # OpConstant 1
            one_of[unit] = one[2]
        elif op == 25 and one[8] in (40, 41):  # OpTypeImage R64ui, R64i: Rg32ui, Rg32i, which nothing else here has, and named again below.
            one[2], one[8] = unit, 35 if one[8] == 40 else 25
        if op == 61 and one[3] in waves and unit in one_of:  # OpLoad: OpCopyObject of the 1.
            out += [4 << 16 | 83, one[1], one[2], one_of[unit]]
        elif op in (343, 344) and std is not None:  # OpGroupNonUniformBallotFindLSB, FindMSB: FindILsb, FindUMsb of the first word.
            out += [5 << 16 | 81, one[1], bound, one[4], 0, 6 << 16 | 12, one[1], one[2], std, 73 if op == 343 else 75, bound]
            bound += 1
        else:
            out += one
        at += n
    out[3] = bound
    Path(spirv).write_bytes(array.array("I", out).tobytes())


PARTS = {"float": "float", "uint": "uint", "int": "int", "fp16": "float16_t", "min16f": "float16_t", "uint16": "uint16_t", "int16": "int16_t"}


def signature(listed, which):
    """The rows of a program's table of inputs or outputs: name, number, parts, register, kind."""
    table = re.search(rf"^; {which} signature:\n;\n; Name +Index +Mask.*\n; -.*\n((?:; .*\n)*)", listed, flags=re.M)
    rows = [l[2:] for l in table[1].splitlines() if re.match(r"; \w+ +\d+ ", l)] if table else []
    return [(r[:20].strip(), int(r[21:26]), r[27:33].strip(), r[34:42].strip(), r[52:59].strip()) for r in rows]


def laid_out(text, name_of_it, rows, modes):
    """`name_of_it` with the program's own names, numbers and order (SPIRV-Cross numbers all of them by register, system values last), and
    those it does not use: the stage before or after goes by them."""
    found = re.search(rf"^struct {name_of_it}\n{{\n((?: .*\n)*)}};\n", text, flags=re.M)
    if not rows or not (found or "Input" in name_of_it):
        return text
    have = [re.match(r" +(.*?)(\w+)((?:\[\d+\])?) : (\w+?)(\d*);", l) for l in (found[1] if found else "").splitlines()]
    lines, had = [], set()
    for name, index, parts, at, kind in rows:
        called = f"{name}_{index}" if index else name
        size = str(len(parts)) if len(parts) > 1 else ""
        if name.startswith("SV_"):
            m = next((m for m in have if m and m[4].lower() == name.lower() and int(m[5] or 0) == index), None)
        else:  # (An output named as an input has another name: it goes by its register.)
            free = [m for m in have if m and m not in had and not m[4].startswith("SV_")]
            m = next((m for m in free if m[2] == called and m[5] == at), None) or next((m for m in free if m[5] == at and re.sub(r"\D", "", m[1].split()[-1].replace("16_t", "")) == size), None)
        if m:
            had.add(m)
            lines.append(f"    {m[1]}{m[2]}{m[3]} : {name}{index};")
        elif name == "SV_Barycentrics":
            lines.append(f"    float3 not_used_{len(lines)} : {name}{index};")
        elif name == "SV_IsFrontFace":
            lines.append(f"    bool not_used_{len(lines)} : {name};")
        else:
            how = modes.get((name, index), "") if name != "SV_Position" else ""
            how = "" if how == "linear" else how.replace("linear ", "") + " " if how else ""
            lines.append(f"    {how}{PARTS.get(kind, kind)}{size} not_used_{len(lines)} : {name}{index};")
    lines += [f"    {m[1]}{m[2]}{m[3]} : {m[4]}{m[5]};" for m in have if m and m not in had]
    whole = f"struct {name_of_it}\n{{\n" + "\n".join(lines) + "\n};\n"
    return text[:found.start()] + whole + text[found.end():] if found else text


def tables(text, listed):
    """Both tables of a pixel, vertex or mesh program put back."""
    modes = {(m[1], int(m[2])): m[3].strip() for m in re.finditer(r"^; (\S+) +(\d+) +((?:linear|nointerpolation|noperspective|constant)[a-z ]*?) *$", listed, flags=re.M)}
    text = re.sub(r"^cbuffer SPIRV_Cross_VertexInfo\n{\n((?: +int \w+;\n)*)};\n", lambda m: re.sub(r" +int (\w+);", r"static const int \1 = 0;", m[1]), text, flags=re.M)
    text = laid_out(text, "SPIRV_Cross_Input", signature(listed, "Input"), modes)
    text = laid_out(text, "SPIRV_Cross_Output", signature(listed, "Output"), modes)
    text = laid_out(text, "gl_MeshPerVertexEXT", signature(listed, "Output"), modes)
    text = laid_out(text, "gl_MeshPerPrimitiveEXT", signature(listed, "(?:Patch Constant or Primitive|Patch Constant|Primitive)"), modes)
    return text.replace("    SPIRV_Cross_Output stage_output;\n", "    SPIRV_Cross_Output stage_output = (SPIRV_Cross_Output)0;\n")


def unlike(listed, again):
    """What the code compiled again asks for that the program did not: it could not stand in its place. "": nothing."""
    for which in ("Input", "Output", "(?:Patch Constant or Primitive|Patch Constant|Primitive)"):
        was, now = signature(listed, which), signature(again, which)
        if was != now:
            a, b = next(((a, b) for a, b in itertools.zip_longest(was, now) if a != b))
            return f"compiles, but its {'primitive' if '|' in which else which.lower()} table is another: {a} is {b}"
    def bound(l):
        table = re.search(r"^; Resource Bindings:\n;\n; Name.*\n; -.*\n((?:; .*\n)*)", l, flags=re.M)
        return {(r[-6], r[-5], r[-4], r[-2], r[-1]) for r in (x[2:].split() for x in table[1].splitlines()) if len(r) > 5} if table else set()
    more = bound(again) - bound(listed)
    if more:
        return f"compiles, but binds what the program does not: {sorted(more)[0]}"
    size = lambda l: re.search(r"^; NumThreads=.*", l, flags=re.M)
    if size(listed) and size(again) and size(listed)[0] != size(again)[0]:
        return f"compiles, but with {size(again)[0][2:]} for {size(listed)[0][2:]}"
    return ""


def restored(text, listed):
    """The HLSL SPIRV-Cross gives with what it lost put back."""
    text = tables(text, listed)
    text = re.sub(r"\b(RWTexture\w+|RWBuffer)<(u?int)2>", r"\1<\g<2>64_t>", text)
    kinds = {}
    def heap(m):
        v, k = kinds.setdefault(m[2], m[1]), m[2]
        of = f"{'Sampler' if v.startswith('Sampler') else 'Resource'}DescriptorHeap"
        return f"{v} {k}_view(uint i) {{ return {of}[i]; }}\n{v} {k}_apart(uint i) {{ return {of}[NonUniformResourceIndex(i)]; }}\n"
    # The heap's views: one array for each kind of view, at t0, u0, b0 or s0 of space 0.
    text = re.sub(r"^(?:uniform )?([\w<>, ]+?) (_\w+)\[\] : register\([tubs]0, space0\);\n", heap, text, flags=re.M)
    if kinds:
        name = re.compile(r"\b(" + "|".join(sorted(kinds, key=len, reverse=True)) + r")\[")
        # (From the last to the first: an index may hold another view's read.)
        for m in reversed(list(name.finditer(text))):
            end = closing(text, m.end() - 1)
            index, each = text[m.end():end], "NonUniformResourceIndex("
            apart = index.startswith(each) and index.endswith(")")
            text = f"{text[:m.start()]}{m[1]}_{'apart' if apart else 'view'}({index[len(each):-1] if apart else index}){text[end + 1:]}"
    # A buffer it may write and only reads comes out as one to read, at another register.
    writable = set(re.findall(r"byte +r/w +U\d+ +u(\d+,space\d+)", listed))
    readable = set(re.findall(r"byte +r/o +T\d+ +t(\d+,space\d+)", listed))
    for at in writable - readable:
        n, space = at.split(",")
        text = re.sub(rf"^ByteAddressBuffer (_\w+) : register\(t{n}, {space}\)", rf"RWByteAddressBuffer \1 : register(u{n}, {space})", text, flags=re.M)
    # A buffer used with words of two sizes is declared twice.
    first = {}
    for m in list(re.finditer(r"^((?:RW)?ByteAddressBuffer) (_\w+) : (register\(\w+, space\d+\));\n", text, flags=re.M)):
        if (one := first.setdefault((m[1], m[3]), m[2])) != m[2]:
            text = text.replace(m[0], "", 1)
            text = re.sub(rf"\b{m[2]}\.(Interlocked\w+)(?=\(.*ull)", rf"{one}.\g<1>64", text)
            text = re.sub(rf"\b{m[2]}\b", one, text)
    waves = re.search(r"i32 (?:11|23), !(\d+)", listed)
    if waves and (size := re.search(rf"^!{waves[1]} = !{{i32 (\d+)", listed, flags=re.M)):
        text = text.replace("[numthreads(", f"[WaveSize({size[1]})]\n[numthreads(", 1)
    return text


def readable(dxil, out):
    """The code of a compiled file as HLSL into `out`: the file and why it does not compile again, "" if it does. What there is no HLSL
    for comes as GLSL, to be read only."""
    dxil, out = Path(dxil), Path(out)
    stage = stage_of(dxil)
    if stage not in PROFILE:
        raise RuntimeError(f"{dxil.name} is no program that dxc makes")
    spirv = out.with_suffix(".spv")
    def turned(tool, to, *words):
        code, said = run(DEPS / tool, *words, "--output", to)
        if code or not to.exists():
            raise RuntimeError(f"{Path(tool).stem}: {said.strip()[-400:]}")
    cross = "dxil-spirv/third_party/SPIRV-Cross/build/spirv-cross.exe"
    try:
        turned("dxil-spirv/build/dxil-spirv.exe", spirv, dxil, "--ssbo-srv", "--ssbo-uav", "--ssbo-alignment", "4")
        plain(spirv)
        try:
            turned(cross, out, spirv, "--hlsl", "--shader-model", "66")
        except RuntimeError as e:
            turned(cross, out.with_suffix(".glsl"), spirv, "-V")
            return out.with_suffix(".glsl"), str(e)
    finally:
        spirv.unlink(missing_ok=True)
    listed = listing(dxil)
    # (Strict arithmetic where the program's is, as all the translator makes: a position off by its last bit fails a pass that draws
    # at equal depth, c3live12.)
    strict = "" if re.search(r"= f\w+ fast ", listed) else " -Gis"
    out.write_text(f"// dxc: -enable-16bit-types -T {PROFILE[stage]}{strict}\n" + restored(out.read_text(), listed))
    again = out.with_suffix(".again")
    try:
        why = unlike(listed, listing(build(out, stage, again)))
    except RuntimeError as e:
        why = str(e)
    finally:
        again.unlink(missing_ok=True)
    if why:
        first, rest = out.read_text().split("\n", 1)
        out.write_text(f"{first}\n// TO BE READ ONLY, it cannot stand in the program's place: {why.splitlines()[-1]}\n{rest}")
    return out, why


def ours(stage, hash):
    """Our replacement's source for a program, if it has one."""
    return next((p for p in (Path(__file__).resolve().parent.parent / "shaders").glob(f"*/{hash}.{stage}.hlsl")), None)


if __name__ == "__main__":
    file = Path(sys.argv[1])
    to = Path(sys.argv[2]) if len(sys.argv) > 2 else file.with_suffix(".hlsl")
    print("{}: {}".format(*(lambda made, why: (made, why or "compiles again"))(*readable(file, to))))
