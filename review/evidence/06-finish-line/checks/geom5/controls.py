"""Post-freeze synthetic controls. No thresholds are learned from these pages."""
from reportlab.pdfgen.canvas import Canvas
from pathlib import Path
import hashlib,json,sys
p=Path('geom5')
source=p/'ctrls';source.mkdir(exist_ok=True)
def truth(i):
 kind=['ledger','index','forms','side','columns','caption'][i//6];variant=i%6
 face=['Helvetica','Times-Roman','Courier'][i%3]
 rows=4 if variant%2 else 9
 file=source/f'{kind}-{variant}.pdf'
 c=Canvas(str(file),pagesize=(720,440),invariant=1)
 if kind in ('ledger','index','caption'):
  c.setFont(face,20);c.drawString(50,385,'Credit and Debit Account Summaries')
 if kind=='ledger':
  for r in range(rows):
   c.setFont(face,11 if r==0 else 6)
   for j,label in enumerate(['Account','Debit','Credit','Time','Status']):
    c.drawString(55+124*j,320-23*r,label if r==0 else str((r+2)*(j+4)))
 if kind=='index':
  for r in range(rows):
   c.setFont(face,9)
   c.drawString(55,320-20*r,'Operations and management for project '+str(r))
   c.drawRightString(600,320-20*r,str(r+100))
 if kind=='forms':
  for r in range(2 if variant%2 else 3):
   c.setFont(face,12)
   for j,label in enumerate(['Number','Type','Period']):
    c.drawString(48+175*j,312-40*r,label if r==0 else f'{j+1}/01/2026')
 if kind=='side':
  for j in range(2):
   for k in range(4):
    c.setFont(face,[12,15,16,9][k]);c.drawString(43+335*j,317-43*k,['Treatment','25,000','Approval','Current requirement'][k])
 if kind=='columns':
  for j in range(2):
   for r in range(rows):
    c.setFont(face,9);c.drawString(43+340*j,336-21*r,'Small words form a line of regular prose in this column.')
 if kind=='caption':
  c.setFont(face,11); c.drawString(55,333,'Figure 1. Historic level estimates for primary holdings')
  for j in range(7):
   c.setFont(face,6); c.drawString(55+j*60,115,str(2015+j)); c.rect(60+j*60,135,20,12+8*j,fill=1)
 c.save()
 return {'kind':kind,'face':face,'sha':hashlib.sha256(file.read_bytes()).hexdigest()}
if __name__=='__main__':
 if len(sys.argv)==1:
  (p/'controls-lock.json').write_text(json.dumps([truth(i)for i in range(36)],indent=2))
 else:
  before={f.name:f.read_bytes()for f in (p/'ctrlbase').glob('*.md')}
  after={f.name:f.read_bytes()for f in (p/'ctrlnew').glob('*.md')}
  assert before.keys()==after.keys() and len(before)==36
  d={k:sum(before[i]!=after[i]for i in before if i.startswith(k+'-'))for k in sorted({i.split('-')[0]for i in before})}
  print(d)
  (p/'controls-result.json').write_text(json.dumps(dict(n=36,changes=d),indent=2))
