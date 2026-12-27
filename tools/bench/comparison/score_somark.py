"""Offline aggregate diagnostics on the locked SoMark sample.

Use the DP-Bench Python environment. See SOMARK.md for definitions.
Attribution: SoMark, DocParsingBench (2026), ODC-BY,
https://huggingface.co/datasets/SoMarkAI/DocParsingBench
"""
import argparse
import hashlib
import json
import re
import sys
import unicodedata
from collections import Counter
from pathlib import Path

from bs4 import BeautifulSoup
from rapidfuzz.distance import Levenshtein

MANIFEST = "e707509582ab0234ee56172da0f5e08512da520fc28ca889034017d029eff6cf"
HEAD = re.compile(r"^ {0,3}#{1,6}[ \t]+(.+?)\s*$", re.MULTILINE)
DIGIT = re.compile(r"(?<!\d)[+−-]?\d+(?:[.,]\d+)*%?")
LINK = re.compile(r"!?\[([^\]\n]*)\]\([^\n)]*\)")


def sha(data):
    return hashlib.sha256(data).hexdigest()


def clean(text):
    text = unicodedata.normalize("NFKC", text).casefold()
    text = LINK.sub(r"\1", text)
    return re.sub(r"[*_`~]", "", text)


def token(text):
    return "".join(clean(text).split())


def features(md, as_html):
    soup = BeautifulSoup(as_html(md), "html.parser")
    text = clean(soup.get_text(" "))
    headings = [token(h.get_text(" ")) for h in soup.find_all(re.compile(r"^h[1-6]$"))]
    headings.extend(token(s) for s in HEAD.findall(soup.get_text(" ")))
    tables = soup.find_all("table")
    cells, rows = [], []
    for table in tables:
        for row in table.find_all("tr"):
            if row.find_parent("table") is not table:
                continue
            parts = []
            for cell in row.find_all(["th", "td"], recursive=False):
                value = token(cell.get_text(" "))
                parts.append((cell.get("rowspan", "1"), cell.get("colspan", "1"), value))
                if value:
                    cells.append(value)
            if any(v for _, _, v in parts):
                rows.append(tuple(parts))
    return dict(chars="".join(c for c in text if c.isalnum()),
                numbers=Counter(DIGIT.findall(text)), headings=Counter(h for h in headings if h),
                table_cells=Counter(cells), table_rows=Counter(rows), table_count=len(tables))


def compare(truth, pred):
    result = dict(text_similarity=Levenshtein.normalized_similarity(truth["chars"], pred["chars"]))
    for key in ("numbers", "headings", "table_cells", "table_rows"):
        a, b = truth[key], pred[key]
        result[key] = (a.total(), b.total(), (a & b).total())
    result["table_pages"] = (int(bool(truth["table_count"])), int(bool(pred["table_count"])),
                             int(bool(truth["table_count"] and pred["table_count"])))
    return result


def summarize(pages):
    out = dict(pages=len(pages), text_similarity=sum(p["text_similarity"] for p in pages) / len(pages))
    for key in ("numbers", "headings", "table_cells", "table_rows", "table_pages"):
        a, b, hit = map(sum, zip(*(p[key] for p in pages), strict=True))
        out[key] = dict(reference=a, predicted=b, matched=hit,
                        f1=2 * hit / (a + b) if a + b else None)
    return out


def measure(sample, records, folder, as_html):
    ids = {r["key"] for r in records}
    if {p.stem for p in folder.glob("*.md")} != ids:
        raise ValueError("Missing or extra Markdown predictions")
    results = []
    digest = hashlib.sha256()
    outputs = []
    for r in records:
        stem = r["key"]
        gold = (sample / "labels" / f"{stem}.md").read_bytes()
        pdf = (sample / "pdfs" / f"{stem}.pdf").read_bytes()
        if sha(gold) != r["label_sha256"] or sha(pdf) != r["pdf_sha256"]:
            raise ValueError("Source or reference changed")
        pred = (folder / f"{stem}.md").read_bytes()
        outputs.append(sha(pred))
        digest.update(stem.encode() + b"\0" + bytes.fromhex(outputs[-1]))
        results.append(compare(features(gold.decode(), as_html), features(pred.decode(), as_html)))
    return dict(markdown_sha256=digest.hexdigest(), **summarize(results)), outputs


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--repo", type=Path, default=Path("."))
    ap.add_argument("--sample", type=Path, default=Path("sample"))
    ap.add_argument("--before", type=Path)
    ap.add_argument("--after", type=Path, required=True)
    args = ap.parse_args()
    sys.path.insert(0, str(args.repo.resolve() / "tools/bench"))
    import score
    raw = (args.sample / "manifest.json").read_bytes()
    if sha(raw) != MANIFEST:
        raise ValueError("Sample manifest differs from locked baseline")
    doc = json.loads(raw)
    report = dict(source=doc["source"], revision=doc["revision"], manifest_sha256=MANIFEST,
                  scorer_sha256=sha(Path(__file__).read_bytes()),
                  markdown_parser_sha256=sha(Path(score.__file__).read_bytes()))
    report["after"], outputs = measure(args.sample, doc["records"], args.after, score.tables_to_html)
    if args.before:
        report["before"], before = measure(args.sample, doc["records"], args.before, score.tables_to_html)
        report["markdown_changed"] = sum(a != b for a, b in zip(before, outputs, strict=True))
    print(json.dumps(report, indent=2, allow_nan=False))


if __name__ == "__main__":
    main()
