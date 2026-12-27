import time,sys,statistics,tempfile,subprocess,json,os
from pathlib import Path
from collections import defaultdict
here=Path.cwd()
r={}
for k in ('baseline','fast','ocr'):
 r[k]={'seconds':[],'ocr_pages':[]}
with tempfile.TemporaryDirectory(dir=here)as tmp:
 d=Path(tmp); order=['baseline','fast','ocr']
 for i in range(7):
  for key in order:
   case='current'if key=='baseline'else'weight'
   dest=d/(key+str(i))
   cmd=[str(here/(case+'-opt')),'--library',str(d/key),'parse',str(here/'od/pdfs'),'-o',str(dest),'--create-output','--pdfium',os.environ['PDFIUM'],'--plain','--furniture','--words','--jobs','4','--json']
   if key=='ocr':cmd.append('--ocr=selective')
   t=time.monotonic()
   proc=subprocess.run(cmd,stdout=subprocess.PIPE,stderr=subprocess.PIPE,check=True)
   elapsed=time.monotonic()-t
   lines=[json.loads(l) for l in proc.stdout.splitlines()]
   assert len(lines)==len(list(dest.glob('*.md')))==200
   count=sum(a['ocr_pages']for a in lines)
   assert not sum(a['structure_pages'] for a in lines)
   print(key,i,round(elapsed,3),count,flush=True)
   if i>0:
    r[key]['seconds'].append(elapsed);r[key]['ocr_pages'].append(count)
  order=order[1:]+order[:1]
for v in r.values():v.update(median_s=statistics.median(v['seconds']),pages_per_s=200/statistics.median(v['seconds']))
Path('timing-final.json').write_text(json.dumps(dict(affinity=sorted(os.sched_getaffinity(0)),data=r),indent=2))
