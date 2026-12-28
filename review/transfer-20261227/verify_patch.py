"""Compare ordinary Markdown and non-BMP Unicode while keeping source text private."""
from collections import Counter
import json
from pathlib import Path
import subprocess


def supplementary(text):
    return "".join(c for c in text if ord(c) > 65535)


def analyze(before, after, source):
    a, b = before.read_text(), after.read_text()
    counts = dict(
        replacements_before=a.count("\ufffd"),
        replacements_after=b.count("\ufffd"),
        supplementary_before=len(supplementary(a)),
        supplementary_after=len(supplementary(b)),
        identical=int(a == b),
    )
    if source:
        reference = subprocess.check_output(
            ["pdftotext", "-layout", str(source), "-"]
        ).decode("utf-8")
        expected = supplementary(reference)
        observed = supplementary(b)
        counts.update(
            poppler_supplementary=len(expected),
            identical_sequence=int(expected == observed),
            same_counts=int(Counter(expected) == Counter(observed)),
            overlap=sum((Counter(expected) & Counter(observed)).values()),
        )
    return counts


def check(group):
    source_dir = Path("paired/corpus" if group == "paired" else group) / "pdfs"
    sources = sorted(source_dir.glob("*.pdf"))
    assert sources, group
    out = Counter(files=len(sources))
    for pdf in sources:
        md = pdf.with_suffix(".md").name
        before = Path("out/9c409af-fast") / group / md
        after = Path("out/fixed-fast") / group / md
        out.update(analyze(before, after, pdf if group in ("papers", "glyphs") else None))
    return dict(out)


if __name__ == "__main__":
    groups = ["court", "official", "finance", "paired", "glyphs"]
    if Path("papers/truth.json").exists():
        groups.append("papers")
    print(json.dumps({group: check(group) for group in groups}, indent=2))
