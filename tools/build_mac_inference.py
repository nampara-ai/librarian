"""Build llama.cpp b10470 (34af94cd9ab277632e27caeec2d41de2fd091b31) offline.

Requires native arm64 macOS, Python 3.11+, Apple developer tools and SDK,
sandbox-exec, Git, tar, local CMake and Ninja on PATH, and llama_bundle.py
with --static-only. Use a trusted local checkout and private existing parents
for two new directories. The build directory is retained even on failure.

Release for macOS 14 arm64: static libraries, bundled ggml, embedded Metal,
Apple BLAS and Accelerate, server and tools. Disable backend loading, native
CPU tuning, OpenMP, ccache, OpenSSL, tests, examples and both UI build and
prebuilt UI retrieval. Build llama-server from a Git archive without .git;
upstream version reporting may therefore lack the commit number. Link the
sibling tools/rank.cpp against the same archives to build librarian-rank.

Checks HEAD and Git cleanliness including ignored files. Denies outbound IP
for child processes. Delegates static Mach-O checks and publication to the
bundler. This pins source and switches, not toolchain versions or binary
hashes. It does not authenticate the checkout or tools, audit runtime dlopen
calls, supply models, or test inference on the destination Mac.
"""

import argparse
import json
import os
import platform
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

PIN = "34af94cd9ab277632e27caeec2d41de2fd091b31"
PROFILE = "(version 1)(allow default)(deny network-outbound (remote ip))"
OPTIONS = (
    "CMAKE_BUILD_TYPE=Release", "CMAKE_OSX_ARCHITECTURES=arm64",
    "CMAKE_OSX_DEPLOYMENT_TARGET=14.0", "BUILD_SHARED_LIBS=OFF",
    "GGML_BACKEND_DL=OFF", "GGML_METAL=ON", "GGML_METAL_EMBED_LIBRARY=ON",
    "GGML_BLAS=ON", "GGML_BLAS_VENDOR=Apple", "GGML_NATIVE=OFF",
    "GGML_ACCELERATE=ON", "GGML_OPENMP=OFF", "GGML_CCACHE=OFF",
    "LLAMA_USE_SYSTEM_GGML=OFF", "LLAMA_OPENSSL=OFF", "LLAMA_BUILD_UI=OFF",
    "LLAMA_BUILD_SERVER=ON", "LLAMA_BUILD_TESTS=OFF", "LLAMA_BUILD_EXAMPLES=OFF",
    "LLAMA_BUILD_TOOLS=ON", "LLAMA_USE_PREBUILT_UI=OFF",
)


def new_directory(path, source):
    target = path.parent.resolve(strict=True) / path.name
    if os.path.lexists(target):
        raise ValueError(f"directory must not already exist: {target}")
    if source in target.parents:
        raise ValueError(f"choose a directory outside the checkout: {target}")
    return target


RANKER = "librarian-rank"
RANK_ARCHIVES = (
    "src/libllama.a", "ggml/src/libggml.a", "ggml/src/libggml-cpu.a",
    "ggml/src/ggml-blas/libggml-blas.a", "ggml/src/ggml-metal/libggml-metal.a",
    "ggml/src/libggml-base.a",
)


def build_ranker(tree, server, run):
    import llama_bundle

    source = Path(__file__).resolve().with_name("rank.cpp")
    if source.is_symlink() or not source.is_file() or source.stat().st_nlink != 1:
        raise ValueError(f"expected a regular repository source: {source}")
    source_hash = llama_bundle.digest(source)
    build = tree.parent
    ranker = server.with_name(RANKER)
    if os.path.lexists(ranker):
        raise ValueError(f"unexpected existing build product: {ranker}")
    archives = [build / name for name in RANK_ARCHIVES]
    for path in archives:
        if path.resolve(strict=True) != path or not path.is_file():
            raise ValueError(f"invalid static archive: {path}")
    run("/usr/bin/clang++", "-std=c++17", "-O3", "-arch", "arm64", "-mmacosx-version-min=14.0",
        f"-ffile-prefix-map={source.parent}=tools", "-I", tree / "include", "-I", tree / "ggml/include",
        source, *archives, "-lm", "-framework", "Accelerate", "-framework", "Foundation",
        "-framework", "Metal", "-framework", "MetalKit", "-o", ranker)
    if llama_bundle.digest(source) != source_hash:
        raise ValueError("rank.cpp changed during compilation")
    return ranker, source_hash


def publish_runtime(tree, server, ranker, source_hash, output, run):
    """Verify each executable separately, then publish one static runtime."""
    import llama_bundle

    with tempfile.TemporaryDirectory(prefix=".runtime-", dir=output.parent) as work:
        stage = Path(work) / "engine"
        bundler = Path(__file__).resolve().with_name("llama_bundle.py").resolve(strict=True)
        # The single-executable bundler always stages its input as llama-server.
        # Keep the two closures isolated until both pass signing and inspection.
        records = []
        for product, dest in ((server, stage), (ranker, Path(work) / "rank")):
            if (product.resolve(strict=True) != product or not product.is_file()
                    or product.stat().st_nlink != 1 or not os.access(product, os.X_OK)):
                raise ValueError(f"invalid build product: {product}")
            run(sys.executable, bundler, product, dest, "--static-only")
            contents = json.loads((dest / "manifest.json").read_bytes())
            if contents["architectures"] != ["arm64"] or contents["closure_mode"] != "static-only":
                raise ValueError(f"expected static arm64 executable: {product}")
            record, = contents["files"]
            if record["name"] != llama_bundle.SERVER or record["source"] != str(product):
                raise ValueError(f"unexpected bundle input: {product}")
            if product == ranker:
                llama_bundle.publish(dest / llama_bundle.SERVER, stage / RANKER)
                record["name"] = RANKER
            installed = stage / product.name
            if llama_bundle.digest(installed) != record["sha256"]:
                raise ValueError(f"bundle digest mismatch: {product.name}")
            run("/usr/bin/codesign", "--verify", "--strict", "--all-architectures", installed)
            records.append(record)
        contents["files"] = records
        notices = stage / "licenses"
        notices.mkdir()
        for name, rel in [
            ("llama.cpp", "LICENSE"),
            ("jsonhpp", "licenses/LICENSE-jsonhpp"),
            ("cpp-httplib", "vendor/cpp-httplib/LICENSE"),
        ]:
            shutil.copyfile(tree / rel, notices / f"{name}-LICENSE.txt")
        # The pinned single-header dependencies carry their notices inline.
        for name, rel, marker in [
            ("stb_image", "stb/stb_image.h", "ALTERNATIVE A - MIT License"),
            ("miniaudio", "miniaudio/miniaudio.h", "ALTERNATIVE 1 - Public Domain"),
            ("subprocess", "sheredom/subprocess.h", "This is free and unencumbered software"),
        ]:
            source = (tree / "vendor" / rel).read_text(encoding="utf-8")
            start = source.index(marker)
            end = source.index("*/", start)
            (notices / f"{name}-LICENSE.txt").write_text(source[start:end].strip() + "\n", encoding="utf-8")
        # Preserve the full bundle tool record privately alongside the build.
        manifest = stage / "manifest.json"
        private = tree.parent / "engine-build-private.json"
        private.write_text(json.dumps(contents, indent=2, sort_keys=True) + "\n", encoding="utf-8")
        for record in records:
            record.pop("source")
        manifest.write_text(json.dumps(contents, indent=2, sort_keys=True) + "\n", encoding="utf-8")
        build = {"revision": PIN, "options": OPTIONS, "target": "llama-server",
                 "ranker": {"name": RANKER, "source_sha256": source_hash}}
        (stage / "build.json").write_text(json.dumps(build, indent=2) + "\n", encoding="utf-8")
        llama_bundle.publish(stage, output)
    print(output)


def build_server(args):
    if sys.platform != "darwin" or platform.machine() != "arm64":
        raise ValueError("run under native arm64 Python on macOS")
    if args.jobs < 1:
        raise ValueError("--jobs must be positive")
    source = args.source.resolve(strict=True)
    if not os.path.lexists(source / ".git"):
        raise ValueError("--source must be the root of a local Git checkout")
    build = new_directory(args.build, source)
    output = new_directory(args.output, source)
    if build == output:
        raise ValueError("--build and --output must be distinct")
    cmake, ninja = shutil.which("cmake"), shutil.which("ninja")
    if not cmake or not ninja:
        raise ValueError("cmake and ninja must be installed on PATH")
    cmake, ninja = Path(cmake).absolute(), Path(ninja).absolute()

    build.mkdir(mode=0o700)
    home = build / "home"
    home.mkdir()
    env = {
        "HOME": str(home), "LC_ALL": "C", "PATH": "/usr/bin:/bin:/usr/sbin:/sbin",
        "GIT_CONFIG_NOSYSTEM": "1", "GIT_CONFIG_GLOBAL": os.devnull,
        "GIT_NO_REPLACE_OBJECTS": "1", "GIT_OPTIONAL_LOCKS": "0",
        "GIT_ALLOW_PROTOCOL": "", "GIT_NO_LAZY_FETCH": "1",
        "GIT_TERMINAL_PROMPT": "0", "GIT_CEILING_DIRECTORIES": str(build.parent),
    }

    def run(*command, capture=False):
        return subprocess.run(
            ["/usr/bin/sandbox-exec", "-p", PROFILE, *command], cwd=build, env=env,
            stdin=subprocess.DEVNULL, stdout=subprocess.PIPE if capture else None, check=True,
        ).stdout

    git = ("/usr/bin/git", "-C", source, "-c", "core.fsmonitor=false",
           "-c", "core.hooksPath=/dev/null", "-c", "core.untrackedCache=false")
    if run(*git, "rev-parse", "--verify", "HEAD", capture=True).strip() != PIN.encode():
        raise ValueError(f"expected llama.cpp b10470 HEAD {PIN}")
    if run(*git, "status", "--porcelain=v1", "-z", "--ignored", "--untracked-files=all",
           "--ignore-submodules=none", capture=True):
        raise ValueError("checkout contains changes, untracked files or ignored files")
    if any(not entry.startswith(b"H ") for entry in
           run(*git, "ls-files", "-v", "-z", capture=True).split(b"\0") if entry):
        raise ValueError("checkout has hidden index changes or sparse entries")

    tree = build / "source"
    tree.mkdir()
    archive = build / "source.tar"
    run(*git, "archive", "--format=tar", "-o", archive, PIN)
    run("/usr/bin/tar", "-xf", archive, "-C", tree)
    archive.unlink()
    run(cmake, "-S", tree, "-B", build, "-G", "Ninja", f"-DCMAKE_MAKE_PROGRAM={ninja}",
        *(f"-D{option}" for option in OPTIONS))
    run(cmake, "--build", build, "--target", "llama-server", f"-j{args.jobs}")
    server = build / "bin" / "llama-server"
    ranker, source_hash = build_ranker(tree, server, run)
    publish_runtime(tree, server, ranker, source_hash, output, run)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--source", type=Path, required=True, help="clean pinned llama.cpp checkout")
    parser.add_argument("--build", type=Path, required=True, help="new work directory")
    parser.add_argument("--output", type=Path, required=True, help="new runtime directory")
    parser.add_argument("--jobs", type=int, default=1, help="parallel compile jobs (default: 1)")
    try:
        build_server(parser.parse_args())
    except (OSError, ValueError, subprocess.CalledProcessError) as exc:
        parser.exit(1, f"{parser.prog}: {exc}\n")
