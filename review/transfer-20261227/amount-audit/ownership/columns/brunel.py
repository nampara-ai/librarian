"""Run Brunel's pinned sign comparator on fixed physical target addresses.

Usage: python3 -B brunel.py table_pairs.py PANEL PDF_DIR BEFORE AFTER
Supply the isolated public panel truth directory, its source PDFs in the
chosen treatment, and two directories of matching audit JSON files.
"""
import ast
from collections import Counter
import hashlib
import json
from pathlib import Path
import sys

import pypdfium2 as pdfium

REVISION = 'd1b19bbac88ba786914702db67f2fd2caa0d8e85'
DIGEST = 'bfa1708ae1e56b63b8cc7bb8d1e6587f4986712e25b7ee72188a97c6cdfab85a'


def comparator(source):
    code = source.read_bytes()
    if hashlib.sha256(code).hexdigest() != DIGEST:
        raise ValueError('expected tools/bench/table_pairs.py at ' + REVISION)
    # The two self-contained functions take cell tuples. The scan parser,
    # BLAKE3 report loader and whole-table alignment do not run here.
    tree = ast.parse(code)
    tree.body = [node for node in tree.body if isinstance(node, ast.FunctionDef)
                 and node.name in {'marks', 'compare_marks'}]
    env = {}
    exec(compile(tree, str(source), 'exec'), env)
    return env['compare_marks']


def read(doc, chars, offset, path):
    data = json.loads(path.read_bytes())
    readings = data['findings'] + data['pages'][0]['unchanged']
    # Require the entire unsigned run to fit the physical slot. Keep
    # cross-boundary signs on it so a stolen dash remains measurable.
    assigned = {}
    for item in readings:
        evidence = item['cell']
        body = set(evidence['indices']) - set(evidence['sign_indices'])
        if not body:
            continue
        points = []
        for i in body:
            x, y, u, v = chars.get_charbox(i)
            points.append(((x+u)/2-offset[0], offset[1]-(y+v)/2))
        for pos, target in enumerate(doc['targets'], 1):
            a, b, c, d = target['rect']
            if all(a <= x < c and b <= y < d for x, y in points):
                assigned.setdefault(pos, []).append(item['proposed'])
    return {(i, 1, values[0]) for i, values in assigned.items() if len(values) == 1}


def score(script, panel, pdfs, before, after):
    compare = comparator(script)
    total = Counter()
    reports = {}
    for doc in json.loads((panel/'truth.json').read_bytes()):
        key = doc['id']
        cells = {(i, 1, f.get('printed', f['amount'])) for i, f in enumerate(doc['targets'], 1)}
        tally = Counter()
        with pdfium.PdfDocument(pdfs/(key+'.pdf')) as pdf:
            page = pdf[0]
            left, _, _, top = page.get_bbox()
            chars = page.get_textpage()
            pair = [read(doc, chars, (left, top), path/(key+'.json')) for path in (before, after)]
        compare(tally, cells, *pair, 1)
        total.update(tally)
        reports[key] = dict(tally)
    return dict(revision=REVISION, total=total, reports=reports)


if __name__ == '__main__':
    print(json.dumps(score(*map(Path, sys.argv[1:])), indent=2, sort_keys=True))
