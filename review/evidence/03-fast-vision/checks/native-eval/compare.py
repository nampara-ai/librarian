import collections,hashlib,math,json,os,random,statistics,subprocess,sys
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
P=Path(__file__).resolve().parent
WORK=P.parent
sys.path[:0]=[str(WORK/'pbeval'),str(WORK/'librarian/tools/bench')]
import score
from parse_bench.test_cases.loader import load_test_cases
GROUP='grits_trm_composite'
KEYS=[GROUP,'grits_con','table_record_match']
def sha(path):
 with open(path,'rb') as f:return hashlib.file_digest(f,'sha256').hexdigest()
def frozen():
 files=['generate.py','compare.py','run.sh','manifest.json','set/table.jsonl','PROTOCOL.md','../pbeval/score.py','../librarian/tools/bench/parsebench.py','../omni/labels.json','../omni/ground.json']
 return {n:sha(P/n) for n in files}
def corpus():
 data=json.loads((P/'manifest.json').read_text())
 targets={z['name']:z for z in data}
 docs=P/'set/docs/table'
 assert len(targets)==len(data)==len(list(docs.glob('*.pdf')))==177
 for k,v in targets.items():assert sha(docs/(k+'.pdf'))==v['pdf_sha']
 assert not set(x['image'] for x in data)&{x['page_info']['image_path'] for x in json.loads((P.parent/'omni/ground.json').read_text())}
 tcs={tc.test_id.split('/')[-1]:tc for tc in load_test_cases(P/'set')}
 assert set(tcs)==set(targets)
 return targets,tcs
def measure(work):
 p,tc,md=work
 if not md.strip():return p.stem,dict.fromkeys(KEYS,0.)
 name,metrics,_=score.measure((tc,p,md,False))
 vals={k:metrics[k] for k in KEYS}
 assert all(math.isfinite(z) and 0<=z<=1.00000001 for z in vals.values())
 return name,vals
def score_run(job,targets,tcs):
 inputs=[];missing=0;empty=0
 for k,tc in tcs.items():
  dest=job/'md'/(k+'.md')
  if not dest.exists():missing+=1
  md=dest.read_text() if dest.exists() else ''
  empty+=not bool(md.strip())
  inputs.append((Path('docs/table')/(k+'.pdf'),tc,md))
 with ProcessPoolExecutor(max_workers=2) as pool:res=dict(pool.map(measure,inputs,chunksize=1))
 assert set(res)==set(targets)
 return res,{'missing':missing,'empty_including_missing':empty}
def aggregate(targets,a,b):
 def summarize(keys):
  def pair(k):
   left=statistics.fmean(a[name][k] for name in keys)
   right=statistics.fmean(b[name][k] for name in keys)
   return {'baseline':left,'candidate':right,'change':right-left}
  changes=[b[name][GROUP]-a[name][GROUP] for name in keys]
  up=sum(d>1e-9 for d in changes);down=sum(d< -1e-9 for d in changes)
  return {'count':len(keys),**{k:pair(k) for k in KEYS},'better':up,'tie':len(keys)-up-down,'worse':down}
 report={'all':summarize(list(targets))}
 for prop in ['style','kind']:
  report[prop]={v:summarize([name for name,z in targets.items() if z[prop]==v]) for v in sorted(set(z[prop] for z in targets.values()))}
 docs=collections.defaultdict(list)
 for name,z in targets.items():docs[z['image']].append(b[name][GROUP]-a[name][GROUP])
 clusters=[(sum(v),len(v)) for v in docs.values()]
 gen=random.Random(9811);boot=[]
 for _ in range(10000):
  sample=gen.choices(clusters,k=len(clusters))
  boot.append(sum(x for x,n in sample)/sum(n for x,n in sample))
 boot.sort();report['source_images']=len(docs);report['cluster_bootstrap_95']=[boot[250],boot[9749]]
 return report
def main():
 if sys.argv[1:]==['--verify']:
  corpus(); assert json.loads((P/'freeze.json').read_text())==frozen()
  print('Verified challenge, scoring code, adapter and input hashes. No parser invocation.');return
 if len(sys.argv)!=3:raise SystemExit('usage: bash native-eval/run.sh ./current-opt ./final-opt')
 bins=[Path(arg).resolve(strict=True) for arg in sys.argv[1:]]
 pdfium=Path(os.environ['PDFIUM']).resolve(strict=True)
 assert json.loads((P/'freeze.json').read_text())==frozen()
 targets,cases=corpus()
 out=P/'comparison'
 out.mkdir(exist_ok=False)
 hashes=dict(baseline=sha(bins[0]),candidate=sha(bins[1]),pdfium=sha(pdfium),freeze=sha(P/'freeze.json'))
 (out/'hashes.json').write_text(json.dumps(hashes,indent=2))
 for tag,binary in zip(['baseline','candidate'],bins):
  print('Parsing',tag,flush=True)
  job=out/tag;job.mkdir()
  with (job/'parse.log').open('w') as log:
   process=subprocess.run([binary,'--library',job/'workspace','parse',P/'set/docs/table','-o',job/'md','--create-output','--furniture','--pdfium',pdfium,'--jobs','2'],stdout=log,stderr=subprocess.STDOUT)
  if process.returncode and not any((job/'md').glob('*.md')):raise RuntimeError('parser failed, see '+str(job/'parse.log'))
  assert sha(binary)==hashes[tag]
 assert all(sha(P/'set/docs/table'/(k+'.pdf'))==v['pdf_sha'] for k,v in targets.items())
 print('Evaluating both runs',flush=True)
 a,count_a=score_run(out/'baseline',targets,cases);b,count_b=score_run(out/'candidate',targets,cases)
 report=aggregate(targets,a,b);report['coverage']={'baseline':count_a,'candidate':count_b}
 (out/'per_table.json').write_text(json.dumps({'baseline':a,'candidate':b}))
 (out/'summary.json').write_text(json.dumps(report,indent=2))
 print(json.dumps({k:report[k] for k in ['all','cluster_bootstrap_95','coverage']},indent=2))
if __name__=='__main__':main()
