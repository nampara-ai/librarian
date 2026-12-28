"""Fields that one run gives right and another does not, by type. usage: changed.py OLD NEW TYPE [N]"""
import sys,json,collections
sys.path[:0]=['.','scorer']
import score, split
h=json.load(open('split.json')); N=int(sys.argv[4]) if len(sys.argv)>4 else 20; n=0; c=collections.Counter()
for r in split.load():
    t,k=h[r['id']]
    if k!='dev' or t[:8]!=sys.argv[3]: continue
    from pathlib import Path
    if not all(Path(f"{d}/{score.name(r['id'])}.json").exists() for d in sys.argv[1:3]): continue
    R=[]
    for d in sys.argv[1:3]:
        p=json.load(open(f"{d}/{score.name(r['id'])}.json")); R.append({g:(kind,pv) for kind,g,q,tv,pv in score.score(r,p['data'])[2] if g})
        if len(R)==1: T={g:tv for kind,g,q,tv,pv in score.score(r,p['data'])[2] if g}
    for g,(kind,pv) in R[0].items():
        new=R[1].get(g,('gone',None))
        if (kind=='exact')!=(new[0]=='exact'):
            c[(kind,new[0])]+=1; n+=1
            if n<=N: print(r['id'][-26:],g,'true',repr(T[g])[:34],'|',kind,repr(pv)[:34],'->',new[0],repr(new[1])[:44])
print(dict(c))
