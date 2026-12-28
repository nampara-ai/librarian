"""Single values not given or wrong, by field over all types: where the caption was and what stood there. usage: singles.py PRED TYPE [N]"""
import sys,json,collections
from pathlib import Path
sys.path[:0]=['.','scorer']
import score, split
h=json.load(open('split.json')); N=int(sys.argv[3]) if len(sys.argv)>3 else 40; rows=[]
for r in split.load():
    t,k=h[r['id']]; f=Path(sys.argv[1])/f"{score.name(r['id'])}.json"
    if k!='dev' or t[:8]!=sys.argv[2] or not f.exists(): continue
    p=json.load(open(f)); F={x['path']:x for x in p['fields']}
    for kind,g,q,tv,pv in score.score(r,p['data'])[2]:
        if kind in('wrong','abstained') and g and '[' not in g:
            x=F.get('/'+g.replace('.','/'),{}); rows.append((g[:38].ljust(38),r['id'][-12:],kind[:3],repr(tv)[:26].ljust(26),x.get('status','-')[:6].ljust(6),repr(x.get('caption'))[:44].ljust(44),[(a[:18],round(b,2)) for a,b in x.get('offers',[])[:3]]))
rows.sort()
for r in rows[:N]: print(*r)
print(len(rows))
