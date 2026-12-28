"""Reconstruct a cross-period panel of headerless cash flow statements."""

# Public source URLs and fixed local validation commands.
# ruff: noqa: S603, S607

import json
import subprocess
import sys
from pathlib import Path

import pymupdf as pdf
from blake3 import blake3

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from instance_pages.prepare import fingerprint, poppler, reference, render, require, sha  # noqa: E402

MANIFEST = Path(__file__).with_name("inputs.json")


class PhysicalWords:
    """Separate a closing amount parenthesis from an adjacent currency sign."""

    def __init__(self, page):
        self.page = page

    def get_text(self, kind):
        require(kind == "words", "Expected native words")
        result = []
        for word in self.page.get_text(kind):
            if word[4] != ")$":
                result.append(word)
                continue
            raw = self.page.get_text("rawdict")
            glyphs = [
                c
                for block in raw["blocks"]
                for line in block.get("lines", [])
                for span in line["spans"]
                for c in span["chars"]
                if c["bbox"][0] >= word[0] - 0.01
                and c["bbox"][2] <= word[2] + 0.01
                and abs(c["bbox"][1] - word[1]) < 0.01
            ]
            require(
                [g["c"] for g in glyphs] == [")", "$"]
                and glyphs[0]["bbox"][2] < glyphs[1]["bbox"][0],
                "Unresolved signs",
            )
            result.extend((*g["bbox"], g["c"], *word[5:]) for g in glyphs)
        return result


def read(page, panel, years, transcript):
    return reference(PhysicalWords(page), panel, years, transcript)


def build(root, sources):
    (root / "raw").mkdir(exist_ok=True, parents=True)
    (root / "pdfs").mkdir()
    truth = {}
    labels = {}
    for name, s in sources.items():
        src = root / "raw" / (name + ".pdf")
        if not src.is_file():
            subprocess.run(
                [
                    "curl",
                    "-fsSL",
                    "--max-filesize",
                    "23000000",
                    "--max-time",
                    "90",
                    s["url"],
                    "-o",
                    src,
                ],
                check=True,
            )
        require(sha(src.read_bytes()) == s["sha256"], "Source changed")
        start = s["page"]
        parts = s["panels"]
        dest = root / "pdfs" / src.name
        with pdf.open(src) as doc, pdf.open() as sliced:
            sliced.insert_pdf(doc, from_page=start - 1, to_page=start + len(parts) - 2, links=False)
            sliced.save(dest, garbage=2, deflate=True, no_new_id=True)
        key = blake3(dest.read_bytes()).hexdigest()
        with pdf.open(src) as doc, pdf.open(dest) as sliced:
            require(len(sliced) == len(parts), "Missing page")
            for index, panel in enumerate(parts):
                page = start + index
                ref = f"{name}@{index + 1}"
                if panel.get("carry"):
                    require(
                        index == 1
                        and not parts[index - 1].get("carry")
                        and panel["cuts"] == parts[index - 1]["cuts"],
                        "Unbounded continuation",
                    )
                raster = render(src, page)
                require(render(dest, index + 1) == raster, "Changed rendering " + ref)
                rows, anchors = read(doc[page - 1], panel, s["years"], poppler(src, page))
                require(
                    (rows, anchors)
                    == read(sliced[index], panel, s["years"], poppler(dest, index + 1)),
                    "Changed slice " + ref,
                )
                truth[ref] = dict(
                    years=s["years"], rows=rows, raster_sha256=raster, source_blake3=key
                )
                labels[ref] = anchors
    return truth, labels


if __name__ == "__main__":
    work = Path(sys.argv[1])
    manifest = json.loads(MANIFEST.read_bytes())
    truth, labels = build(work, manifest["sources"])
    for key, data in [("truth", truth), ("label_boxes", labels)]:
        require(fingerprint(data) == manifest[key], "Unexpected " + key + " digest")
        (work / (key + ".json")).write_text(json.dumps(data, sort_keys=True, indent=2) + "\n")
