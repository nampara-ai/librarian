"""Fit the trees that judge bold and italic type on scans, or test the present ones.

usage: fit.py fit   SEEN TRUTH... --out FOLDER [--shares BOLD ITALIC]
       fit.py check SEEN TRUTH... [--trees FOLDER]

SEEN is the output of the example `face_traits`. TRUTH are the folders with the
JSON files of wear.py. A word that was read is paired with the printed word whose
box it covers best. `fit` writes strokes.bin (bold) and slants.bin (italic). It
keeps every fifth page back to choose the number of trees. The made pages hold
more italic type than printed ones, so `--shares` states the share of bold and of
italic words in real files, to which the examples are weighted. `check` prints how
often the judgment of single words is right, before words of a line are weighed
together, and the judgment that the program itself made.
"""
import argparse
import json
import struct
from pathlib import Path

import numpy as np

FACE = 40
NAMES = {"strokes": 5, "slants": 6}


def pairs(seen, truths):
    """Traits, truth (bold, italic), present judgment and page of each word."""
    traits, labels, present, pages = [], [], [], []
    with open(seen, encoding="utf-8") as lines:
        for number, line in enumerate(lines):
            page = json.loads(line)
            truth = next((t / f"{page['name']}.json" for t in truths if (t / f"{page['name']}.json").is_file()), None)
            if truth is None or not page["words"]:
                continue
            printed = json.loads(truth.read_text(encoding="utf-8"))
            if not printed:
                continue
            box = np.array([[w[1], w[2], w[1] + w[3], w[2] + w[4]] for w in printed], dtype=float)
            for word in page["words"]:
                x, y, w, h = word[1:5]
                across = np.minimum(box[:, 2], x + w) - np.maximum(box[:, 0], x)
                down = np.minimum(box[:, 3], y + h) - np.maximum(box[:, 1], y)
                shared = np.clip(across, 0, None) * np.clip(down, 0, None)
                hits = np.flatnonzero(shared > 0.5 * w * h / max(1, len(word[0].split())))
                if not len(hits):
                    continue
                kinds = {(printed[at][5], printed[at][6]) for at in hits}
                if len(kinds) != 1:
                    continue
                traits.append(word[7])
                labels.append(kinds.pop())
                present.append((bool(word[5]), bool(word[6])))
                pages.append(number)
    return (np.array(traits, dtype=np.float32).reshape(-1, FACE), np.array(labels), np.array(present), np.array(pages))


def pack(model, path):
    """The form that judge.rs reads."""
    trees = [tree["tree_structure"] for tree in model.dump_model()["tree_info"]]
    trees = [tree for tree in trees if "left_child" in tree]
    out = [struct.pack("<HH", FACE, len(trees))]
    for tree in trees:
        branches, leaves = [], []

        def walk(node):
            if "left_child" not in node:
                leaves.append(node["leaf_value"])
                return -len(leaves)
            at = len(branches)
            branches.append(None)
            low, high = walk(node["left_child"]), walk(node["right_child"])
            branches[at] = (node["split_feature"], node["threshold"], low, high)
            return at

        walk(tree)
        out.append(struct.pack("<H", len(branches)))
        out += [struct.pack("<Bfhh", *branch) for branch in branches]
        out.append(struct.pack(f"<{len(leaves)}f", *leaves))
    path.write_bytes(b"".join(out))


def judge(path, traits):
    """The sum of the leaves, as judge.rs computes it."""
    data, at = path.read_bytes(), 4
    _, count = struct.unpack_from("<HH", data)
    total = np.zeros(len(traits))
    for _ in range(count):
        (size,) = struct.unpack_from("<H", data, at)
        table = np.frombuffer(data, np.dtype([("f", "u1"), ("t", "<f4"), ("l", "<i2"), ("h", "<i2")]), size, at + 2)
        at += 2 + 9 * size
        leaves = np.frombuffer(data, "<f4", size + 1, at)
        at += 4 * (size + 1)
        where = np.zeros(len(traits), dtype=int)
        while (active := np.flatnonzero(where >= 0)).size:
            branch = table[where[active]]
            low = traits[active, branch["f"]] <= branch["t"]
            where[active] = np.where(low, branch["l"], branch["h"])
        total += leaves[-1 - where]
    return total


def report(name, truth, said):
    right = int((truth & said).sum())
    precision, recall = right / max(1, said.sum()), right / max(1, truth.sum())
    score = 2 * precision * recall / max(1e-9, precision + recall)
    print(f"{name:30} {int(truth.sum()):7} of {len(truth):7}  precision {precision:.4f}  recall {recall:.4f}  F1 {score:.4f}")


def main():
    options = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    options.add_argument("what", choices=["fit", "check"])
    options.add_argument("seen", type=Path)
    options.add_argument("truth", nargs="+", type=Path)
    options.add_argument("--out", type=Path)
    options.add_argument("--trees", type=Path)
    options.add_argument("--shares", type=float, nargs=2)
    options = options.parse_args()
    traits, labels, present, pages = pairs(options.seen, options.truth)
    print(f"{len(labels)} words on {len(set(pages.tolist()))} pages")
    if options.what == "check":
        for index, name in enumerate(NAMES):
            truth = labels[:, index] == 1
            if options.trees:
                report(f"{name}, single words", truth, judge(options.trees / f"{name}.bin", traits) > 0)
            report(f"{name}, the program", truth, present[:, index])
        return
    import lightgbm

    options.out.mkdir(parents=True, exist_ok=True)
    held = pages % 5 == 0
    # Every page counts the same, however many words are on it.
    share = 1 / np.bincount(pages)[pages]
    for index, name in enumerate(NAMES):
        truth = labels[:, index]
        weight = share.copy()
        if options.shares:
            made, real = np.average(truth, weights=share), options.shares[index]
            print(f"{name}: share on the made pages {made:.4f}, in real files {real:.4f}")
            weight[truth == 1] *= real * (1 - made) / (made * (1 - real))
        settings = {"objective": "binary", "num_leaves": 31, "learning_rate": 0.08, "min_data_in_leaf": 60, "feature_fraction": 0.7,
                    "bagging_fraction": 0.7, "bagging_freq": 1, "lambda_l2": 2.0, "boost_from_average": False, "verbose": -1,
                    "seed": 7, "deterministic": True, "force_row_wise": True, "num_threads": 2}
        train = lightgbm.Dataset(traits[~held], truth[~held], weight=weight[~held])
        check = lightgbm.Dataset(traits[held], truth[held], weight=weight[held], reference=train)
        model = lightgbm.train(settings, train, 220, valid_sets=[check], callbacks=[lightgbm.early_stopping(20, verbose=False)])
        pack(model, options.out / f"{name}.bin")
        report(f"{name}, held pages", truth[held] == 1, judge(options.out / f"{name}.bin", traits[held]) > 0)
        gain = model.feature_importance("gain")
        print("  trees", model.best_iteration, " traits that matter most", np.argsort(-gain)[:8].tolist())


if __name__ == "__main__":
    main()
