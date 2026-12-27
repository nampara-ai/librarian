#!/usr/bin/env python3
"""Distill adjacent-word boundaries from verified offline teacher transcripts.

fit takes synthetic training rows from the Rust table_teacher example. No text,
filenames or document-specific coordinates enter the tree. evaluate consumes
a frozen tree and separate truth files. audit reports source IDs for inspection.
"""
import argparse
import json
import unicodedata
from collections import Counter, defaultdict
from hashlib import sha256
from pathlib import Path


def norm(text):
    return "".join(unicodedata.normalize("NFKC", text).split())


def rows(path):
    seen = set()
    with path.open() as stream:
        for line in stream:
            item = json.loads(line)
            if item["id"] in seen:
                raise ValueError("duplicate page")
            seen.add(item["id"])
            yield item


def cells(elements):
    table = {}
    for n, element in enumerate(elements or []):
        for cell in element.get("cells", []):
            for i in cell.get("words", []):
                if i in table:
                    raise ValueError("duplicate assignment")
                table[i] = n, cell["row"], cell["col"]
    return table


def matrix(elements):
    if not elements or len(elements) != 1:
        return None
    grid = {(c["row"], c["col"]): norm(c["text"]) for c in elements[0].get("cells", [])}
    if not grid:
        return None
    return [[grid.get((r, c), "") for c in range(max(c for _, c in grid) + 1)]
            for r in range(max(r for r, _ in grid) + 1)]


def visual_lines(words):
    groups = []
    for i in sorted(range(len(words)), key=lambda k: words[k]["baseline"]):
        word = words[i]
        y = word["baseline"]
        if (not y or word.get("hidden") or word.get("rotated") or
                word.get("excluded") or not norm(word["text"])):
            continue
        if not groups or abs(groups[-1][0] - y) > .25 * word["size"]:
            groups.append((y, []))
        groups[-1][1].append(i)
    for _, group in groups:
        yield sorted(group, key=lambda k: words[k]["bbox"]["x"])


def pairs(words):
    for line in visual_lines(words):
        for i, j in zip(line, line[1:], strict=False):
            a, b = words[i], words[j]
            box = a["bbox"]
            scale = max(1., (a["size"] + b["size"]) * .5)
            gap = (b["bbox"]["x"] - box["x"] - box["w"]) / scale
            yield i, j, [gap, int(any(c.isnumeric() for c in a["text"])),
                         int(any(c.isnumeric() for c in b["text"]))]


def labels(path):
    src = json.loads(path.read_text())
    return [[norm(s) for s in row] for row in src]


def classify(node, features):
    while len(node) > 1:
        k, threshold, left, right = node
        node = left if features[k] <= threshold else right
    return node[0]


def fit(args):
    from sklearn.tree import DecisionTreeClassifier
    inputs, targets = [], []
    stats = Counter()
    for page in rows(args.data):
        stats["pages"] += 1
        ref = labels(args.truth / (page["id"] + ".json"))
        teacher = page["teacher"]
        words = page["words"]
        owners = cells(teacher)
        if matrix(teacher) != ref or len(owners) != len(words):
            stats["discarded"] += 1
            continue
        stats["verified"] += 1
        for i, j, x in pairs(words):
            if owners[i][:2] != owners[j][:2]:
                continue
            boundary = owners[i] != owners[j]
            stats["boundary" if boundary else "interior"] += 1
            # Compress whitespace between cells to simulate tighter columns.
            # Preserve the real within-cell spacings under each augmentation.
            for shrink in (1., .5, .25, .125):
                inputs.append([x[0] * (shrink if boundary else 1.), *x[1:]])
                targets.append(int(boundary))
    if stats["verified"] < 4 or len(set(targets)) != 2:
        raise ValueError("too few verified tables or boundary classes")
    tree = DecisionTreeClassifier(max_depth=3, min_samples_leaf=12, random_state=7)
    model = tree.fit(inputs, targets).tree_

    def pack(n):
        if model.children_left[n] == -1:
            return [round(float(model.value[n][0][1]), 8)]
        return [int(model.feature[n]), float(model.threshold[n]),
                pack(model.children_left[n]), pack(model.children_right[n])]

    out = dict(schema=1, features=["gap_em", "left_numeric", "right_numeric"],
               provenance="LightOnOCR 3, synthetic ledgers, source checked",
               training=dict(stats), tree=pack(0))
    print(json.dumps(out, indent=2))


def geometric_truth(words, source):
    def contains(box, x, y):
        return (box["x"] <= x <= box["x"] + box["w"] and
                box["y"] <= y <= box["y"] + box["h"])

    result = {}
    frames = [(t, c) for t, tbl in enumerate(source["tables"]) for c in tbl["cells"]]
    for i, w in enumerate(words):
        bb = w["bbox"]
        x, y = bb["x"] + bb["w"] / 2, bb["y"] + bb["h"] / 2
        hits = [(t, c) for t, c in frames if contains(c["bbox"], x, y)]
        if len(hits) == 1:
            t, cell = hits[0]
            if norm(w["text"]) in norm(cell["text"]):
                result[i] = t, cell["row"], cell["col"]
    return result


def synthetic_truth(words, ref):
    out = {}
    lines = list(visual_lines(words))
    if len(lines) != len(ref):
        return {}
    for r, (line, row) in enumerate(zip(lines, ref, strict=True)):
        ids = iter(line)
        for c, expected in enumerate(row):
            found = ""
            while len(found) < len(expected):
                i = next(ids, None)
                if i is None:
                    return {}
                found += norm(words[i]["text"])
                out[i] = 0, r, c
            if found != expected:
                return {}
        if next(ids, None) is not None:
            return {}
    return out


def decisions(page, node):
    """Find repeated columns of numeric pairs, including absent native tables."""
    fast = cells(page["fast"])
    words = page["words"]
    runs = list(pairs(words))
    # Require the same two right edges on at least three nearby printed
    # lines. Limit the comparison window even for pathological input.
    candidates = []
    for i, j, x in runs:
        if min(x[1:]) and classify(node, x) >= .95:
            a, b = words[i]["bbox"], words[j]["bbox"]
            candidates.append((i, words[i]["baseline"], a["x"] + a["w"], b["x"] + b["w"]))

    alerts = set()
    for k, (i, y, end1, end2) in enumerate(candidates):
        em = max(1., words[i]["size"])
        lines = {round((z - y) / em) for _, z, left, right in candidates[max(0, k-64):k+65]
                 if abs(y-z) <= 6 * em and abs(end1-left) <= .5 * em and abs(end2-right) <= .5 * em}
        if len(lines) >= 3:
            alerts.add(i)
    for i, j, x in runs:
        native = None
        if i in fast and j in fast and fast[i][0] == fast[j][0]:
            native = fast[i] != fast[j]
        yield i, j, native, classify(node, x) >= .5, i in alerts and not native, x[0] >= 1.


def audit_pages(path):
    if path.suffix == ".jsonl":
        yield from rows(path)
        return
    report = json.loads(path.read_text())
    if "pages" not in report or "document" not in report:
        raise ValueError("supply a Librarian layout JSON created with --words")
    by_page = defaultdict(list)
    for e in report["document"]["elements"]:
        by_page[e["page"]].append(e)
    for page in report["pages"]:
        yield dict(id=page["number"], words=page["words"], fast=by_page[page["number"]],
                   source_blake3=report["source_blake3"])


def evaluate(args):
    node = json.loads(args.model.read_text())["tree"]
    counts = Counter()
    for page in rows(args.data):
        counts["pages"] += 1
        path = args.truth / (page["id"] + ".json")
        source = json.loads(path.read_text())
        if isinstance(source, dict) and not source["usable"]:
            counts["bad_annotation_pages"] += 1
            continue
        predictions = list(decisions(page, node))
        words = page["words"]
        if isinstance(source, list):
            ref = labels(path)
            counts["exact_tables"] += matrix(page["fast"]) == ref
            owners = synthetic_truth(words, ref)
        else:
            owners = geometric_truth(words, source)
        counts["pages_with_alerts"] += any(v[4] for v in predictions)
        counts["words"] += len(words)
        counts["assigned"] += len(owners)
        scored = 0
        for i, j, native, student, alert, gap in predictions:
            counts["alerts"] += alert
            if i not in owners or j not in owners or owners[i][:2] != owners[j][:2]:
                counts["unscorable_alerts"] += alert
                continue
            target = owners[i] != owners[j]
            scored += 1
            counts["boundaries"] += target
            counts["student_errors"] += student != target
            counts["gap_errors"] += gap != target
            counts["missing_native"] += native is None
            counts["native_errors"] += native != target
            counts["native_fusions"] += native is False and target
            counts["correct_alerts"] += alert and target
            counts["correct_missing_alerts"] += alert and target and native is None
            counts["correct_fusion_alerts"] += alert and target and native is False
            counts["false_alerts"] += alert and not target
            if native is not None:
                counts["covered"] += 1
                counts["covered_native_errors"] += native != target
                counts["covered_student_errors"] += student != target
                counts["covered_gap_errors"] += gap != target
            if native is None:
                counts["missing_student_errors"] += student != target
        counts["pairs"] += scored
        counts["pages_scored"] += bool(scored)
    print(json.dumps(dict(model_sha256=sha256(args.model.read_bytes()).hexdigest(),
                          counts=dict(counts)), indent=2))


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("action", choices=["fit", "evaluate", "audit"])
    ap.add_argument("data", type=Path, help="JSONL from table_teacher")
    ap.add_argument("--truth", type=Path, help="label directory, fit or evaluate")
    ap.add_argument("--model", type=Path, help="frozen student JSON, evaluate or audit")
    args = ap.parse_args()
    if args.action != "audit" and not args.truth:
        ap.error("missing --truth")
    if args.action != "fit" and not args.model:
        ap.error("missing --model")
    if args.action == "fit":
        fit(args)
    elif args.action == "evaluate":
        evaluate(args)
    else:
        node = json.loads(args.model.read_text())["tree"]
        for page in audit_pages(args.data):
            flags = [dict(words=[i, j], reason="possible_fusion" if native is False else "missing_boundary")
                     for i, j, native, _, alert, _ in decisions(page, node) if alert]
            print(json.dumps(dict(id=page["id"], review=flags, source_blake3=page.get("source_blake3"))))


if __name__ == "__main__":
    main()
