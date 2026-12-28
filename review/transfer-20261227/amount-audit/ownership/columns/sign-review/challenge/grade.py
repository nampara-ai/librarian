"""Grade intact numeric twins by source membership, including unchanged claims."""
from collections import Counter, defaultdict
import hashlib
import json
from pathlib import Path
import sys


def check(ok, msg):
    if not ok:
        raise ValueError(msg)


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def outcome(field, candidates):
    ambiguous = field['kind'] == 'ambiguous'
    if not candidates:
        return 'held' if ambiguous else 'withheld'
    if ambiguous:
        return 'exposed'
    if len(candidates) != 1:
        return 'multiple'
    claim = candidates[0]
    evidence = claim['cell']
    wanted = field['digits']
    shown = claim['proposed']
    body = set(field['body'])
    sign = set(evidence['sign_indices'])
    ids = set(evidence['indices'])
    if ids - sign != body or shown.lstrip('+-') != wanted:
        return 'partial_or_other'
    if field['kind'] == 'negative':
        if shown != '-' + wanted or sign != {field['mark']}:
            return 'lost_sign' if shown == wanted and not sign else 'wrong_sign'
    elif shown != wanted or sign:
        return 'false_sign'
    if ''.join(claim['original'].split()) != shown or claim['changes']:
        return 'unexpected_edit'
    return 'exact'


def score_page(page, doc):
    key = page['id']
    check(len(doc['pages']) == 1, key)
    status = doc['pages'][0]
    check(not status.get('skipped'), (key, status.get('skipped')))
    claims = doc['findings'] + status['unchanged']
    check(len(claims) == status['readable_runs'], (key, 'readable'))
    chars = []
    for item in claims:
        check(item['page'] == 1, key)
        raw = item['cell']['indices']
        ids = set(raw)
        marks = item['cell']['sign_indices']
        check(raw and len(ids) == len(raw) and set(marks) <= ids, (key, 'membership'))
        chars.append(ids)
    rows = []
    touched = set()
    for field in page['fields']:
        body = set(field['body'])
        hits = [i for i, ids in enumerate(chars) if ids & body]
        touched.update(hits)
        matches = [claims[i] for i in hits]
        result = outcome(field, matches)
        rows.append(dict(kind=field['kind'], row=field['row'], col=field['column'],
                         result=result, shown=[c['proposed'] for c in matches],
                         owner=[c['cell']['ownership'] for c in matches]))
    used = [m['index'] for m in page['placeholders'] if any(m['index'] in ids for ids in chars)]
    extra = [c['proposed'] for i, c in enumerate(claims) if i not in touched]
    return dict(fields=rows, used_placeholders=used, outside=extra,
                findings=len(doc['findings']), unchanged=len(status['unchanged']),
                withheld_boundaries=status.get('withheld_boundaries'))


def grade(root, truth):
    keys = {p['id'] for p in truth}
    check({f.stem for f in root.glob('*.json')} == keys, root)
    data = {}
    by_kind = defaultdict(Counter)
    totals = Counter()
    for p in truth:
        key = p['id']
        page = score_page(p, json.loads((root / (key + '.json')).read_bytes()))
        data[key] = page
        for f in page['fields']:
            by_kind[f['kind']][f['result']] += 1
            if f['kind'] != 'ambiguous':
                totals[f['result']] += 1
    joint = Counter()
    for doc in truth:
        if not doc['id'].endswith('b'):
            continue
        k = doc['id'][:-1]
        left, right = (data[k + suffix]['fields'] for suffix in 'ab')
        for a, b in zip(left, right, strict=True):
            check((a['row'], a['col']) == (b['row'], b['col']), k)
            if {a['kind'], b['kind']} == {'positive', 'negative'}:
                pos, neg = (a, b) if a['kind'] == 'positive' else (b, a)
                joint[pos['result'] + '/' + neg['result']] += 1
    check(sum(joint.values()) == 36, 'missing paired contrasts')
    totals['outside'] = sum(len(d['outside']) for d in data.values())
    totals['used_placeholders'] = sum(len(d['used_placeholders']) for d in data.values())
    return dict(totals=totals, by_kind=by_kind, positive_negative=joint, pages=data)


def compare(path, base, after):
    truth = json.loads((path / 'truth.json').read_bytes())
    check(len(truth) == len(set(p['id'] for p in truth)) == 22, 'manifest')
    for p in truth:
        check(digest(path / 'pdfs' / (p['id'] + '.pdf')) == p['sha256'], p['id'])
    before, trial = grade(base, truth), grade(after, truth)
    changes = []
    for k, p in before['pages'].items():
        for a, b in zip(p['fields'], trial['pages'][k]['fields'], strict=True):
            if a != b:
                changes.append(dict(id=k, row=a['row'], col=a['col'], kind=a['kind'],
                                    before=a['result'], after=b['result'],
                                    old=a['shown'], new=b['shown']))
    return dict(before=before, after=trial, changes=changes, truth_sha256=digest(path/'truth.json'))


if __name__ == '__main__':
    root, base, trial, out = map(Path, sys.argv[1:])
    result = compare(root, base, trial)
    out.mkdir(exist_ok=False, parents=True)
    for phase in ('before', 'after'):
        pages = result[phase].pop('pages')
        data = [json.dumps(dict(id=k, **row), sort_keys=True, separators=(',', ':'))
                for k, row in sorted(pages.items())]
        (out / (phase + '.json')).write_text('[\n' + ',\n'.join(data) + '\n]\n')
        print(phase, result[phase])
    (out / 'summary.json').write_text(json.dumps(result, indent=2, sort_keys=True) + '\n')
