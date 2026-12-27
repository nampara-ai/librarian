from pathlib import Path
import hashlib,json,io,time,os,random
import fitz
import numpy as np
from PIL import Image,ImageDraw,ImageFilter,ImageFont
from scipy.ndimage import uniform_filter
from recover import recover
D=Path(__file__).parent.resolve()
seed=70516889
def sha(f):return hashlib.sha256(Path(f).read_bytes()).hexdigest()
def save(name,info):(D/name).write_text(json.dumps(info,indent=2))
def load(name):return json.loads((D/name).read_bytes())
def slug(key):return hashlib.sha256((str(seed)+key).encode()).hexdigest()[:12]
def pdf(im,fn):
    data=io.BytesIO()
    im.save(data,format='PNG',compress_level=3)
    f=fitz.open()
    f.new_page(width=432,height=324).insert_image(f[0].rect,stream=data.getvalue())
    assert not f[0].get_text() and len(f[0].get_images())==1
    fn.write_bytes(f.tobytes(no_new_id=True,garbage=4))
def text(i):
    r=random.Random(seed+i)
    depot=['Orchard','Willow','Heather','Creek','Elm','Stone','Western','South','East','River','Moor','Ocean'][i]
    item=r.choice(['green labels','safety straps','supply packs','metal tins','amber lenses','wire baskets'])
    owner=r.choice(['Jules Gordon','Taylor Brown','Anne Morris','Ruth Ross','Walter Berry','Carla Nguyen'])
    day=r.choice(['Thursday','Friday','Monday','Tuesday','Wednesday'])
    qty=r.randrange(17,230)
    code=r.randrange(123124,976543)
    price=r.randrange(12,56)
    month=r.choice(['April','July','December','August','May'])
    if i%4==0:
        return [depot+' operations memorandum',f'Supply record {code}',f'The driver collected {qty} boxes of {item}.',
        'Our receiving office checked the packing list.',f'Please notify {owner} before {day}.','Copy the inventory notice to the west office.',f'Keep this receipt until {month} 2028.']
    if i%4==1:
        return [depot+' distribution office',f'Arrival ticket {code}',f'Verified by {owner}',f'Contents include {qty} cartons of {item}.',f'Unit price {price} dollars',f'Invoice total {price*qty} dollars',f'Scheduled departure on {day}.']
    if i%4==2:
        return [depot+' farm service',f'File number {code}',f'Dear {owner},',f'We sent your order of {qty} {item} on {day}.','You can return any unopened items for credit.',f'The return period ends in {month} 2027.','Thank you for supporting local suppliers.']
    return [depot+' county archives',f'Index entry {code}',f'Contact person {owner}',f'The county recorded a delivery of {qty} {item}.','A second copy of the record remains in storage.',f'An inspection is planned for {month} 2029.',f'Please file your reply on {day}.']
def paint(i,rows):
    face=['Sans','Serif','Mono'][i%3]
    base=Path('/usr/share/fonts/truetype/liberation')/('Liberation'+face)
    out=Image.new('L',(1200,900),'white')
    d=ImageDraw.Draw(out)
    for j,t in enumerate(rows):
        sz=(40 if j==0 else (26+3*(i%2)))
        font=ImageFont.truetype(str(base)+('-Bold.ttf'if j==0 else '-Regular.ttf'),sz)
        assert d.textlength(t,font=font)<1050
        d.text((73,86+j*92),t,font=font,fill=18)
    if i%2:d.line([(72,158),(1040,158)],fill=65,width=2)
    return out
def shade(im,i,kind):
    rng=np.random.default_rng(seed+i*193+len(kind))
    ink=1.-np.array(im,dtype=np.float32)/255.
    y,x=np.mgrid[0:1:900j,0:1:1200j].astype(np.float32)
    if kind=='clean':return im
    if kind=='uniform':a=252.-(18+4*(i%4))*ink
    if kind in ('gradient','blur'):
        bg=251.-40*x-12*y+7*np.sin(10*y+2*x)
        gain=(25+6*(i%3))*(1-.30*x)
        if kind=='blur':
            ink=np.array(Image.fromarray((ink*255).astype(np.uint8)).filter(ImageFilter.GaussianBlur(.85)),dtype=np.float32)/255
            a=bg-gain*ink+rng.normal(size=x.shape).astype(np.float32)*3.5
        else:a=bg-gain*ink
    if kind=='stamp':
        a=250.-29*ink
        a[795:857,785:1070]=48.
    if kind=='blank':a=x*0+(250 if i%2 else 255)
    if kind=='grain':a=234.-13*x+rng.normal(size=x.shape)*[2,5,10][i%3]
    if kind=='ruled':
        a=246.-12*x
        a[115:800:34,50:1140]-=28
        a[100:800,180:1100:100]-=22
    if kind=='shapes':
        a=232.+10*np.sin(30*y+11*x)
        for n in range(7):
            a[((x-rng.random())**2+(y-rng.random())**2)<.003]-=20
    return Image.fromarray(np.clip(np.rint(a),0,255).astype(np.uint8))
def make():
    assert os.sched_getaffinity(0)=={8}
    for name in ['raw','boost']:(D/name).mkdir()
    entries={}; clocks=[]
    def emit(k,source,group,raw,rows):
        key=slug(k)
        assert key not in entries
        first=D/'raw'/f'{key}.pdf'
        second=D/'boost'/f'{key}.pdf'
        pdf(raw,first)
        t=time.perf_counter();out,why=recover(raw); clocks.append((time.perf_counter()-t)*1000)
        if out is raw:os.link(first,second)
        else:pdf(out,second)
        entries[key]=dict(source=source,group=group,truth=rows,decision=why,raw=sha(first),boost=sha(second))
    for i in range(12):
        rows=text(i); im=paint(i,rows)
        for group in ('clean','uniform','gradient','blur','stamp'):emit(f'{i}{group}',i,group,shade(im,i,group),rows)
    for n,group in enumerate(('blank','grain','ruled','shapes')):
        for j in range(3):emit(f'n{n}.{j}',12+n*3+j,group,shade(Image.new('L',(1200,900),'white'),j,group),[])
    save('manifest.json',entries);save('timing.json',clocks)
    print(len(entries),np.mean(clocks),flush=True)
if __name__=='__main__':make()
