import sys,os,time,hashlib,json,subprocess,collections
from pathlib import Path
P=Path(__file__).resolve().parent
def hashfile(p):return hashlib.sha256(Path(p).read_bytes()).hexdigest()
def rates(c):
 tp,fp,fn,tn=[c[k] for k in ('tp','fp','fn','tn')]
 return dict(tp=tp,fp=fp,fn=fn,tn=tn,precision=tp/(tp+fp) if tp+fp else None,recall=tp/(tp+fn) if tp+fn else None,f1=2*tp/max(1,2*tp+fp+fn),total_positive=c['total_positive'],all_eligible_recall=tp/max(1,c['total_positive']),all_control_tokens=c['control'],false_positives_on_controls=c['fp_control'],all_negative_baseline_f1=0 if tp+fn else None)
def report():
 truth=json.loads((P/'truth.json').read_text())
 ctr=collections.Counter()
 styles=['bold','italic']
 results={s:collections.Counter()for s in styles}
 for name,e in truth.items():
  ctr['pages']+=1
  ctr['tokens']+=len(e['words'])
  ref=e['words']
  neutral=not any(any(t[s]for s in styles) for t in ref)
  ctr['control_pages']+=int(neutral)
  for s in styles:
   results[s]['total_positive']+=sum(int(t[s])for t in ref)
   ctr[s+'_pages']+=int(any(t[s]for t in ref))
  path=P/'md'/(name+'.layout.json')
  if not path.exists():
   ctr['missing_pages']+=1;continue
  r=json.loads(path.read_text());pred=r['pages'][0]['words'];fonts=r['fonts'];index=collections.defaultdict(list)
  ctr['parsed_pages']+=1
  for j,w in enumerate(pred):
   if w.get('excluded') is None and w.get('hidden',False):index[w['text']].append(j)
  candidates={}
  for i,t in enumerate(ref):
   options=[]
   for j in index[t['token']]:
    w=pred[j];b=w['bbox'];sz=t['size']
    # Native words often start one sidebearing inside the PDF text origin.
    # Use center x, physical width and baseline to guard alignment.
    if abs(b['x']+.5*b['w']-t['x']-.5*t['w'])>.35*sz:continue
    if abs(b['w']-t['w'])>.6*sz:continue
    if abs(w['baseline']-t['y'])>.35*sz:continue
    options.append(j)
   candidates[i]=options
  references=collections.Counter(j for v in candidates.values() for j in v)
  ctr['pages_with_inferred_style']+=int(any('ink_font' in w for w in pred))
  for i,t in enumerate(ref):
   choices=candidates[i]
   if len(choices)!=1 or references[choices[0]]!=1:
    ctr['unmatched' if not choices else 'ambiguous']+=1;continue
   w=pred[choices[0]];ctr['matched']+=1;src=fonts[w['font']]
   assert not src['bold'] and not src['italic']
   for style in styles:
    positive='ink_font' in w and fonts[w['ink_font']][style]
    label=('tp' if t[style] else 'fp') if positive else ('fn' if t[style] else 'tn')
    results[style][label]+=1
    if neutral:
     results[style]['control']+=1;results[style]['fp_control']+=int(positive)
 out=dict(counts=dict(ctr),coverage=ctr['matched']/ctr['tokens'],style={s:rates(c)for s,c in results.items()},sources=dict(collections.Counter(e['path'].split('/')[0] for e in truth.values())),hashes=json.loads((P/'frozen.json').read_text()),caveat='Oversampled marked text, native font metadata as proxy, clean searchable overlays, previously stress-tested source collections. This diagnostic tests style inference alone.')
 (P/'results.json').write_text(json.dumps(out,indent=2)+'\n')
 print(json.dumps(out,indent=2))
if __name__=='__main__':
 binary=Path(sys.argv[1]).resolve()
 assert os.sched_getaffinity(0)=={8}
 markers={p:hashfile(P/p) for p in ['design.txt','make.py','report.py','truth.json']}
 markers.update(binary=hashfile(binary),pdfium=hashfile(os.environ['PDFIUM']))
 with (P/'frozen.json').open('x') as f:json.dump(markers,f)
 args=[str(binary),'--library',str(P/'lib'),'parse',str(P/'input'),'--pdfium',os.environ['PDFIUM'],'--words','--furniture','--jobs','1','-o',str(P/'md'),'--create-output']
 with (P/'cli.log').open('w') as f:subprocess.run(args,stdout=f,stderr=f,check=False)
 report()
