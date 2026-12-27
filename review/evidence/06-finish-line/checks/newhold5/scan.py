"""Create image-only challenge from previously unused OmniDocBench sources."""
import subprocess,hashlib,re,json,concurrent.futures,unicodedata,sys,os
from pathlib import Path
from urllib.parse import quote
import numpy as np,fitz
from collections import Counter
P=Path(__file__).resolve().parent
W=P.parent
rev="aa1ee96d106dbe53d0ae59474d75c6e6d9b53fec"
def sha(f):
 with open(f,"rb")as f:return hashlib.file_digest(f,"sha256").hexdigest()
def normalized(s):return ''.join(c for c in unicodedata.normalize('NFKC',s).casefold()if c.isalnum())
def path(e):return e["page_info"]["image_path"]
def kind(e):return e["page_info"]["page_attribute"]["data_source"]
def titles(e):return [i['text']for i in e['layout_dets']if i['category_type']=='title'and i.get('text')and normalized(i['text'])and not i.get('ignore')]
def cluster(e):return re.sub(r'(?:_page)?_\d+\.(?:jpg|png)$','',path(e))
def signature(e):
 s=normalized(' '.join(i.get('text')or '' for i in e['layout_dets']))
 return {s[i:i+12] for i in range(len(s)-11)}
def key(e):return 'q'+hashlib.sha256(('holdout5:'+path(e)).encode()).hexdigest()[:15]
def source(e):return 'https://huggingface.co/datasets/opendatalab/OmniDocBench/resolve/'+rev+'/images/'+quote(path(e))
def rank(s):return hashlib.sha256(('holdout5:'+s).encode()).hexdigest()
def screen(page):
 pix=page.get_pixmap(matrix=fitz.Matrix(64/page.rect.width,64/page.rect.height),colorspace=fitz.csGRAY)
 a=np.frombuffer(pix.samples,dtype=np.uint8).reshape(pix.height,pix.width)[:64,:64].reshape(4096).astype(np.float32)
 a-=a.mean();return a/max(1.,np.linalg.norm(a))
def prior():
 sig=list(np.load(W/'fresh-text/prior.npz')['codes'])
 for name in ('fresh-text/inputs','fresh-table/bare','fresh-blind/bare','headset4/native','headset4/bare','unseen4/inputs','shadow4/input'):
  for f in sorted((W/name).rglob('*.pdf')):
   with fitz.open(f)as doc:sig.append(screen(doc[0]))
 return np.array(sig)
def check(a,seen,sig):
 if np.linalg.norm(sig)<.9 or float(max(a@sig))>=.92:return False
 if any(float(np.dot(v,sig))>=.92 for v in seen):return False
 seen.append(sig);return True
def candidates():
 pr=json.load(open(W/'omni/ground.json'))
 data=json.load(open(W/'omni/labels.json'))
 sys.path.insert(0,str(W/'headset4'))
 import sources
 pr+=sources.items()
 groups={cluster(e)for e in pr}
 context=[signature(e)for e in pr]
 q=sorted((e for e in data if e['page_info']['page_attribute']['language']=='english' and not any(i['category_type']=='title' and (i.get('ignore') or not normalized(i.get('text')or''))for i in e['layout_dets'])),key=lambda e:rank(path(e)))
 result=[]
 for k,v in {'book':(7,3),'magazine':(7,1),'academic_literature':(7,4),'PPT2PDF':(6,2),'exam_paper':(4,3),'colorful_textbook':(5,1),'newspaper':(5,0)}.items():
  for yes,n in [(True,v[0]),(False,v[1])]:
   for e in q:
    if n==0:break
    if cluster(e)in groups or kind(e)!=k or bool(titles(e))!=yes:continue
    sig=signature(e)
    if len(sig)<60 or any(len(sig&s)>=.6*max(1,min(len(sig),len(s)))for s in context if len(s)>25):continue
    context.append(sig);groups.add(cluster(e));result.append(e);n-=1
 return result
def fetch(e):
 target=P/'images'/key(e)
 if target.exists():return True
 part=target.with_suffix('.part')
 ok=not subprocess.run(['curl','-fLs','--retry','1','--max-time','40','--max-filesize','2621440',source(e),'-o',str(part)]).returncode
 if ok and 0<part.stat().st_size<=2621440:part.rename(target);return True
 part.unlink(missing_ok=True);return False
def wrap(src):
 im=fitz.Pixmap(str(src))
 with fitz.open()as doc:
  page=doc.new_page(width=im.width*72/200,height=im.height*72/200)
  page.insert_image(page.rect,stream=src.read_bytes())
  return doc.tobytes(deflate=True,no_new_id=True),screen(page)
def main():
 (P/'images').mkdir(exist_ok=True);(P/'bare').mkdir(exist_ok=True)
 data=candidates();print(len(data),'selected',flush=True)
 with concurrent.futures.ThreadPoolExecutor(6)as ex:print(sum(ex.map(fetch,data)),'downloaded',flush=True)
 a=prior();seen=[];items=[];bytes_left=65*1024**2
 for e in data:
  name=key(e);src=P/'images'/name
  if not src.exists():continue
  blob,sig=wrap(src)
  if len(blob)>2621440 or len(blob)>bytes_left or not check(a,seen,sig):continue
  out=P/'bare'/(name+'.pdf')
  out.write_bytes(blob);bytes_left-=len(blob)
  items.append(dict(key=name,cluster=rank(cluster(e))[:24],kind=kind(e),url=source(e),source_sha256=sha(src),pdf_sha256=sha(out),targets=titles(e)))
 print('retained',len(items),'positive',sum(bool(t['targets'])for t in items),'references',sum(len(t['targets'])for t in items),flush=True)
 info=dict(sources=items,earlier_screened=len(a),prior_hash=sha(W/'fresh-text/prior.npz'),label_hash=sha(W/'omni/labels.json'))
 with (P/'bare.json').open('x')as f:json.dump(info,f,indent=2)
if __name__=='__main__':main()
