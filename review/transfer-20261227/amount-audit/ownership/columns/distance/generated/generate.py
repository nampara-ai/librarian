"""Fresh statements. The sign and currency positions move independently."""
from pathlib import Path
import fitz,json,hashlib,random,sys,subprocess

SEED=3924687140071
FONTS=Path('/usr/share/fonts/truetype')
PAGES=[
 ('copper','Metal receipts','dejavu/DejaVuSansMono','€',',',' '),
 ('estuary','Estuary works','liberation/LiberationSerif-Regular','£','.',','),
 ('packets','Packet shipments','noto/NotoSerif-Regular','€',',','split'),
 ('wheat','Wheat receipts','dejavu/DejaVuSans','$','.',','),
 ('depot','Warehouse fees','noto/NotoSansMono-Regular','€',',',' '),
]
STYLES=('plain','inline','negative_gap','trailing_gap','minus_then_currency',
        'currency_then_minus','currency_gap','suffix_currency','positive_gap',
        'compact_currency','detached_both','zero_dash')
DIGEST=lambda b:hashlib.sha256(b).hexdigest()


def sheet(i,key,title,face,unit,decimal,group,pool):
    raw=(FONTS/(face+'.ttf')).read_bytes()
    font=fitz.Font(fontbuffer=raw)
    rng=random.Random(SEED+i+50)
    width=800+16*i
    height=650+40*i
    pdf=fitz.open()
    p=pdf.new_page(width=width,height=height)
    p.insert_font(fontname='Body',fontbuffer=raw)
    xs=[101+i*4,330+i*4,538+i*9,width-34]
    top=117
    bottom=height-68
    ys=[round(top+(bottom-top)*j/12,2) for j in range(13)]
    ruled=i in (0,1,2)
    tint=(.1,.22,.28)
    def label(x,y,text,sz=10):
        p.insert_text((x,y),text,fontname='hebo',fontsize=sz,color=tint)
    label(32,43,title,19)
    label(32,69,'January 2024    /    Cost center movements',11)
    for x,head in zip(xs,['Domestic','International','Forecast']):
        label(x+9,102,head)
    targets=[]
    parts=[]
    seq=list(STYLES)*3
    rng.shuffle(seq)
    for j,style in enumerate(seq):
        row,col=divmod(j,3)
        left,right=xs[col:col+2]
        y,b=ys[row:row+2]
        if not col:
            label(33,(y+b)/2+3,'Block '+chr(65+row))
        if not ruled:
            p.draw_rect((left,y,right,b),color=None,fill=((.89,.92,.94) if (row+col)%2 else (.99,.99,.99)))
        sz=round([11.2,13.7,11.8,12.9,10.8][i]+rng.uniform(-.68,.8),2)
        base=round((y+b)/2+sz*.32,3)
        if row%4==2:
            base+=3
        w=lambda s:font.text_length(s,fontsize=sz)
        pieces=[]
        def put(s,x):
            x=round(x,3)
            assert left+1<x and x+w(s)<right-1,(key,j,x,s)
            p.insert_text((x,base),s,fontname='Body',fontsize=sz,color=(.04,.04,.08))
            pieces.append([s,x,base])
        n=pool.pop()
        groups=f'{n//100:,}'.split(',')
        groups[-1]+=decimal+f'{n%100:02d}'
        body=(group if group!='split' else ' ').join(groups)
        first,last=left+rng.randint(5,13),right-rng.randint(5,13)
        sgn=first
        before,after={
          'plain':('',''),'inline':('-',''),'negative_gap':('-',''),
          'trailing_gap':('','-'),'minus_then_currency':('-'+unit,''),
          'currency_then_minus':(unit+'-',''),'currency_gap':(unit,''),
          'suffix_currency':('-',unit),'positive_gap':('+',''),
          'compact_currency':(unit,''),'detached_both':('-'+unit,''),
          'zero_dash':('','')}[style]
        trailing=style in ('trailing_gap','suffix_currency')
        gap=sz*rng.uniform(.39,.65)
        bw=sum(map(w,groups))+2*gap if group=='split' else w(body)
        x=first+w(before) if trailing else last-bw
        if style=='zero_dash':
            put('-',last-w('-'))
        else:
            if before:
                if style in ('minus_then_currency','currency_then_minus','detached_both'):
                    put(before[0],first)
                    at=(first+x)/2 if style=='detached_both' else x-w(before[1])-.45
                    put(before[1],at)
                elif style in ('inline','compact_currency','suffix_currency'):
                    put(before,x-w(before))
                else:
                    put(before,sgn)
            if group=='split':
                for text in groups:
                    put(text,x)
                    x+=w(text)+gap
            else:
                put(body,x)
            if after:
                put(after,last-w(after))
        value=''.join(t[0] for t in pieces).replace(' ','')
        rr=[round(min(q[1] for q in pieces)-1,3),round(base-1.1*sz,3),
            round(max(q[1]+w(q[0]) for q in pieces)+1,3),round(base+.39*sz,3)]
        targets.append(dict(cell=[left,y,right,b],rect=rr,amount=value,metadata=value,
                            style=style,role='zero' if style=='zero_dash' else 'amount',
                            ambiguous=False,absent=False))
        parts.append(pieces)
    if ruled:
        for x in xs:
            p.draw_line((x,top),(x,bottom),width=.53,color=tint)
        for y in ys:
            p.draw_line((xs[0],y),(xs[-1],y),width=.53,color=tint)
    label(33,bottom+34,'An isolated hyphen indicates zero.',9)
    blob=pdf.tobytes(garbage=4,deflate=True,no_new_id=True)
    pdf.close()
    return blob,dict(id=key,design=key,mode='clean',targets=targets),dict(
        sha256=DIGEST(blob),font=face+'.ttf',font_sha256=DIGEST(raw),currency=unit,
        group=group,decimal=decimal,parts=parts,ruled=[ruled]*36)


def build(root):
    out=root/'pdfs'
    out.mkdir(parents=True)
    proof=dict(seed=SEED,designs={})
    docs=[]
    pool=random.Random(SEED).sample(range(104000000,974000000),180)
    for i,spec in enumerate(PAGES):
        blob,doc,p=sheet(i,*spec,pool)
        path=out/(doc['id']+'.pdf')
        path.write_bytes(blob)
        with fitz.open(path) as pdf:
            p['fitz144']=DIGEST(pdf[0].get_pixmap(dpi=144,colorspace=fitz.csGRAY).samples)
        p['poppler144']=DIGEST(subprocess.check_output(['pdftoppm','-singlefile','-gray','-r','144',path]))
        proof['designs'][doc['id']]=p
        docs.append(doc)
    for k,d in [('truth',docs),('proof',proof)]:
        blob=(json.dumps(d,sort_keys=True,separators=(',',':'))+'\n').encode()
        (root/(k+'.json')).write_bytes(blob)
        print(k,DIGEST(blob))


if __name__=='__main__':
    if not __debug__:
        raise ValueError('Enable assertions')
    build(Path(sys.argv[1]))
