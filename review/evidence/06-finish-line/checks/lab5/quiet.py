from pathlib import Path
import json,time,resource,numpy as np,os,sys,statistics,tempfile,subprocess
w=Path.cwd()
assert len(os.sched_getaffinity(0))==4
os.environ.update(OPENBLAS_NUM_THREADS="1",OMP_NUM_THREADS="1",OMP_THREAD_LIMIT="1",MKL_NUM_THREADS="1")
def sample():
 # Proportional memory including all worker descendants.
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
def timed(tag,reader):
 with tempfile.TemporaryDirectory(dir=w) as temp:
  out=Path(temp)/'md'
  cmd=[w/(tag+'-opt'),'--library',w/'optical-lab','parse',w/'od/pdfs','--plain','--furniture','--words','--jobs','4','--create-output','--pdfium',os.environ['PDFIUM'],'-o',out,'--json']
  if reader!='off':cmd.append('--ocr='+reader)
  env={**os.environ,'PATH':str(w/'missing-ts')} if reader!='multilingual' else {**os.environ,'TESSDATA_PREFIX':str(w/'readings/lang')}
  with (Path(temp)/'out.log').open('wb')as f:
   usage=lambda:resource.getrusage(resource.RUSAGE_CHILDREN)
   prev=usage()
   t=time.monotonic()
   p=subprocess.Popen(cmd,stdout=f,env=env)
   samples=[]
   while p.poll() is None:
    samples.append(sample())
    try:p.wait(timeout=.1)
    except subprocess.TimeoutExpired:pass
   elapsed=time.monotonic()-t
   curr=usage()
  rows=[json.loads(l) for l in (Path(temp)/'out.log').read_text().splitlines()]
  assert len(rows)==len(list(out.glob('*.md')))==200 and p.returncode==0
  assert sum(x['ocr_pages'] for x in rows)==(0 if reader=='off'else 44)
  v=dict(wall=elapsed,cpu=(curr.ru_utime+curr.ru_stime)-(prev.ru_utime+prev.ru_stime),pss_mib=max(samples)/1024)
  print(tag,reader,v,flush=True)
  return v
rng=np.random.default_rng(20261226)
for reader in sys.argv[1:]:
 assert reader=='selective'
 pairs=json.loads((w/'lab5'/'speed-selective-first4.json').read_text())['pairs']
 for i in range(4,8):
  order=['safe','race'] if i%2==0 else ['race','safe']
  pairs.append({k:timed(k,reader) for k in order})
  report={'profile':reader,'pairs':pairs,'affinity':sorted(os.sched_getaffinity(0))}
  for metric in ['wall','cpu','pss_mib']:
   a,b=np.array([[r['safe'][metric],r['race'][metric]]for r in pairs]).T
   p=rng.integers(0,len(a),size=(20000,len(a)))
   band=np.percentile(np.median(b[p],axis=1)/np.median(a[p],axis=1)-1,[2.5,97.5])
   report[metric]=dict(previous=float(np.median(a)),current=float(np.median(b)),relative=float(np.median(b)/np.median(a)-1),bootstrap95=band.tolist())
  (w/'lab5'/('speed-'+reader+'.json')).write_text(json.dumps(report,indent=2))
 print(report['wall'],flush=True)
