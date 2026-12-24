# Whether a profile knows the functions of a build (docs/topics/lmb-ports.md "Built from a profile"): a function's name
# in the profile holds its crate's id, which cargo makes from the crate's version, features, dependencies and whether
# --target was given. A crate with another id gets nothing of the profile and no word is said about it.
#   python probes\pgo_ids.py <larp.profdata> <target>\x86_64-pc-windows-msvc\release
# Read from the newest library of each of our crates in the build's deps, and from the program's debug file for the rest
# (link-time optimisation leaves few names there). One line a crate; exit 3 when the profile knows one only by another id.
import collections
import glob
import mmap
import os
import re
import sys

NAME = re.compile(rb"Cs([0-9A-Za-z]{8,14})_(\d+)(larp(?:_[a-z]+)?)")


def ids(path):
    """Each of our crates' most frequent id in the file, and how often it stands there."""
    found = collections.defaultdict(collections.Counter)
    with open(path, "rb") as f, mmap.mmap(f.fileno(), 0, access=mmap.ACCESS_READ) as m:
        for hit in NAME.finditer(m):
            # (The length before the name ends it: what follows may be letters too.)
            name = hit[3][:int(hit[2])]
            if len(name) == int(hit[2]):
                found[name.decode()][hit[1].decode()] += 1
    return {crate: counts.most_common(1)[0] for crate, counts in found.items()}


def main():
    profile, build = ids(sys.argv[1]), ids(os.path.join(sys.argv[2], "larp.pdb"))
    newest = {}
    for lib in glob.glob(os.path.join(sys.argv[2], "deps", "liblarp*.rlib")):
        crate = os.path.basename(lib)[3:].rsplit("-", 1)[0]
        newest[crate] = max(newest.get(crate, lib), lib, key=os.path.getmtime)
    build.update({crate: own for crate, lib in newest.items() for own in [ids(lib).get(crate)] if own})
    other = []
    for crate, (own, names) in sorted(build.items(), key=lambda c: -c[1][1]):
        known = profile.get(crate)
        if known is None:
            state = "not in the profile"
        elif known[0] == own:
            state = "known"
        else:
            state = "OTHER ID in the profile (%s): built as without it" % known[0]
            other.append(crate)
        print("profile: %-16s %s, %d names: %s" % (crate, own, names, state))
    if not any(crate in profile for crate in build):
        print("profile: none of our crates is in it")
        return 3
    return 3 if other else 0


if __name__ == "__main__":
    sys.exit(main())
