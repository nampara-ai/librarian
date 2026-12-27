#!/usr/bin/env python3
"""Measure offline Studio imports and reading exports. Score both copies with:

python3 tools/bench/benchmark.py --librarian BIN --bench BENCH --out SCORES --studio-run OUT --upstream-evaluator BENCH/src/evaluator.py

OUT/md and OUT/text copy edition.md and text.md unchanged from the same export.
Image references are checked in the complete export. Neither scoring folder
includes assets. Never inspect holdouts singly.
"""
import argparse
import json
import math
import re
import subprocess
import sys
import tempfile
import time
from collections import Counter
from pathlib import Path
from statistics import median

sys.path.insert(0, str(Path(__file__).resolve().parent))
import benchmark
import run_guard as guard


class Failure(Exception):
    """Only fixed diagnostic categories may leave the per-document loop."""


def require(ok, reason):
    if not ok:
        raise Failure(reason)


def count(value):
    require(type(value) is int and value >= 0, 'invalid count')
    return value


def invoke(command, cwd, timeout, times, stage):
    start = time.perf_counter()
    try:
        result = subprocess.run(command, cwd=cwd, stdin=subprocess.DEVNULL,
                                capture_output=True, timeout=timeout)
    except subprocess.TimeoutExpired:
        raise Failure(stage + ' timeout') from None
    finally:
        times[stage] = time.perf_counter() - start
    if result.returncode != 0:
        # Coarse failure modes only. Never expose diagnostic text or IDs.
        if stage == 'export' and b'panicked' not in result.stderr and any(message in result.stderr for message in (
                b'for redaction marks, covered text or missing annotation checks. Affected pages include',
                b'contains a reading obscured by a later fill. Inspect the PDF and import it into a new project')):
            raise Failure('export publication refused')
        for pattern, reason in [(b"panicked", "panic"), (b"Check the source crop", "crop"),
                                (b"Missing image source", "missing source rectangle"),
                                (b"accounting", "accounting"), (b"cannot find pdfium", "PDFium missing"),
                                (b"Stale revision", "stale"), (b"Source changed", "changed source"),
                                (b"hash", "digest"), (b"revision", "revision"),
                                (b"project", "project verification"), (b"render", "rendering")]:
            if pattern in result.stderr:
                raise Failure(stage + " " + reason)
        raise Failure(stage + (' signal' if result.returncode < 0 else ' nonzero exit'))
    try:
        return json.loads(result.stdout)
    except ValueError:
        raise Failure(stage + ' invalid JSON') from None


def evidence(project, rip, pdf, reader):
    data = json.loads((project / 'blocks.json').read_bytes())
    require(data['schema'] == 'librarian.blocks.v1', 'unsupported evidence schema')
    source = data['source']
    require(source['name'] == pdf.name and source['bytes'] == pdf.stat().st_size
            and source['blake3'] == rip['source_blake3'], 'source mismatch')
    pages, coverage, stats = data['input']['pages'], data['coverage'], data['stats']
    require(0 < len(pages) == len(coverage) == count(stats['pages']) == count(rip['pages']),
            'page coverage mismatch')
    require(len(data['blocks']) == count(rip['blocks']) and len(data['findings']) == count(rip['findings']),
            'rip totals mismatch')
    totals = Counter(pages=len(pages), blocks=rip['blocks'], visible=count(rip['visible']),
                     findings=rip['findings'], words=count(stats['words']))
    attempted = rip['local_ocr_pages']
    require(isinstance(attempted, list) and all(1 <= count(n) <= len(pages) for n in attempted)
            and attempted == sorted(set(attempted)), 'invalid local OCR pages')
    if attempted:
        require(reader and rip['reader'] == reader.replace('-', '_'), 'unexpected OCR reader')
    else:
        require(rip['reader'] is None, 'unexpected OCR reader')
    # A read can return no new words, or only corroborate native text.
    read_pages = set(attempted)
    if reader:
        totals.update(local_ocr_pages=len(read_pages), supplied_ocr_pages=0)
    covered = []
    complete = True
    seen = {}
    for n, (page, row) in enumerate(zip(pages, coverage, strict=True), 1):
        require(count(page['number']) == n == count(row['page']) and isinstance(page['words'], list),
                'invalid page evidence')
        # Keep the internal exception narrower than the product switch.
        # Never grant it for actual redaction marks or an incomplete survey.
        overlays = row.get('overlays') or {}
        if overlays.get('complete') is not True or count(overlays['redactions']):
            complete = False
        size = len(page['words'])
        seen[n] = bytearray(size)
        parts = {key: count(row[key]) for key in ('native', 'embedded', 'excluded', 'local')}
        observed = dict.fromkeys(parts, 0)
        for word in page['words']:
            origin = word['origin']
            require(origin in ('native', 'ocr_layer', 'ocr'), 'unexpected word origin')
            if origin == 'ocr' or word.get('corroborated'):
                require(n in read_pages, 'unreported OCR page')
            if word.get('excluded') == 'covered' and (not covered or covered[-1] != n):
                covered.append(n)
            if word.get('excluded') is not None:
                observed['excluded'] += 1
            elif origin == 'ocr':
                observed['local'] += 1
            elif word.get('hidden') or origin == 'ocr_layer':
                observed['embedded'] += 1
            else:
                observed['native'] += 1
        require(sum(parts.values()) == size and observed == parts, 'word coverage mismatch')
        if parts['local']:
            totals['supplied_ocr_pages'] += 1
        totals.update(parts)
        totals['unexamined_regions'] += count(row['unexamined_regions'])
    require(sum(map(len, seen.values())) == totals['words'] == count(rip['words']), 'word total mismatch')

    # reconstruct.rs assigns pN-eI before Studio adds derived views (indices,
    # list fragments, etc.). Original elements can be on *any* layer. Tables
    # own words via cells, not a second time via the enclosing element.
    originals = set()
    for block in data['blocks']:
        match = re.fullmatch(r'p([0-9]+)-e[0-9]+', block['id'])
        if not match:
            continue
        n = count(block['page'])
        require(n in seen and int(match[1]) == n and block['id'] not in originals, 'invalid parser element')
        originals.add(block['id'])
        slots = seen[n]
        for owner in block.get('cells') or [block]:
            for slot in owner.get('words', []):
                require(count(slot) < len(slots), 'out-of-range evidence reference')
                require(not slots[slot], 'duplicated evidence word')
                slots[slot] = 1
    require(len(originals) == count(stats['elements']), 'incomplete parser elements')
    require(not any(0 in slots for slots in seen.values()), 'unassigned evidence word')
    require(count(stats['unassigned_words']) == count(stats['duplicated_words']) == 0
            and count(stats['chars_in']) == count(stats['chars_out']) + count(stats['hyphens_removed']),
            'parser accounting failure')
    totals['words_exactly_once'] = totals['words']
    totals['verified_documents'] = 1
    return totals, covered, complete


def reading(folder, rip, exported, covered):
    path = folder / 'edition.md'
    receipt = json.loads((folder / 'receipt.json').read_bytes())
    require(Path(exported['output']) == path and receipt['edition'] == 'reading', 'wrong export')
    for key in ('source_blake3', 'revision', 'sequence'):
        require(rip[key] == exported['version'][key] == receipt[key], 'revision mismatch')
    internal = bool(covered)
    require(exported['sensitive_copy'] is receipt['sensitive_copy'] is internal,
            'internal copy status mismatch')
    for pages in (exported['sensitive_pages'], receipt['coverage']['sensitive_pages']):
        require(pages == covered and all(count(n) for n in pages), 'sensitive page mismatch')
    images = count(exported['images'])
    blank = receipt['likely_blank_images_retained_in_assets']
    crops = receipt['source_crops']
    require(isinstance(crops, dict) and isinstance(blank, list) and set(blank) <= crops.keys()
            and images == count(receipt['images']) == len(crops), 'image receipt mismatch')
    omitted = receipt['coverage']['pictures_omitted_from_text']
    require(isinstance(omitted, list) and len(omitted) == images and set(omitted) == crops.keys(),
            'text picture receipt mismatch')
    index = folder / 'text.md'
    require(not folder.is_symlink() and all(not p.is_symlink() and p.is_file() for p in (path, index)),
            'missing or invalid export Markdown')
    index_raw = index.read_bytes()
    index_raw.decode('utf-8')
    raw = path.read_bytes()
    text = raw.decode('utf-8')
    # Studio escapes brackets and backslashes in labels. Compare destinations
    # as strings; never open a path supplied by document text.
    refs = re.findall(r'!\[(?:\\.|[^\\\]])*\]\(([^)\n]*)\)', text)
    expected = Counter(f'assets/{key}.png' for key in crops.keys() - set(blank))
    require(Counter(refs) == expected, 'broken or missing reading image reference')
    assets = folder / 'assets'
    require(not assets.is_symlink(), 'invalid assets folder')
    for key in crops:
        require(re.fullmatch(r'[A-Za-z0-9_-]+', key), 'invalid asset name')
        asset = assets / (key + '.png')
        require(not asset.is_symlink() and asset.is_file(), 'missing export image')
        with asset.open('rb') as stream:
            require(stream.read(8) == b'\x89PNG\r\n\x1a\n', 'invalid export image')
    counts = Counter(sensitive_documents=int(internal), sensitive_pages=len(covered),
                     images=images, image_references=len(refs), markdown_bytes=len(raw),
                     empty_editions=int(not text.strip()))
    return {'md': raw, 'text': index_raw}, counts


def measure(args, out, pdf):
    times = {}
    totals = Counter()
    error = None
    start = time.perf_counter()
    with tempfile.TemporaryDirectory(dir=out, prefix='studio-') as scratch:
        root = Path(scratch)
        project, folder = root / 'input.librarian', root / 'export'
        base = [args.librarian]
        if not args.standalone:
            base.extend(['--library', args.workspace or root / 'library'])
        base.append('--json')
        command = base + ['rip', pdf, '--output', project, '--ocr', args.ocr]
        if args.reader:
            command.extend(['--reader', args.reader])
        if args.pdfium:
            command.extend(['--pdfium', args.pdfium])
        stage = 'import evidence'
        try:
            rip = invoke(command, root, args.timeout, times, 'rip')
            require(Path(rip['project']) == project, 'unexpected import')
            imported, covered, complete = evidence(project, rip, pdf, args.reader)
            totals.update(imported)
            stage = 'reading export'
            command = base + ['studio', 'export', project, '--output', folder]
            if args.sensitive_copy and covered and complete:
                command.append('--sensitive-copy')
            exported = invoke(command, root, args.timeout, times, 'export')
            # If a reader unexpectedly publishes, never score a disallowed copy.
            require(complete and (not covered or args.sensitive_copy), 'unexpected publication')
            copies, counts = reading(folder, rip, exported, covered)
            totals.update(counts)
        except Failure as exc:
            error = str(exc)
        except (OSError, ValueError, KeyError, TypeError, AttributeError, RecursionError):
            error = 'missing or invalid ' + stage
        if error is None:
            for directory, raw in copies.items():
                with (out / directory / (pdf.stem + '.md')).open('xb') as stream:
                    stream.write(raw)
    times['end_to_end'] = time.perf_counter() - start
    return int(pdf.stem) % 2, times, totals, error


def summarize(rows):
    totals, failures = Counter(), Counter()
    for _, _, counts, error in rows:
        totals.update(counts)
        if error:
            failures[error] += 1
    seconds = {}
    for key in ('rip', 'export', 'end_to_end'):
        values = sorted(times[key] for _, times, _, _ in rows if key in times)
        # Do not expose a single isolated measurement as a distribution.
        if len(values) >= 2:
            seconds[key] = dict(count=len(values), total=sum(values), median=median(values),
                                p95=values[math.ceil(.95 * len(values)) - 1])
    return dict(attempted=len(rows), saved=len(rows) - sum(failures.values()),
                failures=failures, totals=totals, seconds=seconds)


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument('--librarian', required=True)
    ap.add_argument('--bench', required=True, type=Path)
    ap.add_argument('--out', required=True, type=Path)
    ap.add_argument('--pdfium', type=Path, help='explicit library for rip only')
    cli = ap.add_mutually_exclusive_group()
    cli.add_argument('--workspace', type=Path, help='existing read-only engine lookup root for both commands')
    cli.add_argument('--standalone', action='store_true', help='use the standalone Studio CLI without --library')
    ap.add_argument('--ocr', choices=('off', 'missing'), default='off')
    ap.add_argument('--reader', choices=('vision', 'vision-fast'),
                    help='required for missing OCR; needs macOS and the sibling librarian-vision executable')
    ap.add_argument('--sensitive-copy', action='store_true',
                    help='public benchmark only, permit internal copies for covered words on fully checked inputs without redaction marks')
    ap.add_argument('--timeout', type=int, default=300, help='seconds per CLI invocation')
    args = ap.parse_args()
    if args.timeout <= 0 or args.out.exists() or args.out.is_symlink() or '..' in args.out.parts:
        ap.error('use a positive timeout and a new output path without parent traversal')
    if (args.ocr == 'missing') != bool(args.reader):
        ap.error('use --ocr missing and --reader together')
    args.librarian = benchmark.executable(args.librarian)
    inputs = [args.librarian]
    if args.reader:
        if sys.platform != 'darwin':
            ap.error('Vision requires macOS')
        # Match Vision::start: sibling of current_exe, not of a launcher symlink.
        args.librarian = args.librarian.resolve(strict=True)
        helper = args.librarian.with_name('librarian-vision')
        if helper.is_symlink() or not helper.is_file():
            ap.error('expected a regular sibling librarian-vision executable')
        inputs.extend([args.librarian, benchmark.executable(helper)])
    if args.workspace:
        args.workspace = args.workspace.resolve(strict=True)
        if not args.workspace.is_dir():
            ap.error('expected a staged workspace directory')
        inputs.append(args.workspace)
    if args.pdfium:
        args.pdfium = args.pdfium.resolve(strict=True)
        if not args.pdfium.is_file():
            ap.error('expected a PDFium library file')
        inputs.append(args.pdfium)
    folder = args.bench.resolve(strict=True) / 'pdfs'
    sources = guard.pdfs(folder)
    if (len(sources) != 200 or not all(re.fullmatch('[0-9]{1,32}', p.stem) for p in sources)
            or len({int(p.stem) for p in sources}) != 200 or sum(int(p.stem) % 2 for p in sources) != 100):
        ap.error('expected 200 distinct numeric PDF IDs, 100 per split')
    out = guard.claim(args.out, args.bench, folder, *inputs)
    (out / 'md').mkdir()
    (out / 'text').mkdir()
    report = dict(ocr=args.ocr, timeout_seconds=args.timeout, pdfs=benchmark.fingerprint(sources),
                  sensitive_copy=args.sensitive_copy,
                  librarian_sha256=benchmark.digest(args.librarian),
                  pdfium_override_sha256=benchmark.digest(args.pdfium) if args.pdfium else None)
    if args.standalone:
        report['standalone'] = True
    if args.reader:
        report.update(reader=args.reader, vision_helper_sha256=benchmark.digest(helper))
    rows = []
    started = time.perf_counter()
    try:
        for pdf in sources:
            rows.append(measure(args, out, pdf))
        report['status'] = 'failed' if any(row[3] for row in rows) else 'ok'
        if (benchmark.fingerprint(guard.pdfs(folder)) != report['pdfs']
                or benchmark.digest(args.librarian) != report['librarian_sha256']
                or args.pdfium and benchmark.digest(args.pdfium) != report['pdfium_override_sha256']
                or args.reader and (helper.is_symlink() or not helper.is_file()
                                     or benchmark.digest(helper) != report['vision_helper_sha256'])):
            report['status'] = 'inputs changed'
        if report['status'] == 'ok':
            report['text'] = benchmark.fingerprint(guard.markdown(out / 'text', sources))
            report['markdown'] = benchmark.fingerprint(guard.markdown(out / 'md', sources))
    except KeyboardInterrupt:
        report['status'] = 'interrupted'
    except (OSError, SystemExit, ValueError, OverflowError):
        report['status'] = 'aborted: check input, output and scratch storage'
    if len(rows) == len(sources):
        report['elapsed_seconds'] = time.perf_counter() - started
        for name, parity in [('development', 1), ('holdout', 0), ('all', None)]:
            report[name] = summarize([row for row in rows if parity is None or row[0] == parity])
            if report['status'] == 'ok' and not report[name]['totals']['words_exactly_once']:
                report['status'] = 'insufficient word evidence'
        if report['all']['failures'].get('export nonzero exit'):
            location = 'beside the binary' if args.standalone else 'in --workspace or beside the binary'
            report['hint'] = f'Check staged PDFium {location}; --pdfium only affects rip.'
    else:
        # A partial split could identify a single holdout by subtraction.
        report['completed_attempts'] = len(rows)
    with (out / 'report.json').open('x', encoding='utf-8') as stream:
        json.dump(report, stream, indent=2, allow_nan=False)
    print(json.dumps(report, allow_nan=False))
    return 0 if report['status'] == 'ok' else 1


if __name__ == '__main__':
    try:
        sys.exit(main())
    except KeyboardInterrupt:
        sys.exit(130)
    except (OSError, ValueError, RuntimeError):
        guard.fail('cannot complete Studio measurement; check inputs, executable and output storage')
