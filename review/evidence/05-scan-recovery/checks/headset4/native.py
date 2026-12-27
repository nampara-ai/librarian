"""Build blind native benchmark with independently authored bookmark labels."""
from sources import *
from collections import defaultdict, Counter
import time, fitz, os
import numpy as np
fitz.TOOLS.mupdf_display_warnings(False)
fitz.TOOLS.mupdf_display_errors(False)
def rank(x):return hashlib.sha256(('headings-v1:'+x).encode()).hexdigest()
def screen(page):
 pix=page.get_pixmap(matrix=fitz.Matrix(64/page.rect.width,64/page.rect.height),colorspace=fitz.csGRAY)
 a=np.frombuffer(pix.samples,dtype=np.uint8).reshape(pix.height,pix.width)[:64,:64].reshape(4096).astype(np.float32)
 a-=a.mean(); return a/max(1.,np.linalg.norm(a))
def check(a,seen,sig):
 if np.linalg.norm(sig)<.9 or float(max(a@sig))>=.93:return False
 if any(float(np.dot(v,sig))>=.93 for v in seen):return False
 seen.append(sig);return True
def sources():
 for n in range(85):
  ym=2401+n%12 if n%24<12 else 2501+n%12
  num=1+int(rank('doc'+str(n))[:10],16)%10999
  yield '{:04d}.{:05d}v1'.format(ym,num)
def one(doc,fn,seen,a):
 pdf=fitz.open(fn)
 if pdf.needs_pass or not 5<=len(pdf)<=80:return []
 toc=pdf.get_toc()
 if len(toc)<5:return []
 pages={};text={}
 for depth,name,p in toc:
  if p<1 or p>len(pdf):continue
  if p not in text:text[p]=normalize(pdf[p-1].get_text())
  t=normalize(name)
  found=len(t)>=5 and t in text[p]
  pages.setdefault(p,[]).append((found,name))
 if sum(match for arr in pages.values()for match,_ in arr)<.75*len(toc):return []
 pos=[];neg=[]
 for p in range(2,max(pages)) if pages else []:
  if p not in text:text[p]=normalize(pdf[p-1].get_text())
  if len(text[p])<450:continue
  if p in pages:
   if all(found for found,_ in pages[p]):pos.append(p)
  else:neg.append(p)
 if not pos:return []
 selected=[]
 for candidates,limit in [(pos,3),(neg,1)]:
  for p in sorted(candidates,key=lambda j: rank(f'{doc}:{j}')):
   if not limit:break
   if not selected and candidates is neg:break
   body=fitz.open()
   body.insert_pdf(pdf,from_page=p-1,to_page=p-1,links=False,annots=False,widgets=False)
   assert not body.get_toc()
   blob=body.tobytes(garbage=4,no_new_id=True,deflate=True)
   if len(blob)>1800000 or not check(a,seen,screen(body[0])):continue
   key='a'+rank(f'{doc}:{p}')[:15]
   out=P/'native'/(key+'.pdf')
   out.write_bytes(blob)
   selected.append(dict(key=key,cluster=doc,page=p,group='native',kind='arXiv',targets=[s for _,s in pages.get(p,[])],pdf_sha256=sha(out)))
   limit-=1
 return selected
def main():
 (P/'native').mkdir(exist_ok=True)
 feed=P/'native-source';feed.mkdir(exist_ok=True)
 a=np.load(W/'fresh-text/prior.npz')['codes'];seen=[]
 summary=[];selected=[];t=0.
 locked=P/'native-select.json'
 srclist=list(sources()) if not locked.exists() else [v['source_id']for v in json.load(open(locked))['sources']]
 for doc in srclist:
  if len(selected)>=100:break
  source='https://arxiv.org/pdf/'+doc
  target=feed/(doc+'.pdf')
  if not target.is_file():
   time.sleep(max(0,3.2-(time.monotonic()-t)));t=time.monotonic()
   rc=subprocess.run(['curl','-sfL','--max-filesize','5242880','--max-time','14','--connect-timeout','7','-o',str(target)+'.part',source]).returncode
   tmp=target.with_suffix('.pdf.part')
   if rc:tmp.unlink(missing_ok=True);continue
   tmp.rename(target)
  try:cases=one(doc,target,seen,a)
  except Exception as ex:print('error',type(ex),str(ex)[:100],flush=True);cases=[]
  if cases:
   summary.append(dict(source_id=doc,url=source,pdf_sha256=sha(target)))
   selected.extend(cases)
  if not cases:target.unlink()
  print('cases',len(selected),'docs',len(summary),flush=True)
  with open(P/'native-progress.json','w')as f:json.dump(dict(sources=summary,selected=selected),f,indent=2)
 if not locked.exists():locked.write_bytes((P/'native-progress.json').read_bytes())
 else:assert json.loads(locked.read_bytes())==json.loads((P/'native-progress.json').read_bytes())
if __name__=='__main__':main()
