#!/usr/bin/env python3
"""Stage the restricted Studio CLI offline on native arm64 macOS (Python 3.11+).

Use trusted, stable local inputs, a populated Cargo cache and a private output
parent. Probe the staged CLI with --help and studio doctor. Structure models
are included only with --structure-engines. Add --paddle-engines for base OCR.
Repeat --paddle-reader for any additional installed recognizers to include.
"""

import argparse
import hashlib
import json
import os
import platform
import re
import stat
import subprocess
import sys
import tempfile
import tomllib
from pathlib import Path

# package.py also imports its sibling helpers by name.
sys.path.insert(0, str(Path(__file__).resolve().parent))
try:
    import build_mac_inference as inference_build
    import llama_bundle as llama
    import package
finally:
    sys.path.pop(0)

ROOT = package.ROOT
TARGET = "aarch64-apple-darwin"
DYLIB = "lib/libpdfium.dylib"
DYLIB_ROOT = 'engines/pdfium/' + DYLIB
RUNTIME_LIMIT = 512 * 1024 * 1024
# Mirror assets::LANGUAGES. Select optional folders explicitly from local inputs.
PADDLE_READERS = ('quick', 'cyrillic', 'arabic', 'devanagari', 'korean',
                  'thai', 'tamil', 'telugu', 'greek')
# assets::STRUCTURE, excluding the shared runtime.
STRUCTURE_MODELS = ('layout', 'table-encoder', 'table-decoder', 'table-boxes')
ORT_DYLIB = 'lib/libonnxruntime.1.22.0.dylib'
ORT_ROOT = 'engines/onnxruntime/' + ORT_DYLIB
# Microsoft.ML.OnnxRuntime 1.22.0 and its original osx-arm64 member, before signing.
ORT_ARCHIVE_SHA256 = 'd571e63a2329baacb713f441e65ad75284de354db6e1ac435fe4bebbb417986a'
ORT_INPUT_SHA256 = '6c2f8af5def6e533f17383a4f07dc4eabbd4807d242a478b69f62fcfbe3c1dd3'
NOTICES = ("llama.cpp-LICENSE.txt", "jsonhpp-LICENSE.txt", "cpp-httplib-LICENSE.txt",
           "miniaudio-LICENSE.txt", "stb_image-LICENSE.txt", "subprocess-LICENSE.txt")


def directory(path):
    path = path.absolute()
    for part in (*reversed(path.parents), path):
        if not stat.S_ISDIR(part.lstat().st_mode):
            raise ValueError(f"expected a non-linked directory: {part}")
    return path


def engine_source(path, staging_parent):
    if path is None:
        return None
    source = directory(Path(path))
    parent = directory(staging_parent).resolve(strict=True)
    if any(source.samefile(p) for p in (parent, *parent.parents)):
        raise ValueError('stage and publish outside the engines directory')
    return source


def new_output(path, structure_engines, paddle_engines=None):
    output = directory(path.parent) / path.name
    if os.path.lexists(output):
        raise FileExistsError(f'output already exists: {output}')
    # Check before creating even the temporary staging directory.
    engine_source(structure_engines, output.parent)
    engine_source(paddle_engines, output.parent)
    return output


def regular(path):
    directory(path.parent)
    info = path.lstat()
    if not stat.S_ISREG(info.st_mode) or info.st_nlink != 1:
        raise ValueError(f"expected a non-linked regular file: {path}")
    return path


def file_chunks(path, info):
    """Read exactly the inspected regular file for staging or inventory."""
    flags = os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK
    with os.fdopen(os.open(path, flags), 'rb', buffering=0) as stream:
        opened = os.fstat(stream.fileno())
        if (not os.path.samestat(info, opened) or opened.st_nlink != 1
                or opened.st_size != info.st_size or not stat.S_ISREG(opened.st_mode)):
            raise ValueError(f'file changed while opening: {path}')
        left = info.st_size
        while chunk := stream.read(min(128 * 1024, left + 1)):
            left -= len(chunk)
            if left < 0:
                break
            yield chunk
        if left != 0:
            raise ValueError(f'file size changed while reading: {path}')


def copy(source, dest, *, executable=False, text=False, expected_bytes=None):
    info = regular(source).lstat()
    directory(dest.parent)
    if executable and not os.access(source, os.X_OK):
        raise ValueError(f"not executable: {source}")
    if expected_bytes is not None and info.st_size != expected_bytes:
        raise ValueError(f'file size differs from the installed manifest: {source}')
    with dest.open('xb') as out:
        for chunk in file_chunks(source, info):
            out.write(chunk)
    regular(dest).chmod(0o755 if executable else 0o644)
    if text:
        # FreeType ships a Latin-1 copyright notice. Keep original bytes for
        # pinned inventories, and validate the text without transcoding it.
        content = dest.read_bytes()
        encoding = 'latin-1' if dest.name == 'freetype.txt' else 'utf-8'
        if not content.decode(encoding).strip() or b'\0' in content:
            raise ValueError(f"expected a nonempty text notice: {source}")
    return dest


def copy_cli(source, dest):
    # Cargo can hard-link --binary into release/deps. Only read that inode;
    # chmod, sign and probe a new file in the private runtime.
    directory(source.parent)
    directory(dest.parent)
    info = source.lstat()
    if not stat.S_ISREG(info.st_mode) or not os.access(source, os.X_OK):
        raise ValueError(f'--binary must be a regular executable, not a symlink: {source}')

    def check_snapshot(current):
        if (not os.path.samestat(info, current) or current.st_mode != info.st_mode
                or current.st_nlink != info.st_nlink or current.st_size != info.st_size
                or current.st_mtime_ns != info.st_mtime_ns or current.st_ctime_ns != info.st_ctime_ns):
            raise ValueError(f'--binary changed during staging; finish building and retry: {source}')

    flags = os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK
    with os.fdopen(os.open(source, flags), 'rb') as src:
        check_snapshot(os.fstat(src.fileno()))
        with dest.open('xb') as out:
            left = info.st_size
            while left:
                chunk = src.read(min(left, 128 * 1024))
                if not chunk:
                    raise ValueError(f'--binary truncated during staging: {source}')
                out.write(chunk)
                left -= len(chunk)
        check_snapshot(os.fstat(src.fileno()))
        directory(source.parent)
        check_snapshot(source.lstat())
    regular(dest).chmod(0o755)
    return dest


def files(root):
    for path in sorted(directory(root).iterdir()):
        if not path.name.isprintable() or '\\' in path.name:
            raise ValueError(f"invalid inventory filename: {path!r}")
        if stat.S_ISDIR(path.lstat().st_mode):
            yield from files(path)
        else:
            yield regular(path)


def distribution_modes(root):
    """Make the staged program usable by a different account after installation."""
    # The outer TemporaryDirectory remains 0700 through publication. No source
    # or project directory belongs in this tree.
    directory(root)
    for path in root.iterdir():
        mode = path.lstat().st_mode
        if stat.S_ISDIR(mode):
            distribution_modes(path)
        else:
            regular(path).chmod(0o755 if mode & stat.S_IXUSR else 0o644)
    root.chmod(0o755)


def read_json(path):
    data = json.loads(regular(path).read_text(encoding="utf-8"))
    if not isinstance(data, dict):
        raise ValueError(f"expected a JSON object: {path}")
    return data


def write_json(path, data):
    with path.open('x', encoding='utf-8') as out:
        json.dump(data, out, indent=2, sort_keys=True)
        out.write('\n')


def sign(path, signer, *, library=False):
    if llama.run('lipo', '-archs', regular(path)).split() != ['arm64']:
        raise ValueError(f"expected arm64 only: {path}")
    llama.run('codesign', '--force', '--timestamp=none', '--sign', signer, path)
    llama.run('codesign', '--verify', '--strict', '--all-architectures', regular(path))
    if not library and not os.access(path, os.X_OK):
        raise ValueError(f"not executable after signing: {path}")


def check_identity(runtime, signer, app=None, *, onnx=False):
    # Strict verification alone accepts a mixture of individually valid signatures.
    paths = [runtime / name for name in ('librarian', 'librarian-vision', DYLIB_ROOT)]
    if onnx:
        paths.append(regular(runtime / ORT_ROOT))
    for name in (inference_build.RANKER, llama.SERVER):
        path = runtime / name
        try:
            path.lstat()
        except FileNotFoundError:
            continue
        paths.append(regular(path))
    if app is not None:
        paths.append(app)
    leaf = None
    for path in paths:
        with tempfile.TemporaryDirectory() as tmp:
            command = ['/usr/bin/codesign', '--display', '--verbose=4']
            if signer != '-':
                command.append('--extract-certificates=cert')
            details = subprocess.check_output([*command, path], cwd=tmp, stderr=subprocess.STDOUT)
            if signer == '-':
                if b'Signature=adhoc' not in details.splitlines():
                    raise ValueError(f'expected ad hoc signature: {path}')
            else:
                certificate = regular(Path(tmp).resolve() / 'cert0').read_bytes()
                if not certificate or (leaf is not None and certificate != leaf):
                    raise ValueError(f'inconsistent signing identity: {path}')
                leaf = certificate


def probe(binary, *args, timeout=15):
    with tempfile.TemporaryDirectory() as home:
        env = {"PATH": "/usr/bin:/bin", "HOME": home, "TMPDIR": home,
               "XDG_CONFIG_HOME": home, "XDG_DATA_HOME": home, "NO_COLOR": "1"}
        return subprocess.check_output(
            ['/usr/bin/sandbox-exec', '-p', inference_build.PROFILE, binary, *args],
            env=env, cwd=home, stdin=subprocess.DEVNULL, timeout=timeout, text=True,
        )


def workspace_version():
    with regular(ROOT / 'Cargo.toml').open('rb') as manifest:
        version = tomllib.load(manifest)['workspace']['package']['version']
    if not isinstance(version, str) or not version.strip():
        raise ValueError('invalid Cargo workspace package version')
    return version


def check_mode(binary, rank_only, *, structure=False, paddle=False, readers=()):
    expected = {'rank_only': rank_only, 'cli_rank_only': rank_only,
                'studio_protocol': 1, 'studio_version': workspace_version(),
                'scorer_protocol': 'librarian.rank.v1'}
    # A cold doctor hashes the staged models on the destination volume.
    report = json.loads(probe(binary, 'studio', 'doctor', timeout=120))
    if not isinstance(report, dict):
        raise ValueError('expected a studio doctor JSON object')
    for key, value in expected.items():
        # JSON true and 1.0 compare equal to Python's integer 1.
        if type(report.get(key)) is not type(value) or report[key] != value:
            raise ValueError(f'expected studio doctor {key}={json.dumps(value)}')
    runtime = directory(binary.parent).resolve(strict=True)
    pdfium = report['pdfium']
    if (report.get('rip_ready') is not True or not isinstance(pdfium, dict)
            or pdfium.get('status') != 'bound' or pdfium.get('loadable') is not True
            or report.get('engines_path') != str(runtime / 'engines')
            or pdfium.get('path') != str(regular(runtime / DYLIB_ROOT))):
        raise ValueError('studio doctor did not bind the staged PDFium library')
    if structure:
        # Doctor verifies installed assets without executing the models.
        assets = report.get('structure')
        if not isinstance(assets, dict) or assets.get('installed') is not True:
            raise ValueError('--structure-engines requires studio doctor to report structure.installed=true')
    if paddle:
        ocr = report.get('ocr', {})
        status = ocr.get('paddle') if isinstance(ocr, dict) else None
        if not isinstance(status, dict) or status.get('assets_present') is not True:
            raise ValueError('studio doctor did not find the staged PaddleOCR files')
        optional = status.get('optional_readers')
        if (not isinstance(optional, dict) or optional.get('ready') != sorted(readers)
                or optional.get('invalid') != []):
            raise ValueError('studio doctor did not confirm the requested optional PaddleOCR readers')
    for key, name in (('ranker', inference_build.RANKER), ('llama_server', llama.SERVER)):
        path = runtime / name
        disabled = rank_only and key == 'llama_server'
        present = os.path.lexists(path)
        if present and (disabled or not os.access(regular(path), os.X_OK)):
            raise ValueError(f'unexpected or non-executable sibling: {path}')
        tool = report[key]
        # A disabled server reports null, not the ordinary absent sibling's false.
        if (not isinstance(tool, dict) or tool['sibling_path'] != (None if disabled else str(path))
                or tool['sibling_present'] is not (None if disabled else present)
                or tool['execute_bit'] is not (True if present else None)):
            raise ValueError(f'studio doctor disagrees with staged {name}')
        if key == 'llama_server' and (tool['default_candidate'] != (str(path) if present else None)
                                      or tool['standalone_supported'] is not (not disabled)):
            raise ValueError('unexpected studio doctor server selection')
    return expected


def check_help(binary):
    help_text = probe(binary, '--help')
    commands = set()
    for line in help_text.partition('\nCommands:\n')[2].splitlines():
        if not line.strip() or not line.startswith(' '):
            break
        if line.startswith('  ') and not line.startswith('   '):
            commands.add(line.split()[0])
    if commands - {'help'} != {'rip', 'studio'}:
        raise ValueError(f"expected only Studio commands rip and studio; found {sorted(commands)}")


def stage_pdfium(runtime, source, signer):
    pins = read_json(ROOT / 'crates/librarian-native/src/engine-assets.json')
    pin, = (p for p in pins['platforms'][package.PLATFORMS[TARGET]] if p['folder'] == 'pdfium')
    manifest = read_json(source / 'manifest.json')
    if manifest['asset']['sha256'] != pin['sha256']:
        raise ValueError(f"expected the pinned {pin['name']} archive")
    # Tar entries may start with './'. Never construct a source path from a record.
    expected = {}
    for entry in manifest['files']:
        path = Path(entry['path'])
        name = path.as_posix()
        if path.is_absolute() or '..' in path.parts or name in expected:
            raise ValueError(f"unsafe or duplicate PDFium record: {name}")
        if path.name == 'libpdfium.dylib' and name != DYLIB:
            raise ValueError(f"unexpected PDFium library path: {name}")
        expected[name] = entry['sha256']
    notices = list(files(source / 'licenses'))
    listed = {name for name in expected if name.startswith('licenses/')}
    if not listed or listed != {p.relative_to(source).as_posix() for p in notices}:
        raise ValueError('PDFium licenses missing or inconsistent with manifest')
    dest = runtime / 'engines/pdfium'
    dest.mkdir(parents=True)
    records = []
    for src in [source / 'LICENSE', *notices, source / DYLIB]:
        name = src.relative_to(source).as_posix()
        target = dest / name
        target.parent.mkdir(parents=True, exist_ok=True)
        copy(src, target, text=name != DYLIB)
        sha = llama.digest(target)
        if expected.get(name) != sha:
            raise ValueError(f"missing or mismatched PDFium digest: {name}")
        if name == DYLIB:
            sign(target, signer, library=True)
            sha = llama.digest(target)
        records.append({'path': name, 'sha256': sha, 'bytes': target.stat().st_size})
    write_json(dest / 'manifest.json', {'asset': pin, 'files': records})
    names = {'engines/pdfium/' + record['path'] for record in records}
    names.add('engines/pdfium/manifest.json')
    return {'archive_sha256': pin['sha256'], 'input_sha256': expected[DYLIB], 'sha256': sha}, names


def reader_folders(paddle, requested):
    if requested and not paddle:
        raise ValueError('--paddle-reader requires --paddle-engines')
    if len(set(requested)) != len(requested):
        raise ValueError('select each --paddle-reader only once')
    if set(requested).difference(PADDLE_READERS):
        raise ValueError('unknown --paddle-reader')
    return tuple('rec-' + name for name in PADDLE_READERS if name in requested)


def onnx_plan(*, structure, paddle, readers=()):
    """Select by folder, never by a path supplied by an installed manifest."""
    pins = read_json(ROOT / 'crates/librarian-native/src/engine-assets.json')

    def select(specs, folder, *, multipart=False):
        matches = [spec for spec in specs if spec['folder'] == folder]
        if len(matches) != 1:
            raise ValueError(f'expected one repository pin for {folder}')
        pin = matches[0]
        if ((pin.get('parts') and not multipart) or not isinstance(pin.get('sha256'), str)
                or not re.fullmatch('[0-9a-f]{64}', pin['sha256'])):
            raise ValueError(f'expected a single pinned asset for {folder}')
        return pin

    ort = select(pins['platforms'][package.PLATFORMS[TARGET]], 'onnxruntime')
    members = {'runtimes/osx-arm64/native/libonnxruntime.dylib': ORT_DYLIB,
               'LICENSE': 'LICENSE', 'ThirdPartyNotices.txt': 'ThirdPartyNotices.txt'}
    if ort['archive'] != 'zip' or ort['sha256'] != ORT_ARCHIVE_SHA256 or ort['members'] != members:
        raise ValueError('expected the Microsoft ONNX Runtime 1.22.0 macos-aarch64 archive and members')
    # Hashes of members from the pinned Microsoft archive, before signing.
    yield ort, {
        ORT_DYLIB: ORT_INPUT_SHA256,
        'LICENSE': 'c250d6278f0b47a6439fb7592b08b58a55eb9f535aa49a1db63211c3f982b674',
        'ThirdPartyNotices.txt': 'e00f828e0a33de591a355ae6606d2625f5758da7d2c844db7821c9dd3e3647b6',
    }
    if paddle:
        # Both config files are pinned. In particular the recognizer uses
        # its own alphabet and cannot safely borrow a different YAML file.
        for folder in ('det', 'rec', *readers):
            pin = select(pins['common'], folder, multipart=True)
            parts = pin.get('parts')
            if (pin['archive'] != 'file' or pin['members'] != {'inference.onnx': 'inference.onnx'}
                    or not isinstance(parts, list) or len(parts) != 1
                    or parts[0]['path'] != 'inference.yml'
                    or not re.fullmatch('[0-9a-f]{64}', parts[0]['sha256'])):
                raise ValueError(f'expected a pinned ONNX and YAML pair for {folder}')
            yield pin, {'inference.onnx': pin['sha256'], 'inference.yml': parts[0]['sha256']}
    if not structure:
        return
    for folder in STRUCTURE_MODELS:
        pin = select(pins['structure'], folder)
        original = pin['url'].rsplit('/', 1)[-1]
        if pin['archive'] != 'file' or pin['members'] != {original: 'model.onnx'}:
            raise ValueError(f'expected a single pinned model.onnx for {folder}')
        yield pin, {'model.onnx': pin['sha256']}


def engine_manifest(source, pin, required):
    # Check names as stored, including case on case-insensitive volumes.
    names = {'manifest.json'} | {name.split('/')[0] for name in required}
    if {p.name for p in directory(source).iterdir()} != names:
        raise ValueError(f'expected only {sorted(names)} in {source}')
    if 'lib' in names and {p.name for p in directory(source / 'lib').iterdir()} != {Path(ORT_DYLIB).name}:
        raise ValueError(f'expected only {ORT_DYLIB} under {source}/lib')
    path = regular(source / 'manifest.json')

    def unique(pairs):
        obj = dict(pairs)
        if len(obj) != len(pairs):
            raise ValueError(f'duplicate JSON key in {path}')
        return obj

    info = path.lstat()
    if not 0 < info.st_size <= 64 * 1024:
        raise ValueError(f'expected a nonempty engine manifest up to 64 KiB: {path}')
    data = b''.join(file_chunks(path, info))
    try:
        manifest = json.loads(data.decode('utf-8'), object_pairs_hook=unique)
    except (ValueError, RecursionError) as exc:
        raise ValueError(f'invalid engine manifest: {path}: {exc}') from exc
    if (not isinstance(manifest, dict) or set(manifest) != {'asset', 'files'}
            or manifest['asset'] != pin):
        raise ValueError(f'expected the current repository pin for {pin["name"]} in {path}')
    files = manifest['files']
    if not isinstance(files, list) or len(files) != len(required):
        raise ValueError(f'expected exactly {sorted(required)} in {path}')
    records = {}
    for record in files:
        if not isinstance(record, dict) or set(record) != {'path', 'sha256', 'bytes'}:
            raise ValueError(f'expected path, sha256 and bytes for each file in {path}')
        name = record['path']
        if not isinstance(name, str) or name not in required or name in records:
            raise ValueError(f'unexpected or duplicate file in {path}, expected {sorted(required)}')
        if type(record['bytes']) is not int or record['bytes'] <= 0:
            raise ValueError(f'invalid byte count for {name} in {path}')
        if not isinstance(record['sha256'], str) or not re.fullmatch('[0-9a-f]{64}', record['sha256']):
            raise ValueError(f'invalid SHA-256 for {name} in {path}')
        if record['sha256'] != required[name]:
            raise ValueError(f'expected the pinned original {name} digest in {path}')
        records[name] = record
    return records


def stage_onnx(runtime, structure, paddle, signer, *, readers=()):
    engines = directory(runtime / 'engines')
    plan = onnx_plan(structure=structure is not None, paddle=paddle is not None, readers=readers)
    # Both readers use the same pinned runtime. Only stage and sign it once.
    common = structure if structure is not None else paddle
    available = {source: {p.name for p in directory(source).iterdir()}
                 for source in (structure, paddle) if source is not None}
    build = {}
    hashes = {}
    remaining = RUNTIME_LIMIT
    for pin, required in plan:
        folder = pin['folder']
        source = paddle if folder in ('det', 'rec', *readers) else common
        if folder not in available[source]:
            raise ValueError(f'missing required engine {folder} in {source}')
        installed = source / folder
        records = engine_manifest(installed, pin, required)
        dest = engines / folder
        dest.mkdir()
        staged = []
        for name, original in required.items():
            record = records[name]
            remaining -= record['bytes']
            if remaining < 0:
                raise ValueError(f'Runtime size limit exceeded at {folder}/{name}')
            target = dest / name
            target.parent.mkdir(exist_ok=True)
            copy(installed / name, target, text=name in ('LICENSE', 'ThirdPartyNotices.txt'), expected_bytes=record['bytes'])
            sha = llama.digest(target)
            if sha != record['sha256']:
                raise ValueError(f'installed engine digest mismatch: {folder}/{name}')
            if name == ORT_DYLIB:
                sign(target, signer, library=True)
                sha = llama.digest(target)
                build[folder] = {'archive_sha256': pin['sha256'], 'input_sha256': original, 'sha256': sha}
            elif name in ('inference.onnx', 'inference.yml'):
                build.setdefault(folder, {})[name] = {'sha256': sha, 'bytes': record['bytes']}
            elif name == 'model.onnx':
                build[folder] = {'sha256': sha, 'bytes': record['bytes']}
            staged.append({'path': name, 'sha256': sha, 'bytes': regular(target).stat().st_size})
            hashes[target.relative_to(runtime).as_posix()] = sha
        manifest = dest / 'manifest.json'
        write_json(manifest, {'asset': pin, 'files': staged})
        hashes[manifest.relative_to(runtime).as_posix()] = llama.digest(manifest)
    return build, hashes


def stage_executable(runtime, source, name, record, signer):
    # llama.inspect selects MH_EXECUTE and dyld checks by basename. Inspect
    # the exact private copy under that name, then move it without replacement.
    with tempfile.TemporaryDirectory(dir=runtime) as scratch:
        staged = copy(source / name, Path(scratch) / llama.SERVER, executable=True)
        original = llama.digest(staged)
        if original != record['sha256']:
            raise ValueError(f'{name} digest mismatch')
        _, image = llama.inspect(staged, ['arm64'])
        if not all(llama.system(dep) for dep in image.loads) or any(
                r.rstrip('/') + '/' not in llama.SYSTEM and not llama.system(r.rstrip('/'))
                for r in image.rpaths):
            raise ValueError(f'non-system {name} dependency or search path')
        installed = runtime / name
        llama.publish(staged, installed)
    sign(installed, signer)
    return {'input_sha256': original, 'sha256': llama.digest(installed)}


def stage_inference(runtime, source, signer, *, rank_only=False):
    manifest = read_json(source / 'manifest.json')
    build = read_json(source / 'build.json')
    if (manifest['bundle_revision'] != 1 or manifest['executable'] != llama.SERVER
            or manifest['architectures'] != ['arm64'] or manifest['closure_mode'] != 'static-only'):
        raise ValueError('expected a static-only arm64 llama-server bundle')
    if (build['revision'] != inference_build.PIN
            or sorted(build['options']) != sorted(inference_build.OPTIONS)):
        raise ValueError('inference revision or options differ from build_mac_inference.py')
    ranker = inference_build.RANKER
    allowed = (llama.SERVER, ranker)
    records = {}
    for record in manifest['files']:
        name = record['name']
        if name not in allowed or name in records:
            raise ValueError(f'unexpected or duplicate inference record: {name!r}')
        records[name] = record
    # Reject case aliases even on case-insensitive volumes, and never pick up
    # an unlisted sibling from an operator's legacy installation.
    names = {p.name for p in source.iterdir() if p.name.casefold() in allowed}
    if llama.SERVER not in records or names != set(records):
        raise ValueError('inference executable names disagree with manifest')
    if ('ranker' in build) != (ranker in records):
        raise ValueError('inconsistent inference ranker metadata')
    if rank_only and ranker not in records:
        raise ValueError('rank-only requires a build with librarian-rank')
    result = {'revision': inference_build.PIN, 'options': inference_build.OPTIONS,
              'closure_mode': 'static-only'}
    if ranker in records:
        source_sha = llama.digest(regular(ROOT / 'tools/rank.cpp'))
        if (build['ranker']['name'] != ranker
                or build['ranker']['source_sha256'] != source_sha
                or records[ranker]['sha256'] == records[llama.SERVER]['sha256']):
            raise ValueError('expected a distinct ranker built from the current rank.cpp')
        result['ranker'] = stage_executable(runtime, source, ranker, records[ranker], signer)
        result['ranker']['source_sha256'] = source_sha
    if not rank_only:
        result.update(stage_executable(runtime, source, llama.SERVER, records[llama.SERVER], signer))
    for name in NOTICES:
        copy(source / 'licenses' / name, runtime / 'licenses' / name, text=True)
    return result


def documentation(runtime):
    names = {'licenses/NotoSans-LICENSE.txt', 'licenses/12dicts-README.md', 'RUST-LICENSES.txt'}
    for name in ('LICENSE', 'NOTICE', 'Cargo.lock', 'docs/RUST_FOUNDATION.md',
                 'docs/PARSING_FOUNDATION.md', 'docs/THIRD_PARTY.md', 'docs/PDF_STUDIO.md',
                 'docs/STUDIO_OFFLINE.md', 'docs/STUDIO_SESSION.md', 'docs/STUDIO_MAC.md'):
        dest = 'README.md' if name == 'docs/RUST_FOUNDATION.md' else Path(name).name
        names.add(dest)
        copy(ROOT / name, runtime / dest)
    licenses = runtime / 'licenses'
    licenses.mkdir()
    for src in files(ROOT / 'docs/licenses'):
        dest = licenses / src.relative_to(ROOT / 'docs/licenses')
        names.add(dest.relative_to(runtime).as_posix())
        dest.parent.mkdir(parents=True, exist_ok=True)
        copy(src, dest)
    copy(ROOT / 'crates/librarian-native/resources/NotoSans-LICENSE.txt', licenses / 'NotoSans-LICENSE.txt')
    copy(ROOT / 'crates/librarian-core/data/README.md', licenses / '12dicts-README.md')
    previous = os.environ.get('CARGO_NET_OFFLINE')
    os.environ['CARGO_NET_OFFLINE'] = 'true'
    try:
        package.rust_licenses(runtime / 'RUST-LICENSES.txt', target=TARGET)
    finally:
        if previous is None:
            del os.environ['CARGO_NET_OFFLINE']
        else:
            os.environ['CARGO_NET_OFFLINE'] = previous
    return names


def runtime_digests(runtime, expected):
    """Walk only the planned tree, with RuntimeInventory.swift's startup budgets."""
    folders = {str(parent) for name in expected for parent in Path(name).parents}
    commands = {'librarian', 'librarian-vision', inference_build.RANKER, llama.SERVER}
    remaining = RUNTIME_LIMIT
    entries = 4096
    hashes = {}

    def visit(folder, depth):
        nonlocal remaining, entries
        for path in directory(folder).iterdir():
            entries -= 1
            name = path.relative_to(runtime).as_posix()
            if (entries < 0 or depth > 16 or len(name.encode('utf-8')) > 1024
                    or not name.isprintable() or name.startswith(' ') or ':' in name or '\\' in name):
                raise ValueError(f'invalid or excessive Runtime entry: {name!r}')
            info = path.lstat()
            if stat.S_ISDIR(info.st_mode) and name in folders:
                visit(path, depth + 1)
                continue
            if name not in expected or name in hashes:
                raise ValueError(f'unexpected Runtime entry: {name}')
            regular(path)
            size = info.st_size
            if name == 'SHA256SUMS':
                limit = 256 * 1024
            elif name == 'build.json':
                limit = 64 * 1024
            else:
                limit = remaining
                remaining -= size
            if not 0 <= size <= limit:
                raise ValueError(f'Runtime size limit exceeded at {name}')
            if name in commands and (not size or not os.access(path, os.X_OK)):
                raise ValueError(f'empty or non-executable Runtime command: {name}')
            if name in (DYLIB_ROOT, ORT_ROOT) and not size:
                raise ValueError(f'empty Runtime library: {name}')
            digest = hashlib.sha256()
            for chunk in file_chunks(path, info):
                digest.update(chunk)
            hashes[name] = digest.hexdigest()

    visit(runtime, 0)
    missing = expected - hashes.keys()
    if missing:
        raise ValueError(f'missing Runtime file: {min(missing)}')
    return hashes


def verify_runtime(runtime, sealed):
    actual = runtime_digests(runtime, set(sealed))
    for name, digest in sealed.items():
        if actual[name] != digest:
            raise ValueError(f'Runtime changed after inventory: {name}')


def stage_runtime(runtime: Path, binary: Path, pdfium: Path, inference: Path | None,
                  signer: str = '-', *, rank_only: bool = False,
                  structure_engines: Path | None = None,
                  paddle_engines: Path | None = None,
                  paddle_readers=()) -> dict[str, str]:
    """Populate a private directory. Retain the returned digests across outer signing."""
    if sys.platform != 'darwin' or platform.machine() != 'arm64':
        raise ValueError('use native arm64 Python on macOS')
    runtime = directory(runtime)
    if stat.S_IMODE(runtime.stat().st_mode) != 0o700 or any(runtime.iterdir()):
        raise ValueError('runtime must be an empty 0700 directory')
    if not signer.strip():
        raise ValueError("supply an identity or '-' for ad hoc signing")
    if rank_only and inference is None:
        raise ValueError('--rank-only requires --inference')
    structure_engines = engine_source(structure_engines, runtime)
    paddle_engines = engine_source(paddle_engines, runtime)
    structure = structure_engines is not None
    paddle = paddle_engines is not None
    readers = reader_folders(paddle, paddle_readers)
    cli = copy_cli(binary, runtime / 'librarian')
    sign(cli, signer)
    check_help(cli)
    worker = runtime / 'librarian-vision'
    package.compile_swift(regular(ROOT / package.VISION_SOURCE), worker, 'arm64')
    sign(worker, signer)
    names = documentation(runtime)
    names.update({'librarian', 'librarian-vision', 'build.json'})
    digests = {'librarian': llama.digest(cli), 'librarian-vision': llama.digest(worker)}
    library, assets = stage_pdfium(runtime, directory(pdfium), signer)
    names.update(assets)
    digests[DYLIB_ROOT] = library['sha256']
    build = {'target': TARGET, 'binary_sha256': digests['librarian'],
             'vision': {'minimum_system': package.MINIMUM_SYSTEM, 'sha256': digests['librarian-vision']},
             'pdfium': library}
    if structure or paddle:
        installed, hashes = stage_onnx(runtime, structure_engines, paddle_engines, signer, readers=readers)
        if structure:
            build['structure'] = {k: installed[k] for k in ('onnxruntime', *STRUCTURE_MODELS)}
        if paddle:
            build['paddle'] = {k: installed[k] for k in ('onnxruntime', 'det', 'rec', *readers)}
        digests.update(hashes)
    if inference is not None:
        tools = stage_inference(runtime, directory(inference), signer, rank_only=rank_only)
        build['inference'] = tools
        names.update('licenses/' + name for name in NOTICES)
        if 'ranker' in tools:
            digests[inference_build.RANKER] = tools['ranker']['sha256']
        if not rank_only:
            digests[llama.SERVER] = tools['sha256']
    names.update(digests)
    build.update(check_mode(cli, rank_only, structure=structure, paddle=paddle, readers=readers))
    check_identity(runtime, signer, onnx=structure or paddle)
    if rank_only:
        build['fallback'] = 'STUDIO_OFFLINE.md'
    write_json(runtime / 'build.json', build)
    sealed = runtime_digests(runtime, names)
    for name, digest in digests.items():
        if sealed[name] != digest:
            raise ValueError(f'Runtime file changed before inventory: {name}')
    # Pin the generated bytes independently of the on-disk manifest. A later
    # signature must not silently bless a rewritten file and matching sums.
    sums = ''.join(f'{sealed[name]}  {name}\n' for name in sorted(sealed, key=Path)).encode('utf-8')
    if len(sums) > 256 * 1024:
        raise ValueError('Runtime/SHA256SUMS exceeds 256 KiB')
    with (runtime / 'SHA256SUMS').open('xb') as out:
        out.write(sums)
    sealed['SHA256SUMS'] = hashlib.sha256(sums).hexdigest()
    verify_runtime(runtime, sealed)
    return sealed


def add_rank_only(parser):
    parser.add_argument('--rank-only', action='store_true',
                        help='require the rank-only Studio CLI and --inference; ship only the GGUF ranker for inference')


def add_engine_options(parser):
    parser.add_argument('--paddle-engines', type=Path, metavar='PATH',
                        help='include the pinned PP-OCRv6 small detector and recognizer from an offline '
                             'engines directory, with ONNX Runtime')
    parser.add_argument('--paddle-reader', action='append', default=[], choices=PADDLE_READERS,
                        help='stage one installed recognizer and its dictionary from --paddle-engines. '
                             'Repeat for more. Default is the base reader alone.')
    parser.add_argument('--structure-engines', type=Path, metavar='PATH',
                        help='include ONNX Runtime and the layout and table models from the unmodified '
                             'offline engines directory created by librarian engines install --structure')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--output', type=Path, required=True, metavar='NEWDIR')
    parser.add_argument('--binary', type=Path, required=True, help='compiled librarian-studio')
    parser.add_argument('--pdfium', type=Path, required=True, help='installed PDFium directory')
    parser.add_argument('--inference', type=Path, help='static build_mac_inference.py bundle with notices and build.json')
    parser.add_argument('--identity', default='-', help='codesign identity (default: ad hoc)')
    add_rank_only(parser)
    add_engine_options(parser)
    args = parser.parse_args()
    try:
        output = new_output(args.output, args.structure_engines, args.paddle_engines)
        with tempfile.TemporaryDirectory(prefix='.studio-', dir=output.parent) as tmp:
            runtime = Path(tmp) / 'runtime'
            runtime.mkdir(mode=0o700)
            stage_runtime(runtime, args.binary, args.pdfium, args.inference, args.identity,
                          rank_only=args.rank_only, structure_engines=args.structure_engines,
                          paddle_engines=args.paddle_engines,
                          paddle_readers=args.paddle_reader)
            distribution_modes(runtime)
            llama.publish(runtime, output)
        print(output)
    except (OSError, RuntimeError, ValueError, TypeError, KeyError, IndexError, subprocess.SubprocessError) as exc:
        parser.exit(1, f'{parser.prog}: {exc}\n')


if __name__ == '__main__':
    main()
