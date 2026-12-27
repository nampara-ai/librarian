"""Paired external heading evaluation. Report only group totals and intervals."""
from sources import *
from collections import Counter,defaultdict
import os,time, argparse, fitz
import numpy as np
from rapidfuzz.fuzz import ratio
from scipy.optimize import linear_sum_assignment
def read(p):return json.loads(Path(p).read_text())
def targets(group):return read(P/'native-select.json')['selected'] if group=='native' else read(P/'scan-select.json')
def inputs(group):
 meta=targets(group)
 assert len(meta)==len({e['key'] for e in meta})
 assert {f.stem for f in (P/group).glob('*.pdf')}=={e['key']for e in meta}
 return meta
def freeze(group):
 meta=inputs(group)
 prior_hash=(P/'prior-sha256.txt').read_text().strip()
 if (W/'fresh-text/prior.npz').is_file():assert sha(W/'fresh-text/prior.npz')==prior_hash
 for e in meta:assert sha(P/group/(e['key']+'.pdf'))==e['pdf_sha256']
 fixed=['evaluate.py','sources.py','native.py','scan.py','protocol.txt','native-select.json' if group=='native'else 'scan-select.json']
 record=dict(group=group,count=len(meta),files={k:sha(P/k)for k in fixed},prior=prior_hash,pdfium=sha(os.environ['PDFIUM']),fitz=fitz.__version__)
 return record
def clean(s):
 return normalize(re.sub(r'^\s*[*_]*(?:(?:\d+(?:\.\d+){0,5}|[IVXLCDM]{1,6})[.):]?\s+|[A-Z][.):]\s+)','',s))
def measure(src,md):
 pred=re.findall(r'^#{1,6}[ \t]+([^\n]+)',md,re.M)
 def filt(seq):return [clean(t)for t in seq if clean(t)]
 x=filt(src); y=filt(pred); text=normalize(md)
 m=0
 if x and y:
  flags=(np.array([[ratio(i,j)for i in x]for j in y])>=85).astype(int)
  m=int(flags[linear_sum_assignment(flags,maximize=True)].sum())
 return [1,len(x),len(y),m,int(bool(x)),int(bool(x)and bool(y)),int(not x and bool(y)),sum(i in text for i in x)]
def rates(z):
 n,a,b,m,pos,hit,false,seen=z
 safe=lambda v:np.maximum(v,1)
 return dict(f1=(2.0*m)/safe(a+b),precision=m/safe(b),recall=m/safe(a),negative_page_alarm_rate=false/safe(n-pos),positive_page_detection=hit/safe(pos),title_in_output=seen/safe(a))
def aggregate(rows):
 z=np.array(rows,dtype=np.int64).sum(axis=0)
 return dict(counts=dict(zip(['pages','references','predicted','matches','positive_pages','positive_with_any_prediction','negative_with_any_prediction','references_seen_in_text'],map(int,z))),metrics={k:float(v)for k,v in rates(z).items()})
def bootstrap(data,before,after):
 grouped=defaultdict(list)
 for i,e in enumerate(data):grouped[e['cluster']].append(i)
 def totals(a):
  x=np.array(a,np.int64)
  return np.array([x[g].sum(0)for g in grouped.values()])
 k=len(grouped)
 rng=np.random.default_rng(40261226)
 ids=rng.integers(k,size=(20000,k))
 def roll(a):return rates(totals(a)[ids].sum(axis=1).T)
 b,c=roll(before),roll(after)
 rb,rc=rates(np.array(before).sum(0)),rates(np.array(after).sum(0))
 return dict(clusters=k,metrics={j:dict(change=float(rc[j]-rb[j]),ci95=np.percentile(c[j]-b[j],[2.5,97.5]).tolist())for j in rb})
def observations(folder,meta):
 out=[];dig=hashlib.sha256()
 for i in meta:
  f=folder/'md'/(i['key']+'.md')
  md=f.read_bytes() if f.is_file() else b''
  dig.update(i['key'].encode()+hashlib.sha256(md).digest())
  out.append(measure(i['targets'],md.decode()))
 return out,dig.hexdigest()
def main():
 ap=argparse.ArgumentParser()
 ap.add_argument('group',choices=['native','searchable']);ap.add_argument('stage',choices=['freeze','baseline','candidate']);ap.add_argument('binary',type=Path,nargs='?');args=ap.parse_args()
 g=args.group; meta=inputs(g);now=freeze(g);lock=P/(g+'-lock.json')
 if args.stage=='freeze':
  with lock.open('x')as stream:json.dump(now,stream,indent=2)
  print('locked',g,sha(lock),len(meta),len({i['cluster']for i in meta}),sum(bool(i['targets']) for i in meta));return
 assert read(lock)==now
 out=P/(g+'-'+args.stage);out.mkdir()
 binary=args.binary.resolve(strict=True)
 identity=dict(binary=sha(binary),lock=sha(lock),affinity=sorted(os.sched_getaffinity(0)))
 cmd=[binary,'--library',out/'lib','parse',P/g,'-o',out/'md','--create-output','--pdfium',os.environ['PDFIUM'],'--words','--furniture','--json','--jobs','2']
 with (out/'parse.log').open('wb') as err:
  start=time.monotonic()
  run=subprocess.run(cmd,stdout=subprocess.PIPE,stderr=err)
  elapsed=time.monotonic()-start
 entries=[json.loads(t)for t in run.stdout.splitlines()]
 assert all(not i.get('ocr_pages') and not i.get('structure_pages') and not i.get('model_calls')for i in entries)
 rows,digest=observations(out,meta)
 report=dict(identity=identity,group=g,elapsed_s=elapsed,source_pdfs=len(meta),returncode=run.returncode,reported=len(entries),failures=sum('error'in i for i in entries),missing=len(meta)-len(list((out/'md').glob('*.md'))),combined_prediction_hash=digest,all=aggregate(rows))
 report['by_kind']={k:aggregate([r for e,r in zip(meta,rows)if e['kind']==k])for k in sorted({i['kind']for i in meta})}
 if args.stage=='candidate':
  prev=P/(g+'-baseline')
  baseline=read(prev/'summary.json')
  assert baseline['identity']['lock']==sha(lock)
  prior,prior_digest=observations(prev,meta)
  assert prior_digest==baseline['combined_prediction_hash']
  report['paired']=bootstrap(meta,prior,rows)
 assert freeze(g)==now and sha(binary)==identity['binary']
 (out/'summary.json').write_text(json.dumps(report,indent=2))
 print(g,args.stage,report['all'],report.get('paired',{}).get('metrics',{}).get('f1'),flush=True)
if __name__=='__main__':main()
