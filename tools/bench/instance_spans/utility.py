"""Verify changing service class ownership in two independent utility schedules."""

import io
import json
import sys
from pathlib import Path

from blake3 import blake3
from reportlab.pdfgen.canvas import Canvas


def make(split):
    f = io.BytesIO()
    pdf = Canvas(f, pagesize=(700, 390), invariant=1)
    pdf.setFont("Times-Roman", 11)
    pdf.drawString(27, 364, "Statement of municipal billings")
    pdf.drawString(27, 343, "Adjustments for selected meters")
    edges = (142, 224, 312, 393, 482, 571, 652)
    parents = ("Water", "Power")
    leaves = ("Retail", "Office", "Factory", "Village", "Retail", "Office")
    pdf.setFont("Times-Bold", 10)
    for start, end, name in [(0, split, parents[0]), (split, len(leaves), parents[1])]:
        pdf.drawCentredString((edges[start] + edges[end]) / 2, 316, name)
    pdf.drawString(28, 307, "District")
    for j, name in enumerate(leaves):
        pdf.drawCentredString((edges[j] + edges[j + 1]) / 2, 299, name)
    pdf.setFont("Times-Roman", 11)
    amounts = []
    empty = []
    for r, area in enumerate(
        ("Lenox", "Grove", "Burke", "Alden", "Marion", "Forbes", "Shaw", "Walker", "Beech", "Walsh")
    ):
        y = 274 - 23 * r
        pdf.drawString(28, y, area)
        for j, leaf in enumerate(leaves):
            left, right = edges[j : j + 2]
            val = 7811 + 115 * r + 337 * j + 109 * r * j
            debit = (r + j * 2) % 4 != 0
            raw = f"{val:,}.00"
            cell = dict(
                label=area,
                path=[parents[int(j >= split)], leaf],
                pos=[1, r, j],
                box=[left, 390 - y - 13, right, 390 - y + 6],
            )
            if (j + 2 * r) % 13 == 7:
                empty.append(cell)
                continue
            text = raw if debit else f"({raw})"
            pdf.drawCentredString((left + right) / 2, y, text)
            amounts.append(
                dict(
                    **cell,
                    printed=text,
                    decimal=("" if debit else "-") + str(val) + ".00",
                    negative=not debit,
                )
            )
    pdf.showPage()
    pdf.save()
    raw = f.getvalue()
    return raw, dict(
        source_blake3=blake3(raw).hexdigest(), pages=[dict(amounts=amounts, empty=empty)]
    )


if __name__ == "__main__":
    root = Path(sys.argv[1])
    out = root / "pdfs"
    out.mkdir(parents=True)
    docs = {}
    for name, split in (("urban", 2), ("rural", 4)):
        raw, doc = make(split)
        docs[name] = doc
        (out / (name + ".pdf")).write_bytes(raw)
    (root / "key.json").write_text(json.dumps(docs, sort_keys=True) + "\n")
