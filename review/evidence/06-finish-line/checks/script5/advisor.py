"""Suggest a local OCR pack for manual review. Input is a PDF, or a group
of PDFs supplied as one homogeneous batch. No file changes or automatic OCR."""
import argparse,hashlib,io,json,math,os,subprocess,sys,time
from pathlib import Path
import fitz
from PIL import Image,ImageOps
import numpy as np
LIMIT=6
PACKS={'ben':(0x980,0x9ff),'sin':(0xd80,0xdff)}
def sample(values):
 if len(values)<=LIMIT:return values
 return [values[round(i*(len(values)-1)/(LIMIT-1))]for i in range(LIMIT)]
def render(page):
 r=page.rect
 if not 0<min(r.width,r.height)<=max(r.width,r.height)<100000:raise ValueError('Page size')
 scale=min(3.,1650/r.width,2200/r.height)
 pix=page.get_pixmap(matrix=fitz.Matrix(scale,scale),colorspace=fitz.csGRAY,annots=False)
 return Image.frombytes('L',(pix.width,pix.height),pix.samples)
def strip(im):
 # Seek a short run of dense lines on the page.
 im=ImageOps.autocontrast(im,cutoff=.3)
 a=np.asarray(im)<152
 if a.mean()<.003 or a.mean()>.42:return None
 act=np.flatnonzero(a.mean(axis=1)>.018)
 if not len(act):return None
 rows=np.split(act,np.where(np.diff(act)>6)[0]+1)
 rows=[r for r in rows if r.size>=6 and r[-1]-r[0]<140]
 if len(rows)<2:return None
 runs=[rows[i:i+3] for i in range(max(1,len(rows)-2))]
 runs=[x for x in runs if x[-1][-1]-x[0][0]<415]
 if not runs:return None
 def score(run):
  return sum((a[r[0]:r[-1]+1].mean(axis=0)>.06).sum()for r in run)
 top=max(runs,key=score)
 y0=max(0,int(top[0][0])-10);y1=min(im.height,int(top[-1][-1])+11)
 region=im.crop((0,y0,im.width,y1))
 f=io.BytesIO();region.save(f,format='PNG',compress_level=1)
 return f.getvalue()
def read(buf,pack):
 proc=subprocess.run(['tesseract','stdin','stdout','-l',pack,'--psm','6','tsv'],input=buf,stdout=subprocess.PIPE,stderr=subprocess.PIPE,timeout=10,env={**os.environ,'OMP_THREAD_LIMIT':'1','OMP_NUM_THREADS':'1'})
 if proc.returncode:raise RuntimeError('Install working Tesseract ben and sin packs and the TSV configuration.')
 viable=0;letters=0;seen=0;good=0;weight=0;conf=0
 lo,hi=PACKS[pack]
 for line in proc.stdout.decode().splitlines():
  row=line.split('\t',11)
  if len(row)!=12 or row[0]!='5':continue
  q=float(row[10])/100
  if not math.isfinite(q) or not 0<=q<=1:continue
  token=row[-1];n=sum(c.isalpha()for c in token)
  if not n:continue
  m=sum(lo<=ord(c)<=hi and c.isalpha()for c in token)
  letters+=n;seen+=m
  if not m:continue
  w=min(m,6);weight+=w;conf+=q*w
  viable+=int(m>=2);good+=int(m>=2 and q>=.75)
 return dict(words=viable,strong=good,letters=seen,fraction=seen/max(1,letters),mean=conf/max(1,weight))
def propose(scores):
 if not scores:return None
 x,y=sorted(scores,key=lambda x:scores[x]['mean'],reverse=True)
 a,b=scores[x],scores[y]
 if a['words']>=4 and a['strong']>=3 and a['letters']>=18 and a['fraction']>=.85 and a['mean']>=.70 and a['mean']-b['mean']>=.25:return x
def examine(page):
 contents=strip(render(page))
 fitz.TOOLS.store_shrink(100)
 return {}if not contents else {p:read(contents,p)for p in PACKS}
def choose(scores):
 votes=[propose(x)for x in scores]
 positive=[x for x in votes if x]
 if len(set(positive))==1 and len(positive)>=2 and len(positive)*2>len(scores):
  return positive[0]
def main():
 ap=argparse.ArgumentParser(description=__doc__)
 ap.add_argument('pdf',nargs='+',type=Path)
 args=ap.parse_args()
 tips=[]
 # Choose pages in explicit user order, never from names or metadata.
 counts=[]
 for p in args.pdf:
  with fitz.open(p) as doc:
   if doc.needs_pass:raise ValueError('Locked PDF')
   counts.append(len(doc))
 picks=sample(range(sum(counts)))
 for p,n in zip(args.pdf,counts):
  take=[i for i in picks if 0<=i<n]
  if take:
   with fitz.open(p)as doc:
    for index in take:tips.append(examine(doc[index]))
  picks=[i-n for i in picks if i>=n]
 result=choose(tips)
 print(json.dumps(dict(files=len(args.pdf),pages=sum(counts),sampled=len(tips),support={k:sum(propose(x)==k for x in tips)for k in PACKS},suggested_pack=result,action='review specialist on a copy' if result else 'abstain',automatic_switch=False)))
if __name__=='__main__':main()
