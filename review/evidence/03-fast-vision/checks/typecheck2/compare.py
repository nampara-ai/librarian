from pathlib import Path
from collections import Counter,defaultdict
import os,sys,json,hashlib,subprocess
P=Path(__file__).resolve().parent
def sha(p):return hashlib.sha256(Path(p).read_bytes()).hexdigest()
def read(p):return json.loads(p.read_text())
def scores(c):
 tp,fp,fn,tn=(c[x]for x in ('tp','fp','fn','tn'))
 div=lambda a,b:a/b if b else None
 return dict(tp=tp,fp=fp,fn=fn,tn=tn,precision=div(tp,tp+fp),recall=div(tp,tp+fn),f1=div(2*tp,2*tp+fp+fn),all_positive_recall=div(tp,c['positives']),false_positive_rate=div(fp,tn+fp))
def paired(ref,pg):
 index=defaultdict(list)
 for j,w in enumerate(pg):
  if w.get('excluded') is None and w.get('hidden',False):index[w['text']].append(j)
 cand={}
 for i,t in enumerate(ref):
  options=[]
  for j in index[t['token']]:
   w=pg[j];b=w['bbox'];sz=t['size']
   if abs(b['x']+.5*b['w']-t['x']-.5*t['w'])>.35*sz:continue
   if abs(b['w']-t['w'])>.6*sz:continue
   if abs(w['baseline']-t['y'])>.35*sz:continue
   options.append(j)
  cand[i]=options
 reverse=Counter(j for opt in cand.values()for j in opt)
 return {i:pg[v[0]] for i,v in cand.items()if len(v)==1 and reverse[v[0]]==1}
def evaluate(which,binary,flags,entries,truth):
 dest=P/which;dest.mkdir()
 cmd=[str(binary),'--library',str(dest/'library'),'parse',str(P/'input'),'--pdfium',os.environ['PDFIUM'],'--words','--furniture','--jobs','1','-o',str(dest/'md'),'--create-output',*flags]
 with (dest/'cli.log').open('w')as stream:subprocess.run(cmd,stdout=stream,stderr=stream,check=True)
 assert len(list((dest/'md').glob('*.layout.json')))==len(entries)
 agg=defaultdict(lambda:dict(coverage=Counter(),bold=Counter(),italic=Counter()))
 for key,row in entries.items():
  rep=read(dest/'md'/(key+'.layout.json'));assert len(rep['pages'])==1
  ref=truth[key];pg=rep['pages'][0]['words'];faces=rep['fonts'];matched=paired(ref,pg)
  for group in ['all',row['condition'],str(row['dpi']),row['family']]:
   ctr=agg[group]
   ctr['coverage'].update(dict(pages=1,tokens=len(ref),matched=len(matched)))
   for style in ('bold','italic'):
    ctr[style]['positives']+=sum(t[style]for t in ref)
    for i,w in matched.items():
     assert not faces[w['font']][style]
     pred='ink_font' in w and w['ink_font'] is not None and faces[w['ink_font']][style]
     label=ref[i][style]
     ctr[style][('tp' if label else 'fp') if pred else ('fn' if label else 'tn')]+=1
 return dict(binary=sha(binary),options=flags,groups={key:dict(coverage=dict(c['coverage']),bold=scores(c['bold']),italic=scores(c['italic']))for key,c in agg.items()})
def main():
 manifest=read(P/'manifest.json');records=manifest['files'];truth=read(P/'truth.json')
 assert sha(P/'truth.json')==manifest['truth']
 assert set(records)==set(truth) and len(records)==72
 assert len(list((P/'input').glob('*.pdf')))==72
 blocked={x['sha256']for x in read(P/'excluded.json')};assert len(blocked)==60
 for k,r in records.items():
  assert len(truth[k])==r['words'] and sha(P/'input'/(k+'.pdf'))==r['sha256']
  assert r['sha256'] not in blocked
  blocked.add(r['sha256'])
 lock={f:sha(P/f)for f in ('compare.py','generate.py','design.txt','manifest.json','excluded.json')}
 if sys.argv[1:]==['--lock']:
  with (P/'lock.json').open('x')as f:json.dump(lock,f,indent=2)
  print('locked',sha(P/'lock.json'));return
 assert lock==read(P/'lock.json')
 if sys.argv[1:]==['--verify']:
  print('verified',sha(P/'lock.json'));return
 assert len(sys.argv)>=3 and len(os.sched_getaffinity(0))==1
 ref,trial=map(lambda x:Path(x).resolve(),sys.argv[1:3]);opts=sys.argv[3:]
 if opts and opts[0]=='--':opts=opts[1:]
 summary=dict(lock_sha256=sha(P/'lock.json'),baseline_hash=sha(ref),candidate_hash=sha(trial),candidate_flags=opts,pdfium=sha(os.environ['PDFIUM']))
 with (P/'run-lock.json').open('x')as f:json.dump(summary,f,indent=2)
 for name,app,flags in [('baseline',ref,[]),('candidate',trial,opts)]:
  summary[name]=evaluate(name,app,flags,records,truth)
  print(name,json.dumps({k:summary[name]['groups'][k]for k in ('all','plain')}),flush=True)
  (P/(name+'.json')).write_text(json.dumps(summary[name],indent=2)+'\n')
 (P/'results.json').write_text(json.dumps(summary,indent=2)+'\n')
if __name__=='__main__':main()
