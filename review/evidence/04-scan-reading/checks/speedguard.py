import resource,time,sys,statistics,tempfile,subprocess,json,os
from pathlib import Path
from collections import defaultdict
here=Path.cwd()
r={}
for k in ('fast','ocr','paddle'):
 r[k]={'seconds':[],'cpu_seconds':[],'ocr_pages':[]}
with tempfile.TemporaryDirectory(dir=here)as tmp:
 d=Path(tmp); order=['fast','ocr','paddle']
 for i in range(4):
  for key in order:
   case='guard'
   dest=d/(key+str(i))
   cmd=[str(here/(case+'-opt')),'--library',str(here/'optical-lab' if key=='paddle' else d/key),'parse',str(here/'od/pdfs'),'-o',str(dest),'--create-output','--pdfium',os.environ['PDFIUM'],'--plain','--furniture','--words','--jobs','4','--json']
   if key!='fast':cmd.append('--ocr=selective')
   def used():
    r=resource.getrusage(resource.RUSAGE_CHILDREN)
    return r.ru_utime+r.ru_stime
   before=used()
   t=time.monotonic()
   proc=subprocess.run(cmd,stdout=subprocess.PIPE,stderr=subprocess.PIPE,check=True,env={**os.environ,'PATH':str(here/'missing-ts')} if key=='paddle' else None)
   elapsed=time.monotonic()-t
   cpu=used()-before
   lines=[json.loads(l) for l in proc.stdout.splitlines()]
   assert len(lines)==len(list(dest.glob('*.md')))==200
   count=sum(a['ocr_pages']for a in lines)
   assert not sum(a['structure_pages'] for a in lines)
   print(key,i,round(elapsed,3),round(cpu,3),count,flush=True)
   if i>0:
    r[key]['cpu_seconds'].append(cpu);r[key]['seconds'].append(elapsed);r[key]['ocr_pages'].append(count)
  order=order[1:]+order[:1]
for v in r.values():v.update(median_cpu_s=statistics.median(v['cpu_seconds']),median_s=statistics.median(v['seconds']),pages_per_s=200/statistics.median(v['seconds']))
Path('timing-guard.json').write_text(json.dumps(dict(affinity=sorted(os.sched_getaffinity(0)),data=r),indent=2))
