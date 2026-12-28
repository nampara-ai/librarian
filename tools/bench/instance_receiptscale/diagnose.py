"""Read-only diagnostic. Run diagnose.py WORK NATIVE RECORDS against the frozen scale study.

Trace proposal return and each compatibility assignment in the pinned election function.
The trace copies field digests. It never substitutes a value in any reader object.
"""

import hashlib
import json
import subprocess
import sys
from collections import Counter
from copy import deepcopy
from pathlib import Path

HERE = Path(__file__).resolve().parent
BENCH = HERE.parent
sys.path[:0] = [str(BENCH / "forensic_arbiter"), str(BENCH)]
import run as arb  # noqa: E402
from prepare import anchors, require  # noqa: E402
from probe import caption, q  # noqa: E402

ELECTION = "ce954248d97d4a1e9ff6abbcc4143f89db7bd978062dc62b748ea85778c79520"
REGISTER = "9b9d5aceb8288c800753c65d091e779500471cad3db62ce9837c0b989ce1b95d"
FIRST = "e30103a78acce36e1df645eb1f23cd05ddb22315501c599293cd21f3e874b83e"
KEYS = ("title", "unit", "context_word_ids")


def fields(table):
    return deepcopy({key: table[key] for key in KEYS})


def digest(value):
    return hashlib.sha256(json.dumps(value, sort_keys=True).encode()).hexdigest()


def observe(doc, raw, previous):
    events = []
    headers = []
    proposal = arb.election.proposal.__code__
    choose = arb.election.choose.__code__

    def trace(frame, event, arg):
        if frame.f_code not in (proposal, choose):
            return None
        if frame.f_code is proposal and event == "return" and arg:
            events.append(("proposal", fields(arg)))
            headers.append(deepcopy(arg["header_word_ids"]))
        if frame.f_code is choose and event == "line" and frame.f_lineno in (377, 381):
            v = frame.f_locals
            key = v["key"] if frame.f_lineno == 377 else "after"
            events.append((key, fields(v["item"])))
        return trace

    # Line 381 closes the loop. Line 378 begins a comprehension and can fire repeatedly.
    old = sys.gettrace()
    try:
        sys.settrace(trace)
        result = arb.election.decide(doc, raw, previous, Counter())
    finally:
        sys.settrace(old)
    require(
        [key for key, _ in events] == ["proposal", *KEYS, "after"], "Unanticipated control flow"
    )
    stages = [record for _, record in events]
    require(stages[0] == stages[1], "Change before carry")
    [base] = previous["tables"]
    edits = []
    for key, a, b in zip(KEYS, stages[1:4], stages[2:5], strict=True):
        require(b == dict(a, **{key: base[key]}), "Unexpected assignment")
        edits.append(
            dict(field=key, changed=a[key] != b[key], before=digest(a[key]), after=digest(b[key]))
        )
    [decision] = result["tables"]
    require(headers == [decision["header_word_ids"]], "Heading changed after proposal")
    require(fields(decision) == stages[-1] == fields(base), "Unexpected post-election context")
    return result, stages[0], edits


def check(words, s, table, context):
    ids = context["context_word_ids"]
    title = q.norm(s["entity"]) in {q.norm(z) for z in context["title"].split("|")}
    title = title and caption(words, ids, s["anchors"]["title"], s["entity"])
    title = title and q.norm("".join(words[i]["text"] for i in ids)) == q.norm(context["title"])
    shared = sorted(
        set.intersection(
            *({i for group in column for i in group} for column in table["header_word_ids"])
        )
    )
    scale = caption(words, shared, s["anchors"]["scale"], "In " + s["unit"])
    return dict(
        issuer_exact=title,
        context_word_count=len(ids),
        unit_field_populated=bool(context["unit"]),
        shared_scale_in_header=scale,
        caption_hash=digest(context),
    )


def main(work, native, binary):
    previous_file = BENCH.parents[1] / "review/records/receipts/scale-transfer.json"
    require(
        q.digest(previous_file) == FIRST and q.digest(HERE / "SOURCE.sha256") == REGISTER,
        "Study changed",
    )
    for line in (HERE / "SOURCE.sha256").read_text().splitlines():
        expected, name = line.split()
        require(q.digest(BENCH.parents[1] / name) == expected, "Frozen file changed")
    spec = q.read(HERE / "inputs.json")
    first = q.read(previous_file)
    pins = arb.pins(binary)
    require(
        pins["election.py"] == ELECTION
        and pins == q.read(native / "arb.json")["inputs"]
        and pins["records"] == first["native_sha256"]["records"],
        "Code mismatch",
    )
    details = {}
    for key, file, h, doc in arb.reader.load_data(native / "layouts", work / "pdfs"):
        s = spec["sources"][key]
        require(
            doc["source_blake3"] == first["details"][key]["source"] and key not in details,
            "Source changed",
        )
        require(
            anchors(work / "pdfs" / (key + ".pdf"), s) == s["anchors"], "Physical anchors changed"
        )
        raw = json.loads(
            subprocess.check_output(
                [binary.resolve(), "records", file, "--expect-layout", h], timeout=60
            )
        )  # noqa: S603
        require(
            raw["source_blake3"] == doc["source_blake3"] and raw["layout_blake3"] == h,
            "Wrong raw report",
        )
        previous = arb.bridge.combined(doc, raw, Counter())
        result, proposed, edits = observe(doc, raw, previous)
        for arm, rep in (("finance", previous), ("decision", result)):
            saved = q.read(native / "arb" / arm / (key + ".json"))
            # Compare the saved JSON representation, including tuple-to-array conversion.
            rep = json.loads(json.dumps(rep))
            require(
                saved
                == dict(
                    rep, source_blake3=doc["source_blake3"], layout_blake3=h, mode="experimental"
                ),
                "Replay disagreement",
            )
        [page] = doc["pages"]
        [table] = result["tables"]
        [checked] = q.read(native / "arb/checked" / (key + ".json"))["tables"]
        require(fields(checked) == fields(table), "Downstream context change")
        details[key] = dict(
            source=doc["source_blake3"],
            layout=h,
            original_layout=h == first["details"][key]["layout"],
            assignments=edits,
            proposal=check(page["words"], s, table, proposed),
            after=check(page["words"], s, table, fields(table)),
            verified_stages=["finance", "decision", "checked_context"],
        )
    require(
        details.keys() == spec["sources"].keys() and pins == arb.pins(binary), "Unstable diagnostic"
    )
    return dict(
        script=q.digest(Path(__file__)),
        registration=REGISTER,
        first=FIRST,
        policy=pins,
        assignment="election.choose:377",
        details=details,
    )


if __name__ == "__main__":
    print(json.dumps(main(*map(Path, sys.argv[1:])), indent=2, sort_keys=True))
