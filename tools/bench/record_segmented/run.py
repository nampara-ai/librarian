"""Replay direct-source inspection study. All inputs and outputs stay in private local work directories."""

import argparse
import json
import re
import subprocess
import time
from hashlib import file_digest
from itertools import combinations
from pathlib import Path

from assess import aggregate, compare, reviewed
from blake3 import blake3
from create import generate, sha
from verify import check_files, verify

HERE = Path(__file__).resolve().parent


def digest(file):
    with file.open("rb") as f:
        return file_digest(f, "sha256").hexdigest()


def checked(ok, message):
    if not ok:
        raise ValueError(message)


def locked():
    data = (HERE / "study.lock").read_bytes()
    study = json.loads(data)
    for file, h in study["files"].items():
        checked(digest(HERE / file) == h, "Experiment code/protocol changed")
    return study, sha(data)


def receipt(folder, corpus, manifest):
    ledger = (folder / "librarian-parse.jsonl").read_text().splitlines()
    rows = [json.loads(v) for v in ledger]
    keys = [r["name"] for r in rows]
    checked(
        len(keys) == len(manifest) and set(keys) == manifest.keys(),
        "Missing or duplicate parse receipt",
    )
    layouts = {}
    for entry in rows:
        k = entry["name"]
        checked(entry["status"] == "parsed", "Unparsed PDF")
        v = entry["result"]
        checked(
            v["attempts"] == 1 and not v.get("note") and not v.get("kept"),
            "Nonfresh parse or warning",
        )
        checked(
            v["pages"] == 1 and v["ocr_pages"] == 0 and v["structure_pages"] == 0,
            "Unexpected model or page count",
        )
        source = corpus / "pdfs" / (k + ".pdf")
        checked(
            Path(entry["source"]) == source and Path(v["source"]) == source,
            "Unexpected source path",
        )
        file = folder / (k + ".layout.json")
        checked(Path(v["json"]) == file, "Unexpected layout path")
        source_hash = blake3(source.read_bytes()).hexdigest()
        checked(v["source_blake3"] == source_hash, "Source digest mismatch")
        layouts[k] = (file, v["layout_blake3"], source_hash)
    return layouts


def execute(binary, pdfium, folder, corpus, truth):
    folder.mkdir(mode=0o700)
    layouts = folder / "layout"
    records = folder / "records"
    records.mkdir()
    command = [binary, "--library", folder / "private"]
    receipts = {}
    parse_seconds = 0.0
    layouts.mkdir()
    for key in sorted(truth["pages"]):
        source = corpus / "pdfs" / (key + ".pdf")
        output = layouts / key
        start = time.monotonic()
        log = subprocess.run(
            [
                *command,
                "parse",
                source,
                "--plain",
                "--furniture",
                "--words",
                "--jobs",
                "1",
                "--create-output",
                "--pdfium",
                pdfium,
                "-o",
                output,
                "--json",
            ],
            capture_output=True,
            check=True,
            timeout=120,
        )
        parse_seconds += time.monotonic() - start
        (folder / (key + ".out.json")).write_bytes(log.stdout)
        (folder / (key + ".err.log")).write_bytes(log.stderr)
        receipts.update(receipt(output, corpus, {key: truth["pages"][key]}))
    results = {}
    evidence = {}
    for k in sorted(receipts):
        f, expected, source = receipts[k]
        raw = f.read_bytes()
        checked(blake3(raw).hexdigest() == expected, "Layout digest mismatch")
        layout = json.loads(raw)
        checked(
            layout["source_blake3"] == source and len(layout["pages"]) == 1,
            "Wrong source or page count",
        )
        stats = layout["document"]["stats"]
        checked(
            stats["unassigned_words"] == 0 and stats["duplicated_words"] == 0,
            "Word accounting failed",
        )
        result = subprocess.run(
            [*command, "records", f, "--expect-layout", expected],
            capture_output=True,
            check=True,
            timeout=60,
        )
        (records / (k + ".json")).write_bytes(result.stdout)
        report = json.loads(result.stdout)
        checked(
            report["layout_blake3"] == expected and report["source_blake3"] == source,
            "Record identity failed",
        )
        spec = truth["pages"][k]
        words = layout["pages"][0]["words"]
        design = truth["designs"][spec["case"]]
        count, states = reviewed(design, words, report["tables"])
        results[k] = (spec["family"], spec["factors"], count, states)
        evidence[k] = [source, expected, sha(result.stdout)]
    packed = json.dumps(evidence, sort_keys=True, separators=(",", ":")).encode()
    (folder / "evidence.json").write_bytes(packed)
    return results, {"parse_seconds": round(parse_seconds, 4), "evidence_sha256": sha(packed)}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--work", required=True, type=Path, help="Fresh directory")
    parser.add_argument(
        "--corpus", type=Path, help="Existing verified corpus. Omit for regeneration."
    )
    parser.add_argument("--pdfium", required=True, type=Path)
    parser.add_argument(
        "--arm", action="append", required=True, help="NAME=/absolute/path/to/librarian"
    )
    args = parser.parse_args()
    study, token = locked()
    work = args.work.resolve()
    work.mkdir(parents=True, mode=0o700)
    if args.corpus:
        corpus = args.corpus.resolve()
    else:
        corpus = work / "corpus"
        generate(corpus)
    truth = check_files(corpus, study["truth"])
    verify(truth)
    binaries = {}
    for arg in args.arm:
        name, exe = arg.split("=", 1)
        checked(
            re.fullmatch(r"[a-z][a-z0-9_]*", name) and name not in binaries,
            "Invalid or repeated arm name",
        )
        binaries[name] = Path(exe).resolve(strict=True)
    checked(len(binaries) >= 2, "Need a paired comparison")
    pdfium = args.pdfium.resolve(strict=True)
    paths = {"_pdfium": pdfium, **binaries}
    hashes = {k: digest(p) for k, p in paths.items()}
    pins = {
        "lock_sha256": token,
        "file_sha256": hashes,
        "order": list(binaries),
        "truth_sha256": study["truth"],
    }
    (work / "pins.json").write_text(json.dumps(pins, indent=2, sort_keys=True) + "\n")
    results = {}
    metrics = {}
    for name, binary in binaries.items():
        print("Running", name, flush=True)
        results[name], details = execute(binary, pdfium, work / name, corpus, truth)
        checked(
            hashes == {k: digest(p) for k, p in paths.items()}, "Executable changed during study"
        )
        checked(locked()[1] == token, "Protocol lock changed during study")
        check_files(corpus, study["truth"])
        metrics[name] = {**details, **aggregate(results[name])}
    pairs = {a + "_to_" + b: compare(results[a], results[b]) for a, b in combinations(binaries, 2)}
    report = {**pins, "arms": metrics, "pairs": pairs}
    (work / "report.json").write_text(json.dumps(report, indent=2, sort_keys=True) + "\n")
    for k, v in metrics.items():
        print(k, dict(v["all"]))
    print(work / "report.json")


if __name__ == "__main__":
    main()
