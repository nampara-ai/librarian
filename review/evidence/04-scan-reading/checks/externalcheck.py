"""External checks. Compare text in Markdown headings to non-ignored English titles.
One-to-one matching at normalized edit similarity >= .85, max cardinality.
OmniDocBench table scoring uses the same TEDS implementation as our DP test.
This subset and these diagnostics do not produce an official OmniDocBench score.
"""
import os,re,json,sys,subprocess,statistics,unicodedata,hashlib
from pathlib import Path
from collections import Counter
from rapidfuzz.fuzz import ratio
import numpy as np
from scipy.optimize import linear_sum_assignment
from bs4 import BeautifulSoup
from concurrent.futures import ProcessPoolExecutor
w=Path.cwd()
sys.path.insert(0,str(w/'librarian/tools/bench'))
import score
normalize=lambda s:''.join(t for t in unicodedata.normalize('NFKC',s).casefold() if t.isalnum())
def metrics(truth,pred):
 def pick(c):return [t for a in c if (t:=normalize(a))]
 a,b=pick(truth),pick(pred)
 n=0
 if a and b:
  valid=(np.array([[ratio(x,y)for x in b]for y in a])>=85).astype(int)
  n=int(valid[linear_sum_assignment(valid,maximize=True)].sum())
 return np.array([len(a),len(b),n])
def pr(arr):
 a,b,t=map(int,sum(arr))
 return dict(reference=a,predicted=b,matches=t,precision=t/max(1,b),recall=t/max(1,a),f1=2*t/max(1,a+b))
def one(item):
 e,md=item; hits=[i for i in e['layout_dets'] if not i.get('ignore')]
 a=[i['text']for i in hits if i['category_type']=='title' and i.get('text')];b=re.findall(r'^#{1,6}\s+([^\n]+)',md,re.M)
 gt='\n'.join(i['html']for i in hits if i['category_type']=='table' and i.get('html'))
 return metrics(a,b),score.tables(gt,md)[0] if gt else None
def test(z,path,args):
 base=w/'exams'/z;src=w/path; result=base/'md'
 if not (base/'run.json').is_file():
  base.mkdir(exist_ok=True,parents=True)
  cmd=[str(w/args[0]),'--library',str(base/'lib'),'parse',str(src),'-o',str(result),'--create-output','--pdfium',os.environ['PDFIUM'],'--furniture','--words','--json',*args[1:]]
  with (base/'run.json').open('w') as f:subprocess.run(cmd,stdout=f,check=path.startswith("omni"))
 pdf=sorted(src.glob('*.pdf')); md={p.stem:p.read_text() for p in result.glob('*.md')}
 failures=[json.loads(t) for t in (base/'run.json').read_text().splitlines() if 'error' in json.loads(t)]
 for f in failures:
  assert 'password-protected' in f['error']
  md[Path(f['source']).stem]=''
 assert set(md)=={p.stem for p in pdf}
 if path.startswith('omni'):
  e=json.load(open('omni/ground.json')); assert len(md)==len(e)==48
  with ProcessPoolExecutor(2) as pool:
   rows=list(pool.map(one,[(t,md[Path(t['page_info']['image_path']).stem])for t in e]))
  vals=[x for _,x in rows if x is not None]
  r=dict(n=len(rows),title=pr([t for t,_ in rows]),tables=len(vals),table_teds=statistics.mean(vals))
 else:
  a=json.load(open('extra-tab/truth.json')); arr=[]
  for i,rows in a.items():
   extracted=BeautifulSoup(score.tables_to_html(md[i]),'html.parser').find_all(['th','td'])
   expected=Counter(filter(None,(normalize(s) for row in rows for s in row)))
   found=Counter(filter(None,(normalize(t.get_text())for t in extracted)))
   arr.append(np.array([expected.total(),found.total(),(found&expected).total()]))
  r=dict(n=len(md),locked=len(failures),with_csv=len(a),tabula_exact_cell=pr(arr))
 (base/'stats.json').write_text(json.dumps(r,indent=2));print(z,r,flush=True)
if __name__=='__main__':
 for kind in ('extra-tab/native','omni/searchable','omni/bare'):
  test(sys.argv[1]+'-'+kind.split('/')[1],kind,sys.argv[2:])
