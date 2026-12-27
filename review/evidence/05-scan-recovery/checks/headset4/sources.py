"""Seeded English sample, no Librarian output access."""
import random,subprocess,hashlib,re,json,concurrent.futures,unicodedata,sys
from pathlib import Path
from urllib.parse import quote
P=Path(__file__).resolve().parent
W=P.parent
rev="aa1ee96d106dbe53d0ae59474d75c6e6d9b53fec"
def sha(f):
 with open(f,"rb")as f:return hashlib.file_digest(f,"sha256").hexdigest()
def normalize(s):return ''.join(c for c in unicodedata.normalize('NFKC',s).casefold()if c.isalnum())
def path(e):return e["page_info"]["image_path"]
def kind(e):return e["page_info"]["page_attribute"]["data_source"]
def titles(e):return [i['text']for i in e['layout_dets']if i['category_type']=='title'and i.get('text')and normalize(i['text'])and not i.get('ignore')]
def cluster(e):return re.sub(r'(?:_page)?_\d+\.(?:jpg|png)$','',path(e))
def signature(e):
 s=normalize(' '.join(i.get('text')or '' for i in e['layout_dets']))
 return {s[i:i+12] for i in range(len(s)-11)}
def items():
 pr=json.load(open(W/'omni/ground.json'))
 data=json.load(open(W/'omni/labels.json'))
 groups={cluster(e)for e in pr}
 context=[signature(e)for e in pr]
 use=[e for e in data if e['page_info']['page_attribute']['language']=='english' and kind(e)not in ('note','research_report') and not any(i['category_type']=='title' and (i.get('ignore') or not normalize(i.get('text') or ''))for i in e['layout_dets'])]
 q=sorted(use,key=lambda e:hashlib.sha256(('heading-lock-v1:'+path(e)).encode()).hexdigest())
 chosen=[]
 for k in sorted({kind(e)for e in q}):
  for pos,amount in [(True,11),(False,4)]:
   for e in q:
    if not amount:break
    if kind(e)!=k or cluster(e)in groups or bool(titles(e))!=pos:continue
    sig=signature(e)
    if len(sig)<45 or any(len(sig & p)>=0.6*max(1,min(len(sig),len(p)))for p in context if len(p)>25):continue
    context.append(sig);groups.add(cluster(e));chosen.append(e);amount-=1
 return chosen
def source(e):
 return 'https://huggingface.co/datasets/opendatalab/OmniDocBench/resolve/'+rev+'/images/'+quote(path(e))
def key(e):return 'p'+hashlib.sha256(path(e).encode()).hexdigest()[:15]
def fetch(e):
 target=P/'images'/key(e)
 if target.is_file():return True
 cmd=['curl','-fLs','--retry','1','--connect-timeout','12','--max-time','38','--max-filesize','3145728',source(e),'-o',str(target)+'.part']
 ok=subprocess.run(cmd).returncode==0
 part=target.with_suffix('.part')
 if ok and 0<part.stat().st_size<=3145728:part.rename(target);return True
 part.unlink(missing_ok=True);return False
if __name__=='__main__':
 (P/'images').mkdir(exist_ok=True)
 q=items();print(len(q),len({cluster(e)for e in q}),sum(bool(titles(e))for e in q),flush=True)
 with concurrent.futures.ThreadPoolExecutor(6)as ex:print(sum(ex.map(fetch,q)),flush=True)
