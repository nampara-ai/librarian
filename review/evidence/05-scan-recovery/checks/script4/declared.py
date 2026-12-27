"""Post hoc control. Use a known file language, separate empty library and local
Tesseract on every page. Language labels are given. This is a diagnostic for a
known-language inbox, not an automatic multilingual result.
"""
from evaluate import *
import tempfile,shutil
meta=verify();truth=read(D/'truth.json')
binary=W/'safe-opt'
profile,extra=language_profile()
grouped={k:[i for i,v in meta.items()if v['language']==k]for k in scripts}
with tempfile.TemporaryDirectory(dir=W) as t:
 p=Path(t)
 out=p/'result';out.mkdir()
 for k,ids in grouped.items():
  lang='ara' if k=='arb' else k
  folder=p/k;folder.mkdir()
  conf=p/(k+'.toml')
  conf.write_text('[processing]\nocr = "tesseract"\nocr_language = "'+lang+'"\n')
  for i in ids:os.link(D/'inputs'/(i+'.pdf'),folder/(i+'.pdf'))
  cmd=[binary,'--config',conf,'--library',p/'no-paddle','parse',folder,'-o',p/('result-'+k),'--create-output','--words','--furniture','--json','--jobs','1','--pdfium',os.environ['PDFIUM'],'--ocr=selective']
  r=subprocess.run(cmd,env={**os.environ,**extra},check=True,stdout=subprocess.PIPE)
  logs=[json.loads(x) for x in r.stdout.splitlines()]
  assert len(logs)==4 and all(d.get('ocr_pages')==1 and not d.get('structure_pages') and 'error'not in d for d in logs)
  for i in ids:shutil.copyfile(p/('result-'+k)/(i+'.md'),out/(i+'.md'))
  print(k,len(logs),flush=True)
 obs,digest,missing=capture(out,truth)
 assert not missing
 report=dict(binary=sha(binary),profile=profile,lock=sha(D/'lock.json'),output=digest,groups={})
 before,tag,missing=capture(D/'candidate/md',truth)
 assert not missing and tag==read(D/'candidate/summary.json')['output_digest']
 grouped['non_English']=[i for i,r in meta.items()if r['language']!='eng']
 for k,ids in grouped.items():report['groups'][k]=aggregate(obs,ids,meta,None)
 write(D/'declared.json',report)
