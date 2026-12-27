"""Count changes in supplied page rules and predicted cells, without scoring labels."""
import json
from collections import Counter
from pathlib import Path


def trace(base, candidate):
    counts = Counter()
    outputs = sorted(base.glob('*.layout.json'))
    assert {p.name for p in outputs} == {p.name for p in candidate.glob('*.layout.json')}
    for path in outputs:
        a, b = json.loads(path.read_text()), json.loads((candidate / path.name).read_text())
        for first, second in zip(a['pages'], b['pages'], strict=True):
            counts['pages'] += 1
            counts['existing_vector_rules'] += len(first['rules'])
            counts['lost_vectors'] += sum(r not in second['rules'] for r in first['rules'])
            counts['recovered_pages'] += len(second['rules']) > len(first['rules'])
            counts['changed_source_words'] += first['words'] != second['words']
        def cells(doc):
            return [e['cells'] for e in doc['document']['elements'] if e['role']=='table']
        counts['changed_table_records'] += cells(a) != cells(b)
    return dict(counts)


if __name__=='__main__':
    base = Path(__file__).resolve().parent
    out = {f: trace(base/f/'baseline/output', base/f/'candidate/output')
           for f in ('transfer','transfer-long')}
    out['scans'] = trace(Path('exams/cells-searchable/md'),Path('exams/rules-searchable/md'))
    print(json.dumps(out, indent=2))
