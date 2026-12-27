"""In-memory, source-clustered uncertainty and diagnostics for a full v1 rescore.

The public Markdown is pinned by score_published.py. Every metric uses the same
v1 rules, adapter and offline settings for both systems. Never export page data.
"""

import hashlib
import json
import math
from collections import defaultdict

DIAGNOSTICS = {
    "table": ("grits_con", "table_record_match"),
    "text_formatting": (
        "normalized_title_accuracy",
        "normalized_text_styling",
        "normalized_latex",
        "normalized_code_block",
    ),
    "text_content": ("normalized_order", "normalized_text_correctness"),
}


def markdown(directory, part, pages):
    from acquire_parsebench import DIGEST, RESULTS

    path = directory / ("nut" + part + ".jsonl")
    combined = path.read_bytes()
    if hashlib.sha256(combined).hexdigest() != DIGEST[part]:
        raise ValueError("Public output differs from pinned revision")
    result = {}
    for line in combined.splitlines():
        row = json.loads(line)
        key = row["request"]["example_id"]
        text = row["output"]["markdown"]
        if key in result or not text:
            raise ValueError("Missing or repeated prediction")
        result[key] = text
    if set(result) != {part + "/" + p.stem for p in pages}:
        raise ValueError("Public output IDs differ from inputs")
    return result, dict(revision=RESULTS, sha256=DIGEST[part], pipeline="nutrient_dws_agentic")


def score(job):
    from scoretext import measure

    case, path, metric, candidate, reference = job
    left, right = (measure((case, path, md, False))[1] for md in (candidate, reference))
    return path, left, right


class Pairs:
    def __init__(self, group, metric):
        self.names = (metric, *DIAGNOSTICS[group])
        self.values = defaultdict(list)
        self.unpaired = defaultdict(int)

    def append(self, path, left, right):
        from parsebench import document

        for name in self.names:
            a, b = left.get(name), right.get(name)
            if a is None and b is None:
                continue
            if name != self.names[0] and (a is None or b is None):
                self.unpaired[name] += 1
                continue
            if a is None or b is None or not math.isfinite(a) or not math.isfinite(b):
                raise ValueError("Metric eligibility mismatch or non-finite score: " + name)
            self.values[name].append((document(path), a, b))
        return left.get(self.names[0])

    def report(self):
        import numpy as np

        stats = {}
        for name, rows in self.values.items():
            n = len(rows)
            stats[name] = dict(
                n=n,
                candidate=math.fsum(r[1] for r in rows) / n,
                published=math.fsum(r[2] for r in rows) / n,
            )
        target = self.names[0]
        clusters = defaultdict(list)
        for key, a, b in self.values[target]:
            clusters[key].append(a - b)
        # Draw source IDs with replacement, preserving repeated pages and the
        # original page-weighted estimator. Bound temporary array size.
        sums = np.array([math.fsum(clusters[k]) for k in sorted(clusters)])
        counts = np.array([len(clusters[k]) for k in sorted(clusters)])
        rng = np.random.default_rng(20261227)
        draws = []
        for _ in range(100):
            index = rng.integers(0, len(sums), size=(100, len(sums)))
            draws.append(sums[index].sum(axis=1) / counts[index].sum(axis=1))
        diffs = [a - b for _, a, b in self.values[target]]
        wins, losses = sum(d > 1e-9 for d in diffs), sum(d < -1e-9 for d in diffs)
        return dict(
            metrics=stats,
            unpaired_diagnostics=dict(self.unpaired),
            target=target,
            source_groups=len(sums),
            wins=wins,
            losses=losses,
            ties=len(diffs) - wins - losses,
            difference=math.fsum(diffs) / len(diffs),
            draws=10000,
            interval95=np.quantile(np.concatenate(draws), [0.025, 0.975]).tolist(),
        )
