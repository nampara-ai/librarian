"""Errors of one development document. usage: why.py PRED_DIR ID_PART [classes]"""
import sys,json
sys.path[:0]=['.','scorer']
import score, split
h=json.load(open('split.json')); keep=(sys.argv[3] if len(sys.argv)>3 else 'wrong,invented,abstained').split(',')
for r in split.load():
    if h[r['id']][1]!='dev' or sys.argv[2] not in r['id']: continue
    p=json.load(open(f"{sys.argv[1]}/{score.name(r['id'])}.json")); f,c,d=score.score(r,p['data'])
    by={x['path']:x for x in p['fields']}
    print('==',r['id'],round(f,3),dict(c)); seen={}
    for k,g,q,tv,pv in d:
        if k not in keep: continue
        path='/'+(q or g).replace('.','/').replace('[','/').replace(']','')
        x=by.get(path,{}); key=(k,''.join(ch for ch in (g or q) if not ch.isdigit())); seen[key]=seen.get(key,0)+1
        if seen[key]>2: continue
        print(f"{k:9} {(g or q)[:44]:44} true={str(tv)[:34]!r:36} ours={str(pv)[:34]!r:36} {x.get('status','')} {x.get('caption','')!r} {str(x.get('printed'))[:30]!r} {x.get('confidence',0):.2f}")
