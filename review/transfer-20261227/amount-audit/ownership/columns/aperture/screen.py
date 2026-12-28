"""Flag lost readings anywhere on the page, including outside labeled slots.

Run after check.py. Exit 1 means the pair needs inspection. Removed entries
can include useful abstentions. This screen has no automatic exemption list.
"""
import json
from pathlib import Path
import sys


def screen(folder):
    scores = json.loads((folder / 'summary.json').read_text())
    if not scores:
        raise ValueError('no scored arms')
    review = False
    for arm, data in scores.items():
        pairs = json.loads((folder / (arm + '-runs.json')).read_text())
        for side, name in (('before', 'removed'), ('after', 'added')):
            total = sum(row[side][0] for row in pairs.values())
            if not pairs or total != data['work'][side]['readable']:
                raise ValueError(f'{arm} {name} inventory mismatch')
        for key, row in sorted(pairs.items()):
            if row['before'][0] - len(row['removed']) != row['after'][0] - len(row['added']):
                raise ValueError(f'{arm} {key} unbalanced changes')
            if row['removed'] or row['added']:
                print(arm, key, 'removed', len(row['removed']), 'added', len(row['added']))
            review |= bool(row['removed'])
        for role, counts in data.get('roles', {}).items():
            if counts['lost'] or counts['new_errors']:
                print(arm, role, 'lost exact', counts['lost'], 'new errors', counts['new_errors'])
                review = True
    return review


if __name__ == '__main__':
    sys.exit(int(screen(Path(sys.argv[1]))))
