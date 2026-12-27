"""Optional CPU OCR profile compared to the original selective-only baseline."""
from score import P,W,sha,verify,read,write,capture,aggregates,langs
from pathlib import Path
import json,sys,os,subprocess,time,shutil

def language_profile():
 root=Path(os.environ.get("TESSDATA_PREFIX",W/'readings'/'lang')).resolve(strict=True)
 exe=Path(shutil.which("tesseract")).resolve(strict=True)
 assets={str(f.relative_to(root)):sha(f) for f in sorted(root.rglob('*')) if f.is_file()}
 assert "osd.traineddata" in assets
 return {"mode":"multilingual","tesseract":sha(exe),"version":subprocess.check_output([exe,"--version"]).decode().splitlines()[0],"packs":assets,"launcher":sha(Path(__file__))},{"PATH":os.environ["PATH"],"TESSDATA_PREFIX":str(root)}

def run(stage,binary):
 assert stage!='baseline'
 profile,extra=language_profile()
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
 command=[binary,'--library',lib,'parse',P/'inputs','-o',target/'md','--create-output','--words','--furniture','--json','--jobs','2','--pdfium',pdfium,'--ocr=multilingual']
 t=time.monotonic()
 with (target/'stderr.log').open('wb')as log:
  proc=subprocess.run(command,stdout=subprocess.PIPE,stderr=log,env={**os.environ,**extra,'OMP_THREAD_LIMIT':'1'})
 elapsed=time.monotonic()-t
 rows=[json.loads(x)for x in proc.stdout.splitlines()]
 assert not any(d.get('structure_pages') or d.get('model_calls') for d in rows)
 obs,digest,missing=capture(target/'md',truth)
 assert sha(binary)==tag and assets()==pin['engines']and verify()==src
 assert language_profile()[0]==profile
 result=dict(profile=profile,identity=pin,binary=tag,output_digest=digest,requested=len(src),received=len(rows),missing=missing,errors=sum('error'in d for d in rows),ocr_pages=sum(d.get('ocr_pages',0)for d in rows),elapsed_seconds=elapsed,affinity=sorted(os.sched_getaffinity(0)),exit=proc.returncode,groups={})
 for kind in ['form','faded','receipt','blank']:
  subset=[i for i,r in src.items() if r['kind']==kind]
  result['groups'][kind]=aggregates(obs,subset,src,prior)
  if kind=='form':
   for lang in langs:
    result['groups']['form_'+lang]=aggregates(obs,[i for i in subset if src[i]['language']==lang],src,prior)
  print(kind,result['groups'][kind]['n'],result['groups'][kind]['means'],flush=True)
 write(target/'summary.json',result)
if __name__=='__main__':run(sys.argv[1],Path(sys.argv[2]).resolve(strict=True))
