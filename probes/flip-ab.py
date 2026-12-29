"""FLIP A/B of two benchmark runs' shots (C2METER; docs/topics/picture-faults.md "Meters, pixel
watch and FLIP").

Pairs the shots of runs A and B by name (`probes\\bench-<tag>-shots\\bench-<seq>-<spot>-<phase>.png`,
Run-Bench.ps1 -Shots), keeps the pairs whose segment is `plan=as_planned` with `check=ok` in both
runs (the `bench: result` lines of `probes\\probe-<tag>.log`, read through runlog.py), and gives
each pair NVIDIA's FLIP (pip `flip-evaluator`, LDR, 67 pixels a degree): its mean, and the share of
pixels over 0.1 and over 0.3. One CSV: `probes\\flip-<A>-<B>.csv`. The three pairs that differ most
keep a downscaled heat map (magma) under `Work\\flip\\<A>-<B>\\`.

  python probes\\flip-ab.py <A> <B>                 (bench tags)
  python probes\\flip-ab.py <A> <B> --all           (every pair, not only those as planned)
  python probes\\flip-ab.py <A> <B> --dir <main checkout>\\Logs   (from a worktree: the main checkout's runs)
  python probes\\flip-ab.py --self-test <png>       (the shot against itself: 0; against a blurred
                                                     copy: more than 0)
"""
import argparse
import csv
import os
import sys

import numpy as np
from PIL import Image, ImageFilter

from roots import ROOT

HERE = os.path.dirname(os.path.abspath(__file__))
MAPS_ROOT = str(ROOT / "Work" / "flip")
MAPS_KEPT = 3
MAP_WIDTH = 860


def load(path: str, size: tuple[int, int] | None = None) -> np.ndarray:
    """An image as HxWx3 floats in [0, 1] (sRGB), resized to `size` (w, h) when given."""
    im = Image.open(path).convert("RGB")
    if size is not None and im.size != size:
        im = im.resize(size, Image.Resampling.LANCZOS)
    return np.asarray(im, dtype=np.float32) / 255.0


def flip(a: np.ndarray, b: np.ndarray) -> tuple[float, float, float, np.ndarray]:
    """FLIP of `b` against `a`: mean, share over 0.1, share over 0.3 (%), and the error map."""
    import flip_evaluator

    err, mean, _ = flip_evaluator.evaluate(a, b, "LDR", inputsRGB=True, applyMagma=False, computeMeanError=True)
    err = np.asarray(err, dtype=np.float32)
    if err.ndim == 3:
        err = err[..., 0]
    return float(mean), float((err > 0.1).mean() * 100), float((err > 0.3).mean() * 100), err


def heat(err: np.ndarray, path: str) -> None:
    """The error map in magma, downscaled to MAP_WIDTH."""
    import flip_evaluator  # noqa: F401  (its magma map)
    from flip_evaluator import flip_python_api as api

    try:
        rgb = api.color_map(err)  # (newer packages)
    except AttributeError:
        # Magma by hand: a few anchors of matplotlib's magma, interpolated.
        anchors = np.array([[0, 0, 4], [59, 15, 112], [140, 41, 129], [222, 73, 104], [254, 159, 109], [252, 253, 191]], dtype=np.float32) / 255
        x = np.clip(err, 0, 1) * (len(anchors) - 1)
        i = np.minimum(x.astype(int), len(anchors) - 2)
        f = (x - i)[..., None]
        rgb = anchors[i] * (1 - f) + anchors[i + 1] * f
    im = Image.fromarray((np.clip(rgb, 0, 1) * 255).astype(np.uint8))
    h = max(1, round(im.height * MAP_WIDTH / im.width))
    im.resize((MAP_WIDTH, h), Image.Resampling.BILINEAR).save(path)


def segments(tag: str, where: str) -> dict[str, dict]:
    """The run's segments by shot name (bench-<seq>-<spot>-<phase>)."""
    sys.path.insert(0, HERE)
    import runlog

    log = os.path.join(where, f"probe-{tag}.log")
    rows, _summary, _marks = runlog.bench_lines(log if os.path.exists(log) else tag)
    return {f"bench-{r.get('seq')}-{r.get('spot')}-{r.get('phase')}": r for r in rows}


def shots(tag: str, where: str) -> dict[str, str]:
    d = os.path.join(where, f"bench-{tag}-shots")
    if not os.path.isdir(d):
        raise SystemExit(f"flip-ab: no shots folder {d}")
    return {os.path.splitext(n)[0]: os.path.join(d, n) for n in sorted(os.listdir(d)) if n.lower().endswith(".png")}


def ab(a: str, b: str, every: bool, where: str) -> int:
    sa, sb = shots(a, where), shots(b, where)
    ga, gb = segments(a, where), segments(b, where)
    names = sorted(set(sa) & set(sb), key=lambda n: (int(n.split("-")[1]) if n.split("-")[1].isdigit() else 0, n))
    rows, skipped = [], []
    for name in names:
        # (A turn's shot carries its segment's name before "-turn".)
        seg = name.split("-turn", 1)[0]
        ra, rb = ga.get(seg, {}), gb.get(seg, {})
        planned = all(r.get("plan") == "as_planned" and r.get("check") == "ok" for r in (ra, rb))
        if not planned and not every:
            skipped.append(f"{name} (A {ra.get('plan', 'no segment')}, B {rb.get('plan', 'no segment')})")
            continue
        ia = load(sa[name])
        ib = load(sb[name], (ia.shape[1], ia.shape[0]))
        mean, over1, over3, err = flip(ia, ib)
        rows.append({"shot": name, "plan_a": ra.get("plan", "-"), "plan_b": rb.get("plan", "-"), "flip_mean": round(mean, 5),
                     "over_0_1_pct": round(over1, 3), "over_0_3_pct": round(over3, 3), "size": f"{ia.shape[1]}x{ia.shape[0]}", "err": err})
    out = os.path.join(where, f"flip-{a}-{b}.csv")
    with open(out, "w", newline="", encoding="utf-8") as f:
        w = csv.DictWriter(f, fieldnames=["shot", "plan_a", "plan_b", "flip_mean", "over_0_1_pct", "over_0_3_pct", "size"])
        w.writeheader()
        for r in rows:
            w.writerow({k: v for k, v in r.items() if k != "err"})
    top = sorted(rows, key=lambda r: -r["flip_mean"])[:MAPS_KEPT]
    maps = os.path.join(MAPS_ROOT, f"{a}-{b}")
    if top:
        os.makedirs(maps, exist_ok=True)
        for r in top:
            heat(r["err"], os.path.join(maps, f"{r['shot']}-flip.png"))
    print(f"flip A/B {a} -> {b}: {len(rows)} pairs compared, {len(skipped)} left out (not as planned in both), "
          f"{len(set(sa) ^ set(sb))} shots in one run only; CSV {out}")
    for r in sorted(rows, key=lambda r: -r["flip_mean"]):
        print(f"  {r['shot']:<34} FLIP mean {r['flip_mean']:.4f}  >0.1 {r['over_0_1_pct']:6.2f}%  >0.3 {r['over_0_3_pct']:6.2f}%")
    for s in skipped:
        print(f"  left out: {s}")
    if top:
        print(f"heat maps of the {len(top)} most different: {maps}")
    return 0


def self_test(path: str) -> int:
    """The shot against itself gives 0; against a blurred copy, more than 0."""
    a = load(path)
    same = flip(a, a.copy())
    blurred = np.asarray(Image.open(path).convert("RGB").filter(ImageFilter.GaussianBlur(3)), dtype=np.float32) / 255.0
    blur = flip(a, blurred)
    print(f"self-test {os.path.basename(path)}: against itself mean {same[0]:.6f} (>0.1 {same[1]:.3f}%), "
          f"against a blurred copy mean {blur[0]:.4f} (>0.1 {blur[1]:.2f}%, >0.3 {blur[2]:.2f}%)")
    ok = same[0] == 0.0 and same[1] == 0.0 and blur[0] > 0.0 and blur[1] > 0.0
    print("self-test", "PASSED" if ok else "FAILED")
    return 0 if ok else 1


def main(argv: list[str]) -> int:
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("a", nargs="?")
    p.add_argument("b", nargs="?")
    p.add_argument("--all", action="store_true", help="every pair, not only segments as planned in both runs")
    p.add_argument("--self-test", metavar="PNG")
    p.add_argument("--dir", default=os.path.join(os.path.dirname(HERE), "Logs"), help="the probes folder with the runs' logs and shots, and the CSV's (default: this script's)")
    args = p.parse_args(argv)
    if args.self_test:
        return self_test(args.self_test)
    if not (args.a and args.b):
        p.error("two bench tags, or --self-test <png>")
    return ab(args.a, args.b, args.all, args.dir)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
