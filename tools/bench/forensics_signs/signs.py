"""Matched missing markers and accounting signs. See PROTOCOL.md."""

import argparse
import hashlib
import json
import re
import subprocess
from bisect import bisect_right
from collections import Counter, defaultdict
from decimal import Decimal
from pathlib import Path

import pymupdf
from blake3 import blake3

LOCK = "5ab2e2e3e6ec0c88fd2467608493f1064fbc74a4f796277b783d2da2107f9d3a"
FONTS = {
    "DejaVuSans.ttf": "57f73e11f51999432bf7ab22ce55b6f945d5eca1bf824404cfa9ec2e3718c84e",
    "DejaVuSerif.ttf": "8cb29f7db250ebb2551a6ce2c1e0bfd5a0eb520e9e233370db0493e82e1f36f7",
    "DejaVuSansMono.ttf": "54bf827eb99404e8f430c330ad30f063334f637eba0109b6a18d4f566a8e9dd8",
}
MODES = (
    "blank",
    "prior_hyphen",
    "prior_en",
    "prior_em",
    "credit_hyphen",
    "credit_minus",
    "credit_trailing",
    "credit_parens",
    "credit_signed",
)
MARKS = {"prior_hyphen": "-", "prior_en": "–", "prior_em": "—"}
HEAD = ("Terminal", "North", "South", "East", "West")
NAMES = (
    "Adams",
    "Birch",
    "Castle",
    "Dunlin",
    "Elm",
    "Flint",
    "Grove",
    "Huron",
    "Ivory",
    "Juniper",
    "Kent",
    "Lake",
)
PLAIN = re.compile(r"[+-]?[0-9]{1,38}(?:\.[0-9]{1,18})?")


def require(ok, reason):
    if not ok:
        raise ValueError(reason)


def sha(raw):
    return hashlib.sha256(raw).hexdigest()


def slot(xs, ys, x, y):
    row, col = bisect_right(ys, y) - 1, bisect_right(xs, x) - 1
    if 0 <= row < len(ys) - 1 and 0 <= col < len(xs) - 1:
        return row, col
    return None


def make(i, mode, font_data):
    em = (9, 10, 11, 10, 11, 9)[i]
    pitch = (7.4, 8.2, 9.1, 9.3, 7.8, 8.6)[i] * em
    xs = [30, *(140 + j * pitch for j in range(5))]
    ys = [60 + j * 2.3 * em for j in range(14)]
    offset = (0.8 if i < 3 else 1.2) * em
    face = pymupdf.Font(fontbuffer=font_data)
    printed = [list(HEAD)]
    values, focused = [], []
    with pymupdf.open() as doc:
        page = doc.new_page(width=xs[-1] + 30, height=ys[-1] + 55)
        page.insert_font(fontname="Body", fontbuffer=font_data)
        for x in xs:
            page.draw_line((x, ys[0]), (x, ys[-1]), width=0.55)
        for y in ys:
            page.draw_line((xs[0], y), (xs[-1], y), width=0.55)
        page.insert_text((30, 30), "Terminal adjustments in dollars", fontsize=11)
        page.insert_text(
            (30, ys[-1] + 24),
            "Dash alone means missing. Leading or trailing minus and parentheses denote credits.",
            fontsize=8,
        )

        def put(r, j, text, x, align=0):
            start = x - align * face.text_length(text, fontsize=em)
            require(
                xs[j] < start and start + face.text_length(text, fontsize=em) < xs[j + 1],
                "Glyph placement outside authored interval",
            )
            page.insert_text((start, ys[r] + 1.5 * em), text, fontname="Body", fontsize=em)

        for j, header in enumerate(HEAD):
            put(0, j, header, (xs[j] + xs[j + 1]) / 2, 0.5)
        for r, label in enumerate(NAMES, 1):
            put(r, 0, label, xs[0] + em)
            # Six complete control rows alternate with six interventions.
            target = 2 + (i + r // 2) % 3 if r % 2 == 0 else None
            focused.append(target)
            line = [label]
            row = []
            for j in range(1, 5):
                if target and j == target - 1:
                    mark = MARKS.get(mode, "")
                    if mark:
                        put(r, j, mark, xs[j + 1] - offset, 0.5)
                    line.append(mark)
                    row.append(None)
                    continue
                cents = 11000 + 12000 * i + 600 * r + 61 * j
                if not target and j == 1 + (r // 2) % 4:
                    cents = 0
                amount = f"{cents // 100}.{cents % 100:02d}"
                right = xs[j + 1] - 1.45 * em
                credit = j == target and mode.startswith("credit_")
                token = amount
                if credit:
                    if mode in ("credit_hyphen", "credit_minus"):
                        sign = "-" if mode == "credit_hyphen" else "−"
                        put(r, j, sign, xs[j] + offset, 0.5)
                        token = sign + amount
                    if mode == "credit_trailing":
                        token = amount + "-"
                        put(r, j, "-", right + 0.33 * em)
                    if mode == "credit_parens":
                        token = "(" + amount + ")"
                        put(r, j, "(", xs[j] + offset, 0.5)
                        put(r, j, ")", right + 0.2 * em)
                    if mode == "credit_signed":
                        amount = token = "-" + amount
                put(r, j, amount, right, 1)
                line.append(token)
                row.append(("-" if credit and mode != "credit_signed" else "") + amount)
            printed.append(line)
            values.append(row)
        pdf = doc.tobytes(garbage=3, deflate=True, no_new_id=True)

    # Check every glyph center against its intended cell and verify its text
    # with a second extractor. Ignore the two explanatory lines outside the grid.
    grid = defaultdict(list)
    with pymupdf.open(stream=pdf, filetype="pdf") as src:
        for trace in src[0].get_texttrace():
            for code, _, _, (left, t, right, bottom) in trace["chars"]:
                key = slot(xs, ys, (left + right) / 2, (t + bottom) / 2)
                if key is not None:
                    grid[key].append((left, chr(code)))
        raster = sha(src[0].get_pixmap(dpi=144, colorspace=pymupdf.csGRAY).samples)
    for r, line in enumerate(printed):
        for j, value in enumerate(line):
            require("".join(c for _, c in sorted(grid[r, j])) == value, "Source glyph mismatch")
    raw = subprocess.check_output(["pdftotext", "-layout", "-", "-"], input=pdf, timeout=20)
    lines = ["".join(t.split()) for t in raw.decode().splitlines() if t.strip()]
    require(lines[1:-1] == ["".join(line) for line in printed], "Independent text mismatch")
    return pdf, dict(
        mode=mode,
        design=i,
        x=xs,
        y=ys,
        printed=printed,
        values=values,
        targets=focused,
        source=blake3(pdf).hexdigest(),
        raster=raster,
    )


def generate(root, fonts):
    files = root / "pdfs"
    files.mkdir(parents=True)
    keys = {}
    for i in range(6):
        name = list(FONTS)[i % len(FONTS)]
        data = (fonts / name).read_bytes()
        require(sha(data) == FONTS[name], "Font differs")
        for mode in MODES:
            pdf, answer = make(i, mode, data)
            stem = f"term-{i}-{mode}"
            (files / (stem + ".pdf")).write_bytes(pdf)
            keys[stem] = answer
    result = (json.dumps(keys, sort_keys=True, indent=2, ensure_ascii=False) + "\n").encode()
    if LOCK:
        require(sha(result) == LOCK, "Panel changed")
    (root / "key.json").write_bytes(result)
    print(sha(result))


def measure(key, page, data):
    """Use printed cell geometry to evaluate every native claim and every expected slot."""
    out = Counter(pages=1, tables=len(data["tables"]))
    words = page["words"]
    owners = defaultdict(list)
    source = {}
    for i, w in enumerate(words):
        b = w["bbox"]
        address = slot(key["x"], key["y"], b["x"] + b["w"] / 2, b["y"] + b["h"] / 2)
        source[i] = address
        if address is not None and w["text"].strip():
            owners[address].append(i)

    def traced(address, refs):
        if not refs or sorted(refs) != sorted(owners[address]):
            return False
        ids = sorted(refs, key=lambda j: words[j]["bbox"]["x"])
        raw = "".join("".join(words[j]["text"].split()) for j in ids)
        return raw == key["printed"][address[0]][address[1]]

    labels = {s: i for i, s in enumerate(NAMES, 1)}
    paths = {(h,): i for i, h in enumerate(HEAD[1:], 1)}
    claims, by_digit, nulls = defaultdict(list), defaultdict(list), defaultdict(list)
    used = set()
    page_sign = False
    for table in data["tables"]:
        require(table["page"] == 1, "Unexpected page")
        review = set(table.get("review", [])) - {"experimental"}
        explicit = "ambiguous_sign" in review
        page_sign |= explicit
        for row in table["rows"]:
            r = labels.get(row["label"])
            fields = zip(
                table["columns"], row["values"], row["word_ids"], row["formats"], strict=True
            )
            for col, (path, raw, refs, style) in enumerate(fields):
                c = paths.get(tuple(path or []))
                refs = refs or []
                require(all(type(i) is int and i in source for i in refs), "Bad source ID")
                if raw is None:
                    nulls[r, c].append(refs)
                    continue
                require(PLAIN.fullmatch(raw), "Malformed normalized decimal")
                require(len(set(refs)) == len(refs) and used.isdisjoint(refs), "Word reused")
                used.update(refs)
                out["emitted"] += 1
                if not r or not c:
                    out["outside_owner"] += 1
                v = Decimal(raw)
                head = table.get("header_word_ids")
                hids = [i for g in head[col] for i in g] if head else []
                claim = (v, style, refs, row.get("label_word_ids", []), hids)
                claims[r, c].append(claim)
                digit_cells = {source[i] for i in refs if re.search("[0-9]", words[i]["text"])}
                if len(digit_cells) != 1:
                    out["unlocated_digits"] += 1
                    continue
                cell = digit_cells.pop()
                if not cell or not all(cell):
                    out["unlocated_digits"] += 1
                    continue
                by_digit[cell].append((v, explicit, review))
                out["digits_claimed_by_other_owner"] += int(cell != (r, c))
                out["cross_cell_tokens"] += int(any(source[i] != cell for i in refs))
    out["pages_with_sign_flag"] += int(page_sign)
    for r, row in enumerate(key["values"], 1):
        for c, raw in enumerate(row, 1):
            addr = (r, c)
            items, numeric = claims[addr], by_digit[addr]
            target = c == key["targets"][r - 1]
            if raw is None:
                out["missing_slots"] += 1
                out["invented_at_missing_owner"] += len(items)
                out["digits_in_missing_slot"] += len(numeric)
                out["missing_owner_explicit_null"] += int(len(nulls[addr]) == 1 and not items)
                if key["printed"][r][c]:
                    out["printed_missing_markers"] += 1
                    out["marker_used_by_amount"] += int(bool(used.intersection(owners[addr])))
                    out["missing_marker_trace"] += int(
                        len(nulls[addr]) == 1 and not items and traced(addr, nulls[addr][0])
                    )
                continue
            expected = Decimal(raw)
            out["printed_amounts"] += 1
            out["negative_amounts"] += int(expected < 0)
            out["zero_amounts"] += int(expected == 0)
            if target:
                out["target_amounts"] += 1
            if len(items) == 1:
                v, style, refs, label, header = items[0]
                out["unique_owner"] += 1
                if style == "amount" and v == expected:
                    out["owner_exact"] += 1
                    out["target_owner_exact"] += int(target)
                    out["zero_owner_exact"] += int(expected == 0)
                    out["negative_owner_exact"] += int(expected < 0)
                    anchored = traced(addr, refs)
                    out["owner_exact_traced_amount"] += int(anchored)
                    out["owner_exact_traced_all"] += int(
                        anchored and traced((r, 0), label) and traced((0, c), header)
                    )
                else:
                    out["owner_wrong"] += 1
                    out["owner_wrong_polarity"] += int(v.is_signed() != expected.is_signed())
            else:
                out["owner_multiple" if items else "owner_absent"] += 1
            if len(numeric) != 1:
                out["physical_multiple" if numeric else "physical_absent"] += 1
                out["unlocated_negative"] += int(expected < 0)
                continue
            v, explicit, review = numeric[0]
            out["located"] += 1
            out["located_nonzero"] += int(expected != 0)
            out["physical_exact"] += int(expected == v)
            out["target_physical_exact"] += int(expected == v and target)
            out["negative_physical_exact"] += int(expected == v and expected < 0)
            if expected and v.is_signed() != expected.is_signed():
                out["wrong_polarity"] += 1
                out["negative_lost_sign"] += int(expected < 0)
                out["positive_gained_sign"] += int(expected > 0)
                out["wrong_polarity_no_sign_flag"] += int(not explicit)
                out["wrong_polarity_no_warning"] += int(not review)
    require(
        sum(out[k] for k in ("owner_absent", "owner_multiple", "owner_wrong", "owner_exact"))
        == out["printed_amounts"]
        == 42,
        "Target accounting differs",
    )
    out["unrecovered_negative"] = out["negative_amounts"] - out["negative_physical_exact"]
    return out


def summarize(counts):
    x = dict(counts)
    for field in (
        "owner_wrong_polarity",
        "owner_absent",
        "owner_multiple",
        "owner_wrong",
        "owner_exact",
        "owner_exact_traced_amount",
        "owner_exact_traced_all",
        "wrong_polarity",
        "wrong_polarity_no_sign_flag",
        "wrong_polarity_no_warning",
        "negative_lost_sign",
        "positive_gained_sign",
        "cross_cell_tokens",
        "unlocated_digits",
        "unlocated_negative",
        "invented_at_missing_owner",
        "printed_missing_markers",
        "marker_used_by_amount",
        "missing_marker_trace",
        "physical_multiple",
        "physical_absent",
        "digits_in_missing_slot",
        "target_physical_exact",
        "target_owner_exact",
        "zero_owner_exact",
        "negative_owner_exact",
        "physical_exact",
        "located_nonzero",
        "negative_physical_exact",
    ):
        x.setdefault(field, 0)
    n = x["located_nonzero"]
    x["wrong_polarity_rate_among_located_nonzero"] = x["wrong_polarity"] / n if n else None
    return x


def evaluate(root, layouts, projection):
    raw = (root / "key.json").read_bytes()
    require(sha(raw) == LOCK, "Input key differs")
    keys = json.loads(raw)
    for directory, ext in (
        (root / "pdfs", ".pdf"),
        (layouts, ".layout.json"),
        (projection, ".json"),
    ):
        require(
            {p.name for p in directory.glob("*" + ext)} == {s + ext for s in keys},
            "Incomplete inventory",
        )
    modes, designs, totals = defaultdict(Counter), defaultdict(Counter), Counter()
    h = hashlib.sha256()
    readers = set()
    for name, key in sorted(keys.items()):
        src = (root / "pdfs" / (name + ".pdf")).read_bytes()
        layout = (layouts / (name + ".layout.json")).read_bytes()
        result = (projection / (name + ".json")).read_bytes()
        doc, data = json.loads(layout), json.loads(result)
        require(
            key["source"]
            == blake3(src).hexdigest()
            == doc["source_blake3"]
            == data["source_blake3"]
            and blake3(layout).hexdigest() == data["layout_blake3"],
            "Mismatched source or layout",
        )
        stats = doc["document"]["stats"]
        require(
            stats["unassigned_words"] == stats["duplicated_words"] == 0
            and stats["chars_out"] + stats["hyphens_removed"] == stats["chars_in"],
            "Word accounting failed",
        )
        for content in (src, layout, result):
            h.update(hashlib.sha256(content).digest())
        readers.add(data["mode"])
        (page,) = doc["pages"]
        counts = measure(key, page, data)
        counts["reported_limits"] += len(data["limits"])
        modes[key["mode"]].update(counts)
        designs[key["design"]].update(counts)
        totals.update(counts)
    require(len(readers) == 1, "Mixed readers")
    print(
        json.dumps(
            dict(
                schema="librarian-rd-signs-v1",
                lock=LOCK,
                reader=readers.pop(),
                scorer=sha(Path(__file__).read_bytes()),
                inputs_sha256=h.hexdigest(),
                totals=summarize(totals),
                by_mode={k: summarize(v) for k, v in modes.items()},
                by_design={k: summarize(v) for k, v in designs.items()},
            ),
            sort_keys=True,
            indent=2,
        )
    )


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("root", type=Path)
    cli.add_argument("--fonts", type=Path, default=Path("/usr/share/fonts/truetype/dejavu"))
    cli.add_argument("--layouts", type=Path)
    cli.add_argument("--projection", type=Path)
    args = cli.parse_args()
    if bool(args.layouts) != bool(args.projection):
        cli.error("Supply both --layouts and --projection")
    if args.layouts:
        evaluate(args.root, args.layouts, args.projection)
    else:
        generate(args.root, args.fonts)


if __name__ == "__main__":
    main()
