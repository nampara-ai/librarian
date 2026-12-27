"""Cross-check native training/evaluation inputs against two sealed benchmarks.

Outputs aggregate overlap counts. PDF raw bytes and nontrivial normalized page
text are compared with SHA-256. Original names in the annotation XML and the
archives' enumerated stems are checked separately. Numeric IDs are not proof
of distinct sources. Image-only page equivalence requires another check.
"""

import itertools
import json
import re
import unicodedata
from argparse import ArgumentParser
from pathlib import Path

from prepare_icdar import fitz, sha, text_id


def name(s):
    stem = unicodedata.normalize("NFKC", Path(s).stem).casefold()
    # Same source grouping rule as tools/bench/parsebench.py
    return re.sub(r"(?:[\s_-]*(?:page|pg|p)[\s_-]*\d+)+(?:[\s_-].*)?$", "", stem) or stem


def load(split, folder, files, check_pdf):
    output = dict(raw_sha256=set(), page_text_sha256=set(), original_name=set(), archive_name=set())
    counts = dict(documents=0, pages=0, unhashable_text=0, extracted_pages=0)
    for p, xml_name, expected_sha in files:
        digest = sha(p.read_bytes())
        if expected_sha is not None and digest != expected_sha:
            raise ValueError("changed source in " + split)
        output["raw_sha256"].add(digest)
        output["original_name"].add(name(xml_name or p.name))
        archive = p.name.removeprefix(split + "-") if check_pdf else p.name
        output["archive_name"].add(name(archive))
        counts["documents"] += 1
        with fitz.open(p) as doc:
            if doc.needs_pass:
                raise ValueError("password required")
            for page in doc:
                counts["pages"] += 1
                digest = text_id(page)
                if digest:
                    output["page_text_sha256"].add(digest)
                else:
                    counts["unhashable_text"] += 1
    if check_pdf:
        for line in (folder / "labels.jsonl").read_text().splitlines():
            row = json.loads(line)
            digest = sha((folder / row["pdf"]).read_bytes())
            if digest != row["sha256"]:
                raise ValueError("changed page in " + split)
            output["raw_sha256"].add(digest)
            counts["extracted_pages"] += 1
    counts["distinct"] = {k: len(v) for k, v in output.items()}
    return counts, output


def main():
    ap = ArgumentParser(description=__doc__)
    ap.add_argument("--input", type=Path, default=Path("."))
    ap.add_argument("--dp", type=Path, default=Path("../bench/pdfs"))
    ap.add_argument("--pb", type=Path, default=Path("../../pbtrial/data"))
    ap.add_argument("--out", type=Path, default=Path("overlap.json"))
    a = ap.parse_args()
    fitz.TOOLS.mupdf_display_errors(False)
    fitz.TOOLS.mupdf_display_warnings(False)
    datasets = {}
    totals = {}
    for split in ["train", "evaluation"]:
        folder = a.input / split
        files = [
            (folder / "pdfs" / (r["id"] + ".pdf"), r["xml_name"], r["sha256"])
            for r in json.loads((folder / "manifest.json").read_bytes())
        ]
        totals[split], datasets[split] = load(split, folder, files, True)
    paths = set()
    for group in ["table", "text_content", "text_formatting"]:
        for line in (a.pb / (group + ".jsonl")).read_text().splitlines():
            if line.strip():
                paths.add(a.pb / json.loads(line)["pdf"])
    for split, group_files, expected_count in [
        ("dp", sorted(a.dp.glob("*.pdf")), 200),
        ("pb", sorted(paths), 1010),
    ]:
        if len(group_files) != expected_count:
            raise ValueError("unexpected number of paths")
        if not all(p.is_file() for p in group_files):
            raise ValueError("incomplete dataset " + split)
        totals[split], datasets[split] = load(
            split, None, ((p, None, None) for p in group_files), False
        )
    comparisons = {
        a + "__" + b: {key: len(datasets[a][key] & datasets[b][key]) for key in datasets[a]}
        for a, b in itertools.combinations(datasets, 2)
    }
    report = dict(
        totals=totals,
        overlap=comparisons,
        pymupdf=fitz.__version__,
        text_rule="SHA-256 of NFKC casefolded alphanumeric page text, minimum 40 characters",
    )
    a.out.write_text(json.dumps(report, indent=2) + "\n")
    print(comparisons)
    if any(
        any(row[k] for k in ["raw_sha256", "page_text_sha256", "original_name"])
        for pair, row in comparisons.items()
        if pair.startswith("train__")
    ):
        raise SystemExit("possible training overlap")


if __name__ == "__main__":
    main()
