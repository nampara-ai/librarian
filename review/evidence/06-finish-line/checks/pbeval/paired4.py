"""In-memory paired deltas on the frozen outputs. Store aggregates only."""
from pathlib import Path
import json,sys,tempfile,collections
from concurrent.futures import ProcessPoolExecutor
import score,scoretext
import numpy as np
W=Path(__file__).resolve().parents[1]
sys.path.insert(0,str(W/'librarian/tools/bench'))
from parsebench import half,document
from parse_bench.test_cases.loader import load_test_cases
profiles=('gold','oldlabels','recoverrich','recover','mix4rich','mix4','polyrich','polyfinal')
def pair(job):
 tc,path,g,m=job
 strings=[(W/'runs'/(k+'hold')/g/'md'/(path.stem+'.md')).read_text() for k in profiles]
 # Identical outputs contribute zero paired differences. All table and
 # content cases emit the headline metric. Check counts and means below.
 if len(set(strings))==1 and g!='text_formatting':return document(path),[0.]*len(profiles)
 s=scoretext if g=='text_content' else score
 vals={x:s.measure((tc,path,x,False))[1].get(m) for x in set(strings)}
 assert len({v is None for v in vals.values()})==1
 if None in vals.values():return document(path),None
 return document(path),[vals[x] for x in strings]
def group(g,m,proc):
 data=W/'pbdata'
 rows=[(Path(json.loads(r)['pdf']),r) for r in (data/(g+'.jsonl')).read_text().splitlines() if r.strip()]
 rows=[(p,r) for p,r in rows if half(p)=='hold']
 paths={p.stem:p for p,r in rows}
 records=[json.loads((W/'runs'/(k+'hold')/g/'scores.json').read_text())for k in profiles]
 assert all(x['n']==len(paths) for x in records)
 with tempfile.TemporaryDirectory() as tmp:
  d=Path(tmp)
  (d/'docs').symlink_to(data/'docs',target_is_directory=True)
  (d/(g+'.jsonl')).write_text(''.join(row+'\n' for p,row in rows))
  work=[(tc,paths[tc.test_id.split('/')[-1]],g,m)for tc in load_test_cases(d)]
  results=[(doc,v)for doc,v in proc.map(pair,work,chunksize=1)if v is not None]
 assert all(len(results)==x['counts'][m] for x in records)
 unique=sorted({doc for doc,v in results})
 rng=np.random.default_rng(20261226)
 res=dict(n=len(results),clusters=len(unique))
 for a,b in [(a,b)for a in range(len(profiles))for b in range(a+1,len(profiles))]:
  d=collections.defaultdict(list)
  for doc,v in results:d[doc].append(v[b]-v[a])
  arr=np.array([x for v in d.values() for x in v])
  assert abs(arr.mean()-(records[b]['summary'][m]-records[a]['summary'][m]))<1e-9
  sums=np.array([sum(d[k]) for k in unique])
  ns=np.array([len(d[k]) for k in unique])
  ids=rng.integers(0,len(ns),size=(20000,len(ns)))
  boot=sums[ids].sum(axis=1)/ns[ids].sum(axis=1)
  res[profiles[b]+'_minus_'+profiles[a]]=dict(mean=arr.mean(),cluster_bootstrap_95=np.percentile(boot,[2.5,97.5]).tolist(),improved=int(np.sum(arr>1e-8)),equal=int(np.sum(abs(arr)<=1e-8)),worse=int(np.sum(arr< -1e-8)))
 print(m,res,flush=True)
 return res
if __name__=='__main__':
 import time
 while not all((W/'runs'/(k+'hold')/g/'scores.json').exists()for k in profiles for g in ('text_content','text_formatting','table')):time.sleep(5)
 out={}
 with ProcessPoolExecutor(max_workers=2)as pool:
  for g,m in [('text_formatting','semantic_formatting'),('table','grits_trm_composite'),('text_content','content_faithfulness')]:
   out[m]=group(g,m,pool)
   Path('paired4.json').write_text(json.dumps(out,indent=2)+'\n')
