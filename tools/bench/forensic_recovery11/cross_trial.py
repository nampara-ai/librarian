"""Expose both paired bank panels to the supplementary operating cash verifier."""

import json
import sys
from collections import Counter
from copy import deepcopy
from pathlib import Path

import owner_trial as trial
from forensic_recovery11 import crossfoot as cf
from forensic_recovery11 import owner11 as owner

q, ledger = trial.q, trial.ledger
sha = ledger.reader.sha
need = cf.need


def inspect_change(fn, doc, idx, row, s, proof):
    role, issuer, scale = s["scope"], s["entity"], s["unit"]
    tests = trial.challenges(fn, doc, idx, row, issuer, scale, role, proof)

    def reject(category, d):
        need(not trial.ask(fn, d, idx, row, issuer, scale, role))
        tests[category] += 1

    edited = deepcopy(doc)
    words = edited["pages"][1]["words"]
    a, b = proof["year_words"][:2]
    words[a]["text"], words[b]["text"] = words[b]["text"], words[a]["text"]
    reject("swapped_years", edited)
    if fn is cf:
        edited = deepcopy(doc)
        edited["pages"][1]["words"][row["cells"][0]["words"][-1]]["text"] = "9,999,999"
        reject("changed_endpoint", edited)
        if role == "parent":
            edited = deepcopy(doc)
            edited["pages"][0]["words"][proof["old_income"][-2]]["text"] = "999"
            reject("changed_bridge", edited)
    for record in proof.get("arithmetic", []):
        for c in record["cells"]:
            edited = deepcopy(doc)
            edited["pages"][1]["words"][c["words"][-1]]["text"] = "9,999,999"
            reject("changed_arithmetic_mark", edited)
    return tests


def run(study, root, native, frozen):
    receipt = q.read(frozen)
    manifest = Path(__file__).resolve().parents[1] / ("instance_" + study) / "inputs.json"
    spec = q.read(manifest)
    truth = q.read(root / "truth.json")
    need(
        sha(manifest) == receipt["manifest"]
        and q.fingerprint(truth) == spec["truth"]
        and receipt["policy"] == trial.reader.policy()
    )
    stats = Counter()
    cases = {}
    probes = Counter()
    for name, _, h, doc in ledger.reader.load_data(native / "layouts", root / "pdfs"):
        counts = Counter()
        t = truth[name]
        s = spec["sources"][name]
        issuer, unit, role = s["entity"], s["unit"], s["scope"]
        data = receipt["cases"][name]
        need(data["source"] == t["source_blake3"] == doc["source_blake3"] and h == data["layout"])
        report = q.read(native / "result/reports" / (name + ".json"))
        index, _ = trial.reader.select(doc, report, h, Counter(), root / "pdfs" / (name + ".pdf"))
        need(ledger.digest(index) == data["view"])
        words = doc["pages"][1]["words"]
        proofs = []
        for ref, box in zip(t["rows"], t["label_boxes"], strict=True):
            counts.update(rows=1, targets=len(ref["values"]))
            r = owner.unique(
                x
                for x in index["rows"]
                if x["page"] == 2 and q.printed(words, x["label_words"], box, ref["label"])
            )
            original = trial.ask(owner, doc, index, r, issuer, unit, role)
            if original:
                fn = owner
                cert = original["certificate"]
                seen = original["row"]
                need(ledger.digest(cert) == data["proof"])
                counts["earlier"] += len(seen["cells"])
            else:
                fn = cf
                result = trial.ask(cf, doc, index, r, issuer, unit, role)
                if not result:
                    counts["refused"] += 1
                    continue
                cert, seen = result["certificate"], result["attested"]
                need(result["basis"]["row"] == r)
                counts["supplementary"] += len(seen["cells"])
                if cert.get("arithmetic"):
                    counts.update(
                        arithmetic_rows=1,
                        arithmetic_groups=len(seen["cells"]),
                        previously_undated=sum(c["year"] is None for c in r["cells"]),
                        additional_groups=len(seen["cells"]) - len(r["cells"]),
                    )
            need(trial.audit(doc, cert, s, t))
            need(q.printed(words, seen["label_words"], box, ref["label"]))
            used = set()
            for i, (cell, value, bounds) in enumerate(
                zip(seen["cells"], ref["values"], ref["boxes"], strict=True)
            ):
                need(
                    value is not None
                    and not used.intersection(cell["words"])
                    and not cell.get("review")
                )
                need(
                    cell["year"] == s["years"][i]
                    and cell["column"] == i
                    and q.signed(words, cell, bounds, value)
                )
                used.update(cell["words"])
                counts["exact"] += 1
            proofs.append(ledger.digest([cert, seen]))
            probes.update(inspect_change(fn, doc, index, r, s, cert))
        need(
            ledger.digest(index) == data["view"]
            and counts["earlier"] == data["counts"].get("scoped", 0)
        )
        cases[name] = dict(counts=counts, proofs=proofs)
        stats.update(counts)
    need(set(cases) == set(truth) == set(receipt["cases"]))
    return dict(
        study=study,
        script=sha(Path(__file__)),
        policy=sha(Path(cf.__file__)),
        replay=sha(frozen),
        cases=cases,
        counts=stats,
        denied=probes,
    )


if __name__ == "__main__":
    study, work, native, receipt = sys.argv[1:]
    print(json.dumps(run(study, Path(work), Path(native), Path(receipt)), sort_keys=True, indent=2))
