"""Pool older exposure rows only, matching the preceding columns/check.py convention."""
from transfer import ROOT, read, outcomes, check


def summarize(version):
    seen = set()
    numbers, wide, controls = [], [], []
    for group in ('first', 'second', 'distance', 'long', 'bookend'):
        for name in ('altered', 'control'):
            if name == 'control' and group not in ('first', 'second'):
                continue
            parent = ROOT.parent if group == 'first' else ROOT.parent / group
            truth = read(parent / ('public' if name == 'altered' else 'control') / 'truth.json')
            ids = {d['id'] for d in truth}
            check(len(ids) == len(truth) and not ids & seen, group)
            seen.update(ids)
            expected = {(d['id'], j) for d in truth for j in range(len(d['targets']))}
            rows = read(ROOT / version / group / (name + '.json'))
            addresses = [(r['id'], r['index']) for r in rows if r['role'] != 'control']
            check(set(addresses) == expected and len(addresses) == len(expected), group)
            for r in rows:
                if r['role'] == 'amount':
                    numbers.append(r)
                    if name == 'altered' and r['style'] == 'wide':
                        wide.append(r)
                else:
                    controls.append(r)
    return dict(sources=len(seen), numeric=outcomes(numbers), wide_altered=outcomes(wide),
                controls=outcomes(controls))


if __name__ == '__main__':
    import json
    print(json.dumps({s: summarize(s) for s in ['development', 'development-final']},
                     indent=2, sort_keys=True))
