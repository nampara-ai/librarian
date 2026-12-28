"""List all changed full-report readings for visual review with separate signed counts."""
from collections import Counter
from pathlib import Path
import json
import sys


def inventory(root):
    files = {}
    for p in sorted(root.glob('*.json')):
        doc = json.loads(p.read_bytes())
        pages = doc['pages']
        amounts = doc['findings'] + [a for page in pages for a in page['unchanged']]
        records = Counter((a['page'], tuple(a['cell']['indices']), a['proposed'],
                           tuple(a['cell']['sign_indices'])) for a in amounts)
        if records.total() != sum(page['readable_runs'] for page in pages):
            raise ValueError(p)
        files[p.stem] = records
    return files


def compare(before, after):
    left, right = inventory(before), inventory(after)
    if not left or left.keys() != right.keys():
        raise ValueError('unequal report inventories')
    result = {}
    for key, old in left.items():
        new = right[key]
        def counts(counter):
            return [counter.total(), sum(n for k, n in counter.items() if k[-1])]
        result[key] = dict(before=counts(old), after=counts(new),
                           removed=sorted((old-new).elements()), added=sorted((new-old).elements()))
    return result


if __name__ == '__main__':
    print(json.dumps(compare(Path(sys.argv[1]), Path(sys.argv[2])), indent=2, sort_keys=True))
