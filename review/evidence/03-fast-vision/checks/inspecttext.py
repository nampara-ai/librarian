from collections import Counter,defaultdict
from pathlib import Path
import json,statistics
m=defaultdict(list)
for k in ['vision','routed']:
 a=json.load(open('runs/'+k+'dev/text_content/scores.json'))['pages']
 for id,metrics in a.items():
  def input(case):
   v=Path('runs/'+case+'dev/text_formatting/md/'+id+'.layout.json')
   if not v.exists():v=Path('runs/'+case+'dev/text_content/md/'+id+'.layout.json')
   return json.load(open(v))
  pdf=input('vision')
  w=[a for p in pdf['pages']for a in p['words']]
  c=('sparse' if sum(c.isalnum()for a in w for c in a['text'])<80 else 'layer' if sum(bool(a.get('hidden'))for a in w)>len(w)/2 else 'typed')
  m[k,c].append([metrics['content_faithfulness'],metrics.get('normalized_text_correctness'),metrics.get('normalized_order'),input(k)['summary']['ocr_pages']])
for (p,c),a in m.items():print(p,c,len(a),[round(statistics.mean(x for x in vals if x!=None),4)for vals in zip(*a)],'loss',round(sum(1-t[0]for t in a),3))
