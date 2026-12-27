"""Evaluate a frozen script challenge in aggregate."""
from generate import D,scripts,styles,read,write,clean,sha
from score import W,visible,grams
from multilingual import language_profile
from rapidfuzz.distance import Levenshtein
from pathlib import Path
import json,sys,os,numpy as np,hashlib,subprocess,time
def lock():
 return {f:sha(D/f) for f in ['protocol.txt','generate.py','evaluate.py','manifest.json','../unseen4/score.py','../unseen4/prepare.py','../unseen4/fetch.py','../unseen4/multilingual.py']}
def verify():
 assert lock()==read(D/'lock.json')
 m=read(D/'manifest.json')
 assert sha(D/'truth.json')==m['truth']
 assert {f.stem:sha(f)for f in (D/'inputs').glob('*.pdf')}=={i:r['input']for i,r in m['cases'].items()}
 return m['cases']
def capture(path,truth):
 files={p.stem:p for p in path.glob('*.md')};assert not set(files)-set(truth)
 hashes={i:sha(files[i]) if i in files else None for i in truth}
 obs={}
 for i,rows in truth.items():
  a=clean(''.join(rows))
  b=clean(visible(files[i].read_text()))if i in files else ''
  r,s=grams(a),grams(b);h=(r&s).total()
  obs[i]=[2*h/max(1,r.total()+s.total()),h/max(1,s.total()),h/max(1,r.total()),Levenshtein.distance(a,b)/len(a),int(bool(b))]
 return obs,hashlib.sha256(json.dumps(hashes,sort_keys=True).encode()).hexdigest(),len(truth)-len(files)
names=['trigram_F1','precision','recall','CER','nonempty']
def aggregate(obs,keys,src,prior):
 arr=np.array([obs[i]for i in keys]);result=dict(n=len(keys),means=dict(zip(names,arr.mean(0).tolist())))
 if prior:
  delta=arr-np.array([prior[i]for i in keys]);rng=np.random.default_rng(517405)
  ids=np.concatenate([rng.choice(which,(10000,len(which)))for lang in scripts if (which:=[j for j,i in enumerate(keys)if src[i]['language']==lang])],axis=1)
  result['vs_baseline']={name:dict(change=delta[:,j].mean(),interval95=np.percentile(delta[:,j][ids].mean(1),[2.5,97.5]).tolist(),up=int((delta[:,j]>1e-12).sum()),down=int((delta[:,j]<-1e-12).sum()),ties=int((abs(delta[:,j])<=1e-12).sum()))for j,name in enumerate(names)}
 return result
def run(stage,binary,mode):
 assert mode in ['selective','multilingual']and(stage!='baseline'or mode=='selective')
 assert sorted(os.sched_getaffinity(0))==[6,7]
 src=verify();truth=read(D/'truth.json')
 target=D/stage;target.mkdir()
 lib=Path(os.environ.get('OCR_LIBRARY',str(W/'optical-lab'))).resolve()
 pdfium=Path(os.environ['PDFIUM']).resolve()
 assets=lambda:{str(f.relative_to(lib)):sha(f) for f in sorted((lib/'engines').rglob('*')) if f.is_file() and (f.suffix in ('.onnx','.yml') or f.name.startswith('libonnxruntime'))}
 pin=dict(lock=sha(D/'lock.json'),pdfium=sha(pdfium),engines=assets());assert pin['engines']
 tag=sha(binary);prior=None
 if stage!='baseline':
  old=read(D/'baseline'/'summary.json');assert pin==old['identity']
  prior,digest,miss=capture(D/'baseline'/'md',truth)
  assert digest==old['output_digest']
 command=[binary,'--library',lib,'parse',D/'inputs','-o',target/'md','--create-output','--words','--furniture','--json','--jobs','2','--pdfium',pdfium,'--ocr='+mode]
 if mode=='multilingual':profile,extra=language_profile()
 else:
  empty=target/'empty';empty.mkdir();(empty/'bash').symlink_to('/bin/bash')
  profile,extra={'mode':mode},{'PATH':str(empty)}
 t=time.monotonic()
 with (target/'stderr.log').open('wb')as log:
  proc=subprocess.run(command,stdout=subprocess.PIPE,stderr=log,env={**os.environ,**extra,'OMP_THREAD_LIMIT':'1'})
 elapsed=time.monotonic()-t
 rows=[json.loads(x)for x in proc.stdout.splitlines()]
 assert not any(d.get('structure_pages') or d.get('model_calls') for d in rows)
 obs,digest,missing=capture(target/'md',truth)
 assert sha(binary)==tag and assets()==pin['engines']and verify()==src
 if mode=='multilingual':assert language_profile()[0]==profile
 result=dict(profile=profile,identity=pin,binary=tag,output_digest=digest,requested=len(src),received=len(rows),missing=missing,errors=sum('error'in d for d in rows),ocr_pages=sum(d.get('ocr_pages',0)for d in rows),elapsed_seconds=elapsed,affinity=sorted(os.sched_getaffinity(0)),exit=proc.returncode,groups={})
 non=[i for i,r in src.items() if r['language']!='eng']
 groups=dict(non_English=non,clean=[i for i in non if not src[i]['kind'].startswith('faded')],faded=[i for i in non if src[i]['kind'].startswith('faded')])
 groups.update({l:[i for i,r in src.items()if r['language']==l]for l in scripts})
 for k,ids in groups.items():
  result['groups'][k]=aggregate(obs,ids,src,prior)
  print(k,len(ids),result['groups'][k]['means'],flush=True)
 write(target/'summary.json',result)
if __name__=='__main__':
 if sys.argv[1]=='freeze':
  assert not (D/'lock.json').exists()
  write(D/'lock.json',lock());verify();print(sha(D/'lock.json'))
 else:run(sys.argv[1],Path(sys.argv[2]).resolve(strict=True),sys.argv[3])
