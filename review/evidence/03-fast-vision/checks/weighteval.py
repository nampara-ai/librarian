import os,sys,time,json,hashlib,subprocess,shutil
from pathlib import Path
from bench import W,evaluate
case=sys.argv[1]
old={'weight':'vision','assisted':'routed'}[case]
for half in ['dev','hold']:
 for g in ['table','text_formatting','text_content']:
  orig=W/'runs'/(old+half)/g
  dest=W/'runs'/(case+half)/g
  dest.mkdir(exist_ok=True,parents=True);md=dest/'md'
  if not (dest/'run-time.json').is_file():
   cmd=[str(W/'weight-opt'),'--library',str(dest/'lib'),'parse',str(orig/'pdfs'),'-o',str(md),'--create-output','--furniture','--words','--jobs','4','--json','--pdfium',os.environ['PDFIUM']]
   if case=='assisted':cmd.append('--ocr=selective')
   t=time.monotonic()
   with (dest/'run.json').open('w') as f:subprocess.run(cmd,stdout=f,check=True)
   elapsed=time.monotonic()-t; results=[json.loads(t)for t in (dest/'run.json').read_text().splitlines()]
   assert len(results)==len(list((orig/'pdfs').glob('*.pdf')))
   rs=dict(elapsed_s=elapsed,files=len(results),pages=sum(i['pages'] for i in results),ocr_pages=sum(i['ocr_pages']for i in results),structure_pages=sum(i['structure_pages'] for i in results),affinity=sorted(os.sched_getaffinity(0)))
   (dest/'run-time.json').write_text(json.dumps(rs,indent=2))
  if g=='text_content':
   for p in (orig/'md').glob('*.md'):
    if not (md/p.name).exists():shutil.copyfile(dest.parent/'text_formatting'/'md'/p.name,md/p.name)
  files=list(md.glob('*.md'))
  assert len(files)==len(list((orig/'md').glob('*.md')))
  changes=sum(p.read_bytes()!=(orig/'md'/p.name).read_bytes() for p in files)
  print(case,half,g,len(files),changes,'changed',flush=True)
  if not changes:
   while not (orig/'scores.json').is_file():time.sleep(3)
   shutil.copyfile(orig/'scores.json',dest/'scores.json')
  else:
   (dest/'score_needed').write_text(str(changes))
for half in ['dev','hold']:
 for g in ['table','text_formatting','text_content']:
  dest=W/'runs'/(case+half)/g
  if not (dest/'score_needed').exists() or (dest/'scores.json').exists():continue
  if g!='text_content':evaluate(case+half,g,old+half if half=='dev' else None,half);continue
  cmd=[str(W/'pbeval/venv/bin/python'),str(W/'pbeval/scoretext.py'),'--data',str(W/'pbdata'),'--md',str(dest/'md'),'--group',g,'--out',str(dest/'scores.json'),'--half',half,'--jobs','4']
  if half=='dev':cmd+=['--previous',str(W/'runs'/(old+half)/g/'scores.json')]
  with (dest/'evaluate.log').open('w')as log:subprocess.run(cmd,stdout=log,stderr=log,check=True)
  print((dest/'evaluate.log').read_text()[-200:],flush=True)
print('done')
