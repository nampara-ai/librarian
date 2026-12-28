"""Report cohort aggregates without publishing individual predictions or labels."""
import json,collections,itertools
from pathlib import Path
from score import aggregate,compare
G=['court','official','finance','papers']
def raw(run,g):
    p=Path('private')/run/(g+'.json')
    return json.loads(p.read_text()) if p.exists() else []
def primary(g):
    return 'period' if g in ('finance','official') else 'grid'
def summarize(run,g):
    data=raw(run,g)
    if not data:return None
    totals=aggregate(data)
    totals['routes']=dict(collections.Counter(x['tier'] for x in data))
    r=Path('out')/run/g
    if (r/'receipt.json').exists():
        totals.update(json.loads((r/'receipt.json').read_text()))
        if (r/'stdout').exists():
            obj=[json.loads(l) for l in (r/'stdout').read_text().splitlines() if l.startswith('{')]
            totals['input_pages']=sum(o.get('pages',0) for o in obj)
            totals['attempts']=sum(o.get('attempts',0) for o in obj)
            totals['ocr_pages']=sum(o.get('ocr_pages',0) for o in obj)
    return totals
def sample(rows,g,which):
    if which=='unseen_domain' and g=='official':return [r for r in rows if r['id'].split('p')[0]!='usa']
    if which=='unique' and g=='court':
        truth=json.loads(Path('court/truth.json').read_text())
        out=[]
        for doc,r in zip(truth,rows,strict=True):
            vals=[v[1] for v in doc['rows']]
            out.append(dict(r,hits=[h for h,v in zip(r['hits'],vals,strict=True) if vals.count(v)==1]))
        return [r for r in out if r['hits']]
    return rows
def main():
    totals={}
    for d in sorted(Path('private').iterdir()):
        totals[d.name]={p.stem:summarize(d.name,p.stem) for p in sorted(d.glob('*.json'))}
    tests={}
    for s,a,b in [("","24a91c8-replay","e706772-replay"),("","9c409af-fast","fixed-fast"),("","9c409af-fast","894abf5-fast"),("slice","24a91c8-replay","e706772-replay"),("slice","e706772-replay","240a0e8-replay"),
                  ("slice","240a0e8-replay","894abf5-replay"),("slice","894abf5-replay","894abf5-fast"),
                  ("","005f9d4-fast","894abf5-fast"),("slice","894abf5-select","894abf5-layout"),
                  ("slice","894abf5-layout","894abf5-standard"),("slice","9c409af-fast","fixed-fast"),
                  ("slice","9c409af-fast","894abf5-fast")]:
        for g in G:
            x,y=raw(a,s+g),raw(b,s+g)
            if not x or not y:continue
            for which in (['all','unseen_domain'] if g=='official' else ['all','unique'] if g=='court' else ['all']):
                left,right=sample(x,g,which),sample(y,g,which)
                if not left or not right:continue
                key=f'{a} vs {b} {s}{g} {which}'
                tests[key]=dict(n=aggregate(left)['targets'],metric=primary(g),
                     start=aggregate(left)[primary(g)],end=aggregate(right)[primary(g)])
                if g=='papers':
                    for d in left+right:d['id']=d['id'].rsplit('p',1)[0]
                tests[key].update(compare(left,right,primary(g)))
    for run in totals:
        for g in ['papers','slicepapers']:
            d=raw(run,g)
            if d:
                totals[run][g]['article']=dict(A=aggregate(d[:3]),B=aggregate(d[3:]))
    return dict(totals=totals,paired=tests)
if __name__=='__main__':
    print(json.dumps(main(),indent=2,ensure_ascii=True))
