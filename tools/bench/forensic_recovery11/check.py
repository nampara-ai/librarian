"""Offline, standard-library validation of the FB-03 aggregate receipts and policies."""

import hashlib
import json
import runpy
from collections import Counter
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
DATA = ROOT / "review/records/recovery11"


def check(ok, message):
    if not ok:
        raise ValueError(message)


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def read(name):
    return json.loads((DATA / (name + ".json")).read_bytes())


def expect(actual, **values):
    for k, n in values.items():
        check(actual.get(k) == n, (k, n, actual.get(k)))


def total(records):
    result = Counter()
    for item in records:
        result.update(item)
    return dict(result)


def hashed(name, script, **paths):
    d = read(name)
    for field, path in dict(script=script, **paths).items():
        check(d[field] == sha(HERE / path), (name, path))
    return d


def validate_controls():
    band = hashed("band-check", "test_bands.py", reader="bands.py")
    for name, n in (("h4", 3), ("r6", 2)):
        c = band["results"][name]
        check(c["clean"] == n and len(c["injected"]) == 4 and not any(c["injected"].values()), name)
        check(
            set(c["native"]) == {"mask", "bar", "white"}
            and all(v["returned"] == 0 for v in c["native"].values()),
            name,
        )
        check(c["native"]["mask"]["darkest"] == 255, name)
    check(
        read("bands-audit")["results"]["r6"]["native"]["mask"]["returned"] == 2, "initial overpaint"
    )
    d = read("heading")
    for shot in (d, read("heading-generated")):
        check(shot["policy"] == read("freeze2")["base"], "heading dependencies")
        for name, v in shot["files"].items():
            path = HERE / name
            if not path.is_file():
                path = HERE.parent / "forensic_receipts" / name
            check(sha(path) == v, name)
    for path in ("direct", "native"):
        r = d["counts"][path]
        expect(r["before"], exact=486)
        expect(
            r["guarded"], exact=489, targets=504, wrong_year=0, wrong_value=0, held=12, missing=3
        )
    expect(d["counterfactual"]["results"]["hypothesis"], wrong_year=12, spurious=3)
    expect(
        read("heading-generated")["counts"],
        cases=27,
        after_exact=24,
        after_wrong=0,
        controls=21,
        control_changes=0,
    )
    b = hashed("blank", "blank.py", scope_extra="scope_extra.py")
    check(
        total(b["cases"].values()) == b["totals"] and b["policy"] == read("freeze2"),
        "empty document trial",
    )
    expect(
        b["totals"],
        located=95,
        rows=95,
        physical_group=236,
        targets=236,
        negative_pages=2,
        false_alarms=0,
        other_locations=0,
    )
    d = hashed("whole11", "whole11.py")
    docs = list(d["documents"].values())
    check(
        d["policy"] == read("freeze2")
        and sum(x["pages"] for x in docs) == 698
        and all(x["matched_prior"] for x in docs),
        "whole",
    )
    check(total(x["changes"] for x in docs) == d["changes"], "whole totals")
    expect(
        d["changes"],
        prior_bare=846,
        current_bare=836,
        current_addressed=2240,
        prior_addressed=2240,
        changed_claims=0,
        changed_scopes=0,
        newly_refused=0,
        newly_refused_bare=10,
    )
    losses = [r for x in docs for r in x["losses"]]
    check(
        len(losses) == 10 and all(v["addressed_unchanged"] and v["mode"] == "bare" for v in losses),
        "bare holds",
    )
    expect(d["checks"], attempts=221, scoped_exact=615, targets=615, claimed_absent=0)


def money():
    first = hashed("scope-first", "scope_first.py", scope="scope.py")
    expect(first["totals"], accepted=472, targets=648)
    extra = hashed("scope-extra", "scope_extra_trial.py", extra="scope_extra.py", scope="scope.py")
    expect(extra["totals"], accepted=648, targets=648)
    check(sum(extra["refused"].values()) == 25, "qualified challenges")
    context = hashed(
        "context", "context_trial.py", attribution="attribution.py", scope_extra="scope_extra.py"
    )
    expect(
        context["totals"],
        signed=236,
        prior=86,
        single=185,
        accepted=233,
        withheld=3,
        with_parent_note=48,
        claimed_absent=0,
    )
    check(sum(context["refused"].values()) == 23, "context probes")
    check(
        len(context["rendering"]) == 2
        and all(
            r["mupdf_144dpi_with_group"] and not r["mupdf_144dpi_same"]
            for r in context["rendering"]
        ),
        "render caveat",
    )
    fx = hashed("exchange", "exchange_trial.py", policy="exchange.py")
    for rec in fx["panels"].values():
        check(total(x["counts"] for x in rec["cases"].values()) == rec["counts"], "fx totals")
    expect(
        total(c["counts"] for c in fx["panels"].values()),
        previously_held=24,
        signed=18,
        held=6,
        rows=6,
        mutations_denied=126,
        other_denied=18,
    )
    expect(fx["panels"]["second11"]["cases"]["w1"]["counts"], signed=3)


def bank():
    review = hashed("review", "review_trial.py", policy="review.py")
    for key, n, rows, targets, signed, earliest, expanded, proofs, approved in (
        ("notes", 4, 16, 48, 48, 12, 48, 48, 48),
        ("rep", 3, 12, 28, 24, 4, 4, 28, 24),
        ("last", 2, 8, 16, 16, 0, 4, 4, 4),
    ):
        r = review["panels"][key]
        first = hashed(key + "-first", "owner_trial.py", gate="attribution.py")
        second = hashed(key + "-expanded", "owner_trial.py", gate="owner11.py")
        last = hashed(key + "-revisit", "cross_trial.py", policy="crossfoot.py")
        path = HERE.parent / ("instance_" + first["study"])
        for rec in (path / "SOURCE.sha256").read_text().splitlines():
            digest, file = rec.split(maxsplit=1)
            check(sha(ROOT / file) == digest, file)
        spec = json.loads((path / "inputs.json").read_bytes())["sources"]
        by_issuer = {}
        for name, s in spec.items():
            by_issuer.setdefault(s["sha256"], []).append(s["scope"])
            check(first["cases"][name]["role"] == second["cases"][name]["role"] == s["scope"], name)
            for field in ("layout", "source", "projection", "view"):
                check(first["cases"][name][field] == second["cases"][name][field], field)
        check(
            len(by_issuer) == n
            and all(sorted(v) == ["consolidated", "parent"] for v in by_issuer.values()),
            "pairs",
        )
        for report, expected in ((first, earliest), (second, expanded)):
            check(
                set(spec) == set(report["cases"])
                and report["manifest"] == sha(path / "inputs.json")
                and report["policy"] == read("freeze2"),
                key,
            )
            c = total(x["counts"] for x in report["cases"].values())
            check(
                c == report["totals"]
                and c.get("opposite", 0) == 0
                and c.get("scoped", 0) == expected,
                key,
            )
            expect(c, rows=rows, targets=targets, signed=signed)
        check(
            r["source"] == last["replay"] == sha(DATA / (key + "-expanded.json"))
            and r["reference"] == sha(DATA / (key + "-revisit.json")),
            key,
        )
        check(
            set(last["cases"]) == set(spec)
            and last["counts"] == total(v["counts"] for v in last["cases"].values()),
            key,
        )
        expect(last["counts"], rows=rows, targets=targets, exact=proofs, earlier=expanded)
        expect(
            r["counts"],
            rows=rows,
            targets=targets,
            qualified=approved,
            input_rejected=n * 6,
            wrong_request_refused=rows * 4,
        )
        check(
            r["counts"].get("review", 0) == proofs - approved
            and r["counts"].get("withheld", 0) == targets - proofs,
            "disposition",
        )
    expect(read("rep-revisit")["counts"], additional_groups=1, previously_undated=3)
    expect(read("rep-revisit")["denied"], changed_arithmetic_mark=36)


if __name__ == "__main__":
    runpy.run_path(str(HERE / "check_panels.py"), run_name="__main__")
    validate_controls()
    money()
    bank()
    print(
        "FB-03 controls verified. Paired replay includes 76 qualified amounts, four review candidates and 12 held positions."
    )
