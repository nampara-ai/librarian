"""Verify every signed-off digit proposal at the frozen 1 and 7 addresses.

Usage: python -B reciprocal.py TRUTH SWAPPED OLD_JSON NEW_JSON
Each JSON directory holds original and swapped subdirectories, with one
FILE.json for each FILE.pdf in the paired ToUnicode intervention.
"""
import json
from hashlib import sha256
from pathlib import Path
import sys


def load(path):
    return json.loads(path.read_bytes())


def compare(truth_file, changed, old, new):
    records = {}
    for key, truth in load(truth_file)['pages'].items():
        pdf = changed/(key+'.pdf')
        if sha256(pdf.read_bytes()).hexdigest() != truth['altered_sha256']:
            raise ValueError(pdf)
        targets = {i: x for x in '17' for i in truth['original_by_index'][x]}
        reviews = []
        for arm in ('original', 'swapped'):
            a, b = (load(d/arm/(key+'.json')) for d in (old, new))
            if any(j['pages'][0]['skipped'] for j in (a, b)) or a['findings'] != b['findings']:
                raise ValueError((key, arm))
            if arm == 'original' and b['findings']:
                raise ValueError(('original flag', key))
            reviews.append(b['pages'][0].get('mixed_digits', []))
            found = {f['index']: f['proposed'] for f in b['findings']}
            if len(found) != len(b['findings']) or any(targets[i] != x for i, x in found.items()):
                raise ValueError(('wrong digit or location', key))
        records[key] = dict(n=len(targets), hits=len(found), review=reviews)
    return records


if __name__ == '__main__':
    print(json.dumps(compare(*map(Path, sys.argv[1:])), sort_keys=True))
