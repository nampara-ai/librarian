from pathlib import Path
import json,os,sys,subprocess,time,shutil,statistics,hashlib,collections
W=Path.cwd()
sys.path.insert(0,str(W/'librarian/tools/bench'))
from parsebench import half as split
os.environ.update(OMP_THREAD_LIMIT='1',OPENBLAS_NUM_THREADS='1',MKL_NUM_THREADS='1',OMP_NUM_THREADS='1')
def paths(g,h):
 return {Path(r['pdf']).stem:W/'pbdata'/r['pdf'] for l in (W/'pbdata'/(g+'.jsonl')).read_text().splitlines()if l.strip()and split((r:=json.loads(l))['pdf'])==h}
def parse(z,b,lib,h,group,subset=None):
 gs=['text_formatting','text_content']if group=='text'else[group]
 src={}
 for g in gs:src.update(paths(g,h))
 if subset:src={k:p for k,p in src.items()if k in subset}
 root=W/'runs'/(z+h)/group;ot=root/'md';folder=root/'pdfs'
 if not (root/'time.json').exists():
  folder.mkdir(parents=True,exist_ok=True)
  for p in src.values():
   if not (folder/p.name).exists():os.link(p,folder/p.name)
  assert len(list(folder.glob('*.pdf')))==len(src)
  cmd=[W/(b+'-opt'),'--library',W/'optical-lab' if lib in ('pp','poly') else root/'workspace','parse',folder,'-o',ot,'--create-output','--words','--furniture','--json','--jobs',str(len(os.sched_getaffinity(0))),'--pdfium',os.environ['PDFIUM']]
  if b in ("recover","safe","final"):cmd.append("--link-labels")
  if lib!='no':cmd.append('--ocr=multilingual' if lib=='poly' else '--ocr=selective')
  if lib in ('tsm','poly'):os.environ['TESSDATA_PREFIX']=str(W/'readings/lang')
  t=time.monotonic()
  with open(root/'run.json','w')as f:subprocess.run(cmd,stdout=f,check=True,env={**os.environ,"PATH":str(W/"missing-ts")} if lib=="pp" else None)
  rows=[json.loads(l)for l in (root/'run.json').read_text().splitlines()]
  assert len(src)==len(rows)==len(list(ot.glob('*.md')))
  info=dict(b=b,link_labels=b in ('recover','safe','final'),lib=lib,n=len(rows),elapsed=time.monotonic()-t,pages=sum(r['pages'] for r in rows),ocr=sum(r['ocr_pages']for r in rows),structure=sum(r['structure_pages']for r in rows),affinity=sorted(os.sched_getaffinity(0)),sha=hashlib.sha256((W/(b+'-opt')).read_bytes()).hexdigest())
  print(z,h,group,info,flush=True)
  (root/'time.json').write_text(json.dumps(info))
 for g in gs:
  dest=root.parent/g; md=dest/'md'
  if g==group:continue
  md.mkdir(parents=True,exist_ok=True)
  for k in paths(g,h).keys()&src.keys():
   f=k+'.md'
   if not (md/f).exists():os.link(ot/f,md/f)
def score(z,h,g,prev=None,partial=False):
 root=W/'runs'/(z+h)/g
 if (root/'scores.json').exists():return
 py=W/'pbeval/venv/bin/python';cmd=[py,W/'pbeval'/('scoretext.py'if g=='text_content'else'score.py'),'--data',W/'pbdata','--md',root/'md','--group',g,'--out',root/'scores.json','--half',h,'--jobs',str(min(2,len(os.sched_getaffinity(0))))]
 if prev and h=='dev':cmd+=['--previous',W/'runs'/(prev+h)/g/'scores.json']
 if partial:cmd+=['--partial']
 with open(root/'evaluate.log','w')as f:subprocess.run(cmd,stdout=f,check=True)
 print((root/'evaluate.log').read_text()[-320:],flush=True)
if __name__=='__main__':
 z,b,lib,h,group=sys.argv[1:6]
 partial=set(Path(sys.argv[6]).read_text().splitlines()) if len(sys.argv)>6 else None
 parse(z,b,lib,h,group,partial)
 for g in (['text_formatting','text_content']if group=='text'else [group]):score(z,h,g,'weight' if lib=='no' else 'assisted',bool(partial))
