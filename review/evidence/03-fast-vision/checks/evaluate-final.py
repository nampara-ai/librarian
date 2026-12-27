from bench import *
import argparse
ap=argparse.ArgumentParser()
ap.add_argument('case',choices=['current','vision','routed'])
ap.add_argument('job',choices=['parse','score','text'])
args=ap.parse_args();z=args.case;b='current-opt'if z=='current'else 'vision-opt'
def files(g,h):
 return set(Path(json.loads(l)['pdf']) for l in (P/(g+'.jsonl')).read_text().splitlines() if half(json.loads(l)['pdf'])==h)
def runset(g,h):
 o=W/'runs'/(z+h)/g
 ins=files(g,h)
 if g=='text_content':ins-=files('text_formatting',h)
 if z=='current' and g!='text_content':return
 sub=o/'pdfs';sub.mkdir(parents=True,exist_ok=True)
 for path in ins:
  if not (sub/path.name).exists():shutil.copyfile(P/path,sub/path.name)
 assert len(list(sub.glob('*.pdf')))==len(ins)
 if not (o/'run-time.json').exists():
  cmd=[str(W/b),'--library',str(o/'lib'),'parse',str(sub),'-o',str(o/'md'),'--create-output','--furniture','--words','--jobs','4','--json','--pdfium',os.environ['PDFIUM']]
  if z=='routed':cmd+=['--ocr=selective']
  t=time.monotonic()
  with (o/'run.json').open('w')as f:subprocess.run(cmd,stdout=f,check=True)
  elapsed=time.monotonic()-t
  outcomes=[json.loads(p.read_text())['summary']for p in (o/'md').glob('*.layout.json')]
  assert len(outcomes)==len(ins)
  record=dict(elapsed_s=elapsed,files=len(ins),pages=sum(i['pages']for i in outcomes),ocr_pages=sum(i['ocr_pages']for i in outcomes),structure_pages=sum(i['structure_pages']for i in outcomes),affinity=sorted(os.sched_getaffinity(0)))
  print(z,h,g,record,flush=True);(o/'run-time.json').write_text(json.dumps(record,indent=2))
 if g=='text_content':
  for path in files(g,h)&files('text_formatting',h):
   n=path.stem+'.md';shutil.copyfile(o.parent/'text_formatting/md'/n,o/'md'/n)
def textscore(h):
 out=W/'runs'/(z+h)/'text_content'
 cmd=[str(W/'pbeval/venv/bin/python'),str(W/'pbeval/scoretext.py'),'--data',str(P),'--md',str(out/'md'),'--group','text_content','--out',str(out/'scores.json'),'--half',h,'--jobs','3']
 if h=='dev' and z!='current' and (W/'text-compare.json').is_file():
  cmd+=['--previous',str(W/'text-compare.json')]
 with (out/'evaluate.log').open('w')as log:subprocess.run(cmd,stdout=log,stderr=log,check=True)
 print(z,h,(out/'evaluate.log').read_text().splitlines()[-1],flush=True)
if args.job=='parse':
 for h in ['dev','hold']:
  for g in ['text_formatting','text_content','table']:runset(g,h)
elif args.job=='text':
 for h in ['dev','hold']:textscore(h)
else:
 for h in ['dev','hold']:
  for g in ['text_formatting','table']:
   if not (W/'runs'/(z+h)/g/'scores.json').exists():evaluate(z+h,g,'currentdev' if h=='dev' else None,h)
