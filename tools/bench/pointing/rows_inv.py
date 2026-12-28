"""Lists: how many records are true, how many given. Development half. usage: rows_inv.py PRED_DIR"""
import sys,json,collections
sys.path[:0]=['.','scorer']
import score, split
h=json.load(open('split.json')); out=[]
def lists(t,p=''):
    if isinstance(t,dict):
        for k,v in t.items(): yield from lists(v,p+'/'+k)
    elif isinstance(t,list) and (not t or isinstance(t[0],dict)):
        yield p,len(t)
for r in split.load():
    if h[r['id']][1]!='dev': continue
    try: P=json.load(open(f"{sys.argv[1]}/{score.name(r['id'])}.json"))
    except FileNotFoundError: continue
    f,c,d=score.score(r,P['data']); a=dict(lists(json.loads(r['expected_output']))); b=dict(lists(P['data']))
    inv=collections.Counter(); 
    for k,g,q,tv,pv in d:
        if k=='invented': inv['/'+(q or g).split('[')[0].replace('.','/')]+=1
    for k in sorted(set(a)|set(b)):
        if inv[k]>3 or abs(a.get(k,0)-b.get(k,0))>1: 
            ex=[(x['path'],str(x.get('caption'))[:30],x['printed'][:26]) for x in P['fields'] if x['path'].startswith(k+'/') and x['status']=='found'][-3:]
            out.append((inv[k],h[r['id']][0][:8],r['id'][6:40],k,'true',a.get(k),'ours',b.get(k),ex))
for o in sorted(out,key=lambda o:-o[0])[:34]: print(*o)
