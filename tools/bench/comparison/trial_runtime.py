"""Offline engine verification and process settings for the two CPU trials."""

import hashlib
import json
import os
import platform
import re
import tarfile
import zipfile
from pathlib import Path

SUITE = "review/evidence/06-finish-line/checks"
THREADS = {
    "OPENBLAS_NUM_THREADS": "1",
    "OMP_NUM_THREADS": "1",
    "OMP_THREAD_LIMIT": "1",
    "MKL_NUM_THREADS": "1",
}
if platform.system() == "Darwin":
    THREADS["VECLIB_MAXIMUM_THREADS"] = "1"

# Frozen from crates/librarian-native/src/engine-assets.json, macos-aarch64.
# Archive hashes and installed library hashes are different pieces of evidence.
MAC_PDFIUM = "./pdfium/lib/libpdfium.dylib"
MAC_ONNX = "./onnxruntime/lib/libonnxruntime.1.22.0.dylib"
LINUX_PDFIUM = "./pdfium/lib/libpdfium.so"
ARCHIVES = {
    MAC_PDFIUM: {
        "name": "PDFium 8066",
        "archive_sha256": "336219e80580b93c6523f44db7dc1de59cc497b13a7390ddac84223f68ca162b",
        "member": "lib/libpdfium.dylib",
    },
    MAC_ONNX: {
        "name": "ONNX Runtime 1.22.0 CPU",
        "archive_sha256": "d571e63a2329baacb713f441e65ad75284de354db6e1ac435fe4bebbb417986a",
        "member": "runtimes/osx-arm64/native/libonnxruntime.dylib",
    },
}
OCR_FOLDERS = (
    "det",
    "rec",
    "rec-quick",
    "rec-cyrillic",
    "rec-arabic",
    "rec-devanagari",
    "rec-korean",
    "rec-thai",
    "rec-tamil",
    "rec-telugu",
    "rec-greek",
)
TABLE_FOLDERS = ("layout", "table-boxes", "table-decoder", "table-encoder")


def add_archive_options(parser):
    parser.add_argument(
        "--pdfium-archive",
        type=Path,
        help="Apple silicon parsing requires the original PDFium 8066 pdfium-mac-arm64.tgz",
    )
    parser.add_argument(
        "--onnxruntime-archive",
        type=Path,
        help="Apple silicon OCR requires the original microsoft.ml.onnxruntime.1.22.0.nupkg",
    )


def affinity(limit=None):
    """Keep Linux CPU IDs. A machine's CPU count cannot identify its affinity mask."""
    if platform.system() != "Linux" or not hasattr(os, "sched_getaffinity"):
        return None
    allowed = sorted(os.sched_getaffinity(0))
    if limit is not None and hasattr(os, "sched_setaffinity"):
        os.sched_setaffinity(0, allowed[:limit])
        return sorted(os.sched_getaffinity(0))
    return allowed


def parser_env(home, empty_path):
    # Do not pass credentials, loader overrides or a fallback OCR tool to the CLI.
    return dict(
        THREADS,
        HOME=str(home),
        TMPDIR=str(home),
        PATH=str(empty_path),
        HF_HUB_OFFLINE="1",
        LLAMACLOUD_BENCH_LLM_NORMALIZATION="off",
    )


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def archive_member(path, library):
    """Hash the exact member through the same handle as the verified distribution."""
    pin = ARCHIVES[library]
    if path is None or not path.is_file():
        option = "--pdfium-archive" if library == MAC_PDFIUM else "--onnxruntime-archive"
        raise ValueError(f"Apple silicon parsing requires {option}")
    with path.open("rb") as raw:
        if hashlib.file_digest(raw, "sha256").hexdigest() != pin["archive_sha256"]:
            raise ValueError(f"Unexpected distribution archive for {library}")
        raw.seek(0)
        if library == MAC_PDFIUM:
            with tarfile.open(fileobj=raw, mode="r:gz") as archive:
                # The PDFium archive can prefix its names with ./.
                entries = [e for e in archive if e.name in (pin["member"], "./" + pin["member"])]
                if len(entries) != 1 or not entries[0].isfile():
                    raise ValueError("Expected one regular PDFium library")
                with archive.extractfile(entries[0]) as member:
                    return hashlib.file_digest(member, "sha256").hexdigest()
        with zipfile.ZipFile(raw) as archive:
            if archive.namelist().count(pin["member"]) != 1:
                raise ValueError("Expected one Apple silicon ONNX Runtime library")
            with archive.open(pin["member"]) as member:
                return hashlib.file_digest(member, "sha256").hexdigest()


def managed_file(root, rel):
    path = root / rel
    if not path.is_file() or path.resolve(strict=True) != path:
        raise ValueError(f"Expected a regular engine file without redirects at {rel}")
    return path


def check_manifest(root, rel, expected):
    # assets::locate selects the first matching basename, or falls back to bundled
    # engines if the workspace manifest is absent. Require an unambiguous match.
    folder, *parts = Path(rel).parts
    manifest = json.loads(managed_file(root, f"{folder}/manifest.json").read_bytes())
    asset = manifest["asset"]
    if asset["folder"] != folder:
        raise ValueError(f"Wrong managed engine folder for {rel}")
    path = Path(*parts)
    if folder == "onnxruntime":
        if asset["sha256"] != ARCHIVES[MAC_ONNX]["archive_sha256"]:
            raise ValueError("Unexpected managed ONNX Runtime distribution")
    elif path.name in ("inference.onnx", "model.onnx", "model.gguf"):
        if asset["sha256"] != expected:
            raise ValueError(f"Unexpected managed model version at {rel}")
    matches = [entry for entry in manifest["files"] if Path(entry["path"]).name == path.name]
    if len(matches) != 1 or Path(matches[0]["path"]) != path or matches[0]["sha256"] != expected:
        raise ValueError(f"Engine manifest does not select the reviewed file at {rel}")


def reviewed_engines(repo, *, mac, ocr):
    if mac and not ocr:
        return {}
    prefixes = ("./det/", "./rec/", "./rec-")
    if not mac:
        prefixes += ("./onnxruntime/",)
    verify_files(
        repo,
        {
            SUITE
            + "/engines.sha256": "43c3ab120250551204ab723a45b017013cfded4fa4244d4332e3dd269be7981d"
        },
    )
    pins = {}
    for line in (repo / SUITE / "engines.sha256").read_text().splitlines():
        value, rel = line.split(maxsplit=1)
        include = ocr and rel.startswith(prefixes)
        if not mac and rel == LINUX_PDFIUM:
            include = True
        if not include or rel.endswith(("manifest.json", ".txt", "LICENSE")):
            continue
        if rel in pins or ".." in Path(rel).parts:
            raise ValueError(f"Duplicate or unsafe engine pin at {rel}")
        pins[rel] = value
    required = set()
    if ocr:
        required.update(
            f"./{folder}/inference.{ext}" for folder in OCR_FOLDERS for ext in ("onnx", "yml")
        )
        if not mac:
            required.update(
                (
                    "./onnxruntime/lib/libonnxruntime.so.1.22.0",
                    "./onnxruntime/lib/libonnxruntime_providers_shared.so",
                )
            )
    if not mac:
        required.add(LINUX_PDFIUM)
    if pins.keys() != required:
        raise ValueError("Expected the complete reviewed runtime, OCR models and settings")
    return pins


def verify_assets(args, library, pdfium, *, ocr, structure, careful=False):
    """Use the v1 OCR and table pins on both platforms. Only runtime libraries vary."""
    mac = platform.system() == "Darwin"
    if mac and platform.machine() not in ("arm64", "aarch64"):
        raise ValueError("Use a native Apple silicon Python for Mac trials")
    if not mac and (platform.system() != "Linux" or platform.machine() != "x86_64"):
        raise ValueError("These engine receipts cover Apple silicon and Linux x86-64")
    root = library / "engines"
    pins = reviewed_engines(args.repo, mac=mac, ocr=ocr)
    if mac:
        if pdfium != root / MAC_PDFIUM:
            raise ValueError(f"Use --pdfium from the workspace engines/{Path(MAC_PDFIUM)}")
        pins[MAC_PDFIUM] = archive_member(getattr(args, "pdfium_archive", None), MAC_PDFIUM)
        if ocr:
            pins[MAC_ONNX] = archive_member(getattr(args, "onnxruntime_archive", None), MAC_ONNX)
    if structure:
        path = args.repo / "review/teacher-trial/pb/combined-structure-table-receipt.json"
        verify_files(
            args.repo,
            {
                path.relative_to(
                    args.repo
                ): "644ac9350453119d4b474fbaa9c61d62740cc62403cc24ebb6a322535311a676"
            },
        )
        reviewed = json.loads(path.read_bytes())["verified_assets"]
        for folder in TABLE_FOLDERS:
            rel = folder + "/model.onnx"
            pins[rel] = reviewed[rel]
    if careful:
        pins["vision/model.gguf"] = (
            "660a8931ba33c8a604076f69b8785b36eadcdb1cc90004e9f89bf67615a0456d"
        )
        pins["vision/projector.gguf"] = (
            "23f0d5dba9b7ef73f760e6870826e72d265a8938fdb975ed3b751853f496ac06"
        )
    for rel, expected in pins.items():
        if not isinstance(expected, str) or not re.fullmatch("[a-f0-9]{64}", expected):
            raise ValueError(f"Invalid SHA-256 pin at {rel}")
        # The CLI receives --pdfium explicitly. Every other selection must
        # go through the managed manifest, never a bundled fallback.
        if rel in (MAC_PDFIUM, LINUX_PDFIUM):
            path = pdfium
        else:
            path = managed_file(root, rel)
            check_manifest(root, rel, expected)
        if digest(path) != expected:
            raise ValueError(f"Engine asset differs from review at {rel}")
    return pins


def checked_rows(result, incoming, pages):
    if result.returncode:
        raise ValueError(f"Parser exited with status {result.returncode}")
    rows = [json.loads(line) for line in result.stdout.splitlines() if line.strip()]
    sources = {incoming / page.name for page in pages}
    if len(rows) != len(pages) or {Path(row["source"]) for row in rows} != sources:
        raise ValueError("Parser reports differ from staged input set")
    if any(
        "error" in r
        or r["note"] is not None
        or r["already_parsed"] is not False
        or type(r["attempts"]) is not int
        or r["attempts"] < 1
        or r["pages"] < 1
        or r.get("model_calls", 0) != 0
        for r in rows
    ):
        raise ValueError("Parser reported a failed, degraded or reused result")
    return rows


def verify_files(repo, expected):
    """Pin evaluator adapters before adding the frozen checkout to a run."""
    for relative, sha in expected.items():
        if digest(repo / relative) != sha:
            raise ValueError(f"Use the frozen 5e01991 reference checkout for {relative}")
