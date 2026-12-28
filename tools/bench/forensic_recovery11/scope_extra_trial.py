"""Development replay on exposed filing11 statements with independent scope challenges."""

import argparse
import json
from collections import Counter
from copy import deepcopy
from pathlib import Path

import scope_extra as extra
from blake3 import blake3
from instance_receipts10 import lookup as q

scope = extra.scope
ledger = scope.ledger
sha = ledger.reader.sha


def challenge(doc, idx, spec, r):
    results = Counter()

    def reject(name, *, issuer=spec["entity"], unit=spec["unit"], metadata=None, source=None):
        view = idx
        if metadata:
            t = idx["tables"][r["table"]]
            view = dict(idx, tables={**idx["tables"], r["table"]: dict(t, **metadata)})
        try:
            extra.lookup(
                source or doc, view, r["label"], row_address=r["address"], issuer=issuer, unit=unit
            )
        except ValueError:
            results[name] += 1
        else:
            raise ValueError("Unsupported scope accepted: " + name)

    reject("wrong_unit", unit="millions" if spec["unit"] != "millions" else "thousands")
    reject("wrong_issuer", issuer=spec["entity"] + " LP")
    t = idx["tables"][r["table"]]
    if "parent company only" in spec["entity"].lower():
        base = spec["entity"].split(" (")[0]
        reject("parent_as_consolidated", issuer=base)
        reject("parent_as_subgroup", issuer=base + " (Subsidiary Only)")
        # Modify both metadata and native words. The nested scope should
        # still fail even with a matching caller name.
        for text in [
            "(PARENT (SUBGROUP)",
            "(PARENT (PARENT COMPANY ONLY)",
            "AND SUBSIDIARIES (PARENT",
        ]:
            copy = deepcopy(doc)
            token = copy["pages"][0]["words"][3]
            require_word = token["text"]
            q.require(require_word == "(PARENT", "Changed parent heading")
            token["text"] = text
            wrong = t["title"].replace(require_word, text)
            reject(
                "nested_or_subgroup",
                source=copy,
                issuer=wrong.split(" | ")[0],
                metadata={"title": wrong},
            )
        copy = deepcopy(doc)
        copy["pages"][0]["words"][6]["text"] = "CONSOLIDATED"
        reject(
            "consolidated_parent_conflict",
            source=copy,
            metadata={"title": t["title"].replace("CONDENSED", "CONSOLIDATED")},
        )
    if "(U.S." in t.get("period_stub", ""):
        reject("missing_country", metadata={"period_stub": t["unit"]})
        reject(
            "substituted_country",
            metadata={"period_stub": t["period_stub"].replace("U.S.", "Canadian")},
        )
        reject("lost_context_word", metadata={"context_word_ids": t["context_word_ids"][:-1]})
        copy = deepcopy(doc)
        word = next(w for w in copy["pages"][0]["words"] if w["text"] == "(U.S.")
        word["text"] = "(Canadian"
        reject(
            "physical_country_conflict",
            source=copy,
            metadata={"period_stub": t["period_stub"].replace("U.S.", "Canadian")},
        )
    return results


def run(work, layouts, indices, first):
    spec, truth, labels = scope.pipeline.windows.measure.keys("filing11", work)
    baseline = q.read(first)
    q.require(
        sha(Path(scope.__file__)) == baseline["scope"]
        and baseline["manifest"] == ledger.digest(spec),
        "Original trial changed",
    )
    result = {}
    totals = Counter()
    controls = Counter()
    for name, s in spec["sources"].items():
        raw = (layouts / (name + ".layout.json")).read_bytes()
        doc = json.loads(raw)
        path = indices / (name + ".json")
        idx = q.read(path)
        q.require(
            blake3(raw).hexdigest() == idx["layout_blake3"]
            and blake3((work / "pdfs" / (name + ".pdf")).read_bytes()).hexdigest()
            == doc["source_blake3"]
            == idx["source_blake3"],
            "Unbound input",
        )
        pages = {pg["number"]: pg["words"] for pg in doc["pages"]}
        for pn, words in pages.items():
            key = name if len(pages) == 1 else f"{name}@{pn}"
            q.require(sha(path) == baseline["records"][key]["index"], "Changed index")
            c = Counter()
            for row, box in zip(truth[key]["rows"], labels[key], strict=True):
                [r] = [
                    r
                    for r in idx["rows"]
                    if r["page"] == pn
                    and q.norm(r["label"]) == q.norm(row["label"])
                    and q.printed(words, r["label_words"], box, row["label"])
                ]
                verified = q.probe(idx, pages, s, pn, row, box, r["address"])
                n = verified["targets"]
                q.require(
                    verified["scoped_exact"] == n == verified["emitted"], "Original claim changed"
                )
                args = dict(row_address=r["address"], issuer=s["entity"], unit=s["unit"])
                c.update(rows=1, targets=n)
                try:
                    hit = extra.lookup(doc, idx, row["label"], **args)
                except ValueError:
                    c.update(withheld=n)
                else:
                    q.require(hit["row"] == r, "Changed claim")
                    proof = hit["printed_caption"]
                    q.require(
                        ledger.norm(proof["issuer"]) == ledger.norm(s["entity"]), "Wrong issuer"
                    )
                    c.update(accepted=n, accepted_rows=1)
                    if "parent_only" in proof:
                        c.update(
                            parent_only=n * proof["parent_only"],
                            explicit_us_dollars=n * proof["explicit_us_dollars"],
                        )
                if c["rows"] == 1:
                    controls.update(challenge(doc, idx, s, r))
                    if name == "c2":
                        try:
                            extra.lookup(
                                doc,
                                idx,
                                row["label"],
                                **dict(args, issuer=spec["sources"]["c3"]["entity"]),
                            )
                        except ValueError:
                            controls["consolidated_as_parent"] += 1
                        else:
                            raise ValueError("Consolidated returned for parent")
            totals.update(c)
            result[key] = c
    q.require(
        result.keys() == truth.keys() and totals["rows"] == 248 and totals["targets"] == 648,
        "Incomplete trial",
    )
    return dict(
        records=result,
        totals=totals,
        refused=controls,
        first=sha(first),
        scope=sha(Path(scope.__file__)),
        script=sha(Path(__file__)),
        extra=sha(Path(extra.__file__)),
    )


if __name__ == "__main__":
    ap = argparse.ArgumentParser(description=__doc__)
    for k in ["work", "layouts", "indices", "first"]:
        ap.add_argument(k, type=Path)
    print(json.dumps(run(**vars(ap.parse_args())), indent=2, sort_keys=True))
