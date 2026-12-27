"""Paired public input tests. Only grouped measurements leave the working directory."""
from prepare import P,W,clean,sha,langs
from pathlib import Path
from collections import Counter
import numpy as np
import re,html,hashlib,json,sys,os,subprocess,time,unicodedata
def read(p):return json.loads(p.read_bytes())
def write(p,v):p.write_text(json.dumps(v,indent=2))
def visible(s):
 s=re.sub(r'<!--.*?-->',' ',s,flags=re.S)
 s=re.sub(r'</?(?:h[1-6]|table|caption|th|td|tr|thead|tbody|tfoot|br|b|i|u|sub|sup|em|strong|del|s|span|div|p|mark|code|a|img)(?:\s+[^>]*)?/?>',' ',s,flags=re.I)
 s=re.sub(r'!?\[([^\]]*)\]\([^)]*\)',r'\1',s)
 return html.unescape(s)
def grams(s):return Counter(s[j:j+3] for j in range(len(s)-2))
def digits(s):return Counter(re.findall(r'\d+',unicodedata.normalize('NFKC',s)))
def measure(rows,raw):
 text=visible(raw); norm=clean(text)
 a=sum((grams(clean(r)) for r in rows),Counter())
 b=grams(norm)
 r=digits(' '.join(rows));s=digits(text)
 h=(a&b).total();dn=(r&s).total()
 phrases=Counter(x for t in rows if len(x:=clean(t))>=8)
 hits=sum(min(n,norm.count(x))for x,n in phrases.items())
 return [2*h/max(1,a.total()+b.total()),h/max(1,b.total()),h/max(1,a.total()),hits/max(1,phrases.total()),2*dn/max(1,r.total()+s.total()),int(bool(norm)),len(norm),a.total(),b.total(),h]
metrics=['trigram_F1','trigram_precision','trigram_recall','exact_entity_recall','digit_run_F1','nonempty','output_characters','target_trigrams','output_trigrams','matched_trigrams']
def lock():
 return {s:sha(P/s)for s in ['protocol.txt','manifest.json','screen.json','sources.json','fetch.py','restore.py','prepare.py','score.py','receipts.py']}
def verify():
 assert read(P/'lock.json')==lock()
 m=read(P/'manifest.json')
 assert sha(P/'truth.json')==m['truth']
 assert {f.stem:sha(f)for f in (P/'inputs').glob('*.pdf')}=={i:r['input']for i,r in m['cases'].items()}
 return m['cases']
def capture(path,truth):
 files={p.stem:p for p in path.glob('*.md')}
 assert not set(files)-set(truth)
 hashes={i:sha(files[i])if i in files else None for i in truth}
 rows={i:measure(v,files[i].read_text()if i in files else '')for i,v in truth.items()}
 return rows,hashlib.sha256(json.dumps(hashes,sort_keys=True).encode()).hexdigest(),len(truth)-len(files)
def aggregates(a,keys,src,prior):
 arr=np.array([a[i] for i in keys])
 kept=[5,6] if all(src[i]['kind']=='blank'for i in keys)else list(range(5))
 result=dict(n=len(keys),means={metrics[j]:arr[:,j].mean() for j in kept},totals={metrics[j]:int(arr[:,j].sum()) for j in range(5,10)})
 if prior:
  prev=np.array([prior[i]for i in keys])
  groups=sorted(set(src[i]['language']for i in keys))
  rng=np.random.default_rng(517405)
  ids=np.concatenate([rng.choice(which,(10000,len(which)))for l in groups if (which:=[j for j,i in enumerate(keys)if src[i]['language']==l])],axis=1)
  dif=arr-prev
  result['vs_baseline']={metrics[j]:dict(change=dif[:,j].mean(),interval95=np.percentile(dif[:,j][ids].mean(axis=1),[2.5,97.5]).tolist(),up=int((dif[:,j]>1e-12).sum()),down=int((dif[:,j]<-1e-12).sum()),ties=int((abs(dif[:,j])<=1e-12).sum())) for j in kept}
 return result
def run(stage,binary):
 src=verify();truth=read(P/'truth.json')
 target=P/stage;target.mkdir()
 lib=Path(os.environ.get('OCR_LIBRARY',str(W/'optical-lab'))).resolve()
 pdfium=Path(os.environ['PDFIUM']).resolve()
 assets=lambda:{str(f.relative_to(lib)):sha(f) for f in sorted((lib/'engines').rglob('*')) if f.is_file() and (f.suffix in ('.onnx','.yml') or f.name.startswith('libonnxruntime'))}
 pin=dict(lock=sha(P/'lock.json'),pdfium=sha(pdfium),engines=assets())
 assert pin['engines']
 tag=sha(binary)
 prior=None
 if stage!='baseline':
  old=read(P/'baseline'/'summary.json')
  assert pin==old['identity']
  prior,digest,miss=capture(P/'baseline'/'md',truth)
  assert digest==old['output_digest']
 command=[binary,'--library',lib,'parse',P/'inputs','-o',target/'md','--create-output','--words','--furniture','--json','--jobs','2','--pdfium',pdfium,'--ocr=selective']
 empty=target/'empty';empty.mkdir();(empty/'bash').symlink_to('/bin/bash')
 t=time.monotonic()
 with (target/'stderr.log').open('wb')as log:
  proc=subprocess.run(command,stdout=subprocess.PIPE,stderr=log,env={**os.environ,'PATH':str(empty),'OMP_THREAD_LIMIT':'1'})
 elapsed=time.monotonic()-t
 rows=[json.loads(x)for x in proc.stdout.splitlines()]
 assert not any(d.get('structure_pages') or d.get('model_calls') for d in rows)
 obs,digest,missing=capture(target/'md',truth)
 assert sha(binary)==tag and assets()==pin['engines']and verify()==src
 result=dict(identity=pin,binary=tag,output_digest=digest,requested=len(src),received=len(rows),missing=missing,errors=sum('error'in d for d in rows),ocr_pages=sum(d.get('ocr_pages',0)for d in rows),elapsed_seconds=elapsed,affinity=sorted(os.sched_getaffinity(0)),exit=proc.returncode,groups={})
 for kind in ['form','faded','receipt','blank']:
  subset=[i for i,r in src.items() if r['kind']==kind]
  result['groups'][kind]=aggregates(obs,subset,src,prior)
  if kind=='form':
   for lang in langs:
    result['groups']['form_'+lang]=aggregates(obs,[i for i in subset if src[i]['language']==lang],src,prior)
  print(kind,result['groups'][kind]['n'],result['groups'][kind]['means'],flush=True)
 write(target/'summary.json',result)
if __name__=='__main__':
 if sys.argv[1]=='freeze':
  assert not (P/'lock.json').exists()
  write(P/'lock.json',lock());verify();print(sha(P/'lock.json'))
 else:run(sys.argv[1],Path(sys.argv[2]).resolve(strict=True))
