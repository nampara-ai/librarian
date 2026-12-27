"""Regenerate from locked source files. Requires Python 3.12, PyMuPDF 1.26.6, Pillow 13.0.0, numpy 2.3.5."""
from fetch import sha
from pathlib import Path
import io,subprocess,json,re,unicodedata,hashlib,zipfile,fitz
from PIL import Image,ImageDraw,ImageFilter
import numpy as np
P=Path(__file__).resolve().parent
W=P.parent
langs='de es fr it pt ja zh'.split()
def key(name):return hashlib.sha256(('ledger4/'+name).encode()).digest()
def fingerprint(path):
 with fitz.open(path) as d:
  assert len(d)==1
  p=d[0]
  pix=p.get_pixmap(matrix=fitz.Matrix(64/p.rect.width,64/p.rect.height),colorspace=fitz.csGRAY)
  a=np.frombuffer(pix.samples,dtype=np.uint8).reshape(pix.height,pix.width)[:64,:64].reshape(-1).astype(np.float32)
  a-=a.mean()
  return a/max(1.,np.linalg.norm(a))
def raster(b,path):
 with Image.open(io.BytesIO(b)) as im:w,h=im.size
 width=595.;height=width*h/w
 if height>842:width*=842/height;height=842.
 with fitz.open()as d:
  p=d.new_page(width=width,height=height);p.insert_image(p.rect,stream=b)
  d.save(path,deflate=True,no_new_id=True)
def encode(img,fmt='PNG',**kw):
 f=io.BytesIO();img.save(f,format=fmt,**kw);return f.getvalue()
def degrade(b,uid):
 im=Image.open(io.BytesIO(b)).convert('L')
 im.thumbnail((1250,1250),resample=Image.Resampling.LANCZOS)
 im=im.filter(ImageFilter.GaussianBlur(.48)).rotate(.7 if key(uid)[2]&1 else -.7,resample=Image.Resampling.BICUBIC,expand=True,fillcolor=255)
 a=np.asarray(im,dtype=np.float32)
 noise=np.random.default_rng(list(key(uid))).normal(0,4,a.shape)
 return encode(Image.fromarray(np.clip(132+0.45*a+noise,0,255).astype('uint8')),'JPEG',quality=53)
def controls(i):
 rng=np.random.default_rng(i)
 image=Image.fromarray(np.clip(236+rng.normal(0,2*(i%4),size=(1200,900)),0,255).astype(np.uint8))
 draw=ImageDraw.Draw(image)
 if i>=2:
  for y in range(90,1130,70):draw.line((35,y,850,y),fill=128+i*8,width=1+i%2)
 if i>=4:
  for x in range(35,851,160):draw.line((x,90,x,1070),fill=128+i*8,width=1+i%2)
 if i>=6:
  for y in range(110,990,140):draw.rectangle((56,y,84,y+28),outline=83,width=2)
 return encode(image,'JPEG',quality=70)
def clean(s):return ''.join(c for c in unicodedata.normalize('NFKC',s).casefold()if unicodedata.category(c)[0]in 'LMN')
def source(l,s):
 if l=='receipt':
  a=P/'source'/('receipt-'+s+'.csv')
  entries=[r.split(',',8)[8]for r in a.read_text(encoding='utf-8-sig',errors='replace').splitlines()if r.count(',')>=8]
  return a.with_suffix('.jpg').read_bytes(),entries
 with zipfile.ZipFile(P/'source'/(l+'.val.zip'))as z:b=z.read(s)
 d=next(x for x in json.loads((P/'source'/(l+'.val.json')).read_text())['documents']if x['img']['fname']==s)
 return b,[x['text'] for x in d['document']]
def generate():
 assert not (P/'inputs').exists()
 inputs=P/'inputs';inputs.mkdir()
 locked=P/'manifest.json'
 fixed=json.loads(locked.read_bytes())if locked.exists()else None
 if not fixed:
  prior=np.load(W/'fresh-text/prior.npz'); codes=list(prior['codes']); hashes=set(prior['digests'])
  tally={'prior':len(codes)}
  for group in ['fresh-text/inputs','fresh-table/bare','fresh-blind/bare']:
   docs=list((W/group).rglob('*.pdf'))
   tally[group]=len(docs)
   for p in docs:
    codes.append(fingerprint(p));hashes.add(sha(p))
  assert min(tally.values())>0
  print(tally,flush=True)
  codes=np.array(codes);near=0.;extra=0
 cases={}; refs={}; selected={}
 def emit(name,b,rows,language,source_id,kind):
  nonlocal near,extra,codes
  path=inputs/(name+'.pdf')
  raster(b,path)
  digest=sha(path)
  if not fixed and kind in ['form','receipt']:
   fp=fingerprint(path);sim=float((codes@fp).max())
   if sim>=.92 or digest in hashes:
    extra+=1;path.unlink();return False
   near=max(near,sim);codes=np.vstack((codes,fp))
   hashes.add(digest)
  cases[name]=dict(input=digest,pixels=hashlib.sha256(b).hexdigest(),language=language,source=source_id,kind=kind)
  refs[name]=rows
  return True
 for l in langs+['receipt']:
  n=20 if l=='receipt'else 8
  if fixed:ids=fixed['selected'][l]
  elif l=='receipt':
   ids=sorted([p.stem.split('-')[1]for p in (P/'source').glob('receipt-*.csv')if p.with_suffix('.jpg').exists()],key=key)
  else:
   ids=sorted([d['img']['fname']for d in json.loads((P/'source'/(l+'.val.json')).read_text())['documents']],key=key)
  accepted=selected[l]=[]
  for s in ids:
   b,rows=source(l,s)
   if len(clean(''.join(rows)))<80:continue
   if l in ('zh','ja')and len(re.findall('[\u3040-\u30ff\u3400-\u9fff]',''.join(rows)))<40:continue
   idx=len(accepted);name=f'{l}-{idx:02d}'
   if emit(name,b,rows,l,s,'receipt'if l=='receipt'else 'form'):
    accepted.append(s)
    if l!='receipt'and idx<4:emit(name+'-faded',degrade(b,name),rows,l,s,'faded')
   if len(accepted)==n:break
  assert len(accepted)==n,(l,len(accepted))
  print(l,len(accepted),flush=True)
 for i in range(8):emit(f'blank-{i}',controls(i),[],'none',str(i),'blank')
 assert len(set(d['input']for d in cases.values()))==len(cases)==112
 truth=P/'truth.json';truth.write_text(json.dumps(refs,sort_keys=True))
 result=dict(selected=selected,cases=cases,truth=sha(truth))
 if fixed:assert result==fixed
 else:
  locked.write_text(json.dumps(result,indent=2))
  (P/'screen.json').write_text(json.dumps(dict(pools=tally,excluded=extra,max_similarity=near,prior=sha(W/'fresh-text/prior.npz')),indent=2))
if __name__=='__main__':generate()
