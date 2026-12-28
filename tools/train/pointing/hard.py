#!/usr/bin/env python3
"""Make harder synthetic documents than synth.py, with exact truth, for fitting how far a value can be trusted.
usage: hard.py OUT COUNT [SEED] [--scans SHARE]     (needs pymupdf, numpy)
Adds what real pages do to a reader: the same caption under two headings, captions that nearly say the key, keys that are
not printed although their neighbours are, tables and lists nobody asked for, total, wrapped and section rows, printed
Yes/No pairs, addresses of several lines. A share of the pages is turned into slanted, noisy images without text.
No text, name or layout of an evaluation collection is used."""
import argparse, json, random
from pathlib import Path
import numpy as np, pymupdf
from synth import *

HEADINGS = {"customer": ["Customer", "Bill To", "Buyer"], "supplier": ["Supplier", "Vendor", "Remit To"], "patient": ["Patient Information", "Patient"], "employee": ["Employee"], "owner": ["Owner of Record", "Owner"], "operator": ["Operator"], "tenant": ["Tenant", "Lessee"], "applicant": ["Applicant"]}
NEAR = ["Previous", "Estimated", "Page", "Prior Year", "Adjusted", "Revised", "Other", "Net", "Annual"]
ASKS = [("is_amended", "Amended return?"), ("tax_exempt", "Tax exempt"), ("is_final", "Final report?"), ("insured_elsewhere", "Other insurance?"), ("signature_on_file", "Signature on file"), ("hazardous", "Hazardous material?"), ("partial_shipment", "Partial shipment allowed")]
OTHERS = [("payments", ["Date", "Reference", "Paid"], [date, code, money]), ("contacts", ["Contact", "Phone", "City"], [person, phone, lambda r: r.choice(PLACE)]), ("rates", ["Zone", "Rate", "Minimum"], [lambda r: "Zone " + r.choice("ABCDEF"), percent, money]), ("history", ["Year", "Total", "Tax"], [lambda r: str(r.randint(2009, 2024)), money, money]), ("deliveries", ["Date", "Description", "Quantity"], [date, COLUMNS[0][2], COLUMNS[2][2]])]

def number(printed): return float(printed.replace("$", "").replace(",", "").replace("%", "").replace(" ", ""))

def page(r):
    doc = pymupdf.open(); p = doc.new_page(width=612, height=792); size = r.choice([8, 9, 9, 10, 10, 11]); regular, bold = r.choice([("helv", "hebo"), ("tiro", "tibo"), ("cour", "cobo")])
    cap = r.choice([bold, regular, regular]); mark = r.choice([":", ":", "", ""]); y = 48; props, truth = {}, {}
    width = lambda s, f=regular, z=None: pymupdf.get_text_length(s, f, z or size)
    put = lambda x, y, s, f=regular, z=None: p.insert_text((x, y), s, fontname=f, fontsize=z or size)
    put(60, y, r.choice(["STATEMENT", "INVOICE", "APPLICATION", "CERTIFICATE", "REPORT OF SERVICE", "NOTICE"]) + " " + firm(r), bold, size + 4); y += 30
    def ask(key, printed, make=None, share=.85):
        if key in props or r.random() > share: return
        as_number = make in NUMERIC and r.random() < .6
        props[key] = {"type": ["number" if as_number else "string", "null"]}; truth[key] = None if not printed else number(printed) if as_number else printed
    def pair(x, y, w, caption, printed, how):
        shown = caption + mark
        if how == "below":
            if r.random() < .5: p.draw_rect(pymupdf.Rect(x - 3, y - size * 1.1, x + w - 6, y + size * 1.7), width=.5)
            put(x, y, shown, cap, size * r.choice([.8, 1])); printed and put(x + r.choice([0, 5]), y + size * 1.35, printed)
        else:
            at = x + (width(shown, cap) + r.uniform(4, 8) if how == "inline" else max(width(shown, cap) + 10, w * .42)); put(x, y, shown, cap); printed and put(at, y, printed)
    how = r.choice(["inline", "column", "below"]); deep = size * (3.1 if how == "below" else 1.7)
    # two parties side by side or one under the other, with the same plain captions
    if r.random() < .75:
        roles = r.sample(sorted(HEADINGS), 2); lines = r.sample([x for x in PARTY if x[0] != "address"], r.randint(2, 4)); block = r.random() < .5; top = y; side = r.random() < .6
        for i, role in enumerate(roles):
            x = 60 + (260 * i if side else 0); y = top if side else y; put(x, y, r.choice(HEADINGS[role]) + r.choice(["", ":"]), bold); y += size * 1.7
            if block:
                name, road, town = r.choice([person, firm])(r), street(r), f"{r.choice(PLACE)}, {r.choice(['TX', 'OH', 'NY', 'CA'])} {digits(r, 5)}"
                for s in (name, road, town): put(x, y, s); y += size * 1.25
                ask(f"{role}_name", name); ask(f"{role}_address", f"{road}, {town}"); y += size
            else:
                for end, prints, make in lines:
                    printed = "" if r.random() < .12 else make(r); pair(x, y, 250, prints[0], printed, how); ask(f"{role}_{end}", printed, make); y += deep
        y += 6
    # single fields, some with a neighbour that nearly says the same
    fields = pool(r)[: r.randint(4, 14)]; n = 0
    while n < len(fields) and y < 430:
        across = r.choice([1, 2, 2]); w = 500 / across
        for c in range(across):
            if n >= len(fields): break
            key, caption, make = fields[n]; n += 1; printed = "" if r.random() < .15 else make(r); pair(60 + c * w, y, w, caption, printed, how); ask(key, printed, make)
            if across == 1 and r.random() < .3 and how != "below": y += deep; pair(60, y, w, f"{r.choice(NEAR)} {caption}", make(r), how)
        y += deep
    # asked for and not printed, although something like it is
    have = [f[0] for f in fields]
    for head in {k.split("_")[0] for k in have}:
        for end in r.sample(["number", "date", "amount", "status", "name", "phone", "type"], 2):
            if f"{head}_{end}" not in have: ask(f"{head}_{end}", "", share=.25)
    for key, caption in r.sample(ASKS, r.choice([0, 0, 1, 2])):
        said = r.choice([True, False, None]); x = 60 + width(caption + " ") + 20; put(60, y, caption, cap); box = r.choice(["draw", "text"])
        for word, on in (("Yes", said is True), ("No", said is False)):
            if box == "draw":
                p.draw_rect(pymupdf.Rect(x, y - size * .8, x + size * .8, y), width=.6); on and put(x + size * .1, y - size * .05, "X", bold)
            else: put(x, y, "[X]" if on else "[ ]")
            put(x + size * 1.7, y, word); x += size * 6
        y += size * 1.8; props[key] = {"type": ["boolean", "null"]}; truth[key] = said
    if r.random() < .5: p.insert_textbox(pymupdf.Rect(60, y, 552, y + 44), " ".join(m.format(r.choice(fields)[1].lower()) for m in r.sample(MENTIONS, 3)), fontname=regular, fontsize=size - 1); y += 50
    def table(heads, rows, x=60, total=None):
        nonlocal y
        w = 492 / len(heads); lined = r.random() < .5
        for i, h in enumerate(heads): put(x + i * w, y, h, bold, size - 1)
        if r.random() < .7: p.draw_line((x - 2, y + 4), (556, y + 4), width=.6)
        for row in rows:
            y += size * 1.55
            for i, s in enumerate(row): s and put(x + i * w, y, s, regular, size - 1)
            if lined: p.draw_line((x - 2, y + 3), (556, y + 3), width=.3)
        if total: y += size * 1.7; put(x, y, r.choice(["Total", "Totals", "Subtotal"]), bold, size - 1); put(x + (len(heads) - 1) * w, y, total, bold, size - 1)
        y += size * 3
    def asked():
        columns = r.sample(COLUMNS, r.randint(3, 6)); columns.sort(key=COLUMNS.index); w = 492 / len(columns); keep = r.sample(columns, r.randint(2, len(columns))); rows, said = [], []; odd = r.choice(["", "", "wrap", "section", "count"])
        for k in range(r.randint(2, 8)):
            row = []
            for key, _, make in columns:
                s = "" if r.random() < .06 else make(r)
                while width(s, regular, size - 1) > w - 6: s = make(r)
                row.append(s)
            if not any(row): continue
            if odd == "section" and k % 3 == 0: rows.append([r.choice(["Materials", "Labor", "Other charges", "Region North"])] + [""] * (len(columns) - 1))
            rows.append(row); said.append({c[0]: s or None for c, s in zip(columns, row)})
            if odd == "wrap" and columns[0][0] == "description" and row[0] and r.random() < .6: rows.append([r.choice(["incl. fittings", "as agreed", "second visit"])] + [""] * (len(columns) - 1))
        name = r.choice(["line_items", "items", "entries", "services", "charges"]); last = columns[-1][2] in NUMERIC
        table([r.choice(c[1]) for c in columns], rows, total=money(r) if last and r.random() < .5 else None)
        keys = [c[0] for c in keep] + ([r.choice(["remarks", "location", "warehouse"])] if r.random() < .25 else [])
        props[name] = {"type": "array", "items": {"type": "object", "properties": {k: {"type": ["string", "null"]} for k in keys}}}; truth[name] = [{k: row.get(k) for k in keys} for row in said]
    def other(ask_for_another=False):
        name, heads, makes = r.choice(OTHERS); table(heads, [[m(r) for m in makes] for _ in range(r.randint(2, 6))])
        if ask_for_another:
            keys = r.sample([c[0] for c in COLUMNS], 3) + ["remarks"]; props["adjustments"] = {"type": "array", "items": {"type": "object", "properties": {k: {"type": ["string", "null"]} for k in keys}}}; truth["adjustments"] = []
    parts = r.choice([[asked], [asked, other], [other, asked], [lambda: other(True)], [other], []]); [f() for f in parts if y < 600]
    items = list(props.items()); r.shuffle(items)
    return doc, {"type": "object", "properties": dict(items)}, truth

def scan(doc, r):
    """The page as a slanted, soft and speckled image."""
    dpi = r.choice([110, 130, 150, 200]); pix = doc[0].get_pixmap(matrix=pymupdf.Matrix(dpi / 72, dpi / 72).prerotate(r.uniform(-.8, .8)), colorspace=pymupdf.csGRAY)
    a = np.frombuffer(pix.samples, np.uint8).reshape(pix.height, pix.stride)[:, :pix.width].astype(float); k = r.uniform(0, .3)
    for axis in (0, 1): a = (1 - 2 * k) * a + k * np.roll(a, 1, axis) + k * np.roll(a, -1, axis)
    g = np.random.default_rng(r.randint(0, 1 << 30)); a = 255 - (255 - a) * r.uniform(.55, 1) + g.normal(0, r.uniform(2, 16), a.shape); a[g.random(a.shape) < r.uniform(0, .002)] = 0
    a = a.clip(0, 255).astype(np.uint8); image = pymupdf.Pixmap(pymupdf.csGRAY, a.shape[1], a.shape[0], a.tobytes(), False).tobytes("jpeg", jpg_quality=r.choice([35, 55, 80]))
    new = pymupdf.open(); p = new.new_page(width=612, height=792); p.insert_image(p.rect, stream=image); return new

if __name__ == "__main__":
    ap = argparse.ArgumentParser(); ap.add_argument("out"); ap.add_argument("count", type=int); ap.add_argument("seed", type=int, nargs="?", default=23); ap.add_argument("--scans", type=float, default=0.); a = ap.parse_args()
    out = Path(a.out); out.mkdir(parents=True, exist_ok=True); r = random.Random(a.seed)
    for i in range(a.count):
        doc, schema, truth = page(r); doc = scan(doc, r) if r.random() < a.scans else doc; doc.save(out / f"h{i:05}.pdf")
        (out / f"h{i:05}.schema.json").write_text(json.dumps(schema)); (out / f"h{i:05}.truth.json").write_text(json.dumps(truth))
