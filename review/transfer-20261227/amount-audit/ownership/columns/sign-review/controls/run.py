"""Recreate K-02 inputs, or verify and read the supplied ones. Use one CLI per PDF."""
from collections import Counter
from hashlib import sha256
import json
import os
from pathlib import Path
import subprocess
import sys

import gridpdf
import collisionpdf


def cases():
    layouts = [('tight', 47, 'helv', 14, '64523'), ('wide', 54, 'helv', 14, '64523'),
               ('serif', 53, 'tiro', 15, '38529'), ('bold', 65, 'hebo', 16, '89256')]
    for layout, pitch, font, size, value in layouts:
        for mode in ('sparse', 'signed', 'dense', 'separate', 'carryover'):
            data, truth = gridpdf.sheet(mode, pitch, font, size, value)
            yield f'{layout}_{mode}', data, truth
    for face in ('single', 'split'):
        for angle in ('level', 'turn'):
            for n in range(1, 5):
                for state in ('damaged', 'intact'):
                    data = collisionpdf.fixture(n, face == 'split', state == 'damaged', angle == 'turn')
                    yield f'{face}_{angle}_{n}_{state}', data, None


def inputs(folder):
    paths = {}
    for name, data, truth in cases():
        path = folder / (name + '.pdf')
        if not path.exists():
            path.write_bytes(data)
        if path.read_bytes() != data:
            raise ValueError(f'generator differs from input {name}')
        paths[name] = (path, truth, sha256(data).hexdigest())
    return paths


def score(grid, report):
    page, = report['pages']
    if page['skipped']:
        raise ValueError(page['skipped'])
    if grid is None:
        return dict(flags=[[v[k] for k in ('index','original','proposed','support')] for v in report['findings']],
                    sampled=page['sampled'], decisive=page['decisive'], review=page.get('mixed_digits', []))
    cells = report['findings'] + page['unchanged']
    if len(cells) != page['readable_runs']:
        raise ValueError('incomplete inventory')
    results = []
    for slot in grid:
        def at(a):
            b = a['bbox']
            return abs(b['x']+b['w']-slot['x']) < 3 and abs(b['y']+b['h']-slot['y']) < 3
        candidates = [a for a in cells if at(a)]
        row = dict(truth=slot, grade='withheld')
        if candidates:
            a, = candidates
            cells.remove(a)
            value = a['proposed']
            cell = a['cell']
            if value == slot['amount'] and len(cell['sign_indices']) == int(value.startswith('-')):
                row['grade'] = 'exact'
            elif value.lstrip('-') == slot['amount'].lstrip('-'):
                row['grade'] = 'wrong_sign'
            else:
                row['grade'] = 'other_error'
            row.update(value=value, owner=cell['ownership'], indices=cell['indices'], signs=cell['sign_indices'])
        results.append(row)
    return dict(slots=results, extra=cells, findings=len(report['findings']), unchanged=len(page['unchanged']),
                withheld=page['withheld_boundaries'], disputes=page.get('disputed_signs', []))


def run(folder, output, binary=None):
    output.mkdir(exist_ok=True, parents=True)
    files = inputs(folder)
    results = {}
    totals = Counter()
    for key, (path, grid, digest) in files.items():
        target = output / (key + '.json')
        if binary:
            command = [str(binary.resolve()), '--library', os.environ['LIB'], 'audit-digits', str(path.resolve())]
            if grid:
                command += ['--amounts', '--cells']
            command += ['--pdfium', os.environ['PDFIUM']]
            target.write_bytes(subprocess.check_output(command))
        result = score(grid, json.loads(target.read_bytes()))
        result['sha256'] = digest
        results[key] = result
        if grid:
            totals.update(row['grade'] for row in result['slots'])
            totals['extra'] += len(result['extra'])
            totals['findings'] += result['findings']
    print(output.name, dict(totals), flush=True)
    for group in ('grids', 'digits'):
        subset = {k:v for k,v in results.items() if ('slots' in v) == (group == 'grids')}
        (output / (group+'.json')).write_text(json.dumps(subset, sort_keys=True)+'\n')


if __name__ == '__main__':
    run(*map(Path, sys.argv[1:]))
