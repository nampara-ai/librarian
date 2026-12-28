"""Intact paired financial series with independent rate controls."""
from pathlib import Path
import hashlib,json,random,sys,subprocess
import fitz

SEED=13245760100638
FONTS=Path('/usr/share/fonts/truetype')
# Coded as first amount, second amount, rate relationship.
PAGES=[
 ('mill','artifacts/inter/Inter_400Regular','Flour mill','Operating expense movements',
  ('Prior expense','Movement','Change %'),[183,309,445,577],10.8,
  'uf= up= un= uf= uf= uu= up= uf= un= uf= uu= uf='),
 ('studio','liberation/LiberationSerif-Regular','Studio cooperative','Department budget review',
  ('Allocation','Movement','Change %'),[173,313,456,581],12.4,
  'up= uf= uf= un= uu= uf= ud- ub= uf= umm uf= up='),
 ('supply','artifacts/lato/Lato_400Regular','Civic supply','Contribution and margin movement',
  ('Q1 change','Q2 change','Margin %'),[179,307,440,577],11.6,
  'uf= pu= uf= uf= up= uf= nu= uf! tu! uf= un! uf='),
 ('rail','liberation/LiberationSans-Regular','Rail services','Divisional performance',
  ('East change','West change','Yield %'),[161,291,434,567],10.3,
  'tu! uu= tu! tu! nu! tu= tu! up= tu! uf= tu! uu='),
 ('pool','noto/NotoSerifDisplay-Regular','Cedar clearing','Settlement movements',
  ('Desk A','Desk B','Return %'),[190,313,451,576],11.9,
  'uf= tu! uf= up= tu! uf= tu! uu= uf! tu= uf= tu!'),
 ('quay','noto/NotoSansMono-Regular','Quay exchange','Trading adjustments',
  ('Gross change','Net change','Rate %'),[154,298,442,577],10.7,
  'uf= mm- tu! dm= un= ud- udm mf= uf! ut= df= umm'),
]
LABELS=['Materials','Storage','Assembly','Utilities','Distribution','Transport',
        'Maintenance','Packaging','Services','Licensing','Leasehold','Training']
KINDS={'u':'plain','p':'positive','f':'lead_detached','n':'lead_inline',
       't':'trail_detached','b':'parentheses','d':'em_dash','m':'missing'}
DASH=chr(0x2014)


def digest(b):
    return hashlib.sha256(b).hexdigest()


def doc_for(i,spec,rng,amounts,rates):
    key,filename,brand,title,head,xs,size,rows=spec
    raw=(FONTS/(filename+'.ttf')).read_bytes()
    font=fitz.Font(fontbuffer=raw)
    doc=fitz.open()
    page=doc.new_page(width=612,height=792)
    page.insert_font(fontname='Amt',fontbuffer=raw)
    ink=[(.09,.20,.29),(.10,.27,.24),(.32,.15,.17)][i%3]
    ruled=i in (1,3)
    def label(x,y,text,sz=10,bold=False):
        page.insert_text((x,y),text,fontname='hebo' if bold else 'helv',
                         fontsize=sz,color=ink)
    label(35,55,brand.upper(),11,True)
    label(35,89,title,21,True)
    label(35,115,'June 2025    /    USD in thousands',10)
    label(487,55,'FINANCE',10,True)
    label(40,160,'Department',10,True)
    for x,s in zip(xs[1:],head):
        label(x-fitz.get_text_length(s,fontname='hebo',fontsize=10)-9,160,s,10,True)
    top=174
    pitch=[37,34,42,36,39,41][i]
    targets=[]
    parts=[]
    rowinfo=[]
    anchor=xs[1]+[7,8,6, -7,0,6][i]
    for k,code in enumerate(rows.split()):
        a,b,relation=code
        y=top+k*pitch
        baseline=round(y+pitch*.5+.33*size,3)
        if k%2==0 and i in (0,2,5):
            page.draw_rect((35,y,xs[-1],y+pitch),fill=(.945,.962,.975),color=None)
        label(40,baseline,LABELS[k],9.5)
        hidden=key=='pool' and (a=='t' or b=='f')
        ambiguous=hidden or (key in ('quay','supply') and code[:2] in ('tu','uf'))
        seam=xs[1]+(9 if hidden and a=='t' else -9 if hidden else 0)
        edges=[xs[0],seam,xs[2],xs[3]]
        # A trailing marker receives a private column margin on mixed sheets.
        if not hidden and not ruled and a=='t' and i!=3:
            edges[1]=xs[1]+14
        basis=amounts.pop()
        change=amounts.pop()
        if i<2:
            change=rng.randrange(100000,930000)
            while change in amounts or change in used or round(10000*change/basis) in used_rates:
                change=rng.randrange(100000,930000)
            rate=round(10000*change/basis)
        else:
            rate=rates.pop()
            while rate in used_rates:
                rate=rates.pop()
        used_rates.add(rate)
        assert basis not in used and change not in used
        used.update((basis,change))
        negative=b in ('f','n','t','b')
        rate_kind={'=':'n' if negative else 'p','!':'p' if negative else 'n',
                   '-':'d','m':'m'}[relation]
        rowinfo.append(dict(index=k,pattern=code,ambiguous=ambiguous,
                            economic_link='computed' if i<2 else 'independent'))
        for col,(kind,n) in enumerate([(a,basis),(b,change),(rate_kind,rate)]):
            left,right=edges[col:col+2]
            cell=[left,y,right,y+pitch]
            pc=col==2
            body=f'{n//100:,}.{n%100:02d}'+('%' if pc else '')
            literal={'u':body,'p':'+'+body,'n':'-'+body,'b':'('+body+')',
                     'd':DASH,'m':'','t':body+'-','f':'-'+body}[kind]
            w=lambda text:font.text_length(text,fontsize=size)
            # Digit anchors stay fixed across the repeated series.
            end=xs[col+1]-[17 if i!=4 else 30,10,10][col]
            if key=='pool' and col==1:
                end=xs[1]+30+w(body)
            pieces=[]
            def put(s,x):
                x=round(x,3)
                assert left+1.3<x and x+w(s)<right-1.3,(key,k,col,s,left,right,x,w(s))
                page.insert_text((x,baseline),s,fontsize=size,fontname='Amt',color=(.06,.07,.09))
                pieces.append([s,x,baseline])
            if kind in ('t','f'):
                mid=anchor if col==0 or i==4 else xs[1]+7
                if kind=='t' and col==1:
                    mid=xs[2]-6
                    end-=22
                if kind=='t':
                    put(body,end-w(body))
                    put('-',mid-w('-')/2)
                else:
                    put('-',mid-w('-')/2)
                    put(body,end-w(body))
            elif kind=='d':
                put(DASH,end-w(DASH))
            elif kind!='m':
                put(literal,end-w(literal))
            if pieces:
                box=[round(min(p[1] for p in pieces)-1,3),round(baseline-size*1.15,3),
                     round(max(p[1]+w(p[0]) for p in pieces)+1,3),round(baseline+.43*size,3)]
            else:
                box=[left+2,y+2,right-2,y+pitch-2]
            style=('rate_' if pc else '')+KINDS[kind]
            targets.append(dict(cell=cell,rect=box,amount=literal,metadata=literal,style=style,
                                ambiguous=ambiguous and not pc,absent=kind=='m'))
            parts.append(pieces)
    bottom=top+12*pitch
    for y in range(top,bottom+1,pitch):
        if ruled or y in (top,bottom) or (i==2 and (y-top)%(4*pitch)==0):
            page.draw_line((35,y),(xs[-1],y),color=ink,width=.52)
    if ruled:
        for x in [35]+xs:
            page.draw_line((x,top),(x,bottom),color=ink,width=.44)
    label(35,bottom+31,'Amounts are rounded to two decimal places.',9)
    label(35,754,brand+'    /    Finance office',9)
    label(529,754,'1 / 1',9)
    blob=doc.tobytes(garbage=4,deflate=True,no_new_id=True)
    doc.close()
    return blob,dict(id=key,mode='clean',design=key,targets=targets),dict(
        font=filename+'.ttf',font_sha256=digest(raw),sha256=digest(blob),size=size,
        ruled=[ruled]*len(parts),parts=parts,rows=rowinfo,headers=head)


def build(folder):
    rng=random.Random(SEED)
    amounts=rng.sample(range(1170000,9300000),144)
    rates=rng.sample(range(118,3920),100)
    out=folder/'pdfs'
    out.mkdir(parents=True)
    truth=[]
    proof=dict(seed=SEED,designs={})
    for i,spec in enumerate(PAGES):
        blob,entry,detail=doc_for(i,spec,rng,amounts,rates)
        path=out/(entry['id']+'.pdf')
        path.write_bytes(blob)
        with fitz.open(path) as doc:
            detail['fitz144']=digest(doc[0].get_pixmap(dpi=144,colorspace=fitz.csGRAY).samples)
        pgm=subprocess.check_output(['pdftoppm','-singlefile','-gray','-r','144',path])
        detail['poppler144']=digest(pgm)
        proof['designs'][entry['design']]=detail
        truth.append(entry)
    for name,data in [('truth',truth),('proof',proof)]:
        payload=(json.dumps(data,separators=(',',':'),sort_keys=True)+'\n').encode()
        (folder/(name+'.json')).write_bytes(payload)
        print(name,digest(payload))


if __name__=='__main__':
    if not __debug__:
        raise ValueError('Enable assertions')
    used,used_rates=set(),set()
    build(Path(sys.argv[1]))
