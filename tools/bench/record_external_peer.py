"""Paired local CLI diagnostic on locked SEC tables. See review/records/EXTERNAL.md."""
import argparse
import json
import subprocess
import tempfile
import time
from collections import Counter, defaultdict
from decimal import Decimal
from hashlib import sha256
from pathlib import Path

from blake3 import blake3
from record_external import GROUPS, LOCK, checked, cohorts, index, money, norm

PEER = "8e5d29663fef26ef8d7f3cb032656dd9105bdc09"
MODEL = "a3edee33f3e01857019ff0871e5cc9149433fc190cde1b6036cf880f6f0cf930"


def librarian(tables):
    if len(tables) == 1:
        for row in index(tables[0]):
            for value, path in row["fields"].values():
                yield row["label"], row["section"], tuple(path), value


def tablextract(tables):
    if len(tables) != 1 or tables[0].get("kind") != "data":
        return
    table = tables[0]
    # Recover the actual column paths before testing key uniqueness. The
    # output appends a number to repeated keys, including empty strings.
    paths = defaultdict(list)
    seen = Counter()
    for p in table["columns"]:
        name = " > ".join(p)
        seen[name] += 1
        key = name if seen[name] == 1 else f"{name} ({seen[name]})".lstrip()
        paths[key].append(tuple(map(norm, p)))
    if not table["columns"]:
        return
    first = " > ".join(table["columns"][0])
    if len(paths[first]) != 1:
        return
    for record in table["records"]:
        cells, context = record["cells"], list(map(norm, record["path"]))
        section = context[-1] if context else ""
        for key, text in cells.items():
            number = money(norm(text))
            if number is None or len(paths[key]) != 1:
                continue
            path = paths[key][0]
            if table["orientation"] == "rows":
                if path:
                    yield path[-1], (path[-2] if len(path) > 1 else ""), tuple(context), number
            elif key != first and first in cells:
                yield norm(cells[first]), section, path, number


def measure(facts, fields):
    names = {f["label"] for f in facts if f["section"]}

    def identity(label, section, path):
        return (label, section.rstrip(":") if label in names else "", tuple(path))

    actual = defaultdict(list)
    for label, section, path, value in fields:
        actual[identity(label, section, path)].append(value)
    keys = [identity(f["label"], f["section"], f["path"]) for f in facts]
    counts = Counter(keys)
    stats = Counter(tables=1, required=len(facts))
    correct = set()
    for i, (key, fact) in enumerate(zip(keys, facts, strict=True)):
        values = actual[key]
        recovered = counts[key] == 1 and values == [Decimal(fact["signed"])]
        if recovered:
            correct.add(i)
        stats["matched"] += recovered
        stats["ambiguous"] += counts[key] > 1 or len(values) > 1
        stats["different_value"] += counts[key] == 1 and len(values) == 1 and not recovered
        for group in cohorts(fact):
            stats[group] += 1
            stats[group + "_matched"] += recovered
    stats["all_required"] += len(correct) == len(facts)
    return stats, correct


def run(cmd):
    start = time.perf_counter()
    result = subprocess.run(cmd, capture_output=True, timeout=60, check=True)
    return result.stdout, time.perf_counter() - start


def verify(repo):
    head, _ = run(["git", "-C", repo, "rev-parse", "HEAD"])
    dirty, _ = run(["git", "-C", repo, "status", "--porcelain", "--", "src", "models", "package.json"])
    if head.decode().strip() != PEER or dirty or sha256((repo / "models/cursed.bin").read_bytes()).hexdigest() != MODEL:
        raise ValueError("Supply the pinned clean TableXtract checkout")


def ours(args, root, doc, elapsed):
    dest = root / doc.stem
    _, seconds = run([
        args.binary, "--library", root / "private", "parse", doc, "-o", dest,
        "--pdfium", args.pdfium, "--create-output", "--words", "--furniture",
        "--link-labels", "--jobs", "1", "--json",
    ])
    elapsed["parse"] += seconds
    event = json.loads((dest / "librarian-parse.jsonl").read_bytes())
    status = event["result"]
    if event["status"] != "parsed" or status.get("note") or status.get("already_parsed") or status["attempts"] != 1:
        raise ValueError("Unclean parse")
    path = dest / (doc.stem + ".layout.json")
    output, seconds = run([args.binary, "records", path, "--expect-layout", status["layout_blake3"]])
    elapsed["records"] += seconds
    records = json.loads(output)
    if records["source_blake3"] != blake3(doc.read_bytes()).hexdigest() or records["layout_blake3"] != blake3(path.read_bytes()).hexdigest():
        raise ValueError("Source or layout digest mismatch")
    return librarian(records["tables"])


BATCH = """
import fs from 'node:fs'
import {pathToFileURL} from 'node:url'
const {extract} = await import(pathToFileURL(process.argv[1]))
const start = process.hrtime.bigint()
const outputs = process.argv.slice(2).map(file => extract(fs.readFileSync(file, 'utf8')))
const seconds = Number(process.hrtime.bigint() - start) / 1e9
process.stdout.write(JSON.stringify({outputs, seconds}))
"""


def batch_peer(args, files, elapsed):
    # Include a single-runtime measurement to expose Node startup effects.
    output, elapsed["batch_wall"] = run([
        "node", "--experimental-strip-types", "--input-type=module", "--eval", BATCH,
        args.peer / "src/index.ts", *files,
    ])
    decoded = json.loads(output)
    elapsed["batch_inner"] = decoded["seconds"]
    return decoded["outputs"]


def peer(args, doc, elapsed, batch):
    output, seconds = run(["node", "--experimental-strip-types", args.peer / "src/cli.ts", "json", doc])
    elapsed["tablextract"] += seconds
    if json.loads(output) != batch:
        raise ValueError("TableXtract CLI and single-process outputs differ")
    return tablextract(batch)


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("group", choices=GROUPS.keys())
    cli.add_argument("--work", type=Path, default=Path("."))
    cli.add_argument("--peer", type=Path, required=True)
    cli.add_argument("--binary", type=Path, required=True)
    cli.add_argument("--pdfium", type=Path, required=True)
    args = cli.parse_args()
    verify(args.peer)
    folder = args.work / args.group
    truth = checked(folder, args.group)
    scores = {"librarian": Counter(), "tablextract": Counter()}
    paired, elapsed = Counter(), Counter()
    files = [folder / "input" / (key + ".html") for key in sorted(truth)]
    batch = batch_peer(args, files, elapsed)
    if len(batch) != len(files):
        raise ValueError("Incomplete TableXtract batch")
    with tempfile.TemporaryDirectory() as temp:
        for n, (key, facts) in enumerate(sorted(truth.items())):
            doc = folder / "input" / (key + ".html")
            systems = list(scores)
            if n % 2:
                systems.reverse()
            results = {}
            for system in systems:
                fields = ours(args, Path(temp), doc, elapsed) if system == "librarian" else peer(args, doc, elapsed, batch[n])
                stats, results[system] = measure(facts, fields)
                scores[system].update(stats)
            a, b = results["librarian"], results["tablextract"]
            paired.update({"both": len(a & b), "librarian": len(a - b), "tablextract": len(b - a), "neither": len(facts) - len(a | b)})
    print(json.dumps({
        "group": args.group, "input_key": LOCK[args.group], "peer": PEER,
        "binary_sha256": sha256(args.binary.read_bytes()).hexdigest(),
        "node": run(["node", "-v"])[0].decode().strip(),
        "elapsed_seconds": elapsed, "paired": paired, **scores,
    }, indent=2))


if __name__ == "__main__":
    main()
