"""Additional frozen image-only arm using the same 92 sources as searchable."""
from evaluate import *
def make(meta):
 d=P/'bare'
 d.mkdir(exist_ok=True)
 for item in meta:
  src=P/'images'/item['key']
  assert sha(src)==item['source_sha256']
  pdf=d/(item['key']+'.pdf')
  if not pdf.exists():
   img=fitz.Pixmap(src.as_posix())
   with fitz.open() as f:
    p=f.new_page(width=img.width*72/200,height=img.height*72/200)
    p.insert_image(p.rect,stream=src.read_bytes())
    f.save(pdf,no_new_id=True)
  item['bare_hash']=sha(pdf)
def run(stage,binary=None):
 meta=inputs('searchable')
 assert read(P/'searchable-lock.json')==freeze('searchable')
 make(meta)
 lib=W/'optical-lab'; lock=P/'bare-lock.json'
 now=dict(script=sha(__file__),searchable=sha(P/'searchable-lock.json'),pdfs=[e['bare_hash']for e in meta],assets={str(f.relative_to(lib)):sha(f)for f in sorted((lib/'engines').rglob('*')) if f.is_file()})
 if stage=='freeze':
  with lock.open('x') as f:json.dump(now,f,indent=2)
  return
 assert read(lock)==now
 assert stage in ('baseline','candidate')
 out=P/('bare-'+stage)
 out.mkdir()
 binary=Path(binary).resolve()
 cmd=[binary,'--library',lib,'parse',P/'bare','-o',out/'md','--create-output','--pdfium',os.environ['PDFIUM'],'--words','--furniture','--json','--jobs','2','--ocr=selective']
 start=time.monotonic()
 with (out/'stderr.log').open('wb') as f:
  res=subprocess.run(cmd,env={**os.environ,'PATH':str(W/'missing-ts')},stdout=subprocess.PIPE,stderr=f)
 logs=[json.loads(row)for row in res.stdout.splitlines()]
 assert all(not i.get('structure_pages') and not i.get('model_calls')for i in logs)
 rows,digest=observations(out,meta)
 r=dict(binary=sha(binary),lock=sha(lock),elapsed=time.monotonic()-start,affinity=sorted(os.sched_getaffinity(0)),reported=len(logs),missing=len(meta)-len(list((out/'md').glob('*.md'))),failed=sum('error'in i for i in logs),ocr=sum(i.get('ocr_pages',0) for i in logs),rc=res.returncode,digest=digest,all=aggregate(rows))
 if stage=='candidate':
  prev=P/'bare-baseline';b=read(prev/'summary.json')
  before,h=observations(prev,meta)
  assert h==b['digest'] and b['lock']==r['lock']
  r['paired']=bootstrap(meta,before,rows)
 (out/'summary.json').write_text(json.dumps(r,indent=2))
 print(r)
if __name__=='__main__':run(*sys.argv[1:])
