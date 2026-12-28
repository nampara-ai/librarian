"""Share of true values that stand in the words of the parse: the most that pointing can reach. usage: ceiling.py LAYOUTS"""
import json,re,sys,glob,collections
from pathlib import Path
sys.path.insert(0,'.')
import split
h=json.load(open('split.json')); L=Path(sys.argv[1])
norm=lambda s: re.sub(r'[^0-9a-z%$]+','',str(s).lower())
def leaves(v,p=''):
    if isinstance(v,dict):
        for k,x in v.items(): yield from leaves(x,p+'.'+k)
    elif isinstance(v,list):
        for x in v: yield from leaves(x,p+'[]')
    else: yield p,v
tot=collections.Counter(); bt=collections.defaultdict(collections.Counter); ex={}
for r in split.load():
    if h[r['id']][1]!='dev': continue
    f=L/(Path(r['pdf']).stem+'.layout.json')
    if not f.exists(): continue
    d=json.load(open(f)); words=[w['text'] for p in d['pages'] for w in p['words']]
    if len(words)<50: tot['unread documents']+=1; k=h[r['id']][0]; ex.setdefault(k,r['id']); bt[k]['documents']+=1; bt[k]['unread']+=1; bt[k]['string missing']+=sum(1 for p,v in leaves(json.loads(r['expected_output'])) if v is not None and not isinstance(v,bool)); continue
    text=norm(''.join(words)); c=collections.Counter(); miss=[]
    for p,v in leaves(json.loads(r['expected_output'])):
        if v is None: c['null']+=1; continue
        if isinstance(v,bool): c['bool']+=1; continue
        n=norm(v)
        if isinstance(v,float) and v==int(v) and norm(int(v)) in text: n=norm(int(v))
        ok=n in text and n!=''
        kind='number' if isinstance(v,(int,float)) else 'string'
        c[kind+(' found' if ok else ' missing')]+=1
        if not ok: miss.append((p.split('.')[-1],v))
    tot+=c; k=h[r['id']][0]; ex.setdefault(k,r['id']); bt[k]+=c; bt[k]['documents']+=1
    if '-v' in sys.argv: print(f"{r['id'][:50]:50} {len(words):5} words",dict(c),[(a,str(b)[:28]) for a,b in miss[:4]])
print(dict(tot))

print('type      docs unread  values  verbatim  example')
for k,c in sorted(bt.items(), key=lambda x:(x[1]['string found']+x[1]['number found'])/max(1,sum(v for q,v in x[1].items() if 'ing' in q or 'number' in q))):
    f=c['string found']+c['number found']; m=c['string missing']+c['number missing']
    print(f"{k} {c['documents']:5} {c['unread']:6} {f+m:7} {100*f/max(1,f+m):8.1f}%  {ex[k]}")
