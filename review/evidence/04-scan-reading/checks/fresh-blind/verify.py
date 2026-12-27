"""One complete comparison per binary. Save only aggregate score reports."""
from fields import *
import argparse,json,os,statistics,subprocess,time
import numpy as np
cases=[('bare',True)]
metrics=['cell','number','number_at_label_pair','same_row','same_col']
def measure(s,md):
 ref=decode(BeautifulSoup(s,'html.parser').find('table'))
 src=features(ref);pred=defaultdict(Counter)
 tabs=BeautifulSoup(score.tables_to_html(md),'html.parser').find_all('table')
 grids=[];bad=0
 for one in tabs:
  try:t=decode(one)
  except ValueError:bad+=1;continue
  grids.append(t)
  for k,v in features(t).items():pred[k].update(v)
 result={k:(src[k].total(),pred[k].total(),(src[k]&pred[k]).total()) for k in metrics}
 p='\n'.join(html_grid(g)for g in grids)
 a,b=score.tables(html_grid(ref),p)
 return dict(teds=a,shape=b,any_table=bool(grids),invalid=bad,extra=max(0,len(tabs)-1),counts=result)
def counts(rows,k):
 a,b,c=map(sum,zip(*(r['counts'][k] for r in rows)))
 return dict(reference=a,predicted=b,matched=c,precision=c/max(b,1),recall=c/max(a,1),f1=2*c/max(1,a+b))
def summary(rows):
 return dict(tables=len(rows),with_table=sum(r['any_table'] for r in rows),invalid=sum(r['invalid'] for r in rows),extra=sum(r['extra'] for r in rows),teds=statistics.fmean(r['teds'] for r in rows),shape=statistics.fmean(r['shape'] for r in rows),**{k:counts(rows,k)for k in metrics})
def delta(left,right):
 rng=np.random.default_rng(16328);ix=rng.integers(0,len(left),(10000,len(left)))
 ans={}
 for k in ['teds','shape','number_at_label_pair','same_row','same_col']:
  if k in metrics:
   def bootstrap(rows):
    a,b,c=np.array([r['counts'][k] for r in rows])[ix].sum(1).T
    return 2*c/np.maximum(1,a+b)
   diff=bootstrap(right)-bootstrap(left)
   ans[k]=dict(change=counts(right,k)['f1']-counts(left,k)['f1'],interval95=np.percentile(diff,[2.5,97.5]).tolist())
  else:
   raw=np.array([y[k]-x[k] for x,y in zip(left,right)])
   ans[k]=dict(change=raw.mean(),interval95=np.percentile(raw[ix].mean(1),[2.5,97.5]).tolist(),up=int(sum(raw>1e-8)),ties=int(sum(abs(raw)<=1e-8)),down=int(sum(raw< -1e-8)))
 return ans
def freeze():
 files=['paddle-wrapper.sh','prepare.py','fields.py','verify.py','protocol.txt','manifest.json','truth.json','../librarian/tools/bench/score.py']
 a={f:sha(P/f)for f in files}
 for group in ['bare']:
  paths=sorted((P/group).glob('*.pdf'));assert len(paths)==48
  a[group]=hashlib.sha256(json.dumps({f.name:sha(f) for f in paths},sort_keys=True).encode()).hexdigest()
 return a
def main():
 ap=argparse.ArgumentParser();ap.add_argument('stage',choices=['freeze','baseline','candidate']);ap.add_argument('binary',type=Path,nargs='?');args=ap.parse_args()
 lock=P/'lock.json';now=freeze()
 if args.stage=='freeze':
  with open(lock,'x')as f:json.dump(now,f,indent=2)
  print('Locked',sha(lock));return
 assert json.load(open(lock))==now
 pdfium=Path(os.environ['PDFIUM']).resolve(); binary=args.binary.resolve(strict=True)
 truth=json.load(open(P/'truth.json')); manifest=json.load(open(P/'manifest.json')); kinds={r['id']:r['kind']for r in manifest['selected']}
 assert len(truth)==len(kinds)==48 and set(truth)==set(kinds)
 out=P/args.stage
 out.mkdir()
 model=(Path(os.environ.get('SCAN_LIBRARY',W/'optical-lab')).resolve()/'engines')
 assert model.is_dir() and (model/'det/inference.onnx').is_file()
 path=W/'missing-ts'
 assert path.is_dir() and not (path/'tesseract').exists()
 engines={str(f.relative_to(model)):sha(f)for f in sorted(model.rglob('*'))if f.is_file()}
 identity=dict(binary=sha(binary),pdfium=sha(pdfium),lock=sha(lock),engines=engines,no_tesseract=True)
 os.environ.update(SCAN_LIBRARY=str(model.parent),SCAN_TARGET=str(binary),WORK=str(W))
 (out/'identity.json').write_text(json.dumps(identity,indent=2))
 if args.stage=='candidate':
  old=json.load(open(P/'baseline'/'identity.json'))
  assert all(v==old[k] for k,v in identity.items() if k!='binary')
 stats=dict(identity=identity,cases={})
 for group,optical in cases:
  name=group+('-selective' if optical else '-fast')
  target=out/name
  cmd=[P/'paddle-wrapper.sh','--library',out/'workspace','parse',P/group,'-o',target,'--create-output','--pdfium',pdfium,'--furniture','--words','--json','--jobs','1']
  if optical:cmd+=['--ocr=selective']
  start=time.monotonic()
  with open(out/(name+'.err'),'w')as log:
   p=subprocess.run(cmd,stdout=subprocess.PIPE,stderr=log,env={**os.environ,'OMP_THREAD_LIMIT':'1'})
  elapsed=time.monotonic()-start
  docs=[json.loads(l) for l in p.stdout.splitlines()]
  assert all(x.get('structure_pages',0)==0 for x in docs);assert len(docs)<=len(truth)
  if any('error' not in x and not x.get('ocr_pages',0) for x in docs):raise RuntimeError('OCR absent from successful image-only parse')
  print(name,'parsed',round(elapsed,1),len(docs),flush=True)
  def read(folder):
   rows=[];missing=0;hashes={}
   for id in sorted(truth):
    md=folder/(id+'.md')
    if not md.exists():missing+=1
    hashes[id]=sha(md)if md.exists()else None
    rows.append(measure(truth[id],md.read_text()if md.exists() else ''))
   digest=hashlib.sha256(json.dumps(hashes,sort_keys=True).encode()).hexdigest()
   return rows,missing,digest
  rows,missing,digest=read(target)
  r=dict(all=summary(rows),exit=p.returncode,missing=missing,ocr_pages=sum(x.get('ocr_pages',0) for x in docs),elapsed_s=elapsed,output_digest=digest)
  for key in ('simple','span'):
   r[key]=summary([v for k,v in zip(sorted(truth),rows) if kinds[k]==key])
  if args.stage=='candidate':
   prior,_,digest=read(P/'baseline'/name)
   assert digest==json.load(open(P/'baseline/summary.json'))['cases'][name]['output_digest']
   r['paired']=delta(prior,rows)
  stats['cases'][name]=r
  print(name,r['all'],flush=True)
 assert sha(binary)==identity['binary'] and freeze()==now
 assert all(sha(model/k)==v for k,v in engines.items())
 (out/'summary.json').write_text(json.dumps(stats,indent=2)+'\n')
if __name__=='__main__':main()
