"""Audit paired ownership transitions at printed amount slots on three frozen arms."""

import argparse
import json
import re
from collections import Counter, defaultdict
from decimal import Decimal
from pathlib import Path

import score
from forensic_external.score import locate
from transactions import MANIFEST, account, check, digest, fold, sha


def read(path):
    return json.loads(path.read_bytes())


def physical(doc, page, report, states):
    """Rebuild the evidence check at each slot independently of its declared path."""
    words = [
        (
            w["bbox"]["x"] + w["bbox"]["w"] / 2,
            w["bbox"]["y"] + w["bbox"]["h"] / 2,
            w["text"].strip(),
        )
        for w in page["words"]
    ]
    boxes, printed = {}, {}
    for i, ((stub, values), cells) in enumerate(
        zip(doc["rows"], doc["boxes"], strict=True), doc["first_line"]
    ):
        for head, value, b in zip(doc["columns"], values, cells, strict=True):
            if value is None:
                continue
            key = (f"{account(stub)}ordinal{i}end", fold(head))
            boxes[key] = b
            printed[key] = value
    check(states.keys() == boxes.keys(), "Slot inventory mismatch")
    support, cores = locate(words, boxes)
    evidence = defaultdict(list)
    for table in report["tables"]:
        for row in table["rows"]:
            for value, ids in zip(row["values"], row["word_ids"], strict=True):
                if value is None:
                    continue
                core = frozenset(i for i in ids if any(c.isdecimal() for c in words[i][2]))
                k = cores.get(core)
                if k is None:
                    continue
                exact_spelling = printed[k] == "".join(words[i][2] for i in ids)
                evidence[k].append(
                    (Decimal(value), exact_spelling and set(ids) == support[k], tuple(ids))
                )
    return printed, evidence


def strict_keys(doc, page, report, states):
    # An amount at the correct address can belong to a different owner.
    # Attribute a physical key only when the same claim is the exact one
    # at the normalized account/line/path. Rebuild that identity
    # separately and require agreement with the frozen strict count.
    lines = defaultdict(set)
    for pos, (stub, _) in enumerate(doc["rows"], doc["first_line"]):
        lines[account(stub)].add(pos)

    def label(row):
        text = row["label"].strip()
        m = re.match(r"^(\d+)\.?\s*(?=[A-Za-z])", text)
        tag = account(text[m.end() :] if m else text)
        prefix = row.get("prefix", "").strip().rstrip(".")
        supplied = {int(v) for v in (prefix, m[1] if m else "") if v and v.isdecimal()}
        if not supplied:
            supplied = lines[tag]
        if len(supplied) == 1 and supplied <= lines[tag]:
            return f"{tag}ordinal{next(iter(supplied))}end"
        return "unresolved"

    tally, status = score.measure(doc, report, page)
    check(status == states, "Changed logical states")
    printed, evidence = physical(doc, page, report, states)
    assigned = defaultdict(list)
    for table in report["tables"]:
        for row in table["rows"]:
            for head, val, ids in zip(
                table["columns"], row["values"], row["word_ids"], strict=True
            ):
                if val is not None:
                    assigned[label(row), fold(" ".join(head))].append(tuple(ids))
    # A unique physical observation and unique logical claim need the same
    # ordered IDs, including on pages with repeated decimal strings.
    strict = {
        k
        for k, v in states.items()
        if v == "exact"
        and len(evidence[k]) == 1
        and evidence[k][0][1]
        and evidence[k][0][2] == assigned[k][0]
    }
    check(len(strict) == tally["strict_exact"], "Strict count mismatch")
    return strict, printed, tally


def audit(root, key, name, layout, reports):
    summary, allstates = score.evaluate(root, key, layout, reports)
    details = {}
    for stem, doc in key.items():
        page = read(layout / (stem + ".layout.json"))["pages"][0]
        report = read(reports / (stem + ".json"))
        states = {(stub, head): v for (f, stub, head), v in allstates.items() if f == stem}
        strict, printed, counts = strict_keys(doc, page, report, states)
        details[stem] = (states, strict, printed, counts)
    check(sum(len(d[1]) for d in details.values()) == summary["total"]["strict_exact"], name)
    return summary, details


def compare(a, b):
    left, s, printed, _ = a
    right, t, other, _ = b
    check(printed == other, "Different printed keys")
    out = Counter(
        {
            f"{prefix}{metric}_{role}": 0
            for metric in ("exact", "strict")
            for prefix in ("", "negative_")
            for role in ("both", "lost", "gained", "neither")
        }
    )
    for k, v in left.items():
        out[f"{v}_to_{right[k]}"] += 1
        for metric, was, now in (
            ("exact", v == "exact", right[k] == "exact"),
            ("strict", k in s, k in t),
        ):
            state = ("both" if now else "lost") if was else ("gained" if now else "neither")
            out[f"{metric}_{state}"] += 1
            if printed[k].startswith("-"):
                out[f"negative_{metric}_{state}"] += 1
    return out


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("root", type=Path)
    p.add_argument(
        "--arm", nargs=3, action="append", required=True, metavar=("NAME", "LAYOUTS", "REPORTS")
    )
    a = p.parse_args()
    key = read(a.root / "truth.json")
    check(digest(key) == read(MANIFEST)["answers"], "Different references")
    names = [r[0] for r in a.arm]
    check(len(names) == len(set(names)) == 3, "Supply three named arms")
    summaries, details = {}, {}
    for n, layouts, reports in a.arm:
        summaries[n], details[n] = audit(a.root, key, n, Path(layouts), Path(reports))
    check(len({s["parse_log_sha256"] for s in summaries.values()}) == 1, "Layouts differ")
    out = {}
    for stem, doc in key.items():
        for tag in ("all", "family/" + doc["family"], "date/" + doc["date"], "page/" + stem):
            panel = out.setdefault(
                tag, dict(arms=defaultdict(Counter), compared_to=defaultdict(Counter))
            )
            for n in names:
                panel["arms"][n].update(details[n][stem][3])
            for n in names[:2]:
                panel["compared_to"][n].update(compare(details[n][stem], details[names[2]][stem]))
    print(
        json.dumps(
            dict(
                candidate=names[-1],
                truth_sha256=digest(key),
                scorer_sha256=sha(Path(score.__file__).read_bytes()),
                tool_sha256=sha(Path(__file__).read_bytes()),
                receipts={n: s["artifacts_sha256"] for n, s in summaries.items()},
                panels=out,
            ),
            indent=2,
            sort_keys=True,
        )
    )


if __name__ == "__main__":
    main()
