#!/usr/bin/env python3
"""Compare two files written by http-answers.sh: same status and the same JSON for every
request (key order does not matter). Prints what differs; exit code 1 if anything does."""
import json, sys

def load(path):
    rows = []
    for line in open(path, encoding="utf-8").read().split("\n"):
        if line and not line.startswith("#"):
            rows.append(line.split("\t", 2))
    return rows

def body(text):
    try:
        return json.loads(text)
    except ValueError:
        return text

a, b = load(sys.argv[1]), load(sys.argv[2])
different = len(a) != len(b)
if different:
    print(f"      {len(a)} answers against {len(b)}")
for x, y in zip(a, b):
    if x[0] != y[0] or x[1] != y[1] or body(x[2]) != body(y[2]):
        different = True
        print(f"      {x[0]}\n        was  {x[1]} {x[2][:200]}\n        now  {y[1]} {y[2][:200]}")
sys.exit(1 if different else 0)
