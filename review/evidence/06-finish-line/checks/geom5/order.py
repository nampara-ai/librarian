from reportlab.pdfgen.canvas import Canvas
from pathlib import Path
import hashlib,json,sys,re
p=Path('geom5')
source=p/'ordered';source.mkdir(exist_ok=True)
def truth(i):
 gap=[5,20,54,113][i%4]
 face=['Helvetica','Times-Roman'][i//4%2]
 panels=[('Rapid status','Pending'),('Other status','Current')]
 c=Canvas(str(source/f'panels-{i}.pdf'),pagesize=(420,300),invariant=1)
 width=max(c.stringWidth(value,face,size) for j,size in enumerate([12,17])for value in [group[j]for group in panels])
 for j,k in [[(0,0),(1,0),(0,1),(1,1)],[(1,1),(1,0),(0,1),(0,0)],[(0,1),(1,0),(0,0),(1,1)]][i//8]:
  c.setFont(face,[12,17][k])
  c.drawString(28+(width+gap)*j,220-30*k,panels[j][k])
 c.save()
 return {'gap':gap,'face':face,'expected':'Rapid status Pending Other status Current'}
if len(sys.argv)==1:
 (p/'ordered-lock.json').write_text(json.dumps([truth(i)for i in range(24)],indent=2))
else:
 d=json.loads((p/'ordered-lock.json').read_text())
 for i,entry in enumerate(d):
  for j in ['orderbase','ordernew']:
   text=(p/j/f'panels-{i}.md').read_text()
   entry[j]=' '.join(re.findall(r'[a-zA-Z]+',text))
 for gap in (5,20,54,113):
  vals=[v for v in d if v['gap']==gap]
  print(gap, [sum(v[j]==v['expected']for v in vals)for j in ['orderbase','ordernew']])
  assert all(sorted(v['expected'].split())==sorted(v['ordernew'].split())for v in vals)
 (p/'ordered-result.json').write_text(json.dumps(d,indent=2))
