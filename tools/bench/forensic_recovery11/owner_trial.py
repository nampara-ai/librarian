"""Measure signed extraction and entity evidence separately on matched reporting scopes."""

import json
import sys
from collections import Counter
from copy import deepcopy
from pathlib import Path

import reader11 as reader
from blake3 import blake3
from forensic_recovery11 import attribution as original
from instance_receipts10 import lookup as q

ledger = reader.ledger
sha = ledger.reader.sha
p = original.p


def ask(fn, doc, idx, r, issuer, unit, role, address=True):
    try:
        args = dict(unit=unit, row_address=r["address"] if address else None)
        if fn is original:
            who = issuer + (" (Parent Company Only)" if role == "parent" else "")
            return fn.lookup(doc, idx, r["label"], issuer=who, **args)
        return fn.lookup(doc, idx, r["label"], issuer=issuer, role=role, **args)
    except ValueError:
        return None


def anchor(page, ids, box):
    return bool(ids) and all(q.inside(w, box) for w in q.ink(page["words"], ids))


def audit(doc, proof, s, t):
    pages = doc["pages"]
    anchors = t["anchors"]
    local = anchors["2"]
    parent = s["scope"] == "parent"
    who = anchors[str(s["entity_page"])]
    # The registration bounds the scale word (e.g. thousands), within the full declaration.
    hits = [
        anchor(pages[1], proof["statement_words"], local["statement"]),
        anchor(pages[1], proof["unit_words"][-1:], local["unit"]),
        pages[1]["words"][proof["unit_words"][-1]]["text"].strip("()").casefold() == s["unit"],
    ]
    hits.append(anchor(pages[s["entity_page"] - 1], proof["issuer_words"], who["issuer"]))
    if parent:
        hits.append(anchor(pages[0], proof["note_words"], anchors["1"]["qualifier"]))
    hits.extend(
        anchor(pages[1], [i], b) for i, b in zip(proof["year_words"], local["periods"], strict=True)
    )
    return (
        all(hits)
        and proof["years"] == s["years"]
        and proof["role"] == s["scope"]
        and proof["issuer_page"] == s["entity_page"]
    )


def challenges(fn, doc, idx, r, issuer, unit, role, proof):
    stats = Counter()

    def hold(tag, d=doc, data=idx, who=issuer, scale=unit, scope=role):
        if ask(fn, d, data, r, who, scale, scope):
            raise ValueError("Failed challenge " + tag)
        stats[tag] += 1

    hold("inverted_boundary", scope="parent" if role == "consolidated" else "consolidated")
    hold("wrong_scale", scale="billions" if unit != "billions" else "millions")
    hold("nearby_issuer", who=issuer + " Holdings")
    hold("wrong_source", d=dict(doc, source_blake3="0" * 64))

    def change(tag, page, address, replacement):
        edited = deepcopy(doc)
        edited["pages"][page - 1]["words"][address]["text"] = replacement
        hold(tag, d=edited)

    change("actual_issuer", proof["issuer_page"], proof["issuer_words"][0], "Different")
    change("actual_year", 2, proof["year_words"][0], "1901")
    change("actual_unit", 2, proof["unit_words"][-1], "units)")
    change("actual_statement", 2, proof["statement_words"][0], "Segment")
    if role == "parent":
        hold("missing_prior", d=dict(doc, pages=doc["pages"][1:]))
        change("replaced_note", 1, proof["note_words"][0], "Other")
        change("folio_gap", 1, proof["old_folio"], "8888")
        change("prior_income", 1, proof["old_income"][-1], "8,888,888")
        change("intervening_note", 1, proof["old_income"][0], "Note 99")
    return stats


def run(study, root, run, mode):
    if mode == "first":
        fn = original
    else:
        from forensic_recovery11 import owner11 as fn
    key = Path(__file__).resolve().parents[1] / ("instance_" + study) / "inputs.json"
    spec = q.read(key)
    truth = q.read(root / "truth.json")
    q.require(q.fingerprint(truth) == spec["truth"], "Changed labels")
    data = {}
    totals = Counter()
    probes = Counter()
    for name, _, h, doc in ledger.reader.load_data(run / "layouts", root / "pdfs"):
        t = truth[name]
        s = spec["sources"][name]
        role = s["scope"]
        issuer, unit = s["entity"], s["unit"]
        pdf = root / "pdfs" / (name + ".pdf")
        q.require(
            doc["source_blake3"] == t["source_blake3"] == blake3(pdf.read_bytes()).hexdigest(),
            "Source changed",
        )
        rep = q.read(run / "result/reports" / (name + ".json"))
        idx, _ = reader.select(doc, rep, h, Counter(), pdf)
        words = doc["pages"][1]["words"]
        tally = Counter()
        proof = None
        for ref, box in zip(t["rows"], t["label_boxes"], strict=True):
            targets = sum(v is not None for v in ref["values"])
            tally.update(rows=1, targets=targets)
            rs = [
                r
                for r in idx["rows"]
                if r["page"] == 2 and q.printed(words, r["label_words"], box, ref["label"])
            ]
            if len(rs) != 1:
                tally["unaddressable"] += 1
                continue
            r = rs[0]
            checked = q.probe(idx, {2: words}, s, 2, ref, box, r["address"])
            tally["signed"] += checked["signed_exact"]
            tally["name_scale"] += checked["scoped_exact"]
            other = "parent" if role == "consolidated" else "consolidated"
            if ask(fn, doc, idx, r, issuer, unit, other):
                tally["opposite"] += 1
            response = ask(fn, doc, idx, r, issuer, unit, role)
            if response is None:
                tally["withheld"] += 1
                continue
            q.require(response["row"] == r and checked["complete_signed"], "Unproven signed answer")
            if mode != "first":
                cert = response["certificate"]
                q.require(audit(doc, cert, s, t), "Unproven physical scope " + name)
                probes.update(challenges(fn, doc, idx, r, issuer, unit, role, cert))
            else:
                cert = response["printed_caption"]
                q.require((role == "parent") == bool(cert.get("parent_only")), "Scope switch")
            digest = ledger.digest(cert)
            q.require(proof in (None, digest), "Inconsistent scope")
            proof = digest
            tally.update(scoped=targets, qualified=1)
        totals.update(tally)
        data[name] = dict(
            role=role,
            proof=proof,
            counts=tally,
            source=doc["source_blake3"],
            layout=h,
            projection=ledger.digest(rep),
            view=ledger.digest(idx),
        )
    q.require(set(truth) == set(data) == set(spec["sources"]), "Missing case")
    return dict(
        script=sha(Path(__file__)),
        study=study,
        manifest=sha(key),
        policy=reader.policy(),
        mode=mode,
        gate=sha(Path(fn.__file__)),
        cases=data,
        totals=totals,
        denied=probes,
    )


if __name__ == "__main__":
    study, work, native, mode = sys.argv[1:]
    print(json.dumps(run(study, Path(work), Path(native), mode), indent=2, sort_keys=True))
