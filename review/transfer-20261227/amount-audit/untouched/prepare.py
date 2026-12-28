"""Check the frozen sample and fetch its full source documents into ./pdfs."""
from concurrent.futures import ThreadPoolExecutor
from hashlib import sha256
from itertools import chain, zip_longest
from pathlib import Path
from urllib.parse import urlsplit
import json
import subprocess

import fitz

LOCK = '895cb60e1b2522c8322dc6dfeb697673723c278c49efb81ab696761f717bd029'


def selection():
    raw = Path(__file__).with_name('manifest.json').read_bytes()
    if sha256(raw).hexdigest() != LOCK:
        raise ValueError('Unexpected control manifest')
    plan = json.loads(raw)
    pool = plan['sources'] + plan['remaining_candidates']
    records = sorted(pool, key=lambda r: r['id'])
    clean = [dict(sector=r['sector'], url=r['url']) for r in records]
    canonical = (json.dumps(clean, indent=2) + '\n').encode()
    if sha256(canonical).hexdigest() != plan['candidate_sha256']:
        raise ValueError('Candidate inventory changed')
    eligible = sorted((r for r in records if r.get('status', 'unused') == 'unused'),
                      key=lambda r: (r['sha256'], r['id']))
    sectors = ('water', 'land', 'library', 'river')
    columns = [[r for r in eligible if r['sector'] == sector] for sector in sectors]
    seen, selected, pages = set(), [], 0
    for r in chain.from_iterable(zip_longest(*columns)):
        if not r or r['host'] in seen or r['sha256'] in seen or pages + r['pages'] > 400:
            continue
        if (urlsplit(r['url']).hostname.removeprefix('www.') != r['host']
                or r['bytes'] > 2500000 or not 5 <= r['pages'] <= 62):
            raise ValueError('Inconsistent source constraints')
        seen.update((r['host'], r['sha256']))
        selected.append(r)
        pages += r['pages']
        if len(selected) == 12:
            break
    if selected != plan['sources'] or pages != 277:
        raise ValueError('Source selection changed')
    return selected


def verify(source):
    path = Path('pdfs') / (source['id'] + '.pdf')
    data = path.read_bytes() if path.exists() else subprocess.check_output([
        'curl', '-qfsSL', '--proto', '=https', '--proto-redir', '=https',
        '--max-time', '45', '--max-filesize', '2500000', '--retry', '2', source['url']
    ])
    if len(data) != source['bytes'] or sha256(data).hexdigest() != source['sha256']:
        raise ValueError('Unexpected PDF bytes for ' + source['id'])
    # Run PyMuPDF sequentially in main().
    return path, data, source


def main():
    sources = selection()
    folder = Path('pdfs')
    folder.mkdir(exist_ok=True)
    if {p.stem for p in folder.glob('*.pdf')} - {s['id'] for s in sources}:
        raise ValueError('Unregistered PDFs in input folder')
    with ThreadPoolExecutor(max_workers=4) as pool:
        for path, data, source in pool.map(verify, sources):
            with fitz.open(stream=data, filetype='pdf') as doc:
                if doc.needs_pass or len(doc) != source['pages']:
                    raise ValueError('Unexpected page metadata for ' + source['id'])
            if not path.exists():
                path.write_bytes(data)
            print(source['id'], source['host'], source['pages'])
    print('Verified', len(sources), 'documents and', sum(r['pages'] for r in sources), 'pages')


if __name__ == '__main__':
    main()
