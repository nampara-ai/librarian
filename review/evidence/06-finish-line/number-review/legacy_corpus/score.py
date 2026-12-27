"""Fresh paired checks with no input or output text in the report."""
from pathlib import Path
import hashlib,html,os,subprocess,sys,random,json,time,re,unicodedata,resource
D=Path(__file__).resolve().parent
def sha(p):
 with Path(p).open('rb')as f:return hashlib.file_digest(f,'sha256').hexdigest()
def read(p):return json.loads(Path(p).read_bytes())
def write(p,data):Path(p).write_text(json.dumps(data,indent=2))
def lock():return {f:sha(D/f)for f in ('protocol.txt','generate.py','score.py','manifest.json')}
def verify():
 assert read(D/'lock.json')==lock()
 m=read(D/'manifest.json')
 assert sha(D/'truth.json')==m['truth']
 assert {f.stem:sha(f)for f in (D/'inputs').glob('*.pdf')}=={i:r['input']for i,r in m['cases'].items()}
 return m['cases']
def clean(s):
 s=re.sub(r'<!--.*?-->',' ',s,flags=re.S)
 s=re.sub(r'</?[a-zA-Z][^>]*>',' ',s)
 s=re.sub(r'!?\[([^\]]*)\]\([^)]*\)',r'\1',s)
 s=html.unescape(s).replace('**','').replace('\\','')
 return re.sub(r'[^\S\n]+',' ',unicodedata.normalize('NFKC',s).replace('−','-'))
def exact(t,s):
 return int(bool(re.search(r'(?<![0-9A-Za-z(+\-])(?<!\d[.,/])'+re.escape(t)+r'(?![0-9A-Za-z)\-])(?![.,/]\d)',s)))
def trace(t,s):
 digs=[x for x in t if x.isdigit()]
 return int(bool(re.search(r'(?<!\d)'+r'[ .,/-]{0,3}'.join(digs)+r'(?!\d)',s)))
def observe(path,truth):
 files={p.stem:p for p in path.glob('*.md')};assert not set(files)-set(truth)
 hashes={i:sha(files[i])if i in files else None for i in truth}
 obs={}
 for i,fs in truth.items():
  s=clean(files[i].read_text()if i in files else '')
  out=[]
  for f in fs:
   yes=exact(f['printed'],s);wrong=exact(f['wrong'],s)if f['bad']else 0
   out.append(dict(exact=yes,wrong=wrong,both=yes*wrong,digits_only=(1-yes)*trace(f['printed'],s)))
  obs[i]=out
 return obs,hashlib.sha256(json.dumps(hashes,sort_keys=True).encode()).hexdigest(),len(truth)-len(files)
def summarize(obs,prior,src,truth):
 def group(ids,when):
  ids=sorted(ids,key=lambda i:src[i]['pair'])
  js={i:[j for j,q in enumerate(truth[i])if when(q)]for i in ids}
  n=len(js[ids[0]]);assert all(len(v)==n>0 for v in js.values())
  total=n*len(ids)
  def vals(table,metric,i):return [table[i][j][metric]for j in js[i]]
  o={'fields':total,'pages':len(ids)}
  for k in ['exact','wrong','both','digits_only']:
   o[k]=sum(sum(vals(obs,k,i))for i in ids)
  o['exact_rate']=o['exact']/total
  o['all_exact_no_known_wrong']=sum(sum(vals(obs,'exact',i))==n and not any(vals(obs,'wrong',i))for i in ids)
  if prior:
   for metric in ['exact','wrong']:
    dif=[[a-b for a,b in zip(vals(obs,metric,i),vals(prior,metric,i))]for i in ids]
    x=[sum(q)for q in dif];rng=random.Random(146773)
    pools=[[d for d,i in zip(x,ids)if src[i]['quality']==q]for q in ['clean','fax']]
    boot=sorted(sum(sum(rng.choices(p,k=len(p)))for p in pools if p)/total for _ in range(10000))if any(x)else [0]*10000
    o[metric+'_vs_baseline']=dict(change=sum(x)/total,interval95=[boot[249],boot[9749]],up=sum(q.count(1)for q in dif),down=sum(q.count(-1)for q in dif))
  return o
 result={}
 for level in ['clean','stale','noisy','absent']:
  ids=[i for i,c in src.items()if c['layer']==level]
  g={'all':group(ids,lambda _:True)}
  for k in ['date','amount','id']:g[k]=group(ids,lambda q:q['kind']==k)
  for v in ['clean','fax']:g[v+'_print']=group([i for i in ids if src[i]['quality']==v],lambda _:True)
  if level in ['stale','noisy']:
   g['changed']=group(ids,lambda q:q['bad'])
   g['preserved']=group(ids,lambda q:not q['bad'])
  result[level]=g
 return result
def rss(pid):
 try:
  for ln in Path(f'/proc/{pid}/status').read_text().splitlines():
   if ln.startswith('VmRSS:'):return int(ln.split()[1])*1024
 except FileNotFoundError:pass
 return 0
def run(name,binary):
 assert sorted(os.sched_getaffinity(0))==[8]
 src=verify();truth=read(D/'truth.json')
 dest=D/name;dest.mkdir();md=dest/'md';md.mkdir()
 empty=dest/'empty';empty.mkdir();(empty/'bash').symlink_to('/bin/bash')
 lib=Path(os.getenv('OCR_LIBRARY',D.parent/'optical-lab')).resolve()
 pdfium=Path(os.environ['PDFIUM']).resolve()
 def pin():
  engines={str(f.relative_to(lib)):sha(f) for f in sorted((lib/'engines').rglob('*')) if f.is_file() and (f.suffix in ('.onnx','.yml') or f.name.startswith('libonnxruntime'))}
  assert engines
  return dict(lock=sha(D/'lock.json'),pdfium=sha(pdfium),engines=engines)
 identity=pin();tag=sha(binary);prior=None
 if name!='baseline':
  old=read(D/'baseline'/'summary.json')
  assert old['identity']==identity
  prior,digest,miss=observe(D/'baseline'/'md',truth)
  assert digest==old['output_digest']
 env=dict(os.environ,PATH=str(empty),OMP_NUM_THREADS='1',OMP_THREAD_LIMIT='1',OPENBLAS_NUM_THREADS='1',MKL_NUM_THREADS='1',MALLOC_ARENA_MAX='1')
 stats={k:{'ocr_pages':0,'errors':0,'received':0}for k in ['clean','stale','noisy','absent']}
 start=time.monotonic();peak=0
 with (dest/'stderr.log').open('wb')as log:
  for index,i in enumerate(sorted(src)):
   cmd=[binary,'--library',lib,'parse',D/'inputs'/(i+'.pdf'),'-o',md,'--create-output','--words','--furniture','--json','--jobs','1','--pdfium',pdfium,'--ocr=selective']
   with (dest/'stdout.tmp').open('w+b')as tmp:
    p=subprocess.Popen(cmd,stdout=tmp,stderr=log,env=env)
    while p.poll()is None:
     peak=max(peak,rss(p.pid)+rss(os.getpid()))
     if peak>390_000_000:
      p.kill();p.wait();raise RuntimeError('memory guard '+str(peak))
     time.sleep(.04)
    tmp.seek(0);rows=[json.loads(x)for x in tmp.read().splitlines()]
   stat=stats[src[i]['layer']]
   stat['errors']+=int(bool(p.returncode)or len(rows)!=1 or any('error'in r for r in rows))
   stat['received']+=len(rows)
   stat['ocr_pages']+=sum(r.get('ocr_pages',0)for r in rows)
   assert not any(r.get('structure_pages')or r.get('model_calls')for r in rows)
   if (index+1)%8==0:print('processed',index+1,'peak',peak,flush=True)
 elapsed=time.monotonic()-start
 (dest/'stdout.tmp').unlink()
 obs,digest,missing=observe(md,truth)
 assert tag==sha(binary)and identity==pin()and verify()==src
 result=dict(identity=identity,binary=tag,output_digest=digest,missing=missing,status=stats,peak_observed_bytes=peak,max_child_kib=resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss,elapsed_seconds=elapsed,affinity=sorted(os.sched_getaffinity(0)),groups=summarize(obs,prior,src,truth))
 write(dest/'summary.json',result)
 print('complete',elapsed,peak,missing)
if __name__=='__main__':
 if sys.argv[1]=='freeze':
  assert not (D/'lock.json').exists()
  write(D/'lock.json',lock());verify();print(sha(D/'lock.json'))
 else:run(sys.argv[1],Path(sys.argv[2]).resolve(strict=True))
