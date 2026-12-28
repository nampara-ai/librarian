"""Score literal, spatially matched proposals and leave all abstentions in the denominator."""
import argparse
from collections import Counter, defaultdict
from hashlib import sha256
import json
from pathlib import Path

from public.prepare import FAULT
from second.public.prepare import FAULT as NEW_FAULT
from third.public.prepare import FAULT as FINAL_FAULT
from third.synthetic.generate import BANDS, SEPARATIONS, spacings

HERE = Path(__file__).resolve().parent


def read(path):
    return json.loads(path.read_bytes())


def locked(path, digest):
    data = path.read_bytes()
    if sha256(data).hexdigest() != digest:
        raise ValueError(f'Changed input {path}')
    return data


def truth(relative, root=HERE):
    path = root / relative
    plan = (root / 'PLAN.md').read_text()
    if sha256(path.read_bytes()).hexdigest() not in plan:
        raise ValueError(relative)
    return read(path)


def norm(s):
    return ''.join(s.split()).replace('−', '-')


def inside(box, rect):
    x, y = box['x'] + box['w']/2, box['y'] + box['h']/2
    l, t, r, b = rect
    return l <= x < r and t <= y < b


def assign(findings, targets):
    buckets = [[] for _ in targets]
    outside = 0
    for f in findings:
        hits = [i for i, t in enumerate(targets) if inside(f['bbox'], t['rect'])]
        if len(hits) > 1:
            raise ValueError('Overlapping targets')
        if hits:
            buckets[hits[0]].append(f)
        else:
            outside += 1
    return buckets, outside


def judge(expected, raw, hits, rect):
    if raw == expected:
        return 'clean_alert' if hits else 'quiet'
    if not hits:
        return 'empty'
    if len(hits) != 1:
        return 'multiple'
    f, = hits
    if not f['changes'] or any(not inside(c['bbox'], rect) for c in f['changes']):
        return 'cross_boundary'
    proposed, original = norm(f['proposed']), norm(f['original'])
    if original != raw:
        return 'partial' if original and original in raw else 'source_conflict'
    if proposed != expected:
        return 'wrong'
    return 'exact'


def count(rows):
    stats = Counter(r['status'] for r in rows)
    damaged = [r for r in rows if r['raw'] != r['expected']]
    stats.update(cells=len(rows), damaged=len(damaged), unchanged=len(rows)-len(damaged),
                 fast_matches_ink=sum(r['fast'] == r['expected'] for r in rows),
                 fast_matches_map=sum(r['fast'] == r['raw'] for r in rows),
                 fast_agrees_exact_source=sum(r['fast'] == r['raw'] and r['status'] == 'exact'
                                              for r in rows))
    for key, test in [
        ('negative', lambda s: len(s) > 1 and (s.startswith(('(', '-')) or s.endswith('-'))),
        ('brackets', lambda s: s.startswith('(')),
        ('leading_minus', lambda s: len(s) > 1 and s.startswith('-')),
        ('trailing_minus', lambda s: len(s) > 1 and s.endswith('-')),
        ('positive_sign', lambda s: s.startswith('+')),
        ('dash', lambda s: s == '-'),
        ('separator', lambda s: ',' in s or '.' in s),
        ('comma_last_both', lambda s: s.rfind(',') > s.rfind('.') >= 0),
        ('point_last_both', lambda s: s.rfind('.') > s.rfind(',') >= 0)
    ]:
        sub = [r for r in damaged if test(r['expected'])]
        if sub:
            stats[key] = len(sub)
            stats[key+'_exact'] = sum(r['status'] == 'exact' for r in sub)
    return dict(stats)


def inventory(folder, pattern, expected):
    names = {f.name.removesuffix(pattern) for f in folder.glob('*'+pattern)}
    if names != set(expected):
        raise ValueError((folder, sorted(names ^ set(expected))))


def workload(data, pages):
    if [p['page'] for p in data['pages']] != list(range(1, pages+1)):
        raise ValueError('Unexpected pages')
    stats = Counter(pages=pages)
    for p in data['pages']:
        stats.update({k: p[k] for k in ['candidate_runs', 'readable_runs', 'flagged', 'glyphs']})
        if 'withheld_boundaries' in p:
            stats['withheld_boundaries'] += p['withheld_boundaries']
        stats['candidate_pages'] += int(p['candidate_runs'] > 0)
        stats['readable_pages'] += int(p['readable_runs'] > 0)
        if p['skipped']:
            stats['skipped_'+str(p['skipped'])] += 1
    if stats['flagged'] != len(data['findings']):
        raise ValueError('Unassigned alerts')
    return stats


def evaluate(audits, layouts, arm, pdfs, docs, digests, wave):
    prefix, fault = [('sign', FAULT), ('new', NEW_FAULT), ('last', FINAL_FAULT)][wave]
    key = arm.replace('sign', prefix) if arm != 'shifted' or not wave else prefix+'shifted'
    group = prefix+'blind' if arm == 'shifted' else key
    ids = {doc['id'] for doc in docs}
    if len(ids) != len(docs) or set(digests) != ids:
        raise ValueError('Digest inventory')
    inventory(pdfs, '.pdf', ids)
    inventory(audits/key, '.json', ids)
    inventory(layouts/group, '.layout.json', ids)
    loads, cells = {}, []
    for doc in docs:
        stem = doc['id']
        locked(pdfs/(stem+'.pdf'), digests[stem])
        data = read(audits/key/(stem+'.json'))
        loads[stem] = workload(data, 1)
        page, = read(layouts/group/(stem+'.layout.json'))['pages']
        words = sorted((w for w in page['words'] if not w.get('excluded') and not w.get('hidden')),
                       key=lambda w: w['bbox']['x'])
        buckets, outside = assign(data['findings'], doc['targets'])
        loads[stem]['outside'] = outside
        for i, (t, hits) in enumerate(zip(doc['targets'], buckets, strict=True)):
            expected = norm(t['amount'])
            raw = norm(t['metadata']) if 'metadata' in t else (
                expected.translate(fault) if arm == 'signaltered' else expected)
            fast = norm(''.join(w['text'] for w in words if inside(w['bbox'], t['rect'])))
            cells.append(dict(id=stem, index=i, design=doc.get('design', stem),
                              mode=doc.get('mode', arm), expected=expected, raw=raw, fast=fast,
                              status=judge(expected, raw, hits, t['rect']),
                              pairs=[[norm(h['original']), norm(h['proposed'])] for h in hits]))
    result = dict(overall=count(cells), work=dict(sum(loads.values(), Counter())))
    for key in ('design', 'mode'):
        groups = defaultdict(list)
        for cell in cells:
            groups[cell[key]].append(cell)
        result[key] = {k: count(v) for k, v in groups.items()}
    if wave == 1 and arm in ('shifted', 'signblind'):
        result['spacing_em'] = {str(gap): count([c for c in cells if c['index'] % 5 == j])
                                for j, gap in enumerate([-.022, 0, .26, .76, 1.45])}
    if wave == 2 and arm in ('shifted', 'signblind'):
        per_band, per_pair = defaultdict(list), defaultdict(list)
        for cell in cells:
            band, _, distance = spacings(cell['design'], cell['index'])
            per_band[band].append(cell)
            per_pair[distance].append(cell)
        result['sign_adjustment_1000em'] = {str(BANDS[k]): count(per_band[k]) for k in range(len(BANDS))}
        result['pair_separation_pt'] = {str(d): count(per_pair[d]) for d in SEPARATIONS}
    return result, cells, loads


def main(audits, layouts, public, synthetic, controls, output, wave=0):
    root = [HERE, HERE/'second', HERE/'third'][wave]
    pubs, designs = truth('public/truth.json', root), truth('synthetic/truth.json', root)
    paired = truth('public/proof.json', root)['cases']
    synthetic_proof = truth('synthetic/proof.json', root)['designs']
    fake = {v['id']: v['sha256'] for d in synthetic_proof.values() for v in d['files'].values()}
    scores, work, details = {}, {}, {}
    for arm in ['signoriginal', 'signaltered', 'signblind', 'shifted']:
        if arm in ('signoriginal', 'signaltered'):
            variant = arm.removeprefix('sign')
            inputs = public/variant, pubs, {v['id']: v[variant+'_sha256'] for v in paired}
        else:
            inputs = synthetic, designs, fake
        scores[arm], details[arm], work[arm] = evaluate(audits, layouts, arm, *inputs, wave)
    sources = truth('untouched/manifest.json')['sources']
    for folder, suffix in [(controls, '.pdf'), (audits/'control', '.json')]:
        inventory(folder, suffix, [s['id'] for s in sources])
    work['control'] = {}
    for s in sources:
        stem = s['id']
        locked(controls/(stem+'.pdf'), s['sha256'])
        work['control'][stem] = workload(read(audits/'control'/(stem+'.json')), s['pages'])
    scores['control'] = dict(sum(work['control'].values(), Counter()))
    output.mkdir(parents=True, exist_ok=True)
    for key, data in [('scores', scores), ('work', work)]:
        (output/(key+'.json')).write_text(json.dumps(data, sort_keys=True, indent=2)+'\n')
    # Cell indexes refer to the frozen target order. Preserve every proposal and Fast reading.
    for key, rows in details.items():
        rows = [[r['id'], r['index'], r['status'], r['fast'], r['pairs']] for r in rows]
        (output/(key+'.json')).write_text('[\n'+',\n'.join(json.dumps(r) for r in rows)+'\n]\n')


if __name__ == '__main__':
    cli = argparse.ArgumentParser(description=__doc__)
    for name in ('audits', 'layouts', 'public', 'synthetic', 'controls', 'output'):
        cli.add_argument(name, type=Path)
    waves = cli.add_mutually_exclusive_group()
    waves.add_argument('--second', dest='wave', action='store_const', const=1, default=0)
    waves.add_argument('--third', dest='wave', action='store_const', const=2)
    main(**vars(cli.parse_args()))
