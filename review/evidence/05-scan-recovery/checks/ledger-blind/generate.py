"""Paired synthetic documents with print held fixed. Uses local, installed fonts."""
from pathlib import Path
import hashlib, os,json,random,datetime,io
import fitz
from PIL import Image,ImageFilter,ImageEnhance
D=Path(__file__).resolve().parent
def hashbytes(b):return hashlib.sha256(b).hexdigest()
def sha(p):return hashbytes(Path(p).read_bytes())
def save(p,obj):Path(p).write_text(json.dumps(obj,indent=2))
seed='f6288947529d9739bde0e1d143dc30c7'
def opaque(x):return hashbytes((seed+'/'+str(x)).encode())[:24]
fonts=['liberation/LiberationSans-Regular.ttf','liberation/LiberationSerif-Regular.ttf','liberation/LiberationMono-Regular.ttf','dejavu/DejaVuSans.ttf']
purposes=['Retail credit memo','Service payment advice','Warranty reimbursement','Dispatch settlement']
rows=[
 ('Statement issued','date'),('Customer reference','id'),('Prior balance','amount'),
 ('Goods received','date'),('Shipment tracking code','id'),('Handling adjustment','amount'),
 ('Remittance due','date'),('Remittance identifier','id'),('Credit applied','amount'),
 ('Account reviewed','date'),('Archive record code','id'),('Revised total','amount')]
def fields(r,style):
 vals=[];dates=['%m/%d/%Y','%d.%m.%Y','%Y-%m-%d','%d/%m/%Y']
 nums=[r.randint(910040,9238742),r.randint(100,82336),r.randint(145008,853401)]
 nums.append(nums[0]+nums[1]-nums[2])
 for n,(label,kind) in enumerate(rows):
  j=n//3
  if kind=='date':
   d=datetime.date(2020+j+r.randint(0,2),2*j+r.randint(1,2),r.randint(11,18))
   value=d.strftime(dates[style]);bad=(d+datetime.timedelta(days=r.choice([-1,1]))).strftime(dates[style])
  else:
   if kind=='amount':
    value=f"{nums[j]/100:,.2f}"
    if style==1:value=value.translate(str.maketrans(',.','.,'))
    if style==2:value=value.replace(',',' ')
    if style==3:value=value.replace(',','')
    if j==2:value='('+value+')'if style%2==0 else '-'+value
   else:
    v=''.join(str(r.randrange(10))for _ in range(14))
    value=[v[:10],v[:3]+'-'+v[3:7]+'-'+v[7:11],r.choice(['GN','XR','BK','AT'])+'-'+v[:7],v[:4]+' '+v[4:8]+' '+v[8:12]][j]
   k=r.choice([p for p,c in enumerate(value)if c.isdigit()and p>0])
   bad=value[:k]+str((int(value[k])+r.randint(1,9))%10)+value[k+1:]
  vals.append(dict(label=label,kind=kind,printed=value,wrong=bad))
 return vals
def render(i,style,layout,quality,font,vals):
 with fitz.open()as d:
  p=d.new_page(width=435,height=478);p.insert_font(fontname='LedgerBody',fontfile=str(font))
  items=[]
  def add(x,y,t,size,field=None):
   p.insert_text((x,y),t,fontname='LedgerBody',fontsize=size,color=(.09,.09,.09))
   items.append([x,y,t,size,field])
  add(24,34,purposes[layout],15)
  add(24,54,['Amounts in USD','Amount in EUR','Amounts in CHF','Amounts in GBP'][style],10)
  p.draw_line((22,64),(413,64),width=.7,color=(.25,.25,.25))
  for n,f in enumerate(vals):
   y=88+n*28
   if layout==1 and n%2==0:p.draw_rect((22,y-17,413,y+6),fill=(.93,.93,.93),width=0,color=None)
   if layout==2 and n%3==2:p.draw_line((22,y+9),(413,y+9),width=.65,color=(.65,.65,.65))
   if layout==3:
    p.draw_rect((232,y-17,413,y+6),width=.5,color=(.63,.63,.63))
   size=[11,12,11.5,10.5][layout]
   add(27,y,f['label'],size)
   v=f['printed'];width=fitz.Font(fontfile=str(font)).text_length(v,fontsize=size)
   x=405-width if layout in [0,3] else (238 if layout==1 else 200)
   assert x+width<=414 and x>180
   add(x,y,v,size,n)
  add(24,425,"Check each item against your original records.",9.5)
  add(24,444,"Quote the customer reference when writing to us.",9.5)
  scale=2.65 if quality=='clean'else 1.77
  pix=p.get_pixmap(matrix=fitz.Matrix(scale,scale),colorspace=fitz.csGRAY)
  img=Image.frombytes('L',(pix.width,pix.height),pix.samples)
  if quality=='fax':
   img=img.filter(ImageFilter.GaussianBlur(.52));img=ImageEnhance.Contrast(img).enhance(.64)
  b=io.BytesIO();img.save(b,format='JPEG',quality=91 if quality=='clean'else 42)
  return b.getvalue(),items
def generate():
 root=Path(os.getenv('NUMERIC_FONTS','/usr/share/fonts/truetype'))
 (D/'inputs').mkdir(exist_ok=True)
 truth={};index={};printhashes=set()
 for i in range(16):
  style=i%4;layout=i//4;quality='clean'if (style+layout)%2==0 else 'fax'
  r=random.Random(opaque(i));font=root/fonts[(style+2*layout+layout//2)%4]
  vals=fields(r,style)
  assert len(set(''.join(filter(str.isdigit,v[q]))for v in vals for q in ['printed','wrong']))==24
  img,items=render(i,style,layout,quality,font,vals)
  assert hashbytes(img)not in printhashes;printhashes.add(hashbytes(img))
  choices=[r.sample(range(4),2)for _ in range(3)];prints=set()
  for layer in ['clean','stale','noisy','absent']:
   uid=opaque(f'{i}-{layer}')
   path=D/'inputs'/(uid+'.pdf')
   flags=[layer in ('stale','noisy') and n//3 in choices[n%3][:(1 if layer=='stale'else 2)]for n in range(len(vals))]
   truth[uid]=[dict(v,bad=flags[n])for n,v in enumerate(vals)]
   with fitz.open()as d:
    p=d.new_page(width=435,height=478);p.insert_image(p.rect,stream=img)
    if layer!='absent':
     p.insert_font(fontname='Transcript',fontfile=str(font))
     for x,y,text,size,n in items:
      if n is not None and flags[n]:text=vals[n]['wrong']
      if layer=='noisy'and n is None:
       text=text.translate(str.maketrans('oilsae','0115@3'))
      p.insert_text((x,y),text,fontname='Transcript',fontsize=size,render_mode=3)
    d.save(path,deflate=True,garbage=3,no_new_id=True)
   with fitz.open(path)as d:
    p=d[0];trans=p.get_text()
    if layer=='absent':assert not trans.strip()
    else:
     for n,v in enumerate(vals):assert v['wrong'if flags[n]else 'printed'] in trans
    prints.add(hashbytes(p.get_pixmap(matrix=fitz.Matrix(1.5,1.5),colorspace=fitz.csGRAY).samples))
   index[uid]=dict(layer=layer,quality=quality,pair=opaque(i),image=hashbytes(img),input=sha(path))
  assert len(prints)==1
 save(D/'truth.json',truth)
 m=dict(fonts={f:sha(root/f)for f in fonts},truth=sha(D/'truth.json'),cases=index)
 if (D/'manifest.json').exists():assert json.loads((D/'manifest.json').read_bytes())==m
 else:save(D/'manifest.json',m)
 print(len(index),'verified PDFs')
if __name__=='__main__':generate()
