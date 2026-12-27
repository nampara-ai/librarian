"""Source and duplicate screen for external diagnostics. Saves aggregate comparisons."""
from pathlib import Path
import re, hashlib, json, zipfile, sys, unicodedata, fitz
from collections import Counter,defaultdict
import numpy as np
from fetch import sha
fitz.TOOLS.mupdf_display_errors(False)
fitz.TOOLS.mupdf_display_warnings(False)
P=Path(__file__).resolve().parent
W=P.parent

def fingerprints(f):
 out=[]
 with fitz.open(f) as d:
  assert not d.needs_pass
  for p in d:
   pix=p.get_pixmap(matrix=fitz.Matrix(64/p.rect.width,64/p.rect.height),colorspace=fitz.csGRAY)
   a=np.frombuffer(pix.samples,dtype=np.uint8).reshape(pix.height,pix.width)
   a=a[:64,:64].reshape(4096).astype(np.float32)
   a-=a.mean()
   out.append(a/max(1.,np.linalg.norm(a)))
 return out

def prior():
 fingerprints0=[];digests=set(); summary={}
 for base in ['pbdata/docs','od/pdfs','omni/bare','extra-tab/native']:
  count=0; unreadable=0
  for f in sorted((W/base).rglob('*.pdf')):
   digests.add(sha(f))
   try:code=fingerprints(f)
   except Exception:
    unreadable+=1;continue
   fingerprints0.extend(code)
   count+=len(code)
  summary[base]=dict(pages=count,unreadable=unreadable)
 for base in ['sweep','external-tabula','native-eval/set','typecheck/input','typecheck2/input','omni/searchable']:
  for f in sorted((W/base).rglob('*.pdf')):digests.add(sha(f))
 summary.update(prior_hashes=len(digests))
 np.savez(P/'prior.npz',codes=np.array(fingerprints0),digests=sorted(digests))
 (P/'prior.json').write_text(json.dumps(summary,indent=2)+'\n')
 print(summary)

def funsd():
 z=zipfile.ZipFile(P/'funsd.zip')
 (P/'source/forms').mkdir(exist_ok=True)
 for k in sorted(z.namelist()):
  if k.startswith('dataset/testing_data/images/') and k.endswith('.png'):
   b=z.read(k);pic=fitz.Pixmap(b)
   with fitz.open() as pdf:
    p=pdf.new_page(width=pic.width*.72,height=pic.height*.72)
    p.insert_image(p.rect,stream=b)
    body=pdf.tobytes(garbage=4,deflate=True,no_new_id=True)
   (P/'source/forms'/(Path(k).stem+'.pdf')).write_bytes(body)

def references(group):
 r=defaultdict(list)
 if group=='forms':
  z=zipfile.ZipFile(P/'funsd.zip')
  for k in sorted(z.namelist()):
   if k.startswith('dataset/testing_data/annotations/') and k.endswith('.json'):
    r[Path(k).stem]=json.loads(z.read(k))['form']
  assert len(r)==50
 else:
  for row in (P/(group+'.jsonl')).read_text().splitlines():
   e=json.loads(row)
   if e.get('checked')=='verified' and e['type'] in {'present','order'}:r[Path(e['pdf']).stem].append(e)
 return r

def prepare():
 f0=np.load(P/'prior.npz')
 a=f0['codes'];known=set(f0['digests']);summary={};manifest={}; testseen=[]
 for group in ['forms','old_scans','multi_column']:
  refs=references(group);picked={};counts=Counter();maxsim=[]
  target=P/'inputs'/group;target.mkdir(exist_ok=False,parents=True)
  for f in sorted((P/'source'/group).glob('*.pdf')):
   counts['fetched']+=1
   if f.stem not in refs:counts['no_ref']+=1;continue
   sha0=sha(f)
   if sha0 in known:counts['shared_sha']+=1; continue
   code,=fingerprints(f)
   if np.linalg.norm(code)<.9:counts['blank']+=1;continue
   sim=float(max(a@code))
   if sim>=.95:counts['near_prior']+=1;continue
   if testseen and max(float(v@code) for v in testseen)>=.95:counts['near_current']+=1;continue
   maxsim.append(sim)
   known.add(sha0);testseen.append(code)
   (target/f.name).hardlink_to(f)
   with fitz.open(f)as d:
    if not d[0].get_text().strip():counts['no_text_layer']+=1
   counts['used']+=1
   counts['annotation_items']+=len(refs[f.stem])
   picked[f.name]=sha0
  summary[group]=dict(counts,max_prior_image_similarity=max(maxsim))
  manifest[group]=picked
 print(summary)
 (P/'screen.json').write_text(json.dumps(summary,indent=2)+'\n')
 (P/'manifest.json').write_text(json.dumps(manifest,indent=2)+'\n')
if __name__=='__main__':
 if sys.argv[1]=='prior':prior();funsd()
 if sys.argv[1]=='prepare':prepare()
