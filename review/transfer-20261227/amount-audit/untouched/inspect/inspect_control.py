"""Cross-check coverage and enumerate all control flags in a marks run."""
import argparse
from collections import Counter
from hashlib import sha256
import json
from pathlib import Path

import fitz

LOCK = '895cb60e1b2522c8322dc6dfeb697673723c278c49efb81ab696761f717bd029'


def check(manifest, pdfs, reports):
    raw = manifest.read_bytes()
    if sha256(raw).hexdigest() != LOCK:
        raise ValueError('Unexpected control manifest')
    sources = json.loads(raw)['sources']
    names = {s['id'] for s in sources}
    if names != {f.stem for f in reports.glob('*.json')}:
        raise ValueError('Report inventory mismatch')
    if names != {f.stem for f in pdfs.glob('*.pdf')}:
        raise ValueError('PDF inventory mismatch')
    files, flags, totals = {}, [], Counter()
    for s in sorted(sources, key=lambda x: x['id']):
        key = s['id']
        data = (pdfs / (key + '.pdf')).read_bytes()
        if sha256(data).hexdigest() != s['sha256']:
            raise ValueError(f'Changed source for {key}')
        report = json.loads((reports / (key + '.json')).read_bytes())
        issues = report['findings']
        pages = report['pages']
        counts = Counter(f['page'] for f in issues)
        if [p['page'] for p in pages] != list(range(1, s['pages'] + 1)):
            raise ValueError(f'Missing or unordered pages for {key}')
        if len(issues) != sum(p['flagged'] for p in pages):
            raise ValueError(f'Flag count mismatch for {key}')
        result = Counter()
        with fitz.open(stream=data, filetype='pdf') as doc:
            for page, p in zip(doc, pages, strict=True):
                if counts[p['page']] != p['flagged']:
                    raise ValueError(f'Inconsistent page count for {key}')
                if not 0 <= p['readable_runs'] <= p['candidate_runs']:
                    raise ValueError(f'Inconsistent run count for {key}')
                result.update(
                    pages=1,
                    skipped=int(bool(p['skipped'])),
                    rotation_skips=int(p['skipped'] == 'page_rotation'),
                    rotated_in_pdf=int(page.rotation != 0),
                    nonrotated_rotation_skips=int(not page.rotation and p['skipped'] == 'page_rotation'),
                    pages_without_glyphs_unskipped=int(not p['glyphs'] and not p['skipped']),
                    pages_with_candidate=int(p['candidate_runs'] > 0),
                    pages_with_readable=int(p['readable_runs'] > 0),
                    candidate_runs=p['candidate_runs'],
                    readable_runs=p['readable_runs'],
                    findings=p['flagged'],
                )
        result['documents_with_readable'] = int(result['pages_with_readable'] > 0)
        totals.update(result)
        files[key] = result
        flags.extend(dict(source=key, finding=issue) for issue in issues)
    return dict(source_manifest_sha256=LOCK, documents=len(files), totals=totals,
                coverage=files, flags=flags)


if __name__ == '__main__':
    cli = argparse.ArgumentParser(description=__doc__)
    for key in ['manifest', 'pdfs', 'reports']:
        cli.add_argument(key, type=Path)
    print(json.dumps(check(**vars(cli.parse_args())), indent=2, sort_keys=True))
