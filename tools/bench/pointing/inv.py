"""What the values filled in where nothing belongs, and the wrong ones, are made of. Development half. usage: inv.py PRED_DIR"""
import sys,json,collections
sys.path[:0]=['.','scorer']
import score, split
h=json.load(open('split.json')); by=collections.Counter(); ex=collections.defaultdict(list); conf=collections.defaultdict(list)
for r in split.load():
    if h[r['id']][1]!='dev': continue
    try: p=json.load(open(f"{sys.argv[1]}/{score.name(r['id'])}.json"))
    except FileNotFoundError: continue
    f,c,d=score.score(r,p['data']); F={x['path']:x for x in p['fields']}
    for k,g,q,tv,pv in d:
        if k not in('invented','wrong','exact'): continue
        x=F.get(score.pointer(q or g),{}); place=x.get('place'); lst='list' if '[' in (q or g) else 'single'
        by[(k,lst,place)]+=1; conf[(k,lst,place)].append(x.get('confidence',0))
        if k!='exact': ex[(k,lst,place)].append((h[r['id']][0][:8],(q or g)[-34:],str(x.get('caption'))[:34],str(x.get('printed'))[:34],round(x.get('confidence',0),2)))
print(f"{'':42} n   right among those of this place")
for (lst,pl) in sorted({(a[1],a[2]) for a in by},key=str):
    e,w,i=(by[(k,lst,pl)] for k in('exact','wrong','invented')); print(f"{lst:7} {str(pl):8} exact {e:5} wrong {w:4} invented {i:4}   {100*e/(e+w+i):.0f}%")
import random; random.seed(3)
for k in ('invented','wrong'):
    for key in sorted(ex,key=str):
        if key[0]==k and key[1]=='single':
            print(key); [print('   ',*y,sep=' | ') for y in random.sample(ex[key],min(9,len(ex[key])))]
