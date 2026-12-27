"""Local numeric review for hidden PDF text. This program only reports disagreement."""
import argparse, hashlib, json, os, re, subprocess, sys, tempfile, unicodedata
from pathlib import Path


def sha(path):
    with Path(path).open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def compact(text):
    text = unicodedata.normalize("NFKC", text).replace("−", "-")
    return "".join(c for c in text if not c.isspace())


def digits(text):
    return "".join(str(unicodedata.decimal(c)) for c in text if c.isdecimal())


def number(text):
    value = compact(text)
    n = len(digits(value))
    letters = sum(c.isalpha() for c in value)
    return bool(n and (not letters or (n >= 2 and letters <= n and letters <= 8)))


def union(boxes):
    return [min(b[0] for b in boxes), min(b[1] for b in boxes),
            max(b[2] for b in boxes), max(b[3] for b in boxes)]


def group_chars(trace):
    """Keep signs and separators. Split at whitespace and wide gaps, then join close numeric groups."""
    run, chunks = [], []
    for code, _, _, box in trace["chars"]:
        c = chr(code) if 0 <= code <= 0x10ffff else "\ufffd"
        if run:
            prev = run[-1][1]
            if (c.isspace() or box[0] - prev[2] > trace["size"] * .55
                    or abs(box[1] - prev[1]) > trace["size"] * .8):
                chunks.append(run)
                run = []
        if not c.isspace():
            run.append((c, box))
    if run:
        chunks.append(run)
    groups = []
    for chunk in chunks:
        text = "".join(c for c, _ in chunk)
        box = union([b for _, b in chunk])
        if groups:
            left, b = groups[-1]
            gap = box[0] - b[2]
            close = -.1 * trace["size"] <= gap <= .85 * trace["size"]
            inline = abs(box[1] - b[1]) <= .45 * trace["size"]
            numeric_group = (number(left) and re.fullmatch(r"\d{3,4}(?:[.,]\d+)?\)?", text))
            if close and inline and (numeric_group or (left in ("+", "-", "−", "$", "€", "£") and number(text))):
                groups[-1] = (left + " " + text, union([b, box]))
                continue
        groups.append((text, box))
    return [(s, b) for s, b in groups if number(s)]


def hidden(page):
    """Find invisible text and possible underlays. Rotation is mapped into display coordinates."""
    import fitz
    log = page.get_bboxlog()
    output, notices = [], set()
    for trace in page.get_texttrace():
        kind = None
        if trace["type"] == 3 or trace.get("opacity", 1) < .02:
            kind = "invisible"
        elif any(name == "fill-image" and fitz.Rect(box).contains(fitz.Rect(trace["bbox"]))
                 for name, box in log[trace["seqno"] + 1:]):
            kind = "possible_underlay"
        if not kind:
            continue
        if abs(trace["dir"][1]) > .1 or trace["dir"][0] < .9:
            notices.add("unsupported_text_direction")
            continue
        for text, box in group_chars(trace):
            rect = fitz.Rect(box) * page.rotation_matrix
            output.append((text, list(rect), kind))
    if not output:
        notices.add("no_detected_hidden_numeric_tokens")
    if page.rotation:
        notices.add("rotated_page_check_alignment")
    return output, sorted(notices)


def compare_page(page, layout, show=False):
    tokens, notices = hidden(page)
    width, height = page.rect.width, page.rect.height
    if abs(width / height - layout["width"] / layout["height"]) > .015:
        raise ValueError("Page geometry differs between print and OCR")
    sx, sy = width / layout["width"], height / layout["height"]
    words = []
    for item in layout["words"]:
        if item.get("origin") != "ocr":
            continue
        b = item["bbox"]
        x0, y0 = b["x"] * sx, b["y"] * sy
        rect = [x0, y0, x0 + b["w"] * sx, y0 + b["h"] * sy]
        words.append((rect, item["text"], item.get("confidence")))
    if not words:
        notices.append("no_print_ocr_words")
    rows = []
    for text, box, kind in tokens:
        x0, y0, x1, y1 = box
        near = []
        for rect, candidate, confidence in words:
            a, b, c, d = rect
            xmeet = min(x1, c) - max(x0, a)
            center_difference = abs((b+d) - (y0+y1)) / 2
            if center_difference > .62 * max(y1-y0, d-b):
                continue
            if xmeet <= 0 or xmeet < .28 * max(1, min(c-a, x1-x0)):
                continue
            near.append((a, candidate, confidence))
        near.sort(key=lambda word: word[0])
        observed = " ".join(t for _, t, _ in near)
        confidence = min((v for _, _, v in near if v is not None), default=None)
        if not digits(observed):
            reason = "missing_print_digits"
        elif digits(text) != digits(observed):
            reason = "different_digits"
        elif compact(text) != compact(observed):
            reason = "different_symbols"
        elif confidence is not None and confidence < .50:
            reason = "low_ocr_confidence"
        else:
            reason = "agrees"
        row = dict(bounds_pt=[round(k, 3) for k in box], origin=kind, reason=reason,
                   review=reason != "agrees", print_confidence=confidence, overlapping_words=len(near))
        if show:
            row.update(transcript=text, rendered_ocr=observed)
        rows.append(row)
    return dict(page=page.number + 1, tokens=len(rows), flags=sum(t["review"] for t in rows),
                notices=notices, comparisons=rows)


def compare(path, layout, show=False):
    import fitz
    with fitz.open(path) as doc:
        if len(doc) != len(layout["pages"]):
            raise ValueError("Mismatched page count")
        pages = [compare_page(page, layout["pages"][n], show) for n, page in enumerate(doc)]
    return dict(input_sha256=sha(path), pages=pages,
                scope="Hidden numeric tokens compared with independently rasterized OCR. Manual review only.")


def render(path, target):
    import pypdfium2 as pdfium
    import fitz
    from io import BytesIO
    doc = pdfium.PdfDocument(str(path))
    try:
        with fitz.open() as out:
            for n in range(len(doc)):
                page = doc[n]
                w, h = page.get_size()
                scale = min(2.7, 2600 / max(w, h))
                bitmap = page.render(scale=scale, grayscale=True)
                im = bitmap.to_pil()
                buf = BytesIO()
                im.save(buf, format="PNG")
                p = out.new_page(width=w, height=h)
                p.insert_image(p.rect, stream=buf.getvalue())
                bitmap.close()
                page.close()
            out.save(target, deflate=True)
    finally:
        doc.close()


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("pdf", type=Path)
    ap.add_argument("--binary", type=Path, required=True)
    ap.add_argument("--library", type=Path, required=True)
    ap.add_argument("--pdfium", type=Path, default=os.getenv("PDFIUM"))
    ap.add_argument("--show-values", action="store_true",
                    help="Include sensitive transcript and OCR strings in JSON output")
    args = ap.parse_args()
    if not args.pdfium:
        ap.error("Provide --pdfium or set PDFIUM")
    before = sha(args.pdf)
    with tempfile.TemporaryDirectory(prefix="numeric-review-") as temp:
        root = Path(temp)
        image_pdf = root / "render.pdf"
        subprocess.run([sys.executable, __file__, "_render", str(args.pdf.resolve()), str(image_pdf)], check=True)
        path = root / "tools"
        path.mkdir()
        (path / "bash").symlink_to("/bin/bash")
        env = dict(os.environ, PATH=str(path), OMP_THREAD_LIMIT="1", OMP_NUM_THREADS="1",
                   OPENBLAS_NUM_THREADS="1", MKL_NUM_THREADS="1", MALLOC_ARENA_MAX="1")
        cmd = [args.binary.resolve(), "--library", args.library.resolve(), "parse", image_pdf,
               "-o", root / "out", "--create-output", "--words", "--json", "--jobs", "1",
               "--pdfium", args.pdfium.resolve(), "--ocr=selective"]
        subprocess.run(cmd, env=env, check=True, stdout=subprocess.DEVNULL)
        data = json.loads((root / "out" / "render.layout.json").read_bytes())
        result = compare(args.pdf, data, show=args.show_values)
        if before != result["input_sha256"]:
            raise RuntimeError("Input changed during review")
        result.update(engine_sha256=sha(args.binary), review_sha256=sha(__file__),
                      render="PDFium grayscale, up to 2.7x and 2600 pixels on longest side")
        print(json.dumps(result, indent=2))


if __name__ == "__main__":
    if len(sys.argv) == 4 and sys.argv[1] == "_render":
        render(sys.argv[2], sys.argv[3])
    else:
        main()
