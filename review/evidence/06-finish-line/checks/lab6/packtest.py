"""Run the optional advisor in fixed, single-script batches. No tuning or item-level results."""
from pathlib import Path
import tempfile,sys,os,subprocess,json,shutil,time
W=Path.cwd()
sys.path.insert(0,str(W/'script4'))
from evaluate import aggregate,capture,sha,read,write
from multilingual import language_profile
os.environ.update(OMP_THREAD_LIMIT='1',OMP_NUM_THREADS='1',OPENBLAS_NUM_THREADS='1')
R=W/'bilingual4';root=R/'input';lock=read(R/'lock.json');cases=lock['cases'];truth=read(R/'truth.json')
assert all(sha(root/(i+'.pdf'))==v['input']for i,v in cases.items())
assert sha(R/'truth.json')==lock['truth'] and sha(W/'script4/evaluate.py')==lock['scorer']
binary=W/'sprint-opt'
profile,extra=language_profile()
groups={k:sorted(i for i,x in cases.items()if x['language']==k)for k in sorted(set(x['language']for x in cases.values()))}
report=dict(binary=sha(binary),lock=sha(R/'lock.json'),advisor=sha(W/'script5/recommend.py'),languages=profile,advice={})
def sub(cmd):
 return subprocess.run(cmd,env={**os.environ,**extra},stdout=subprocess.PIPE,check=True).stdout
with tempfile.TemporaryDirectory(dir=W/'lab5')as tmp:
 p=Path(tmp)
 for k,ids in groups.items():
  v=json.loads(sub([sys.executable,W/'script5/recommend.py',*[root/(i+'.pdf')for i in ids]]))
  report['advice'][k]=v
  assert v['suggested_pack'] in [None,'ben','sin']
 prior=None
 for stage in ['auto','approved']:
  out=p/stage;out.mkdir()
  for k,ids in groups.items():
   vote=report['advice'][k]['suggested_pack']if stage=='approved' else None
   if stage=='approved'and vote==None:
    for i in ids:shutil.copyfile(p/'auto'/(i+'.md'),out/(i+'.md'))
    continue
   source=p/(stage+k);source.mkdir()
   for i in ids:os.link(root/(i+'.pdf'),source/(i+'.pdf'))
   conf=p/(stage+k+'.toml')
   conf.write_text('[processing]\nocr = "tesseract"\nocr_language = "'+vote+'"\n'if vote else '')
   library=p/'empty'if vote else W/'optical-lab'
   result=p/(stage+k+'-out')
   cmd=[binary,'--config',conf,'--library',library,'parse',source,'-o',result,'--create-output','--words','--furniture','--json','--jobs','2','--pdfium',os.environ['PDFIUM'],'--ocr=selective' if vote else '--ocr=multilingual']
   logs=[json.loads(x)for x in sub(cmd).splitlines()]
   assert len(logs)==len(ids) and all(d.get('ocr_pages')==1 and not d.get('structure_pages') and 'error'not in d for d in logs)
   for i in ids:shutil.copyfile(result/(i+'.md'),out/(i+'.md'))
  obs,digest,missing=capture(out,truth)
  assert not missing
  report[stage]=dict(digest=digest,groups={label:aggregate(obs,g,cases,prior)for label,g in dict(groups,all=list(cases)).items()})
  print(stage,report[stage]['groups']['all']['means'],flush=True)
  prior=obs
  write(W/'lab6/packtest.json',report)
