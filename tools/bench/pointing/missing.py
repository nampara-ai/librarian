"""True values not given, by type and field, with what the field was given instead. Development half. usage: missing.py PRED_DIR [MIN_SHARE] [TYPE]"""
import sys,json,collections,re
sys.path[:0]=['.','scorer']
import score, split
h=json.load(open('split.json')); low=float(sys.argv[2]) if len(sys.argv)>2 else 5; by=collections.defaultdict(lambda: collections.defaultdict(collections.Counter)); ex=collections.defaultdict(list); full=collections.Counter()
for r in split.load():
    t,k=h[r['id']]
    if k!='dev' or (len(sys.argv)>3 and t[:8]!=sys.argv[3]): continue
    try: p=json.load(open(f"{sys.argv[1]}/{score.name(r['id'])}.json"))
    except FileNotFoundError: continue
    f,c,d=score.score(r,p['data']); F={x['path']:x for x in p['fields']}
    for k,g,q,tv,pv in d:
        if k in('invented','blank'): continue
        full[t[:8]]+=1; key=re.sub(r'\[\d+\]','[]',g or q); by[t[:8]][key][k]+=1
        if k!='exact': x=F.get(score.pointer(q or g),{}); ex[(t[:8],key)].append((str(tv)[:26],str(pv)[:22],x.get('status')))
for t in by:
    print('##',t,full[t])
    for key,c in sorted(by[t].items(),key=lambda z:-(z[1]['abstained']+z[1]['wrong'])):
        n=c['abstained']+c['wrong']
        if 100*n/full[t]>=low: print(f"   {100*n/full[t]:5.1f}% {key[:58]:58} {dict(c)}  {ex[(t,key)][:2]}")
