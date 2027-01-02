"""Reproduce the exploratory first-fold CPU pilot using the supplied archive."""

import argparse
from pathlib import Path

import torch
from experiment import Corpus, Reader, evaluate, proposals, report, write


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("bundle", type=Path)
    ap.add_argument("models", type=Path)
    ap.add_argument("out", type=Path)
    args = ap.parse_args()
    args.out.mkdir(parents=True, exist_ok=False)
    torch.set_num_threads(2)
    corpus = Corpus(args.bundle)
    cfg = dict(seed=122, rank=8, batch=8, lr=0.0003, weight=2.0)
    reader = Reader(args.models, "cpu", cfg)
    reader.parity(corpus)
    train = [r for r in corpus.dev if r["fold"] != 0]
    held = [r for r in corpus.dev if r["fold"] == 0]
    assert set(r["photo"] for r in train).isdisjoint(r["photo"] for r in held)
    answers = {r["id"]: corpus.gold[r["id"]] for r in held}
    optimizer = torch.optim.AdamW(reader.params.values(), lr=cfg["lr"])
    # The pilot measured progress in four chunks. The final notebook shuffles whole folds.
    for start in range(0, len(train), 175):
        print(start, reader.epoch(corpus, train[start : start + 175], optimizer, 1), flush=True)
    reader.save(args.out / "pilot.safetensors")
    summary = {}
    for label, path in [("pilot", args.out / "pilot.safetensors"), ("frozen", None)]:
        reader.restore(path)
        evidence = reader.candidates(corpus, held)
        write(args.out / (label + "-evidence.json"), evidence)
        summary[label], _ = report(
            label, held, answers, evidence, dict(decoder="beam", rule="disagreement"), args.out
        )
        for variant in ("greedy", "contrast"):
            summary[label][variant], _ = evaluate(
                held, answers, proposals(evidence, variant), "adapter"
            )
    write(args.out / "summary.json", summary)


if __name__ == "__main__":
    main()
