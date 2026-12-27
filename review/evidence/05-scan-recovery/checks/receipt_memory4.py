import time,json,tempfile,os,subprocess,resource
from pathlib import Path
w=Path.cwd()
assert len(os.sched_getaffinity(0))==1
def sample():
 # Sum the proportional memory of all descendants including PDF workers.
 pids=[os.getpid()]
 by={}
 for item in Path('/proc').glob('[0-9]*'):
  try:
   parent=int(next(l for l in (item/'status').read_text().splitlines() if l.startswith('PPid:')).split()[1])
   by.setdefault(parent,[]).append(int(item.name))
  except (OSError,ValueError,StopIteration):pass
 for p in pids:pids.extend(by.get(p,[]))
 used=0
 for p in set(pids[1:]):
  try:used+=sum(int(l.split()[1])for l in Path(f'/proc/{p}/smaps_rollup').read_text().splitlines()if l.startswith('Pss:'))
  except OSError:pass
 return used
r={}
with tempfile.TemporaryDirectory(dir=w)as tmp:
 path=Path(tmp)/'receipts'
 path.mkdir()
 for x in sorted(Path('unseen4/inputs').glob('receipt-*.pdf')):os.link(x,path/x.name)
 assert len(list(path.glob('*.pdf')))==20
 for key in ['paddle']:
  tag=key
  count=20
  dest=Path(tmp)/tag
  cmd=[w/'safe-opt','--library',w/'optical-lab','parse',w/path,'-o',dest,'--create-output','--words','--furniture','--json','--jobs','1','--pdfium',os.environ['PDFIUM']]
  cmd.append('--plain')
  if key=='paddle':cmd.append('--ocr=selective')
  if key=='multilingual':cmd.append('--ocr=multilingual')
  ru=lambda:resource.getrusage(resource.RUSAGE_CHILDREN)
  t0=ru();t=time.monotonic(); samples=[]
  with open(str(dest)+'.log','wb') as out:
   obj=subprocess.Popen(cmd,env={**os.environ,'PATH':str(w/'missing-ts')} if key!='multilingual' else {**os.environ,'TESSDATA_PREFIX':str(w/'readings/lang')},stdout=out)
   while obj.poll() is None:
    samples.append(sample())
    try:obj.wait(timeout=.10)
    except subprocess.TimeoutExpired:pass
   end=time.monotonic()
  t1=ru()
  rows=[json.loads(l) for l in Path(str(dest)+'.log').read_text().splitlines()]
  assert obj.returncode==0 and len(rows)==len(list(dest.glob('*.md')))==count
  assert max(samples)>0
  r[tag]=dict(docs=count,pages=sum(v['pages']for v in rows),ocr=sum(v['ocr_pages']for v in rows),elapsed_s=end-t,child_cpu_s=(t1.ru_utime+t1.ru_stime)-(t0.ru_utime+t0.ru_stime),sampled_pss_peak_MiB=max(samples)/1024,samples=len(samples))
  print(tag,r[tag],flush=True)
Path('receipt_memory4.json').write_text(json.dumps(r,indent=2))
