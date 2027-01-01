"""Physical-page acquisition, with an explicit trust boundary for native text."""

import ctypes
import hashlib
import math
import os
import subprocess
from pathlib import Path

import numpy as np
import pypdfium2 as pdf
from PIL import Image, ImageOps

RAW = pdf.raw
MAX_PIXELS = 12_000_000
MAX_EDGE = 12_000


def render_scale(width, height, dpi, *, max_pixels=MAX_PIXELS, max_edge=MAX_EDGE):
    """Limit the actual bitmap, including pypdfium2's upward rounding of each edge."""
    if not (0 < width < 1e6 and 0 < height < 1e6 and width * height > 0):
        raise ValueError("invalid_page_size")
    if not (0 < dpi < math.inf):
        raise ValueError("invalid_dpi")
    if any(type(limit) is not int or limit < 1 for limit in (max_pixels, max_edge)):
        raise ValueError("invalid_render_budget")
    scale = min(dpi / 72, math.sqrt(max_pixels / (width * height)), max_edge / max(width, height))

    def fits(s):
        w, h = math.ceil(width * s), math.ceil(height * s)
        return max(w, h) <= max_edge and w * h <= max_pixels

    if not fits(scale):
        # Rounded dimensions are monotone. Stop at adjacent floats so a retry
        # with a different requested DPI can find the identical limiting scale.
        low, high = 0.0, scale
        while low < (mid := (low + high) / 2) < high:
            if fits(mid):
                low = mid
            else:
                high = mid
        scale = low
    if min(width, height) * scale == 0:
        raise ValueError("invalid_render_scale")
    return scale


def digest(path):
    with Path(path).open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def paint_path(obj):
    mode, stroke = ctypes.c_int(), ctypes.c_int()
    if not RAW.FPDFPath_GetDrawMode(obj, ctypes.byref(mode), ctypes.byref(stroke)):
        return None
    return mode.value, stroke.value


def inspect_objects(page):
    """Gate the optional plain native path using geometry before opening a text page."""
    if page.get_rotation() or RAW.FPDFPage_GetAnnotCount(page) != 0:
        return "rotation_or_annotations", []
    if tuple(page.get_bbox()) != (0, 0, *page.get_size()):
        return "crop", []
    lines = []
    text = False
    for obj in page.get_objects():
        if obj.type == RAW.FPDF_PAGEOBJ_TEXT:
            if RAW.FPDFTextObj_GetTextRenderMode(obj) != 0:
                return "non_fill_text", []
            rgba = [ctypes.c_uint() for _ in range(4)]
            if not RAW.FPDFPageObj_GetFillColor(obj, *(ctypes.byref(x) for x in rgba)):
                return "unknown_color", []
            if rgba[3].value != 255 or min(x.value for x in rgba[:3]) >= 230:
                return "uncertain_text", []
            text = True
        elif obj.type == RAW.FPDF_PAGEOBJ_PATH:
            mode = paint_path(obj)
            x, y, r, top = obj.get_bounds()
            if not mode or mode[0] or min(r - x, top - y) > 2:
                return "paint_or_fill", []
            lines.append([x, y, r, top])
        else:
            return "mixed_or_scan", []
    return ("plain" if text else "no_native"), lines


def native_words(page, image, lines):
    sx, sy = image.width / page.get_width(), image.height / page.get_height()

    def rect(b):
        x, y, r, t = b
        return [
            round(x * sx, 3),
            round(image.height - t * sy, 3),
            round(r * sx, 3),
            round(image.height - y * sy, 3),
        ]

    words = []
    chars = []
    line = 0

    def flush():
        if chars:
            boxes = [x[1] for x in chars]
            box = [fn(b[k] for b in boxes) for k, fn in enumerate((min, min, max, max))]
            words.append(
                dict(
                    id=len(words),
                    text="".join(c[0] for c in chars),
                    box=box,
                    source="pdfium",
                    line=line,
                )
            )
            chars.clear()

    textpage = page.get_textpage()
    try:
        for i in range(textpage.count_chars()):
            c = chr(RAW.FPDFText_GetUnicode(textpage, i))
            if c.isspace():
                flush()
                line += int(c == "\n")
                continue
            if not c.isprintable() or c == "\ufffd":
                raise ValueError("nonprinting_native")
            b = rect(textpage.get_charbox(i))
            if not (0 <= b[0] < b[2] <= image.width and 0 <= b[1] < b[3] <= image.height):
                raise ValueError("unplaced_native")
            if chars:
                a = chars[-1][1]
                h = max(a[3] - a[1], b[3] - b[1])
                if b[0] - a[2] > 0.55 * h or abs(b[3] - a[3]) > 0.75 * h or b[0] < a[0] - 0.5 * h:
                    flush()
            chars.append((c, b))
        flush()
    finally:
        textpage.close()
    # A covered word with a uniform footprint invalidates the whole reading.
    gray = image.convert("L")
    for word in words:
        x, y, r, b = word["box"]
        lo, hi = gray.crop((math.floor(x), math.floor(y), math.ceil(r), math.ceil(b))).getextrema()
        if hi - lo < 8:
            raise ValueError("missing_visible_support")
    return words, [rect(b) for b in lines]


def flatten(im):
    if "A" in im.getbands() or "transparency" in im.info:
        base = Image.new("RGB", im.size, "white")
        rgba = im.convert("RGBA")
        base.paste(rgba, mask=rgba.getchannel("A"))
        return base
    return im.convert("RGB")


class Source:
    def __init__(self, file):
        self.file = file
        self.pdf = str(file).lower().endswith(".pdf")
        self.doc = pdf.PdfDocument(file) if self.pdf else Image.open(file)
        self.count = (
            len(self.doc) if self.pdf else self.doc.n_frames if hasattr(self.doc, "n_frames") else 1
        )

    def close(self):
        self.doc.close()

    def page_scale(self, number, dpi):
        """Predict the PDF raster scale without allocating a bitmap."""
        return render_scale(*self.doc.get_page_size(number - 1), dpi)

    def page(self, number, dpi, trusted):
        words, lines = [], []
        if not self.pdf:
            self.doc.seek(number - 1)
            im = flatten(ImageOps.exif_transpose(self.doc))
            if im.width * im.height > MAX_PIXELS:
                k = math.sqrt(MAX_PIXELS / (im.width * im.height))
                im = im.resize((max(1, int(k * im.width)), max(1, int(k * im.height))))
            return im, words, lines, "image"
        page = self.doc[number - 1]
        try:
            scale = render_scale(*page.get_size(), dpi)
            bitmap = page.render(scale=scale, draw_annots=True)
            try:
                im = bitmap.to_pil().convert("RGB")
            finally:
                bitmap.close()
            reason = "composite_only"
            if trusted:
                try:
                    reason, rules = inspect_objects(page)
                    if reason == "plain":
                        words, lines = native_words(page, im, rules)
                except Exception:  # noqa: BLE001
                    reason, words, lines = "native_unreliable", [], []
            return im, words, lines, reason
        finally:
            page.close()


def tess(im, psm, lang="eng", timeout=35):
    """Return positioned words without persisting TSV or images to disk."""
    gray = im.convert("L")
    blob = f"P5\n{gray.width} {gray.height}\n255\n".encode() + gray.tobytes()
    proc = subprocess.run(
        ["tesseract", "stdin", "stdout", "-l", lang, "--psm", str(psm), "tsv"],
        input=blob,
        capture_output=True,
        timeout=timeout,
        env=dict(os.environ, OMP_THREAD_LIMIT="1", OMP_NUM_THREADS="1"),
    )
    if proc.returncode:
        raise RuntimeError(f"ocr_exit_{proc.returncode}")
    result = []
    for line in proc.stdout.decode("utf8").splitlines()[1:]:
        fields = line.split("\t", 11)
        if len(fields) != 12 or fields[0] != "5" or not fields[11].strip():
            continue
        x, y, w, h = map(int, fields[6:10])
        if w > 0 and h > 0:
            result.append(
                dict(
                    id=len(result),
                    text=fields[11].strip(),
                    box=[x, y, x + w, y + h],
                    confidence=float(fields[10]),
                    line=".".join(fields[2:5]),
                    source="tesseract",
                )
            )
    return result


def edge_coverage(image, words):
    """Share of high-contrast transitions near words, used only to trigger review."""
    gray = image.convert("L")
    gray.thumbnail((900, 900))
    a = np.asarray(gray, dtype=np.int16)
    edges = np.zeros(a.shape, dtype=bool)
    edges[1:] |= np.abs(a[1:] - a[:-1]) >= 32
    edges[:, 1:] |= np.abs(a[:, 1:] - a[:, :-1]) >= 32
    total = int(edges.sum())
    sx, sy = gray.width / image.width, gray.height / image.height
    for word in words:
        x, y, r, b = word["box"]
        edges[
            max(0, int(y * sy) - 1) : math.ceil(b * sy) + 2,
            max(0, int(x * sx) - 1) : math.ceil(r * sx) + 2,
        ] = False
    return round(1 - int(edges.sum()) / max(1, total), 4), total


def visible_tokens(image, tokens, route, y_offset=0):
    """Quarantine shape-like OCR on solid dark paint without retaining its text."""
    keep = []
    for token in tokens:
        x, y, r, b = token["box"]
        crop = image.crop((x, y, r, b)).convert("L")
        if crop.getpixel((crop.width // 2, crop.height // 2)) <= 48:
            hist = crop.histogram()
            # Require both an opaque interior and negligible contrast support.
            area = crop.width * crop.height
            if sum(hist[:49]) >= 0.98 * area and sum(hist[96:]) < 0.005 * area:
                route.setdefault("excluded_paint", []).append([x, y + y_offset, r, b + y_offset])
                continue
        keep.append(dict(token, id=len(keep)))
    return keep


def strips(image, lang, route):
    """Choose low-ink cuts and retain tokens by disjoint center ownership."""
    luminance = np.asarray(image.convert("L"))
    mass = np.mean(luminance < 175, axis=1)
    w, h = image.size
    cuts = [0]
    for y in (h // 4, h // 2, 3 * h // 4):
        delta = min(h // 18, 48)
        cuts.append(min(range(y - delta, y + delta + 1), key=lambda k: (mass[k], abs(k - y))))
    cuts.append(h)
    retained = []
    for idx, (top, bottom) in enumerate(zip(cuts, cuts[1:], strict=False)):
        margin = min((bottom - top) // 6, 36)
        a, b = max(0, top - margin), min(h, bottom + margin)
        evidence = dict(psm=11, strip=idx, extent=[a, b], owned=[top, bottom])
        route["attempts"].append(evidence)
        try:
            piece = image.crop((0, a, w, b))
            tokens = visible_tokens(piece, tess(piece, 11, lang, timeout=24), route, a)
        except (OSError, RuntimeError, subprocess.TimeoutExpired) as exc:
            evidence["error"] = type(exc).__name__
            continue
        count = 0
        for word in tokens:
            x, y, r, z = word["box"]
            if not top <= a + (y + z) / 2 < bottom:
                continue

            # The same oversized word can cross a cut with different estimated centers.
            # Keep the first occurrence when both text and footprint agree.
            def duplicate(previous, word=word, x=x, y=y, r=r, z=z, a=a):
                if word["text"] != previous["text"]:
                    return False
                u, v, s, t = previous["box"]
                both = max(0, min(r, s) - max(x, u)) * max(0, min(z + a, t) - max(y + a, v))
                return both > 0.60 * min((s - u) * (t - v), (r - x) * (z - y))

            if y + a < top + margin and any(duplicate(other) for other in retained):
                continue
            retained.append(
                dict(word, id=len(retained), box=[x, y + a, r, z + a], line=f"{idx}.{word['line']}")
            )
            count += 1
        evidence["words"] = count
    return retained


def acquire(image, words, reason, lang):
    """The blank test is intentionally strict. A noisy scan stays reviewable."""
    lo, hi = image.convert("L").getextrema()
    route = dict(reason=reason, luma_range=[lo, hi], attempts=[])
    if words:
        return "read", words, route
    if all(pair == (255, 255) for pair in image.getextrema()):
        return "blank", [], route
    if hi == lo:
        return "uncertain", [], route
    best, top = [], -1
    for psm in (11, 6):
        try:
            words = visible_tokens(image, tess(image, psm, lang), route)
            covered, pixels = edge_coverage(image, words)
            route["attempts"].append(
                dict(psm=psm, words=len(words), edge_coverage=covered, edges=pixels)
            )
        except (OSError, RuntimeError, subprocess.TimeoutExpired) as e:
            route["attempts"].append(dict(psm=psm, error=type(e).__name__))
            if isinstance(e, FileNotFoundError):
                break
            continue
        if words and covered > top:
            top, best = covered, words
            route["selected_psm"] = psm
        if words and (covered >= 0.20 or pixels < 200):
            return "read", words, route
        if words and len(words) >= 12:
            break
    if (
        not best
        and image.height >= 384
        and any(a.get("error") == "TimeoutExpired" for a in route["attempts"])
    ):
        best = strips(image, lang, route)
        if best:
            route["selected_psm"] = "strips"
    if best:
        route["needs_coverage_review"] = True
        return "uncertain", best, route
    return ("failed" if all("error" in x for x in route["attempts"]) else "uncertain"), [], route
