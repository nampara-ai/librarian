from pathlib import Path
from io import BytesIO
from reportlab.pdfgen import canvas
from reportlab.pdfbase import pdfmetrics
from reportlab.pdfbase.ttfonts import TTFont
import random,os,fitz,hashlib,json
P=Path(__file__).resolve().parent
F=Path(os.getenv('TEST_FONTS','/usr/share/fonts/truetype/artifacts'))
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
families={'Times':['Times-Roman','Times-Bold','Times-Italic','Times-BoldItalic']}
for k in ['Courier','Helvetica']:families[k]=[k+s for s in ('','-Bold','-Oblique','-BoldOblique')]
fonts={}
for k in ['ibm-plex-sans','inter','lato','merriweather','nunito','roboto','work-sans','lora','cormorant-garamond']:
 family=[]
 for i,t in enumerate(['400Regular','700Bold','400Regular_Italic','700Bold_Italic']):
  f,=(F/k).glob('*_'+t+'.ttf');name='T'+str(len(families))+'s'+str(i)
  pdfmetrics.registerFont(TTFont(name,str(f)));family.append(name)
  fonts[str(f.relative_to(F))]=sha(f)
 families[k]=family
words='''manager farms documents tables seasons January October public archive letters morning valley amounts diesel clothing leather horses corner lesson books invoice samples total operator written electric botanical field quarter estate routing stable standard review amount unusual customer balances labels content italic trial procedure margin arrangement label codes courts official refund policy expenses gentle eastern west school trade factory administration design full service summary closing inside outside adjustable control practical foundation retail agreement request document plant builder council local operations charge nursery rules invoice shipping prior order works records monthly legacy model employee sales stock income information schedule notes contracts county statements list records forms education controls presentation family initial service careful planning method equal claims signed dated expected stable clients reporting offices'''.split()
groups=['plain','isolated','runs'];names=list(families)
excluded={x['sha256']for x in json.load(open(P/'excluded.json'))}
assert len(excluded)==60
manifest={};truth={};(P/'input').mkdir()
for f,k in enumerate(names):
 for n,g in enumerate(groups):
  for dpi in (144,200):
   key='sheet%03d'%len(manifest)
   rng=random.Random(314159+f*3+n);text=[]
   buf=BytesIO();c=canvas.Canvas(buf,pagesize=(612,792),invariant=1)
   for row in range(30):
    sz=(15+f%4) if row%10==0 else (8.5+(row//5+f)%5)
    y=54+row*23;x=42
    for col in range(10):
     word=rng.choice(words)
     if row%10==0:word=word.title()
     if row%10==1:word=word.upper()
     idx=0
     if g=='isolated':
      if col==row%5 and row%2==0:idx=1
      elif col==5+row%3 and row%3==0:idx=2
      elif col==0 and row%7==0:idx=3
     if g=='runs':
      if row%8==0 or (row%5==2 and 1<=col<=4):idx=1
      elif row%7==1 or (row%4==0 and 4<=col<=7):idx=2
      elif row%9==4 and col<4:idx=3
     face=names[(f+1)%len(names)] if (g=='plain' and dpi==200 and row%5==2) else k
     ff=families[face][idx]
     width=pdfmetrics.stringWidth(word,ff,sz)
     if x+width>575:break
     c.setFont(ff,sz);c.drawString(x,792-y,word)
     text.append(dict(token=word,x=x,y=y,w=width,size=sz,bold=bool(idx&1),italic=bool(idx&2)))
     x+=width+0.44*sz
   c.save()
   native=fitz.open(stream=buf.getvalue(),filetype='pdf');raster=native[0].get_pixmap(dpi=dpi,colorspace=fitz.csGRAY,alpha=False)
   doc=fitz.open();p=doc.new_page(width=612,height=792);p.insert_image(p.rect,pixmap=raster)
   shape=p.new_shape()
   for t in text:
    at=fitz.Point(t['x'],t['y']);scale=t['w']/fitz.get_text_length(t['token'],fontsize=t['size'])
    shape.insert_text(at,t['token'],fontsize=t['size'],fontname='helv',render_mode=3,morph=(at,fitz.Matrix(scale,1)))
   shape.commit();file=P/'input'/(key+'.pdf')
   doc.save(file,deflate=True,no_new_id=True)
   h=sha(file)
   assert h not in excluded
   excluded.add(h)
   truth[key]=text
   manifest[key]=dict(family=k,condition=g,dpi=dpi,sha256=h,words=len(text))
   if len(manifest)%12==0:print(len(manifest),flush=True)
(P/'truth.json').write_text(json.dumps(truth))
(P/'manifest.json').write_text(json.dumps(dict(seed=314159,files=manifest,fonts=fonts,truth=sha(P/'truth.json')),indent=2)+'\n')
print(len(manifest),sum(len(z)for z in truth.values()))
