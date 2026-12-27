"""Generate a fresh synthetic transaction test, without using benchmark examples."""
from pathlib import Path
import io, hashlib, json, random, datetime
import fitz, reportlab
from reportlab.pdfgen import canvas
from reportlab.lib.utils import ImageReader
from PIL import Image, ImageEnhance, ImageFilter
from review import sha

HERE=Path(__file__).resolve().parent
FONT=['Helvetica','Times-Roman','Courier','Helvetica-Bold']
STYLES=['single','double']
LAYERS=['clean','conflicts','degraded']
LABELS=['Dispatch', 'Portfolio', 'Reserves', 'Provisions', 'Opening', 'Closing', 'Positions',
        'Deposits', 'Obligations', 'Retentions', 'Deductions', 'Dividends', 'Revision',
        'Processing','Previous','Conditions','Location','Disposition','Compliance','Billing']
# Apply independent alphadigit damage without changing the visible image.
FAULTS=['iosel','aeoitls','eoits']
TABLE=str.maketrans('aeoitls','4301715')

def hash_bytes(b):return hashlib.sha256(b).hexdigest()
def digest(s):return hash_bytes(s.encode())

def fields(r, i):
    amount=lambda:f"{r.randint(202,19802):,}.{r.randint(0,99):02}"
    v=amount()
    date=datetime.date(2026,r.randrange(1,13),r.randrange(1,25))
    dformat=['%d-%m-%Y','%Y/%m/%d','%m.%d.%Y'][i%3]
    credit=amount(); total=amount()
    rate=f"{r.randrange(5,99)}.{r.randrange(10,99)}%"
    code=f"{r.choice(['CA','Ds','TN'])}{r.randrange(10**4,10**5)}"
    token=r.randrange(10**7,10**8)
    fs=[
        ('sum',v,v[0]+str((int(v[1])+1)%10)+v[2:]if v[1].isdigit()else v[:-1]+str((int(v[-1])+5)%10)),
        ('date',date.strftime(dformat),(date+datetime.timedelta(days=3)).strftime(dformat)),
        ('sign','-'+credit,credit),('punctuation',total,total.replace('.',',')),
        ('suffix',code,code[:-1]+str((int(code[-1])+7)%10)),
        ('missing','',str(token)),
        ('reference',str(r.randint(10**8,10**9-1)),None), ('amount',amount(),None),
        ('percent',rate,None), ('credit','('+amount()+')',None),
        ('id',f"DC-{r.randrange(10**5,10**6)}",None),
        ('subtotal',f"{r.randrange(100,1000)}.{r.randrange(10,99)}",None)]
    r.shuffle(fs); labels=r.sample(LABELS,len(fs)); rows=[]
    for j,(name,printed,bad) in enumerate(fs):
        col=j//6 if i%2 else 0; line=j%6 if i%2 else j
        x=113+257*col if i%2 else (278 if i%4==0 else 194)
        y=85+line*(57 if i%2 else 30)
        rows.append(dict(name=name,printed=printed,altered=bad,label=labels[j],
                         x=x,y=y,lx=15+257*col,shift=r.choice([-1.5,0.,1.])))
    return rows

def make(i,rows):
    w,h=520,485; font=FONT[(i//2)%4]; fs=[12,11,13][i%3]
    buf=io.BytesIO()
    c=canvas.Canvas(buf,pagesize=(w,h),invariant=1)
    c.setFont("Helvetica",17);c.drawString(14,h-31,'Account reconciliation')
    c.setFont("Helvetica",9);c.drawString(14,h-47,'Fictional register for quality review')
    c.line(15,h-57,w-10,h-57)
    for k,r in enumerate(rows):
        if (k+i)%4==1:
            c.setFillGray(.92); c.rect(r['lx']-4,h-r['y']-5,(241 if i%2 else 470),21,fill=1,stroke=0)
        c.setFillGray(.12);c.setFont("Helvetica",11)
        c.drawString(r['lx'],h-r['y'],r['label'])
        c.setFont(font,fs);c.drawString(r['x'],h-r['y'],r['printed'])
    c.showPage();c.save()
    grain=(i//4)%2
    scale=1.7 if grain else 2.5
    with fitz.open(stream=buf.getvalue(),filetype='pdf')as doc:
        pix=doc[0].get_pixmap(matrix=fitz.Matrix(scale,scale),colorspace=fitz.csGRAY)
        img=Image.frombytes('L',(pix.width,pix.height),pix.samples)
    if grain:img=ImageEnhance.Contrast(img.filter(ImageFilter.GaussianBlur(.57))).enhance(.58)
    buf=io.BytesIO();img.save(buf,format='JPEG',quality=48 if grain else 89)
    image=buf.getvalue();out={}
    for layer in LAYERS:
        pdf=io.BytesIO();c=canvas.Canvas(pdf,pagesize=(w,h),invariant=1)
        c.drawImage(ImageReader(io.BytesIO(image)),0,0,width=w,height=h)
        def add(text,x,y,face,pt):
            if not text:return
            t=c.beginText(x,h-y); t.setFont(face,pt);t.setTextRenderMode(3);t.textOut(text);c.drawText(t)
        for r in rows:
            mapping={ord(ch):TABLE[ord(ch)]for ch in FAULTS[i%3]}
            lbl=r['label'].translate(mapping) if layer=='degraded' else r['label']
            add(lbl,r['lx'],r['y'],'Helvetica',11)
            value=(r['altered'] or r['printed']) if layer!='clean' else r['printed']
            add(value,r['x']+r['shift'],r['y'],font,fs)
        c.showPage();c.save()
        out[layer]=pdf.getvalue()
    return out

def main():
    root=HERE/'study'
    root.mkdir();p=root/'source';p.mkdir()
    truth={};manifest={};casehash=set()
    for i in range(16):
        r=random.Random(digest('transaction-5-v1/'+str(i)))
        rows=fields(r,i)
        group=digest('pair-v1-'+str(i))[:18]
        images=set()
        for layer,b in make(i,rows).items():
            uid=digest(group+'/'+layer)[:18];path=p/(uid+'.pdf');path.write_bytes(b)
            with fitz.open(path)as d:images.add(hash_bytes(d[0].get_pixmap(matrix=fitz.Matrix(2,2)).samples))
            truth[uid]=dict(layer=layer,rows=rows)
            manifest[uid]=dict(pdf=sha(path),group=group)
        assert len(images)==1 and not images&casehash;casehash|=images
    raw=root/'truth.json';raw.write_text(json.dumps(truth,sort_keys=True))
    lock=dict(files={k:sha(HERE/k)for k in ['prepare_audit.py','audit.py','review.py','legacy.py','protocol.txt']},
              truth=sha(raw),manifest=manifest,reportlab=reportlab.Version,fitz=fitz.VersionBind)
    (root/'lock.json').write_text(json.dumps(lock,indent=2))
    print('Frozen',sha(root/'lock.json'))
if __name__=='__main__':main()
