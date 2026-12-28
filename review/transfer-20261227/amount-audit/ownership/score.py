"""Score the frozen trial. Never pass reference regions to either matcher."""
import argparse
from collections import Counter, defaultdict
from hashlib import sha256
import json
from pathlib import Path

from public.prepare import FAULT
from transfer.public.prepare import FAULT as SECOND_FAULT

HERE = Path(__file__).resolve().parent


def check(ok, detail):
    if not ok:
        raise ValueError(detail)


def load(path):
    return json.loads(path.read_bytes())


def digest(path):
    return sha256(path.read_bytes()).hexdigest()


def normal(s):
    return ''.join(s.split()).replace('−', '-')


def signs(s):
    return ''.join(c for c in normal(s) if c in '+-()')


def inside(b, rect):
    l, t, r, u = rect
    return l <= b['x']+b['w']/2 < r and t <= b['y']+b['h']/2 < u


def contains(rect, box):
    return rect[0] <= box['x'] and box['x']+box['w'] <= rect[2]


def classify(hits, expected, raw, rect, complete=False):
    if not complete and expected == raw:
        return 'alert' if hits else 'quiet'
    if not hits:
        return 'empty'
    if len(hits) != 1:
        return 'multiple'
    f = hits[0]
    if any(not inside(c['bbox'], rect) for c in f['changes']):
        return 'cross'
    actual = normal(f['original'])
    if actual != raw:
        return 'partial' if actual and actual in raw else 'source'
    if normal(f['proposed']) != expected:
        return 'wrong'
    if complete and not contains(rect, f['bbox']):
        return 'overhang'
    return 'exact'


def validate(data, count, cells):
    check([p['page'] for p in data['pages']] == list(range(1, count+1)), 'page coverage')
    work = Counter()
    for page in data['pages']:
        flags = [f for f in data['findings'] if f['page'] == page['page']]
        check(page['flagged'] == len(flags), page['page'])
        work.update(pages=1, readable_pages=int(page['readable_runs'] > 0),
                    skipped=int(bool(page['skipped'])), changes=len(flags),
                    readable=page['readable_runs'], candidates=page['candidate_runs'])
        if page['skipped']:
            work['skip_'+page['skipped']] += 1
        members = set()
        for f in flags + page.get('unchanged', []):
            check(not page['skipped'] and f['page'] == page['page'], 'location')
            ix = [c['index'] for c in f['changes']]
            check(len(ix) == len(set(ix)), 'duplicate change')
            if cells:
                cell = f['cell']
                indices = cell['indices']
                check(len(indices) == len(set(indices)) == len(f['proposed']) == len(f['original']),
                      'character accounting')
                check(set(ix) <= set(indices), 'change outside members')
                check(cell['sign_indices'] == [k for k, c in zip(indices, f['proposed']) if c in '()+-'],
                      'sign evidence')
                check(contains([cell['bounds']['x']-.001, 0,
                                cell['bounds']['x']+cell['bounds']['w']+.001, 0], f['bbox']),
                      'estimated bounds exclude ink')
                ix = indices
            check(not members.intersection(ix), 'glyph used twice')
            members.update(ix)
        if cells:
            check(page['readable_runs'] == len(flags)+len(page['unchanged']), 'unaccounted reading')
            check(page['candidate_runs'] == page['withheld_boundaries']+page['readable_runs'],
                  'unaccounted candidate')
    check(work['changes'] == len(data['findings']), 'unassigned flag')
    return work


def bucketize(alerts, targets):
    out = [[] for _ in targets]
    outside = 0
    for f in alerts:
        hits = [i for i, t in enumerate(targets) if inside(f['bbox'], t['rect'])]
        check(len(hits) <= 1, 'overlapping targets')
        if hits:
            out[hits[0]].append(f)
        else:
            outside += 1
    return out, outside


def geometry(f, t):
    b = f['cell']['bounds']
    l, y, r, z = t['cell']
    a, u, d, v = b['x'], b['y'], b['x']+b['w'], b['y']+b['h']
    intersection = max(0, min(d, r)-max(l, a))
    union = (r-l)+(d-a)-intersection
    area = intersection * max(0, min(v, z)-max(y, u))
    return dict(iou=round(intersection/union, 6),
                area_iou=round(area/((r-l)*(z-y)+(d-a)*(v-u)-area), 6),
                sides_close=max(abs(l-a), abs(r-d)) <= 1,
                four_close=max(abs(l-a), abs(r-d), abs(y-u), abs(z-v)) <= 1,
                overhang=not contains(t['cell'], f['bbox']))


def score_doc(doc, arm, base, new, proof, fault=FAULT):
    targets = doc['targets']
    a, oa = bucketize(base['findings'], targets)
    b, ob = bucketize(new['findings'], targets)
    all_hits, oc = bucketize(new['findings']+new['pages'][0]['unchanged'], targets)
    rows = []
    for i, t in enumerate(targets):
        expected = normal(t['amount'])
        raw = normal(t.get('metadata', expected.translate(fault) if arm == 'altered' else expected))
        simple = classify(a[i], expected, raw, t['rect'])
        candidate = classify(b[i], expected, raw, t['rect'])
        complete = classify(all_hits[i], expected, raw, t['rect'], True)
        r = dict(id=doc['id'], target=i, design=doc.get('design', doc['id']),
                 mode=doc.get('mode', arm), style=t['style'], changed=raw != expected,
                 baseline=simple, cells=candidate, all_readings=complete)
        if 'design' in doc:
            r['border'] = 'ruled' if proof[doc['design']]['ruled'][i] else 'open'
            if 'merged' in proof[doc['design']]:
                r['merged'] = proof[doc['design']]['merged'][i]
        for label, hits in [('baseline', a[i]), ('cells', b[i]), ('all_readings', all_hits[i])]:
            r[label+'_sign_error'] = bool(hits and (len(hits) != 1 or
                                            signs(hits[0]['proposed']) != signs(expected)))
        if len(all_hits[i]) == 1:
            f, = all_hits[i]
            c = f['cell']
            r['ownership'] = c['ownership']
            r['edges'] = [c[k]['method'] for k in ('left', 'right', 'top', 'bottom')]
            if 'cell' in t:
                r.update(geometry(f, t))
        if simple not in ('exact', 'quiet', 'empty') or complete not in ('exact', 'empty'):
            r['baseline_pairs'] = [[f['original'], f['proposed']] for f in a[i]]
            r['cell_pairs'] = [[f['original'], f['proposed']] for f in all_hits[i]]
        rows.append(r)
    return rows, Counter(baseline=oa, cells=ob, all_readings=oc)


def summarize(rows):
    result = dict(placements=len(rows), changed=sum(r['changed'] for r in rows))
    for k in ('baseline', 'cells', 'all_readings'):
        states = Counter(r[k] for r in rows)
        result[k] = dict(states, unsafe=sum(v for n, v in states.items()
                                             if n not in ('quiet', 'empty', 'exact')),
                         sign_error=sum(r[k+'_sign_error'] for r in rows))
    result['gained'] = sum(r['baseline'] != 'exact' and r['cells'] == 'exact' for r in rows)
    result['lost'] = sum(r['baseline'] == 'exact' and r['cells'] != 'exact' for r in rows)
    result['retained'] = sum(r['baseline'] == r['cells'] == 'exact' for r in rows)
    fields = [r for r in rows if 'iou' in r]
    if fields:
        result['bounds'] = dict(read=len(fields),
            mean_iou=round(sum(r['iou'] for r in fields)/len(fields), 4),
            mean_area_iou=round(sum(r['area_iou'] for r in fields)/len(fields), 4),
            **{k:sum(r[k] for r in fields) for k in ('sides_close', 'four_close', 'overhang')})
    return result


def inventory(path, extension, ids):
    check({p.stem for p in path.glob('*.'+extension)} == set(ids), path)


def run(public, synthetic, control, baseline, cells, output, transfer=False):
    root = HERE/'transfer' if transfer else HERE
    fault = SECOND_FAULT if transfer else FAULT
    for line in (root/'SHA256SUMS').read_text().splitlines():
        sha, name = line.split()
        check(digest(root/name) == sha, name)
    pairs = load(root/'public/proof.json')['cases']
    fresh = load(root/'public/truth.json')
    fake = load(root/'synthetic/truth.json')
    proof = load(root/'synthetic/proof.json')['designs']
    hashes = {v['id']:v['sha256'] for d in proof.values() for v in d['files'].values()}
    untouched = load(root/'control/truth.json')
    cuts = load(root/'control/proof.json')['pages']
    full = load(root/'control/manifest.json')['sources']
    groups = {v:(public/v, fresh, {p['id']:p[v+'_sha256'] for p in pairs})
              for v in ['original','altered']}
    for variant in ('authored','shifted'):
        groups[variant] = (synthetic/'pdfs', fake, hashes)
    groups['controls'] = (control/'original', untouched, {p['id']:p['original_sha256'] for p in cuts})
    groups['full'] = (control/'pdfs', full, {p['id']:p['sha256'] for p in full})
    output.mkdir(parents=True, exist_ok=True)
    summary = {}
    for arm, (path, docs, checksums) in groups.items():
        rows, outside, coverage = [], Counter(), {}
        ids = [doc['id'] for doc in docs]
        check(len(set(ids)) == len(ids) and set(ids) == set(checksums), arm)
        inventory(path, 'pdf', ids)
        for reader in [baseline,cells]:
            inventory(reader/arm, 'json', ids)
        for doc in docs:
            stem = doc['id']
            check(digest(path/(stem+'.pdf')) == checksums[stem], stem)
            before, after = [load(reader/arm/(stem+'.json')) for reader in (baseline, cells)]
            n = doc['pages'] if arm == 'full' else 1
            coverage[stem] = dict(baseline=validate(before, n, False), cells=validate(after, n, True))
            if arm != 'full':
                detail, other = score_doc(doc, arm, before, after, proof, fault)
                rows.extend(detail)
                outside.update(other)
        details = dict(work={k:sum((d[k] for d in coverage.values()), Counter())
                             for k in ('baseline','cells')})
        if rows:
            details['totals'] = summarize(rows)
            details['outside'] = outside
            for key in ('design', 'mode', 'style', 'border', 'merged'):
                by = defaultdict(list)
                for row in rows:
                    if key in row:
                        by[row[key]].append(row)
                if len(by) > 1:
                    details[key] = {k:summarize(v) for k,v in by.items()}
            if arm in ('authored','shifted'):
                for border in ('open','ruled'):
                    details[border+'_wide'] = summarize([r for r in rows if r['border']==border and r['style']=='wide'])
            (output/(arm+'.json')).write_text('[\n'+',\n'.join(json.dumps(r,sort_keys=True) for r in rows)+'\n]\n')
        else:
            details['documents'] = coverage
        summary[arm] = details
    (output/'summary.json').write_text(json.dumps(summary, sort_keys=True, indent=2)+'\n')


if __name__ == '__main__':
    cli = argparse.ArgumentParser(description=__doc__)
    for arg in ('public','synthetic','control','baseline','cells','output'):
        cli.add_argument(arg,type=Path)
    cli.add_argument('--transfer', action='store_true')
    run(**vars(cli.parse_args()))
