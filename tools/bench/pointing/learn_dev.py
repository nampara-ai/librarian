"""What corrected documents of the same type bring: every development document is filled after learning from K others of its type.
usage: learn_dev.py BIN WEIGHTS|- LAYOUTS OUT_DIR [K ...]      Only types with more than max(K) documents count, so that every K is measured on the same documents."""
import sys,json,subprocess,random,collections
from pathlib import Path
sys.path[:0]=['.','scorer']
import score, split
B,W,L,O=sys.argv[1:5]; K=[int(x) for x in sys.argv[5:]] or [0,1,2,4]; h=json.load(open('split.json')); O=Path(O); O.mkdir(parents=True,exist_ok=True)
T=collections.defaultdict(list)
for r in split.load():
    t,k=h[r['id']]; lay=Path(L)/(Path(r['pdf']).stem+'.layout.json')
    if k=='dev' and lay.exists(): T[t].append((r,lay))
T={t:v for t,v in T.items() if len(v)>max(K)}
for t,v in T.items():
    for r,_ in v:
        n=score.name(r['id']); e=r['expected_output']; (O/f"{n}.truth").write_text(e if isinstance(e,str) else json.dumps(e)); (O/f"{n}.schema").write_text(r['data_schema'])
def f1(rows):
    c=collections.Counter(x[0] for x in rows); given=c['exact']+c['wrong']+c['invented']; true=c['exact']+c['wrong']+c['abstained']
    return [100*c['exact']/max(1,true),100*c['wrong']/max(1,true),100*c['exact']/max(1,given),2*c['exact']/max(1,given+true)]
for k in K:
    lines=[]
    for t,v in T.items():
        for i,(r,lay) in enumerate(v):
            n=score.name(r['id']); rest=[x for j,x in enumerate(v) if j!=i]; random.Random(7*i+1).shuffle(rest)
            (O/f"{n}.list").write_text(''.join(f"{l}\t{O}/{score.name(x['id'])}.truth\n" for x,l in rest[:k]))
            lines.append(f"{lay}\t{O}/{n}.schema\t{O}/{n}.{k}.json"+(f"\t{O}/{n}.list" if k else ''))
    p=subprocess.run([B,'0.5',W],input='\n'.join(lines)+'\n',text=True,check=True,stderr=subprocess.PIPE); ms=[int(x.split()[0]) for x in p.stderr.splitlines() if x.endswith('ms to learn')]
    (O/f"learned.{k}.txt").write_text(p.stderr); per={}
    for t,v in T.items(): per[t[:8]]=[sum(x)/len(v) for x in zip(*(f1(score.score(r,json.load(open(O/f"{score.name(r['id'])}.{k}.json"))['data'])[2]) for r,_ in v))]
    m=[sum(x)/len(per) for x in zip(*per.values())]
    print(f"{k} corrected: exact {m[0]:.1f}% wrong {m[1]:.1f}% right of given {m[2]:.1f}% F1 {m[3]:.3f}  ({len(per)} types, {sum(map(len,T.values()))} documents)  learning {sorted(ms)[len(ms)//2] if ms else 0} ms  | "+'  '.join(f"{t} {v[0]:.0f}" for t,v in sorted(per.items())),flush=True)
