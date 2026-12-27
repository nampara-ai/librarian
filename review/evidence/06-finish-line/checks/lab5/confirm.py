"""Reparse all changed selective Markdown cases plus every table case, and sample stability controls."""
from perf import *
from tempfile import TemporaryDirectory
w=Path.cwd()
d=w/'lab5'
report={}
for h in ['dev','hold']:
 for group in ['table','text']:
  p=w/'runs'/('recover'+h)/group
  q=d/'outputs'/('recover'+h)/group
  saved={f.stem:f for f in (p/'md').glob('*.md')}
  changed={k for k,f in saved.items() if f.read_bytes()!=(q/'current'/f.name).read_bytes()}
  names=set(saved) if group=='table' else changed|set(sorted(set(saved)-changed,key=lambda k:hashlib.sha256(('reliability5'+k).encode()).digest())[:12])
  with TemporaryDirectory(dir=d)as tmp:
   temp=Path(tmp)
   sources=temp/'in'; sources.mkdir()
   for k in names:os.link(p/'pdfs'/(k+'.pdf'),sources/(k+'.pdf'))
   outputs=temp/'out'
   cmd=[w/'final-opt','--library',w/'optical-lab','parse',sources,'-o',outputs,'--create-output','--words','--furniture','--json','--jobs',str(len(os.sched_getaffinity(0))),'--pdfium',os.environ['PDFIUM'],'--link-labels','--ocr=selective']
   res=subprocess.run(cmd,stdout=subprocess.PIPE,check=True,env={**os.environ,'PATH':str(w/'missing-ts')})
   rows=[json.loads(l)for l in res.stdout.splitlines()]
   mismatched=sum((q/'current'/(k+'.md')).read_bytes()!=(outputs/(k+'.md')).read_bytes() for k in names)
   assert len(rows)==len(names)==len(list(outputs.glob('*.md')))
   val=report[h+'_'+group]=dict(n=len(names),changed=len(changed),controls=len(names)-len(changed),unequal=mismatched,pages=sum(r['pages']for r in rows),ocr=sum(r['ocr_pages']for r in rows))
   print(h,group,val,flush=True)
   (d/'confirmed.json').write_text(json.dumps(report,indent=2))
   assert mismatched==0
