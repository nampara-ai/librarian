"""Independent fold-zero audit. Only the scoring process should open dev labels."""

import argparse
import hashlib
import json
import math
from pathlib import Path
from zipfile import ZipFile

PINS = {
    "Meridian-122-Inputs.zip": "4fb92ef735aa8b70c5a22d2e0a81c6ea46aec6d18852d6d444a7460af193a5a4",
    "beam.json": "f04aa259da1592bba78789d3df215ec6dcc911d07b801f79dbc82dc5a4df9a0f",
    "frozenbeam.json": "0611bb297744da3edfc84526f5c1c7530736cf5a46de9781d760e6c4d275f638",
}


def unique(items):
    out = {}
    for k, v in items:
        if k in out:
            raise ValueError("Duplicate JSON key")
        out[k] = v
    return out


def parse(raw):
    return json.loads(raw, object_pairs_hook=unique)


def sha(raw):
    return hashlib.sha256(raw).hexdigest()


def identity(ids):
    return sha("".join(f"{x}\n" for x in sorted(ids)).encode("utf-8"))


def check(condition, reason):
    if not condition:
        raise ValueError(reason)


def norm(s):
    return " ".join(s.split()).casefold()


def edit(a, b):
    costs = list(range(len(a) + 1))
    for i, char in enumerate(b, start=1):
        c = [i]
        for j, other in enumerate(a):
            c.append(min(c[-1] + 1, costs[j + 1] + 1, costs[j] + int(char != other)))
        costs = c
    return costs[-1]


def reading(value):
    if isinstance(value, str):
        return value
    check(
        isinstance(value, list) and len(value) == 2 and isinstance(value[0], str),
        "Each prediction must be a string or [text, confidence]",
    )
    score = value[1]
    check(
        type(score) in (int, float) and math.isfinite(score) and 0 <= score <= 1,
        "Expected finite confidence between zero and one",
    )
    return value[0]


def disagreement(row, current, first):
    new, confidence = first
    support = sum(bool(text.strip()) and norm(text) == norm(current) for text, _ in row["views"])
    if new.strip() and norm(new) != norm(current) and confidence >= 0.78 and support <= 1:
        return new
    return current


def compare(pred, previous, gold):
    changes = sum(pred[i] != previous[i] for i in pred)
    out = {
        "changed": changes,
        "new_blanks": sum(bool(previous[i].strip()) and not pred[i].strip() for i in pred),
    }
    for name, key in (("folded", norm), ("literal", str)):
        pairs = [
            (edit(key(previous[i]), key(gold[i])), edit(key(pred[i]), key(gold[i]))) for i in pred
        ]
        out[name] = dict(
            wins=sum(a > 0 and b == 0 for a, b in pairs),
            losses=sum(a == 0 and b > 0 for a, b in pairs),
            worse_crops=sum(b > a for a, b in pairs),
            added_edits=sum(max(0, b - a) for a, b in pairs),
            removed_edits=sum(max(0, a - b) for a, b in pairs),
        )
    out["regression_free"] = not (
        out["new_blanks"] or out["folded"]["added_edits"] or out["literal"]["added_edits"]
    )
    return out


class Audit:
    def __init__(self, root):
        for file, expected in PINS.items():
            check(
                sha((root / file).read_bytes()) == expected,
                f"Wrong archive or evidence hash in {file}",
            )
        with ZipFile(root / "Meridian-122-Inputs.zip") as z:
            dev = [r for r in parse(z.read("records.json")) if r["split"] == "dev"]
            labels = parse(z.read("dev-labels.json"))
        check(len(dev) == 900 and set(labels) == {r["id"] for r in dev}, "Development set mismatch")
        check(
            all(int(sha(r["source"].encode())[:8], 16) % 5 == r["fold"] for r in dev),
            "Unexpected photo fold",
        )
        self.rows = {r["id"]: r for r in dev if r["fold"] == 0}
        self.gold = {uid: labels[uid] for uid in self.rows}
        self.photos = {r["photo"] for r in self.rows.values()}
        check(len(self.rows) == 220 and len(self.photos) == 55, "Wrong pilot size")
        check(self.photos.isdisjoint(r["photo"] for r in dev if r["fold"] != 0), "Photo overlap")
        self.base = {
            i: r["views"][r["chosen"]][0] if r["chosen"] is not None else ""
            for i, r in self.rows.items()
        }
        self.hard = {
            i
            for i, r in self.rows.items()
            if all(norm(t) != norm(self.gold[i]) for t, _ in r["views"])
        }
        self.beams = parse((root / "beam.json").read_bytes())
        self.control = parse((root / "frozenbeam.json").read_bytes())
        self.sources = {}
        for name, candidates in (("trained", self.beams), ("frozen", self.control)):
            check(candidates.keys() == self.gold.keys(), "Beam ID mismatch")
            check(all(1 <= len(v) <= 5 for v in candidates.values()), "Beam count mismatch")
            self.sources[name] = {
                i: next(
                    (
                        rank
                        for rank, (t, _) in enumerate(candidates[i], 1)
                        if norm(t) == norm(self.gold[i])
                    ),
                    0,
                )
                for i in self.hard
            }
        self.eligible = {i for i, rank in self.sources["trained"].items() if rank}
        self.prior = {
            i: disagreement(r, self.base[i], self.beams[i][0]) for i, r in self.rows.items()
        }
        frozen_prior = {
            i: disagreement(r, self.base[i], self.control[i][0]) for i, r in self.rows.items()
        }
        check(self.prior == frozen_prior, "Previously selected outputs diverged")
        check(len(self.hard) == 34 and len(self.eligible) == 16, "Hard subset mismatch")
        for answers, expected in ((self.base, (184, 182, 61)), (self.prior, (185, 183, 59))):
            m = self.score(answers)
            check(
                (m["folded"], m["literal"], m["folded_edits"]) == expected,
                "Prior metrics differ from the archived pilot",
            )

    def score(self, answers):
        check(
            isinstance(answers, dict) and answers.keys() == self.gold.keys(),
            "Require exactly one selection per pilot ID",
        )
        pred = {i: reading(x) for i, x in answers.items()}
        right = {i for i, t in pred.items() if norm(t) == norm(self.gold[i])}
        eligible = right & self.eligible
        return dict(
            folded=len(right),
            literal=sum(t == self.gold[i] for i, t in pred.items()),
            folded_edits=sum(edit(norm(t), norm(self.gold[i])) for i, t in pred.items()),
            literal_edits=sum(edit(t, self.gold[i]) for i, t in pred.items()),
            blanks=sum(not t.strip() for t in pred.values()),
            hard_hits=len(right & self.hard),
            eligible_hits=len(eligible),
            eligible_hits_exact_beam_string=sum(
                any(t == pred[i] for t, _ in self.beams[i]) for i in eligible
            ),
            eligible_hits_literal=sum(pred[i] == self.gold[i] for i in eligible),
            eligible_hits_by_original_rank=[
                sum(self.sources["trained"][i] == k for i in eligible) for k in range(1, 6)
            ],
            hard_hits_outside_beam=len((right & self.hard) - self.eligible),
            changed_outside_base_and_beam=sum(
                norm(t) != norm(self.base[i]) and all(norm(t) != norm(v) for v, _ in self.beams[i])
                for i, t in pred.items()
            ),
        )

    def audit(self, answers):
        score = self.score(answers)
        pred = {i: reading(t) for i, t in answers.items()}
        checks = {
            k: compare(pred, prev, self.gold)
            for k, prev in (("six_view", self.base), ("disagreement", self.prior))
        }
        return dict(
            cohort=dict(
                n=len(self.rows),
                photos=len(self.photos),
                hard=len(self.hard),
                eligible=len(self.eligible),
                folded_characters=sum(len(norm(t)) for t in self.gold.values()),
                literal_characters=sum(len(t) for t in self.gold.values()),
            ),
            sha256=PINS,
            sorted_ids_sha256=dict(
                pilot=identity(self.rows),
                hard=identity(self.hard),
                eligible=identity(self.eligible),
            ),
            hard_beam_hits_at_k={
                name: [sum(0 < pos <= k for pos in ranks.values()) for k in range(1, 6)]
                for name, ranks in self.sources.items()
            },
            six_view=self.score(self.base),
            disagreement=self.score(self.prior),
            selected=score,
            comparisons=checks,
            regression_free=all(row["regression_free"] for row in checks.values()),
        )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "predictions",
        type=Path,
        nargs="?",
        help="All 220 IDs to strings or [text, confidence]. Default checks the prior.",
    )
    parser.add_argument(
        "--root",
        type=Path,
        default=Path.cwd(),
        help="Folder containing the input archive and two pilot beam JSON files",
    )
    parser.add_argument("--out", type=Path)
    args = parser.parse_args()
    audit = Audit(args.root)
    raw = args.predictions.read_bytes() if args.predictions else None
    result = audit.audit(parse(raw) if raw is not None else audit.prior)
    result["prediction_sha256"] = sha(raw) if raw is not None else None
    output = json.dumps(result, indent=2) + "\n"
    if args.out:
        args.out.write_text(output, encoding="utf-8")
    else:
        print(output, end="")
    if not result["regression_free"]:
        raise SystemExit(1)


if __name__ == "__main__":
    main()
