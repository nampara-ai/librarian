"""Compare unowned row spans with the corrected reader on exposed native inputs."""

import hashlib
import json
import sys
from collections import Counter
from pathlib import Path

import reader11 as reader
import wrap11
from blake3 import blake3

DATA = Path(__file__).resolve().parents[3] / "review/records/recovery11"
ledger = reader.ledger
sha = ledger.reader.sha
PUBLIC = ("finalfresh", "receiptconfirm", "dots9", "dotrep9", "second11", "negative")


def read(path):
    return json.loads(path.read_bytes())


def require(test, tag):
    if not test:
        raise ValueError(tag)


def evidence(row):
    return row["page"], tuple(row["label_words"])


def checks(doc, base):
    trial = wrap11.augment(doc, base)
    require(trial["rows"] is base["rows"] and trial["tables"] is base["tables"], "claims changed")
    for k, v in base.get("unresolved_accounts", {}).items():
        require(all(entry in trial["unresolved_accounts"][k] for entry in v), "missing safeguard")
    require(wrap11.augment(doc, trial) == trial, "unstable")
    stats = Counter(
        locations=len(base.get("unassigned_rows", [])),
        aliases=len(trial.get("continuation_aliases", [])),
        qualifiers=len(trial.get("qualified_locations", [])),
    )
    for label in {r["label"] for r in base["rows"]}:
        try:
            before = reader.lookup(base, label)
        except ValueError:
            continue
        stats["available"] += 1
        try:
            after = reader.lookup(trial, label)
        except ValueError:
            stats["new_refusal"] += 1
        else:
            require(after == before, "changed row")
    return trial, stats


def challenge(doc, idx, alias):
    """Plant one competing readable record at a time for each spelling."""
    result = Counter()
    page = next(x for x in doc["pages"] if x["number"] == alias["page"])
    for field in ["suffix", "label_words"] if "suffix" in alias else ["label_words"]:
        label = " ".join(page["words"][i]["text"] for i in alias[field])
        fake = dict(label=label, address="probe", table="test", cells=[dict(review=[])])
        probe = dict(
            idx,
            rows=[fake],
            tables={"test": {}},
            source_blake3=doc["source_blake3"],
            layout_blake3="synthetic",
        )
        expected = reader.lookup(dict(probe, unresolved_accounts={}), label)
        try:
            reader.lookup(probe, label)
        except ValueError:
            result["collision_blocked"] += 1
        else:
            raise ValueError("collision allowed")
        require(
            reader.lookup(probe, label, row_address="probe") == expected, "changed explicit answer"
        )
        result["address_preserved"] += 1
    return result


def reconcile(doc, view, idx):
    # Missing target set is computed after detection. Ground truth here is
    # agreement with the corrected research view, restricted to new rows.
    existing = {evidence(r) for r in view["rows"]}
    rows = [r for r in idx["rows"] if evidence(r) not in existing]
    locations = {evidence(z): z for z in view.get("unassigned_rows", [])}
    aliases = {evidence(z): z for z in view.get("continuation_aliases", [])}
    qualifiers = {evidence(z): z for z in view.get("qualified_locations", [])}
    c = Counter(missing=len(rows), amounts=sum(len(r["cells"]) for r in rows))
    for row in rows:
        k = evidence(row)
        c["before"] += int(k in locations)
        z = locations.get(k) or aliases.get(k) or qualifiers.get(k)
        if z:
            c["after"] += 1
            c["amount_groups"] += sum(cell["words"] in z["groups"] for cell in row["cells"])
        if k in aliases:
            c["matched_aliases"] += 1
        if k in qualifiers:
            c["matched_qualifiers"] += 1
    for a in [*aliases.values(), *qualifiers.values()]:
        c.update(challenge(doc, view, a))
    return c


def panel(name, folder):
    blank = read(DATA / "blank.json")
    file = (
        None
        if name == "negative"
        else DATA / ("second.json" if name == "second11" else f"archive/{name}.json")
    )
    baseline = read(file) if file else {}
    details = {}
    totals = Counter()
    raw = hashlib.sha256()
    for layout in sorted((folder / "layouts").glob("*.layout.json")):
        stub = layout.name.removesuffix(".layout.json")
        b = layout.read_bytes()
        h = blake3(b).hexdigest()
        doc = json.loads(b)
        rep = read(folder / "result/reports" / (stub + ".json"))
        raw.update(bytes.fromhex(ledger.digest(rep)))
        original = ledger.build(doc, rep, h)
        require(
            ledger.digest(original)
            == ledger.digest(read(folder / "result/index" / (stub + ".json"))),
            "input",
        )
        # No corrected reading enters either detector.
        native, stats = checks(doc, reader.absent.audit(doc, original, Counter()))
        erased = reader.absent.audit(doc, dict(rows=[], tables={}), Counter())
        empty, edits = checks(doc, erased)
        if name in ("second11", "negative"):
            proof = blank["witnesses"][stub]
            require(proof["view"] == ledger.digest(erased) and proof["layout"] == h, "erased view")
        checked = None
        if name != "negative":
            idx, _ = reader.select(doc, rep, h, Counter())
            checked = ledger.digest(idx)
            require(checked == baseline["details"][stub]["output"], "candidate")
            stats.update(reconcile(doc, native, idx))
            edits.update(reconcile(doc, empty, idx))
        details[stub] = dict(
            native=stats,
            erased=edits,
            checked=checked,
            native_view=ledger.digest(native),
            erased_view=ledger.digest(empty),
        )
        totals.update(stats)
        totals.update({"erased_" + k: v for k, v in edits.items()})
    if file:
        require(
            raw.hexdigest() == baseline["projection"]
            and baseline["details"].keys() == details.keys(),
            name,
        )
    else:
        require(
            details.keys() == {k for k, d in blank["cases"].items() if d.get("negative_pages")},
            name,
        )
    return dict(details=details, totals=totals, projection=raw.hexdigest())


def run(folders):
    require(set(folders) == set(PUBLIC), "panel list")
    records = {name: panel(name, folders[name]) for name in PUBLIC}
    return dict(
        policy=reader.policy(),
        script=sha(Path(__file__)),
        wrapper=sha(Path(wrap11.__file__)),
        panels=records,
    )


if __name__ == "__main__":
    paths = dict(s.split("=", 1) for s in sys.argv[1:])
    print(json.dumps(run({k: Path(v) for k, v in paths.items()}), indent=2, sort_keys=True))
