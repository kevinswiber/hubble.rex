#!/usr/bin/env python3
"""Check a Hubble Cadence CSV and replay its recorded callback targets offline."""

import argparse
import csv
import math
from itertools import groupby
from statistics import mean

PASSES = (("fixed", 30), ("fixed", 40), ("reset", 30), ("reset", 40))


def replay(elapsed, policy, fps, extra_ms=0):
    """Mirror Schedule.swift, optionally testing a hypothetical reset delay."""
    deadline = 0.0
    step = 0
    for t in elapsed:
        while t + 1e-9 >= deadline:
            gap = 25 if fps == 40 else (33, 33, 34)[step % 3]
            deadline = (t if policy == "reset" else deadline) + (gap + extra_ms) / 1000
            step += 1
        yield step - 1


def fitted_rate(targets, steps):
    # Match the recording fit: exclude the opening 00 and repeated samples.
    changes = [(n, t) for i, (n, t) in enumerate(zip(steps, targets))
               if i and steps[i-1] != n]
    if len(changes) < 2:
        raise ValueError("too few counter changes")
    x, y = zip(*changes)
    mx, my = mean(x), mean(y)
    return sum((n-mx)**2 for n in x) / sum((n-mx)*(t-my) for n, t in changes)


def analyze(rows):
    groups = [(int(k), list(g)) for k, g in groupby(rows, lambda r: r["pass"])]
    if [k for k, _ in groups] != [1, 2, 3, 4]:
        raise ValueError("expected all four passes in order")
    previous = -math.inf
    for number, group in groups:
        policy, fps = PASSES[number-1]
        elapsed, targets, steps = [], [], []
        for row in group:
            t, target = float(row["elapsed_s"]), float(row["target_s"])
            step = int(row["step"])
            if (row["policy"] != policy or int(row["target_fps"]) != fps
                    or int(row["pose"]) != step % 45 or row["low_power"] not in ("true", "false")
                    or not (0 <= t < 8 and math.isfinite(target) and target > previous)
                    or (elapsed and (t <= elapsed[-1] or
                        abs((target-targets[0]) - (t-elapsed[0])) > 1e-6))):
                raise ValueError(f"inconsistent sample in pass {number}")
            elapsed.append(t)
            targets.append(target)
            steps.append(step)
            previous = target
        if elapsed[0] > .1 or elapsed[-1] < 7.9:
            raise ValueError(f"pass {number} does not cover the eight-second window")
        if list(replay(elapsed, policy, fps)) != steps:
            raise ValueError(f"pass {number} differs from the app schedule")
        span = targets[-1] - targets[0]
        changes = sum(a != b for a, b in zip(steps, steps[1:]))
        power = "/".join(sorted({r["low_power"] for r in group}))
        yield (f"{number} {policy} {fps}  callbacks={len(group)}  "
               f"hz={(len(group)-1)/span:.2f}  changes={changes}  "
               f"skipped={steps[-1]-steps[0]-changes}  summary={changes/span:.2f}  "
               f"target_fit={fitted_rate(elapsed, steps):.2f}  low_power={power}")
        if policy == "reset":
            model = list(replay(elapsed, policy, fps, .5))
            yield f"  hypothetical +0.5 ms per reset: {fitted_rate(elapsed, model):.2f} fps"


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("trace")
    args = parser.parse_args()
    try:
        with open(args.trace, newline="", encoding="utf-8-sig") as stream:
            lines = list(analyze(csv.DictReader(stream)))
    except (KeyError, TypeError, ValueError, OSError, csv.Error) as error:
        parser.error(str(error))
    print("Callback targets only. Compare with visible changes in the recording.")
    print(*lines, sep="\n")
