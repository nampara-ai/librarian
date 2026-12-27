"""Convert rendered pages to searchable PDFs, with the same OCR settings as the 48-image diagnostic."""
from native import *
def transform(e):
 k=key(e)
 src=P/'images'/k
 tmp=P/'work'/k
 out=P/'searchable'/(k+'.pdf')
 if out.is_file():return
 cmd=['tesseract',str(src),str(tmp),'-l','eng','--dpi','200','pdf']
 r=subprocess.run(cmd,env={**os.environ,'OMP_THREAD_LIMIT':'1'},stderr=subprocess.DEVNULL,timeout=100)
 if r.returncode:raise ValueError('OCR generation failure')
 tmp.with_suffix('.pdf').rename(out)
if __name__=='__main__':
 (P/'searchable').mkdir(exist_ok=True);(P/'work').mkdir(exist_ok=True)
 data=items()
 while True:
  candidates=[e for e in data if (P/'images'/key(e)).is_file()and not (P/'searchable'/(key(e)+'.pdf')).is_file()]
  if not candidates:
   if '--watch' in sys.argv and len((P/'source.log').read_text().splitlines())<2:time.sleep(3);continue
   break
  with concurrent.futures.ThreadPoolExecutor(2)as ex:list(ex.map(transform,candidates))
 seen=[]; prior=np.load(W/'fresh-text/prior.npz')['codes']; keep=[]
 for e in data:
  name=key(e)
  out=P/'searchable'/(name+'.pdf')
  if not out.exists():continue
  with fitz.open(out)as pdf:
   assert len(pdf)==1
   if not check(prior,seen,screen(pdf[0])):out.unlink();continue
   keep.append(dict(key=name,group='searchable',kind=kind(e),cluster=hashlib.sha256(cluster(e).encode()).hexdigest()[:24],url=source(e),source_sha256=sha(P/'images'/name),pdf_sha256=sha(out),targets=titles(e)))
 locked=P/'scan-select.json'
 if not locked.exists():locked.write_text(json.dumps(keep,indent=2))
 else:
  # A Tesseract PDF creation timestamp can alter its raw bytes.
  old=json.loads(locked.read_text())
  assert [{k:v for k,v in r.items()if k!='pdf_sha256'}for r in keep]==[{k:v for k,v in r.items()if k!='pdf_sha256'}for r in old]
 print('kept',len(keep),'positive',sum(bool(e['targets'])for e in keep))
