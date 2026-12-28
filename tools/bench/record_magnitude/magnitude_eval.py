"""Pin paired inputs, capture parse and record receipts, and evaluate both projections."""

import argparse
import json
import subprocess
import sys
from pathlib import Path

from blake3 import blake3
from magnitude_cases import dump, sha
from magnitude_score import assess, summarize


def verify(path, digest):
    if sha(path.read_bytes()) != digest:
        raise RuntimeError(f"SHA-256 mismatch on {path}")


def compare(cases, out, binary, pdfium, script):
    out.mkdir(parents=True)
    truth = cases / "truth.json"
    pins = json.loads((cases / "pins.json").read_text())
    for key, path in [
        ("truth", truth),
        ("binary", binary),
        ("pdfium", pdfium),
        ("script", script),
    ]:
        verify(path, pins[key])
    docs = json.loads(truth.read_bytes())
    source = cases / "inputs"
    assert sorted(p.name for p in source.iterdir()) == [f"{d['id']}.html" for d in docs]
    for doc in docs:
        verify(source / (doc["id"] + ".html"), doc["html_sha256"])
    cli = [binary, "--library", out / "empty-library"]
    parsed = out / "parsed"
    parse = subprocess.run(  # noqa: S603 - executable and script digests checked above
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
    report_path = parsed / "librarian-parse.jsonl"
    receipts = [json.loads(line) for line in report_path.read_text().splitlines()]
    rows = {r["name"]: r for r in receipts}
    assert len(rows) == len(receipts) == len(docs)
    manifest = {}
    for doc in docs:
        key = doc["id"]
        receipt = rows[key]
        parsed_result = receipt["result"]
        assert receipt["status"] == "parsed" and parsed_result["attempts"] == 1
        assert not parsed_result.get("already_parsed")
        layout = parsed / (key + ".layout.json")
        layout_data = layout.read_bytes()
        layout_hash = blake3(layout_data).hexdigest()
        source_hash = blake3((source / (key + ".html")).read_bytes()).hexdigest()
        assert parsed_result["layout_blake3"] == layout_hash
        assert parsed_result["source_blake3"] == source_hash
        extracted = json.loads(layout_data)
        assert extracted["source_blake3"] == source_hash
        stats = extracted["document"]["stats"]
        assert not stats["unassigned_words"] and not stats["duplicated_words"]
        raw = subprocess.run(  # noqa: S603 - executable and script digests checked above
            [*cli, "records", layout, "--expect-layout", layout_hash],
            capture_output=True,
            check=True,
            timeout=90,
        ).stdout
        records = json.loads(raw)
        assert (
            records["layout_blake3"] == layout_hash
            and records["source_blake3"] == source_hash
        )
        (out / (key + ".records.json")).write_bytes(raw)
        manifest[key] = {
            "layout_blake3": layout_hash,
            "source_blake3": source_hash,
            "records_sha256": sha(raw),
            "note": parsed_result.get("note"),
            "source_words": stats["words"],
            "parsed_tables": len(records["tables"]),
        }
    (out / "frozen-records.json").write_bytes(dump(manifest))
    results = []
    by_doc = {}
    for doc in docs:
        key = doc["id"]
        report = out / (key + ".records.json")
        expected = manifest[key]
        verify(report, expected["records_sha256"])
        records = json.loads(report.read_bytes())
        raw = subprocess.run(  # noqa: S603 - executable and script digests checked above
            [sys.executable, "-B", script, report],
            capture_output=True,
            check=True,
            timeout=90,
        ).stdout
        verify(report, expected["records_sha256"])
        exp = json.loads(raw)
        assert exp["schema"] == "librarian-observations-experiment-v1"
        assert exp["layout_blake3"] == expected["layout_blake3"]
        (out / (key + ".observations.json")).write_bytes(raw)
        totals = assess(doc, records, exp["observations"])
        results.append((doc, totals))
        by_doc[key] = {**expected, "experiment_sha256": sha(raw), "counts": totals}
    verify(script, pins["script"])
    verify(binary, pins["binary"])
    final = {"pins": pins, "groups": summarize(results), "cases": by_doc}
    (out / "results.json").write_bytes(dump(final))
    print(sha(dump(final)))


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    for arg in ("cases", "output", "binary", "pdfium", "script"):
        parser.add_argument(arg, type=Path)
    p = parser.parse_args()
    compare(
        *(item.resolve() for item in (p.cases, p.output, p.binary, p.pdfium, p.script))
    )
