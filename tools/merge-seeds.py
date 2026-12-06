#!/usr/bin/env python3
"""Merges pipeline seed lists into one (crates/larp-core/src/pipeline_seed.rs).

    tools/merge-seeds.py OUT IN [IN ...]

Each IN is a seed file (`larp-pipeline-seed 1`, then `d <key> <bytes>` and
`q <key>` lines) or an install's pipeline cache folder, whose two lists
(`drawn-pipelines.txt`, `quad-pipelines.txt`) are read as `larp
pipeline-seed` reads them. OUT is written as a seed: the drawn pipelines of
the inputs taken in turn, one of each at a time, a key once (where it first
comes, with that input's size), so that a reader that takes only what fits
its budget takes of every input alike; then the keys with a quad mask
variant, sorted. Only keys and sizes are taken; any other line is counted
and left out. Says how many keys each input has, how many only it has and
how many all share: two installs played under different console profiles
tell that way whether their keys are the same.

The seed the build carries is crates/larp-core/seed/pipeline-seed.txt; its
test (`the_built_in_seed_is_a_seed_with_no_line_passed_over`) holds what is
committed there to this format.
"""
import os
import re
import sys

HEAD = "larp-pipeline-seed 1"
MOST = 1 << 15
DRAWN = re.compile(r"^([0-9a-f]{32}) ([0-9]{1,20})$")
KEY = re.compile(r"^[0-9a-f]{32}$")


def lines_of(path):
    try:
        with open(path, encoding="utf-8", errors="replace") as file:
            return file.read().splitlines()
    except FileNotFoundError:
        return []


def read(path):
    """(drawn [(key, bytes)], quads [key], lines left out) of one input."""
    drawn, quads, out = [], [], 0
    if os.path.isdir(path):
        lines = ["d " + line for line in lines_of(os.path.join(path, "drawn-pipelines.txt"))]
        lines += ["q " + line for line in lines_of(os.path.join(path, "quad-pipelines.txt"))]
    else:
        lines = lines_of(path)
        if not lines or lines[0].rstrip() != HEAD:
            sys.exit(f"{path}: not a seed (its first line is not `{HEAD}`)")
        lines = lines[1:]
    seen = (set(), set())
    for line in lines:
        kind, _, rest = line.partition(" ")
        match = DRAWN.match(rest) if kind == "d" else None
        if match and match[1] not in seen[0] and int(match[2]) < 1 << 64:
            seen[0].add(match[1])
            drawn.append((match[1], int(match[2])))
        elif kind == "q" and KEY.match(rest) and rest not in seen[1]:
            seen[1].add(rest)
            quads.append(rest)
        elif line:
            out += 1
    return drawn, quads, out


def main():
    if len(sys.argv) < 3:
        sys.exit(__doc__)
    out, inputs = sys.argv[1], sys.argv[2:]
    read_in = [read(path) for path in inputs]
    drawn, taken = [], set()
    for row in range(max(len(d) for d, _, _ in read_in)):
        for d, _, _ in read_in:
            if row < len(d) and d[row][0] not in taken:
                taken.add(d[row][0])
                drawn.append(d[row])
    quads = sorted(set().union(*(q for _, q, _ in read_in)))
    drawn, quads = drawn[:MOST], quads[:MOST]
    with open(out, "w", encoding="ascii", newline="\n") as file:
        file.write(HEAD + "\n")
        file.writelines(f"d {key} {size}\n" for key, size in drawn)
        file.writelines(f"q {key}\n" for key in quads)
    keys = [({key for key, _ in d}, set(q)) for d, q, _ in read_in]
    for path, (d, q, left), (dk, qk) in zip(inputs, read_in, keys):
        others_d = set().union(*(k[0] for k in keys if k[0] is not dk)) if len(keys) > 1 else set()
        others_q = set().union(*(k[1] for k in keys if k[1] is not qk)) if len(keys) > 1 else set()
        print(
            f"{path}: {len(d)} drawn ({len(dk - others_d)} only here, {sum(size for _, size in d) >> 20} MB of blobs), "
            f"{len(q)} with a quad mask variant ({len(qk - others_q)} only here), {left} lines left out"
        )
    if len(keys) > 1:
        print(
            f"in every input: {len(set.intersection(*(k[0] for k in keys)))} drawn, "
            f"{len(set.intersection(*(k[1] for k in keys)))} with a quad mask variant"
        )
    print(f"{out}: {len(drawn)} drawn ({sum(size for _, size in drawn) >> 20} MB of blobs), {len(quads)} with a quad mask variant")


if __name__ == "__main__":
    main()
