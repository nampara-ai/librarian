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


# Only a repeated, independently visible spelling can explain a corrupted
# label. Preserve uncorroborated cases, amounts, IDs with separators, and
# every pair where the reader saw digits on both sides.
def label_evidence(text, box, near):
    if not 4 <= len(text) <= 48 or not re.fullmatch(r"[a-zA-Z0-9@]+", text):
        return None
    if sum(c.isalpha() for c in text) < 2 or len(digits(text)) < 2:
        return None
    # Keep ordinary codes with a single numeric prefix or suffix visible.
    if not (re.search(r"[0-9][a-zA-Z@]", text) and re.search(r"[a-zA-Z@][0-9]", text)):
        return None
    if any(digits(word) for _, word, _ in near):
        return None
    candidates = []
    for rect, word, confidence in near:
        if confidence is None or confidence < .50 or len(word) != len(text):
            continue
        # Avoid identifiers, acronyms and incompatible scripts.
        if not re.fullmatch(r"[a-zA-Z][a-z]+", word):
            continue
        if not any(c.islower() for c in text):
            continue
        if any(c.isalpha() and c != v for c, v in zip(text, word)):
            continue
        # Mistranscribed characters can have different glyph advances.
        # The initial overlap check and comparable word widths together
        # anchor the match even when neighboring letters move the token.
        short, long = sorted((rect[2]-rect[0], box[2]-box[0]))
        if short <= 0 or long > 2*short:
            continue
        substitutions = frozenset((a,b) for a,b in zip(text, word) if a != b)
        candidates.append((word.lower(), substitutions))
    return candidates[0] if len(candidates) == 1 else None


def annotate_labels(pending, strict):
    # A repeated identical code is one witness. A page needs a pattern of
    # different spellings, and every altered glyph needs another witness.
    vocabulary = set()
    evidence = {}
    for _, (word, changes) in pending:
        vocabulary.add(word)
        for pair in changes:
            evidence.setdefault(pair,set()).add(word)
    if len(vocabulary) < 3:
        return
    for row,(word,changes) in pending:
        support = min(len(evidence[pair]) for pair in changes)
        if support >= 2:
            row.update(disposition="probable_label", review=strict,
                       supporting_other_spellings=support-1)


def cropped_read(page, box, expected, engine):
    """Return a status. Never alter a differing reading. Never print OCR output."""
    import fitz
    x0,y0,x1,y1=box
    if page.rotation or x1 <= x0 or y1 <= y0 or len(expected) > 60:
        return "unavailable"
    h = y1-y0
    clip = page.rect & fitz.Rect(x0-.3*h, y0-.4*h, x1+.3*h, y1+.4*h)
    if clip.is_empty:
        return "unavailable"
    mag = min(6., 56./h, 1500./clip.width)
    try:
        pix = page.get_pixmap(matrix=fitz.Matrix(mag,mag), colorspace=fitz.csGRAY, clip=clip)
        proc = subprocess.run([engine, "stdin", "stdout", "-l", "eng", "--psm", "7", "tsv"],
                    input=pix.tobytes("png"),stdout=subprocess.PIPE,stderr=subprocess.DEVNULL,
                    timeout=8,check=True,env=dict(os.environ,OMP_THREAD_LIMIT="1"))
        fields = [line.split("\t",11) for line in proc.stdout.decode().splitlines() if line.startswith("5\t")]
        if not fields or any(len(row)!=12 for row in fields):
            return "unreadable"
        observed = compact("".join(row[11] for row in fields))
        if compact(expected)!=observed:
            return "conflict"
        if not all(float(row[10]) >= 80 for row in fields):
            return "uncertain"
        return "confirmed"
    except (ValueError, UnicodeError, RuntimeError, OSError, subprocess.SubprocessError):
        return "unavailable"


def compare_page(page, layout, show=False, *, strict=False, recheck=None,
                 check_omissions=False):
    tokens, notices = hidden(page)
    width, height = page.rect.width, page.rect.height
    if abs(width / height - layout["width"] / layout["height"]) > .015:
        raise ValueError("Page geometry differs between print and OCR")
    sx, sy = width / layout["width"], height / layout["height"]
    # Page ordinals are one-based in Librarian. A missing ordinal limits
    # coverage. A conflicting ordinal makes a comparison unsafe.
    if layout.get("number") is None:
        notices.append("page_index_missing")
    elif layout["number"] != page.number + 1:
        raise ValueError("Page order differs between print and OCR")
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
    # Record overlap during the normal comparison. Reverse matching uses
    # spatial ownership, so equal amounts at different locations stay distinct.
    owners = {}
    rows, pending = [], []
    budget = 8
    for text, box, kind in tokens:
        x0, y0, x1, y1 = box
        near = []
        for index, (rect, candidate, confidence) in enumerate(words):
            a, b, c, d = rect
            xmeet = min(x1, c) - max(x0, a)
            center_difference = abs((b+d) - (y0+y1)) / 2
            if center_difference > .62 * max(y1-y0, d-b):
                continue
            if xmeet <= 0 or xmeet < .28 * max(1, min(c-a, x1-x0)):
                continue
            if check_omissions:
                owners[index] = owners.get(index, 0) + 1
            near.append((rect, candidate, confidence))
        near.sort(key=lambda word: word[0][0])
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
        if reason == "missing_print_digits":
            evidence = label_evidence(text, box, near)
            if evidence:
                pending.append((row, evidence))
        if reason == "low_ocr_confidence" and recheck:
            status = "budget_exhausted"
            if budget > 0:
                budget -= 1
                status = cropped_read(page, box, text, recheck)
            row["crop_check"] = status
            if status == "confirmed":
                row.update(disposition="corroborated_agreement", review=strict)
        if show:
            row.update(transcript=text, rendered_ocr=observed)
        rows.append(row)
    annotate_labels(pending, strict)
    forward_flags = sum(t["review"] for t in rows)
    raw_forward_flags = sum(t["reason"] != "agrees" for t in rows)
    omissions = []
    numeric = owned = ambiguous = unclassified = 0
    if check_omissions:
        for i, (box, printed, confidence) in enumerate(words):
            if not number(printed):
                unclassified += int(bool(digits(printed)))
                continue
            numeric += 1
            if owners.get(i, 0):
                owned += 1
                ambiguous += int(owners[i] > 1)
                continue
            # Every eligible, unowned printed box gets a warning even with
            # low confidence. OCR can split one value into multiple boxes.
            observation = dict(bounds_pt=[round(v, 3) for v in box],
                               origin="ocr", reason="possible_missing_hidden_number",
                               review=True, print_confidence=confidence)
            if show:
                observation["rendered_ocr"] = printed
            omissions.append(observation)
        if not numeric:
            notices.append("no_detected_print_numeric_tokens")
        if omissions:
            notices.append("unmatched_print_numeric_tokens")
        if ambiguous:
            notices.append("shared_print_numeric_tokens")
        if unclassified:
            notices.append("mixed_print_digit_tokens_outside_detector")
    if any(t["print_confidence"] is None and t["overlapping_words"] for t in rows):
        notices.append("incomplete_ocr_confidence")
    if not tokens or not words:
        status = "unavailable"
    elif notices:
        status = "limited"
    elif forward_flags:
        status = "review"
    else:
        status = "partial"
    coverage = dict(status=status, hidden_candidates=len(rows),
                    print_ocr_words=len(words), reverse_checked=check_omissions)
    if check_omissions:
        coverage.update(print_candidates=numeric, overlapping_print_candidates=owned,
                        unmatched_print_candidates=len(omissions),
                        shared_print_candidates=ambiguous,
                        mixed_print_tokens_outside_detector=unclassified)
    return dict(page=page.number + 1, tokens=len(rows), flags=forward_flags+len(omissions),
                raw_flags=raw_forward_flags+len(omissions), forward_flags=forward_flags,
                omission_flags=len(omissions), coverage=coverage,
                probable_labels=sum(t.get("disposition")=="probable_label" for t in rows),
                corroborated=sum(t.get("disposition")=="corroborated_agreement" for t in rows),
                notices=notices, comparisons=rows, omissions=omissions)


def compare(path, layout, show=False, *, strict=False, recheck=None, check_omissions=False):
    import fitz
    with fitz.open(path) as doc:
        if len(doc) != len(layout["pages"]):
            raise ValueError("Mismatched page count")
        pages = [compare_page(page, layout["pages"][n], show, strict=strict, recheck=recheck,
                              check_omissions=check_omissions) for n, page in enumerate(doc)]
    limits = ["detected_candidates_only", "overlap_does_not_prove_field_identity",
              "shared_errors_may_agree", "manual_confirmation_required"]
    if not check_omissions:
        limits.append("printed_omissions_not_checked")
    else:
        limits.append("ocr_fragments_can_split_one_value")
    return dict(input_sha256=sha(path), pages=pages, strict=strict, recheck=bool(recheck),
                check_omissions=check_omissions, limitations=limits,
                coverage={s:sum(p["coverage"]["status"]==s for p in pages)
                          for s in ("unavailable", "limited", "review", "partial")},
                flags=sum(p["flags"] for p in pages), raw_flags=sum(p["raw_flags"] for p in pages),
                forward_flags=sum(p["forward_flags"] for p in pages),
                omission_flags=sum(p["omission_flags"] for p in pages),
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
    ap.add_argument("--strict", action="store_true", help="Flag every original warning including probable labels")
    ap.add_argument("--recheck", action="store_true", help="Ask local Tesseract with English data to verify low-confidence exact agreements")
    ap.add_argument("--check-omissions", action="store_true",
                    help="Also flag numeric OCR boxes without an overlapping hidden candidate")
    args = ap.parse_args()
    import shutil
    engine = shutil.which("tesseract") if args.recheck else None
    if args.recheck and not engine:
        ap.error("Install Tesseract or omit --recheck")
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
        result = compare(args.pdf, data, show=args.show_values, strict=args.strict, recheck=engine,
                         check_omissions=args.check_omissions)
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
