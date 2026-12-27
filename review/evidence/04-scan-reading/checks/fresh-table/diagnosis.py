"""Aggregate emitted structures only. No labels, Markdown, or scorer reads."""
from pathlib import Path
import sys,statistics,json,collections
where=Path(sys.argv[1]) if len(sys.argv)>1 else Path(__file__).resolve().parent/'ppfinal/fresh-table/candidate'
modes=['bare-selective','searchable-fast','searchable-selective']
def bands(words):
 # Approximate the first stage of core layout text::lines_from applied
 # page-wide. Final layout can partition, fold and merge these bands.
 def base(w):
  return w['baseline'] if w['baseline']>0 else w['bbox']['y']+w['bbox']['h']
 result=[]
 for w in sorted(words,key=base):
  y=base(w);sz=w['size'] if w['size']>=1 else max(1,w['bbox']['h'])
  if result and y-result[-1][0]<=0.22*max(sz,result[-1][1],1):
   mean,largest,n=result[-1]
   result[-1]=[(mean*n+y)/(n+1),max(largest,sz),n+1]
  else:result.append([y,sz,1])
 return len(result)
def file_metadata(f):
 obj=json.loads(f.read_bytes());pg,=obj['pages'];ws=[w for w in pg['words']if 'excluded'not in w]
 roles=obj['summary']['roles'];ev={e['evidence'] for e in obj['document']['elements']if e['role']=='table'}
 return dict(table='table'in roles,any_rules=bool(pg['rules']),ruling_evidence='ruling'in ev,layout_evidence='layout'in ev,
             paragraph='paragraph'in roles,footnote='footnote'in roles,heading='heading'in roles,
             words=len(ws),digits=sum(any(c.isdigit()for c in w['text'])for w in ws),lines=len(set(w['line']for w in ws)),
             page_wide_baseline_bands_proxy=bands(ws),singleton_line_ids=sum(n==1 for n in collections.Counter(w["line"] for w in ws).values()),ocr=bool(obj['summary']['ocr_pages']))
def aggregate(rr):
 out=dict(pages=len(rr))
 if rr:
  for key,val in rr[0].items():
   if isinstance(val,bool):out[key]=sum(r[key] for r in rr)
   else:out[key]=dict(sum=sum(r[key]for r in rr),median=statistics.median(r[key]for r in rr))
 return out
runs={m:{s.name:file_metadata(s)for s in (where/m).glob('*.layout.json')}for m in modes}
ids=set(runs[modes[0]])
assert len(ids)==64 and all(set(rs)==ids for rs in runs.values())
out={'scope':'Aggregate emitted layout fields. No external scoring. Matched source crops across modes. Word counts include active slots. Lines are distinct source line IDs. Baseline band counts approximate the first step of lines_from before column partition and folding. Digit-bearing counts describe presence, not correctness.', 'full':{},'paired':{}}
for k,rs in runs.items():
 out['full'][k]={g:aggregate([v for v in rs.values() if check is None or v['table']==check])for g,check in [('all',None),('misses',False),('found',True)]}
for comp in modes[1:]:
 a,b=runs[modes[0]],runs[comp]; groups={}
 for tag,left,right in [('both',True,True),('bare_only',True,False),('searchable_only',False,True),('neither',False,False)]:
  selected=[i for i in ids if a[i]['table']==left and b[i]['table']==right]
  groups[tag]=dict(bare=aggregate([a[i] for i in selected]),other=aggregate([b[i] for i in selected]),
                   bare_at_least_as_many_words=sum(a[i]['words']>=b[i]['words'] for i in selected),
                   bare_at_least_as_many_digit_words=sum(a[i]['digits']>=b[i]['digits'] for i in selected))
 out['paired'][comp]=groups
print(json.dumps(out,indent=2))
