"""Check reader reports against K-02 independent replay and earlier decisions."""
from collections import Counter
import json
from pathlib import Path
import sys


def load(path):
    return json.loads(path.read_bytes())


def reconcile(folder, reference, stage):
    cells, digits = (load(folder/(part+'.json')) for part in ('grids', 'digits'))
    if set(reference['grids']) != set(cells) or set(reference['digits']) != set(digits):
        raise ValueError('wrong document inventory')
    totals = Counter()
    for key, record in cells.items():
        supplied = reference['grids'][key][stage]
        if record['extra'] or supplied['extra']:
            raise ValueError(key)
        for new, old in zip(record['slots'], supplied['matched'], strict=True):
            if new['truth'] != old['truth'] or new['grade'] != old['grade']:
                raise ValueError((key, old, new))
            if 'read' in old and any(old['read'][k] != new[k] for k in ('value','owner','indices')):
                raise ValueError((key, old, new))
            totals[new['grade']] += 1
        totals['findings'] += record['findings']
    for key, record in digits.items():
        lines = [s.split() for s in reference['digits'][key][stage]]
        claims = [[int(i), src, proposed, int(n)] for flag,i,src,proposed,n in lines if flag == 'flag']
        if claims != record['flags'] or sum(s[0]=='vote' for s in lines) != record['decisive']:
            raise ValueError((key, claims, record))
    return dict(totals)


if __name__ == '__main__':
    source = load(Path(sys.argv[1]))
    for stage, folder in zip(('base', 'tip'), sys.argv[2:], strict=True):
        print(stage, reconcile(Path(folder), source, stage))
