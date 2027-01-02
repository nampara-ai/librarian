"""Regression checks at the Rust JSON boundary using a compiled language index."""

import argparse
import json
import math
import subprocess
from pathlib import Path

from replay import invoke, payload


def check(binary, index):
    rows = []
    evidence = {}

    def add(uid, source, view, others, beam, x=0):
        views = [[t, 0.64] for t in [view, *others]]
        rows.append(dict(id=uid, source=source, views=views, chosen=0, box=[x, 0, x + 10, 10]))
        evidence[uid] = dict(beam=beam, greedy=views[0], contrast=views[0])

    add("a", "letters", "Qwebrt", ["μ", "K"], [["O", 0.6]])
    add(
        "b",
        "calendar",
        "SEP",
        ["SEP"],
        [["SEP", 0.6], ["SEPT", math.nextafter(0.3, 0)], ["SEPT", 0.61]],
    )
    add("c", "calendar", "BER", ["BER"], [["MBER", 0.324], ["BER", 0.61]], 14)
    add("d", "case", "Straße", [], [["\x1fSTRASSE\u2007", 0.9]])
    add("e", "threshold", "IN", [], [["ON", math.nextafter(0.78, 0)]])
    add("f", "threshold", "IN", [], [["ON", 0.78]])
    answer = invoke(binary, index, payload(rows, evidence, {}))
    if answer != invoke(binary, index, payload(rows[::-1], evidence, {})):
        raise ValueError("Ordering changed a decision")
    if [answer[k]["selected"] for k in "abcdef"] != [
        "Qwebrt",
        "SEPT",
        "MBER",
        "Straße",
        "IN",
        "ON",
    ]:
        raise ValueError("Case folding, confidence or vocabulary boundary changed")
    if answer["b"]["reasons"] != ["paired_fragments"] * 2 or answer["b"]["rank"] != 2:
        raise ValueError("Duplicate paths lost their provenance")

    def reject(data):
        r = subprocess.run(
            [str(binary.resolve()), "select", str(index)], input=data, capture_output=True
        )
        if r.returncode != 1 or r.stdout or b"panicked" in r.stderr:
            raise ValueError("Invalid input produced output or crashed")

    reject(payload(rows[:-1], evidence, {}))
    reject(payload([rows[1], *rows[1:]], evidence, {}))
    reject(payload(rows, evidence, {"alien": []}))
    valid = payload(rows, evidence, {})
    duplicate = b'"evidence":{"a":' + json.dumps(evidence["a"]).encode() + b","
    reject(valid.replace(b'"evidence":{', duplicate, 1))
    rows[0]["chosen"] = 9
    reject(payload(rows, evidence, {}))
    rows[0]["chosen"] = 0
    evidence["a"]["beam"] *= 6
    reject(payload(rows, evidence, {}))
    evidence["a"]["beam"] = [["R", 1.01]]
    reject(payload(rows, evidence, {}))
    print("Boundary and malformed-input checks passed")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("index", type=Path)
    args = parser.parse_args()
    check(args.binary, args.index)
