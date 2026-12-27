"""Analyze cached development Markdown and layout JSON. No parser or network access."""
import argparse
import hashlib
import importlib.metadata as metadata
import json
import math
from pathlib import Path
import re
import statistics
import sys
import unicodedata
from collections import defaultdict
from typing import NamedTuple

from rapidfuzz.fuzz import ratio

sys.dont_write_bytecode = True


def titles(text):
    return re.findall(r"^#{1,6} +(.+)", text, re.M)


def normalized(text):
    return "".join(c for c in unicodedata.normalize("NFKC", text).casefold() if c.isalnum())


def graph(reference, candidates, threshold=85):
    return [
        [i for i, value in enumerate(candidates) if value and ratio(label, value) >= threshold]
        for label in reference
    ]


def matched(links):
    """Maximum cardinality one-to-one assignment, with no preference for input order."""
    owners = {}

    def assign(ref, seen):
        for candidate in links[ref]:
            if candidate in seen:
                continue
            seen.add(candidate)
            if candidate not in owners or assign(owners[candidate], seen):
                owners[candidate] = ref
                return True
        return False

    for ref in range(len(links)):
        assign(ref, set())
    return len(owners)


class Candidate(NamedTuple):
    text: str
    words: frozenset


def disjoint(links, candidates):
    """Maximum number of labels whose candidate word sets can all coexist."""
    choices = []
    for keys in links:
        options = {candidates[i].words for i in keys if candidates[i].words}
        if options:
            choices.append(sorted(options, key=len))
    choices.sort(key=len)
    best = 0

    def walk(i, used, count):
        nonlocal best
        if count + len(choices) - i <= best:
            return
        if i == len(choices):
            best = count
            return
        for words in choices[i]:
            if words.isdisjoint(used):
                walk(i + 1, used | words, count + 1)
        walk(i + 1, used, count)

    walk(0, frozenset(), 0)
    return best


def proposals(elements, words):
    """Generate alternatives from source geometry, with no reference text as input."""
    def block(e):
        return Candidate(normalized(e["text"]), frozenset(e.get("words", [])))

    def joined(group):
        return Candidate("".join(x.text for x in group), frozenset().union(*(x.words for x in group)))

    def printed(ids):
        return Candidate(normalized(" ".join(words[i]["text"] for i in ids)), frozenset(ids))

    def runs(ids, gap=False):
        lines = defaultdict(list)
        for i in sorted(ids):
            lines[words[i]["line"]].append(i)
        for line in sorted(lines):
            current = []
            for i in sorted(lines[line], key=lambda j: words[j]["bbox"]["x"]):
                if gap and current:
                    a, b = words[current[-1]], words[i]
                    space = b["bbox"]["x"] - a["bbox"]["x"] - a["bbox"]["w"]
                    if space > 2 * max(a["size"], b["size"]):
                        yield current
                        current = []
                current.append(i)
            if current:
                yield current

    material = [e for e in elements if e["text"].strip()]
    formed = [block(e) for e in material]
    yield "classifiable_blocks", [block(e) for e in material if e["role"] in ("heading", "paragraph", "list_item")]
    yield "all_formed_blocks", formed
    consecutive = [
        joined(formed[i:i + n]) for n in (2, 3) for i in range(len(formed) - n + 1)
    ]
    yield "plus_consecutive_2_or_3", formed + consecutive

    # Return to the formed-block baseline for the independent geometric path.
    source = [e for e in material if e["role"] in ("heading", "paragraph", "list_item")]
    geometries = formed + [
        printed(ids) for e in source for ids in runs(e.get("words", []))
    ]
    yield "plus_lines_within_block", geometries
    geometries = geometries + [
        printed(ids) for e in source for ids in runs(e.get("words", []), gap=True)
    ]
    yield "plus_wide_horizontal_gaps", geometries
    across = list(runs({i for e in source for i in e.get("words", [])}, gap=True))
    geometries = geometries + [printed(row) for row in across]
    yield "plus_reassembled_source_lines", geometries
    wraps = []
    for a, b in zip(across, across[1:]):
        u, v = words[a[0]], words[b[0]]
        size = max(u["size"], v["size"])
        if (size > 0 and min(u["size"], v["size"]) >= 0.8 * size
                and abs(u["bbox"]["x"] - v["bbox"]["x"]) <= size
                and 0.5 * size <= v["baseline"] - u["baseline"] <= 2.5 * size):
            wraps.append(printed(a + b))
    yield "plus_aligned_two_line_wraps", geometries + wraps


def decompose(evaluator, truth, output):
    score, structure = evaluator.evaluate_heading_level(truth, output)
    if score is None:
        return None
    if not titles(output):
        return (1.0, 1.0, 0.0, 0.0)
    trees = [
        evaluator._parse_markdown_structure(evaluator.convert_to_markdown_with_html_tables(s))
        for s in (truth, output)
    ]
    scale = max(evaluator._count_nodes(t) for t in trees)

    def distance(tag):
        class TextForTag(evaluator.HeadingConfig):
            def rename(self, a, b):
                if a.tag != b.tag:
                    return 1.0
                return self._normalized_distance(a.text or "", b.text or "") if a.tag == tag else 0.0

        return evaluator.APTED(*trees, TextForTag(True)).compute_edit_distance() / scale

    # Average the marginal text penalties in both insertion orders. Each
    # APTED call optimizes its own edit path, so the two costs can interact.
    total, shape = 1 - score, 1 - structure
    heading, body = distance("heading"), distance("content")
    split = (total, shape, (heading - shape + total - body) / 2, (body - shape + total - heading) / 2)
    assert math.isclose(sum(split[1:]), total, abs_tol=1e-10)
    return split


def summarize(rows):
    names = ("total", "structure", "heading_text", "content_text")
    refs, preds, hits = (sum(row[i] for row in rows) for i in range(3))
    scored = [row for row in rows if row[3] is not None]
    losses = [row[3] for row in scored]

    def loss(group, denominator):
        return {name: sum(x[i] for x in group) / denominator for i, name in enumerate(names)}

    groups = {}
    for name, condition in (("all_titles_match", True), ("some_title_mismatch", False)):
        part = [x for a, b, m, x in scored if (a == b == m) == condition]
        groups[name] = {"pages": len(part), "contribution_to_full_mean_loss": loss(part, len(scored))}
    return {
        "title_matching": {
            "references": refs, "predictions": preds, "matches": hits,
            "precision": hits / preds, "recall": hits / refs, "f1": 2 * hits / (refs + preds),
            "predictions_on_reference_empty_pages": sum(b for a, b, _, _ in rows if not a),
        },
        "scored_pages": len(scored),
        "mhs": 1 - statistics.mean(x[0] for x in losses),
        "mhs_s": 1 - statistics.mean(x[1] for x in losses),
        "mean_loss": loss(losses, len(scored)),
        "partition": groups,
    }


def main():
    args = argparse.ArgumentParser(description=__doc__)
    args.add_argument("--root", type=Path, default=Path(__file__).resolve().parents[1])
    args.add_argument("--before", type=Path, help="Baseline Markdown directory")
    args.add_argument("--after", type=Path, help="Candidate Markdown directory")
    args.add_argument("--layouts", type=Path, help="Cached word-level layouts directory")
    args.add_argument("--output", type=Path, default=Path(__file__).with_name("aggregate.json"))
    options = args.parse_args()
    root = options.root
    benchmark = root / "od"
    sys.path.insert(0, str(benchmark / "src"))
    import evaluator_heading_level as evaluator

    states = {"before": options.before or root / "hbuild/initial", "after": options.after or root / "hbuild/eval4"}
    layouts = options.layouts or root / "bench-raw/paddle/md"
    hashes = defaultdict(hashlib.sha256)
    seen = defaultdict(list)
    counts = defaultdict(lambda: {
        "matches": 0,
        "word_disjoint_matches": 0,
        "word_disjoint_exact_normalized": 0,
        "all_references_recoverable_pages": 0,
        "distinct_nonempty_candidates_on_scored_pages": 0,
    })

    def read(group, path):
        blob = path.read_bytes()
        hashes[group].update(hashlib.sha256(blob).digest())
        return blob.decode("utf-8")

    for n in range(1, 201, 2):
        key = f"0103{n:010d}"
        assert int(key) % 2
        report = json.loads(read("odd_layouts", layouts / f"{key}.layout.json"))
        if report["summary"]["ocr_pages"] != 0:
            continue
        assert len(report["pages"]) == 1
        truth = read("reference", benchmark / "ground-truth/markdown" / f"{key}.md")
        reference = [normalized(x) for x in titles(truth) if normalized(x)]
        for state, folder in states.items():
            md = read(state, folder / f"{key}.md")
            predicted = [normalized(x) for x in titles(md) if normalized(x)]
            hits = matched(graph(reference, predicted))
            seen[state].append((len(reference), len(predicted), hits, decompose(evaluator, truth, md)))
        if reference:
            for key, candidates in proposals(report["document"]["elements"], report["pages"][0]["words"]):
                choices = [c.text for c in candidates]
                links = graph(reference, choices)
                exact = disjoint(graph(reference, choices, 100), candidates)
                counts[key]["word_disjoint_exact_normalized"] += exact
                counts[key]["distinct_nonempty_candidates_on_scored_pages"] += len(set(choices) - {""})
                one_to_one = matched(links)
                exclusive = disjoint(links, candidates)
                assert exact <= exclusive <= one_to_one
                counts[key]["matches"] += one_to_one
                counts[key]["word_disjoint_matches"] += exclusive
                counts[key]["all_references_recoverable_pages"] += exclusive == len(reference)

    assert len(seen["after"]) == 79, "Expected the frozen development captures"
    for name in ("evaluator_heading_level.py", "converter_markdown_table.py"):
        read("evaluator_sources", benchmark / "src" / name)
    result = {
        "scope": {"odd_development_pages": 100, "zero_ocr_pages": len(seen["after"])},
        "environment": {"python": sys.version.split()[0], **{p: metadata.version(p) for p in ("apted", "rapidfuzz")}},
        "input_sha256": {k: h.hexdigest() for k, h in hashes.items()},
        "before": summarize(seen["before"]),
        "after": summarize(seen["after"]),
        "candidate_recall": counts,
    }
    options.output.write_text(json.dumps(result, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
