"""Development replay on the exposed second11 panel with complete parent-note context.

The printed company remains the second11 key. Parent-only attribution is an
extra requirement for one inspected note. No reference amount or box changes.
Challenges perturb an in-memory layout after indexing to test the caption rule.
"""

import argparse
import hashlib
import json
from collections import Counter
from copy import deepcopy
from pathlib import Path

import pymupdf
import reader11 as reader
from forensic_recovery11 import attribution as proof
from instance_pages.prepare import render
from instance_receipts10 import lookup as q

ledger = reader.ledger
sha = ledger.reader.sha
keys = reader.pipeline.windows.measure.keys
require = q.require
ORIGINAL = Path(__file__).resolve().parents[3] / "review/records/recovery11/second.json"
PARENT = " (Parent Company Only)"


def make_pair(root, spec):
    """Recreate and visually verify the contiguous two-page extract."""
    raw = root / "raw/w2.pdf"
    require(sha(raw) == spec["sha256"], "Wrong publisher PDF")
    pn = spec["page"] - 1
    with pymupdf.open(raw) as src, pymupdf.open() as dest:
        dest.insert_pdf(src, from_page=pn - 1, to_page=pn, links=False)
        data = dest.tobytes(garbage=2, deflate=True, no_new_id=True)
        with pymupdf.open(stream=data, filetype="pdf") as check:
            require(len(check) == 2, "Invalid extract")
            for i, page in enumerate(check):
                require(
                    page.get_text("words") == src[pn - 1 + i].get_text("words"),
                    "Publisher words or geometry changed",
                )
    return data


def load(root, folder):
    raw = hashlib.sha256()
    records = {}
    for name, _, h, doc in ledger.reader.load_data(folder / "layouts", root / "pdfs"):
        rep = q.read(folder / "result/reports" / (name + ".json"))
        raw.update(bytes.fromhex(ledger.digest(rep)))
        idx, _ = reader.select(doc, rep, h, Counter(), root / "pdfs" / (name + ".pdf"))
        require(name not in records, "Duplicate input")
        records[name] = (doc, idx)
    require(
        raw.hexdigest() == q.read(folder / "result/receipt.json")["current"], "Projection changed"
    )
    return records


def challenges(doc, idx, label, args, parent):
    rejected = Counter()

    def reject(name, view=doc, **updates):
        try:
            proof.lookup(view, idx, label, **(args | updates))
        except ValueError:
            rejected[name] += 1
            return
        raise ValueError("Unjustified attribution for " + name)

    # Establish that this exact request is otherwise answerable.
    proof.lookup(doc, idx, label, **args)
    reject("other_entity", issuer="Other " + args["issuer"])
    reject("wrong_scale", unit="billions")
    if not parent:
        reject("wrong_parent", issuer=args["issuer"] + PARENT)
        return rejected
    reject("unqualified", issuer=args["issuer"].removesuffix(PARENT))
    reject("consolidated", issuer=args["issuer"].replace("Parent Company Only", "Consolidated"))
    reject("missing_previous", dict(doc, pages=doc["pages"][1:]))
    gap = deepcopy(doc)
    gap["pages"][0]["number"] -= 1
    reject("page_gap", gap)
    prior = proof.scope.paper_for(doc["pages"][0]).lines
    for name, line, pos, replacement in (
        ("other_company", 0, 0, "Another"),
        ("changed_banner", 1, 2, "Separate"),
        ("replaced_note", 2, -3, "(Subsidiary"),
        ("declaration_year", 5, -1, "2022."),
        ("intervening_section", 10, 0, "Schedule II"),
        ("income_date", 25, -1, "30,"),
        ("income_year", 26, -1, "2022"),
        ("income_scale", 27, -1, "millions)"),
        ("net_income_changed", 43, -1, "279,235"),
        ("folio_gap", -1, 0, "130"),
    ):
        copy = deepcopy(doc)
        token = copy["pages"][0]["words"][prior[line][pos].i]
        require(token["text"] != replacement, "Ineffective mutation")
        token["text"] = replacement
        reject(name, copy)
    hidden = deepcopy(doc)
    for w in prior[2]:
        hidden["pages"][0]["words"][w.i]["text"] = ""
    reject("hidden_note", hidden)
    return rejected


def locate(view, pn, spec, row, box):
    doc, idx = view
    pages = {p["number"]: p["words"] for p in doc["pages"]}
    candidates = [
        r
        for r in idx["rows"]
        if r["page"] == pn
        and q.norm(r["label"]) == q.norm(row["label"])
        and q.printed(pages[pn], r["label_words"], box, row["label"])
    ]
    require(len(candidates) == 1, "Expected one physical row")
    hit = candidates[0]
    grade = q.probe(idx, pages, spec, pn, row, box, hit["address"])
    require(grade["complete_scoped"] and not grade["claimed_absent"], "Reference claim changed")
    return hit, grade


def checked(api, view, label, args, r, spec):
    try:
        hit = api(*view, label, **args)
    except ValueError:
        return None
    caption = hit["printed_caption"]
    require(
        hit["row"] == r
        and caption["issuer"].casefold() == args["issuer"].casefold()
        and caption["years"] == spec["years"]
        and caption["uniform"],
        "Changed answer",
    )
    return caption


def render_audit(root, path, manifest, truth):
    raw = root / "raw/w2.pdf"
    audit = []
    with pymupdf.open(raw) as src, pymupdf.open(path) as copy:
        for i, pg in enumerate(copy):
            n = manifest["sources"]["w2"]["page"] - 1 + i
            raster = render(raw, n)
            require(raster == render(path, i + 1), "Changed registered rendering")
            if i:
                require(raster == truth["w2"]["raster_sha256"], "Changed cash flow raster")
            original = src[n - 1]
            require(
                pg.read_contents() == original.read_contents()
                and pg.get_texttrace() == original.get_texttrace()
                and pg.get_bboxlog() == original.get_bboxlog(),
                "Changed content stream or display evidence",
            )
            # Supplement the protocol with a second renderer. Record disagreements
            # separately. The query and its score operate on native words.
            audit.append(
                dict(
                    page=n,
                    registered_raster=raster,
                    identical_native_words=len(pg.get_text("words")),
                    identical_contents_texttrace_and_bounds=True,
                    mupdf_144dpi_same=pg.get_pixmap(dpi=144).samples
                    == src[n - 1].get_pixmap(dpi=144).samples,
                )
            )
        # PyMuPDF insert_pdf omits the publisher's direct transparency group.
        # Restore that one field on an in-memory diagnostic copy. The parser
        # never sees this copy, and the registered slice stays unchanged.
        for i, record in enumerate(audit):
            value = src.xref_get_key(src[record["page"] - 1].xref, "Group")
            require(
                value == ("dict", "<</Type/Group/S/Transparency/CS/DeviceRGB>>")
                and copy.xref_get_key(copy[i].xref, "Group")[0] == "null",
                "Unexpected page group",
            )
            copy.xref_set_key(copy[i].xref, "Group", value[1])
        with pymupdf.open(stream=copy.tobytes(), filetype="pdf") as restored:
            for i, record in enumerate(audit):
                record["mupdf_144dpi_with_group"] = (
                    restored[i].get_pixmap(dpi=144).samples
                    == src[record["page"] - 1].get_pixmap(dpi=144).samples
                )
                require(record["mupdf_144dpi_with_group"], "Unexplained raster difference")
    return audit


def run(root, pair, single, paired):
    manifest, truth, boxes = keys("second11", root)
    baseline = q.read(ORIGINAL)
    policy = reader.policy()
    require(
        policy == baseline["policy"] and ledger.digest(manifest) == baseline["manifest"],
        "Changed panel",
    )
    path = pair / "pdfs/context.pdf"
    require(path.read_bytes() == make_pair(root, manifest["sources"]["w2"]), "Changed context")
    audit = render_audit(root, path, manifest, truth)
    one = load(root, single)
    two = load(pair, paired)
    require(set(one) == set(truth) and set(two) == {"context"}, "Changed inventory")
    ctx = two["context"]
    require(
        len(ctx[0]["pages"]) == 2
        and dict(one["w2"][0]["pages"][0], number=2) == ctx[0]["pages"][1],
        "Cash flow page changed",
    )
    totals = Counter()
    records = {}
    refused = Counter()
    for name, spec in manifest["sources"].items():
        old = one[name]
        require(
            ledger.digest(old[1]) == baseline["details"][name]["output"]
            and old[0]["source_blake3"] == truth[name]["source_blake3"],
            "Original source changed",
        )
        parent = name == "w2"
        view = ctx if parent else old
        pn = 2 if parent else 1
        args = dict(issuer=spec["entity"] + (PARENT if parent else ""), unit=spec["unit"])
        c = Counter()
        witness = None
        for ref, box in zip(truth[name]["rows"], boxes[name], strict=True):
            prev, _ = locate(old, 1, spec, ref, box)
            r, grade = locate(view, pn, spec, ref, box)
            label = ref["label"]
            n = grade["targets"]
            c.update(
                rows=1,
                targets=n,
                signed=grade["signed_exact"],
                absent=ref["values"].count(None),
                claimed_absent=grade["claimed_absent"],
            )
            before = dict(args, row_address=prev["address"])
            if checked(proof.extra.lookup, old, label, before, prev, spec):
                c.update(prior=n)
            if checked(proof.lookup, old, label, before, prev, spec):
                c.update(single=n)
            current = dict(args, row_address=r["address"])
            caption = checked(proof.lookup, view, label, current, r, spec)
            if not caption:
                c.update(withheld=n, withheld_rows=1)
                continue
            require(bool(caption.get("parent_only")) == parent, "Wrong owner")
            c.update(accepted=n, accepted_rows=1)
            if parent:
                note = caption["previous"]
                page = ctx[0]["pages"][0]
                words = q.ink(page["words"], note["note_words"])
                require(
                    note["page"] == page["number"]
                    and " ".join(w["text"] for w in words) == note["note"]
                    and note["note"].endswith(PARENT),
                    "Missing parent note",
                )
                c.update(with_parent_note=n)
            if witness is None:
                witness = caption
                refused.update(challenges(*view, label, current, parent))
            require(witness == caption, "Inconsistent caption")
        records[name] = dict(stats=c, caption=witness, index=ledger.digest(view[1]))
        totals.update(c)
    require(
        reader.policy() == policy
        and totals["targets"] == baseline["counts"]["checked"]["targets"]
        and totals["accepted"] + totals["withheld"] == totals["targets"],
        "Changed trial",
    )
    return dict(
        records=records,
        totals=totals,
        refused=refused,
        context_pdf=sha(path),
        rendering=audit,
        layout=ctx[1]["layout_blake3"],
        source=ctx[1]["source_blake3"],
        original=sha(ORIGINAL),
        attribution=sha(Path(proof.__file__)),
        scope_extra=sha(Path(proof.extra.__file__)),
        probe=sha(Path(q.__file__)),
        script=sha(Path(__file__)),
    )


if __name__ == "__main__":
    ap = argparse.ArgumentParser(description=__doc__)
    for name in ("root", "pair", "--single", "--paired"):
        ap.add_argument(name, type=Path)
    ap.add_argument("--prepare", action="store_true")
    args = ap.parse_args()
    if args.prepare:
        panel, _, _ = keys("second11", args.root)
        data = make_pair(args.root, panel["sources"]["w2"])
        args.pair.mkdir(mode=0o700)
        dest = args.pair / "pdfs"
        dest.mkdir(mode=0o700)
        with (dest / "context.pdf").open("xb") as out:
            out.write(data)
    elif args.single and args.paired:
        print(
            json.dumps(
                run(args.root, args.pair, args.single, args.paired), indent=2, sort_keys=True
            )
        )
    else:
        ap.error("Supply --single and --paired or --prepare")
