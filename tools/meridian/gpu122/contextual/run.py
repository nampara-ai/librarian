"""Replay a fixed developer run or a Meridian Colab ZIP on CPU without opening answers."""

import argparse
import hashlib
import json
from pathlib import Path
from zipfile import ZipFile

if __package__:
    from .ranker import Language, requested_words, select, verify
else:
    from ranker import Language, requested_words, select, verify

BUNDLE = "4fb92ef735aa8b70c5a22d2e0a81c6ea46aec6d18852d6d444a7460af193a5a4"


def unique(pairs):
    output = {}
    for k, v in pairs:
        if k in output:
            raise ValueError("Duplicate record")
        output[k] = v
    return output


def load(data):
    return json.loads(data, object_pairs_hook=unique)


def development(path):
    verify(path, BUNDLE)
    with ZipFile(path) as z:
        return [r for r in load(z.read("records.json")) if r["split"] == "dev"]


def read_colab(path, rows, epoch):
    """Use the same epoch in all folds. Preserve the notebook's decisions as a separate run."""
    evidence = {}
    with ZipFile(path) as z:
        if len(set(z.namelist())) != len(z.namelist()):
            raise ValueError("Duplicate ZIP member")
        sums = {
            name: sha
            for sha, name in (
                line.split("  ", 1) for line in z.read("SHA256SUMS").decode().splitlines()
            )
        }

        def fetch(name):
            data = z.read(name)
            if hashlib.sha256(data).hexdigest() != sums[name]:
                raise ValueError(f"Inconsistent file {name}")
            return load(data)

        config = fetch("config.json")
        if config["dataset_sha256"] != BUNDLE:
            raise ValueError("Different training data")
        if epoch is None:
            if "locked.json" in sums:
                epoch = fetch("locked.json")["policy"]["epoch"]
            else:
                epoch = fetch("development.json")["policy"]["epoch"]
        if type(epoch) is not int or not 0 <= epoch <= config["settings"]["epochs"]:
            raise ValueError("Missing epoch")
        signature = hashlib.sha256(
            json.dumps(config, ensure_ascii=False, sort_keys=True, allow_nan=False).encode()
        ).hexdigest()[:16]
        for i in range(5):
            fold = fetch(f"fold-{i + 1}.json")
            if fold["run"] != f"{signature}/fold-{i + 1}":
                raise ValueError("Fold belongs to another experiment")
            data = fold["history"][epoch]
            if set(data) != {r["id"] for r in rows if r["fold"] == i}:
                raise ValueError("Incorrect fold membership")
            evidence.update(data)
    return evidence, epoch


def write(path, data):
    with path.open("x", encoding="utf-8") as f:
        json.dump(data, f, ensure_ascii=False, sort_keys=True, allow_nan=False)
        f.write("\n")


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("inputs", type=Path)
    p.add_argument("wordnet", type=Path)
    p.add_argument("glove", type=Path)
    p.add_argument("output", type=Path)
    group = p.add_mutually_exclusive_group(required=True)
    group.add_argument("--colab", type=Path)
    group.add_argument("--pilot", type=Path)
    p.add_argument("--epoch", type=int)
    p.add_argument("--recrops", type=Path)
    args = p.parse_args()
    rows = development(args.inputs)
    if args.colab:
        path = args.colab
        evidence, epoch = read_colab(path, rows, args.epoch)
    else:
        if args.epoch is not None:
            p.error("Select an epoch only with --colab")
        path = args.pilot
        rows = [r for r in rows if r["fold"] == 0]
        evidence = load(path.read_bytes())
        epoch = 1
    recrops = load(args.recrops.read_bytes()) if args.recrops else {}
    if not set(recrops).issubset(evidence):
        raise ValueError("Additional source readings must match this input")
    language = Language(args.wordnet, args.glove, requested_words(rows, evidence))
    decisions = select(rows, evidence, language, recrops)
    args.output.mkdir(parents=True, exist_ok=False)
    write(args.output / "decisions.json", decisions)
    write(args.output / "selected.json", {k: v["selected"] for k, v in decisions.items()})
    write(
        args.output / "run.json",
        dict(
            epoch=epoch,
            n=len(rows),
            data=BUNDLE,
            observations=hashlib.sha256(path.read_bytes()).hexdigest(),
            recrops=hashlib.sha256(args.recrops.read_bytes()).hexdigest() if recrops else None,
            ranker=hashlib.sha256(Path(__file__).with_name("ranker.py").read_bytes()).hexdigest(),
        ),
    )
    print(
        len(rows),
        "development words |",
        sum(v["selected"] != v["prior"] for v in decisions.values()),
        "changes relative to disagreement policy",
    )


if __name__ == "__main__":
    main()
