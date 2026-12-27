from pathlib import Path
import numpy as np,json
models={'Nutrient':'od-nutrient-rescore.json','default':'od-weight/predictions/librarian/evaluation.json','selective':'od-weight/predictions/selective/evaluation.json'}
d={k:{r['id']:r for r in json.load(open(p))['documents']} for k,p in models.items()}
rng=np.random.default_rng(20261226)
r={}
for k in ['default','selective']:
 r[k]={}
 assert set(d['Nutrient'])==set(d[k])
 for n,v in [('all',None),('holdout',0),('development',1)]:
  rr=r[k][n]={}
  for metric in ['overall','nid','teds','mhs']:
   pairs=[(d['Nutrient'][i][metric],d[k][i][metric])for i in sorted(d[k])if (v==None or int(i)%2==v)]
   assert all((a==None)==(b==None)for a,b in pairs)
   x,y=np.array([(a,b)for a,b in pairs if a!=None]).T
   diff=y-x
   l,h=np.percentile(diff[rng.integers(0,len(x),size=(20000,len(x)))].mean(axis=1),[2.5,97.5])
   rr[metric]=dict(n=len(x),nutrient=x.mean(),librarian=y.mean(),delta=diff.mean(),page_bootstrap_95=[l,h],wins=int(sum(diff>1e-6)),ties=int(sum(abs(diff)<=1e-6)),losses=int(sum(diff< -1e-6)))
   if k=='default' and n!='development':print(n,metric,*[round(p,5)for p in (x.mean(),y.mean(),l,h)])
Path('deliver2/checks/od-paired.json').write_text(json.dumps(r,indent=2))
