"""Frozen structured table transfer, aggregate only. Check all executable pins first."""

import argparse
import hashlib
import json
import subprocess
import sys
from collections import Counter, defaultdict
from decimal import Decimal, InvalidOperation
from pathlib import Path

from blake3 import blake3


def digest(data):
    return hashlib.sha256(data).hexdigest()


def dump(obj):
    return (json.dumps(obj, sort_keys=True, separators=(",", ":")) + "\n").encode("ascii")


def verify(path, expected):
    if digest(path.read_bytes()) != expected:
        raise ValueError(f"SHA-256 mismatch for {path.name}")


def address(p):
    return p["element"], p["page"], p["row"], p["col"]


def project(report, observations):
    # Occupancy includes every fragment and unlinked claim. A conflicting
    # primary row label, when present, prevents enrichment of that row.
    figures = []
    used = set()
    labels = defaultdict(set)
    for table in report["tables"]:
        paths = {c["col"]: c["path"] for c in table["columns"]}
        for row in table["records"]:
            texts = {c["col"]: c["text"] for c in row["cells"]}
            lc = row.get("label_col")
            label = texts.get(lc, "")
            key = (table["element"], table["page"], row["row"])
            if lc is not None:
                labels[key].add((lc, label))
            for f in row["figures"]:
                col = f["col"]
                used.update((*key, c) for c in [col, *f["parts"]])
                figures.append(
                    {
                        "element": key[0],
                        "page": key[1],
                        "row": key[2],
                        "col": col,
                        "path": paths.get(col, []),
                        "label_col": lc,
                        "label": label,
                        "decimal": f["decimal"],
                    }
                )
    addresses = Counter(map(address, observations))
    selected = []
    checks = Counter()
    for p in observations:
        key = address(p)
        if key in used:
            checks["already_claimed"] += 1
        elif addresses[key] != 1:
            checks["nonunique"] += 1
        elif labels[key[:3]] and labels[key[:3]] != {(p["label_col"], p["label"])}:
            checks["conflicting_label"] += 1
        else:
            selected.append(p)
    checks["added"] = len(selected)
    return {"ordinary": figures, "observations": observations, "union": figures + selected}, checks


def score(doc, report, observations):
    grid = doc["grid"]
    element = report["tables"][0]["element"] if len(report["tables"]) == 1 else None
    expected = {
        (r, c): Decimal(grid[r][c]) for r in range(1, len(grid)) for c in doc["quantity_columns"]
    }
    groups, checks = project(report, observations)
    out = Counter(
        {
            "tables": 1,
            "facts": len(expected),
            "controls": len(grid) * len(grid[0]) - len(expected),
            "negative_values": sum(x < 0 for x in expected.values()),
        }
    )
    out.update({"union_" + k: v for k, v in checks.items()})
    raw = {
        (row["row"], cell["col"]): cell["text"]
        for t in report["tables"]
        for row in t["records"]
        for cell in row["cells"]
    }
    out["raw_literal_cells"] = sum(
        raw.get((r, c)) == v for r, row in enumerate(grid) for c, v in enumerate(row)
    )
    accepted = {}
    for arm, proposals in groups.items():
        hits = set()
        stats = Counter()
        for p in proposals:
            if p["label_col"] is None or not p["label"].strip() or not any(p["path"]):
                stats["unlinked"] += 1
                continue
            stats["claims"] += 1
            r, c = p["row"], p["col"]
            coord = (r, c)
            if (
                element is None
                or p["element"] != element
                or p["page"] != 1
                or not (0 <= r < len(grid) and 0 <= c < len(grid[0]))
            ):
                stats["fp_structure"] += 1
            elif coord not in expected:
                stats["fp_control"] += 1
                if doc["domain"] == "mtcars" and grid[0][c] in ("vs", "am") and r:
                    stats["coded_categories"] += 1
            elif p["label_col"] != 0 or p["label"] != grid[r][0] or p["path"] != [grid[0][c]]:
                stats["fp_link"] += 1
            else:
                try:
                    value = Decimal(p["decimal"])
                    correct = value.is_finite() and value == expected[coord]
                except (InvalidOperation, ValueError, TypeError):
                    correct = False
                if not correct:
                    stats["fp_value"] += 1
                elif coord in hits:
                    stats["fp_duplicate"] += 1
                else:
                    hits.add(coord)
        stats["tp"] = len(hits)
        stats["fp"] = stats["claims"] - len(hits)
        stats["fn"] = len(expected) - len(hits)
        stats["negative_tp"] = sum(expected[k] < 0 for k in hits)
        stats["perfect"] = int(len(expected) == len(hits) == stats["claims"])
        assert stats["fp"] == sum(v for k, v in stats.items() if k.startswith("fp_"))
        out.update({arm + "_" + k: v for k, v in stats.items()})
        accepted[arm] = hits
    assert accepted["ordinary"] <= accepted["union"]
    out["new_matches"] = len(accepted["union"] - accepted["ordinary"])
    out["new_fp"] = out["union_fp"] - out["ordinary_fp"]
    return out


def rates(counts):
    out = dict(counts)
    for arm in ("ordinary", "observations", "union"):
        n = counts[arm + "_tp"]
        predictions = counts[arm + "_claims"]
        reference = counts["facts"]
        out[arm + "_precision"] = n / predictions if predictions else None
        out[arm + "_recall"] = n / reference if reference else None
        out[arm + "_f1"] = 2 * n / (reference + predictions) if reference + predictions else None
    return out


def run(root, out, binary, pdfium, script, pinfile):
    out.mkdir(parents=True)
    truth = root / "truth.json"
    pins = json.loads(pinfile.read_bytes())
    for key, path in [("truth", truth), ("binary", binary), ("pdfium", pdfium), ("script", script)]:
        verify(path, pins[key])
    docs = json.loads(truth.read_bytes())
    source = root / "inputs"
    names = [d["id"] + "." + d["format"] for d in docs]
    assert names == sorted(p.name for p in source.iterdir())
    for doc, filename in zip(docs, names, strict=True):
        verify(source / filename, doc["sha256"])
    cli = [binary, "--library", out / "library"]
    parsed = out / "parsed"
    parse = subprocess.run(  # noqa: S603 - caller-selected binary checked by digest
        [
            *cli,
            "parse",
            source,
            "--plain",
            "--furniture",
            "--words",
            "--jobs",
            "1",
            "--create-output",
            "--pdfium",
            pdfium,
            "-o",
            parsed,
            "--json",
        ],
        check=False,
        capture_output=True,
        timeout=600,
    )
    (out / "parse.stdout").write_bytes(parse.stdout)
    (out / "parse.stderr").write_bytes(parse.stderr)
    parse.check_returncode()
    receipts = [
        json.loads(line) for line in (parsed / "librarian-parse.jsonl").read_text().splitlines()
    ]
    rows = {r["name"]: r for r in receipts}
    assert len(rows) == len(receipts) == len(docs)
    manifest = {}
    for doc, filename in zip(docs, names, strict=True):
        key = doc["id"]
        receipt = rows[key]
        result = receipt["result"]
        assert (
            receipt["status"] == "parsed"
            and result["attempts"] == 1
            and not result.get("already_parsed")
        )
        layout = parsed / (key + ".layout.json")
        data = layout.read_bytes()
        layout_hash = blake3(data).hexdigest()
        source_hash = blake3((source / filename).read_bytes()).hexdigest()
        extracted = json.loads(data)
        assert result["layout_blake3"] == layout_hash
        assert result["source_blake3"] == source_hash == extracted["source_blake3"]
        stats = extracted["document"]["stats"]
        assert not stats["unassigned_words"] and not stats["duplicated_words"]
        raw = subprocess.run(  # noqa: S603 - caller-selected binary checked by digest
            [*cli, "records", layout, "--expect-layout", layout_hash],
            capture_output=True,
            check=True,
            timeout=90,
        ).stdout
        records = json.loads(raw)
        assert records["layout_blake3"] == layout_hash and records["source_blake3"] == source_hash
        (out / (key + ".records.json")).write_bytes(raw)
        manifest[key] = {
            "layout_blake3": layout_hash,
            "source_blake3": source_hash,
            "records_sha256": digest(raw),
            "has_note": bool(result.get("note")),
            "source_words": stats["words"],
            "parsed_tables": len(records["tables"]),
        }
    (out / "frozen-records.json").write_bytes(dump(manifest))
    by_doc = {}
    by_format = defaultdict(Counter)
    for doc in docs:
        key = doc["id"]
        report = out / (key + ".records.json")
        expected = manifest[key]
        verify(report, expected["records_sha256"])
        raw = subprocess.run(  # noqa: S603 - current interpreter and SHA-checked script
            [sys.executable, "-B", script, report], capture_output=True, check=True, timeout=90
        ).stdout
        verify(report, expected["records_sha256"])
        exp = json.loads(raw)
        assert exp["schema"] == "librarian-observations-experiment-v1"
        assert exp["layout_blake3"] == expected["layout_blake3"]
        assert exp["source_blake3"] == expected["source_blake3"]
        (out / (key + ".observations.json")).write_bytes(raw)
        counts = score(doc, json.loads(report.read_bytes()), exp["observations"])
        by_doc[key] = {**expected, "experiment_sha256": digest(raw), "metrics": rates(counts)}
        by_format[doc["format"]].update(counts)
    verify(script, pins["script"])
    verify(binary, pins["binary"])
    final = dump(
        {"pins": pins, "cases": by_doc, "formats": {k: rates(v) for k, v in by_format.items()}}
    )
    (out / "results.json").write_bytes(final)
    print(digest(final))


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    for name in ("root", "output", "binary", "pdfium", "script", "pins"):
        parser.add_argument(name, type=Path)
    args = parser.parse_args()
    run(
        *(
            p.resolve()
            for p in [args.root, args.output, args.binary, args.pdfium, args.script, args.pins]
        )
    )
