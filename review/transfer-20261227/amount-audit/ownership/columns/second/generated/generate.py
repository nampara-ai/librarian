"""Intact statements with accounting columns, reference fields and dash controls."""
from pathlib import Path
from datetime import date,timedelta
from hashlib import sha256
import json,random,subprocess,sys

import fitz

SEED=288056092319
FONTS=Path('/usr/share/fonts/truetype')
# Key, title, numeric face, currency, notation, date format or reference style.
PAGES=[
 ('lakes','Lakeside stores','artifacts/carlito/Carlito_400Regular','$','US','%m/%d/%Y'),
 ('medien','Medienhaus','artifacts/jost/Jost_400Regular',chr(8364),'EU','A'),
 ('trust','Trust services','artifacts/ibm-plex-sans/IBMPlexSans_400Regular',chr(163),'US','%Y-%m-%d'),
 ('alps','Alpine freight','artifacts/dm-sans/DMSans_400Regular','CHF','CH','B'),
 ('market','Market services','noto/NotoSans-Regular',chr(8377),'IN','%d-%m-%Y'),
 ('factory','Factory accounts','liberation/LiberationMono-Regular',chr(8364),'FR','C'),
]
# The first column is a date or account reference. Codes below describe the
# remaining three slots. Frequent controls flank aligned currency entries.
ROWS=['zpa','zga','eac','pfn','azg','azp','smz','gab','mzv','cnf','kzp','dfx','per','hcf']
DASH=chr(8212)
SHORT=chr(8211)
KINDS={'z':'dash_zero','e':'long_dash','s':'short_dash','m':'missing',
       'p':'plain','a':'aligned_currency','g':'spaced_minus_currency',
       'f':'detached_minus_currency','c':'compact_currency','n':'negative',
       'v':'negative_after_currency','b':'parentheses','k':'trailing_minus',
       'd':'bare_detached','x':'explicit_plus','r':'currency_trailing','h':'compact_minus_currency'}


def digest(data):
    return sha256(data).hexdigest()


def number(n,notation):
    whole,cents=divmod(n,100)
    if notation=='IN':
        s=str(whole)
        tail=s[-3:]
        head=s[:-3]
        while head:
            tail=head[-2:]+','+tail
            head=head[:-2]
        body=tail
    else:
        separator={'US':',','EU':'.','CH':chr(8217),'FR':' '}[notation]
        body=f'{whole:,}'.replace(',',separator)
    return body+(',' if notation in ('FR','EU') else '.')+f'{cents:02d}'


def draw(key,title,face,currency,notation,fmt,index,pool):
    rng=random.Random(SEED+31*index)
    source=(FONTS/(face+'.ttf')).read_bytes()
    font=fitz.Font(fontbuffer=source)
    assert all(font.has_glyph(ord(ch)) for ch in currency+DASH+SHORT)
    width=[688,810,682,771,716,796][index]
    pitch=[39,30,36,35,34,30][index]
    top=152
    height=top+14*pitch+114
    sizes=[11.8,12.1,11.4,11.7,11.8,10.4]
    size=sizes[index]
    ruled=index in (0,3,4)
    ref=fmt in ['A','B','C']
    start=32
    first=166 if width>750 else 142
    end=width-32
    xs=[start,first,round(first+(end-first)*.335),round(first+(end-first)*.655),end]
    doc=fitz.open()
    page=doc.new_page(width=width,height=height)
    page.insert_font(fontname='Nums',fontbuffer=source)
    color=[(.10,.23,.28),(.24,.16,.31),(.08,.26,.19)][index%3]
    def label(x,y,text,sz=10,bold=False,white=False):
        page.insert_text((x,y),text,fontsize=sz,fontname='hebo' if bold else 'helv',
                         color=(1,1,1) if white else color)
    label(start,39,title.upper(),10,True)
    label(start,75,'Account activity',23,True)
    label(start,99,'January 2025    /    Posted entries',10)
    label(end-108,39,'FINANCE OFFICE',10)
    titles=['Entry ID' if ref else 'Posting date','Billed','Adjustments','Settled']
    if index%2==0:
        page.draw_rect((start,top-29,end,top),fill=color,color=None)
    for col,text in enumerate(titles):
        label(xs[col]+8,top-10,text,10,True,index%2==0)
    targets=[]
    proof=[]
    rows=ROWS.copy()
    rng.shuffle(rows)
    for r,pattern in enumerate(rows):
        y=top+pitch*r
        baseline=round(y+pitch*.5+.33*size,3)
        if not ruled:
            # The cell tone changes at every column boundary. No border stroke.
            for col,(l,u) in enumerate(zip(xs,xs[1:])):
                tone=[[(.865,.905,.923),(.986,.989,.994)],
                      [(.910,.933,.944),(.951,.963,.975)]][r%2][col%2]
                page.draw_rect((l,y,u,y+pitch),color=None,fill=tone)
        if ref:
            reference={'A':f'JV-{1900+r:04d}-07','B':f'{1050+r:04d}-{780+r:03d}',
                       'C':f'AR.{760+r:03d}-{21+r:02d}'}[fmt]
        else:
            reference=(date(2025,1,2)+timedelta(days=2*r)).strftime(fmt)
        for col,kind in enumerate('_'+pattern):
            left,right=xs[col:col+2]
            cell=[left,y,right,y+pitch]
            point=size if col else 9.7
            measure=lambda s:font.text_length(s,fontsize=point)
            edge=round(right-[5,6,7.5,6,5.25,7][index],3)
            sx=left+[5.75,8.5,7,7,6.6,9.5][index]
            cx=sx+point*1.49
            pieces=[]
            def put(text,x):
                x=round(x,3)
                assert left+1.2<x and x+measure(text)<right-1.2,(key,r,col,kind,x,text)
                page.insert_text((x,baseline),text,fontname='Nums',fontsize=point,color=(.07,.08,.1))
                pieces.append([text,x,baseline])
            style=KINDS.get(kind,'reference' if ref else 'date')
            role='amount'
            if col==0:
                role=style
                put(reference,left+7)
            elif kind in 'zesm':
                role={'z':'zero','e':'placeholder','s':'placeholder','m':'missing'}[kind]
                if kind!='m':
                    symbol={'z':'-','e':DASH,'s':SHORT}[kind]
                    put(symbol,edge-measure(symbol))
            else:
                body=number(pool.pop(),notation)
                if kind in 'agfdx':
                    if kind in 'fdx':
                        put('+' if kind=='x' else '-',sx)
                    if kind=='g':
                        # An actual encoded space between the minus and currency.
                        put('- '+currency,cx-measure('- '))
                    elif kind!='d':
                        put(currency,cx)
                    put(body,edge-measure(body))
                else:
                    text={'p':body,'n':'-'+body,'c':currency+body,
                          'v':currency+'-'+body,'b':'('+currency+body+')',
                          'k':body+'-','r':currency+body+'-','h':'-'+currency+body}[kind]
                    close=kind=='p' and col>1 and pattern[col-2] in 'zes'
                    put(text,sx if close else edge-measure(text))
            # Layout spaces are removed in comparison. Raw parts retain them.
            amount=''.join(q[0] for q in pieces).replace(' ','')
            if pieces:
                box=[round(min(q[1] for q in pieces)-1,3),round(baseline-point*1.12,3),
                     round(max(q[1]+measure(q[0]) for q in pieces)+1,3),round(baseline+point*.43,3)]
            else:
                box=[left+2,y+2,right-2,y+pitch-2]
            targets.append(dict(cell=cell,rect=box,amount=amount,metadata=amount,
                                style=style,role=role,absent=role=='missing',ambiguous=False))
            proof.append(pieces)
    bottom=top+14*pitch
    for y in range(top,bottom+1,pitch):
        if ruled or y in (top,bottom):
            page.draw_line((start,y),(end,y),color=color,width=.48)
    if ruled:
        for x in xs:
            page.draw_line((x,top),(x,bottom),color=color,width=.56)
    label(start,bottom+29,'Amount columns',10,True)
    label(start,bottom+46,'A lone hyphen means zero. Longer dashes mean no posting. Blank cells await entry.',9.4)
    label(start,height-25,title+'     /     Account activity',9)
    label(end-29,height-25,'1 / 1',9)
    blob=doc.tobytes(garbage=4,deflate=True,no_new_id=True)
    doc.close()
    detail=dict(font=face+'.ttf',font_sha256=digest(source),currency=currency,notation=notation,
                headers=titles,parts=proof,ruled=[ruled]*len(proof),size=size,sha256=digest(blob))
    return blob,dict(id=key,mode='clean',design=key,targets=targets),detail


def build(folder):
    pool=random.Random(SEED).sample(range(11000000,98390000),252)
    out=folder/'pdfs'
    out.mkdir(parents=True)
    truth=[]
    proof=dict(seed=SEED,designs={})
    for i,spec in enumerate(PAGES):
        blob,entry,detail=draw(*spec,i,pool)
        path=out/(spec[0]+'.pdf')
        path.write_bytes(blob)
        with fitz.open(path) as pdf:
            detail['fitz144']=digest(pdf[0].get_pixmap(dpi=144,colorspace=fitz.csGRAY).samples)
        pgm=subprocess.check_output(['pdftoppm','-singlefile','-gray','-r','144',path])
        detail['poppler144']=digest(pgm)
        proof['designs'][spec[0]]=detail
        truth.append(entry)
    for name,data in [('truth',truth),('proof',proof)]:
        payload=(json.dumps(data,separators=(',',':'),sort_keys=True)+'\n').encode()
        (folder/(name+'.json')).write_bytes(payload)
        print(name,digest(payload))


if __name__=='__main__':
    if not __debug__:
        raise ValueError('Enable assertions')
    build(Path(sys.argv[1]))
