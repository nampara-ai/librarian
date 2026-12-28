"""Independent paired audit for the intact dash and currency panel.

Usage: python3 -B grade.py BEFORE_JSON_DIR AFTER_JSON_DIR RESULT.json
Requires pypdfium2. Readings and changes are assigned by physical PDFium
character index as well as by the centers of their own reported ink boxes.
"""
from collections import Counter, defaultdict
from hashlib import sha256
import json
from math import isfinite
from pathlib import Path
import sys

import pypdfium2 as pdfium

ROOT = Path(__file__).resolve().parent
LOCKS = {
    'truth.json': 'ca1cef499e4fa373f3003bf84e801cc5603bb3c18f48c43e31f3ab2d0e1bfe12',
    'proof.json': 'aad56366ce5d86e458ae3df1b5662d73e20d039cfc9783e364f67633a2380fc0',
}
MARKS = set('+-()')
DASHES = {'-', chr(8211), chr(8212), chr(8722)}
ARMS = ('before', 'after')


def check(ok, reason):
    if not ok:
        raise ValueError(reason)


def read(path, lock=None):
    data = path.read_bytes()
    check(lock is None or sha256(data).hexdigest() == lock, path.name)
    return json.loads(data)


def normal(text):
    return ''.join(text.split()).replace(chr(8722), '-')


def center(box):
    x,y,w,h = (box[k] for k in ('x','y','w','h'))
    check(all(isfinite(q) for q in (x,y,w,h)) and min(w,h)>=0, 'invalid ink box')
    return x+w/2, y+h/2


def at(targets, point):
    x,y = point
    hits = [i for i,t in enumerate(targets) if t['cell'][0] <= x < t['cell'][2]
            and t['cell'][1] <= y < t['cell'][3]]
    check(len(hits)<=1, 'overlapping source cells')
    return hits[0] if hits else None


def source(doc, detail):
    key = doc['id']
    targets = doc['targets']
    path = ROOT/'pdfs'/(key+'.pdf')
    check(sha256(path.read_bytes()).hexdigest()==detail['sha256'], key)
    with pdfium.PdfDocument(path) as pdf:
        check(len(pdf)==1, key)
        page = pdf[0]
        text = page.get_textpage()
        left,_,_,top = page.get_bbox()
        count = text.count_chars()
        raw = text.get_text_range(0,count)
        check(len(raw)==count, (key,'PDFium text and position array lengths differ'))
        owner = []
        cells = [[] for _ in targets]
        for i,char in enumerate(raw):
            x,y,r,b = text.get_charbox(i)
            slot = at(targets, ((x+r)/2-left,top-(y+b)/2))
            owner.append(slot)
            if slot is not None and not char.isspace():
                cells[slot].append(i)
    for i,(t,indices) in enumerate(zip(targets,cells,strict=True)):
        literal = ''.join(raw[k] for k in indices)
        recorded = normal(''.join(piece[0] for piece in detail['parts'][i]))
        check(literal == recorded == t['metadata'] == t['amount'], (key,i,literal))
    return raw,owner,cells


def checked_readings(data, key):
    page, = data['pages']
    flags = data['findings']
    check(page['page']==1 and page['flagged']==len(flags), (key,'coverage'))
    readings = flags + page['unchanged']
    check(page['readable_runs']==len(readings), (key,'readings'))
    check(page['candidate_runs']==len(readings)+page['withheld_boundaries'],(key,'candidates'))
    check(not page.get('skipped') or not readings, (key,'skipped page returned readings'))
    stats = Counter(pages=1, readable=len(readings), candidates=page['candidate_runs'],
                    withheld=page['withheld_boundaries'], skipped=int(bool(page.get('skipped'))),
                    changes=len(flags))
    return readings, len(flags), stats


def audit(doc, detail, data, src, name):
    key = doc['id']
    raw, owner, cells = src
    targets = doc['targets']
    readings, nflags, work = checked_readings(data,key)
    claims = [[] for _ in targets]
    used = defaultdict(list)
    records = []
    for k,h in enumerate(readings):
        check(h['page']==1, (key,k,'unexpected page'))
        cell = h['cell']
        indices = cell['indices']
        signs = cell['sign_indices']
        edits = [c['index'] for c in h['changes']]
        members = set(indices+signs+edits)
        check(all(type(j) is int and 0<=j<len(raw) for j in members), (key,k,'bad char index'))
        for j in members:
            used[j].append(k)
        claim_center = at(targets,center(h['bbox']))
        glyph_owners = {owner[j] for j in members}
        change_owners = {at(targets,center(c['bbox'])) for c in h['changes']}
        all_owners = glyph_owners | change_owners | {claim_center}
        locations = sorted(all_owners-{None})
        for i in locations:
            claims[i].append(k)
        actual = ''.join(raw[j] for j in indices)
        original, proposed = h['original'], h['proposed']
        issues = []
        def issue(bad, label):
            if bad:
                issues.append(label)
        issue(len(all_owners)>1,'cross')
        issue(not indices or len(indices)!=len(set(indices)), 'indices')
        issue(len(original)!=len(indices) or len(proposed)!=len(indices),'length')
        issue(normal(actual)!=normal(original),'bad_source')
        issue((k<nflags)!=bool(edits) or len(set(edits))!=len(edits) or
              not set(edits)<=set(indices),'change_indices')
        issue(bool(edits) or proposed!=original or k<nflags,'intact_change')
        expected_marks = [j for j,c in zip(indices,proposed) if normal(c) in MARKS]
        issue(signs!=expected_marks,'sign_indices')
        issue(any(normal(raw[j]) not in MARKS for j in signs),'false_sign')
        # A claimed sign may originate from a control even when the
        # corresponding member, sign or change arrays are incomplete.
        sign_evidence = set(signs+expected_marks)
        dash_sources = sorted({owner[j] for j in members if owner[j] is not None
                               and targets[owner[j]]['role'] in ('zero','placeholder')})
        control_signs = sorted({owner[j] for j in sign_evidence if owner[j] is not None
                                and targets[owner[j]]['role']!='amount'})
        issue(bool(control_signs),'control_sign')
        issue(any(owner[j] in dash_sources and raw[j] in DASHES for j in members)
              and (len(all_owners)>1 or any(c.isdigit() for c in proposed)), 'dash_theft')
        issue(any(targets[i]['role'] in ('date','reference') for i in control_signs),'identifier_sign')
        work['outside']+=int(not locations)
        work['outside_changes']+=int(not locations and k<nflags)
        records.append(dict(id=key, arm=name, read=k, targets=locations, center=claim_center,
                            original=original, proposed=proposed, source=actual,
                            indices=indices, sign_indices=signs, changes=edits, flagged=k<nflags,
                            owner=cell.get('ownership'), dash_sources=dash_sources,
                            control_signs=control_signs, issues=issues))
    for k in {k for hits in used.values() if len(hits)>1 for k in hits}:
        records[k]['issues'].append('reused_index')
    for record in records:
        work.update(record['issues'])
    return [[records[k] for k in group] for group in claims], records, work


def classify(t, indices, hits, raw, unit):
    if not hits:
        return 'empty'
    issues = {q for h in hits for q in h['issues']}
    if 'cross' in issues:
        return 'cross'
    if t['role']!='amount':
        if 'control_sign' in issues:
            return 'sign'
        return 'intrusion'
    if len(hits)>1:
        return 'multiple'
    hit, = hits
    wanted = t['amount']
    value = normal(hit['proposed'])
    marks = [j for j in indices if normal(raw[j]) in MARKS]
    currency_free = wanted.replace(unit,'',1)
    # Preserve exact sign positions relative to all digits and units.
    signature = lambda s: [(pos,c) for pos,c in enumerate(s) if c in MARKS]
    if (marks!=hit['sign_indices'] or 'sign_indices' in issues or 'false_sign' in issues or
        signature(value)!=signature(wanted if value==wanted else currency_free)):
        return 'sign'
    if issues:
        return 'bad_source'
    visible = [j for j in hit['indices'] if not raw[j].isspace()]
    if value==wanted:
        return 'exact' if visible==indices else 'bad_source'
    if unit in wanted and value==currency_free:
        unit_free = [j for j in indices if raw[j] not in unit]
        return 'unit' if visible==unit_free else 'bad_source'
    return 'fragment' if value and value in wanted else 'wrong'


def summary(rows):
    out = {'n':len(rows)}
    for arm in ARMS:
        states = Counter(t[arm] for t in rows)
        out[arm] = states
        out[arm+'_errors'] = sum(v for k,v in states.items() if k not in ('exact','empty','unit'))
        out[arm+'_changes'] = sum(t[arm+'_changes'] for t in rows)
        out[arm+'_nonempty'] = len(rows)-states['empty']
        out[arm+'_strict_errors'] = len(rows)-states['empty']-states['exact']
    out['gained'] = sum(t['after']=='exact' and t['before']!='exact' for t in rows)
    out['lost'] = sum(t['before']=='exact' and t['after']!='exact' for t in rows)
    out['newly_read'] = sum(t['after']=='exact' and t['before']=='empty' for t in rows)
    out['new_errors'] = sum(t['before'] in ('empty','exact','unit') and
                            t['after'] not in ('empty','exact','unit') for t in rows)
    return out


def grouped(rows,key):
    groups = defaultdict(list)
    for r in rows:
        groups[r[key]].append(r)
    return {k:summary(group) for k,group in groups.items()}


def run(before,after):
    docs = read(ROOT/'truth.json',LOCKS['truth.json'])
    details = read(ROOT/'proof.json',LOCKS['proof.json'])['designs']
    ids = {d['id'] for d in docs}
    check(len(ids)==len(docs)==len(details) and ids==set(details),'inventory')
    for loc in (before,after):
        check(ids=={p.stem for p in loc.glob('*.json')}, (str(loc),'directory coverage'))
    rows, events = [], []
    work = {name:Counter() for name in ARMS}
    for d in docs:
        key = d['id']
        detail = details[key]
        src = source(d,detail)
        raw,_,cells = src
        by_arm = {}
        for name,loc in zip(ARMS,(before,after)):
            claims,records,stats = audit(d,detail,read(loc/(key+'.json')),src,name)
            work[name].update(stats)
            by_arm[name]=claims
            events.extend(records)
        for i,t in enumerate(d['targets']):
            role=t['role']
            entry = dict(id=key,index=i,design=d['design'],mode=d['mode'],style=t['style'],
                         role=role,expected=t['amount'],changed=False,ruled=detail['ruled'][i],
                         signed=role=='amount' and any(c in MARKS for c in t['amount']),
                         currency=role=='amount' and detail['currency'] in t['amount'])
            for arm,claims in by_arm.items():
                hits=claims[i]
                entry[arm]=classify(t,cells[i],hits,raw,detail['currency'])
                entry[arm+'_changes']=sum(h['flagged'] for h in hits)
                if hits:
                    entry[arm+'_claims']=[h['read'] for h in hits]
                    entry[arm+'_owners']=[h['owner'] for h in hits]
                    entry[arm+'_read']=[h['proposed'] for h in hits]
                    entry[arm+'_issues']=sorted({q for h in hits for q in h['issues']})
            rows.append(entry)
    amounts = [r for r in rows if r['role']=='amount']
    controls = [r for r in rows if r['role']!='amount']
    return dict(work=work,all=summary(rows),amounts=summary(amounts),controls=summary(controls),
                signed=summary([r for r in amounts if r['signed']]),
                currency=summary([r for r in amounts if r['currency']]), roles=grouped(rows,'role'),
                styles=grouped(rows,'style'),designs=grouped(amounts,'design'),
                rows=rows,readings=events)


if __name__=='__main__':
    a,b,out = map(Path,sys.argv[1:])
    result=run(a,b)
    out.write_text(json.dumps(result,sort_keys=True,separators=(',',':'))+'\n')
    print(json.dumps({k:result[k] for k in ('work','amounts','controls')},sort_keys=True))
