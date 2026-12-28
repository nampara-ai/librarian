"""Grade previously collected audit JSON against sealed PDF panels."""
from collections import Counter, defaultdict
from pathlib import Path
import json
import sys

import pypdfium2 as pdfium

HERE = Path(__file__).resolve().parent
sys.path.insert(0,str(HERE.parent))
from score import check, digest, inventory, load, normal, signs, validate
from runpy import run_path
fault = run_path(str(HERE/"public/prepare.py"))["FAULT"]

UNITS = str.maketrans('', '', '$€£¥%‰')
BAD = {'cross', 'wrong', 'sign', 'fragment', 'multiple', 'bad_source'}


def inside(point, r):
    return r[0] <= point[0] < r[2] and r[1] <= point[1] < r[3]


def grade(target, hits, points, arm, control=False):
    box = target.get('cell',target['rect'])
    expected = normal(target.get('printed',target['amount']))
    raw = normal(target.get('metadata',expected.translate(fault) if arm=='altered' else expected))
    shown = [normal(h['proposed']) for h in hits]
    sign_hits = [i for h in hits for i in h['cell']['sign_indices'] if inside(points[i],box)]
    values = [h for h in hits if h['changes']]
    if control:
        if sign_hits:
            return 'sign'
        if any(normal(h['proposed']).translate(UNITS) not in expected for h in hits):
            return 'fragment'
        return 'separate' if hits else 'empty'
    if not hits:
        return 'empty'
    if target.get('absent') or not any(c.isdigit() for c in expected):
        return 'sign' if sign_hits else 'cross'
    if len(hits)!=1:
        return 'multiple'
    h=hits[0]
    if not all(inside(points[i],box) for i in h['cell']['indices']):
        return 'cross'
    if signs(shown[0]) != signs(expected):
        return 'sign'
    if shown[0]!=expected:
        if shown[0].translate(UNITS)==expected.translate(UNITS):
            return 'unit'
        return 'fragment' if shown[0] in expected else 'wrong'
    if normal(h['original'])!=raw or (bool(values) != (expected!=raw)):
        return 'bad_source'
    return 'exact'


def audit(doc, pages, source, arm, controls):
    targets = doc['targets']
    key = doc['id']
    with pdfium.PdfDocument(source) as pdf:
        page = pdf[0]
        tp = page.get_textpage()
        left,_,_,top = page.get_bbox()
        def center(i):
            x,y,u,v=tp.get_charbox(i)
            return (x+u)/2-left,top-(y+v)/2
        readings = [j['findings']+j['pages'][0]['unchanged'] for j in pages]
        points={i:center(i) for rr in readings for f in rr for i in f['cell']['indices']}
    rows = []
    groups = [set(),set()]
    for i,t in enumerate(targets+controls):
        box = t.get('cell',t['rect'])
        text = normal(t.get('printed',t['amount']))
        raw = normal(t.get('metadata',text.translate(fault) if arm=='altered' else text))
        role = ('control' if i>=len(targets) else 'ambiguous' if t.get('ambiguous')
                else 'blank' if t.get('absent') else 'dash' if not any(c.isdigit() for c in text)
                else 'rate' if t['style'].startswith('rate_') else 'amount')
        row = dict(id=key,index=i,design=doc.get('design',key),mode=doc.get('mode',arm),
                   style=t['style'], role=role, changed=text!=raw, signed=bool(signs(text)))
        for variant,reads in enumerate(readings):
            name = ('before','after')[variant]
            claims = []
            for k,f in enumerate(reads):
                b = f['bbox']
                hits = inside((b['x']+b['w']/2,b['y']+b['h']/2),box)
                if hits or any(inside(points[idx],box) for idx in f['cell']['indices']):
                    claims.append(f)
                    groups[variant].add(k)
            row[name] = grade(t, claims, points, arm, role=='control')
            row[name+'_changes'] = sum(bool(h['changes']) for h in claims)
            if claims:
                row[name+'_owners'] = [h['cell']['ownership'] for h in claims]
            if row[name] in BAD or row[name]=='unit':
                row[name+'_read'] = [h['proposed'] for h in claims]
                row['expected'] = text
        rows.append(row)
    outside=Counter()
    for idx,name in enumerate(('before','after')):
        extra=[f for k,f in enumerate(readings[idx]) if k not in groups[idx]]
        outside[name]=len(extra)
        outside[name+'_changes']=sum(bool(f['changes']) for f in extra)
    return rows,outside


def counts(rows):
    ret = dict(n=len(rows))
    for name in ['before','after']:
        ret[name]=dict(Counter(r[name] for r in rows))
        ret[name+'_errors']=sum(r[name] in BAD for r in rows)
        ret[name+'_changes']=sum(r[name+'_changes'] for r in rows)
    ret['gained']=sum(r['before']!='exact' and r['after']=='exact' for r in rows)
    ret['lost']=sum(r['before']=='exact' and r['after']!='exact' for r in rows)
    ret['new_errors']=sum(r['before'] not in BAD and r['after'] in BAD for r in rows)
    ret['newly_read']=sum(r['before']=='empty' and r['after']=='exact' for r in rows)
    return ret


def groupby(rows,key):
    group=defaultdict(list)
    for r in rows:
        group[r[key]].append(r)
    return {k:counts(v) for k,v in group.items()}


def compare(arm, data, source, before, after, dest):
    for line in (data/'SHA256SUMS').read_text().splitlines():
        sha,name=line.split()
        check(digest(data/name)==sha,name)
    proof=load(data/'proof.json')
    docs=load(data/'truth.json')
    controls={}
    if arm=='full':
        docs=load(data/'manifest.json')['sources']
        hashes={d['id']:d['sha256'] for d in docs}
    elif arm=='control':
        hashes={c['id']:c['original_sha256'] for c in proof['pages']}
        controls={d['id']:d['targets'] for d in load(data/'controls.json')}
    elif arm in ('original','altered'):
        hashes={p['id']:p[arm+'_sha256'] for p in proof['cases']}
    elif arm=='stress':
        hashes={k:d['sha256'] for k,d in proof['designs'].items()}
    else:
        hashes={p['id']:p['sha256'] for d in proof['designs'].values() for p in d['files'].values()}
    ids=[d['id'] for d in docs]
    check(len(set(ids))==len(ids) and set(hashes)==set(ids),arm)
    inventory(source,'pdf',ids)
    for out in (before,after):
        inventory(out/arm,'json',ids)
    rows=[]
    work=defaultdict(Counter)
    outside=Counter()
    details={}
    for d in docs:
        key=d['id']
        pdf=source/(key+'.pdf')
        check(digest(pdf)==hashes[key],key)
        reports=[load(r/arm/(key+'.json')) for r in (before,after)]
        for n,j in zip(['before','after'],reports):
            stat=validate(j,d['pages'] if arm=='full' else 1,True)
            work[n].update(stat)
            details.setdefault(key,{})[n]=dict(stat)
        if arm!='full':
            detail,more=audit(d,reports,pdf,arm,controls.get(key,[]))
            rows+=detail
            outside.update(more)
    summary=dict(work=work,outside=outside)
    if rows:
        amounts=[r for r in rows if r['role']=='amount']
        summary.update(roles=groupby(rows,'role'), amounts=counts(amounts),
                       damaged=counts([r for r in amounts if r['changed']]),
                       intact=counts([r for r in amounts if not r['changed']]),
                       signed=counts([r for r in amounts if r['signed']]),
                       styles=groupby(amounts,'style'),designs=groupby(amounts,'design'),
                       modes=groupby(amounts,'mode'))
        (dest/(arm+'.json')).write_text('[\n'+',\n'.join(json.dumps(r,sort_keys=True) for r in rows)+'\n]\n')
    else:
        summary['documents']=details
    return summary


if __name__=='__main__':
    a,b,dest=map(Path,sys.argv[1:4])
    dest.mkdir(exist_ok=True, parents=True)
    totals={}
    args=sys.argv[4:]
    root=HERE
    if args and args[0] in ['--second','--distance','--long','--bookend','--grid','--grid/reserve','--aperture']:
        root=HERE/args[0][2:]
        fault=run_path(str(root/'public/prepare.py'))['FAULT']
        args=args[1:]
    for arg in args:
        arm,path=arg.split('=',1)
        key={'full':'control','original':'public','altered':'public','shifted':'generated'}.get(arm,arm)
        totals[arm]=compare(arm,root/key,Path(path),a,b,dest)
        print(arm,totals[arm].get('amounts',totals[arm]['work']),flush=True)
    (dest/'summary.json').write_text(json.dumps(totals,sort_keys=True,indent=2)+'\n')
