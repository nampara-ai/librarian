"""Early exit from a four-reader policy, with the same rule for live and cached inputs."""

import argparse
import json
import math
from collections import Counter
from pathlib import Path

if __package__:
    from .capture import digest
    from .lines import visible
    from .recognize import load_crop
    from .selection import measure, pick, rows_for
    from .word import Committee
else:
    from capture import digest
    from lines import visible
    from recognize import load_crop
    from selection import measure, pick, rows_for
    from word import Committee

NAMES = ("ar", "ctc", "medium", "small")


def checked_route(route_path, voter_path):
    route = json.loads(route_path.read_bytes())
    if route["full_voter_sha256"] != digest(voter_path):
        raise ValueError("Routing and voter weights come from different runs")
    if (
        route["pair"] != ["ctc", "small"]
        or route["confirm"] is not True
        or not 0 <= route["cutoff"] <= 1
    ):
        raise ValueError("Unsupported routing policy")
    if tuple(json.loads(voter_path.read_bytes())["experts"]) != NAMES:
        raise ValueError("Expected AR, CTC, medium and small")
    return route


def dispatch(get, policy):
    """Read lazily and memoize each observation within a single visible crop."""
    seen = {}

    def read(name):
        if name not in seen:
            seen[name] = get(name)
        return seen[name]

    def supported(o):
        conf = float(o["confidence"])
        return (
            not o.get("error")
            and not o.get("unresolved")
            and math.isfinite(conf)
            and 0 <= conf <= 1
            and o["text"].strip()
        )

    a = read("ctc")
    b = read("small")
    if supported(a) and supported(b) and a["text"] == b["text"]:
        residual = math.sqrt(max(1e-8, 1 - a["confidence"]) * max(1e-8, 1 - b["confidence"]))
        if residual <= policy["cutoff"]:
            return "ctc", "pair", seen
    z = read("ar")
    if supported(z) and supported(a) and a["text"] == z["text"]:
        return "ar", "ar_confirmed", seen
    read("medium")
    return None, "full", seen


class Adaptive(Committee):
    def __init__(self, engines, policy, extras, sequence, route):
        self.route = checked_route(route, policy)
        super().__init__(engines, policy, extras, sequence)

    def read(self, image):
        rgb = visible(image)
        selected, stage, seen = dispatch(lambda name: self.observe(name, rgb), self.route)
        if selected is None:
            result = self.combine([seen[n] for n in NAMES])
        else:
            choices = list(seen.values())
            value = seen[selected]
            result = dict(
                status="read",
                text=value["text"],
                selected=selected,
                models=self.pins,
                needs_review=value["confidence"] < 0.85
                or any(x.get("error") or x["text"] != value["text"] for x in choices),
                observations=choices,
            )
        return dict(result, stage=stage)


def replay(folder, voter, route, source, output):
    policy = checked_route(route, voter)
    weights = json.loads(voter.read_bytes())["weights"]
    rows = rows_for(folder, NAMES)
    calls = Counter()
    stages = Counter()
    predictions = []
    for row in rows:
        observations = dict(zip(NAMES, row, strict=True))
        selected, stage, seen = dispatch(observations.__getitem__, policy)
        if selected is None:
            j = pick(row, weights)
            if j is not None:
                selected = NAMES[j]
        text = observations[selected]["text"] if selected is not None else ""
        predictions.append((text, selected, stage))
        calls.update(seen.keys())
        stages[stage] += 1
    report = dict(n=len(rows), calls=dict(calls), stages=dict(stages))
    if source.is_dir():
        if output is None:
            raise ValueError("Set an output JSONL path")
        index = json.loads((source / "index.json").read_text())
    else:
        index = [json.loads(x) for x in source.read_text().splitlines()]
    if not all(x["image_sha256"] == row[0]["sha256"] for x, row in zip(index, rows, strict=True)):
        raise ValueError("Mismatched crops")
    if source.is_dir():
        with output.open("x") as f:
            for item, (text, who, stage), row in zip(index, predictions, rows, strict=True):
                status = (
                    "read"
                    if text.strip()
                    else "failed"
                    if all(x.get("error") for x in row)
                    else "empty"
                )
                f.write(
                    json.dumps(
                        dict(
                            item,
                            prediction=text,
                            words=[],
                            status=status,
                            selected=who,
                            stage=stage,
                        )
                    )
                    + "\n"
                )
    else:
        report["metrics"] = measure([r[0] for r in predictions], [x["text"] for x in index])
    return report


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("input", type=Path)
    p.add_argument("policy", type=Path)
    p.add_argument("route", type=Path)
    p.add_argument("--engines", type=Path)
    p.add_argument("--extras", type=Path)
    p.add_argument("--sequence", type=Path)
    p.add_argument("--cache", type=Path)
    p.add_argument("--out", type=Path)
    a = p.parse_args()
    if a.cache:
        info = replay(a.cache, a.policy, a.route, a.input, a.out)
    else:
        if not (a.engines and a.sequence and a.extras):
            p.error("Specify --engines, --extras and --sequence for live inference")
        reader = Adaptive(a.engines, a.policy, a.extras, a.sequence, a.route)
        im, sha, error = load_crop(a.input)
        if error:
            p.error(f"Input decode failed ({error})")
        info = reader.read(im)
        info["source_sha256"] = sha
    print(json.dumps(info, indent=2, allow_nan=False))


if __name__ == "__main__":
    main()
