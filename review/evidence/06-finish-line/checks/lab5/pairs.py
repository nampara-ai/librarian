"""Recompute both sides of every formatting case, with a source-paired interval."""
from pathlib import Path
import sys,os,tempfile,json,numpy as np
from collections import defaultdict
from concurrent.futures import ProcessPoolExecutor
W=Path.cwd()
sys.path[:0]=[str(W/'pbeval'),str(W/'librarian/tools/bench')]
import score
from parsebench import half,document
from parse_bench.test_cases.loader import load_test_cases
data=W/'pbdata'
g='text_formatting'
m='semantic_formatting'
def evaluate(pair):
 tc,p=pair
 h=half(p)
 files=[W/'runs'/('recover'+h)/g/'md',W/'lab5/outputs'/('recover'+h)/'text'/'race']
 vals=[(d/(p.stem+'.md')).read_text() for d in files]
 a={v:score.measure((tc,p,v,False))[1].get(m)for v in set(vals)}
 prev,cur=[a[v] for v in vals]
 assert (prev is None)==(cur is None)
 if prev is None:return None
 return h,document(p),prev,cur
def summarize(vals):
 groups=defaultdict(list)
 for _,key,a,b in vals:groups[key].append(b-a)
 sums=np.array([[sum(v),len(v)]for v in groups.values()])
 rng=np.random.default_rng(50131)
 draws=[]
 for _ in range(20):
  sample=sums[rng.integers(0,len(groups),(1000,len(groups)))].sum(axis=1)
  draws.extend(sample[:,0]/sample[:,1])
 a,b=np.array([[a,b]for _,_,a,b in vals]).T
 return dict(n=len(vals),sources=len(groups),previous=a.mean(),current=b.mean(),wins=int(sum(b>a+1e-9)),losses=int(sum(b<a-1e-9)),change=(b-a).mean(),interval95=np.percentile(draws,[2.5,97.5]).tolist())
if __name__=='__main__':
 rows=[(Path(json.loads(r)['pdf']),r)for r in (data/(g+'.jsonl')).read_text().splitlines()if r.strip()]
 paths={p.stem:p for p,r in rows}
 with tempfile.TemporaryDirectory() as tmp, ProcessPoolExecutor(max_workers=2)as pool:
  d=Path(tmp);(d/'docs').symlink_to(data/'docs',target_is_directory=True)
  (d/(g+'.jsonl')).write_text(''.join(row+'\n'for p,row in rows))
  jobs=[(tc,paths[tc.test_id.split('/')[-1]])for tc in load_test_cases(d)]
  assert len(jobs)==476
  values=list(filter(None,pool.map(evaluate,jobs,chunksize=3)))
 report={k:summarize([x for x in values if k=='full'or x[0]==k])for k in ['full','dev','hold']}
 receipts=json.loads(Path('lab5/race-pb.json').read_bytes())['recover'][g]
 for k,v in report.items():assert abs(v['current']-receipts[k]['score'])<1e-8 and abs(v['previous']-receipts[k]['previous'])<1e-8
 print(report);Path('lab5/formatting-pairs.json').write_text(json.dumps(report,indent=2))
