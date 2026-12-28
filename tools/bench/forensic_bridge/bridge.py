"""Run a source-checked native records and financial geometry experiment."""

import argparse
import hashlib
import json
import os
import subprocess
import sys
import time
from collections import Counter, defaultdict
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "forensics"))
import annual  # noqa: E402
import defense  # noqa: E402
import geometry  # noqa: E402
import hierarchy  # noqa: E402
import periods  # noqa: E402
import physical  # noqa: E402
import reader  # noqa: E402
import rulings  # noqa: E402


def claims(t):
    return {
        (tuple(ii), v, f, reader.norm(r["label"]), tuple(map(reader.norm, col)))
        for r in t["rows"]
        for v, ii, f, col in zip(
            r["values"], r["word_ids"], r["formats"], t["columns"], strict=True
        )
        if v is not None
    }


def owned(t):
    return {i for r in t["rows"] for group in r["word_ids"] for i in group}


def refinement(earlier, proposal):
    # The exact signed source and stub must survive. Allow a genuine
    # grouped hierarchy to separate a formerly flattened singleton while
    # accounting for every previous word. A prefix may only return
    # to its printed context when the expanded context covers it.
    if proposal.get("reconstruction", {}).get("method") not in ("spans", "centered"):
        return False
    if not all(len(path) == 2 for path in proposal["columns"]):
        return False

    def keys(t):
        return {
            (tuple(ii), v, fmt, r["label"]): tuple(i for g in levels for i in g)
            for r in t["rows"]
            for v, fmt, ii, levels in zip(
                r["values"], r["formats"], r["word_ids"], t["header_word_ids"], strict=True
            )
            if v is not None
        }

    prior = keys(earlier)
    proposed = keys(proposal)
    return prior.keys() <= proposed.keys() and all(
        proposed[k]
        and old[-len(proposed[k]) :] == proposed[k]
        and set(old[: -len(proposed[k])]) <= set(proposal.get("context_word_ids", []))
        for k, old in prior.items()
    )


def fuse(page, old, proposals, stats):
    accepted = old[:]
    for proposal in proposals:
        stats["proposals"] += 1
        now = owned(proposal)
        prior = [i for i, t in enumerate(accepted) if now & owned(t)]
        if len(prior) > 1 or any("reconstruction" in accepted[i] for i in prior):
            stats["overlap"] += 1
            continue
        if prior:
            k = prior[0]
            earlier = accepted[k]
            has_paths = all(earlier["columns"]) and len(set(map(tuple, earlier["columns"]))) == len(
                earlier["columns"]
            )
            if has_paths:
                a = claims(earlier)
                b = claims(proposal)
                if a == b:
                    stats["same"] += 1
                    continue
                if not a < b:
                    if not refinement(earlier, proposal):
                        stats["competing"] += 1
                        continue
                    proposal["review"].append("revised_heading")
                    stats["revised_heading"] += 1
                # A narrower label or a second scale can change the financial
                # meaning even when every digit agrees. Retain earlier scope
                # when a grouped heading was split across the same words.
                if any(
                    earlier.get(key) != proposal.get(key)
                    for key in ("unit", "title", "context_word_ids")
                ):
                    if (
                        earlier["unit"] != proposal["unit"]
                        or "revised_heading" not in proposal["review"]
                        or not earlier["context_word_ids"]
                        or proposal["context_word_ids"][: len(earlier["context_word_ids"])]
                        != earlier["context_word_ids"]
                    ):
                        stats["context_held"] += 1
                        continue
                    proposal["additional_context_word_ids"] = proposal["context_word_ids"][
                        len(earlier["context_word_ids"]) :
                    ]
                    proposal["context_word_ids"] = earlier["context_word_ids"]
                    proposal["title"] = earlier["title"]
                # Never silently clear an older warning or drop a held source.
                proposal["review"] = list(
                    dict.fromkeys(earlier.get("review", []) + proposal.get("review", []))
                )
                resolved = {tuple(x) for x in proposal.get("restored_word_ids", [])}
                remaining = [
                    ii for ii in earlier.get("held_word_ids", []) if tuple(ii) not in resolved
                ]
                proposal["held_word_ids"] = proposal.get("held_word_ids", []) + [
                    ii for ii in remaining if ii not in proposal.get("held_word_ids", [])
                ]
            elif not owned(earlier) <= now:
                stats["partial_held"] += 1
                continue
            accepted[k] = proposal
        else:
            accepted.append(proposal)
        stats[proposal["reconstruction"]["method"]] += 1
    return accepted


def combined(doc, native, stats):
    bypage = defaultdict(list)
    for t in native["tables"]:
        bypage[t["page"]].append(t)

    def recover(page):
        batch, err = physical.extract(page)
        tables = bypage[page["number"]]
        if err or (not tables and not batch):
            return batch, err
        ls, which = geometry.row_index(page)
        if len(tables) > 128 or len(tables) * (len(page["words"]) + len(page["rules"])) > 2_000_000:
            stats["geometry_limit"] += 1
            return defense.guard(batch, ls, stats), err
        rails = rulings.rail_index(page)
        candidates = (
            t for table in tables for t in geometry.proposals(page, table, ls, which, rails)
        )
        extended = fuse(page, batch, annual.recover(page, tables, ls, which, batch), stats)
        first = fuse(page, extended, hierarchy.recover(page, tables, ls, rails), stats)
        result = fuse(page, first, candidates, stats)
        for t in result:
            periods.validate(t, ls, which, stats)
            periods.validate(t, ls, which, stats, periods.quarter, 4)
        return defense.guard(result, ls, stats), err

    return reader.project(doc, complete_paths=True, extract=recover)


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    for s in ["layouts", "pdfs", "out", "binary"]:
        ap.add_argument(s, type=Path)
    args = ap.parse_args()
    os.umask(0o077)
    args.out.mkdir()
    arms = {"peer": reader.declared, "guarded": reader.project, "bridge": combined}
    for arm in arms:
        (args.out / arm).mkdir()
    tools = [
        Path(m.__file__)
        for m in (
            reader,
            physical,
            rulings,
            reader.arithmetic,
            geometry,
            hierarchy,
            annual,
            defense,
            periods,
        )
    ] + [Path(__file__)]

    def identities():
        return {f.name: reader.sha(f) for f in tools + [args.binary]}

    pinned = identities()
    stats = Counter()
    cost = Counter()
    totals = defaultdict(Counter)
    digest = hashlib.sha256()
    outputs = {k: hashlib.sha256() for k in arms}
    start = time.perf_counter()
    for name, file, h, doc in reader.load_data(args.layouts, args.pdfs):
        digest.update(bytes.fromhex(h))
        ts = time.perf_counter()
        native = json.loads(
            subprocess.check_output(
                [args.binary.resolve(), "records", file, "--expect-layout", h], timeout=60
            )
        )
        if native["source_blake3"] != doc["source_blake3"] or native["layout_blake3"] != h:
            raise ValueError("Stale records")
        cost["records_s"] += time.perf_counter() - ts
        for arm, fn in arms.items():
            ts = time.perf_counter()
            if arm == "peer":
                res = fn(native)
            elif arm == "guarded":
                res = fn(doc, complete_paths=True)
            else:
                res = fn(doc, native, stats)
            cost[arm + "_s"] += time.perf_counter() - ts
            res.update(
                source_blake3=doc["source_blake3"],
                layout_blake3=h,
                mode="declared" if arm == "peer" else "experimental",
            )
            words = reader.verified(doc, res)
            totals[arm].update(
                documents=1,
                pages=len(doc["pages"]),
                words=words,
                limits=len(res["limits"]),
                tables=len(res["tables"]),
                figures=sum(len(claims(t)) for t in res["tables"]),
            )
            totals[arm].update(c["kind"] + "_" + c["status"] for c in res["checks"])
            encoded = (json.dumps(res, ensure_ascii=False, sort_keys=True) + "\n").encode()
            (args.out / arm / (name + ".json")).write_bytes(encoded)
            outputs[arm].update(hashlib.sha256(encoded).digest())
    cost["elapsed_s"] = time.perf_counter() - start
    if pinned != identities():
        raise ValueError("Reader changed")
    print(
        json.dumps(
            dict(
                inputs=pinned,
                layout_set=digest.hexdigest(),
                output_sets={k: d.hexdigest() for k, d in outputs.items()},
                stats=stats,
                cost=cost,
                totals=totals,
            ),
            indent=2,
            sort_keys=True,
        )
    )


if __name__ == "__main__":
    main()
