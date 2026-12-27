"""Generate a separately locked image-only replay of the native set."""
from score import *
def render():
 d=P/'rendered';d.mkdir(exist_ok=True)
 m=read(P/'native.json')
 assert read(P/'native-lock.json')==lock('native')
 for v in m['sources']:
  key=v['key'];v['native_sha256']=v.pop('pdf_sha256')
  target=d/(key+'.pdf')
  with fitz.open(P/'native'/(key+'.pdf'))as source,fitz.open()as doc:
   native=source[0]
   pix=native.get_pixmap(colorspace=fitz.csGRAY,dpi=180,annots=False)
   page=doc.new_page(width=native.rect.width,height=native.rect.height)
   page.insert_image(page.rect,pixmap=pix)
   assert not page.get_text().strip()
   doc.save(target,deflate=True,no_new_id=True)
  v['pdf_sha256']=sha(target)
 m['derivation']=dict(script=sha(P/'rendered.py'),protocol=sha(P/'rendered.txt'),native_manifest=sha(P/'native.json'),native_lock=sha(P/'native-lock.json'))
 target=P/'rendered.json'
 if target.exists():assert read(target)==m
 else:
  with target.open('x')as f:json.dump(m,f,indent=2)
def verify():
 m=read(P/'rendered.json')
 assert m['derivation']==dict(script=sha(P/'rendered.py'),protocol=sha(P/'rendered.txt'),native_manifest=sha(P/'native.json'),native_lock=sha(P/'native-lock.json'))
if __name__=='__main__':
 if sys.argv[1]=='freeze':
  render();verify();run('rendered','freeze')
 elif sys.argv[1]=='replay':
  render();verify()
 else:
  verify();run('rendered',*sys.argv[1:])
