"""Independent final checks on the output of the numbered-schedule pass.

The raw decision and both inputs remain immutable. Every change requires
a visible second source of evidence. Keep the old holds for inspection.
"""

import argparse
import hashlib
import json
import os
import re
from bisect import bisect_right
from collections import Counter
from copy import deepcopy
from pathlib import Path

from evidence import bridge, p


def mirrored(t, lookup, stats):
    if len(t["columns"]) < 3 or len(t["rows"]) < 4:
        return
    j = len(t["columns"]) - 1
    head = t["election"]["index_heading"]
    if t["columns"][j] != [lookup[head].t] or len(t["header_word_ids"][j]) != 1:
        return
    if not all(
        len(r["word_ids"][j]) == 1
        and r["prefix"] == r["values"][j] == lookup[r["word_ids"][j][0]].t
        and r["ordinal_word_ids"] != r["word_ids"][j]
        and r["formats"][j] == "amount"
        for r in t["rows"]
    ):
        return
    t["election"]["opposite_heading_ids"] = t["header_word_ids"].pop()
    for key in ("columns", "positions"):
        t[key].pop()
    t["election"]["opposite_edge"] = t["election"]["edges"].pop()
    for r in t["rows"]:
        r["mirror_word_ids"] = r["word_ids"].pop()
        for key in ("values", "formats"):
            r[key].pop()
        stats["index_reclassified"] += 1
    t["review"].append("mirrored_index")


def captions(t, lookup, notes, stats):
    # Move a raised terminal reference after the lower words that share
    # its baseline. Keep the original spelling, ID and note definition.
    for j, path in enumerate(t["header_word_ids"]):
        for k, group in enumerate(path):
            for i, token in enumerate(group[:-1]):
                w = lookup[token]
                tail = [lookup[x] for x in group[i + 1 :]]
                if w.t not in notes or not all(
                    v.x < w.x
                    and w.em < 0.8 * v.em
                    and 0 < v.y - w.y < 0.8 * v.em
                    and any(c.isalpha() for c in v.t)
                    for v in tail
                ):
                    continue
                ordered = group[:i] + group[i + 1 :] + [token]
                t["header_word_ids"][j][k] = ordered
                t["columns"][j][k] = p.text([lookup[a] for a in ordered])
                t["election"]["note_ids"][w.t] = notes[w.t]
                stats["attached_header_note"] += 1
                break


def restore(t, ls, lookup, notes, stats, which):
    # A detached superscript can fall before the line containing its
    # parentheses. Prove its ownership by enclosure, matching definition,
    # type size, and the complete partition of both adjacent lines.
    if "ambiguous_sign" not in t["review"] or not notes:
        return
    edges = t["election"]["edges"]
    width = len(edges) - 1
    used = {i for r in t["rows"] for group in r["word_ids"] for i in group}
    eligible = {}
    for r in t["rows"]:
        n = r["physical_line"]
        if (
            n >= len(ls)
            or len(r["ordinal_word_ids"]) != 1
            or ls[n][0].i != r["ordinal_word_ids"][0]
        ):
            return
        cells = [[] for _ in range(width)]
        for w in ls[n]:
            if w.x < edges[0]:
                continue
            j = bisect_right(edges, w.x) - 1
            if j >= width or w.left < edges[j] or w.r > edges[j + 1]:
                return
            cells[j].append(w)
        eligible[n] = (r, cells)
    proven = {}
    for n, (_, cells) in eligible.items():
        if not n or n - 1 in eligible:
            continue
        raised = [w for w in ls[n - 1] if w.x >= edges[0]]
        if not raised:
            continue
        if not all(w.t in notes and edges[0] < w.x < edges[-1] for w in raised):
            continue
        proof = []
        for w in raised:
            j = bisect_right(edges, w.x) - 1
            if len(cells[j]) != 2:
                break
            a, b = cells[j]
            if not (
                a.t == "("
                and b.t == ")"
                and a.x < w.x < b.x
                and w.em < 0.8 * a.em
                and 0 < a.y - w.y < 0.8 * a.em
                and 0 < b.y - w.y < 0.8 * b.em
                and w.i not in used
            ):
                break
            proof.append((j, w))
        if len(proof) == len(raised) and len({j for j, w in proof}) == len(proof):
            proven[n] = proof
    # Move a cited terminal note from the preceding stub only if it
    # lies immediately to the upper right of the next printed label.
    for n in proven:
        if n - 2 not in eligible:
            continue
        prev = eligible[n - 2][0]
        curr = eligible[n][0]
        old = prev["label_word_ids"]
        last = lookup[curr["label_word_ids"][-1]]
        if len(old) < 2:
            continue
        w = lookup[old[-1]]
        if (
            which[w.i] == n - 1
            and w.t in notes
            and w.em < 0.8 * last.em
            and 0 < last.y - w.y < last.em
            and 0 < w.x - last.r < last.em
        ):
            curr["label_word_ids"].append(old.pop())
            for row in (curr, prev):
                row["label"] = p.text([lookup[i] for i in row["label_word_ids"]])
            stats["attached_stub_note"] += 1
    for n, (r, cells) in eligible.items():
        if n not in proven and n + 2 not in proven:
            continue
        # Require complete coverage between the ordinal baselines.
        for j, w in proven.get(n, []):
            cells[j].insert(1, w)
        additions = []
        for j, cell in enumerate(cells):
            if not cell:
                break
            if len(cell) == 3 and cell[1].t in notes and (cell[0].t, cell[2].t) == ("(", ")"):
                continue
            if len(cell) != 1:
                break
            word = cell[0]
            pair = p.parse(word.t)
            if (
                not pair
                or pair[0] is None
                or pair[1] != "amount"
                or not re.fullmatch(r"[-+−]?[0-9,]+[.][0-9]+", word.t)
            ):
                break
            if r["values"][j] is not None:
                if [word.i] != r["word_ids"][j] or pair != (r["values"][j], r["formats"][j]):
                    break
            elif word.i not in used:
                additions.append((j, word, pair))
            else:
                break
        else:
            for j, word, pair in additions:
                r["values"][j], r["formats"][j] = pair
                r["word_ids"][j] = [word.i]
                used.add(word.i)
                stats["recovered_signed_core"] += 1
    if proven:
        t["election"]["note_evidence"] = [
            [cells[j][0].i, w.i, cells[j][-1].i]
            for n, pairs in proven.items()
            for cells in [eligible[n][1]]
            for j, w in pairs
        ]


def adjust(doc, report, stats):
    tables = report["tables"]
    if (
        len(tables) != 1
        or report["withheld"]
        or len(doc["pages"]) != 1
        or tables[0].get("election", {}).get("route") != "numbered_schedule"
    ):
        return report
    t = deepcopy(tables[0])
    page = doc["pages"][0]
    ls, which = bridge.geometry.row_index(page)
    lookup = {w.i: w for row in ls for w in row}
    last = max(which[i] for r in t["rows"] for g in r["word_ids"] for i in g)
    notes = {
        row[0].t[:-1]: p.ids(row)
        for row in ls[last + 1 :]
        if re.fullmatch(r"[1-9]\d?\.", row[0].t) and any(c.isalpha() for c in p.text(row))
    }
    mirrored(t, lookup, stats)
    captions(t, lookup, notes, stats)
    restore(t, ls, lookup, notes, stats, which)
    if t == tables[0]:
        return report
    updated = bridge.reader.project(doc, complete_paths=True, extract=lambda _: ([t], None))
    updated.update({k: report[k] for k in ("source_blake3", "layout_blake3", "mode")})
    if not updated["tables"]:
        raise ValueError("Verification made headings ambiguous")
    return updated


def run(run_dir, layouts, pdfs):
    receipt = json.loads(run_dir.with_suffix(".json").read_bytes())
    dest = run_dir / "checked"
    dest.mkdir()
    before, after = hashlib.sha256(), hashlib.sha256()
    stats = Counter()
    for name, _file, h, doc in bridge.reader.load_data(layouts, pdfs):
        raw = (run_dir / "decision" / (name + ".json")).read_bytes()
        before.update(hashlib.sha256(raw).digest())
        report = json.loads(raw)
        if report["layout_blake3"] != h or report["source_blake3"] != doc["source_blake3"]:
            raise ValueError("Input changed")
        result = adjust(doc, report, stats)
        bridge.reader.verified(doc, result)
        stats["documents"] += 1
        stats["modified"] += int(result is not report)
        data = (json.dumps(result, ensure_ascii=False, sort_keys=True) + "\n").encode()
        after.update(hashlib.sha256(data).digest())
        (dest / (name + ".json")).write_bytes(data)
    if before.hexdigest() != receipt["outputs"]["decision"]:
        raise ValueError("Decision set changed")
    return dict(
        prior=before.hexdigest(),
        checked=after.hexdigest(),
        stats=stats,
        script=bridge.reader.sha(Path(__file__)),
    )


if __name__ == "__main__":
    os.umask(0o077)
    ap = argparse.ArgumentParser(description=__doc__)
    for key in ("run_dir", "layouts", "pdfs"):
        ap.add_argument(key, type=Path)
    print(json.dumps(run(**vars(ap.parse_args())), sort_keys=True, indent=2))
