import pypdfium2 as pdfium, json, numpy as np, collections, math
from pathlib import Path
from PIL import Image
p=Path('typecheck');truth=json.load(open(p/'truth.json'))
rows=[]
for k,e in truth.items():
 z=json.load(open(p/'md'/(k+'.layout.json')));pg=z['pages'][0];pred=pg['words']
 doc=pdfium.PdfDocument(str(p/'input'/(k+'.pdf')));page=doc[0]
 W=pg['width'];H=pg['height'];target=max(900,min(int(W*200/72),1800))
 scale=min(2400/H,target/W)
 pix=page.render(scale=scale); im=np.asarray(pix.to_pil().convert('L'));h,w=im.shape[:2];sx=w/W;sy=h/H
 index=collections.defaultdict(list)
 for t in e['words']:index[t['token']].append(t)
 plain=not any(t['bold'] or t['italic'] for t in e['words'])
 for i,a in enumerate(pred):
  b=a['bbox']; x0=max(0,int(b['x']*sx)-1);x1=min(w,math.ceil((b['x']+b['w'])*sx)+1)
  y0=max(0,int(b['y']*sy)-1);y1=min(h,math.ceil((b['y']+b['h'])*sy)+1)
  size=a['size']*sy
  box=im[y0:y1,x0:x1]
  if min(box.shape)<6 or not index[a['text']]:continue
  v=np.bincount(box.ravel(),minlength=256).cumsum()
  low,high=np.searchsorted(v,[int(box.size*.02)+1,int(box.size*.9)+1])
  if high-low<60:continue
  m=box<((low+high)/2);m[m.sum(axis=1)*20>=17*box.shape[1]]=False
  area=int(m.sum()); edges=2*(int(np.sum(m[:,0]))+int((~m[:,:-1]&m[:,1:]).sum())+int(np.sum(m[0]))+int((~m[:-1]&m[1:]).sum()))
  if area<20 or not edges:continue
  t=min(index[a['text']],key=lambda t:abs(t['x']-b['x'])+abs(t['y']-a['baseline']))
  guess='ink_font'in a and z['fonts'][a['ink_font']]['bold']
  rows.append((int(k[4:]),a['line'],b['x'],size,2*area/edges,len(a['text']),int(t['bold']),int(guess),int(plain),area/box.size))
 doc.close()
np.savetxt('styletest.dat',rows,fmt='%.7f')
print('tokens',len(rows))
