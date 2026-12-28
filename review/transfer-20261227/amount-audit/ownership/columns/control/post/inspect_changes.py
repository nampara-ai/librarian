"""Post hoc comparison of unchanged readings, independent of frozen labels."""
from collections import Counter
from pathlib import Path
import json
import sys


def readings(result):
    cells = [c for p in result['pages'] for c in p['unchanged']] + result['findings']
    return {(c['page'], tuple(c['cell']['indices']), c['proposed']):c for c in cells}


def audit(before, after):
    counts = Counter()
    for path in sorted(after.glob('o*.json')):
        old = json.loads((before / path.name).read_bytes())
        new = json.loads(path.read_bytes())
        a, b = readings(old), readings(new)
        pages = len(new['pages'])
        added, removed = sorted(b.keys()-a.keys()), sorted(a.keys()-b.keys())
        signed = [(n,s) for n,_,s in b if '-' in s or '+' in s]
        counts.update(pages=pages, before=len(a), after=len(b), gained=len(added),
                      lost=len(removed), edits_before=len(old['findings']),
                      edits_after=len(new['findings']))
        print(path.stem, len(a), len(b))
        print('Added',[(n,s) for n,_,s in added])
        print('Removed',[(n,s) for n,_,s in removed])
        print('Signs',signed)
    print(dict(counts))


if __name__ == '__main__':
    audit(*map(Path,sys.argv[1:]))
