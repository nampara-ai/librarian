"""Rescore changed groups via official ParseBench rules. No per-document holdout outputs."""
from pathlib import Path
import json,sys,tempfile,collections,os
from concurrent.futures import ProcessPoolExecutor
W=Path.cwd()
sys.path[:0]=[str(W/'pbeval'),str(W/'librarian/tools/bench')]
import scoretext as score
import numpy as np
from parsebench import half,document
from parse_bench.test_cases.loader import load_test_cases
def read(p):return json.loads(Path(p).read_bytes())
h,g=sys.argv[1:3]
source=Path(sys.argv[3])
names=sys.argv[4:]
profiles=[W/'runs'/(os.environ.get('REFERENCE','recover')+h)/g/'md']+[source/k for k in names]
metrics={'text_formatting':['semantic_formatting','normalized_title_accuracy','normalized_text_styling'],'table':['grits_trm_composite'],'text_content':['content_faithfulness']}[g]
def pair(job):
 tc,path=job
 strings=[(k/(path.stem+'.md')).read_text() for k in profiles]
 if len(set(strings))==1:return None
 vals={x:score.measure((tc,path,x,False))[1] for x in set(strings)}
 return (document(path),[[vals[x].get(k)for x in strings]for k in metrics])
if __name__=='__main__':
 data=W/'pbdata'
 rows=[(Path(json.loads(r)['pdf']),r)for r in (data/(g+'.jsonl')).read_text().splitlines()if r.strip()]
 rows=[(p,r)for p,r in rows if half(p)==h]
 paths={p.stem:p for p,r in rows}
 records=read(profiles[0].parent/'scores.json')
 assert records['n']==len(paths)
 with tempfile.TemporaryDirectory()as tmp,ProcessPoolExecutor(max_workers=min(len(os.sched_getaffinity(0)),3))as pool:
  d=Path(tmp)
  (d/'docs').symlink_to(data/'docs',target_is_directory=True)
  (d/(g+'.jsonl')).write_text(''.join(row+'\n'for p,row in rows))
  work=[(tc,paths[tc.test_id.split('/')[-1]])for tc in load_test_cases(d)]
  assert len(work)==len(paths)
  results=list(filter(None,pool.map(pair,work,chunksize=1)))
  print(h,g,'inputs',len(work),'modified in any variant',len(results),flush=True)
 report={}
 for j,m in enumerate(metrics):
  n=records['counts'][m];mean=records['summary'][m]
  for c,name in enumerate(names,1):
   vals=[v[j]for _,v in results]
   total=mean*n+sum(((v[c] or 0)-(v[0] or 0))for v in vals)
   cnt=n+sum(int(v[c]!=None)-int(v[0]!=None)for v in vals)
   report.setdefault(name,{})[m]=dict(n=cnt,score=total/cnt,delta=total/cnt-mean,improved=sum((v[c]or 0)>(v[0]or 0)+1e-9 for v in vals),lower=sum((v[c]or 0)<(v[0]or 0)-1e-9 for v in vals))
 for name,v in report.items():
  print(name,[round(v[m]['score'],6)for m in metrics],v[metrics[0]]['improved'],v[metrics[0]]['lower'])
 if os.getenv('REPORT'):Path(os.getenv('REPORT')).write_text(json.dumps(report,indent=2))
