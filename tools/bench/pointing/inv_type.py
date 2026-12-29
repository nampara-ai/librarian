"""Values filled in where nothing belongs, for one type of the development half. usage: inv_type.py PRED_DIR TYPE [N]"""
import sys,json
sys.path[:0]=['.','scorer']
import score, split
h=json.load(open('split.json')); n=int(sys.argv[3]) if len(sys.argv)>3 else 40
for r in split.load():
    if h[r['id']][1]!='dev' or h[r['id']][0][:8]!=sys.argv[2]: continue
    try: p=json.load(open(f"{sys.argv[1]}/{score.name(r['id'])}.json"))
    except FileNotFoundError: continue
    f,c,d=score.score(r,p['data']); F={x['path']:x for x in p['fields']}
    for k,g,q,tv,pv in d:
        if k in('invented','wrong') and n>0:
            n-=1; x=F.get(score.pointer(q or g),{}); print(k[:3],r['id'][-18:],(q or g)[-38:].ljust(38),'true',repr(tv)[:22].ljust(22),'ours',repr(x.get('printed'))[:26].ljust(26),x.get('place'),repr(x.get('caption'))[:40],round(x.get('confidence',0),2))
