"""tensor.py <LARP_TENSOR_OUT file> <sample.sqlite>

Whether DLAA and DLSS run on the card's tensor cores: how busy those were in each step of the card test `dlaa_on_the_tensor_cores`
(crates/larp-gpu/src/dlss/tensorbench.rs; docs/topics/dlaa.md), from a Nsight Systems sample of counter set gb20x taken beside it.
The steps named "control" have no network in them: with the tensor cores at work there, the figures of the others say nothing.
A sample needs the user's OK (docs/topics/core3-card.md "Counter samples")."""
import argparse
import sqlite3
import statistics

ap = argparse.ArgumentParser()
ap.add_argument("steps")
ap.add_argument("sample")
a = ap.parse_args()

steps = []
for line in open(a.steps, encoding="utf-8"):
    begin, end, ms, name = line.rstrip("\n").split(" ", 3)
    steps.append((int(begin), int(end), float(ms), name))
con = sqlite3.connect(a.sample)
ids = {name: k for k, name in con.execute("select metricId, metricName from TARGET_INFO_GPU_METRICS")}


def counter(word):
    """The percentage among the counter's figures."""
    found = [n for n in ids if n.startswith(word) and "%" in n]
    if len(found) != 1:
        raise SystemExit(f"{word}: {found or 'no such counter'} among {sorted(ids)}")
    return ids[found[0]]


want = {"tensor": counter("Tensor Active"), "shader units": counter("SMs Active")}
epoch = con.execute("select utcEpochNs from TARGET_INFO_SESSION_START_TIME").fetchone()[0]
most_control, least_network = 0.0, 100.0
print(f"{'ms a run':>9} {'samples':>8}" + "".join(f"{w + ' %':>16}" for w in want) + "  step")
for begin, end, ms, name in steps:
    # (A tenth of a second off each end: the two clocks need not agree to the sample.)
    span = (begin - epoch + 100_000_000, end - epoch - 100_000_000)
    got = {}
    for word, metric in want.items():
        got[word] = [v for (v,) in con.execute("select value from GPU_METRICS where metricId = ? and timestamp between ? and ?", (metric, *span))]
    if not got["tensor"]:
        raise SystemExit(f"no sample inside the step '{name}'")
    mean = {word: statistics.fmean(v) for word, v in got.items()}
    if name.startswith("control"):
        most_control = max(most_control, mean["tensor"])
    else:
        least_network = min(least_network, mean["tensor"])
    print(f"{ms:9.3f} {len(got['tensor']):8}" + "".join(f"{mean[w]:16.2f}" for w in want) + f"  {name}")
print(f"tensor cores: {most_control:.2f} % at most without a network, {least_network:.2f} % at least with one: ", end="")
print("the networks run on them" if least_network > 1 and least_network > 10 * most_control else "NOT SHOWN")
