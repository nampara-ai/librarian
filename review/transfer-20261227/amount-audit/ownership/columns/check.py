"""Check paired outcome inventories and reproduce the pooled development counts."""
from collections import Counter
import json
from pathlib import Path

ROOT = Path(__file__).resolve().parent
SERIES = {'first':'final','second':'second/final','distance':'distance/replay',
          'long':'long/results','bookend':'bookend/results'}


def read(path):
    return json.loads(path.read_bytes())


def totals():
    seen = set()
    transitions = Counter()
    wide = Counter()
    votes = Counter()
    errors = []
    for panel, location in SERIES.items():
        for arm in ('altered','control'):
            path = ROOT/location/(arm+'.json')
            if arm == 'control' and panel not in ('first','second'):
                continue
            rows = read(path)
            folder = ROOT if panel == 'first' else ROOT/panel
            docs = read(folder/('public' if arm == 'altered' else 'control')/'truth.json')
            ids = {doc['id'] for doc in docs}
            if ids & seen or len(ids) != len(docs):
                raise ValueError('duplicate source ID')
            seen.update(ids)
            expected = {(doc['id'],i) for doc in docs for i in range(len(doc['targets']))}
            actual = [(r['id'],r['index']) for r in rows if r['role'] != 'control']
            if set(actual) != expected or len(actual) != len(expected):
                raise ValueError(path)
            signs = read(ROOT/'brunel'/f'{panel}-{arm}.json')
            if set(signs['reports']) != ids:
                raise ValueError('source mismatch')
            votes.update(signs['total'])
            for r in rows:
                if r['role'] != 'amount':
                    continue
                pair = r['before'], r['after']
                transitions[pair] += 1
                if arm == 'altered' and r['style'] == 'wide':
                    wide[pair] += 1
                if any(k not in ('empty','unit','exact') for k in pair):
                    errors.append([r['id'],r['index'],*pair])
    def show(c):
        return [[a,b,n] for (a,b),n in sorted(c.items())]
    return dict(source_count=len(seen), positions=transitions.total(), transitions=show(transitions),
                wide=show(wide), issues=errors, fixed_address=votes)


if __name__ == '__main__':
    print(json.dumps(totals(), indent=2, sort_keys=True))
