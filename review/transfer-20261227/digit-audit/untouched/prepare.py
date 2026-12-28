"""Rebuild full public PDFs in the current directory, with checked source digests."""
from concurrent.futures import ThreadPoolExecutor
from hashlib import sha256
import json
from pathlib import Path
import subprocess

import fitz


def fetch(spec):
    path = Path('pdfs') / (spec['id'] + '.pdf')
    data = path.read_bytes() if path.exists() else subprocess.check_output([
        'curl', '-qfsSL', '--proto', '=https', '--proto-redir', '=https',
        '--max-filesize', '4900000', '--max-time', '45', '--retry', '1', spec['url']
    ])
    if len(data) != spec['bytes'] or sha256(data).hexdigest() != spec['sha256']:
        raise ValueError('Source mismatch: ' + spec['id'])
    with fitz.open(stream=data, filetype='pdf') as pdf:
        if len(pdf) != spec['pages']:
            raise ValueError('Unexpected page count: ' + spec['id'])
    if not path.exists():
        path.write_bytes(data)
    print(spec['id'], spec['pages'], spec['bytes'], flush=True)


if __name__ == '__main__':
    docs = json.loads(Path(__file__).with_name('manifest.json').read_bytes())['sources']
    Path('pdfs').mkdir(exist_ok=True)
    with ThreadPoolExecutor(max_workers=5) as workers:
        list(workers.map(fetch, docs))
    print(len(docs), 'documents,', sum(d['pages'] for d in docs), 'pages')
