from pathlib import Path
from collections import Counter
import json,hashlib,re,html,statistics
from bs4 import BeautifulSoup
from reportlab.pdfgen.canvas import Canvas
from reportlab.pdfbase import pdfmetrics as fm
from reportlab.pdfbase.ttfonts import TTFont
import fitz
from io import BytesIO
P=Path(__file__).resolve().parent
OUT=P/'set'; PDF=OUT/'docs/table'; PDF.mkdir(parents=True,exist_ok=True)
digest=lambda b: hashlib.sha256(b).hexdigest()
assert not (P/'freeze.json').exists()
for family in ['Sans','Serif']:
 for style in ['','-Bold']:
  nm='DejaVu'+family+style
  fm.registerFont(TTFont(nm,'/usr/share/fonts/truetype/dejavu/'+nm+'.ttf'))
styles=['grid','hairline','partial','open','shaded']
def normalize(s):
 tab=BeautifulSoup(s,'html.parser').find('table')
 if tab is None:raise ValueError('html')
 rows=tab.find_all('tr');n=len(rows)
 if not 3<=n<=50:raise ValueError('rows')
 cells=[];used=set();h=0
 for i,row in enumerate(rows):
  j=0
  if row.find_parent('thead') or (row.find('th') and not row.find('td')):h=max(h,i+1)
  for c in row.find_all(['td','th']):
   while (i,j) in used:j+=1
   r=int(c.get('rowspan',1));t=int(c.get('colspan',1))
   if not (1<=r<=n-i and 1<=t<=24-j):raise ValueError('span_or_width')
   text=' '.join(c.get_text(' ',strip=True).split())
   cells.append((i,j,r,t,text))
   for a in range(i,i+r):
    for b in range(j,j+t):
     if (a,b) in used:raise ValueError('overlap')
     used.add((a,b))
   j+=t
 if not used:raise ValueError('empty')
 m=max(c for r,c in used)+1
 if m<2 or n*m>400 or len(used)!=n*m:raise ValueError('size_or_ragged')
 if sum(bool(s) for i,j,r,t,s in cells)<4:raise ValueError('empty')
 if not h:h=2 if any(i==0 and (1<t<m or r>1) for i,j,r,t,s in cells) else 1
 if h>=n:raise ValueError('no_body')
 tr=[]
 for i in range(n):
  tag='th' if i<h else 'td'
  values=[]
  for rr,j,r,t,s in cells:
   if i!=rr:continue
   atr=(f' rowspan="{r}"' if r>1 else '')+(f' colspan="{t}"' if t>1 else '')
   values.append('<'+tag+atr+'>'+html.escape(s,quote=False)+'</'+tag+'>')
  tr.append('<tr>'+''.join(values)+'</tr>')
 return n,m,h,cells,'<table>\n'+'\n'.join(tr)+'\n</table>'
def render(info,key,style):
 n,m,head,cells,markup=info
 scale=int(key[1],16)
 font='DejaVu'+('Serif' if scale%2 else 'Sans');size=8.5+(scale%4)*.75
 px=4+int(key[2],16)%5;py=3+int(key[3],16)%4
 face=lambda i:font+('-Bold' if i<head else '')
 width=lambda i,s:fm.stringWidth(s,face(i),size)
 natural=[[] for _ in range(m)];cols=[40.]*m
 for i,j,r,k,s in cells:
  if not all(ord(a) in fm.getFont(face(i)).face.charWidths for a in s):raise ValueError('font')
  if k==1:natural[j].append(width(i,s))
  longest=max([width(i,t) for t in s.split()] or [0])
  cols[j]=max(cols[j],(longest+2*px+1)/k)
 for j,a in enumerate(natural):
  if a:cols[j]=max(cols[j],min(265,sorted(a)[int(.85*(len(a)-1))]+2*px+4))
 cols=[c*max(1,440/sum(cols)) for c in cols]
 margin=34;xx=[margin]
 for w in cols:xx.append(xx[-1]+w)
 lead=1.34*size;heights=[lead+2*py]*n;blocks=[]
 for i,j,r,k,s in sorted(cells,key=lambda c:c[2]):
  space=sum(cols[j:j+k])-2*px;lines=['']
  for token in s.split():
   trial=(lines[-1]+' '+token).strip()
   if width(i,trial)>space:lines.append(token)
   else:lines[-1]=trial
  heights[i+r-1]+=max(0,len(lines)*lead+2*py-sum(heights[i:i+r]))
  blocks.append((i,j,r,k,lines))
 W=xx[-1]+margin;H=sum(heights)+2*margin
 if W>2000 or H>3000:raise ValueError('oversize')
 yy=[H-margin]
 for height in heights:yy.append(yy[-1]-height)
 out=BytesIO();c=Canvas(out,pagesize=(W,H),invariant=1,pageCompression=1)
 for i,j,r,k,lines in blocks:
  x,y=xx[j],yy[i+r];w=xx[j+k]-x;hh=yy[i]-y
  if style=='shaded' and (i<head or i%2==0):
   c.setFillGray(.82 if i<head else .94);c.rect(x,y,w,hh,stroke=0,fill=1)
  if style in ['grid','hairline']:
   c.setStrokeGray(.32);c.setLineWidth(.8 if style=='grid' else .22);c.rect(x,y,w,hh)
  c.setFillGray(.05);c.setFont(face(i),size)
  numeric=bool(re.fullmatch(r'[\s0-9()±+−$%,.\-]+',' '.join(lines)))
  for z,s in enumerate(lines):
   if not s:continue
   top=yy[i]-(hh-lead*len(lines))/2-.97*size-z*lead
   if i<head or k>1:c.drawCentredString(x+w/2,top,s)
   elif numeric:c.drawRightString(x+w-px,top,s)
   else:c.drawString(x+px,top,s)
 if style=='partial':
  for row in [0,head,n]:
   c.setLineWidth(.55 if row==head else 1.1);c.line(xx[0],yy[row],xx[-1],yy[row])
 c.showPage();c.save();raw=out.getvalue()
 doc=fitz.open(stream=raw,filetype='pdf')
 assert len(doc)==1 and doc[0].get_text().strip()
 return raw
def main():
 skip={q['page_info']['image_path'] for q in json.load(open(P.parent/'omni/ground.json'))}
 candidates=[];bad=Counter();seen=set();alltabs=0
 for q in json.load(open(P.parent/'omni/labels.json')):
  attr=q['page_info'];image=attr['image_path']
  if image in skip or attr['page_attribute']['language']!='english':continue
  for t in q['layout_dets']:
   if t.get('ignore') or t['category_type']!='table' or not t.get('html'):continue
   alltabs+=1
   try:info=normalize(t['html'])
   except ValueError as err:bad[str(err)]+=1;continue
   key=digest(info[-1].encode())
   if key in seen:bad['duplicate']+=1;continue
   seen.add(key);candidates.append((key,image,info))
 manifest=[];examples=[];count=Counter()
 for key,image,info in sorted(candidates):
  n,m,h,cells,markup=info
  group='spanning' if any(r>1 or k>1 for i,j,r,k,s in cells) else 'simple'
  style=styles[count[group]%len(styles)]
  try:pdf=render(info,key,style)
  except ValueError as err:bad[str(err)]+=1;continue
  count[group]+=1
  name='n'+key[:18];(PDF/(name+'.pdf')).write_bytes(pdf)
  manifest.append(dict(name=name,image=image,kind=group,style=style,rows=n,cols=m,pdf_sha=digest(pdf)))
  examples.append(dict(pdf=f'docs/table/{name}.pdf',category='table',id=name+'_expected_markdown',type='expected_markdown',rule='{}',page=None,expected_markdown=markup,tags=[]))
 assert len(examples)+sum(bad.values())==alltabs and not skip.intersection(q['image'] for q in manifest)
 (OUT/'table.jsonl').write_text(''.join(json.dumps(e,ensure_ascii=False)+'\n' for e in examples))
 (P/'manifest.json').write_text(json.dumps(manifest))
 print('candidate',alltabs,'included',len(examples),'images',len(set(q['image'] for q in manifest)),count,bad)
if __name__=='__main__':main()
