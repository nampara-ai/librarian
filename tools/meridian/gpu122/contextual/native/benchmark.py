"""Compare complete per-word decisions under the two implementations on archived evidence."""

import argparse
import hashlib
import json
import math
import platform
import sys
from pathlib import Path
from statistics import median
from time import perf_counter_ns
from zipfile import ZipFile

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import ranker  # noqa: E402
from replay import POLICY, digest, invoke, payload, reference  # noqa: E402

EVIDENCE = "13e5ba26798b5fc70b1e57d074fa4d0bf800b467fde0cfd063f55e3c6740a417"


def equal(result, expected):
    if result != expected:
        changed = [k for k in set(result) | set(expected) if result.get(k) != expected.get(k)]
        raise ValueError(f"{len(changed)} differing decisions. First IDs {sorted(changed)[:5]}")


def summarize(samples):
    return dict(
        median_ms=median(samples) / 1e6,
        p95_ms=sorted(samples)[math.ceil(0.95 * len(samples)) - 1] / 1e6,
        ns=samples,
    )


def run(args, rows, evidence, extra, expected, measure):
    inputs = payload(rows, evidence, extra)
    start = perf_counter_ns()
    language = ranker.Language(args.wordnet, args.glove, ranker.requested_words(rows, evidence))
    setup = perf_counter_ns() - start
    equal(ranker.select(rows, evidence, language, extra), expected)
    equal(invoke(args.binary, args.index, inputs), expected)
    equal(invoke(args.binary, args.index, payload(rows[::-1], evidence, extra)), expected)
    report = dict(
        n=len(rows),
        mismatches=0,
        reversed_mismatches=0,
        input_sha256=hashlib.sha256(inputs).hexdigest(),
        decisions_sha256=hashlib.sha256(json.dumps(expected, sort_keys=True).encode()).hexdigest(),
    )
    if not measure:
        return report
    py = []
    rs = []
    load = []
    first = []
    parse = []
    for i in range(7):
        for engine in ("rust", "python") if i % 2 else ("python", "rust"):
            if engine == "python":
                for _ in range(7):
                    start = perf_counter_ns()
                    predictions = ranker.select(rows, evidence, language, extra)
                    py.append(perf_counter_ns() - start)
                    equal(predictions, expected)
                    del predictions
            else:
                m = invoke(args.binary, args.index, inputs, 7)
                equal(m["decisions"], expected)
                rs.extend(m["times_ns"])
                load.append(m["load_ns"])
                parse.append(m["parse_ns"])
                first.append(m["first_ns"])
    return dict(
        **report,
        python=summarize(py),
        rust=summarize(rs),
        speedup=median(py) / median(rs),
        python_load_once_ms=setup / 1e6,
        rust_load=summarize(load),
        rust_first=summarize(first),
        rust_parse=summarize(parse),
        rust_words_per_second=1e9 * len(rows) / median(rs),
    )


def main():
    p = argparse.ArgumentParser(description=__doc__)
    for name in ("inputs", "evidence", "wordnet", "glove", "binary", "index", "output"):
        p.add_argument(name, type=Path)
    args = p.parse_args()
    for path, pin in (
        (args.inputs, reference.BUNDLE),
        (args.evidence, EVIDENCE),
        (Path(ranker.__file__), POLICY),
    ):
        ranker.verify(path, pin)
    with ZipFile(args.inputs) as z:
        rows = [
            r for r in reference.load(z.read("records.json")) if r["split"] in ("dev", "validation")
        ]
    with ZipFile(args.evidence) as z:

        def read(k):
            return reference.load(z.read(k + ".json"))

        pilot = read("pilot-evidence"), read("photo-evidence"), read("pilot-decisions")
        control = read("control-evidence"), read("control-recrop"), read("control-decisions")
        hist = read("historical-evidence"), read("historical-recrop"), read("historical-locked")
    combined = pilot[0] | control[0], pilot[1], pilot[2] | control[2]
    if len(rows) != 1200 or set(combined[0]) & set(hist[0]) or len(combined[0]) != 900:
        raise ValueError("Unexpected cohort")
    summary = dict(
        python_version=platform.python_version(),
        machine=platform.machine(),
        policy=POLICY,
        binary_sha256=digest(args.binary),
        index_sha256=digest(args.index),
        evidence=EVIDENCE,
    )
    for name, (observations, extra, expected) in (
        ("pilot", pilot),
        ("combined", combined),
        ("control", control),
        ("historical", hist),
    ):
        selected = [row for row in rows if row["id"] in observations]
        result = run(args, selected, observations, extra, expected, name in ("pilot", "combined"))
        print(name, result["n"], "identical", result.get("speedup", ""), flush=True)
        summary[name] = result
    with args.output.open("x") as f:
        json.dump(summary, f, indent=2)
        f.write("\n")


if __name__ == "__main__":
    main()
