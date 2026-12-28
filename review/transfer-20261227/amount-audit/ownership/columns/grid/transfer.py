"""Validate blinded transfers, including the intermediate version at each address."""
from collections import Counter, defaultdict
from pathlib import Path
import json

ROOT = Path(__file__).resolve().parent


def read(path):
    return json.loads(path.read_bytes())


def check(ok, context):
    if not ok:
        raise ValueError(context)


def outcomes(rows):
    changes = Counter((r['before'], r['after']) for r in rows)
    return dict(n=len(rows), gained=sum(n for (b, a), n in changes.items() if b != 'exact' and a == 'exact'),
                lost=sum(n for (b, a), n in changes.items() if b == 'exact' and a != 'exact'),
                transitions=[[b, a, n] for (b, a), n in sorted(changes.items())])


def audit(root, intermediate, final):
    treatments = {}
    for panel, arm in [('public', 'altered'), ('public', 'original'), ('control', 'control')]:
        reference = read(root / panel / 'truth.json')
        expected = {(r['id'], j) for r in reference for j in range(len(r['targets']))}
        if panel == 'control':
            sizes = {r['id']: len(r['targets']) for r in reference}
            for d in read(root / panel / 'controls.json'):
                expected.update((d['id'], sizes[d['id']]+i) for i in range(len(d['targets'])))
        def load(which):
            rows = read(root / which / (arm + '.json'))
            index = {(r['id'], r['index']): r for r in rows}
            check(len(rows) == len(index) and set(index) == expected, (root, which, arm))
            return index
        mid, end = load(intermediate), load(final)
        groups = defaultdict(list)
        second = []
        changed = []
        for key in sorted(end):
            r, m = end[key], mid[key]
            check(all(r[k] == m[k] for k in ('role', 'style', 'signed', 'before')), (key, arm))
            if r['role'] != 'amount':
                groups[r['role']].append(r)
                continue
            groups['numeric'].append(r)
            groups['numeric_' + key[0]].append(r)
            second.append(dict(before=m['after'], after=r['after']))
            if r['style'] == 'wide':
                groups['wide'].append(r)
                groups['wide_' + key[0]].append(r)
                if root.name == 'reserve':
                    rate = key[0] == 'u002' and 83 <= key[1] <= 110
                    groups['wide_rate' if rate else 'wide_money'].append(r)
            if m['after'] != r['after'] or r['before'] != r['after']:
                changed.append([*key, r['before'], m['after'], r['after'], r.get('after_owners', [])])
        treatments[arm] = dict(groups={k: outcomes(v) for k, v in groups.items()},
                               final_step=outcomes(second), changed=changed)
        if arm == 'altered':
            paired = end
        if arm == 'original':
            treatments['pair_differences'] = [key for key in sorted(end)
                                               if any(end[key][stage] != paired[key][stage]
                                                      for stage in ('before', 'after'))]
    return treatments


if __name__ == '__main__':
    print(json.dumps(dict(reserve=audit(ROOT / 'reserve', 'intermediate', 'results'),
                          development_replay=audit(ROOT, 'results', 'replay')),
                     indent=2, sort_keys=True))
