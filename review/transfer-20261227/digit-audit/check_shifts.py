"""Evaluate complete numeral strings in pre-existing printed windows. No propagation."""
from collections import Counter
from hashlib import sha256
from pathlib import Path
import argparse
import csv
import fitz

from check_context import HERE, PRIOR, collect, inside, read
from public.score import evaluate
import json


def sources(root):
    docs = HERE / 'subset' / 'labels.json'
    assert sha256(docs.read_bytes()).hexdigest() == 'dcc15bba9b6dc0cdc2dd3bb58c605eb54837288e640dab3b7e0ce77ef1a640d5'
    with (PRIOR / 'development/development.tsv').open() as handle:
        hashes = {d['file']: d['sha256'] for d in csv.DictReader(handle, delimiter='\t')}
    for d in read(docs):
        filename = d['id'] + '.pdf'
        assert sha256((root / filename).read_bytes()).hexdigest() == d['sha256'] == hashes[filename]
        yield 'additional', d['id'], d['targets']
    for d in read(PRIOR / 'development/visual.json').values():
        path = root / d['file']
        assert sha256(path.read_bytes()).hexdigest() == hashes[path.name]
        with fitz.open(path) as pdf:
            sx = pdf[0].rect.width / d['render'][0]
            sy = pdf[0].rect.height / d['render'][1]
        targets = []
        for y0, y1, label, *row in d['rows']:
            cols = d['columns'][1:]
            for x0, x1, amount in zip(cols[:-1], cols[1:], row, strict=True):
                targets.append(dict(rect=[x0*sx, y0*sy, x1*sx, y1*sy], amount=amount))
        yield 'prior', path.stem, targets


def score(flags, targets):
    used, total = set(), Counter()
    for target in targets:
        expected = ''.join(x for x in target['amount'] if x.isdigit())
        indices = [i for i, f in enumerate(flags) if inside(f, target['rect'])]
        assert expected and not used.intersection(indices)
        used.update(indices)
        selected = sorted([flags[i] for i in indices], key=lambda f: f['x'])
        proposal = ''.join(f['proposed'] for f in selected)
        if '(' in target['amount']:
            total['parenthesized'] += 1
            total['parenthesized_digit_matches'] += int(proposal == expected)
        total.update(dict(cells=1, cells_with_flag=int(bool(proposal)),
                          expected_digits=len(expected), flags_inside=len(selected),
                          complete_digit_strings=int(proposal == expected)))
    return total


def delimiters(layouts):
    truth = read(HERE / 'subset/labels.json')
    baseline = evaluate(truth, layouts)
    summary = Counter(baseline['totals'])
    for row in baseline['cases']:
        text = ''.join(row['observed'].split())
        if row['amount'].startswith('('):
            summary['expected_parentheses'] += 1
            summary['both_parentheses_present'] += int(text.startswith('(') and text.endswith(')'))
        if ',' in row['amount']:
            summary['expected_grouping_comma'] += 1
            summary['any_comma_present'] += int(',' in text)
    return summary


def compare(legacy, shifted, root, layouts):
    result = dict(additional_raw_cells=delimiters(layouts))
    for mode, folder in [('default', legacy), ('shifted', shifted)]:
        totals = dict(prior=Counter(), additional=Counter())
        files = {}
        for group, name, targets in sources(root):
            coverage, flags = collect(folder, name, 1)
            counts = score(flags, targets)
            totals[group].update(counts)
            files[name] = dict(coverage=coverage, counts=counts)
        result[mode] = dict(totals=totals, files=files)
    return result


if __name__ == '__main__':
    # Keep existing PDF xref diagnostics out of the JSON output stream.
    fitz.TOOLS.mupdf_display_errors(False)
    cli = argparse.ArgumentParser(description=__doc__)
    for name in ('legacy', 'shifted', 'root', 'layouts'):
        cli.add_argument(name, type=Path)
    print(json.dumps(compare(**vars(cli.parse_args())), indent=2, sort_keys=True))
