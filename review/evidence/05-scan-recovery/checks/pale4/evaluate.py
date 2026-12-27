from prepare import *
from collections import Counter
import subprocess, re, sys, unicodedata, platform
from rapidfuzz.distance import Levenshtein
from PIL import __version__ as pilver
import scipy
work=D.parent
binary=Path(os.environ.get('LIB_BIN',str(work/'recover-opt'))).resolve()
assets=Path(os.environ.get('ENGINES',str(work/'optical-lab/engines'))).resolve()
pdfium=Path(os.environ['PDFIUM']).resolve()
def fingerprint():
 return dict(cpu=sorted(os.sched_getaffinity(0)),binary=sha(binary),pdfium=sha(pdfium),
   files={k:sha(D/k)for k in ['recover.py','prepare.py','protocol.txt','evaluate.py','manifest.json']},
   assets={str(p.relative_to(assets)):sha(p)for p in sorted(assets.rglob('*'))if p.is_file()and (p.suffix in ['.yml','.onnx']or 'libonnxruntime' in p.name)},
   versions=dict(pillow=pilver,scipy=scipy.__version__,fitz=fitz.__version__,numpy=np.__version__,python=platform.python_version()))
def run(stage,cases):
 out=D/(stage+'-out')
 library=D/(stage+'-library')
 library.mkdir()
 (library/'engines').symlink_to(assets,target_is_directory=True)
 folder=D/(stage+'-input');folder.mkdir()
 for k,e in cases.items():
  f=D/stage/(k+'.pdf');assert sha(f)==e[stage]
  if stage=='raw'or e['raw']!=e['boost']:os.link(f,folder/f.name)
 cmd=[binary,'--library',library,'parse',folder,'-o',out,'--create-output','--json','--words','--furniture','--plain','--ocr=selective','--pdfium',pdfium,'--jobs','1']
 start=time.monotonic()
 with (D/(stage+'.log')).open('w')as so,(D/(stage+'.err')).open('w')as se:
  run=subprocess.run(cmd,stdout=so,stderr=se)
 entries=[json.loads(s)for s in (D/(stage+'.log')).read_text().splitlines()]
 info=dict(returncode=run.returncode,count=len(list(folder.glob('*.pdf'))),outputs=len(list(out.glob('*.md'))),
  reports=len(entries),errors=sum('error'in item for item in entries),elapsed_s=time.monotonic()-start)
 print(stage,info,flush=True);save(stage+'-timing.json',info)
 if info['outputs']==0:raise RuntimeError('Missing parser results')
def words(s):return re.findall(r'[^\W_]+',unicodedata.normalize('NFKC',s).casefold())
def metrics(t,s):
 a,b=words(t),words(s)
 gt,rec=''.join(a),''.join(b)
 n=sum((Counter(a)&Counter(b)).values())
 return [Levenshtein.distance(gt,rec)/max(len(gt),1),2*n/max(1,len(a)+len(b)),int(re.findall(r'\d+',t)==re.findall(r'\d+',s)),int(bool(rec))]
def score(cases):
 obs=[]
 for k,c in cases.items():
  pair=[]
  for stage in ['raw','boost']:
   src='raw'if c['raw']==c['boost']else stage
   f=D/(src+'-out')/(k+'.md')
   pair.append(metrics(' '.join(c['truth']),f.read_text()if f.exists()else ''))
  obs.append((c,np.array(pair)))
 idx=np.random.default_rng(seed).integers(12,size=(10000,12))
 def group(rows,blank=False):
  info=dict(n=len(rows),changed=sum(c['decision']=='lift'for c,r in rows),decisions=dict(Counter(c['decision']for c,r in rows)))
  a=np.array([r for c,r in rows])
  if blank:
   info['false_pages']=a[:,:,3].sum(0).astype(int).tolist()
   return info
  for p,key in enumerate(['CER','word_F1','digits_all_exact','nonempty']):
   z=a[:,:,p];v=z.mean(0);ds=z[:,1]-z[:,0]
   by_source=np.array([ds[[c['source']==i for c,r in rows]].mean()for i in range(12)])
   info[key]=dict(raw=v[0],boost=v[1],change=ds.mean(),ci95=np.percentile(by_source[idx].mean(1),[2.5,97.5]).tolist())
  info['lower_CER']=int((a[:,1,0]<a[:,0,0]).sum())
  info['higher_CER']=int((a[:,1,0]>a[:,0,0]).sum())
  return info
 report={kind:group([(c,r)for c,r in obs if c['group']==kind])for kind in ['clean','uniform','gradient','blur','stamp']}
 report['pale']=group([(c,r)for c,r in obs if c['truth']and c['group']!='clean'])
 report['no_text']=group([(c,r)for c,r in obs if not c['truth']],True)
 report['timing_ms']=dict(mean=np.mean(load('timing.json')),p50=np.median(load('timing.json')),p95=np.percentile(load('timing.json'),95))
 for stage in ('raw','boost'):report[stage+'_ocr']=load(stage+'-timing.json')
 report['lock_sha256']=sha(D/'lock.json')
 save('summary.json',report);print(report['pale'],report['no_text'],flush=True)
if __name__=='__main__':
 cases=load('manifest.json')
 assert os.sched_getaffinity(0)=={8}and len(cases)==72
 if sys.argv[1]=='lock':
  with (D/'lock.json').open('x')as f:json.dump(fingerprint(),f,indent=2)
  print('locked',sha(D/'lock.json'),flush=True)
 else:
  assert load('lock.json')==fingerprint()
  if sys.argv[1]=='run':
   for stage in ('raw','boost'):run(stage,cases)
   assert load('lock.json')==fingerprint()
  score(cases)
