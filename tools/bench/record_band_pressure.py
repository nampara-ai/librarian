"""Optional native ledger rule-density stress test. Runs on POSIX.

Point DEV to a fresh parsed 'dev' group from record_band_transfer.py.
Use two built CLIs and a new private work directory outside the repository.
This clones a native layout in memory. Timing starts after fixture generation.
"""

import argparse
import copy
import json
import random
import resource
import subprocess
import time
from hashlib import sha256
from pathlib import Path
from statistics import median

from blake3 import blake3
from record_band_transfer import LOCK

LIMIT = "Band checks exceed the page scan budget"
SEED = "intact-0"


def seed(dev):
    facts = (dev / "truth.json").read_bytes()
    if sha256(facts).hexdigest() != LOCK["dev"]:
        raise ValueError("Unexpected answer digest")
    expected = json.loads(facts)[SEED]["source"]
    folder = dev / "layouts"
    events = map(json.loads, (folder / "librarian-parse.jsonl").read_text().splitlines())
    (event,) = (e for e in events if e["name"] == SEED)
    receipt = event["result"]
    raw = (folder / f"{SEED}.layout.json").read_bytes()
    source = json.loads(raw)
    if (
        event["status"] != "parsed"
        or receipt["attempts"] != 1
        or receipt.get("note")
        or receipt.get("already_parsed")
        or blake3(raw).hexdigest() != receipt["layout_blake3"]
        or blake3((dev / "pdfs" / f"{SEED}.pdf").read_bytes()).hexdigest() != expected
        or source["source_blake3"] != expected
    ):
        raise ValueError("Unexpected seed")
    return source


def generate(source, copies, orientation, total):
    doc = copy.deepcopy(source["document"])
    page = copy.deepcopy(source["pages"][0])
    elements, rules, words = doc["elements"], page["rules"], page["words"]
    doc["elements"], page["rules"], page["words"] = [], [], []
    width = 640 * copies
    for i in range(copies):
        dx, start = 640 * i, len(page["words"])
        for word in copy.deepcopy(words):
            word["bbox"]["x"] += dx
            page["words"].append(word)
        for rule in copy.deepcopy(rules):
            rule["x"] += dx
            page["rules"].append(rule)
        for e in copy.deepcopy(elements):
            e["order"] = len(doc["elements"])
            e["id"] = f"{e['id']}-{i}"
            for obj in (e, *e.get("cells", [])):
                obj["bbox"]["x"] += dx
                if "words" in obj:
                    obj["words"] = [start + v for v in obj["words"]]
            doc["elements"].append(e)
    summary, stats = doc["pages"][0], doc["stats"]
    summary["words"] = stats["words"] = len(page["words"])
    stats["elements"] = len(doc["elements"])
    for key in ("chars_in", "chars_out"):
        stats[key] *= copies
    for role in stats["roles"]:
        stats["roles"][role] *= copies
    n = total - summary["words"] - len(page["rules"])
    vertical = orientation == "vertical"
    for k in range(n):
        rule = (
            dict(x=width + 900 + k, y=0, w=0, h=800)
            if vertical
            else dict(x=0, y=900 + k, w=width, h=0)
        )
        page["rules"].append(rule)
    random.Random(97968).shuffle(page["rules"])  # noqa: S311 - deterministic control
    page["width"] = summary["width"] = width + (n + 1000 if vertical else 0)
    page["height"] = summary["height"] = 800 if vertical else n + 1000
    # The synthetic source is a recipe. It does not represent the input PDF.
    key = json.dumps([source["source_blake3"], copies, orientation, total]).encode()
    payload = dict(source_blake3=blake3(key).hexdigest(), document=doc, pages=[page])
    return json.dumps(payload, sort_keys=True, separators=(",", ":")).encode()


def cpu():
    t = resource.getrusage(resource.RUSAGE_CHILDREN)
    return t.ru_utime + t.ru_stime


def time_pair(pair, path, copies, total, repeats):
    digest = blake3(path.read_bytes()).hexdigest()
    over = copies * total > 8_000_000
    times = {"before": [], "after": []}
    reference = None
    for i in range(repeats):
        order = list(zip(times, pair, strict=True))
        for name, app in reversed(order) if i % 2 else order:
            args = [app, "records", path, "--expect-layout", digest, "--check-bands"]
            c, t = cpu(), time.monotonic()
            res = subprocess.run(args, capture_output=True, timeout=120)  # noqa: S603
            times[name].append(((cpu() - c) * 1000, (time.monotonic() - t) * 1000))
            if over:
                if (
                    res.returncode != 1
                    or res.stdout
                    or res.stderr.decode().strip() != "error: " + LIMIT
                ):
                    raise ValueError("Expected a clean scan-budget rejection")
                continue
            if res.returncode:
                raise ValueError(f"Reader failed with status {res.returncode}")
            report = json.loads(res.stdout)
            count = sum(len(t.get("band", {}).get("links", [])) for t in report["tables"])
            if report["layout_blake3"] != digest or count != 13 * copies:
                raise ValueError("Wrong digest or link count")
            if reference is None:
                reference = report
            if reference != report:
                raise ValueError("Full reports differ")

    result = dict(layout=digest, charge=copies * total, rejected=over)
    for name, samples in times.items():
        measured = {}
        for key, values in zip(("cpu", "wall"), zip(*samples, strict=True), strict=True):
            measured[key + "_median_ms"] = round(median(values), 3)
            measured[key + "_peak_ms"] = round(max(values), 3)
        result[name] = measured
    return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("dev", type=Path)
    parser.add_argument("work", type=Path)
    parser.add_argument("pair", type=Path, nargs=2)
    parser.add_argument("--repeats", type=int, default=3)
    args = parser.parse_args()
    if args.repeats < 1:
        parser.error("At least one repeat required")
    source = seed(args.dev)
    args.work.mkdir(parents=True, exist_ok=False)
    for copies, kind, total in [
        (1, "horizontal", 100000),
        (8, "horizontal", 100000),
        (80, "horizontal", 100000),
        (80, "vertical", 100000),
        (80, "horizontal", 100001),
    ]:
        path = args.work / f"{copies}-{kind}-{total}.layout.json"
        path.write_bytes(generate(source, copies, kind, total))
        report = time_pair(args.pair, path, copies, total, args.repeats)
        print(json.dumps(dict(copies=copies, kind=kind, **report), sort_keys=True), flush=True)
