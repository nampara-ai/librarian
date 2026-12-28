"""Replay complete filings and measure the effect on every resolvable name and address."""

import argparse
import gc
import json
import tempfile
from collections import Counter, defaultdict
from pathlib import Path

import reader11 as reader
from instance_receipts10 import lookup as probe

pipeline = reader.pipeline
context = pipeline.windows.context
measure = pipeline.windows.measure
score = pipeline.windows.score
ledger = pipeline.ledger
sha = ledger.reader.sha
prior_file = Path(__file__).resolve().parents[3] / "review/records/receipts/whole.json"


def prepare(folder, name, source, cache):
    _, h, doc = context.read_one(folder, name)
    rep = measure.read(folder / (name + ".report"))
    pdf = folder / "pdfs" / (name + ".pdf")
    if sha(pdf) != source:
        raise ValueError("Changed source")
    for suffix, fn, args in (("before", pipeline.select, ()), ("after", reader.select, (pdf,))):
        idx, _ = fn(doc, rep, h, Counter(), *args)
        with (cache / f"{name}.{suffix}").open("xb") as f:
            f.write(ledger.wire(idx))


def grade(idx, pages, keys, manifest, answers, anchors):
    result = {}
    for k in keys:
        spec = manifest["sources"][k]
        for offset in range(len(spec.get("panels", [None]))):
            pn = spec["page"] + offset
            q = k if k in answers else f"{k}@{offset + 1}"
            words = pages[pn]
            rows = [r for r in idx["rows"] if r["page"] == pn]
            grades = score.grade(answers[q], anchors[q], words, rows)
            checks = Counter()
            for r, box in zip(answers[q]["rows"], anchors[q], strict=True):
                possible = [
                    x for x in rows if probe.printed(words, x["label_words"], box, r["label"])
                ]
                if len(possible) != 1:
                    checks["unaddressable"] += 1
                    continue
                checks.update(probe.probe(idx, pages, spec, pn, r, box, possible[0]["address"]))
            result[q] = dict(grade=grades, checks=checks)
    return result


def answer(idx, name, address=None):
    try:
        return reader.lookup(idx, name, row_address=address), None
    except ValueError as exc:
        return None, str(exc)


def compare(before, after):
    counts = Counter(
        added_claims=0,
        changed_claims=0,
        newly_refused=0,
        newly_refused_bare=0,
        new_bare=0,
        changed_bare=0,
    )
    losses = []
    # Include a name once per distinct key and a qualified query once per address.
    names = {}
    addressed = {}
    for idx in (before, after):
        for row in idx["rows"]:
            key = pipeline.census.key(row["label"])
            names[key] = row["label"]
            addressed[key, row["address"]] = row["label"]

    # Bucket by the exact normalization used by ledger.lookup. Include every
    # matching row across all pages and retain every global veto. Recheck
    # each lost bare name on the full, unpartitioned pair of indices.
    def buckets(idx):
        d = defaultdict(list)
        for row in idx["rows"]:
            d[pipeline.census.key(row["label"])].append(row)
        return {k: dict(idx, rows=d[k]) for k in names}

    old_by_name, new_by_name = buckets(before), buckets(after)
    for (key, addr), label in sorted(addressed.items()):
        a, _ = answer(old_by_name[key], label, addr)
        b, error = answer(new_by_name[key], label, addr)
        counts["prior_addressed"] += bool(a)
        counts["current_addressed"] += bool(b)
        if a and not b:
            counts["newly_refused"] += 1
            losses.append(dict(address=addr, mode="addressed", reason=error))
        elif b and not a:
            counts["added_claims"] += 1
        elif a and b:
            counts["changed_claims"] += a["row"] != b["row"]
            counts["changed_scopes"] += a["scope"] != b["scope"]
    for key, label in sorted(names.items()):
        a, _ = answer(old_by_name[key], label)
        b, error = answer(new_by_name[key], label)
        counts["prior_bare"] += bool(a)
        counts["current_bare"] += bool(b)
        if a and not b:
            counts["newly_refused_bare"] += 1
            row = a["row"]
            if answer(before, label)[0] != a or answer(after, label) != (b, error):
                raise ValueError("Lookup partition failed")
            idx, _ = answer(after, label, row["address"])
            losses.append(
                dict(
                    mode="bare",
                    reason=error,
                    pdf_page=row["page"],
                    address=row["address"],
                    addressed_unchanged=idx == a,
                    other_locations=after.get("unresolved_accounts", {}).get(key, []),
                )
            )
        elif b and not a:
            counts["new_bare"] += 1
        elif a and b:
            counts["changed_bare"] += a["row"] != b["row"]
    old = {
        (n, tuple(ids))
        for vals in before.get("unresolved_accounts", {}).values()
        for n, ids in vals
    }
    rows = after.get("unassigned_rows", [])
    counts["flagged_locations"] = len(rows)
    counts["additional_locations"] = sum(
        (x["page"], tuple(x["label_words"])) not in old for x in rows
    )
    return counts, losses


def one(folder, cache, source, keys, manifest, answers, anchors, reference):
    name = keys[0]
    record = measure.read(folder / (name + ".receipt"))
    rep = measure.read(folder / (name + ".report"))
    _, h, doc = context.read_one(folder, name)
    if (
        sha(folder / "pdfs" / (name + ".pdf")) != source
        or ledger.digest(rep) != record["projection"]
        or record["index"] != ledger.digest(ledger.build(doc, rep, h))
        or reference["source"] != source
        or reference["input"] != record["projection"]
    ):
        raise ValueError("Broken context")
    pages = {p["number"]: p["words"] for p in doc["pages"]}
    before, after = [measure.read(cache / f"{name}.{k}") for k in ("before", "after")]
    for idx in (before, after):
        if (idx["source_blake3"], idx["layout_blake3"]) != (doc["source_blake3"], h):
            raise ValueError("Unbound index")
    checks = grade(before, pages, keys, manifest, answers, anchors)
    if ledger.digest(before) != reference["output"] or checks != reference["marked"]:
        raise ValueError("Marked baseline changed")
    marked = grade(after, pages, keys, manifest, answers, anchors)
    diff, losses = compare(before, after)
    return dict(
        source=source,
        pages=len(pages),
        input=record["projection"],
        prior=ledger.digest(before),
        output=ledger.digest(after),
        marked=marked,
        matched_prior=checks == marked,
        changes=diff,
        losses=losses,
    )


def evaluate(root, folder, cache, policy):
    manifest, answers, anchors = measure.keys("receipts10", root)
    ref = measure.read(prior_file)
    if ledger.digest(manifest) != ref["manifest"] or ref["policy"] != policy["base"]:
        raise ValueError("Manifest changed")
    by_source = defaultdict(list)
    for k, spec in manifest["sources"].items():
        by_source[spec["sha256"]].append(k)
    docs = {}
    totals = Counter()
    checks = Counter()
    changes = Counter()
    for source, keys in by_source.items():
        name = keys[0]
        rec = one(folder, cache, source, keys, manifest, answers, anchors, ref["documents"][name])
        docs[name] = rec
        changes.update(rec["changes"])
        for panel in rec["marked"].values():
            totals.update(panel["grade"])
            checks.update(panel["checks"])
        gc.collect()
    if policy != reader.policy() or {k for z in docs.values() for k in z["marked"]} != set(answers):
        raise ValueError("Inventory changed")
    return dict(
        documents=docs,
        policy=policy,
        counts=totals,
        checks=checks,
        changes=changes,
        prior_reference=sha(prior_file),
        probe=sha(Path(probe.__file__)),
        manifest=ref["manifest"],
        script=sha(Path(__file__)),
    )


def run(root, folder):
    policy = reader.policy()
    manifest, _, _ = measure.keys("receipts10", root)
    seen = set()
    with tempfile.TemporaryDirectory() as temp:
        cache = Path(temp)
        for k, spec in manifest["sources"].items():
            if spec["sha256"] not in seen:
                seen.add(spec["sha256"])
                prepare(folder, k, spec["sha256"], cache)
                gc.collect()
        return evaluate(root, folder, cache, policy)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for arg in ("root", "folder"):
        parser.add_argument(arg, type=Path)
    print(json.dumps(run(**vars(parser.parse_args())), indent=2, sort_keys=True))
