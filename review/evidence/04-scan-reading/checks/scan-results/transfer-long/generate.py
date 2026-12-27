import json,hashlib,random,fitz
from pathlib import Path
from io import BytesIO
from reportlab.pdfgen.canvas import Canvas
from reportlab.pdfbase.pdfmetrics import stringWidth

p=Path(__file__).resolve().parent
sha=lambda f:hashlib.sha256(f.read_bytes()).hexdigest()
assert not (p/'lock.json').exists()
out=p/'pdfs';out.mkdir()
meta={}
for i in range(30):
    group=['three','each','grid','pair','plain'][i//6]
    j=i%6
    name='scan%03d'%i
    rng=random.Random(285324+i)
    W,H=480,548
    dpi=[110,160,200][j%3]
    buf=BytesIO();c=Canvas(buf,pagesize=(W,H),invariant=1)
    font,bold=[('Helvetica','Helvetica-Bold'),('Times-Roman','Times-Bold'),('Courier','Courier-Bold')][(j//2+i//6)%3]
    sz=8.5+j%3
    words=[]
    def write(value,x,y,face=font,size=sz):
        c.setFont(face,size)
        c.drawString(x,H-y,value)
        for part in value.split():
            words.append((part,x,y,size,stringWidth(part,face,size)))
            x+=stringWidth(part+' ',face,size)
    def line(y,x=28,x1=W-28):
        c.setLineWidth([.65,.95,1.2][j%3]);c.line(x,H-y,x1,H-y)
    write('Quarterly statement',28,39,bold,16)
    write('The following figures cover the current reporting period.',28,67)
    truth=[]
    n=3+j%3
    labels=['Store location','Stock','Charged','Due','Totals'][:n]
    truth.append(labels)
    for row in range(5+j):
        cells=[['Western repair','West','Central annex','North','Valley lead','Main','Harbor shop','Office','Studio sales','New'][row]]
        for k in range(1,n):
            v=rng.uniform(10,9900)
            s=(str(int(v)) if k==1 else f'{v:,.2f}' if k%2==0 else f'{v/997:.1%}')
            cells.append(s)
        truth.append(cells)
    dy=29+2*(j%3);top=110
    width=(W-56)/n
    for r,values in enumerate(truth):
        if group in ['each','grid'] or (r==0 and group in ['three','pair']) or (r==1 and group=='three'):line(top+dy*r)
        face=bold if r==0 or (r==len(truth)-1 and j%2>0) else font
        for k,s in enumerate(values):
            segments=s.split() if k==0 else [s]
            for piece,text in enumerate(segments):
                fit=min(sz,sz*(width-15)/stringWidth(text,face,sz))
                shift=(6 if k==0 else width-stringWidth(text,face,fit)-6)+rng.uniform(-1.,1.)
                y=top+r*dy+11+piece*12+rng.uniform(-.5,.5)
                write(text,28+width*k+shift,y,face,fit)
    if group!='plain':line(top+len(truth)*dy)
    if group=='grid':
        for k in range(n+1):
            c.line(28+k*width,H-top,28+k*width,H-top-len(truth)*dy)
    write('Prepared for internal use.',28,517)
    c.save()
    v=fitz.open(stream=buf.getvalue(),filetype='pdf')
    pix=v[0].get_pixmap(dpi=dpi,colorspace=fitz.csGRAY,alpha=False)
    doc=fitz.open();pg=doc.new_page(width=W,height=H);pg.insert_image(pg.rect,pixmap=pix)
    shape=pg.new_shape()
    for token,x,y,size,width in words:
        at=fitz.Point(x,y)
        shape.insert_text(at,token,fontsize=size,render_mode=3,morph=(at,fitz.Matrix(width/fitz.get_text_length(token,fontsize=size),1)))
    shape.commit()
    f=out/(name+'.pdf');doc.save(f,deflate=True,no_new_id=True)
    meta[name]=dict(group=group,sha=sha(f),truth=truth)
(p/'truth.json').write_text(json.dumps(meta))
lock={k:sha(p/k) for k in ['generate.py','check.py','README.txt','truth.json']}
(p/'lock.json').write_text(json.dumps(lock,indent=2)+'\n')
