"""Whole-filing projection cross-check on the locked samples, Linux.

Use the pinned excerpt layouts and the directory containing the annual filings
under --fresh. Run once with --parse and --pdfium in a private work directory.
Run again with --reader against the same work directory. Pin the worker command
with taskset. Requires Python 3.12, blake3 and the SEC benchmark scripts.
"""

import argparse
import json
import os
import shutil
import subprocess
import sys
from collections import Counter, defaultdict
from hashlib import sha256
from pathlib import Path

import record_external as primary
import record_external_archive as archive
import record_external_fresh as fresh
import record_external_retro as retro
import record_external_scale as scale
from blake3 import blake3


def digest(path):
    return sha256(path.read_bytes()).hexdigest()


def measure(command, output):
    # Use a fresh minimal Python helper so the scoring process's resident
    # memory does not set a high-water floor for wait4.
    timer = """
import os, resource, sys, time, json
resource.setrlimit(resource.RLIMIT_CORE, (0,0))
action = [(os.POSIX_SPAWN_OPEN, 1, sys.argv[1], os.O_WRONLY|os.O_CREAT|os.O_TRUNC, 0o600)]
start = time.perf_counter()
pid = os.posix_spawn(sys.argv[2], sys.argv[2:], os.environ, file_actions=action)
_, code, u = os.wait4(pid, 0)
print(json.dumps({"wall":time.perf_counter()-start,"status":os.waitstatus_to_exitcode(code),
                  "cpu":u.ru_utime+u.ru_stime,"max_rss_kib":u.ru_maxrss}))
"""
    result = subprocess.run(  # noqa: S603 - user-supplied trusted executables
        [sys.executable, "-S", "-c", timer, output, *command],
        capture_output=True,
        check=True,
        timeout=180,
    )
    return json.loads(result.stdout)


def parse(args):
    folder = args.work / "input"
    folder.mkdir(parents=True)
    size = 0
    for key in primary.GROUPS[args.group]:
        path = folder / (key + ".html")
        shutil.copyfile(args.fresh / path.name, path)
        if digest(path) != primary.INPUTS[key][1]:
            raise ValueError("Changed annual report")
        size += path.stat().st_size
    binary = args.parse.resolve()
    expected = digest(binary)
    perf = measure(
        [
            binary,
            "--library",
            args.work / "private",
            "parse",
            folder,
            "-o",
            args.work / "raw",
            "--pdfium",
            args.pdfium.resolve(),
            "--create-output",
            "--words",
            "--furniture",
            "--link-labels",
            "--jobs",
            "4",
            "--json",
        ],
        args.work / "parse.log",
    )
    if digest(binary) != expected:
        raise ValueError("Changed parser")
    print(json.dumps({"binary": expected, "source_bytes": size, **perf}))
    if perf["status"] != 0:
        raise ValueError("Full parse failed")


def receipts(folder, names):
    path = folder / "raw/librarian-parse.jsonl"
    events = [json.loads(line) for line in path.read_text().splitlines()]
    if sorted(event["name"] for event in events) != sorted(names):
        raise ValueError("Unexpected, missing or duplicate parse receipt")
    result = {}
    for event in events:
        key = event["name"]
        if event["status"] != "parsed":
            raise ValueError("Unparsed input")
        status = event["result"]
        if status.get("note") or status.get("already_parsed") or status["attempts"] != 1:
            raise ValueError("Degraded, cached or repeated parse")
        data = (folder / "input" / (key + ".html")).read_bytes()
        raw = (folder / "raw" / (key + ".layout.json")).read_bytes()
        if status["source_blake3"] != blake3(data).hexdigest():
            raise ValueError("Changed source")
        if status["layout_blake3"] != blake3(raw).hexdigest():
            raise ValueError("Changed layout")
        if json.loads(raw)["source_blake3"] != status["source_blake3"]:
            raise ValueError("Unexpected source in layout")
        result[key] = status
    return result


def tables(path):
    return [
        t for t in json.loads(path.read_bytes())["document"]["elements"] if t["role"] == "table"
    ]


def stamp(cells):
    return sha256(json.dumps(cells, sort_keys=True, separators=(",", ":")).encode()).digest()


def audit(args):
    binary = args.reader.resolve()
    pinned = digest(binary)
    work, region = args.work, args.fresh / args.group
    keys = primary.GROUPS[args.group]
    truth = primary.checked(region, args.group)
    receipts(region, truth)
    events = receipts(work, keys)
    counts, scores, times = Counter(), Counter(), []
    full_digest = sha256()
    pending = work / f"projection-{os.getpid()}.json"
    for ticker in keys:
        source = work / "input" / (ticker + ".html")
        if digest(source) != primary.INPUTS[ticker][1]:
            raise ValueError("Unrecognized annual filing")
        event = events[ticker]
        counts["review_documents"] += bool(event["routing"].get("review"))
        layout = work / "raw" / (ticker + ".layout.json")
        report = measure(
            [binary, "records", layout, "--expect-layout", event["layout_blake3"]], pending
        )
        if report["status"] != 0:
            raise ValueError("Records projection failed")
        times.append(report)
        projection = json.loads(pending.read_bytes())
        pending.unlink()
        if any(projection[k] != event[k] for k in ("source_blake3", "layout_blake3")):
            raise ValueError("Unverified projection")
        by_cells = defaultdict(list)
        for element, table in zip(tables(layout), projection["tables"], strict=True):
            flat = [c for row in table["records"] for c in row["cells"]]
            if element["cells"] != flat or table["element"] != element["id"]:
                raise ValueError("Records lost, changed or reordered physical evidence")
            key = stamp(flat)
            full_digest.update(key)
            by_cells[key].append(table)
            counts["physical_tables"] += 1
            counts["physical_cells"] += len(flat)
        # Never choose between repeated tables using their values or order.
        # Ambiguity on either side costs all affected fields in this audit.
        regions = {}
        seen = Counter()
        ids = []
        order = {t["element"]: i for i, t in enumerate(projection["tables"])}
        if len(order) != len(projection["tables"]):
            raise ValueError("Duplicate table identity")
        for name in sorted(truth):
            if name.rstrip("0123456789") != ticker:
                continue
            (excerpt,) = tables(region / "raw" / (name + ".layout.json"))
            cells = excerpt["cells"]
            key = stamp(cells)
            seen[key] += 1
            regions[name] = (key, cells)
        for name, (key, cells) in regions.items():
            candidates = by_cells.get(key, [])
            counts["eligible"] += 1
            counts["expected_cells"] += len(cells)
            counts["missing"] += int(len(candidates) == 0)
            counts["duplicate_matches"] += max(0, len(candidates) - 1)
            counts["reference_collisions"] += int(seen[key] > 1)
            if seen[key] > 1:
                candidates = []
            if len(candidates) != 1:
                counts["uncertain_fields"] += len(truth[name])
            if len(candidates) == 1:
                flat = [c for row in candidates[0]["records"] for c in row["cells"]]
                if flat != cells:
                    raise ValueError("Unequal cells at matched digest")
                counts["matched"] += 1
                counts["matched_cells"] += len(cells)
                ids.append(order[candidates[0]["element"]])
            scores.update(primary.compare(candidates, truth[name]))
        counts["eligible_documents"] += bool(seen)
        counts["out_of_order"] += ids != sorted(ids)
    counts["documents"] = len(keys)
    if counts["eligible"] != len(truth) or scores["facts"] != sum(map(len, truth.values())):
        raise ValueError("Missing reference")
    # Failure-path exercise. The shim exits on error. Measure its behavior
    # separately from the production CLI's user-facing error handling.
    sample = work / "raw" / (keys[0] + ".layout.json")
    short = work / f"partial-{os.getpid()}.layout.json"
    short.write_bytes(sample.read_bytes()[:2048])
    failures = {}
    for mode, path, expected in [
        ("wrong_digest", sample, "0" * 64),
        ("truncated", short, blake3(short.read_bytes()).hexdigest()),
    ]:
        result = measure([binary, "records", path, "--expect-layout", expected], pending)
        failures[mode] = {"status": result["status"], "stdout_bytes": pending.stat().st_size}
        if result["status"] == 0 or pending.stat().st_size != 0:
            raise ValueError("Unexpected acceptance or partial result")
        pending.unlink()
    short.unlink()
    if digest(binary) != pinned:
        raise ValueError("Reader changed")
    print(
        json.dumps(
            {
                "reader": pinned,
                "cells_sha256": full_digest.hexdigest(),
                "counts": counts,
                "scores": scores,
                "failure_tests": failures,
                "total_wall": sum(t["wall"] for t in times),
                "total_cpu": sum(t["cpu"] for t in times),
                "max_rss_kib": max(t["max_rss_kib"] for t in times),
            },
            indent=2,
        )
    )


def main():
    os.umask(0o077)
    parser = argparse.ArgumentParser(description=__doc__)
    sources = {g:s for s in (fresh, scale, retro, archive) for g in s.GROUPS}
    parser.add_argument("--group",choices=sources, default="fir")
    parser.add_argument("work", type=Path)
    parser.add_argument("--fresh", required=True, type=Path)
    parser.add_argument("--pdfium", type=Path)
    command = parser.add_mutually_exclusive_group(required=True)
    command.add_argument("--parse", type=Path)
    command.add_argument("--reader", type=Path)
    args = parser.parse_args()
    args.work = args.work.resolve()
    sources[args.group].register()
    if args.parse:
        if not args.pdfium:
            parser.error("Must supply --pdfium with --parse")
        parse(args)
    else:
        audit(args)


if __name__ == "__main__":
    main()
