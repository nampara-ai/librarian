"""Index checks over whole runs. Emit group totals only."""
from pathlib import Path
from collections import Counter
import json
def run(paths):
 c=Counter()
 for d in paths:
  assert d.is_dir()
  for f in d.glob('*.layout.json'):
   v=json.loads(f.read_bytes())
   c['inputs']+=1
   for p in v['pages']:
    c['pages']+=1
    words=p['words']
    c['word_slots']+=len(words)
    for i,w in enumerate(words):
     if w.get('corroborated'):c['corroborated']+=1
     x=w.get('excluded')
     if isinstance(x,dict) and 'ocr_conflict' in x:
      c['conflict_edges']+=1
      j=x['ocr_conflict']
      if i==j:c['self']+=1
      elif not (0<=j<len(words)):c['out_of_range']+=1
      else:
       if words[j].get('excluded'): c['excluded_destination']+=1
       if w['origin']=='ocr' and words[j]['origin']!='ocr':c['ocr_to_source']+=1
       path={i}
       while 0<=j<len(words):
        if j in path:c['cycle']+=1;break
        path.add(j)
        t=words[j].get('excluded')
        if not isinstance(t,dict) or 'ocr_conflict' not in t:break
        j=t['ocr_conflict']
 return dict(c)
if __name__=='__main__':
 logs={}
 for z in ['goldfast','goldts','gold']:
  paths=[Path('runs',z+h,g,'md')for h in ['dev','hold'] for g in ['text','table']]
  logs[z]=run(paths)
  assert logs[z]['inputs']==1010
  print(z,logs[z],flush=True)
 for z in ['librarian','paddle','tesseract']:
  path=Path('od-raw/json') if z=='librarian' else Path('bench-raw',z,'md')
  logs[z]=run([path])
  assert logs[z]['inputs']==200
  print(z,logs[z],flush=True)
 Path('provenance-check.json').write_text(json.dumps(logs,indent=2))
