import argparse
import os
import platform
import plistlib
import shutil
import subprocess
import tempfile
import tomllib
from pathlib import Path

from package import ROOT, rust_licenses


def sign(path):
    subprocess.run(["codesign", "--sign", "-", "--timestamp=none", "--force", str(path)], check=True)


def populate(app, program, engines, office):
    contents = app / "Contents"
    mac = contents / "MacOS"
    resources = contents / "Resources"
    runtime = resources / "Runtime"
    binary = runtime / "librarian"
    mac.mkdir(parents=True)
    runtime.mkdir(parents=True)
    shutil.copy2(program, binary)
    sign(binary)
    if engines:
        for component in ["pdfium", "det", "rec", "onnxruntime"] + (["office"] if office else []):
            shutil.copytree(engines / component, runtime / "engines" / component, symlinks=True)
    shutil.copytree(ROOT / "docs/licenses", runtime / "licenses")
    shutil.copy2(ROOT / "crates/librarian-native/resources/NotoSans-LICENSE.txt", runtime / "licenses")
    shutil.copytree(ROOT / "crates/librarian-core/prompts", runtime / "prompts")
    for item in ["LICENSE", "docs/THIRD_PARTY.md", "docs/RUST_FOUNDATION.md", "docs/PARSING_FOUNDATION.md", "Cargo.lock"]:
        shutil.copy2(ROOT / item, runtime)
    rust_licenses(runtime / "RUST-LICENSES.txt")
    shutil.copy2(ROOT / "apps/macos/Support/AppIcon.icns", resources)
    web = resources / "Web"
    web.mkdir()
    for file in (ROOT / "crates/librarian-cli/src/gui/web").iterdir():
        if file.suffix in (".css", ".html", ".js") and not file.name.startswith("."):
            shutil.copy2(file, web / file.name)
    version = tomllib.loads((ROOT / "Cargo.toml").read_text())["workspace"]["package"]["version"]
    (contents / "Info.plist").write_bytes(plistlib.dumps({
        "CFBundleName": "Librarian",
        "CFBundleExecutable": "Librarian",
        "CFBundleIdentifier": "com.nampara.librarian.desk",
        "CFBundleIconFile": "AppIcon.icns",
        "CFBundleInfoDictionaryVersion": "6.0",
        "CFBundlePackageType": "APPL",
        "CFBundleShortVersionString": version,
        "CFBundleVersion": version,
        "LSApplicationCategoryType": "public.app-category.productivity",
        "LSMinimumSystemVersion": "13.0",
        "NSHighResolutionCapable": True,
        "NSPrincipalClass": "NSApplication",
    }))
    subprocess.run(["xcrun", "swiftc", "-swift-version", "5", "-O", "-target",
                    f"{platform.machine()}-apple-macosx13.0",
                    str(ROOT / "apps/librarian-desk/main.swift"), "-o", str(mac / "Librarian")], check=True)
    sign(app)
    subprocess.run(["codesign", "--verify", "--deep", "--strict", str(app)], check=True)


def main():
    parser = argparse.ArgumentParser(description="Build a locally signed Librarian app on macOS.")
    parser.add_argument("--program", type=Path, required=True, help="Librarian executable built from this checkout")
    parser.add_argument("--engines", type=Path, help="Matching, trusted CLI distribution's engines directory")
    parser.add_argument("--without-office", action="store_true", help="Omit Office in local development builds")
    parser.add_argument("--output", type=Path, required=True, help="New destination ending in .app")
    args = parser.parse_args()
    if platform.system() != "Darwin":
        parser.error("Use a Mac with Xcode command line tools")
    if not args.program.is_file() or not os.access(args.program, os.X_OK):
        parser.error("--program must point to a built executable")
    out = args.output.absolute()
    if out.suffix != ".app" or out.exists() or out.is_symlink():
        parser.error("Choose an unused .app path")
    out.parent.mkdir(exist_ok=True, parents=True)
    with tempfile.TemporaryDirectory(dir=out.parent) as stage:
        app = Path(stage) / "Librarian.app"
        populate(app, args.program, args.engines, not args.without_office)
        if out.exists() or out.is_symlink():
            parser.error("Destination appeared during packaging")
        app.rename(out)
    print(out)


if __name__ == "__main__":
    main()
