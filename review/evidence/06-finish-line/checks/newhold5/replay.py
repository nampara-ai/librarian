"""Rebuild the three locked challenges without inspecting any parser output."""
from score import *
from rendered import render,verify
import tempfile
def fetch_public(url,path,expected):
 if not path.exists():
  subprocess.run(['curl','-fsSL','--max-time','50','--max-filesize','4194304','--retry','2',url,'-o',str(path)],check=True)
 if sha(path)!=expected:raise ValueError('Downloaded bytes changed. Verify source versions.')
def rebuild():
 n=main_data('native');s=main_data('bare')
 for group in ['native','bare']:(P/group).mkdir(exist_ok=True)
 by_article=defaultdict(list)
 for x in n:by_article[x['cluster']].append(x)
 with tempfile.TemporaryDirectory(dir=P)as temp:
  cache=Path(temp);t=0
  for article,rows in by_article.items():
   time.sleep(max(0,3.3-(time.monotonic()-t)));t=time.monotonic()
   src=cache/(article+'.pdf')
   fetch_public(rows[0]['url'],src,rows[0]['source_sha256'])
   with fitz.open(src)as doc:
    for x in rows:
     with fitz.open()as body:
      i=x['page']-1
      body.insert_pdf(doc,from_page=i,to_page=i,links=False,annots=False,widgets=False)
      target=P/'native'/(x['key']+'.pdf')
      target.write_bytes(body.tobytes(garbage=4,no_new_id=True,deflate=True))
      assert sha(target)==x['pdf_sha256']
   src.unlink()
  for x in s:
   src=cache/x['key'];fetch_public(x['url'],src,x['source_sha256'])
   blob,sig=wrap(src)
   target=P/'bare'/(x['key']+'.pdf')
   target.write_bytes(blob)
   assert sha(target)==x['pdf_sha256']
   src.unlink()
 render();verify()
 for g in ('native','bare','rendered'):
  assert lock(g)==read(P/(g+'-lock.json'))
  print('verified',g,len(main_data(g)))
if __name__=='__main__':rebuild()
