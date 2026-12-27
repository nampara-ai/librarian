from pathlib import Path
import csv,json,hashlib,collections,statistics,shutil
read=lambda p:json.loads(Path(p).read_text())
sha=lambda p:hashlib.sha256(Path(p).read_bytes()).hexdigest()
out=Path('deliver3')
fields=['table','text_formatting','text_content']
mnames=['grits_trm_composite','semantic_formatting','content_faithfulness']
refs=dict(zip(mnames,[.7213,.6466,.8445]))
def scores(prefix):
 result={}
 for g,k in zip(fields,mnames):
  subtotal=0
  n=0
  r={}
  for half in ('dev','hold'):
   f=Path('runs',prefix+half,g,'scores.json')
   v=read(f)
   assert v['n']==v['available']
   size=v['counts'][k]
   score=v['summary'][k]
   r[half]={'n':size,'inputs':v['n'],'score':score}
   subtotal+=score*size
   n+=size
  r['full']={'n':n,'score':subtotal/n,'inputs':sum(v['inputs']for v in r.values())}
  assert n=={'table':503,'text_formatting':456,'text_content':506}[g]
  result[k]=r
 return result
