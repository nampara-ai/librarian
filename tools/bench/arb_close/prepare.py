"""Build a separate reference for paired, displaced and incomplete fiscal rows."""

# This local benchmark uses the operator-provided Poppler and curl binaries.
# All subprocess calls use fixed executable names and argv without a shell.
# ruff: noqa: S603, S607

import json
import re
import subprocess
import sys
from bisect import bisect_right
from html import unescape
from pathlib import Path

import pymupdf as pdf
from blake3 import blake3

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from forensic_final.prepare import printed, render  # noqa: E402
from forensic_issuers.prepare import amount as normal_amount  # noqa: E402
from forensic_issuers.prepare import compact, fingerprint, norm, require, sha

MANIFEST = Path(__file__).with_name("inputs.json")
__all__ = ["amount", "norm", "printed", "require", "sha", "fingerprint", "MANIFEST"]


def amount(s):
    """Read decimal fractions with an implicit zero in either sign."""
    return normal_amount(re.sub(r"^(\$?\(?)\.(\d+\)?)$", r"\g<1>0.\2", s))


def poppler(src, n):
    def run(option):
        return subprocess.check_output(
            ["pdftotext", "-q", "-f", str(n), "-l", str(n), option, src, "-"], text=True
        )

    rows = [compact(line) for line in run("-layout").splitlines() if compact(line)]
    boxes = []
    pattern = (
        r'<word xMin="([-.\d]+)" yMin="([-.\d]+)" xMax="([-.\d]+)" yMax="([-.\d]+)">(.*?)</word>'
    )
    for a, b, c, d, t in re.findall(pattern, run("-bbox")):
        boxes.append(((float(a) + float(c)) / 2, (float(b) + float(d)) / 2, unescape(t)))
    require(bool(boxes), "No Poppler word positions")
    return rows, boxes, src, str(n)


def reference(page, s, plain, positions, src, n):
    lines = []
    for w in sorted(page.get_text("words"), key=lambda w: w[1]):
        if not lines or w[1] - lines[-1][0][1] > 3.5:
            lines.append([])
        lines[-1].append(w)
    cuts = s["cuts"]
    header = False
    rows = []
    i = 0
    k = 0
    while i < len(lines):
        count = s["joins"].get(str(i), 1)
        line = [w for group in lines[i : i + count] for w in sorted(group)]
        line = [
            w
            for w in line
            if not (
                w[0] < cuts[0]
                and len(w[4]) == 1
                and w[4].isalpha()
                and any(
                    len(v[4]) > 1
                    and w[4] in v[4]
                    and v[0] - 0.1 <= w[0]
                    and v[2] + 0.1 >= w[2]
                    and abs(w[1] - v[1]) < 0.1
                    for v in line
                )
            )
        ]
        i += count
        fields = [[] for _ in range(len(cuts) + 1)]
        for w in line:
            fields[bisect_right(cuts, (w[0] + w[2]) / 2)].append(w)
        ss = ["".join(w[4] for w in f) for f in fields[1:]]
        years = [re.findall(r"(?<!\d)20\d\d(?!\d)", v) for v in ss]
        if years == [[yr] for yr in s["years"]]:
            require(any(compact("".join(ss)) in t for t in plain), "Unsupported header")
            header = True
            continue
        if not s["y"][0] < line[0][1] < s["y"][1]:
            continue
        # A row of printed dashes contributes absence checks for each year.
        absent = all(re.fullmatch(r"\$?[-\u2013\u2014]", v) for v in ss)
        if not absent and not any(re.search(r"\d", v) for v in ss):
            continue
        label = " ".join(w[4] for w in fields[0])
        require(header and any(c.isalpha() for c in label), f"Row {i} lacks account or years")
        full = compact("".join(w[4] for w in line))
        # Account and all values must match the same contiguous stretch of
        # Poppler transcription. Displaced text can occupy up to three lines.
        matches = [
            (start, length)
            for start in range(k, len(plain))
            for length in range(1, min(3, len(plain) - start) + 1)
            if "".join(plain[start : start + length]) == full
        ]
        require(matches, f"Row transcription disagreement at {i}")
        k = sum(matches[0])
        digits = [w for field in fields[1:] for w in field if any(c.isdigit() for c in w[4])]
        if absent:
            digits = [w for field in fields[1:] for w in field if w[4] != "$"]
        low = min((w[1] + w[3]) / 2 for w in digits)
        high = max((w[1] + w[3]) / 2 for w in digits)
        values = []
        boxes = []
        blank = []
        for j, (text, field) in enumerate(zip(ss, fields[1:], strict=True), 1):
            # The second extractor must place the same value in each lane,
            # including a true vacancy. Omit isolated currency symbols here.
            tokens = sorted(
                (x, word)
                for x, y, word in positions
                if bisect_right(cuts, x) == j and low - 5 <= y <= high + 5
            )
            t = "".join(v for _, v in tokens)
            if compact(t).removeprefix("$") != compact(text).removeprefix("$") and any(
                low - 5 <= y <= high + 5 and "\t" in word for _, y, word in positions
            ):
                # Embedded tabs can collapse multiple cells into one Poppler box.
                # Verify the original text again using a physical crop of this cell.
                x = round(cuts[j - 1])
                w = round((cuts + [page.rect.width])[j]) - x
                t = subprocess.check_output(
                    [
                        "pdftotext",
                        "-q",
                        "-f",
                        n,
                        "-l",
                        n,
                        "-r",
                        "72",
                        "-x",
                        str(x),
                        "-y",
                        str(round(low) - 5),
                        "-W",
                        str(w),
                        "-H",
                        str(round(high) - round(low) + 10),
                        "-layout",
                        src,
                        "-",
                    ],
                    text=True,
                )
            require(
                compact(t).removeprefix("$") == compact(text).removeprefix("$"),
                f"Independent lane mismatch row {i}, column {j}, {text!r} vs {t!r}",
            )
            if not field:
                blank.append(j - 1)
                values.append(None)
                boxes.append([0, 0, 0, 0])
                continue
            values.append(amount(text))
            core = [w for w in field if w[4] != "$"]
            boxes.append(
                [
                    round(v, 2)
                    for v in (
                        min(w[0] for w in core),
                        min(w[1] for w in core),
                        max(w[2] for w in core),
                        max(w[3] for w in core),
                    )
                ]
            )
        rows.append(dict(label=label, values=values, boxes=boxes, blank=blank))
    require(rows and header, "No rows")
    return rows


def build(root, sources):
    (root / "raw").mkdir(parents=True, exist_ok=True)
    (root / "pdfs").mkdir()
    out = {}
    for name, s in sources.items():
        src = root / "raw" / s["file"]
        if not src.exists():
            subprocess.run(
                [
                    "curl",
                    "-fsSL",
                    "--max-time",
                    "90",
                    "--max-filesize",
                    "7800000",
                    s["url"],
                    "-o",
                    src,
                ],
                check=True,
            )
        require(sha(src.read_bytes()) == s["sha256"], "Source digest mismatch")
        n = s["page"]
        transcript = poppler(src, n)
        dest = root / "pdfs" / (name + ".pdf")
        with pdf.open(src) as doc, pdf.open() as one:
            data = reference(doc[n - 1], s, *transcript)
            one.insert_pdf(doc, from_page=n - 1, to_page=n - 1, links=False)
            one.save(dest, garbage=2, deflate=True, no_new_id=True)
        raster = render(src, n)
        if render(dest, 1) != raster:
            dest.unlink()
            subprocess.run(["pdfseparate", "-f", str(n), "-l", str(n), src, dest], check=True)
            # pdfseparate generates fresh identifiers in the final trailer.
            # Normalize this field after the xref, retaining every object offset.
            data_bytes = dest.read_bytes()
            prefix, mark, trailer = data_bytes.rpartition(b"trailer")
            start, field, rest = trailer.partition(b"/ID [")
            _, end, suffix = rest.rpartition(b"] /Root ")
            require(mark and field and end and b"startxref" in suffix, "Unknown trailer")
            tag = sha(prefix).encode("ascii")[:32]
            ids = b"<" + tag + b"> <" + tag + b">"
            dest.write_bytes(prefix + mark + start + field + ids + end + suffix)
        with pdf.open(dest) as one:
            require(len(one) == 1 and render(dest, 1) == raster, "Changed rendering")
            require(reference(one[0], s, *poppler(dest, 1)) == data, "Changed reference")
        out[name] = dict(
            rows=data,
            years=s["years"],
            raster_sha256=raster,
            source_blake3=blake3(dest.read_bytes()).hexdigest(),
        )
    return out


if __name__ == "__main__":
    work = Path(sys.argv[1])
    manifest = json.loads(MANIFEST.read_bytes())
    truth = build(work, manifest["sources"])
    require(fingerprint(truth) == manifest["lock"], "Wrong answer digest")
    (work / "truth.json").write_text(json.dumps(truth, sort_keys=True, indent=2) + "\n")
