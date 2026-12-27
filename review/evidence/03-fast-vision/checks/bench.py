import sys,hashlib,os,json,subprocess,time,shutil,statistics
from pathlib import Path
from concurrent.futures import ThreadPoolExecutor
W=Path(__file__).parent.resolve()
sys.path.insert(0,str(W/'librarian/tools/bench'))
from parsebench import half
import score
P=W/'pbdata'
def pfiles(g,cohort='dev'):
  if g=='dp':return sorted((W/'dev/pdf').glob('*.pdf'))
  sources=set()
  for l in (P/(g+'.jsonl')).read_text().splitlines():
    e=json.loads(l)
    if half(e['pdf'])==cohort:sources.add(e['pdf'])
  return sorted(P/s for s in sources)
def run(case,g,binary,cohort='dev',only=None):
  out=W/'runs'/case/g
  out.mkdir(parents=True,exist_ok=True)
  src=out/'pdfs';src.mkdir()
  selected=[p for p in pfiles(g,cohort) if only is None or p.stem in only]
  assert len(set(p.name for p in selected))==len(selected) and selected
  for p in selected:
    assert p.is_file() and p.stat().st_size>0,p
    os.link(p,src/p.name)
  cmd=[str(Path(binary).resolve()),'--library',str(out/'workspace'),'parse',str(src),'-o',str(out/'md'),'--create-output','--furniture','--words','--pdfium',os.environ['PDFIUM']]
  if g=='dp':cmd.append('--plain')
  t=time.monotonic()
  with open(out/'run.log','w') as log:r=subprocess.run(cmd,stdout=log,stderr=log)
  files=list((out/'md').glob('*.md'))
  print(case,g,len(files),round(time.monotonic()-t,2),'s',flush=True)
  if r.returncode or len(files)!=len(selected):print((out/'run.log').read_text()[-800:]);raise ValueError('parse incomplete')
def evaluate(case,g,base=None,cohort='dev',only=None):
  out=W/'runs'/case/g; md=out/'md'
  if g=='dp':
    old=json.load(open(W/'runs'/base/g/'scores.json'))['pages'] if base else {}
    pages={}
    for p in sorted(md.glob('*.md')):
      if p.stem in old and (W/'runs'/base/g/'md'/p.name).read_bytes()==p.read_bytes():a=old[p.stem]
      else:a=score.one((W/'dev/truth'/p.name,p))
      pages[p.stem]=a
    summary={k:round(statistics.mean(a[k] for a in pages.values() if a[k]!=None),6) for k in ['nid','mhs','teds','overall'] if any(a[k]!=None for a in pages.values())}
    (out/'scores.json').write_text(json.dumps(dict(pages=pages,summary=summary)))
    print(case,g,summary,flush=True)
  else:
    cmd=[str(W/'pbeval/venv/bin/python'),str(W/'pbeval/score.py'),'--data',str(P),'--md',str(md),'--group',g,'--out',str(out/'scores.json'),'--jobs','4']
    if cohort=='dev':cmd+=['--details']
    if base:cmd+=['--previous',str(W/'runs'/base/g/'scores.json')]
    if only:cmd.append('--partial')
    if cohort!='dev':cmd+=['--half',cohort]
    with open(out/'evaluate.log','w') as log:r=subprocess.run(cmd,stdout=log,stderr=log,env={**os.environ,'OPENBLAS_NUM_THREADS':'1','OMP_NUM_THREADS':'1'})
    if r.returncode:print((out/'evaluate.log').read_text()[-900:]);raise ValueError('scoring failed')
    print(case,g,(out/'evaluate.log').read_text().splitlines()[-1],flush=True)
if __name__=='__main__':
  import argparse
  ap=argparse.ArgumentParser()
  ap.add_argument('case');ap.add_argument('groups',nargs='+')
  ap.add_argument('--binary',default='librarian/target/debug/librarian')
  ap.add_argument('--base');ap.add_argument('--score',action='store_true');ap.add_argument('--parse',action='store_true')
  ap.add_argument('--half',default='dev');ap.add_argument('--subset')
  a=ap.parse_args()
  only=set(Path(a.subset).read_text().splitlines()) if a.subset else None
  for g in a.groups:
    if not a.score:run(a.case,g,a.binary,a.half,only)
    if not a.parse:evaluate(a.case,g,a.base,a.half,only)
