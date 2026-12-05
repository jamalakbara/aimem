#!/usr/bin/env python3
"""Sums eval/costs.csv by round and kind."""
import csv
import pathlib
import sys
from collections import defaultdict

path = pathlib.Path(sys.argv[1] if len(sys.argv) > 1 else "eval/costs.csv")
by_kind = defaultdict(lambda: [0, 0.0])
total = 0.0
with path.open() as f:
    for row in csv.DictReader(f):
        key = (row["round"], row["kind"], row["agent"], row["auth"])
        by_kind[key][0] += int(row["units"])
        by_kind[key][1] += float(row["usd"])
        total += float(row["usd"])
for (rnd, kind, agent, auth), (units, usd) in sorted(by_kind.items()):
    per = usd / units if units else 0.0
    print(f"{rnd:<6} {kind:<8} agent={agent:<2} {auth:<12} units={units:<3} usd={usd:6.2f}  per_unit={per:.3f}")
print(f"total usd={total:.2f}")
