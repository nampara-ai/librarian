"""Evaluate transcript repair. Freeze before parsing. No tuning on this set."""
import json,subprocess,os,sys,random,io,re,hashlib,time
from pathlib import Path
from collections import Counter
import fitz
from PIL import Image, ImageFilter, ImageEnhance
P=Path(__file__).resolve().parent
W=P.parent
def sha(p):return hashlib.sha256(Path(p).read_bytes()).hexdigest()
def read(p):return json.loads(p.read_text())
def mk(idx):
 rng=random.Random(60533+idx)
 labels='Redwood Brookstone Lexington Jefferson Whitehall Springfield Summit Madison Foxboro Shelby Westlake Harborview Creekside Fairview Hartford'.split()
 vendors='Woodland Lakeview Meadowbrook Riverbend Silverbirch Northgate Crystal Hillside Stonehaven Pinehill Oakwood'.split()
 action=['recorded','credited','approved','authorized','received','paid','assigned','confirmed','reversed','amended']
 purpose=['shipping','office rental','repairs','materials','maintenance','inventory','equipment','coverage','replacement parts','insurance','utilities','printing']
 title='Payment record for '+rng.choice(labels)
 lines=[title,'', 'Payment approvals pass through the finance office at the end of the week.']
 for i in range(14):
  amt=f'${rng.randrange(17,9900)}.{rng.randrange(100):02d}'
  lines.append(f'{rng.choice(labels)} {rng.choice(action)} {amt} for {rng.choice(vendors)} {rng.choice(purpose)}.')
 lines.extend(['','We keep the original vendor records in SharePoint for future reference.',
 'Check every DocuSign receipt against the invoice before closing the file.'])
 f=fitz.open();p=f.new_page(width=612,height=792)
 font=['helv','tiro','cour'][idx%3]
 size=[10,11,12][(idx//3)%3]
 for row,line in enumerate(lines):
  if line:
   size_here=min(size if row else 18,530/fitz.get_text_length(line,fontname=font,fontsize=1))
   p.insert_text((38,64+row*29),line,fontsize=size_here,fontname=font)
 keys=p.get_text('words')
 pix=p.get_pixmap(matrix=fitz.Matrix(2.5,2.5),colorspace=fitz.csGRAY)
 a=Image.frombytes('L',(pix.width,pix.height),pix.samples)
 if idx%2:
  a=ImageEnhance.Contrast(a.filter(ImageFilter.GaussianBlur(0.95))).enhance(0.54)
 b=io.BytesIO();a.save(b,'PNG')
 for group in ['correct','weak']:
  path=P/'pdfs'/f'{group}{idx:02d}.pdf'
  if group=='correct':
   doc=fitz.open();q=doc.new_page(width=612,height=792)
   for x0,y0,x1,y1,w,*_ in keys:
    sz=(x1-x0)/fitz.get_text_length(w,fontname=font,fontsize=1)
    q.insert_text((x0,y0+sz*fitz.Font(font).ascender),w,fontsize=sz,fontname=font,render_mode=3)
  else:
   weak=a.resize((612,792),Image.Resampling.LANCZOS).filter(ImageFilter.GaussianBlur([.40,.68,.86][idx//3]))
   wb=io.BytesIO();weak.save(wb,'PNG')
   r=subprocess.run(['tesseract','stdin','stdout','--dpi','72','-l','eng','-c','textonly_pdf=1','pdf'],input=wb.getvalue(),capture_output=True,check=True,env={**os.environ,'OMP_THREAD_LIMIT':'1'})
   doc=fitz.open(stream=r.stdout,filetype='pdf');q=doc[0]
   assert abs(q.rect.width-612)<1
  q.insert_image(q.rect,stream=b.getvalue(),overlay=False)
  doc.save(path,no_new_id=True,deflate=True)
  doc.close()
 return ' '.join(lines)
def build():
 (P/'pdfs').mkdir(exist_ok=True)
 truth=[mk(i) for i in range(9)]
 with (P/'lock.json').open('x')as f:json.dump(dict(code=sha(__file__),pdfs={p.name:sha(p) for p in (P/'pdfs').glob('*.pdf')},truth=truth),f,indent=2)
def tokens(t):return Counter(re.findall(r"[a-z]+|\d+(?:\.\d+)?",t.lower()))
def amounts(t):return Counter(re.findall(r"\d+\.\d\d\b",t))
def run(tag,bin):
 info=read(P/'lock.json')
 assert sha(__file__)==info['code'] and all(sha(P/'pdfs'/n)==v for n,v in info['pdfs'].items())
 out=P/tag;out.mkdir()
 bin=Path(bin).resolve()
 cmd=[bin,'--library',W/'optical-lab','parse',P/'pdfs','-o',out/'md','--create-output','--pdfium',os.environ['PDFIUM'],'--jobs','2','--plain','--furniture','--words','--json','--ocr=selective']
 proc=subprocess.run(cmd,env={**os.environ,'PATH':str(W/'missing-ts')},capture_output=True)
 rows=[json.loads(x)for x in proc.stdout.splitlines()]
 res=dict(sha=sha(bin),lock=sha(P/'lock.json'),n=len(rows),errors=sum('error'in r for r in rows))
 for g in ('correct','weak'):
  files=sorted((P/'pdfs').glob(g+'*.pdf'));assert len(files)==9
  tp=te=pe=ma=ta=pa=oc=hc=0
  for p,t in zip(files,info['truth']):
   f=out/'md'/(p.stem+'.md')
   v=f.read_text() if f.exists() else ''
   v=re.sub(r'(?m)^#+ +','',v)
   a,b=tokens(t),tokens(v);tp+=(a&b).total();te+=a.total();pe+=b.total()
   a,b=amounts(t),amounts(v);ma+=(a&b).total();ta+=a.total();pa+=b.total()
   if f.exists():
    d=read(f.with_suffix('.layout.json'))
    oc+=d['summary']['ocr_pages'];hc+=sum(bool(w.get('hidden'))for w in d['pages'][0]['words'])
  res[g]=dict(pages=len(files),ocr=oc,hidden_words=hc,word_F1=2*tp/(te+pe),matched_numbers=ma,target_numbers=ta,reported_numbers=pa)
 print(res,flush=True);(out/'summary.json').write_text(json.dumps(res,indent=2))
if __name__=='__main__':
 if sys.argv[1]=='freeze':build()
 else:run(*sys.argv[1:])
