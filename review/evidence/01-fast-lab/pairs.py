"""Controlled positive and negative PDF pairs. Native words have identical positions.
The only evidence about the gap is a raster underlay with or without connecting rules.
These synthetic tests assess the gate, never benchmark performance.
"""
import numpy as np, fitz, pypdfium2 as pdfium
from vision import witness,split_candidate

def make(w,h,gap,weight,joined):
    pagewords=[]
    x0,y0=28,52
    a=y0+3*h
    b=a+gap
    layer=np.full((370,445),255,dtype=np.uint8)
    for k,y in enumerate([y0,b]):
        for i in range(4):
            yy=y+i*h
            xx=x0+i*w
            layer[yy:yy+weight,x0:x0+3*w+weight]=50
            layer[y:y+3*h+weight,xx:xx+weight]=50
        for row in range(3):
            for col in range(3):
                s=[['Cost','Rate','Count'],['Net','Hours','Pay']][k][col] if row==0 else str(17+11*k+4*row+col)
                pagewords.append((x0+col*w+9,y+row*h+h/2+3,s))
    if joined:
        for i in range(4):
            xx=x0+i*w
            layer[a:b,xx:xx+weight]=50
    doc=fitz.open()
    page=doc.new_page(width=445,height=370)
    pix=fitz.Pixmap(fitz.csGRAY,445,370,layer.tobytes(),False)
    page.insert_image(page.rect,pixmap=pix)
    for x,y,s in pagewords:page.insert_text((x,y),s,fontsize=10)
    assert not page.get_drawings()
    native=page.get_text('words')
    pdf=doc.tobytes()
    doc.close()
    f=pdfium.PdfDocument(pdf)
    p=f[0]
    regions=witness(p)
    p.close()
    f.close()
    marks=[(i,(l+r)/2,(t+b)/2) for i,(l,t,r,b,*_) in enumerate(native)]
    return native,split_candidate(regions,marks)
if __name__=='__main__':
    total=hits=errors=0
    for w in [61,94,118]:
        for h in [21,31,39]:
            for gap in [8,18,32]:
                for wt in [1,2]:
                    separate,proposed=make(w,h,gap,wt,False)
                    together,wrong=make(w,h,gap,wt,True)
                    assert separate==together and len(separate)==18
                    hits+=proposed==[list(range(9)),list(range(9,18))]
                    errors+=wrong is not None
                    total+=1
    print('pairs',total,'correctly split',hits,'spurious splits',errors)
