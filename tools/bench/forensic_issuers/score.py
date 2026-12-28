"""Measure dated, signed ownership and independent physical amount support."""

import argparse
import json
import re
from collections import Counter, defaultdict
from decimal import Decimal
from pathlib import Path

from blake3 import blake3
from prepare import MANIFEST, amount, fingerprint, norm, require, sha


def year(path, years):
    seen = set(re.findall(r"(?<!\d)[12]\d{3}(?!\d)", " ".join(path)))
    if len(seen) == 1 and seen.issubset(years):
        return next(iter(seen))
    return None


def evidence(words, ids, box, value):
    if not ids or len(ids) != len(set(ids)):
        return False
    x0, y0, x1, y1 = box
    printed = []
    for i in ids:
        w = words[i]
        s = w["text"].strip()
        if s == "$":
            continue
        b = w["bbox"]
        x = b["x"] + b["w"] / 2
        y = b["y"] + b["h"] / 2
        if not (x0 - 1 <= x <= x1 + 1 and y0 - 1 <= y <= y1 + 1):
            return False
        printed.append((x, s))
    try:
        v = amount("".join(s for _, s in sorted(printed)))
        return v is not None and Decimal(v) == value
    except ValueError:
        return False


def page(doc, words, report):
    c = Counter(
        pages=1,
        eligible=0,
        negative=0,
        exact=0,
        negative_exact=0,
        wrong=0,
        multiple=0,
        unassigned=0,
        wrong_polarity=0,
        sign_flip_only=0,
        exact_supported=0,
        emitted=0,
        duplicate_extras=0,
        nonunique_targets=0,
        at_dash=0,
        outside=0,
        missing_reference=0,
        reused_reference=0,
        exact_with_year_alone=0,
    )
    # Locate numeric cores even for incomplete and wrong owner claims.
    locations = {}
    for row in doc["rows"]:
        for value, box in zip(row["values"], row["boxes"], strict=True):
            if value is None:
                continue
            x0, y0, x1, y1 = box
            for i, w in enumerate(words):
                if not any(c.isdigit() for c in w["text"]):
                    continue
                b = w["bbox"]
                if x0 <= b["x"] + b["w"] / 2 <= x1 and y0 <= b["y"] + b["h"] / 2 <= y1:
                    require(i not in locations, "Conflicting reference boxes")
                    locations[i] = (tuple(box), Decimal(value))
    c.update(
        physical_unlocated=0,
        physical_wrong_polarity=0,
        physical_amount_agrees=0,
        physical_wrong_value=0,
    )
    expected = {}
    markers = set()
    labels = Counter(norm(r["label"]) for r in doc["rows"])
    for row in doc["rows"]:
        label = norm(row["label"])
        for yr, v, box in zip(doc["years"], row["values"], row["boxes"], strict=True):
            if labels[label] > 1:
                c["nonunique_targets"] += int(v is not None)
            elif v is None:
                markers.add((label, yr))
            else:
                expected[label, yr] = (Decimal(v), box)
    c["eligible"] = len(expected)
    c["dash_slots"] = len(markers)
    got = defaultdict(list)
    used = Counter()
    for t in report["tables"]:
        require(t["page"] == 1, "Expected single-page results")
        for row in t["rows"]:
            for col, s, ids in zip(t["columns"], row["values"], row["word_ids"], strict=True):
                if s is None:
                    continue
                require(isinstance(s, str) and Decimal(s).is_finite(), "Bad value")
                require(
                    all(type(i) is int and 0 <= i < len(words) for i in ids), "Bad word reference"
                )
                c["missing_reference"] += int(not ids)
                c["emitted"] += 1
                used.update(ids)
                digit_ids = {i for i in ids if any(c.isdigit() for c in words[i]["text"])}
                candidates = {locations.get(i) for i in digit_ids}
                if None in candidates or len(candidates) != 1:
                    c["physical_unlocated"] += 1
                else:
                    _, printed = next(iter(candidates))
                    c["physical_amount_agrees"] += int(printed == Decimal(s))
                    c["physical_wrong_value"] += int(printed != Decimal(s))
                    c["physical_wrong_polarity"] += int(printed * Decimal(s) < 0)
                k = norm(row["label"]), year(col, doc["years"])
                if k in expected:
                    got[k].append((Decimal(s), ids, col))
                elif k in markers:
                    c["at_dash"] += 1
                else:
                    c["outside"] += 1
    c["reused_reference"] = sum(n > 1 for n in used.values())
    states = {}
    for k, (v, box) in expected.items():
        c["negative"] += int(v < 0)
        claims = got[k]
        if not claims:
            state = "unassigned"
        elif len(claims) > 1:
            state = "multiple"
            c["duplicate_extras"] += len(claims) - 1
        else:
            s, ids, path = claims[0]
            if s == v:
                state = "exact"
                c["negative_exact"] += int(v < 0)
                c["exact_supported"] += int(
                    all(used[i] == 1 for i in ids) and evidence(words, ids, box, v)
                )
                c["exact_with_year_alone"] += int(len(path) == 1 and norm(path[0]) == k[1])
            else:
                state = "wrong"
                c["wrong_polarity"] += int(v * s < 0)
                c["sign_flip_only"] += int(s == -v)
        c[state] += 1
        states[k] = state
    require(
        sum(c[k] for k in ("unassigned", "multiple", "exact", "wrong")) == c["eligible"],
        "Target accounting",
    )
    require(
        c["eligible"] - c["unassigned"] + c["duplicate_extras"] + c["outside"] + c["at_dash"]
        == c["emitted"],
        "Emission accounting",
    )
    return c, states


def evaluate(root, key, layouts, reports):
    for folder, extension in (
        (root / "pdfs", ".pdf"),
        (layouts, ".layout.json"),
        (reports, ".json"),
    ):
        require(
            {p.name for p in folder.glob("*" + extension)} == {s + extension for s in key},
            "Source inventory",
        )
    log = (layouts / "librarian-parse.jsonl").read_bytes()
    receipts = list(map(json.loads, log.splitlines()))
    by = {r["name"]: r for r in receipts}
    require(len(by) == len(receipts) and set(by) == set(key), "Input receipts")
    totals = Counter()
    rows = {}
    paths = {}
    ids = {}
    for stem, doc in sorted(key.items()):
        raw = (layouts / (stem + ".layout.json")).read_bytes()
        payload = (reports / (stem + ".json")).read_bytes()
        layout = json.loads(raw)
        report = json.loads(payload)
        event = by[stem]
        res = event["result"]
        require(
            event["status"] == "parsed"
            and res["attempts"] == 1
            and not res.get("note")
            and not res.get("already_parsed"),
            "Fresh read required",
        )
        require(
            doc["source_blake3"]
            == layout["source_blake3"]
            == report["source_blake3"]
            == res["source_blake3"]
            == blake3((root / "pdfs" / (stem + ".pdf")).read_bytes()).hexdigest(),
            "Mixed inputs",
        )
        require(
            report["layout_blake3"] == res["layout_blake3"] == blake3(raw).hexdigest(),
            "Mixed layouts",
        )
        require(
            not any(layout["summary"][k] for k in ("ocr_pages", "model_calls", "structure_pages")),
            "Native source expected",
        )
        stats = layout["document"]["stats"]
        require(
            stats["unassigned_words"] == stats["duplicated_words"] == 0
            and stats["chars_in"] - stats["hyphens_removed"] == stats["chars_out"],
            "Word accounting",
        )
        (p,) = layout["pages"]
        rows[stem], states = page(doc, p["words"], report)
        totals.update(rows[stem])
        paths.update({(stem, *k): v for k, v in states.items()})
        ids[stem] = sha(raw), sha(payload)
    return dict(
        total=totals, by_page=rows, log_sha256=sha(log), artifacts_sha256=fingerprint(ids)
    ), paths


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("root", type=Path)
    cli.add_argument("--arm", action="append", nargs=3, required=True)
    args = cli.parse_args()
    key = json.loads((args.root / "truth.json").read_bytes())
    require(fingerprint(key) == json.loads(MANIFEST.read_bytes())["lock"], "Changed reference")
    arms = {}
    paired = {}
    base = None
    for name, layouts, reports in args.arm:
        require(name not in arms, "Duplicate arm")
        arms[name], current = evaluate(args.root, key, Path(layouts), Path(reports))
        if base is None:
            base, current_base = name, current
        else:
            require(arms[name]["log_sha256"] == arms[base]["log_sha256"], "Use common layouts")
            paired[name] = Counter(f"{v}_to_{current[k]}" for k, v in current_base.items())
    print(
        json.dumps(
            dict(
                arms=arms,
                reference=base,
                paired=paired,
                truth_sha256=fingerprint(key),
                scorer_sha256=sha(Path(__file__).read_bytes()),
            ),
            sort_keys=True,
            indent=2,
        )
    )


if __name__ == "__main__":
    main()
