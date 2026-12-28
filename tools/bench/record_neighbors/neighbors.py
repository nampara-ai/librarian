"""Prospective table versus page warning evaluation on neighboring statements."""

import argparse
import json
import re
import sys
from collections import Counter, defaultdict
from itertools import product
from pathlib import Path

HERE = Path(__file__).resolve().parent
COMMON = HERE.parent / "record_challenge"
sys.path.insert(0, str(COMMON))

from assess import evaluate  # noqa: E402
from create import Form, appearance, boundaries, cents, sha  # noqa: E402
from run import checked, digest, execute  # noqa: E402
from verify import check_files, check_reference, oracle  # noqa: E402

POSITIONS = ("across_near", "across_far", "below_near", "below_far")
TYPES = ("twin", "stagger", "sparse")
INKS = ("cell_boxes", "bar_group", "short_caps")
STUBS = (
    ("Gallery", "Stone", "Elm", "Ash", "Cedar", "Pine", "Oak", "Maple"),
    ("Workshop", "Weaving", "Metalwork", "Joinery", "Casting", "Pottery", "Print", "Glass"),
)


def schedule(form, x, y, kind, serial):
    t = len(form.tables)
    flat = t and kind == "stagger"
    depth = 1 if flat else 2
    xs = boundaries(x, [92, 66, 64, 66, 64])
    ys = boundaries(y, [24] * depth + [22 if flat else 24] * 7)
    form.tables.append(dict(box=[x, y, xs[-1], ys[-1]], rows=len(ys) - 1, cols=5, depth=depth))

    def cell(r, c, text, rs=1, cs=1, **props):
        box = [xs[c], ys[r], xs[c + cs], ys[r + rs]]
        form.cells.append(dict(t=t, r=r, c=c, text=text, rs=rs, cs=cs, box=box, **props))
        return len(form.cells) - 1

    cell(0, 0, STUBS[t][0], rs=depth)
    headers = [[] for _ in range(4)]
    if not flat:
        for j, name in enumerate(("Rental", "Royalties") if t else ("Bids", "Ads")):
            parent = cell(0, 2 * j + 1, name, cs=2)
            for path in headers[2 * j : 2 * j + 2]:
                path.append(parent)
    for j, path in enumerate(headers):
        path.append(cell(depth - 1, j + 1, str(2024 - (j if flat else j % 2))))
    for i, name in enumerate(STUBS[t][1:]):
        r = i + depth
        label = cell(r, 0, name)
        for j, path in enumerate(headers):
            if t and kind == "sparse" and (i + j) % 3 == 1:
                cell(r, j + 1, "")
                continue
            a = (serial * 4367 + i * 1799 + j * 8123 + t * 6331) % 65021 + 224
            value = -9215 if (i + j) % 5 == 0 else (-a if (i + j + t) % 3 == 0 else a)
            cell(
                r,
                j + 1,
                appearance(value, i + t),
                heads=path,
                label=label,
                decimal=cents(value),
                subtotal=False,
            )


def generate(root):
    folder = root / "pdfs"
    folder.mkdir(parents=True)
    designs, pages = {}, {}
    for serial, (position, kind) in enumerate([*product(POSITIONS, TYPES), ("memo", "control")]):
        name = position + "_" + kind
        form = Form(name)
        form.w = 960
        form.comment(44, 47, "Arts council settlements", True)
        if kind == "control":
            for k in range(3):
                y = 100 + 75 * k
                form.frames.append([44, y, 561, y + 46])
                form.comment(
                    53, y + 19, f"Request {817 + k} was approved by the director in October."
                )
                form.comment(
                    53, y + 34, f"Deposit ({36 + k}.75) has been returned to the workshop."
                )
        else:
            across = position.startswith("across")
            gap = 14 if position.endswith("near") else 136
            shift = 31 if kind == "stagger" else 0
            schedule(form, 44, 86, kind, serial)
            x = 44 + (352 + gap if across else shift)
            y = 86 + (shift if across else 216 + gap)
            schedule(form, x, y, kind, serial)
        design = designs[name] = dict(tables=form.tables, cells=form.cells)
        check_reference(design)
        check, _ = evaluate(design, *oracle(design))
        checked(check["targets"] == check["exact_at_address"], "Reference mismatch")
        for paint in INKS:
            key = f"gallery{len(pages):03d}"
            file = folder / (key + ".pdf")
            form.render(paint, file)
            pages[key] = dict(case=name, paint=paint, pdf=digest(file))
    checked(len({p["pdf"] for p in pages.values()}) == 39, "Duplicated file")
    raw = json.dumps(
        dict(designs=designs, pages=pages), sort_keys=True, separators=(",", ":")
    ).encode()
    (root / "truth.json").write_bytes(raw)
    return sha(raw)


def locked(truth):
    files = [HERE / "neighbors.py", HERE / "PROTOCOL.md", *sorted(COMMON.glob("*.py"))]
    pins = {str(f.relative_to(HERE.parent)): digest(f) for f in files}
    lock = HERE / "study.lock"
    checked(json.loads(lock.read_text()) == dict(files=pins, truth=truth), "Study changed")
    return digest(lock)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--work", required=True, type=Path)
    parser.add_argument("--pdfium", type=Path)
    parser.add_argument("--arm", action="append", default=[], help="NAME=/path/to/librarian")
    args = parser.parse_args()
    checked(__debug__, "Python assertions required")
    work = args.work.resolve()
    work.mkdir(mode=0o700)
    corpus = work / "corpus"
    token = generate(corpus)
    lock = locked(token)
    truth = check_files(corpus, token)
    print("Verified", token)
    if not args.arm:
        return
    pdfium = args.pdfium.resolve(strict=True)
    paths = {"_pdfium": pdfium}
    for arm in args.arm:
        key, path = arm.split("=", 1)
        checked(re.fullmatch("[a-z][a-z0-9_]*", key) and key not in (*paths, "corpus"), "Bad arm")
        paths[key] = Path(path).resolve(strict=True)
    binaries = {k: digest(v) for k, v in paths.items()}
    arms = {}
    for k, exe in paths.items():
        if k == "_pdfium":
            continue
        results, detail = execute(exe, pdfium, work / k, corpus, truth)
        check_files(corpus, token)
        checked(
            lock == locked(token) and all(digest(v) == binaries[a] for a, v in paths.items()),
            "Study changed",
        )
        by_design = defaultdict(Counter)
        total = Counter()
        for case, _, counts, _ in results.values():
            by_design[case].update(counts)
            total.update(counts)
        arms[k] = dict(all=total, by_design=by_design, **detail)
    result = dict(arms=arms, file_sha256=binaries, truth_sha256=token, lock_sha256=lock)
    (work / "report.json").write_text(json.dumps(result, sort_keys=True, indent=2) + "\n")


if __name__ == "__main__":
    main()
