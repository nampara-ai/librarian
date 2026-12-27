"""Rescore published Agentic Markdown on Librarian's exact ParseBench v1 labels.

Run inside the frozen ParseBench Python environment. Only read normalized output.
The two models share the adapter, table conversion, flags and aggregation.
"""
import argparse
import hashlib
import json
import sys
import tempfile
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

import acquire_parsebench as acquire
from trial_parsebench import GROUPS, LABEL_SHA256, SUITE, inputs, measurement, selected

RESULTS = "201e7101eea84c7f04e5d71076c1e7b989a7a589"
DOCS = "2805a1d940f95a203e0ae4b88be9934f7765b3fc"
DIGEST = {"table": "ecd2e4e104b2adc75e849cb172758c0b87f554abcb207410534a9dd41775367f",
          "text": "638182b8a84b9fe7f62356963646c58bf065fb800d0ddb28c4114ba95064c612"}


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--repo", type=Path, required=True)
    p.add_argument("--data", type=Path, required=True)
    p.add_argument("--cache", type=Path, required=True)
    p.add_argument("--jobs", type=int, default=2)
    args = p.parse_args()
    args.cache.mkdir(exist_ok=True, parents=True)
    sys.path.insert(0, str(args.repo.resolve() / "tools/bench"))
    sys.path.insert(0, str(args.repo.resolve() / SUITE / "pbeval"))
    from parse_bench.test_cases.loader import load_test_cases
    from parsebench import half

    data = args.data.resolve()
    acquire.TREE = acquire.TREE.replace(acquire.REVISION, DOCS)
    answer = dict(published_revision=RESULTS, document_revision=DOCS, label_revision=acquire.REVISION,
                  pipeline="nutrient_dws_agentic", normalization="off", input_sha256=DIGEST)
    for part, expected in DIGEST.items():
        path = args.cache / ("nut" + part + ".jsonl")
        if not path.exists():
            path.write_bytes(acquire.retrieve("https://huggingface.co/datasets/llamaindex/"
                f"ParseBench-results/resolve/{RESULTS}/results/nutrient_dws_agentic/{part}.jsonl"))
        if hashlib.sha256(path.read_bytes()).hexdigest() != expected:
            raise ValueError("changed public records")
        records = {}
        for line in path.read_text().splitlines():
            item = json.loads(line)
            key = item["request"]["example_id"]
            if key in records or not item["output"]["markdown"]:
                raise ValueError("duplicate or incomplete results")
            records[key] = item["output"]["markdown"]
        groups = [g for g in GROUPS if g.startswith(part)]
        paths = set().union(*(inputs(data, g) for g in groups))
        if {part + "/" + f.stem for f in paths} != records.keys():
            raise ValueError("unmatched page IDs")
        tree = acquire.tree(part)
        same = sum(str(f) in tree and acquire.valid((data / f).read_bytes(), tree[str(f)]) for f in paths)
        if same != len(paths):
            raise ValueError(f"unmatched document bytes in {part}: {same} of {len(paths)} confirmed")
        print(f"{same} identical {part} PDFs", file=sys.stderr, flush=True)
        for group in groups:
            metric, size, expected_n = GROUPS[group]
            if hashlib.sha256((data / (group + ".jsonl")).read_bytes()).hexdigest() != LABEL_SHA256[group]:
                raise ValueError("unexpected labels")
            with tempfile.TemporaryDirectory() as td:
                tmp = Path(td)
                (tmp / "docs").symlink_to(data / "docs")
                (tmp / (group + ".jsonl")).write_text("".join(line.rstrip("\n") + "\n" for _, line in selected(data, group)))
                cases = load_test_cases(tmp)
                lookup = {f.stem: f for f in inputs(data, group)}
                keys = [c.test_id.split("/")[-1] for c in cases]
                if len(keys) != size or set(keys) != lookup.keys():
                    raise ValueError("mismatched cases")
                tasks = ((c, lookup[k], metric, records[part + "/" + k], None)
                         for c, k in zip(cases, keys, strict=True))
                with ProcessPoolExecutor(max_workers=args.jobs) as pool:
                    scores = [x for x, _ in pool.map(measurement, tasks)]
                answer[group] = dict(metric=metric)
                for split in ("dev", "hold", "full"):
                    vals = [v for k, v in zip(keys, scores, strict=True) if v is not None and
                            (split == "full" or half(lookup[k]) == split)]
                    answer[group][split] = dict(n=len(vals), score=sum(vals)/len(vals))
                if answer[group]["full"]["n"] != expected_n:
                    raise ValueError("unexpected applicability count")
                print(group, answer[group]["full"], file=sys.stderr, flush=True)
    print(json.dumps(answer, indent=2))


if __name__ == "__main__":
    main()
