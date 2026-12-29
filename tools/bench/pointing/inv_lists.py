"""Values filled in where nothing belongs, in lists: by document and list, with what the list truly holds. Development half. usage: inv_lists.py PRED_DIR [MIN]"""
import sys,json,collections,re
sys.path[:0]=['.','scorer']
import score, split
h=json.load(open('split.json')); low=int(sys.argv[2]) if len(sys.argv)>2 else 8
for r in split.load():
    if h[r['id']][1]!='dev': continue
    try: p=json.load(open(f"{sys.argv[1]}/{score.name(r['id'])}.json"))
    except FileNotFoundError: continue
    f,c,d=score.score(r,p['data']); F={x['path']:x for x in p['fields']}; by=collections.defaultdict(collections.Counter); ex=collections.defaultdict(list)
    for k,g,q,tv,pv in d:
        path=q or g
        if '[' not in path: continue
        key=re.sub(r'\[\d+\]','[]',path); by[key][k]+=1
        if k=='invented': x=F.get(score.pointer(path),{}); ex[key].append(f"{path[-26:]}={str(x.get('printed'))[:22]!r} <{str(x.get('caption'))[:22]}> {x.get('confidence',0):.2f}")
    for key,c in sorted(by.items(),key=lambda z:-z[1]['invented']):
        if c['invented']>=low: print(h[r['id']][0][:8],r['id'][-26:],key,dict(c),ex[key][:3])
