"""Replay caption-only proposals against frozen indices and isolated damaged evidence."""

import json
import sys
from collections import Counter
from copy import deepcopy
from pathlib import Path

import caption
from blake3 import blake3

pipeline = caption.pipeline
ledger = pipeline.ledger
DATA = Path(__file__).resolve().parents[3] / "review/records/receipts"


def read(p):
    return json.loads(p.read_bytes())


def mutations(page, table, meta):
    """Each edit affects a copy of a genuine heading. These are proof-level controls."""
    title, ids, (_, scale) = caption.proof(page, table, meta)
    out = {}
    for tag in (
        "prior_title",
        "prior_context",
        "prior_unit",
        "ownership",
        "overlap",
        "cross_page",
        "scale_origin",
        "issuer_origin",
        "spurious_label",
        "wrong_schedule",
        "displaced_issuer",
        "missing_issuer_suffix",
        "unshared_unit",
        "unshared_period",
        "synthetic_issuer",
    ):
        p, t, m = deepcopy((page, table, meta))
        words = p["words"]
        if tag == "prior_title":
            t["title"] = title
        elif tag == "prior_context":
            m["context_word_ids"] = ids[:1]
        elif tag == "prior_unit":
            m["unit"] = "in thousands"
        elif tag == "ownership":
            m["ownership_review"] = ["scope"]
        elif tag == "overlap":
            m["review"].append("context_overlaps_previous_table")
        elif tag == "cross_page":
            t["header_page"] += 1
        elif tag in ("scale_origin", "issuer_origin"):
            words[(scale if tag == "scale_origin" else ids)[0]]["origin"] = "ocr"
        elif tag == "spurious_label":
            words[ids[0]]["text"] = "Due"
        elif tag == "wrong_schedule":
            words[ids[-1]]["text"] = "EARNINGS"
        elif tag == "displaced_issuer":
            for i in caption.physical.ids(pipeline.cash.custody.Paper(p).lines[0]):
                words[i]["bbox"]["x"] -= 150
        elif tag == "missing_issuer_suffix":
            issuer = pipeline.cash.custody.Paper(p).lines[0]
            words[issuer[-1].i]["text"] = "DEPARTMENT"
        elif tag in ("unshared_unit", "unshared_period"):
            col = t["header_word_ids"][0]
            col.pop(-1 if tag == "unshared_unit" else 0)
            m["header_word_ids"] = deepcopy(t["header_word_ids"])
        elif tag == "synthetic_issuer":
            words[ids[0]]["text"] = "ACME"
        proof = caption.proof(p, t, m)
        if bool(proof) != (tag == "synthetic_issuer"):
            raise ValueError(tag)
        out[tag] = bool(proof)
    return out


def run(scale, panels):
    details = {}
    audits = {}
    for name, base in [("scale", scale), *(x.split("=", 1) for x in panels)]:
        if name in details:
            raise ValueError(name)
        if name == "scale":
            source = read(DATA / "scale-transfer.json")
            expected = {k: d["selected"]["index"] for k, d in source["details"].items()}
        else:
            source = read(DATA / (name + ".json"))
            expected = {k: d["output"] for k, d in source["details"].items()}
        base = Path(base)
        counts = Counter()
        changed = []
        files = sorted((base / "result/reports").glob("*.json"))
        if {f.stem for f in files} != set(expected):
            raise ValueError("Incomplete inventory")
        for f in files:
            raw = (base / "layouts" / (f.stem + ".layout.json")).read_bytes()
            doc = json.loads(raw)
            rep = read(f)
            h = blake3(raw).hexdigest()
            candidate, _ = caption.select(doc, rep, h, Counter())
            counts["documents"] += 1
            counts["rows"] += len(candidate["rows"])
            if ledger.digest(candidate) != expected[f.stem]:
                prior, _ = pipeline.select(doc, rep, h, Counter())
                if ledger.digest(prior) != expected[f.stem] or prior["rows"] != candidate["rows"]:
                    raise ValueError((name, f.stem))
                changed.append(f.stem)
                if name == "scale":
                    audits[f.stem] = mutations(
                        doc["pages"][0], rep["tables"][0], next(iter(prior["tables"].values()))
                    )
        details[name] = dict(projection=source["projection"], counts=counts, changed=changed)
    return dict(
        reader=pipeline.policy(),
        script=ledger.reader.sha(Path(__file__)),
        selector=ledger.reader.sha(Path(caption.__file__)),
        details=details,
        proof_tests=audits,
    )


if __name__ == "__main__":
    print(json.dumps(run(sys.argv[1], sys.argv[2:]), indent=2, sort_keys=True))
