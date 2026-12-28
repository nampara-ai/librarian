"""Compare fixed visual representations on identical page-local digit windows.

Use --window-study and audit the study first. Never substitute a label from
this experiment for a review proposal. Begin a fresh bank for every page.
"""

import argparse
import json
import time
from collections import Counter
from pathlib import Path

import numpy as np
from PIL import Image
from ruled_digits import distinct
from ruled_review import aligned, compact
from ruled_touching import windows


def unit(values):
    lengths = np.linalg.norm(values, axis=1, keepdims=True)
    return np.divide(values, lengths, out=np.zeros_like(values), where=lengths > 0)


def basis(n, outputs):
    return np.exp(2j * np.pi / n * np.outer(np.arange(outputs), np.arange(n)))


# The supplied NumPy expression performs an inverse real transform of a
# 3 x 2 x 28 x 28 tensor. Only four output columns by three rows are used.
# Interior frequencies contribute twice, DC and Nyquist only once.
H = basis(54, 4)[:, :28].copy()
H[:, 1:-1] *= 2
V = basis(28, 3)
C = np.kron(basis(3, 3), basis(2, 2))


def project(batch):
    """Exact first 57 entries in the supplied transposed order, per glyph."""
    dy, dx = np.gradient(batch, axis=(1, 2))
    dyy, dyx = np.gradient(dy, axis=(1, 2))
    dxy, dxx = np.gradient(dx, axis=(1, 2))
    delta = dx - dy
    fields = np.stack([delta, delta, dyy, dxy, dyx, dxx], axis=1) * batch[:, None]
    # Contract space first. Never differentiate across the batch.
    spatial = V @ (fields @ H.T)
    channels = C @ spatial.reshape(len(batch), 6, 12)
    return channels.real.reshape(len(batch), 3, 2, 3, 4).transpose(0, 4, 3, 2, 1).reshape(
        len(batch), 72
    )[:, :57] / (6 * 28 * 54)


def raster(image, rect):
    x, y, r, b = rect
    w, h = r - x, b - y
    if not (0 <= x < r <= image.width and 0 <= y < b <= image.height and h >= 6 and w <= h * 6 / 5):
        return None
    ink = 255 - np.asarray(image.crop(rect), dtype=np.uint8)
    if np.ptp(ink) < 32 or np.count_nonzero(ink > 100) < 4:
        return None
    width = max(1, round(20 * w / h))
    tile = np.zeros((28, 28), float)
    left = (28 - width) // 2
    tile[4:24, left : left + width] = np.asarray(
        Image.fromarray(ink).resize((width, 20), Image.Resampling.LANCZOS)
    )
    return tile


def features(tiles):
    px = unit(tiles.reshape(len(tiles), -1))
    ft = unit(project(tiles))
    small = unit(tiles.reshape(len(tiles), 7, 4, 7, 4).sum(axis=(2, 4)).reshape(len(tiles), 49))
    codes = np.rint(127 * ft).astype(np.int8)
    quant = unit(codes.astype(float))
    return {"pixels": px, "pool": small, "fourier": ft, "packed": quant}


def evidence(samples, query):
    """Same valid same-page sources, geometry limits and row exclusion."""
    h, w, cell = query
    seen = Counter()
    result = []
    for j, (sh, sw, c, label, _) in enumerate(samples):
        if not distinct(c, cell) or seen[label] >= 128:
            continue
        seen[label] += 1
        if abs(sh - h) * 10 > 3 * max(sh, h) or abs(sw * h - w * sh) * 10 > 4 * max(sw * h, w * sh):
            continue
        result.append(j)
    return result if len({samples[i][3] for i in result}) >= 8 else []


def vote(scores, pool, samples, witnesses=None):
    """Return a forced diagnostic and a two-witness vote with abstention."""
    if not pool:
        return None, None
    order = np.argsort(-scores[pool], kind="stable")
    winner = pool[order[0]]
    top = scores[winner]
    label = samples[winner][3]
    runner = None
    second = None
    for pos in order[1:]:
        j = pool[pos]
        if samples[j][3] != label:
            runner = scores[j]
            break
        if second is None and distinct(samples[winner][2], samples[j][2]):
            second = j
    if runner is None or second is None or top <= 0 or scores[second] <= runner:
        return label, None
    if witnesses is not None:
        witnesses.extend([samples[winner][4], samples[second][4]])
    return label, label


PANELS = {
    "consensus": ("native", "pool_two", "fourier_two"),
    "native_pool": ("native", "pool_two"),
    "native_fourier": ("native", "fourier_two"),
    "pool_fourier": ("pool_two", "fourier_two"),
}


def consensus(pos, methods=PANELS["consensus"]):
    """Require two methods to vote and veto any disagreement."""
    votes = [pos[k] for k in methods if k in pos]
    if len(votes) >= 2 and len(set(votes)) == 1:
        return votes[0]
    return None


def alternate_boxes(image, rect, span):
    """Move each interior edge one pixel either way. Keep the outer ink fixed."""
    left, _, right, _ = rect
    x, top, r, bottom = span
    for a in [left] if left == x else [left, left - 1, left + 1]:
        for b in [right] if right == r else [right, right - 1, right + 1]:
            if (a, b) == (left, right):
                continue
            if a >= b or a <= x and left != x or b >= r and right != r:
                yield None
                continue
            ink = np.asarray(image.crop((a, top, b, bottom))) < 155
            rows = np.flatnonzero(ink.any(axis=1))
            if len(rows):
                yield [a, top + int(rows[0]), b, top + int(rows[-1]) + 1]
            else:
                yield None


def sensitivity(image, rect, spans, height, cell, samples, bank, label):
    """Report alternative cuts that preserve both votes. Never change a flag."""
    span = next(s["rect"] for s in spans if s["rect"][0] <= rect[0] < s["rect"][2])
    tried = supported = 0
    for box in alternate_boxes(image, rect, span):
        tried += 1
        if box is None or 4 * (box[3] - box[1]) < 3 * height:
            continue
        tile = raster(image, box)
        if tile is None:
            continue
        x, y, r, b = box
        pool = evidence(samples, (b - y, r - x, cell))
        test = features(tile[None])
        supported += all(
            vote((test[m] @ bank[m].T)[0], pool, samples)[1] == label for m in ("pool", "fourier")
        )
    return dict(alternatives=tried, supported=supported)


def evaluate_page(image, page, review, *, inspection=None):
    cells = review["cells"]
    study = review["window_study"]
    samples = []
    train = []
    for src in study["sources"]:
        cell = cells[src["cell"]]
        (w,) = cell["words"]
        word = page["words"][w]
        for offset, (char, rect) in enumerate(zip(word["text"], src["rects"], strict=True)):
            if not char.isdigit():
                continue
            tile = raster(image, rect)
            if tile is not None:
                x, y, r, b = rect
                samples.append((b - y, r - x, cell, char, [src["cell"], offset]))
                train.append(tile)
    if not train:
        return {}
    bank = features(np.stack(train))
    output = {}
    for pair in study["pairs"]:
        i = pair["cell"]
        cell = cells[i]
        parts = windows(image, cell["ink"], pair["spans"])
        height = max(rect[3] - rect[1] for rect, _ in parts)
        guesses = [{} for _ in parts]
        output[i] = guesses
        for k, ((_, _), hit) in enumerate(zip(parts, pair["windows"], strict=True)):
            if hit:
                j, off = hit["examples"][0]
                word = page["words"][cells[j]["words"][0]]
                d = word["text"][off]
                if d.isdigit():
                    guesses[k]["native"] = d
        queries = []
        ids = []
        for k, (rect, _) in enumerate(parts):
            x, y, r, b = rect
            if 4 * (b - y) < 3 * height:
                continue
            tile = raster(image, rect)
            if tile is None:
                continue
            pool = evidence(samples, (b - y, r - x, cell))
            if pool:
                queries.append(tile)
                ids.append((k, pool))
        if not ids:
            continue
        test = features(np.stack(queries))
        scores = {name: test[name] @ bank[name].T for name in bank}
        scores["hybrid"] = (scores["pixels"] + scores["fourier"]) / 2
        witnesses = [{} for _ in parts] if inspection is not None else None
        for name, dist in scores.items():
            for (k, pool), row in zip(ids, dist, strict=True):
                refs = None
                if witnesses is not None and name in ("pool", "fourier"):
                    refs = witnesses[k][name] = []
                best, strict = vote(row, pool, samples, refs)
                if best is not None:
                    guesses[k][name] = best
                if strict is not None:
                    guesses[k][name + "_two"] = strict
        for pos in guesses:
            for name, methods in PANELS.items():
                agreed = consensus(pos, methods)
                if agreed is not None:
                    pos[name] = agreed
        if witnesses is not None:
            for k in disagreements(cell["proposal"], guesses, "pool_fourier"):
                rect = parts[k][0]
                details = sensitivity(
                    image,
                    rect,
                    pair["spans"],
                    height,
                    cell,
                    samples,
                    bank,
                    guesses[k]["pool_fourier"],
                )
                inspection[i, k] = dict(position=k, rect=rect, examples=witnesses[k], **details)
    return output


def disagreements(proposal, guesses, method):
    """Positions only. Compare digits at equal total length. Leave punctuation intact."""
    if not proposal or len(proposal) != len(guesses):
        return []
    return [
        k
        for k, (ch, pos) in enumerate(zip(proposal, guesses, strict=True))
        if ch.isdigit() and method in pos and ch != pos[method]
    ]


def measure(counts, predictions, cells, key):
    """Measure a diagnostic nearest neighbor separately from a supported vote."""
    counts["proposals"] += sum(bool(c["proposal"]) for c in cells)
    for i, guesses in predictions.items():
        proposed = cells[i]["proposal"]
        if proposed and len(proposed) == len(guesses):
            counts["equal_length_proposals"] += 1
            for name in {n for pos in guesses for n in pos}:
                if any(a.isdigit() and name in g for a, g in zip(proposed, guesses, strict=True)):
                    counts[name + "_checked"] += 1
                if disagreements(proposed, guesses, name):
                    counts[name + "_all_flags"] += 1
    for *area, ref in key:
        ids = [i for i, c in enumerate(cells) if aligned(area, c["rect"])]
        if len(ids) != 1 or ids[0] not in predictions:
            continue
        i = ids[0]
        ref = compact(ref)
        guesses = predictions[i]
        counts["matched_cells"] += 1
        proposed = cells[i]["proposal"]
        if proposed and len(proposed) == len(guesses):
            for name in {n for pos in guesses for n in pos}:
                if disagreements(proposed, guesses, name):
                    counts[name + ("_false_flags" if ref == proposed else "_caught")] += 1
        if len(guesses) != len(ref):
            counts["wrong_length"] += 1
            counts["unaligned_votes"] += sum("fourier" in g for g in guesses)
            continue
        for ch, pos in zip(ref, guesses, strict=True):
            if not ch.isdigit():
                counts["nondigit_votes"] += "fourier" in pos
                continue
            counts["digits"] += 1
            counts["comparable"] += "fourier" in pos
            for name, pred in pos.items():
                counts[name + ("_right" if ch == pred else "_wrong")] += 1
                if ch != pred:
                    counts[f"{name}_{ch}_as_{pred}"] += 1
                if ch in "68":
                    counts[name + "_" + ch + ("_right" if ch == pred else "_wrong")] += 1
                if name == "packed" and pred != pos["fourier"]:
                    counts["quantization_changes"] += 1


def audit(keys, images, layouts, control, trial, *, flags=None):
    from ruled_windows import audit as check_windows

    baseline = check_windows(keys, images, layouts, control, trial)
    counts = Counter()
    marked = []
    for key in keys:
        path = images / key["file"]
        (page,) = json.loads((layouts / (path.stem + ".layout.json")).read_bytes())["pages"]
        review = json.loads((trial / (path.stem + ".json")).read_bytes())
        with Image.open(path) as png:
            image = png.convert("L")
        start = time.perf_counter()
        inspection = {} if flags == "pool_fourier" else None
        predictions = evaluate_page(image, page, review, inspection=inspection)
        counts["elapsed_ms"] += round(1000 * (time.perf_counter() - start))
        measure(counts, predictions, review["cells"], key["cells"])
        if flags:
            for i, guesses in predictions.items():
                pos = disagreements(review["cells"][i]["proposal"], guesses, flags)
                if pos:
                    item = dict(source_blake3=review["source_blake3"], cell=i, positions=pos)
                    if inspection is not None:
                        item["evidence"] = [inspection[i, k] for k in pos]
                    marked.append(item)
    counts["key_proposals"] = baseline["suggestions"]
    counts["key_errors"] = baseline["wrong_suggestions"]
    for name in PANELS:
        for suffix in ("_checked", "_all_flags", "_caught", "_false_flags"):
            counts.setdefault(name + suffix, 0)
        counts[name + "_missed"] = counts["key_errors"] - counts[name + "_caught"]
        counts[name + "_outside"] = (
            counts[name + "_all_flags"] - counts[name + "_caught"] - counts[name + "_false_flags"]
        )
    if flags:
        return {"counts": dict(counts), "method": flags, "flags": marked}
    return counts


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for arg in ("key", "images", "layouts", "control", "trial"):
        parser.add_argument(arg, type=Path)
    parser.add_argument(
        "--flags",
        choices=sorted(PANELS),
        help="Include source digests, cells and positions. pool_fourier also traces examples and nearby cuts.",
    )
    args = parser.parse_args()
    print(
        json.dumps(
            audit(
                json.loads(args.key.read_bytes()),
                args.images,
                args.layouts,
                args.control,
                args.trial,
                flags=args.flags,
            ),
            sort_keys=True,
        )
    )
