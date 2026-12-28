"""Values invented or wrong with their captions. usage: invented.py PRED TYPE [KIND] [MINCONF] [N]"""
import sys,json
from pathlib import Path
sys.path[:0]=['.','scorer']
import score, split
h=json.load(open('split.json')); K=sys.argv[3] if len(sys.argv)>3 else 'invented'; C=float(sys.argv[4]) if len(sys.argv)>4 else 0; N=int(sys.argv[5]) if len(sys.argv)>5 else 60; n=0
for r in split.load():
    t,k=h[r['id']]; f=Path(sys.argv[1])/f"{score.name(r['id'])}.json"
    if k!='dev' or t[:8]!=sys.argv[2] or not f.exists(): continue
    p=json.load(open(f)); F={x['path']:x for x in p['fields']}
    for kind,g,q,tv,pv in score.score(r,p['data'])[2]:
        x=F.get(score.pointer(q)) if q else None
        if kind==K and x and x['confidence']>=C and n<N: n+=1; print(r['id'][-16:],q[:52].ljust(52),'true',repr(tv)[:26].ljust(26),'ours',repr(x.get('printed'))[:36].ljust(36),x.get('place'),repr(x.get('caption'))[:40],round(x['confidence'],2),x.get('page'))
