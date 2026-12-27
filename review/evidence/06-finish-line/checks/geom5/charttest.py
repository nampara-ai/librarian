from reportlab.pdfgen.canvas import Canvas
from pathlib import Path
import json,hashlib
p=Path('geom5/forms')
p.mkdir(exist_ok=True)
truth={}
for n in range(16):
 fam=('Helvetica','Times-Roman')[n%2]
 x=40.+6*(n%3)
 gap=260.+16*(n%2)
 if n<8:
  labels=['Credit payment','Asset amortization']
  body=['Contributions to principal','Expenses pending']
  heads=['Quarterly results']
  w=700
 else:
  labels=['Site depth during September','Plant costs for autumn']
  body=['measurements','charges']
  heads=['Monthly report covering multiple departments']
  w=720
 title=heads[0]
 cases='card' if n<8 else 'chart'
 target=p/(cases+str(n)+'.pdf')
 c=Canvas(str(target),pagesize=(w,420),invariant=1)
 c.setFont(fam,19);c.drawString(x,361,title)
 for k in range(2):
  left=x+gap*k
  if n<8:
   c.setFont(fam,10+(n//2)%4);c.drawString(left,251,labels[k])
   c.setFont(fam,17+(n//2)%4);c.drawString(left,223,body[k])
   heads.append(labels[k])
  else:
   size=11+(n//2)%3
   c.setFont(fam,size);c.drawString(left,288,labels[k])
   c.drawString(left,288-1.84*size,body[k])
   heads.append(labels[k]+' '+body[k])
   for z in range(11):
    for q in range(4):
     c.setFont(fam,5.5+(n%2)*.5);c.drawString(left+8.+43*q,245-z*16,str(122+q*17-z*3))
 c.save()
 truth[target.stem]=dict(case=cases,headings=heads)
Path('geom5/truth.json').write_text(json.dumps(truth,indent=2))
