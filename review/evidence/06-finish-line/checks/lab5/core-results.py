from pathlib import Path
import numpy as np,json
P=Path('lab5')
rng=np.random.default_rng(50130)
results={}
for name in ['mixed','native']:
 lines=[l.split()for l in (P/f'core-{name}.txt').read_text().splitlines()]
 assert len(lines)==66
 runs={}
 for i,v,c,w,n,b in lines:
  if i!='0':runs.setdefault(v,[]).append([float(c),float(w)])
 left=np.array(runs['before']);right=np.array(runs['after'])
 draws=rng.integers(0,len(left),size=(20000,len(left)))
 r=results[name]=dict(documents=int(n),pairs=len(left))
 for j,key in enumerate(['cpu_ms','wall_ms']):
  a,b=left[:,j],right[:,j]
  rel=np.median(b/a)-1
  r[key]=dict(prior_median=np.median(a),current_median=np.median(b),median_paired_change=rel,paired95=np.percentile(np.median((b/a)[draws],axis=1)-1,[2.5,97.5]).tolist())
 print(name,r)
(P/'core-results.json').write_text(json.dumps(results,indent=2))
