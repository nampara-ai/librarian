"""Read frozen results once. Only cohort means and paired intervals leave the process.
MHS loss = structure + a Shapley allocation of the text penalty to titles and body.
This is a post-run diagnostic. No output document labels or individual errors leave it.
"""
import sys,json,statistics,math
from pathlib import Path
import numpy as np
sys.path.insert(0,'od/src')
import evaluator_heading_level as E
def loss(truth,actual,measured):
 def tree(path):
  return E._parse_markdown_structure(E.convert_to_markdown_with_html_tables(path.read_text()))
 a,b=tree(truth),tree(actual)
 def count(t):return sum(c.tag=='heading' for c in t.children)
 n,m=count(a),count(b)
 assert n
 norm=max(E._count_nodes(a),E._count_nodes(b),1)
 def cost(titles,body):
  if not m:return 1.
  class Config(E.HeadingConfig):
   def rename(self,x,y):
    if x.tag!=y.tag:return 1.
    enabled=(x.tag=='heading' and titles) or (x.tag=='content' and body)
    return super().rename(x,y) if enabled else 0.
  return min(1.,E.APTED(a,b,Config(True)).compute_edit_distance()/norm)
 s=cost(False,False);h=cost(True,False);p=cost(False,True);all_loss=cost(True,True)
 assert abs(measured['mhs']-(1-all_loss))<1e-6 and abs(measured['mhs_s']-(1-s))<1e-6
 return [1-all_loss,s,(h-s+all_loss-p)/2,(p-s+all_loss-h)/2,int(m==0),int(m<n),int(m==n),int(m>n),int(s==0),n,m]
cols=['MHS','structure_loss','title_text_loss','section_body_loss','no_predicted_titles','under_count','equal_count','over_count','exact_structure','true_titles','predicted_titles']
froms={'Nutrient':('od-nutrient-rescore.json','od/prediction/nutrient/markdown'),'previous':('od-raw/predictions/paddle/evaluation.json','od-raw/predictions/paddle/markdown'),'current':('od-safe/predictions/paddle/evaluation.json','od-safe/predictions/paddle/markdown')}
data={};rng=np.random.default_rng(12000026)
for name,(results,source) in froms.items():
 x=json.loads(Path(results).read_text())['documents']
 data[name]={row['id']:loss(Path('od/ground-truth/markdown',row['id']+'.md'),Path(source,row['id']+'.md'),row) for row in x if row['mhs'] is not None}
 assert set(data[name])==set(data['Nutrient'])
report={}
for subset,parity in [('full',None),('development',1),('reserved',0)]:
 ids=sorted(i for i in data['current'] if parity==None or int(i)%2==parity)
 m={k:np.array([d[i] for i in ids])for k,d in data.items()}
 R=report[subset]={'n':len(ids)}
 for key,arr in m.items():
  R[key]={label:(float(v.mean())if j<4 else int(v.sum())) for j,(label,v)in enumerate(zip(cols,arr.T))}
  assert math.isclose(sum(list(R[key].values())[:4]),1.)
 diff=m['current']-m['Nutrient']
 draw=rng.integers(0,len(ids),size=(20000,len(ids)))
 R['paired_current_minus_reference']={c:{'delta':float(v.mean()),'interval':np.percentile(v[draw].mean(axis=1),[2.5,97.5]).tolist()}for c,v in zip(cols[:4],diff.T[:4])}
 R['MHS_leave_one_out_range']=[float(f((diff[:,0].sum()-diff[:,0])/(len(ids)-1)))for f in (min,max)]
Path('heading_losses.json').write_text(json.dumps(report,indent=2)+'\n')
print(json.dumps(report['reserved'],indent=2))
