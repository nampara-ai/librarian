"""Recheck actual PDFium source indices by physical cell and sign position."""
from pathlib import Path
import json,sys
import pypdfium2 as pdfium
data=Path(sys.argv[1])
out=Path(sys.argv[2])
docs=json.loads((data/'truth.json').read_bytes())
for name in ('authored','shifted'):
    total=signs=0
    errors=[]
    for d in docs:
        j=json.loads((out/name/(d['id']+'.json')).read_bytes())
        page=j['pages'][0]
        with pdfium.PdfDocument(data/'pdfs'/(d['id']+'.pdf')) as pdf:
            p=pdf[0]
            tp=p.get_textpage()
            h=p.get_height()
            for r in page['unchanged']+j['findings']:
                total+=1
                indices=r['cell']['indices']
                assigned=r['cell']['sign_indices']
                signs+=len(assigned)
                def cell(index):
                    a,b,u,v=tp.get_charbox(index)
                    return [i for i,t in enumerate(d['targets'])
                            for x,y,z,w in [t['cell']] if x<=(a+u)/2<z and y<=h-(b+v)/2<w]
                own=[cell(index) for index in indices]
                expected=[index for index,ch in zip(indices,r['proposed'],strict=True) if ch in '+-()']
                if (len(own[0])!=1 or any(q!=own[0] for q in own) or
                    d['targets'][own[0][0]]['amount']!=r['proposed'] or expected!=assigned):
                    errors.append((d['design'],d['mode'],r['proposed'],own,assigned,expected))
    print(name,total,signs,len(errors),errors[:4],flush=True)
    if errors: raise ValueError('Sign or character outside its expected field')
