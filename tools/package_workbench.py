#!/usr/bin/env python3
"""Build a local Librarian Studio candidate on native arm64 macOS (Python 3.11+).

Use stable local inputs, a populated Cargo cache and a private output parent.
"""

import argparse
import plistlib
import subprocess
import tempfile
from pathlib import Path

if __package__:
    from . import package_studio as studio
else:
    import package_studio as studio


NAME = 'Librarian Studio'
IDENTIFIER = 'com.nampara.librarian.studio'
PROJECT = IDENTIFIER + '.project'
SOURCE = studio.ROOT / 'apps/librarian-studio'
ICON = studio.ROOT / 'apps/macos/Support/AppIcon.icns'


def write_info(contents):
    info = {
        'CFBundleInfoDictionaryVersion': '6.0',
        'CFBundlePackageType': 'APPL',
        'CFBundleIdentifier': IDENTIFIER,
        'CFBundleName': NAME,
        'CFBundleDisplayName': NAME,
        'CFBundleExecutable': NAME,
        'CFBundleIconFile': ICON.name,
        'CFBundleShortVersionString': studio.workspace_version(),
        'CFBundleVersion': '1',
        'LSMinimumSystemVersion': '14.0',
        'NSPrincipalClass': 'NSApplication',
        'NSHighResolutionCapable': True,
        'NSRequiresAquaSystemAppearance': False,
        'CFBundleDocumentTypes': [
            {
                'CFBundleTypeName': 'PDF',
                'CFBundleTypeRole': 'Viewer',
                'LSHandlerRank': 'Alternate',
                'LSItemContentTypes': ['com.adobe.pdf'],
            },
            {
                'CFBundleTypeName': 'Librarian Project',
                'CFBundleTypeRole': 'Editor',
                'LSHandlerRank': 'Alternate',
                'LSItemContentTypes': [PROJECT],
                'LSTypeIsPackage': True,
            },
        ],
        'UTExportedTypeDeclarations': [{
            'UTTypeIdentifier': PROJECT,
            'UTTypeDescription': 'Librarian Project',
            'UTTypeConformsTo': ['com.apple.package'],
            'UTTypeTagSpecification': {'public.filename-extension': ['librarian']},
        }],
    }
    with (contents / 'Info.plist').open('xb') as out:
        plistlib.dump(info, out)


def inputs(folder, suffixes):
    return [studio.regular(path) for path in sorted(studio.directory(folder).iterdir())
            if not path.name.startswith('.') and path.suffix in suffixes]


def compile_app(target, debug, rank_only):
    sources = inputs(SOURCE, {'.swift'})
    if SOURCE / 'main.swift' not in sources:
        raise ValueError(f'missing main.swift in {SOURCE}')
    defines = ['-D', 'RANK_ONLY'] if rank_only else []
    optimization = ['-Onone'] if debug else ['-O', '-whole-module-optimization']
    subprocess.run([
        'xcrun', '--sdk', 'macosx', 'swiftc', '-j', '1', '-swift-version', '5',
        '-target', 'arm64-apple-macosx14.0', '-module-name', 'LibrarianStudio',
        *defines, *optimization, '-framework', 'AppKit', '-framework', 'WebKit',
        '-framework', 'UniformTypeIdentifiers', *sources, '-o', target,
    ], check=True)


def stage_app(app, args):
    app = studio.new_output(app, args.structure_engines, args.paddle_engines)
    contents = app / 'Contents'
    macos = contents / 'MacOS'
    resources = contents / 'Resources'
    web = resources / 'Web'
    runtime = resources / 'Runtime'
    macos.mkdir(parents=True)
    web.mkdir(parents=True)
    runtime.mkdir(mode=0o700)
    write_info(contents)
    studio.copy(ICON, resources / ICON.name)
    assets = inputs(SOURCE / 'Web', {'.html', '.css', '.js'})
    if not any(path.suffix == '.html' for path in assets):
        raise ValueError('missing Studio Web HTML')
    for path in assets:
        studio.copy(path, web / path.name)

    # Keep compiler side products outside the bundle. Runtime signs and verifies
    # its own code before hashing it; signing it again would invalidate the inventory.
    built = app.parent / 'LibrarianStudio'
    compile_app(built, args.debug, args.rank_only)
    executable = studio.copy(built, macos / NAME, executable=True)
    sealed = studio.stage_runtime(runtime, args.binary, args.pdfium, args.inference, args.identity,
                                  rank_only=args.rank_only, structure_engines=args.structure_engines,
                                  paddle_engines=args.paddle_engines,
                                  paddle_readers=args.paddle_reader)
    studio.sign(executable, args.identity)
    subprocess.run(['codesign', '--force', '--timestamp=none', '--sign', args.identity, app],
                   check=True)
    # Include the signature resources created with the builder's umask.
    studio.distribution_modes(app)
    subprocess.run(['codesign', '--verify', '--deep', '--strict', '--all-architectures', app],
                   check=True)
    studio.check_identity(runtime, args.identity, app, onnx=args.structure_engines is not None or args.paddle_engines is not None)
    studio.verify_runtime(runtime, sealed)
    with studio.regular(contents / 'Info.plist').open('rb') as stream:
        version = plistlib.load(stream)['CFBundleShortVersionString']
    if version != studio.read_json(runtime / 'build.json')['studio_version']:
        raise ValueError('signed app and Runtime versions differ')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--output', type=Path, required=True, metavar='NEW.app')
    parser.add_argument('--binary', type=Path, required=True, help='compiled librarian-studio')
    parser.add_argument('--pdfium', type=Path, required=True, help='installed PDFium directory')
    parser.add_argument('--inference', type=Path, help='static build_mac_inference.py bundle')
    parser.add_argument('--identity', default='-', help='codesign identity (default: ad hoc)')
    parser.add_argument('--debug', action='store_true', help='compile Studio with -Onone')
    studio.add_rank_only(parser)
    studio.add_engine_options(parser)
    args = parser.parse_args()
    if args.rank_only and args.inference is None:
        parser.error('--rank-only requires --inference')
    if args.output.suffix != '.app':
        parser.error('--output must name a new .app bundle')
    try:
        output = studio.new_output(args.output, args.structure_engines, args.paddle_engines)
        # Stage on the destination volume. Darwin RENAME_EXCL also protects
        # an empty directory created after the early existence check.
        with tempfile.TemporaryDirectory(prefix='.workbench-', dir=output.parent) as tmp:
            app = Path(tmp) / (NAME + '.app')
            stage_app(app, args)
            studio.llama.publish(app, output)
        print(output)
    except (OSError, RuntimeError, ValueError, TypeError, KeyError, IndexError,
            subprocess.SubprocessError) as exc:
        parser.exit(1, f'{parser.prog}: {exc}\n')


if __name__ == '__main__':
    main()
