"""Fields won and lost between two runs, per document of the development half. usage: by_doc.py RUN_A RUN_B"""
import json,sys
sys.path[:0]=['.','scorer']
import score,split
from pathlib import Path
from collections import Counter
a,b=sys.argv[1:3]; h=json.load(open('split.json')); all_=Counter()
for r in split.load():
    t,k=h[r['id']]; pa,pb=[Path(x)/f"{score.name(r['id'])}.json" for x in (a,b)]
    if not pa.exists() or not pb.exists(): continue
    sa,sb=[{str(x[1]):x[0] for x in score.score(r,json.load(open(p))['data'])[2]} for p in (pa,pb)]
    c=Counter()
    for g in set(sa)|set(sb):
        x,y=sa.get(g),sb.get(g)
        if x==y: continue
        if y=='exact': c['won']+=1
        elif x=='exact': c['lost to '+str(y)]+=1
        elif y in('wrong','invented'): c['now '+y]+=1
        elif x in('wrong','invented'): c['no longer '+x]+=1
    if c: print(f"{t[:8]} {r['id']:52.52}",dict(c)); all_+=c
print('all',dict(all_))
