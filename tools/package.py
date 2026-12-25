#!/usr/bin/env python3
"""Build a relocatable native distribution from an already compiled executable.

Python is a packaging tool only; it is not needed to run Librarian.
"""
import argparse
import hashlib
import json
import os
import shutil
import subprocess
import tarfile
import tempfile
import time
import tomllib
import urllib.error
import urllib.parse
import urllib.request
import zipfile
from pathlib import Path, PurePosixPath

from office_bundle import bundle as office_bundle

ROOT = Path(__file__).resolve().parents[1]
PLATFORMS = {
    "aarch64-apple-darwin": "macos-aarch64",
    "x86_64-apple-darwin": "macos-x86_64",
    "x86_64-pc-windows-msvc": "windows-x86_64",
    "x86_64-unknown-linux-gnu": "linux-x86_64",
}


MINIMUM_SYSTEM = "13.0"
VISION_SOURCE = "apps/librarian-desk/vision-worker.swift"


def compile_swift(source, output, arch):
    subprocess.run(["xcrun", "swiftc", "-swift-version", "5", "-O", "-target",
                    f"{arch}-apple-macosx{MINIMUM_SYSTEM}",
                    str(ROOT / source), "-o", str(output)], check=True)


def package_vision(folder, target):
    arch = {"aarch64-apple-darwin": "arm64", "x86_64-apple-darwin": "x86_64"}[target]
    worker = folder / "librarian-vision"
    compile_swift(VISION_SOURCE, worker, arch)
    archs = subprocess.check_output(["xcrun", "lipo", "-archs", str(worker)], text=True).split()
    if archs != [arch] or not os.access(worker, os.X_OK):
        raise RuntimeError(f"{worker.name} must be executable and built for {arch} alone")
    subprocess.run(["codesign", "--sign", "-", "--timestamp=none", "--force", str(worker)], check=True)
    subprocess.run(["codesign", "--verify", "--strict", str(worker)], check=True)
    return {"path": worker.name, "architectures": archs, "minimum_system": MINIMUM_SYSTEM,
            "signing": "adhoc", "sha256": digest(worker)}


def copy_studio_docs(folder):
    for name in ("PDF_STUDIO.md", "STUDIO_OFFLINE.md", "STUDIO_SESSION.md"):
        shutil.copy2(ROOT / "docs" / name, folder)
    shutil.copy2(ROOT / "crates/librarian-core/data/README.md", folder / "licenses/12dicts-README.md")


def digest(path):
    checksum=hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda:stream.read(1024*1024),b""):
            checksum.update(chunk)
    return checksum.hexdigest()


def download(spec, cache):
    filename = Path(urllib.parse.urlparse(spec["url"]).path).name
    archive = cache / f"{spec['sha256'][:16]}-{filename}"
    if archive.is_file() and digest(archive) == spec["sha256"]:
        return archive
    for attempt in range(3):
        try:
            return download_once(spec, cache, archive)
        except (urllib.error.URLError, TimeoutError, ConnectionError) as error:
            if isinstance(error, urllib.error.HTTPError) and error.code not in (403, 408, 429, 500, 502, 503, 504):
                raise
            if attempt == 2:
                raise
            print(f"Retrying {spec['name']} after download failure: {error}", flush=True)
            time.sleep(2 ** attempt)


def download_once(spec, cache, archive):
    pending = None
    try:
        with tempfile.NamedTemporaryFile(dir=cache, delete=False) as output:
            pending = Path(output.name)
            print(f"Downloading {spec['name']}", flush=True)
            # The URL is a pinned https address from engine-assets.json; the archive is
            # rejected below unless its SHA-256 matches the pinned value.
            with urllib.request.urlopen(spec["url"], timeout=600) as source:  # noqa: S310
                expected_size=source.headers.get("Content-Length")
                shutil.copyfileobj(source, output)
                if expected_size is not None and output.tell()!=int(expected_size):
                    raise ValueError(f"Truncated archive: {spec['name']}")
            output.flush()
            os.fsync(output.fileno())
    except BaseException:
        if pending is not None:
            pending.unlink(missing_ok=True)
        raise
    if digest(pending) != spec["sha256"]:
        pending.unlink()
        raise ValueError(f"Checksum mismatch: {spec['name']}")
    pending.replace(archive)
    return archive


def extract(archive, spec, destination):
    records = []

    def copy(name, source):
        path = PurePosixPath(name.replace("\\", "/"))
        if path.is_absolute() or ".." in path.parts or any(":" in p for p in path.parts):
            raise ValueError(f"Unsafe archive path: {name}")
        target = destination.joinpath(*path.parts)
        target.parent.mkdir(parents=True, exist_ok=True)
        with target.open("xb") as output:
            shutil.copyfileobj(source, output)
        records.append({"path": path.as_posix(), "sha256": digest(target), "bytes": target.stat().st_size})

    # A pin that names members installs only those entries, each at the path given.
    members = spec.get("members") or {}

    def wanted(name):
        if not members:
            return name
        return members.get(name.replace("\\", "/"))

    if spec["archive"] == "file":
        name = Path(urllib.parse.urlparse(spec["url"]).path).name
        with archive.open("rb") as source:
            copy(wanted(name), source)
    elif spec["archive"] == "zip":
        with zipfile.ZipFile(archive) as bundle:
            for entry in bundle.infolist():
                if not entry.is_dir() and (name := wanted(entry.filename)) is not None:
                    with bundle.open(entry) as source:
                        copy(name, source)
    else:
        with tarfile.open(archive, "r:*") as bundle:
            for entry in bundle:
                if entry.isfile() and (name := wanted(entry.name)) is not None:
                    with bundle.extractfile(entry) as source:
                        copy(name, source)
    for part in spec.get("parts", []):
        with download({"name": spec["name"], **part}, archive.parent).open("rb") as source:
            copy(part["path"], source)
    if len(records) < len(members) + len(spec.get("parts", [])):
        raise ValueError(f"{spec['name']} lacks files that its pin names")
    (destination / "manifest.json").write_text(json.dumps({"asset": spec, "files": records}, indent=2), encoding="utf-8")


def rust_licenses(destination, *, target=None):
    command = ["cargo", "metadata", "--format-version", "1", "--locked"]
    if target:
        command.extend(["--filter-platform", target])
    metadata = json.loads(subprocess.check_output(command, cwd=ROOT))
    notices = []
    for package in metadata["packages"]:
        if not package["source"]:
            continue
        notices.append(f"{package['name']} {package['version']} — {package.get('license') or 'see license files'}\n{package.get('repository') or package['source']}\n")
        source = Path(package["manifest_path"]).parent
        for path in sorted(source.iterdir()):
            if path.is_file() and path.name.upper().startswith(("LICENSE", "COPYING", "NOTICE")):
                notices.append(path.read_text(encoding="utf-8", errors="replace"))
        notices.append("\n" + "=" * 72 + "\n")
    destination.write_text("\n".join(notices), encoding="utf-8")


def windows_runtime(folder):
    """Use the build machine's Visual Studio redistributable CRT, never System32."""
    roots = []
    if os.environ.get("VCToolsRedistDir"):
        roots.append(Path(os.environ["VCToolsRedistDir"]))
    vswhere=Path(os.environ.get("ProgramFiles(x86)","C:/Program Files (x86)"))/"Microsoft Visual Studio/Installer/vswhere.exe"
    if vswhere.is_file():
        installation=subprocess.check_output([str(vswhere),"-latest","-products","*","-requires","Microsoft.VisualStudio.Component.VC.Tools.x86.x64","-property","installationPath"],text=True).strip()
        if installation:
            roots.extend(sorted((Path(installation)/"VC/Redist/MSVC").glob("*"),reverse=True))
    candidates=[path for root in roots for path in root.glob("x64/Microsoft.VC*.CRT") if (path/"vcruntime140.dll").is_file()]
    if not candidates:
        raise RuntimeError("Visual Studio redistributable CRT directory is required to package Windows")
    records=[]
    for path in sorted(candidates[0].glob("*.dll")):
        shutil.copy2(path,folder/path.name)
        records.append({"name":path.name,"sha256":digest(path)})
    for path in (folder/"engines/onnxruntime").rglob("onnxruntime_providers_shared.dll"):
        shutil.copy2(path,folder/path.name)
        records.append({"name":path.name,"sha256":digest(path)})
    return records


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("target", nargs="?", choices=PLATFORMS)
    parser.add_argument("--fetch-common", action="store_true", help="Download and verify the shared OCR model archives without building a package")
    parser.add_argument("--binary", type=Path)
    parser.add_argument("--output", type=Path, default=ROOT / "dist")
    parser.add_argument("--check-engines",action="store_true",help="Initialize the packaged native libraries and real OCR sessions before archiving")
    args = parser.parse_args()
    specs = json.loads((ROOT / "crates/librarian-native/src/engine-assets.json").read_text())
    cache = ROOT / ".build-assets"
    models = cache / "models"
    models.mkdir(parents=True, exist_ok=True)
    if args.fetch_common:
        for spec in specs["common"]:
            for item in [spec, *({"name": spec["name"], **part} for part in spec.get("parts", []))]:
                print(download(item, models))
        return
    if args.target is None:
        parser.error("target is required unless --fetch-common is specified")
    executable = "librarian.exe" if "windows" in args.target else "librarian"
    binary = args.binary or ROOT / "target" / args.target / "release" / executable
    if not binary.is_file():
        raise SystemExit(f"Build the release executable first: {binary}")
    assets = specs["platforms"][PLATFORMS[args.target]] + specs["common"]
    args.output.mkdir(parents=True, exist_ok=True)
    name = f"librarian-{args.target}"
    with tempfile.TemporaryDirectory(dir=args.output) as staging:
        folder = Path(staging) / name
        folder.mkdir()
        shutil.copy2(binary, folder / executable)
        (folder / executable).chmod(0o755)
        for spec in assets:
            target = folder / "engines" / spec["folder"]
            target.mkdir(parents=True)
            try:
                extract(download(spec, models if spec in specs["common"] else cache), spec, target)
            except Exception as error:
                raise RuntimeError(f"Cannot package {spec['name']}: {error}") from error
        runtime=windows_runtime(folder) if "windows" in args.target else []
        office = office_bundle(args.target)
        shutil.copytree(office, folder / "engines" / "office", symlinks=True)
        for source, target in [("LICENSE", "LICENSE"), ("NOTICE", "NOTICE"), ("docs/RUST_FOUNDATION.md", "README.md"), ("docs/PARSING_FOUNDATION.md", "PARSING_FOUNDATION.md"), ("docs/THIRD_PARTY.md", "THIRD_PARTY.md")]:
            shutil.copy2(ROOT / source, folder / target)
        rust_licenses(folder / "RUST-LICENSES.txt")
        shutil.copytree(ROOT / "docs/licenses", folder / "licenses")
        shutil.copytree(ROOT / "crates/librarian-core/prompts", folder / "prompts")
        shutil.copy2(ROOT / "crates/librarian-native/resources/NotoSans-LICENSE.txt",folder / "licenses/NotoSans-LICENSE.txt")
        shutil.copy2(ROOT / "Cargo.lock", folder / "Cargo.lock")
        copy_studio_docs(folder)
        build = {
            "target": args.target,
            "version": tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))["workspace"]["package"]["version"],
            "git": subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip(),
            "rust": subprocess.check_output(["rustc", "--version"], text=True).strip(),
            "binary_sha256": digest(folder / executable),
            "engines": assets,
            "office": json.loads((office / "librarian-office.json").read_text()),
            "windows_runtime": runtime,
        }
        if args.target.endswith("-apple-darwin"):
            build["vision"] = package_vision(folder, args.target)
        (folder / "build.json").write_text(json.dumps(build, indent=2), encoding="utf-8")
        if args.check_engines:
            subprocess.run([str(folder/executable),"--library",str(Path(staging)/"engine-check"),"doctor","--load-engines"],check=True,stdout=subprocess.DEVNULL)
            print("Initialized bundled PDFium and both OCR model sessions",flush=True)
            from check_layout import check
            check(folder / executable)
        archive_format = "zip" if "windows" in args.target else "gztar"
        archive = Path(shutil.make_archive(str(args.output / name), archive_format, staging, name))
        archive.with_suffix(archive.suffix + ".sha256").write_text(f"{digest(archive)}  {archive.name}\n")
        print(archive)


if __name__ == "__main__":
    main()
