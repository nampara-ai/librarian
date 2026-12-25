import argparse
import datetime
import hashlib
import json
import os
import platform
import plistlib
import re
import shutil
import subprocess
import tempfile
import tomllib
from pathlib import Path, PurePosixPath

from office_bundle import BUNDLE_REVISION, SPECS, VERSION
from package import (
    MINIMUM_SYSTEM,
    PLATFORMS,
    ROOT,
    VISION_SOURCE,
    compile_swift,
    copy_studio_docs,
    digest,
    rust_licenses,
)

DEFAULT_NAME = "Librarian"
DEFAULT_IDENTIFIER = "com.nampara.librarian.desk"
LEGACY_IDENTIFIER = "ai.nampara.librarian"
ENGINES = ["pdfium", "onnxruntime", "det", "rec"]
TARGETS = {"arm64": "aarch64-apple-darwin", "x86_64": "x86_64-apple-darwin"}
CPU = {0x01000007: "x86_64", 0x0100000C: "arm64"}


class Refused(Exception):
    pass


def macho_archs(path):
    if path.is_symlink() or not path.is_file():
        return None
    with path.open("rb") as stream:
        header = stream.read(8)
        if len(header) < 8:
            return None
        magic = int.from_bytes(header[:4], "big")
        if magic in (0xCFFAEDFE, 0xCEFAEDFE):
            return [CPU.get(int.from_bytes(header[4:8], "little"), "unknown")]
        if magic in (0xFEEDFACF, 0xFEEDFACE):
            return [CPU.get(int.from_bytes(header[4:8], "big"), "unknown")]
        if magic in (0xCAFEBABE, 0xCAFEBABF):
            count = int.from_bytes(header[4:8], "big")
            size = 20 if magic == 0xCAFEBABE else 32
            if not 0 < count < 32:
                return None
            table = stream.read(count * size)
            if len(table) < count * size:
                return None
            return [CPU.get(int.from_bytes(table[i * size:i * size + 4], "big"), "unknown") for i in range(count)]
    return None


def entries(root):
    found = []
    for base, folders, files in os.walk(root):
        found.extend(Path(base) / name for name in folders if (Path(base) / name).is_symlink())
        found.extend(Path(base) / name for name in files)
    return sorted(found, key=lambda path: path.relative_to(root).as_posix())


def tree_digest(root):
    checksum = hashlib.sha256()
    paths = entries(root)
    for path in paths:
        value = "link:" + os.readlink(path) if path.is_symlink() else digest(path)
        checksum.update(f"{path.relative_to(root).as_posix()}\0{value}\n".encode())
    return {"tree_sha256": checksum.hexdigest(), "entries": len(paths)}


def pins(target):
    specs = json.loads((ROOT / "crates/librarian-native/src/engine-assets.json").read_text(encoding="utf-8"))
    return {spec["folder"]: spec for spec in specs["platforms"][PLATFORMS[target]] + specs["common"]}


def verify_engine(folder, spec):
    manifest_path = folder / "manifest.json"
    if folder.is_symlink() or manifest_path.is_symlink() or not manifest_path.is_file():
        raise Refused(f"{folder} is not an installed engine folder with a manifest")
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    installed = manifest.get("asset", {}).get("sha256")
    if installed != spec["sha256"] and installed not in spec.get("replaces", []) + spec.get("upgrades", []):
        raise Refused(f"The {folder.name} engine is not from this checkout's pinned archive")
    listed = set()
    for entry in manifest.get("files", []):
        relative = PurePosixPath(entry["path"])
        if relative.is_absolute() or ".." in relative.parts or relative.as_posix() in listed:
            raise Refused(f"The {folder.name} manifest has an unsafe or repeated path: {relative}")
        path = folder.joinpath(*relative.parts)
        if path.is_symlink() or not path.is_file() or digest(path) != entry["sha256"]:
            raise Refused(f"{folder.name}/{relative} does not match its manifest digest")
        listed.add(relative.as_posix())
    present = {path.relative_to(folder).as_posix() for path in entries(folder)} - {"manifest.json"}
    if present != listed:
        raise Refused(f"The {folder.name} folder holds files its manifest does not list: {sorted(present - listed)[:5]}")
    return manifest


def signature(path):
    result = subprocess.run(["codesign", "-dv", "--verbose=2", str(path)], capture_output=True, text=True)
    if result.returncode:
        return None
    lines = result.stderr.splitlines()

    def field(key):
        return next((line.split("=", 1)[1] for line in lines if line.startswith(key + "=")), None)

    flags = next((match[1].split(",") for line in lines if (match := re.search(r"flags=0x[0-9a-f]+\(([^)]*)\)", line))), [])
    return {
        "authority": field("Authority"),
        "team": field("TeamIdentifier"),
        "adhoc": field("Signature") == "adhoc",
        "runtime": "runtime" in flags,
        "timestamped": field("Timestamp") is not None,
    }


def developer_signed(found, team=None):
    return bool(
        found
        and not found["adhoc"]
        and (found["authority"] or "").startswith("Developer ID Application:")
        and found["runtime"]
        and found["timestamped"]
        and found["team"] not in (None, "not set")
        and (team is None or found["team"] == team)
    )


def sign(path, identity=None):
    if identity is None:
        subprocess.run(["codesign", "--sign", "-", "--timestamp=none", "--force", str(path)], check=True)
    else:
        subprocess.run(["codesign", "--sign", identity, "--options", "runtime", "--timestamp", "--force", str(path)], check=True)


def comparison_digest(path, scratch):
    with tempfile.TemporaryDirectory(dir=scratch) as folder:
        copy = Path(folder) / path.name
        shutil.copyfile(path, copy)
        if subprocess.run(["codesign", "-d", str(copy)], capture_output=True).returncode == 0:
            subprocess.run(["codesign", "--remove-signature", str(copy)], check=True, capture_output=True)
        subprocess.run(["codesign", "--force", "--sign", "-", "--identifier", "com.nampara.librarian.integrity", "--options", "runtime", "--timestamp=none", str(copy)], check=True)
        subprocess.run(["codesign", "--verify", "--strict", str(copy)], check=True)
        return digest(copy)


def sign_engines(staged, supplied, identity, team, scratch):
    for component in ENGINES:
        folder = staged / component
        manifest = json.loads((folder / "manifest.json").read_text(encoding="utf-8"))
        changed = False
        for entry in manifest["files"]:
            parts = PurePosixPath(entry["path"]).parts
            path = folder.joinpath(*parts)
            if macho_archs(path) is None:
                continue
            sign(path, identity)
            if not developer_signed(signature(path), team):
                raise Refused(f"{component}/{entry['path']} did not receive a timestamped Developer ID signature")
            subprocess.run(["codesign", "--verify", "--strict", str(path)], check=True)
            if comparison_digest(path, scratch) != comparison_digest(supplied.joinpath(component, *parts), scratch):
                raise Refused(f"Signing changed more than the signature of {component}/{entry['path']}; the engine cannot be trusted after signing")
            entry.setdefault("upstream_sha256", entry["sha256"])
            entry["sha256"] = digest(path)
            entry["bytes"] = path.stat().st_size
            changed = True
        if changed:
            (folder / "manifest.json").write_text(json.dumps(manifest, indent=2), encoding="utf-8")


def verify_office(folder, target, arch, developer):
    marker_path = folder / "librarian-office.json"
    if not marker_path.is_file():
        raise Refused("The Office folder has no librarian-office.json from tools/office_bundle.py")
    marker = json.loads(marker_path.read_text(encoding="utf-8"))
    expected = {"version": VERSION, "bundle_revision": BUNDLE_REVISION, "archive_sha256": SPECS[target][1]}
    if any(marker.get(key) != value for key, value in expected.items()):
        raise Refused("The Office renderer was not built from this checkout's pinned LibreOffice archive")
    if {path.name for path in folder.iterdir()} != {"LibreOffice.app", "librarian-office.json"}:
        raise Refused("The Office folder holds files outside LibreOffice.app and its marker")
    app = folder / "LibreOffice.app"
    if arch not in (macho_archs(app / "Contents/MacOS/soffice") or []):
        raise Refused(f"The Office renderer is not built for {arch}")
    root = os.path.realpath(folder)
    for path in entries(folder):
        resolved = os.path.realpath(path)
        if path.is_symlink() and resolved != root and not resolved.startswith(root + os.sep):
            raise Refused(f"An Office link leaves the renderer folder: {path.relative_to(folder)}")
    subprocess.run(["codesign", "--verify", "--deep", "--strict", str(app)], check=True)
    found = signature(app)
    if developer and not developer_signed(found):
        raise Refused("LibreOffice.app lacks a timestamped Developer ID signature with the hardened runtime, so it cannot be notarized inside this candidate")
    return {"marker": marker, "signature": found}


def require_notices(runtime, engines, office):
    required = ["LICENSE", "NOTICE", "THIRD_PARTY.md", "PDF_STUDIO.md", "STUDIO_OFFLINE.md", "STUDIO_SESSION.md",
                "RUST-LICENSES.txt",
                "licenses/PaddleOCR-LICENSE.txt", "licenses/NotoSans-LICENSE.txt", "licenses/12dicts-README.md"]
    if engines:
        required += ["engines/onnxruntime/LICENSE", "engines/onnxruntime/ThirdPartyNotices.txt"]
    missing = [name for name in required if not (runtime / name).is_file() or (runtime / name).stat().st_size == 0]
    if engines and not any(path.name.upper().startswith("LICENSE") for path in entries(runtime / "engines/pdfium")):
        missing.append("engines/pdfium/LICENSE*")
    if office is not None and not any(path.name.upper().startswith(("LICENSE", "COPYING")) for path in entries(office)):
        missing.append("engines/office license files")
    if missing:
        raise Refused("Required notices are missing: " + ", ".join(missing))


def inventory(app, office):
    records = []
    for path in entries(app / "Contents"):
        relative = path.relative_to(app).as_posix()
        if (office is not None and path.is_relative_to(office)) or relative in ("Contents/MacOS/Librarian", "Contents/Resources/provenance.json"):
            continue
        if path.is_symlink():
            records.append({"path": relative, "link": os.readlink(path)})
            continue
        record = {"path": relative, "sha256": digest(path), "bytes": path.stat().st_size}
        if archs := macho_archs(path):
            record["architectures"] = archs
        records.append(record)
    return records


def cargo_version():
    version = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))["workspace"]["package"]["version"]
    if not re.fullmatch(r"\d+(\.\d+){0,2}", version):
        raise Refused(f"Cargo version {version} is not a macOS bundle version of one to three integers")
    return version


def program_version(program):
    words = subprocess.run([str(program), "--version"], check=True, capture_output=True, text=True, timeout=60).stdout.split()
    return words[-1] if words else ""


def populate(app, args):
    version = cargo_version()
    archs = macho_archs(args.program)
    if not archs or len(archs) != 1 or archs[0] not in TARGETS:
        raise Refused("--program must be a single-architecture arm64 or x86_64 Mac executable")
    arch = archs[0]
    target = TARGETS[arch]
    program_sha = digest(args.program)
    reported = program_version(args.program) if args.candidate else None
    if args.candidate and reported != version:
        raise Refused(f"--program reports version {reported or 'nothing'}, but Cargo.toml says {version}; build it from this checkout")
    expected = pins(target) if args.engines else {}
    package = None
    if args.engines:
        for component in ENGINES:
            verify_engine(args.engines / component, expected[component])
        build = args.engines.parent / "build.json"
        package = json.loads(build.read_text(encoding="utf-8")) if build.is_file() else None
    if args.candidate:
        if package is None:
            raise Refused("--engines must be the engines folder of an unpacked tools/package.py output with build.json beside it")
        if package.get("binary_sha256") != program_sha:
            raise Refused("The supplied executable differs from the one recorded by the unpacked package")
        if package.get("target") != target or package.get("version") != version:
            raise Refused(f"The supplied package is {package.get('target')} {package.get('version')}, not {target} {version}")
    contents = app / "Contents"
    mac = contents / "MacOS"
    resources = contents / "Resources"
    runtime = resources / "Runtime"
    binary = runtime / "librarian"
    mac.mkdir(parents=True)
    runtime.mkdir(parents=True)
    shutil.copy2(args.program, binary)
    sign(binary, args.developer_id)
    team = None
    if args.developer_id:
        found = signature(binary)
        if not developer_signed(found):
            raise Refused("The runtime did not receive a timestamped Developer ID signature with the hardened runtime")
        team = found["team"]
        subprocess.run(["codesign", "--verify", "--strict", str(binary)], check=True)
        if comparison_digest(binary, app.parent) != comparison_digest(args.program, app.parent):
            raise Refused("The signed runtime differs from the supplied executable after signature normalization")
    office = None
    office_record = None
    if args.engines:
        for component in ENGINES:
            shutil.copytree(args.engines / component, runtime / "engines" / component, symlinks=True)
        if args.developer_id:
            sign_engines(runtime / "engines", args.engines, args.developer_id, team, app.parent)
        for component in ENGINES:
            verify_engine(runtime / "engines" / component, expected[component])
            for path in entries(runtime / "engines" / component):
                found = macho_archs(path)
                if found is not None and arch not in found:
                    raise Refused(f"{component}/{path.name} is not built for {arch}")
        if not args.without_office:
            office = runtime / "engines" / "office"
            shutil.copytree(args.engines / "office", office, symlinks=True)
            office_record = verify_office(office, target, arch, args.developer_id is not None)
            if args.candidate and package.get("office") != office_record["marker"]:
                raise Refused("The Office folder does not match the supplied package's build.json")
    shutil.copytree(ROOT / "docs/licenses", runtime / "licenses")
    shutil.copy2(ROOT / "crates/librarian-native/resources/NotoSans-LICENSE.txt", runtime / "licenses")
    shutil.copytree(ROOT / "crates/librarian-core/prompts", runtime / "prompts")
    for item in ["LICENSE", "NOTICE", "docs/THIRD_PARTY.md", "docs/RUST_FOUNDATION.md", "docs/PARSING_FOUNDATION.md", "Cargo.lock"]:
        shutil.copy2(ROOT / item, runtime)
    copy_studio_docs(runtime)
    rust_licenses(runtime / "RUST-LICENSES.txt")
    require_notices(runtime, args.engines is not None, office)
    shutil.copy2(ROOT / "apps/macos/Support/AppIcon.icns", resources)
    web = resources / "Web"
    web.mkdir()
    for file in (ROOT / "crates/librarian-cli/src/gui/web").iterdir():
        if file.suffix in (".css", ".html", ".js") and not file.name.startswith("."):
            shutil.copy2(file, web / file.name)
    subprocess.run(["xcrun", "swift", str(ROOT / "apps/librarian-desk/check-scripts.swift"),
                    str(ROOT / "crates/librarian-native/tests/literal.json"),
                    *map(str, sorted(web.glob("*.js")))], check=True)
    (contents / "Info.plist").write_bytes(plistlib.dumps({
        "CFBundleName": args.name,
        "CFBundleDisplayName": args.name,
        "CFBundleExecutable": "Librarian",
        "CFBundleIdentifier": args.identifier,
        "CFBundleIconFile": "AppIcon.icns",
        "CFBundleInfoDictionaryVersion": "6.0",
        "CFBundlePackageType": "APPL",
        "CFBundleShortVersionString": version,
        "CFBundleVersion": version,
        "LSApplicationCategoryType": "public.app-category.productivity",
        "LSMinimumSystemVersion": MINIMUM_SYSTEM,
        "NSHighResolutionCapable": True,
        "NSPrincipalClass": "NSApplication",
    }))
    vision = runtime / "librarian-vision"
    swift_sources = {"apps/librarian-desk/main.swift": mac / "Librarian",
                     VISION_SOURCE: vision}
    for source, output in swift_sources.items():
        compile_swift(source, output, arch)
        if macho_archs(output) != [arch] or not os.access(output, os.X_OK):
            raise Refused(f"{output.name} must be executable and built for {arch} alone")
    sign(vision, args.developer_id)
    subprocess.run(["codesign", "--verify", "--strict", str(vision)], check=True)
    vision_signature = signature(vision)
    if args.developer_id:
        if not developer_signed(vision_signature, team):
            raise Refused("librarian-vision needs a timestamped hardened Developer ID signature from the runtime's team")
    elif not vision_signature or not vision_signature["adhoc"]:
        raise Refused("librarian-vision did not receive an ad hoc signature")
    vision_sha = digest(vision)
    swift = subprocess.run(["xcrun", "swiftc", "--version"], check=True, capture_output=True, text=True)
    office_tree = tree_digest(office) if office is not None else None
    checks = ["engine manifests against pins", "required notices", "JavaScript syntax", "strict code signature"] if args.engines else ["required notices", "JavaScript syntax", "strict code signature"]
    checks.append("librarian-vision architecture, signature, executable mode and signed digest")
    if args.developer_id:
        checks.append("runtime and engine signatures verified and full comparison copies match after deterministic re-signing")
    if args.candidate:
        checks.append("librarian-vision startup and clean EOF from the signed app")
        checks += ["isolated preview profile", "older library engine manifest preserved", "program version", "package target and Office record", "Office pin and signature", "doctor --load-engines from the signed app", "DOCX and PPTX layout from the signed app", "engines, Office and supplied program unchanged after the checks"]
    (resources / "provenance.json").write_text(json.dumps({
        "schema": 1,
        "kind": "candidate" if args.candidate else "development",
        "name": args.name,
        "identifier": args.identifier,
        "version": version,
        "architecture": arch,
        "target": target,
        "minimum_system": MINIMUM_SYSTEM,
        "signing": "developer-id" if args.developer_id else "adhoc",
        "team": team,
        "notarized": False,
        "created": datetime.datetime.now(datetime.UTC).isoformat(timespec="seconds"),
        "sources": {item: digest(ROOT / item) for item in ["Cargo.toml", "Cargo.lock", *swift_sources, "crates/librarian-native/src/engine-assets.json", "tools/office_bundle.py"]},
        "swift": (swift.stdout or swift.stderr).strip(),
        "program": {"sha256": program_sha, "reported_version": reported, "matches_package": package is not None and package.get("binary_sha256") == program_sha},
        "package": package,
        "window": {"path": "Contents/MacOS/Librarian", "architectures": [arch], "sealed_by": "bundle signature"},
        "vision": {"path": vision.relative_to(app).as_posix(), "architectures": [arch],
                   "sha256": vision_sha, "signature": vision_signature},
        "office": None if office_record is None else {**office_record, **office_tree},
        "files": inventory(app, office),
        "required_checks": checks,
    }, indent=2), encoding="utf-8")
    sign(app, args.developer_id)
    subprocess.run(["codesign", "--verify", "--deep", "--strict", str(app)], check=True)
    if args.developer_id and not developer_signed(signature(app), team):
        raise Refused("The app did not receive a timestamped Developer ID signature from the runtime's team")
    if args.candidate:
        with tempfile.TemporaryDirectory(dir=app.parent) as scratch:
            home = Path(scratch).resolve()
            env = dict(os.environ, HOME=str(home), CFFIXED_USER_HOME=str(home))
            subprocess.run([str(vision), "accurate"], stdin=subprocess.DEVNULL, env=env, check=True, timeout=60)
            profile = subprocess.run([str(binary), "doctor"], env=env, capture_output=True, check=True, timeout=60)
            expected_root = home / "Library/Application Support" / (args.identifier + ".preview") / "Library"
            if Path(json.loads(profile.stdout)["library"]).resolve() != expected_root:
                raise Refused("The preview did not open its own isolated library")
            inherited = home / "engine-check"
            stale = inherited / "engines/pdfium/manifest.json"
            stale.parent.mkdir(parents=True)
            previous = b'{"asset":{"sha256":"earlier-release"}}'
            stale.write_bytes(previous)
            subprocess.run([str(binary), "--library", str(inherited), "doctor", "--load-engines"],
                           env=env, check=True, stdout=subprocess.DEVNULL, timeout=600)
            if stale.read_bytes() != previous:
                raise Refused("The app changed a library's previous engine installation")
        print("Initialized bundled PDFium and both OCR model sessions from the signed app", flush=True)
        from check_layout import check
        check(binary)
        for component in ENGINES:
            verify_engine(runtime / "engines" / component, expected[component])
        if tree_digest(office) != office_tree:
            raise Refused("LibreOffice.app changed during packaging or checks")
        subprocess.run(["codesign", "--verify", "--deep", "--strict", str(app)], check=True)
    if vision.is_symlink() or not vision.is_file() or not os.access(vision, os.X_OK) or digest(vision) != vision_sha:
        raise Refused("librarian-vision changed or lost executable access during packaging or checks")
    if digest(args.program) != program_sha:
        raise Refused("The supplied program changed during packaging")


def main():
    parser = argparse.ArgumentParser(description="Build a locally signed Librarian app on macOS.")
    parser.add_argument("--program", type=Path, required=True, help="Librarian executable built from this checkout")
    parser.add_argument("--engines", type=Path, help="Matching, trusted CLI distribution's engines directory")
    parser.add_argument("--without-office", action="store_true", help="Omit Office in local development builds")
    parser.add_argument("--output", type=Path, required=True, help="New destination ending in .app")
    parser.add_argument("--name", help=f"Name shown by Finder and the system (default {DEFAULT_NAME})")
    parser.add_argument("--identifier", help=f"Bundle identifier (default {DEFAULT_IDENTIFIER})")
    parser.add_argument("--candidate", action="store_true", help="Self-contained candidate: verified package engines with Office, explicit name and identifier, engine and layout checks from the signed app")
    parser.add_argument("--developer-id", metavar="IDENTITY", help="Sign a candidate with this Developer ID Application identity and the hardened runtime; does not notarize")
    args = parser.parse_args()
    if platform.system() != "Darwin":
        parser.error("Use a Mac with Xcode command line tools")
    if not args.program.is_file() or not os.access(args.program, os.X_OK):
        parser.error("--program must point to a built executable")
    if args.engines is not None and not args.engines.is_dir():
        parser.error("--engines must be a folder")
    if args.candidate and (args.engines is None or args.without_office):
        parser.error("--candidate needs --engines with Office")
    if args.candidate and (args.name is None or args.identifier is None):
        parser.error("--candidate needs an explicit --name and --identifier")
    if args.developer_id is not None and not args.candidate:
        parser.error("--developer-id applies only to --candidate")
    if args.developer_id is not None and not re.fullmatch(r"Developer ID Application: .+ \([A-Z0-9]{10}\)|[0-9A-Fa-f]{40}", args.developer_id):
        parser.error("--developer-id must be a full 'Developer ID Application: NAME (TEAMID)' identity or its SHA-1 hash")
    args.name = DEFAULT_NAME if args.name is None else args.name
    args.identifier = DEFAULT_IDENTIFIER if args.identifier is None else args.identifier
    if not re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9 ._()-]{0,62}", args.name):
        parser.error("--name must be 1 to 63 letters, digits, spaces, dots, hyphens, underscores or parentheses")
    if not re.fullmatch(r"[A-Za-z][A-Za-z0-9-]*(\.[A-Za-z0-9-]+)+", args.identifier):
        parser.error("--identifier must be a reverse-DNS bundle identifier")
    if len(args.identifier) > 180:
        parser.error("The bundle identifier is limited to 180 characters")
    if args.candidate and args.identifier.casefold() == DEFAULT_IDENTIFIER:
        parser.error("Choose a candidate identifier distinct from the development app")
    if args.identifier.casefold() == LEGACY_IDENTIFIER:
        parser.error(f"{LEGACY_IDENTIFIER} belongs to the production app")
    args.program = args.program.absolute()
    args.engines = None if args.engines is None else args.engines.absolute()
    out = args.output.absolute()
    if out.suffix != ".app" or out.exists() or out.is_symlink():
        parser.error("Choose an unused .app path")
    if args.candidate and (args.name.casefold() == DEFAULT_NAME.casefold() or out.stem != args.name):
        parser.error("A candidate needs a name other than Librarian and an output named NAME.app")
    out.parent.mkdir(exist_ok=True, parents=True)
    with tempfile.TemporaryDirectory(dir=out.parent) as stage:
        app = Path(stage) / "Librarian.app"
        try:
            populate(app, args)
        except Refused as error:
            parser.exit(1, f"{parser.prog}: {error}\n")
        if out.exists() or out.is_symlink():
            parser.error("Destination appeared during packaging")
        app.rename(out)
    print(out)


if __name__ == "__main__":
    main()
