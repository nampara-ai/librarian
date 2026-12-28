"""Compare full signed CPI assignments and inspect placement of digits and signs."""

import argparse
import json
import sys
from collections import Counter, defaultdict
from decimal import Decimal
from pathlib import Path

from prepare import MANIFEST, check, digest, fold, label, sha

BENCH = Path(__file__).resolve().parents[1]
sys.path[:0] = [str(BENCH), str(BENCH / "forensics_transfer")]
from forensics_transfer.score import verify  # noqa: E402


def locate(words, boxes):
    """Physical mapping uses reference boxes and the original native word centers."""
    complete = {}
    digits = {}
    for k, (x, y, r, b) in boxes.items():
        support = {
            i for i, w in enumerate(words) if x - 1 <= w[0] <= r + 1 and y - 1 <= w[1] <= b + 1
        }
        core = frozenset(i for i in support if any(c.isdecimal() for c in words[i][2]))
        if not core:
            continue
        check(core not in digits, "Nonunique mapped digits")
        complete[k] = support
        digits[core] = k
    return complete, digits


def measure(doc, report, page):
    words = [
        (
            w["bbox"]["x"] + w["bbox"]["w"] / 2,
            w["bbox"]["y"] + w["bbox"]["h"] / 2,
            w["text"].strip(),
        )
        for w in page["words"]
    ]
    truth, boxes, missing, raw = {}, {}, set(), {}
    for (stub, vs), bs in zip(doc["rows"], doc["boxes"], strict=True):
        for head, v, b in zip(doc["columns"], vs, bs, strict=True):
            k = label(stub), fold(head)
            check(k not in truth and k not in missing, "Key collision")
            if v is None:
                missing.add(k)
                continue
            raw[k] = v
            truth[k] = Decimal(v.replace(",", ""))
            boxes[k] = b
    support, cores = locate(words, boxes)
    out = Counter(
        pages=1,
        targets=len(truth),
        negative=0,
        negative_exact=0,
        negative_strict=0,
        zero=0,
        zero_exact=0,
        emitted=0,
        missing_slots=len(missing),
        at_missing=0,
        outside=0,
        exact=0,
        wrong=0,
        sign_only=0,
        multiple=0,
        unassigned=0,
        strict_exact=0,
        multiple_emissions=0,
        missing_references=0,
        reused_word_ids=0,
        unmapped_targets=len(truth) - len(cores),
        unlocated_claims=0,
        located=0,
        physical_exact=0,
        physical_wrong_polarity=0,
        physical_duplicate=0,
        physical_omitted=0,
        physical_omitted_negative=0,
        physical_wrong_owner=0,
        physical_wrong_value=0,
        physical_exact_value=0,
        physical_exact_core_negative=0,
        physical_wrong_label=0,
        physical_wrong_heading=0,
    )
    seen, used = set(), set()
    claims, physical = defaultdict(list), defaultdict(list)
    for table in report["tables"]:
        check(table["page"] == 1 and table["id"] not in seen, "Table identity")
        seen.add(table["id"])
        check(all(isinstance(c, list) for c in table["columns"]), "Path type")
        paths = [fold(" ".join(col)) for col in table["columns"]]
        for row in table["rows"]:
            stub = label(row["label"])
            for col, s, ii in zip(paths, row["values"], row["word_ids"], strict=True):
                if s is None:
                    continue
                check(isinstance(s, str) and Decimal(s).is_finite(), "Invalid decimal")
                amount = Decimal(s)
                check(all(type(i) is int and 0 <= i < len(words) for i in ii), "Bad word index")
                k = stub, col
                out["emitted"] += 1
                out["missing_references"] += int(not ii)
                out["reused_word_ids"] += len(ii) - len(set(ii) - used)
                used.update(ii)
                ids = frozenset(i for i in ii if any(c.isdecimal() for c in words[i][2]))
                pos = cores.get(ids)
                spelling = "".join(words[i][2] for i in ii)
                evidence = pos is not None and support[pos] == set(ii) and spelling == raw[pos]
                if pos is None:
                    out["unlocated_claims"] += 1
                else:
                    out["located"] += 1
                    physical[pos].append((amount, evidence))
                    out["physical_wrong_owner"] += int(pos != k)
                    out["physical_wrong_label"] += int(pos[0] != k[0])
                    out["physical_wrong_heading"] += int(pos[1] != k[1])
                if k in truth:
                    claims[k].append((amount, pos, evidence))
                elif k in missing:
                    out["at_missing"] += 1
                else:
                    out["outside"] += 1
    states = {}
    for k, v in truth.items():
        obs = claims[k]
        vals = physical[k]
        strict = False
        if not obs:
            state = "unassigned"
        elif len(obs) > 1:
            state = "multiple"
            out["multiple_emissions"] += len(obs)
        elif obs[0][0] != v:
            state = "wrong"
            out["sign_only"] += int(obs[0][0] == -v)
        else:
            state = "exact"
            strict = obs[0][1] == k and obs[0][2] and len(vals) == 1
        states[k] = state
        out[state] += 1
        out["strict_exact"] += int(strict)
        if v <= 0:
            kind = "zero" if v == 0 else "negative"
            out[kind] += 1
            out[kind + "_exact"] += int(state == "exact")
            if v < 0:
                out["negative_strict"] += int(strict)
        out["physical_wrong_polarity"] += int(any(a * v < 0 for a, _ in vals))
        if len(vals) == 0:
            out["physical_omitted"] += 1
            out["physical_omitted_negative"] += int(v < 0)
        elif len(vals) > 1:
            out["physical_duplicate"] += 1
        else:
            a, e = vals[0]
            out["physical_wrong_value"] += int(a != v)
            out["physical_exact_value"] += int(a == v)
            out["physical_exact_core_negative"] += int(a == v and v < 0)
            out["physical_exact"] += int(a == v and e)
    check(
        sum(out[i] for i in ["exact", "wrong", "unassigned", "multiple"]) == len(truth),
        "Target count",
    )
    check(
        sum(out[i] for i in ["exact", "wrong", "multiple_emissions", "at_missing", "outside"])
        == out["emitted"],
        "Emission count",
    )
    return out, states


def evaluate(root, key, layouts, reports):
    for folder, suffix in ((root / "pdfs", ".pdf"), (layouts, ".layout.json"), (reports, ".json")):
        check(
            {p.name for p in folder.glob("*" + suffix)} == {s + suffix for s in key},
            "Input inventory",
        )
    log = (layouts / "librarian-parse.jsonl").read_bytes()
    receipts = [json.loads(s) for s in log.splitlines()]
    index = {r["name"]: r for r in receipts}
    check(len(index) == len(receipts) and index.keys() == key.keys(), "Parse receipts")
    total, groups, by_date, states, artifacts = (
        Counter(),
        defaultdict(Counter),
        defaultdict(Counter),
        {},
        {},
    )
    for stem, doc in sorted(key.items()):
        payload = (layouts / (stem + ".layout.json")).read_bytes()
        data = (reports / (stem + ".json")).read_bytes()
        artifacts[stem] = sha(payload), sha(data)
        report = json.loads(data)
        verify(stem, root / "pdfs", doc, payload, report, index[stem])
        check(report["layout_blake3"] == index[stem]["result"]["layout_blake3"], "Wrong projection")
        check(
            not index[stem]["result"].get("already_parsed")
            and not index[stem]["result"].get("note"),
            "Native attempt",
        )
        counts, status = measure(doc, report, json.loads(payload)["pages"][0])
        total.update(counts)
        groups[doc["family"]].update(counts)
        by_date[doc["date"]].update(counts)
        states.update({(stem, *k): v for k, v in status.items()})
    return dict(
        total=total,
        by_family=groups,
        by_date=by_date,
        artifacts_sha256=digest(artifacts),
        parse_log_sha256=sha(log),
    ), states


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("root", type=Path)
    p.add_argument(
        "--arm", nargs=3, metavar=("NAME", "LAYOUTS", "REPORTS"), action="append", required=True
    )
    a = p.parse_args()
    key = json.loads((a.root / "truth.json").read_bytes())
    token = digest(key)
    check(token == json.loads(MANIFEST.read_bytes())["answers"], "Changed labels")
    arms, paired = {}, {}
    reference = None
    for name, layouts, reports in a.arm:
        check(name not in arms, "Arm names")
        arms[name], status = evaluate(a.root, key, Path(layouts), Path(reports))
        if reference is None:
            reference, prior = name, status
        else:
            check(prior.keys() == status.keys(), "Changed targets")
            paired[name] = Counter(f"{v}_to_{status[k]}" for k, v in prior.items())
    print(
        json.dumps(
            dict(
                truth_sha256=token,
                reference=reference,
                arms=arms,
                paired=paired,
                scorer_sha256=sha(Path(__file__).read_bytes()),
                preparer_sha256=sha(Path(__file__).with_name("prepare.py").read_bytes()),
            ),
            sort_keys=True,
            indent=2,
        )
    )


if __name__ == "__main__":
    main()
