"""Run the SoMark diagnostic once, keeping reports and predictions private."""
import argparse
import json
import os
import subprocess
import sys
import tempfile
import time
from pathlib import Path

sys.dont_write_bytecode = True


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--repo", type=Path, default=Path("."))
    ap.add_argument("--sample", type=Path, default=Path("sample"))
    ap.add_argument("--binary", type=Path, required=True)
    ap.add_argument("--library", type=Path, required=True)
    ap.add_argument("--pdfium", type=Path)
    ap.add_argument("--out", type=Path, required=True)
    ap.add_argument("--mode", default="structure")
    ap.add_argument("--jobs", type=int, choices=range(1, 5), default=4)
    ap.add_argument("--timeout", type=int, default=1800)
    args = ap.parse_args()
    sys.path.insert(0, str(args.repo.resolve() / "tools/bench/comparison"))
    import score_somark
    import trial_parsebench as trial
    if args.mode not in trial.PROFILES:
        ap.error("Unknown parser profile")
    os.umask(0o077)
    run = args.out.resolve()
    binary = args.binary.resolve()
    library = args.library.resolve()
    pdfium = (args.pdfium or (library / "engines/pdfium/lib/libpdfium.so")).resolve()
    assets = trial.verify_assets(args, library, pdfium)
    manifest = (args.sample / "manifest.json").read_bytes()
    if score_somark.sha(manifest) != score_somark.MANIFEST:
        raise ValueError("Sample manifest changed")
    doc = json.loads(manifest)
    run.mkdir(exist_ok=False, parents=True)
    hidden = run / "no-tools"
    hidden.mkdir()
    with tempfile.TemporaryDirectory(dir=run) as temp:
        incoming, outgoing = Path(temp) / "incoming", Path(temp) / "output"
        incoming.mkdir()
        pdfs = []
        for row in doc["records"]:
            name = row["key"] + ".pdf"
            if trial.stage(args.sample / "pdfs" / name, incoming / name).hex() != row["pdf_sha256"]:
                raise ValueError("Input PDF changed")
            pdfs.append(incoming / name)
        flags = ["--create-output", "--words", "--furniture", "--json", "--jobs", str(args.jobs),
                 "--link-labels", *trial.PROFILES[args.mode]]
        cmd = [binary, "--library", library, "parse", incoming, "-o", outgoing, "--pdfium", pdfium, *flags]
        binary_digest = trial.digest(binary)
        start = time.monotonic()
        result = subprocess.run(cmd, capture_output=True, timeout=args.timeout,
                                env={**os.environ, "PATH": str(hidden)})
        elapsed = time.monotonic() - start
        try:
            status = trial.checked_rows(result, incoming, pdfs)
            md_sha = trial.md_fingerprint(outgoing, pdfs)
            if any(row["pages"] != 1 for row in status):
                raise ValueError("Expected one page per result")
            if trial.digest(binary) != binary_digest:
                raise ValueError("Executable changed during run")
        except (ValueError, TypeError, KeyError, OSError):
            trial.private_diagnostics(run, result)
            raise
        (run / "md").mkdir()
        for path in outgoing.glob("*.md"):
            path.rename(run / "md" / path.name)
    receipt = dict(mode=args.mode, flags=flags, jobs=args.jobs, elapsed_s=elapsed,
                   logical_cpus=sorted(os.sched_getaffinity(0)), binary_sha256=binary_digest,
                   verified_assets=assets, markdown_sha256=md_sha, tesseract="hidden",
                   retried_files=sum(row["attempts"] > 1 for row in status))
    for key in ["pages", "ocr_pages", "structure_pages", "words"]:
        receipt[key] = sum(row[key] for row in status)
    scored = subprocess.check_output([sys.executable, "-B", score_somark.__file__,
                                      "--repo", args.repo, "--sample", args.sample,
                                      "--after", run / "md"])
    report = json.loads(scored)
    if report["after"]["markdown_sha256"] != md_sha:
        raise ValueError("Markdown changed before scoring")
    report["receipt"] = receipt
    trial.write_new(run / "report.json", report)
    print(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()
