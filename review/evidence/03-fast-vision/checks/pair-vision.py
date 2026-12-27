from pathlib import Path
import os,subprocess,time,tempfile,json,statistics
from collections import defaultdict
w=Path.cwd()
runs=defaultdict(list)
with tempfile.TemporaryDirectory(dir=w) as tmp:
 t=Path(tmp)
 for idx in range(8):
  for case in (['current','vision'] if idx%2==0 else ['vision','current']):
   dest=t/(case+str(idx))
   cmd=[str(w/(case+'-opt')),'--library',str(t/case),'parse',str(w/'od/pdfs'),'-o',str(dest),'--create-output','--pdfium',os.environ['PDFIUM'],'--plain','--furniture','--words']
   start=time.monotonic()
   r=subprocess.run(cmd,stdout=subprocess.PIPE,stderr=subprocess.PIPE,check=True)
   elapsed=time.monotonic()-start
   assert len(list(dest.glob('*.md')))==200
   if idx>0:runs[case].append(elapsed)
   print(idx,case,round(elapsed,4),flush=True)
  if idx==0:
   assert len(list((t/'current0').glob('*.md')))==200
print('median', {k:statistics.median(v) for k,v in runs.items()})
Path('speed-vision.json').write_text(json.dumps(dict(affinity=sorted(os.sched_getaffinity(0)),raw_s=runs,median_s={k:statistics.median(v) for k,v in runs.items()}),indent=2))
