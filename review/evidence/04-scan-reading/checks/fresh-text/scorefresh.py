"""Private evaluation. Outputs aggregate diagnostics. No raw document material belongs in the kit."""
import argparse, subprocess,sys,os,html,re,json,unicodedata,time,statistics
from pathlib import Path
from collections import Counter,defaultdict
from rapidfuzz.fuzz import partial_ratio_alignment
import numpy as np
from screen import P,sha,references

def visible(s):
 s=re.sub(r'<!--.*?-->',' ',s,flags=re.S)
 s=re.sub(r'</?(?:h[1-6]|table|caption|th|td|tr|thead|tbody|tfoot|br|b|i|u|sub|sup|em|strong|del|s|span|div|p|mark|code|a|img)(?:\s+[^>]*)?/?>',' ',s,flags=re.I)
 s=re.sub(r'!?\[([^\]]*)\]\([^)]*\)',r'\1',s)
 return html.unescape(s)
def tokens(s):
 return re.findall(r'[^\W_]+',unicodedata.normalize('NFKC',s).casefold())
def grams(row):return list(zip(row,row[1:]))
def form(entries,md):
 lines=[tokens(' '.join(v['text']for v in item['words'])) for item in entries]
 ref=Counter(t for line in lines for t in line);obs=tokens(visible(md));pred=Counter(obs)
 true_grams=Counter(t for line in lines for t in grams(line))
 return dict(ref=ref.total(),pred=pred.total(),match=(ref&pred).total(),bigrams=true_grams.total(),bigram_matches=(true_grams&Counter(grams(obs))).total())
def locate(fragment,doc,relaxed):
 text=''.join(tokens(fragment))
 if not text:return None
 k=doc.find(text)
 if k>=0:return k
 if not relaxed or len(text)<12 or not doc:return None
 v=partial_ratio_alignment(text,doc,score_cutoff=92)
 if v is None or v.src_start!=0 or v.src_end!=len(text):return None
 return v.dest_start
def order(entries,md):
 doc=''.join(tokens(visible(md)));r=Counter()
 for e in entries:
  typ=e['type'];r[typ]+=1
  for relaxed in (False,True):
   prefix='soft_' if relaxed else 'exact_'
   if typ=='present':r[prefix+'present_hit']+=locate(e['text'],doc,relaxed)!=None
   if typ=='order':
    a,b=[locate(e[k],doc,relaxed) for k in ('before','after')]
    found=a is not None and b is not None
    r[prefix+'both']+=found
    r[prefix+'ordered']+=found and a<b
 return r
def aggregates(v):
 totals=Counter()
 for row in v:totals.update(row)
 t=totals
 if t['ref']:
  m=dict(word_precision=t['match']/max(1,t['pred']),word_recall=t['match']/t['ref'],word_f1=2*t['match']/(t['ref']+t['pred']),entity_bigram_recall=t['bigram_matches']/t['bigrams'])
  # Compute minimum word edits with unconstrained within-page order.
  m['bag_word_error']=sum(max(u['pred'],u['ref'])-u['match'] for u in v)/t['ref']
 else:
  m={}
  for p in ['exact_','soft_']:
   if t['present']:m[p+'phrase_recall']=t[p+'present_hit']/t['present']
   if t['order']:
    m[p+'order_end_to_end']=t[p+'ordered']/t['order']
    m[p+'pair_coverage']=t[p+'both']/t['order']
    if t[p+'both']:m[p+'order_conditional']=t[p+'ordered']/t[p+'both']
 return dict(counts=dict(t),metrics=m)
def paired(a,b):
 # Resample source clusters while retaining case counts per cluster for
 # the precision denominator. Compare only unconditional headline scores.
 assert list(a)==list(b)
 cluster=sorted(set(k.split('_page_')[0] for k in a))
 def extract(x):
  if 'ref' in x:return [(x['ref']+x['pred'],2*x['match']),(x['ref'],max(x['pred'],x['ref'])-x['match']),(x['bigrams'],x['bigram_matches'])]
  return [(x['order'],x['soft_ordered']),(x['order'],x['exact_ordered']),(x['present'],x['soft_present_hit']),(x['present'],x['exact_present_hit'])]
 names=['word_f1','bag_word_error','entity_bigram_recall'] if 'ref' in next(iter(a.values())) else ['soft_order_end_to_end','exact_order_end_to_end','soft_phrase_recall','exact_phrase_recall']
 def groups(d):
  packed=np.zeros((len(cluster),len(names),2))
  for k,v in d.items():packed[cluster.index(k.split('_page_')[0])]+=np.array(extract(v))
  return packed
 g,h=groups(a),groups(b);r={}
 idx=np.random.default_rng(7414).integers(0,len(g),size=(10000,len(g)))
 for j,m in enumerate(names):
  x=g[:,j];y=h[:,j]
  if x[:,0].sum()==0 or y[:,0].sum()==0:continue
  aa=x[idx].sum(axis=1);bb=y[idx].sum(axis=1)
  ok=(aa[:,0]>0)&(bb[:,0]>0)
  dist=bb[ok,1]/bb[ok,0]-aa[ok,1]/aa[ok,0]
  r[m]=dict(change=y[:,1].sum()/y[:,0].sum()-x[:,1].sum()/x[:,0].sum(),ci95=np.percentile(dist,[2.5,97.5]).tolist())
 return dict(source_clusters=len(cluster),paired_bootstrap=r)
def fingerprint():
 files=['fetch.py','screen.py','scorefresh.py','protocol.txt','manifest.json','screen.json','prior.json','old_scans.jsonl','multi_column.jsonl','funsd.zip']
 return {k:sha(P/k) for k in files}
def load(group):
 p=P/'inputs'/group
 manifest=json.loads((P/'manifest.json').read_text())[group]
 assert {f.name:sha(f) for f in p.glob('*.pdf')}==manifest
 return [Path(name).stem for name in sorted(manifest)]
def measure(out,group):
 refs=references(group)
 scorer=form if group=='forms' else order
 result={}
 for k in load(group):
  fn=out/group/'md'/(k+'.md')
  result[k]=scorer(refs[k],fn.read_text() if fn.exists() else '')
 return result
def run(tag,binary,selective,control,jobs):
 out=P/'runs'/tag;out.mkdir(exist_ok=False,parents=True)
 pdfium=Path(os.environ['PDFIUM'])
 result=dict(binary=sha(binary),pdfium=sha(pdfium),protocol_digest=sha(P/'lock.json'),selective=selective,control=control,jobs=jobs,affinity=sorted(os.sched_getaffinity(0)),groups={})
 if control:
  c=P/'runs'/control
  z=json.loads((c/'results.json').read_text())
  assert z['protocol_digest']==result['protocol_digest'] and z['pdfium']==result['pdfium']
 for g in ['forms','old_scans','multi_column']:
  names=load(g); d=out/g;d.mkdir()
  cmd=[str(binary),'--library',str(out/'lib'),'parse',str(P/'inputs'/g),'-o',str(d/'md'),'--create-output','--pdfium',str(pdfium),'--furniture','--words','--jobs',str(jobs),'--json']
  if selective:cmd.append('--ocr=selective')
  start=time.monotonic()
  with (d/'parse.log').open('wb') as log:
   proc=subprocess.run(cmd,stdout=subprocess.PIPE,stderr=log)
  seconds=time.monotonic()-start
  records=[json.loads(x) for x in proc.stdout.splitlines()]
  missing=sum(not (d/'md'/(k+'.md')).is_file() for k in names)
  r=dict(files=len(names),seconds=seconds,exitcode=proc.returncode,replies=len(records),failed=sum('error' in x for x in records),missing=missing,ocr_pages=sum(x.get('ocr_pages',0)for x in records),structure_pages=sum(x.get('structure_pages',0)for x in records))
  obs=measure(out,g)
  r.update(aggregates(list(obs.values())))
  if control:r.update(paired(measure(c,g),obs))
  result['groups'][g]=r
  assert sha(binary)==result['binary']
  print(g,json.dumps(r),flush=True)
  (out/'results.json').write_text(json.dumps(result,indent=2)+'\n')
def main():
 lock=P/'lock.json'
 if sys.argv[1:]==['--freeze']:
  for g in ['forms','old_scans','multi_column']:load(g)
  with lock.open('x') as f:json.dump(fingerprint(),f,indent=2)
  print(sha(lock))
  return
 assert fingerprint()==json.loads(lock.read_text())
 parser=argparse.ArgumentParser()
 parser.add_argument('tag')
 parser.add_argument('bin',type=Path)
 parser.add_argument('--selective',action='store_true')
 parser.add_argument('--control')
 parser.add_argument('--jobs',type=int,default=1)
 args=parser.parse_args()
 run(args.tag,args.bin.resolve(strict=True),args.selective,args.control,args.jobs)
if __name__=='__main__':main()
