"""How much of a document the reading without a schema gives back. usage: describe.py BIN LAYOUTS [DUMP_DIR]
Mean over types: share of the true values that stand as a value in the result; share of the names given that hold no digit and at most five words."""
import sys,json,subprocess,collections,re,tempfile
from pathlib import Path
sys.path[:0]=['.',str(Path(__file__).parent)]
import split
B,L=sys.argv[1:3]; h=json.load(open('split.json')); T=collections.defaultdict(list)
norm=lambda s: re.sub(r'[^0-9a-z.]','',str(s).lower()).strip('.')
def num(s):
    t=re.sub(r'[,$€£%\s]','',str(s)); t='-'+t[1:-1] if t[:1]=='(' and t[-1:]==')' else t
    try: return f"{float(t):g}"
    except ValueError: return norm(s)
def leaves(v,keys=None):
    if isinstance(v,dict):
        for k,x in v.items():
            if keys is not None: keys.append(k)
            yield from leaves(x,keys)
    elif isinstance(v,list):
        for x in v: yield from leaves(x,keys)
    elif v is not None and not isinstance(v,bool) and str(v).strip(): yield num(v)
with tempfile.TemporaryDirectory() as d:
    for r in split.load():
        t,k=h[r['id']]; lay=Path(L)/(Path(r['pdf']).stem+'.layout.json')
        if k!='dev' or not lay.exists(): continue
        o=f"{d}/o.json"; subprocess.run([B,'0.5','-'],input=f"{lay}\t-\t{o}\n",text=True,check=True,stderr=subprocess.DEVNULL)
        data=json.load(open(o))['data']; keys=[]; got=collections.Counter(leaves(data,keys)); want=collections.Counter(leaves(json.loads(r['expected_output'])if isinstance(r['expected_output'],str)else r['expected_output']))
        if len(sys.argv)>3: Path(sys.argv[3]).mkdir(exist_ok=True); json.dump(data,open(f"{sys.argv[3]}/{t[:8]}_{Path(r['pdf']).stem}.json",'w'),indent=1)
        n=sum(want.values()); names=set(keys)
        if n: T[t[:8]].append((sum(min(c,got[v]) for v,c in want.items())/n, sum(not re.search(r'\d',x) and len(x.split('_'))<=5 for x in names)/max(1,len(names)),sum(got.values())))
m=lambda i:[sum(x[i] for x in v)/len(v) for v in T.values()]
print(f"true values present {100*sum(m(0))/len(T):.1f}%   plain names {100*sum(m(1))/len(T):.1f}%   values given {sum(m(2))/len(T):.0f}   ({len(T)} types)")
print('  '.join(f"{t} {100*sum(x[0] for x in v)/len(v):.0f}/{100*sum(x[1] for x in v)/len(v):.0f}" for t,v in sorted(T.items())))
