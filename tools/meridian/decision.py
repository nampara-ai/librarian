"""Context proposes a reading. Original ink and separate optical systems judge it."""

import hashlib
import re
import subprocess

import numpy as np
from PIL import Image, ImageFilter, ImageOps

if __package__:
    from .capture import tess
else:
    from capture import tess

CONFUSABLES = str.maketrans({"I": "1", "l": "1", "|": "1", "o": "0", "O": "0", "S": "5", "B": "8"})
AMOUNT = re.compile(r"[(+−-]?[$€£]?\d+(?:[,.]\d+)*[%)]?")
PROTECTED = re.compile(
    r"\b(?:code|ref(?:erence)?|identifier|id|part|lot|serial|sku|model|bin|account|invoice|isbn|pin|version)\b",
    re.I,
)
TYPED = re.compile(
    r"\b(?:quantity|qty|amount|price|subtotal|sales|balance|page|pages|total|volume|cost|units|count|rate|tax|year)\b",
    re.I,
)


def suspects(words):
    """Analyze local baselines and right-edge neighbors without using file identity."""
    numbers = [w for w in words if AMOUNT.fullmatch(w["text"])]
    for w in words:
        text = w["text"]
        if len(text) > 32 or not any(c.isdigit() for c in text):
            continue
        candidate = text.translate(CONFUSABLES)
        if candidate == text or not AMOUNT.fullmatch(candidate):
            continue
        x, y, r, b = w["box"]
        h = max(1, b - y)
        near = []
        for n in numbers:
            nx, ny, nr, nb = n["box"]
            if (
                abs(nr - r) < h * 0.85
                and 0.6 * h < abs(nb - b) < 16 * h
                and 0.4 * h < nb - ny < 2.5 * h
            ):
                near.append(n)
        lines = {round(n["box"][3] / h) for n in near}
        row = sorted(
            [other for other in words if abs(other["box"][3] - b) < 0.45 * h],
            key=lambda other: other["box"][0],
        )
        at = next(i for i, a in enumerate(row) if a["id"] == w["id"])
        left = " ".join(t["text"] for t in row[max(0, at - 4) : at])
        right = " ".join(t["text"] for t in row[at + 1 : at + 3])
        context = "untyped"
        if PROTECTED.search(left):
            context = "identifier"
        elif TYPED.search(left) or re.match(r"^(units|kg|lbs|USD|EUR|GBP)\b", right, re.I):
            context = "measured"
        elif len(lines) >= 3 and at == len(row) - 1 and at > 0:
            context = "numeric_lane"
        changes = sum(i != j for i, j in zip(text, candidate, strict=True))
        yield dict(
            kind="confusable",
            word_id=w["id"],
            original=text,
            proposed=candidate,
            box=w["box"],
            context=context,
            changes=changes,
            neighbor_ids=[n["id"] for n in near],
        )


def window(image, box):
    x, y, r, b = box
    pw = max(2, round(0.12 * (b - y)))
    ph = max(2, round(0.14 * (b - y)))
    return [
        max(0, round(x) - pw),
        max(0, round(y) - ph),
        min(image.width, round(r) + pw),
        min(image.height, round(b) + ph),
    ]


def variants(crop):
    """Enumerate low-cost views of the final print, deduplicating identical pixels."""
    gray = crop.convert("L")
    if gray.width > 2000 or gray.height > 240:
        gray.thumbnail((2000, 240))
    if gray.height < 24 and gray.width < 750:
        gray = gray.resize((gray.width * 2, gray.height * 2), Image.Resampling.LANCZOS)
    a = np.asarray(gray)
    if np.median(np.concatenate((a[0], a[-1], a[:, 0], a[:, -1]))) < 110:
        gray = ImageOps.invert(gray)
    lo, hi = gray.getextrema()
    yield (
        "original_luma"
        if gray.size == crop.size and gray.tobytes() == crop.convert("L").tobytes()
        else "normalized",
        gray,
    )
    if hi - lo < 180:
        yield "stretch", ImageOps.autocontrast(gray, cutoff=1)
    yield "sharp", gray.filter(ImageFilter.UnsharpMask(radius=1.0, percent=125, threshold=2))
    yield "midpoint", gray.point([255 if i > (lo + hi) // 2 else 0 for i in range(256)])
    for gamma in (0.65, 1.55):
        yield f"gamma_{gamma}", gray.point([round(255 * (i / 255) ** gamma) for i in range(256)])
    if crop.mode == "RGB" and crop.size == gray.size:
        channels = crop.split()
        ranges = [int(np.ptp(np.asarray(ch))) for ch in channels]
        if max(ranges) > hi - lo + 20:
            yield "high_contrast_channel", channels[ranges.index(max(ranges))]


def optical_evidence(crop, reader):
    witnesses = []
    seen = set()
    tried = 0
    for name, im in variants(crop):
        tried += 1
        sha = hashlib.sha256(im.tobytes()).hexdigest()
        if sha in seen:
            continue
        seen.add(sha)
        if reader is None:
            continue
        obs = reader.read(im)
        witnesses.append(
            dict(
                name=name,
                sha256=sha,
                text=obs["text"],
                margin=obs["margin"],
                recovery=bool(obs.get("recovery", False)),
                size=list(im.size),
                glyphs=obs["glyphs"] if len(witnesses) == 0 else [],
            )
        )
    return dict(views=tried, unique=len(seen), optical=witnesses)


def decision(event, evidence):
    """Policy has no calibrated probability. All suggested changes remain reversible."""
    reads = evidence["optical"]
    target = event["proposed"]
    agree = sum(item["text"] == target for item in reads)
    if event["context"] == "identifier":
        return "preserve", "identifier_context"
    if event["context"] == "untyped" or event["changes"] > 1:
        return "review", "ambiguous_schema"
    verification = evidence.get("verification")
    if verification and (verification.get("needs_review") or verification.get("text") != target):
        return "review", "line_readers_uncertain"
    if any(item.get("recovery") for item in reads):
        return "review", "segmentation_recovery"
    if not reads or reads[0]["text"] != target or agree * 3 < 2 * len(reads):
        return "review", "insufficient_shape_support"
    if evidence.get("second") != target:
        return "review", "second_reader_disagrees"
    if event["context"] == "numeric_lane":
        return "review", "possible_exception_in_column"
    return "suggest", "typed_and_visually_supported"


def investigate(words, image, reader, limit, lang="eng", committee=None):
    events = []
    candidates = sorted(
        suspects(words),
        key=lambda s: (s["context"] not in ("measured", "numeric_lane"), s["word_id"]),
    )
    for i, event in enumerate(candidates):
        if i >= limit:
            event.update(action="review", reason="crop_budget")
        else:
            area = window(image, event["box"])
            crop = image.crop(area)
            ev = dict(area=area, sha256=hashlib.sha256(crop.tobytes()).hexdigest(), optical=[])
            try:
                if committee is not None:
                    try:
                        result = committee.read(crop)
                        ev["verification"] = dict(
                            text=result["text"],
                            selected=result["selected"],
                            needs_review=result["needs_review"],
                            alternatives=[
                                {
                                    k: obs[k]
                                    for k in ("reader", "text", "error", "confidence")
                                    if k in obs
                                }
                                for obs in result["observations"]
                                if not obs.get("skipped")
                            ],
                        )
                    except Exception as e:  # noqa: BLE001
                        ev["verification"] = dict(error=type(e).__name__, needs_review=True)
                ev.update(optical_evidence(crop, reader))
                if reader and event["context"] != "identifier":
                    sample = ImageOps.expand(crop, border=10, fill="white")
                    result = tess(sample, 7, lang, timeout=6)
                    ev["second"] = " ".join(t["text"] for t in result)
                action, reason = decision(event, ev)
            except (ValueError, RuntimeError, OSError, subprocess.TimeoutExpired) as e:
                action, reason = "review", type(e).__name__
            event.update(evidence=ev, action=action, reason=reason)
        events.append(event)
    return events


def continuity(pages):
    flags = []
    for a, b, c in zip(pages, pages[1:], pages[2:], strict=False):
        if a["number"] + 1 != b["number"] or c["number"] != b["number"] + 1:
            continue
        if b["status"] == "read" or not a["words"] or not c["words"]:
            continue
        prior = [i for b0 in a["blocks"] if b0["role"] == "text" for i in b0["word_ids"]]
        following = [i for b0 in c["blocks"] if b0["role"] == "text" for i in b0["word_ids"]]
        if not prior or not following:
            continue
        tail = a["words"][prior[-1]]["text"]
        head = c["words"][following[0]]["text"]
        if tail[-1:] not in (".", "!", "?") or head[:1].islower():
            flags.append(
                dict(
                    kind="check_continuity",
                    page=b["number"],
                    status=b["status"],
                    before=a["number"],
                    after=c["number"],
                )
            )
    return flags
