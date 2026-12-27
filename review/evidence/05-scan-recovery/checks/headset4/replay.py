"""Reconstruct only the frozen source IDs. Use a fresh destination."""
from native import *
def get(url,digest,tmp):
 if url.startswith('https://arxiv.org/pdf/'):time.sleep(3.2)
 subprocess.run(['curl','-sfL','--retry','2','--max-time','70',url,'-o',str(tmp)],check=True)
 if sha(tmp)!=digest:raise ValueError('Mismatching source bytes')
def regenerate():
 root=Path(sys.argv[1]).resolve()
 root.mkdir()
 import shutil
 for f in ['prior-sha256.txt','sources.py','native.py','scan.py','evaluate.py','profiles.sh','protocol.txt']:
  shutil.copyfile(P/f,root/f)
 wd=root/'source';wd.mkdir()
 for group in ['native','searchable']:
  src=P/(group+'-select.json'if group=='native'else 'scan-select.json')
  index=json.loads(src.read_bytes())
  if group=='native':
   for d in index['sources']:
    get(d['url'],d['pdf_sha256'],wd/(d['source_id']+'.pdf'))
   items=index['selected']
  else:items=index
  (root/group).mkdir()
  for i in items:
   out=root/group/(i['key']+'.pdf')
   if group=='native':
    with fitz.open(wd/(i['cluster']+'.pdf'))as pdf:
     body=fitz.open()
     p=i['page']
     body.insert_pdf(pdf,from_page=p-1,to_page=p-1,links=False,annots=False,widgets=False)
     assert not body.get_toc()
     out.write_bytes(body.tobytes(garbage=4,no_new_id=True,deflate=True))
   else:
    image=wd/(i['key'])
    get(i['url'],i['source_sha256'],image)
    subprocess.run(['tesseract',str(image),str(out.with_suffix('')),'-l','eng','--dpi','200','pdf'],env={**os.environ,'OMP_THREAD_LIMIT':'1'},check=True)
   i['pdf_sha256']=sha(out)
  (root/src.name).write_text(json.dumps(index,indent=2))
if __name__=='__main__':regenerate()
