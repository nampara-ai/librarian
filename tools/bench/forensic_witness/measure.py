"""Score every registered row on selected physical pages of complete annual reports."""

import argparse
import json
from collections import Counter, defaultdict
from pathlib import Path

import context  # noqa: I001
import score

ledger = context.ledger
reader = context.reader


def read(path):
    return json.loads(path.read_bytes())


def keys(name, root):
    inputs = context.HERE.parent / ("instance_" + name) / "inputs.json"
    manifest = read(inputs)
    answers = read(root / "truth.json")
    anchors = read(root / "label_boxes.json")
    score.require(
        score.fingerprint(answers) == manifest.get("truth", manifest.get("lock"))
        and score.fingerprint(anchors) == manifest.get("label_boxes", manifest.get("label_lock"))
        and anchors.keys() == answers.keys(),
        "Unregistered evidence",
    )
    return manifest, answers, anchors


def grade(study, root, trial, cache):
    manifest, answers, anchors = keys(study, root)
    cache.mkdir(mode=0o700)
    results = defaultdict(Counter)
    stats = Counter()
    seen = set()
    receipts = {}
    for name, spec in manifest["sources"].items():
        score.require(
            reader.sha(trial / "pdfs" / (name + ".pdf")) == spec["sha256"], "Source changed"
        )
        _, h, doc = context.read_one(trial, name)
        rep = read(trial / (name + ".report"))
        receipt = read(trial / (name + ".receipt"))
        index = ledger.build(doc, rep, h)
        score.require(
            ledger.digest(rep) == receipt["projection"]
            and ledger.digest(index) == receipt["index"]
            and receipt["reader"] == reader.sha(Path(context.__file__)),
            "Changed extraction",
        )
        stats.update(
            documents=1,
            pages=receipt["pages"],
            words=receipt["words"],
            limits=receipt["limits"],
            rows=receipt["rows"],
        )
        ids = (
            [name]
            if name in answers
            else [name + "@" + str(p + 1) for p in range(len(spec["panels"]))]
        )
        pages = {p["number"]: p for p in doc["pages"]}
        for off, key in enumerate(ids):
            pn = spec["page"] + off
            score.require(key not in seen, "Duplicate target")
            seen.add(key)
            rows = [r for r in index["rows"] if r["page"] == pn]
            part = score.grade(answers[key], anchors[key], pages[pn]["words"], rows)
            results["total"].update(part)
            results["opening" if off == 0 else "continuation"].update(part)
            target = [t for t in rep["tables"] + rep["withheld"] if t["page"] == pn]
            if part["missing"] or part["unknown_label"] or part["held"]:
                print(
                    key,
                    pn,
                    dict(part),
                    [(t["id"], len(t["rows"]), t["review"]) for t in target],
                    flush=True,
                )
        receipts[name] = {
            k: receipt[k] for k in ("pages", "words", "base", "projection", "index", "limits")
        }
        # Cache the exact source words needed for subsequent independent tests.
        focus = set(range(spec["page"], spec["page"] + len(ids)))
        window = focus | {p + d for p in focus for d in (-1, 1)}
        mini = dict(
            source_blake3=doc["source_blake3"], pages=[v for n, v in pages.items() if n in window]
        )
        (cache / (name + ".json")).write_bytes(ledger.wire(dict(doc=mini, ids=ids, h=h)))
    score.require(answers.keys() == seen, "Unscored input")
    return dict(
        study=study,
        counts=results,
        stats=stats,
        receipts=receipts,
        script=reader.sha(Path(__file__)),
        reader=reader.sha(Path(context.__file__)),
        scorer=reader.sha(Path(score.__file__)),
        inputs=ledger.digest(manifest),
    )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("study")
    for k in ("root", "trial", "cache"):
        parser.add_argument(k, type=Path)
    a = parser.parse_args()
    result = grade(a.study, a.root, a.trial, a.cache)
    print(result["counts"]["total"], result["stats"])
    (a.cache / "summary.json").write_text(json.dumps(result, indent=2, sort_keys=True) + "\n")
