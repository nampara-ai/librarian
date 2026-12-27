"""Score fixed documents. Never emit document or case-level results."""
from scan import *
from scipy.optimize import linear_sum_assignment
from rapidfuzz.fuzz import ratio
from collections import defaultdict
from pathlib import Path
import html,time
def read(p):return json.loads(Path(p).read_bytes())
def main_data(g):return read(P/(g+'.json'))['sources']
def clean(s):
 return normalized(re.sub(r'^\s*[*_]*(?:(?:\d+(?:\.\d+){0,5}|[IVXLCDM]{1,6})[.):]?\s+|[A-Z][.):]\s+)','',s))
def md_spans(md):
 bold=re.findall(r'(?<![\\*])\*\*(.+?)\*\*',md)
 ital=re.findall(r'(?<![\\*])\*(?![ *])(.+?)(?<![\\*])\*(?!\*)',md)
 bold.extend(re.findall(r'<(?:strong|b)>(.*?)</(?:strong|b)>',md))
 ital.extend(re.findall(r'<(?:em|i)>(.*?)</(?:em|i)>',md))
 heads=re.findall(r'^#{1,6}[ \t]+([^\n]+)',md,re.M)
 plain=normalized(md)
 return [normalized(s)for s in bold+heads],[normalized(s)for s in ital],plain
def measure(item,md):
 pred=re.findall(r'^#{1,6}[ \t]+([^\n]+)',md,re.M)
 filt=lambda seq:[clean(t)for t in seq if clean(t)]
 x=filt(item['targets']);y=filt(pred)
 b,i,txt=md_spans(html.unescape(md))
 m=0
 if x and y:
  flags=(np.array([[ratio(s,t)for t in x]for s in y])>=85).astype(int)
  m=int(flags[linear_sum_assignment(flags,maximize=True)].sum())
 obs=[1,len(x),len(y),m,int(bool(x)),int(bool(x)and bool(y)),int(not x and bool(y)),sum(r in txt for r in x)]
 if 'style'in item:
  for style in ['bold','italic','plain']:
   marked=b if style=='bold' else i if style=='italic' else b+i
   spans=item['style'][style]
   obs.extend([len(spans),sum(s in txt for s in spans),sum(any(s in t for t in marked)for s in spans)])
 return obs
def rates(z):
 n,a,b,m,pos,hit,false,seen=z[:8]
 div=lambda a,b:a/np.maximum(b,1)
 rates=dict(f1=div(2.*m,a+b),precision=div(m,b),recall=div(m,a),negative_page_alarm_rate=div(false,n-pos),positive_page_detection=div(hit,pos),title_in_output=div(seen,a))
 if len(z)>8:
  for j,k in enumerate(['bold','italic','plain']):
   total,found,marked=z[(8+3*j):(11+3*j)]
   rates[k+'_visibility']=div(found,total)
   rates[k+'_marked_rate']=div(marked,total)
 return rates
def totals(rows):
 z=np.array(rows,np.int64).sum(0)
 labels=['pages','references','predicted','matches','positive_pages','positive_with_any_prediction','negative_with_any_prediction','references_seen_in_text']+[f'{k}_{v}'for k in ('bold','italic','plain')for v in ('targets','visible','marked')]
 return dict(counts=dict(zip(labels,map(int,z))),metrics={k:float(v)for k,v in rates(z).items()})
def paired(meta,left,right):
 grouped=defaultdict(list)
 for i,e in enumerate(meta):grouped[e['cluster']].append(i)
 def count(a):
  x=np.array(a,np.int64)
  return np.array([x[g].sum(0)for g in grouped.values()])
 k=len(grouped);rng=np.random.default_rng(5122626)
 draws=rng.integers(k,size=(20000,k))
 # Cluster weights give the same paired regrouping while limiting peak memory.
 weights=np.array([np.bincount(row,minlength=k) for row in draws],np.int64)
 before,after=[rates((weights@count(x)).T)for x in (left,right)]
 a,b=[rates(np.array(x).sum(0))for x in (left,right)]
 return dict(clusters=k,metrics={j:dict(change=float(b[j]-a[j]),ci95=np.percentile(after[j]-before[j],[2.5,97.5]).tolist())for j in a})
def observe(meta,d):
 digest=hashlib.sha256();rows=[]
 for x in meta:
  path=d/'md'/(x['key']+'.md')
  raw=path.read_bytes()if path.is_file()else b''
  digest.update(x['key'].encode()+hashlib.sha256(raw).digest())
  rows.append(measure(x,raw.decode()))
 return rows,digest.hexdigest()
def lock(g):
 meta=main_data(g)
 assert len(meta)==len(set(x['key']for x in meta))>0
 assert {p.stem:sha(p)for p in (P/g).glob('*.pdf')}=={x['key']:x['pdf_sha256']for x in meta}
 engines=W/'optical-lab'/'engines'
 return dict(files={s:sha(P/s)for s in ['scan.py','native.py','score.py','protocol.txt',g+'.json']},pdfium=sha(os.environ['PDFIUM']),fitz=fitz.__version__,engines={str(f.relative_to(engines)):sha(f)for f in sorted(engines.rglob('*'))if f.is_file()})
def run(group,stage,binary=None):
 meta=main_data(group);identity=lock(group);locked=P/(group+'-lock.json')
 if stage=='freeze':
  with locked.open('x')as f:json.dump(identity,f,indent=2)
  print(group,'locked',sha(locked),len(meta),'pages',flush=True)
  return
 assert read(locked)==identity
 assert stage in ('baseline','candidate')
 out=P/(group+'-'+stage);out.mkdir()
 binary=Path(binary).resolve(strict=True);code=sha(binary)
 cmd=[binary,'--library',W/'optical-lab','parse',P/group,'-o',out/'md','--create-output','--pdfium',os.environ['PDFIUM'],'--words','--furniture','--json','--jobs','2','--ocr=selective']
 start=time.monotonic()
 with (out/'stderr.log').open('wb')as f:
  res=subprocess.run(cmd,env={**os.environ,'PATH':str(W/'missing-ts')},stdout=subprocess.PIPE,stderr=f)
 elapsed=time.monotonic()-start
 entries=[json.loads(row)for row in res.stdout.splitlines()]
 assert all(not e.get('structure_pages')and not e.get('model_calls')for e in entries)
 obs,digest=observe(meta,out)
 report=dict(binary=code,lock=sha(locked),output_digest=digest,elapsed_s=elapsed,affinity=sorted(os.sched_getaffinity(0)),reported=len(entries),missing=len(meta)-len(list((out/'md').glob('*.md'))),failed=sum('error'in e for e in entries),ocr=sum(e.get('ocr_pages',0)for e in entries),rc=res.returncode,all=totals(obs))
 bykind={k:totals([r for e,r in zip(meta,obs)if e['kind']==k])for k in set(e['kind']for e in meta)if sum(e['kind']==k for e in meta)>=5}
 report['groups_min5']=bykind
 if stage=='candidate':
  prev=P/(group+'-baseline');b=read(prev/'summary.json')
  before,h=observe(meta,prev)
  assert h==b['output_digest'] and b['lock']==report['lock']
  report['paired']=paired(meta,before,obs)
 assert identity==lock(group) and code==sha(binary)
 (out/'summary.json').write_text(json.dumps(report,indent=2,sort_keys=True))
 print(group,stage,report['all'],report.get('paired',{}).get('metrics',{}).get('f1'),flush=True)
if __name__=='__main__':run(*sys.argv[1:])
