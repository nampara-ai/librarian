"""Package an installed macOS llama-server without running it (Python 3.11+, Apple CLI tools).

For --static-only, supply a pinned llama-server built with -DGGML_BACKEND_DL=OFF
-DBUILD_SHARED_LIBS=OFF -DGGML_METAL=ON -DGGML_METAL_EMBED_LIBRARY=ON.
Example: python3 tools/llama_bundle.py ./build/bin/llama-server ./runtime --static-only

WARNING: Default dynamic packaging can still load external plugins at runtime.
Homebrew ggml can dlopen backends from libexec even after relocation. Neither
mode verifies dlopen calls, build flags, source revision or embedded assets.

Trust only stable local installations. The resolved executable directory is trusted
implicitly. Additional roots authorize resolved files, not search paths. Use an
existing, private output parent. Keep llama-server and its dylibs together.

Only static Mach-O load commands are covered. No models, dlopen plug-ins (including
optional backends and OpenSSL providers), configuration or external assets are
collected. Check CPU, OS, resources and actual inference on the isolated target.
Review redistribution terms and supply licenses/notices for every component.
Signing replaces original signatures; it is not notarization or proof of origin.
The manifest records local source paths and hashes; review before sharing.
"""

import argparse
import ctypes
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
from dataclasses import dataclass
from pathlib import Path

SERVER = "llama-server"
LOCAL = "@loader_path/"
LOADS = {"LC_LOAD_DYLIB", "LC_LOAD_WEAK_DYLIB", "LC_REEXPORT_DYLIB", "LC_LOAD_UPWARD_DYLIB"}
SYSTEM = ("/usr/lib/", "/System/Library/")


def run(tool, *args):
    env = {"PATH": "/usr/bin:/bin:/usr/sbin:/sbin", "LC_ALL": "C", "HOME": str(Path.home())}
    result = subprocess.run([f"/usr/bin/{tool}", *args], env=env, stdin=subprocess.DEVNULL,
                            capture_output=True, encoding="utf-8")
    if result.returncode:
        raise RuntimeError(f"{tool} failed on {args[-1]}: {result.stderr.strip() or result.stdout.strip()}")
    return result.stdout


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


@dataclass(frozen=True)
class Image:
    install_id: str | None
    loads: tuple[str, ...]
    rpaths: tuple[str, ...]


def inspect_slice(path, arch):
    # Numeric mach_header: magic, cputype, cpusubtype, caps, filetype, ncmds, ...
    text = run("otool", "-arch", arch, "-hl", path)
    header, *commands = re.split(r"(?m)^Load command \d+\s*\n", text)
    lines = header.strip().splitlines()
    fields = dict(zip(lines[-2].split(), lines[-1].split(), strict=True)) if len(lines) >= 2 else {}
    server = path.name == SERVER
    if (fields.get("magic", "").lower() != "0xfeedfacf"
            or fields.get("filetype") != ("2" if server else "6")
            or fields.get("ncmds") != str(len(commands))):
        raise ValueError(f"unexpected 64-bit Mach-O header for {path.name} ({arch}): {header.strip()}")
    ids, loads, rpaths, linkers = [], [], [], []
    for block in commands:
        match = re.search(r"(?m)^\s*cmd\s+(\S+)", block)
        if not match:
            raise ValueError(f"unrecognized load command in {path.name}: {block[:120]}")
        cmd = match[1]
        if cmd in LOADS:
            target = loads
        elif cmd == "LC_ID_DYLIB":
            target = ids
        elif cmd == "LC_RPATH":
            target = rpaths
        elif cmd == "LC_LOAD_DYLINKER":
            target = linkers
        elif (cmd.startswith("LC_LOAD_") or "DYLIB" in cmd or cmd in {
                "LC_DYLD_ENVIRONMENT", "LC_ID_DYLINKER", "LC_FILESET_ENTRY", "LC_LAZY_LOAD_DYLIB"}
              or not cmd.startswith("LC_")):
            raise ValueError(f"unsupported {cmd} in {path.name}")
        else:
            continue
        value = re.search(r"(?m)^\s*(?:name|path) (.+?) \(offset \d+\)\s*$", block)
        if not value or not value[1].isprintable():
            raise ValueError(f"invalid {cmd} in {path.name}: {block[:200]}")
        target.append(value[1])
    if len(ids) != int(not server) or linkers != (["/usr/lib/dyld"] if server else []):
        raise ValueError(f"unexpected dylib ID or dynamic linker in {path.name}")
    # Independently compare the libraries reported by -L, including the dylib ID.
    listing = run("otool", "-arch", arch, "-L", path).splitlines()[1:]
    names = [line.strip().split(" (compatibility version ", 1)[0] for line in listing]
    if names != ids + loads:
        raise ValueError(f"otool -L disagrees with load commands for {path.name}: {names}")
    return Image(ids[0] if ids else None, tuple(loads), tuple(rpaths))


def inspect(path, expected=None):
    arches = sorted(run("lipo", "-archs", path).split())
    if not arches or not set(arches) <= {"arm64", "x86_64"} or (expected and arches != expected):
        raise ValueError(f"{path.name}: architectures {arches}, expected {expected or 'arm64 or x86_64'}")
    images = {inspect_slice(path, arch) for arch in arches}
    if len(images) != 1:
        raise ValueError(f"different load paths across architectures in {path.name}")
    return arches, images.pop()


def system(name):
    if not name.startswith(SYSTEM):
        return False
    if str(Path(name)) != name or ".." in Path(name).parts:
        raise ValueError(f"noncanonical system reference: {name}")
    return True


def expand(name, loader, executable):
    for token, base in (("@loader_path", loader.parent), ("@executable_path", executable.parent)):
        if name == token or name.startswith(token + "/"):
            suffix = name[len(token) + 1:]
            if not suffix.startswith("/"):
                return base / suffix
    if name.startswith("/") and not name.startswith("//"):
        return Path(name)
    raise ValueError(f"unsupported path in {loader}: {name}")


def resolve(name, loader, executable, search, roots):
    if name.startswith("@rpath/"):
        tail = name.removeprefix("@rpath/")
        if not tail or tail.startswith("/") or ".." in Path(tail).parts:
            raise ValueError(f"invalid rpath reference: {name}")
        candidates = [base / tail for base in search]
    else:
        candidates = [expand(name, loader, executable)]
    matches = set()
    for candidate in candidates:
        try:
            real = candidate.resolve(strict=True)
        except FileNotFoundError:
            continue
        if not real.is_file() or not any(real.is_relative_to(root) for root in roots):
            raise ValueError(f"{loader}: {name} resolves outside trusted files: {real}")
        matches.add(real)
    if len(matches) != 1:
        raise ValueError(f"{loader}: missing or ambiguous {name}; searched {list(map(str, candidates))}")
    return matches.pop()


def stage_closure(executable, roots, stage, *, static_only=False):
    arches = None
    images, sources, hashes, bindings = {}, {}, {}, {}
    seen, active, order = set(), set(), []

    def visit(source, inherited):
        nonlocal arches
        server = source == executable
        name = SERVER if server else source.name
        if not server and not re.fullmatch(r"[A-Za-z0-9_+.-]+\.dylib", name):
            raise ValueError(f"unsupported dylib filename: {source}")
        if sources.setdefault(name.casefold(), source) != source:
            raise ValueError(f"conflicting basename: {source} and {sources[name.casefold()]}")
        if name in active:
            raise ValueError(f"cyclic dependency at {source}")
        dest = stage / name
        if name not in images:
            with source.open("rb") as src, dest.open("xb") as out:
                shutil.copyfileobj(src, out)
            dest.chmod(0o755)
            hashes[name] = digest(dest)
            if hashes[name] != digest(source):
                raise ValueError(f"source changed during copy: {source}")
            arches, images[name] = inspect(dest, arches)
        image = images[name]
        if static_only:
            # Reject indirect names before resolving anything, even beside the server.
            for dep in image.loads:
                if not system(dep):
                    raise ValueError(f"--static-only: non-system dependency in {name}: {dep}")
            bindings[name] = {}
            order.append(name)
            return name
        local = [expand(r, source, executable) for r in image.rpaths]
        search = tuple(dict.fromkeys([*local, *inherited]))
        # A shared child can inherit different run paths through different parents.
        if (name, search) in seen:
            return name
        seen.add((name, search))
        active.add(name)
        changes = {}
        for dep in image.loads:
            if not system(dep):
                child = resolve(dep, source, executable, search, roots)
                alias = Path(dep).name.casefold()
                if sources.setdefault(alias, child) != child:
                    raise ValueError(f"conflicting dependency {dep}: {child} and {sources[alias]}")
                changes[dep] = LOCAL + visit(child, search)
        active.remove(name)
        if name not in bindings:
            bindings[name] = changes
            order.append(name)
        elif bindings[name] != changes:
            raise ValueError(f"context-dependent @rpath resolution in {source}")
        return name

    visit(executable, ())
    records = []
    for name in order:
        path = stage / name
        image, changes = images[name], bindings[name]
        kept = tuple(r for r in image.rpaths if static_only and (
            r.rstrip('/') + '/' in SYSTEM or system(r.rstrip('/'))
        ))
        expected = Image(None if name == SERVER else LOCAL + name,
                         tuple(changes.get(dep, dep) for dep in image.loads), kept)
        args = []
        if expected.install_id and image.install_id != expected.install_id:
            args.extend(["-id", expected.install_id])
        for old, new in changes.items():
            if old != new:
                args.extend(["-change", old, new])
        for rpath in dict.fromkeys(image.rpaths):
            if rpath not in kept:
                args.extend(["-delete_rpath", rpath])
        if args:
            run("install_name_tool", *args, path)
        records.append((path, expected, sources[name.casefold()], hashes[name]))
    return arches, records


def sign_and_verify(stage, arches, records, identity, *, static_only=False):
    files = []
    for path, _, _, _ in records:
        run("codesign", "--force", "--sign", identity, "--timestamp=none", path)
    for path, expected, source, original in records:
        sha = digest(path)
        if inspect(path, arches)[1] != expected:
            raise ValueError(f"unexpected installed paths or remaining rpaths in {path.name}")
        for dep in expected.loads:
            if not system(dep):
                target = stage / dep.removeprefix(LOCAL)
                if dep != LOCAL + target.name or target.is_symlink() or not target.is_file():
                    raise ValueError(f"unbundled dependency in {path.name}: {dep}")
        run("codesign", "--verify", "--strict", "--all-architectures", path)
        if digest(path) != sha or digest(source) != original:
            raise ValueError(f"file changed during packaging: {path.name}")
        files.append({"name": path.name, "sha256": sha, "source": str(source),
                      "source_sha256": original, "install_id": expected.install_id,
                      "dependencies": expected.loads, "bytes": path.stat().st_size})
    if set(stage.iterdir()) != {record[0] for record in records}:
        raise ValueError("unexpected staging contents")
    manifest = {"bundle_revision": 1, "executable": SERVER, "architectures": arches,
                "closure_mode": "static-only" if static_only else "dynamic",
                "signing_identity": identity, "files": files}
    with (stage / "manifest.json").open("x", encoding="utf-8") as output:
        json.dump(manifest, output, indent=2, sort_keys=True)
        output.write("\n")


def publish(stage, destination):
    # os.rename can replace an empty directory created after the initial check.
    rename = ctypes.CDLL(None, use_errno=True).renamex_np
    rename.argtypes = (ctypes.c_char_p, ctypes.c_char_p, ctypes.c_uint)
    rename.restype = ctypes.c_int
    if rename(os.fsencode(stage), os.fsencode(destination), 0x00000004):  # Darwin RENAME_EXCL
        error = ctypes.get_errno()
        raise OSError(error, os.strerror(error), destination)


def bundle(executable, output, trusted_roots=(), identity="-", *, static_only=False):
    if static_only and trusted_roots:
        raise ValueError("--static-only cannot be combined with --trusted-root")
    if sys.platform != "darwin":
        raise ValueError("packaging requires macOS and Apple command line tools")
    if not static_only:
        print("WARNING: Dynamic packaging checks Mach-O load commands only. Runtime plugins "
              "can load external dylibs via dlopen even after relocation (including Homebrew "
              "ggml backends in libexec).", file=sys.stderr)
    executable = Path(executable).resolve(strict=True)
    if not executable.is_file() or not os.access(executable, os.X_OK):
        raise ValueError(f"not an executable file: {executable}")
    roots = {executable.parent, *(Path(root).resolve(strict=True) for root in trusted_roots)}
    if any(not root.is_dir() or root == Path("/") for root in roots):
        raise ValueError("trusted roots must be directories other than /")
    if not identity.strip():
        raise ValueError("supply a signing identity or '-' for ad hoc signing")
    output = Path(output)
    destination = output.parent.resolve(strict=True) / output.name
    if os.path.lexists(destination):
        raise FileExistsError(f"output already exists: {destination}")
    with tempfile.TemporaryDirectory(prefix=".llama-", dir=destination.parent) as scratch:
        stage = Path(scratch) / "runtime"
        stage.mkdir()
        arches, records = stage_closure(executable, roots, stage, static_only=static_only)
        sign_and_verify(stage, arches, records, identity, static_only=static_only)
        publish(stage, destination)
    return destination


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("executable", type=Path, help="installed llama-server")
    parser.add_argument("output", type=Path, help="new directory (must not exist)")
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--static-only", action="store_true",
                      help="require macOS system loads only; strip non-system rpaths from the staged copy")
    mode.add_argument("--trusted-root", type=Path, action="append", default=[],
                      help="additional trusted dependency directory (repeatable)")
    parser.add_argument("--identity", default="-", help="local codesign identity (default: ad hoc)")
    args = parser.parse_args()
    try:
        print(bundle(args.executable, args.output, args.trusted_root, args.identity,
                     static_only=args.static_only))
    except (OSError, RuntimeError, ValueError) as exc:
        parser.exit(1, f"{parser.prog}: {exc}\n")
