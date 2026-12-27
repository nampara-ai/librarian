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
from acquire_parsebench import DIGEST, DOCS, RESULTS
from public_pairs import markdown
from trial_parsebench import (
    GROUPS,
    LABEL_SHA256,
    PDF_SHA256,
    SUITE,
    digest,
    inputs,
    measurement,
    selected,
    verified_scorer,
)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--repo", type=Path, required=True)
    p.add_argument("--data", type=Path, required=True)
    p.add_argument("--cache", type=Path, required=True)
    p.add_argument("--jobs", type=int, default=2)
    args = p.parse_args()
    if args.jobs not in range(1, 5):
        p.error("use 1 to 4 workers")
    verified_scorer(args.repo.resolve())
    sys.path.insert(0, str(args.repo.resolve() / "tools/bench"))
    sys.path.insert(0, str(args.repo.resolve() / SUITE / "pbeval"))
    from parse_bench.test_cases.loader import load_test_cases
    from parsebench import half

    data = args.data.resolve()
    answer = dict(
        published_revision=RESULTS,
        document_revision=DOCS,
        label_revision=acquire.REVISION,
        pipeline="nutrient_dws_agentic",
        normalization="off",
        input_sha256=DIGEST,
    )
    for part in DIGEST:
        groups = [g for g in GROUPS if g.startswith(part)]
        paths = set().union(*(inputs(data, g) for g in groups))
        acquire.verify_documents(data, args.cache, part, paths)
        records, _ = markdown(args.cache, part, paths)
        submitted = hashlib.sha256()
        for page in sorted(paths):
            submitted.update(str(page).encode() + b"\0" + bytes.fromhex(digest(data / page)))
        if submitted.hexdigest() != PDF_SHA256[part]:
            raise ValueError(f"Unmatched document bytes in {part}")
        print(f"{len(paths)} identical {part} PDFs", file=sys.stderr, flush=True)
        for group in groups:
            metric, size, expected_n = GROUPS[group]
            if (
                hashlib.sha256((data / (group + ".jsonl")).read_bytes()).hexdigest()
                != LABEL_SHA256[group]
            ):
                raise ValueError("unexpected labels")
            with tempfile.TemporaryDirectory() as td:
                tmp = Path(td)
                (tmp / "docs").symlink_to(data / "docs")
                (tmp / (group + ".jsonl")).write_text(
                    "".join(line.rstrip("\n") + "\n" for _, line in selected(data, group))
                )
                cases = load_test_cases(tmp)
                lookup = {f.stem: f for f in inputs(data, group)}
                keys = [c.test_id.split("/")[-1] for c in cases]
                if len(keys) != size or set(keys) != lookup.keys():
                    raise ValueError("mismatched cases")
                tasks = (
                    (c, lookup[k], metric, records[part + "/" + k], None)
                    for c, k in zip(cases, keys, strict=True)
                )
                with ProcessPoolExecutor(max_workers=args.jobs) as pool:
                    scores = [x for x, _ in pool.map(measurement, tasks)]
                answer[group] = dict(metric=metric)
                for split in ("dev", "hold", "full"):
                    vals = [
                        v
                        for k, v in zip(keys, scores, strict=True)
                        if v is not None and (split == "full" or half(lookup[k]) == split)
                    ]
                    answer[group][split] = dict(n=len(vals), score=sum(vals) / len(vals))
                if answer[group]["full"]["n"] != expected_n:
                    raise ValueError("unexpected applicability count")
                print(group, answer[group]["full"], file=sys.stderr, flush=True)
    print(json.dumps(answer, indent=2))


if __name__ == "__main__":
    main()
