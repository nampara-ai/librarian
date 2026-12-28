"""Independent matched statement designs. Pass the pinned synthetic PDF writer and a fresh output directory."""
import argparse
from hashlib import sha256
import importlib.util
import json
import logging
from pathlib import Path
import random
import string

import fitz

WRITER = 'df3625f89c1554356ce9ac968680d9bf32f68620ea2f4c7952a3828a421a441e'
SEED = 43105721994752
DESIGNS = [
    ('salt','indexed','noto/NotoSerif-','Regular','Bold','US'),
    ('permit','identity','dejavu/DejaVuSansCondensed','','-BoldOblique','EU'),
    ('books','simple','liberation/LiberationSerif-','Regular','Bold','US'),
    ('theatre','indexed','liberation/LiberationSans-','Italic','Bold','EU'),
    ('forest','identity','noto/NotoSansMono-','Regular','Bold','US'),
]
MODES = ['clean', 'swap', 'sign', 'erased', 'intrusion', 'different', 'shift']
LABELS = ['Brine','Water','Gas','Freight','Port','Stores','Testing','Packing','Rent','Power']
TREES = ['Maple','Oak','Ash','Elm','Pine','Spruce','Lime','Aspen','Cedar','Fir']
# Uppercase entries have a widely detached sign.
TEMPLATES = [
    ('u','N'), ('T','u'), ('n','P'), ('B','t'), ('u','B'),
    ('T','n'), ('p','N'), ('b','N'), ('T','b'), ('d','u')
]


def digest(data):
    return sha256(data).hexdigest()


def writer(path):
    assert digest(path.read_bytes()) == WRITER
    spec = importlib.util.spec_from_file_location('writer', path)
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def changes(mode, weight, locale):
    group, dec = (',', '.') if locale == 'US' else ('.', ',')
    if mode == 'clean':
        return {}
    if mode == 'swap':
        return {',':'.', '.':','}
    if mode == 'sign':
        return {'-':'+','+':'-','(':'[',')':']'}
    if mode == 'erased':
        return {'(':' ',')':' ','+':' ','-':' ',dec:' ',group:' '}
    if mode == 'intrusion':
        return {group:'-', dec:'+', '-':dec, '+':group}
    if mode == 'different':
        return {'(':'k',')':'l','-':'j','+':'h'} if weight else {',':'.','.':','}
    assert mode == 'shift'
    letters = 'abcdefghij' if weight else 'QRSTUVWXY'+'Z'
    return {**dict(zip(string.digits, letters)), '(':':', ')':';', '-':'~', '+':'=', ',':'.', '.':','}


def samples(rng, locale):
    pairs = list(TEMPLATES)
    if rng.getrandbits(1):
        pairs[-1] = ('u','d')
    rng.shuffle(pairs)
    data = []
    for pair in pairs:
        for kind in pair:
            if kind == 'd':
                data.append(('-', 'dash'))
                continue
            lo,hi = rng.choice([(105,828), (1200,8561), (34920,61705)])
            n = rng.randint(lo, hi)
            precision = rng.choice([0,1,2,2,2]) if n>=1000 else rng.choice([1,2,2,3])
            base = f'{n:,}'
            if precision:
                base += '.' + ''.join(rng.choices(string.digits,k=precision))
            if locale == 'EU':
                base = base.translate(str.maketrans(',.', '.,'))
            amount = {'u':base, 'n':'-'+base, 't':base+'-',
                      'b':'('+base+')', 'p':'+'+base}[kind.lower()]
            style = 'plain' if kind == 'u' else 'wide' if kind.isupper() else 'compact'
            data.append((amount,style))
    return data


def draw(fonts, design, values):
    ops, cells = [], []
    d = [s[0] for s in DESIGNS].index(design)
    rng = random.Random(SEED+5000+d)

    def label(x, y, s, size=10):
        ops.append(f'0.19 g BT /T {size} Tf {x} {720-y} Td ({s}) Tj ET')

    def place(cell, size, weight, ruled, align, margin, offset, merged):
        i = len(cells)
        left,top,right,bottom = cell
        y = round((top+bottom)/2+size*.335+offset,3)
        f = fonts[weight]
        v,style = values[i]
        # Each offset is the extra advance after the indexed glyph.
        shifts = [0]*len(v)
        active = []
        if len(v)>1:
            if v[0] in '(+-':
                active.append(0)
            if v[-1] in ')-':
                active.append(len(v)-2)
        if style == 'wide':
            # For parenthesized values, detach the mark at the aligned edge.
            at_edge = active[-1] if align=='R' else active[0]
            shifts[at_edge] = rng.randint(1220,3225)
        for k in active:
            if not shifts[k]:
                shifts[k] = rng.choice([0,0,34,72,116,177,268])
        widths = [f['width'][c]*size/1000 for c in v]
        advances = [w+s*size/1000 for w,s in zip(widths,shifts)]
        available = right-left-margin-2.1
        assert sum(advances) <= available,(design,i,v,available,sum(advances))
        start = round(right-margin-sum(advances) if align=='R' else left+margin, 4)
        if align=='C':
            start=round((left+right-sum(advances))/2,4)
        edges = [start]
        ink = []
        for w,a in zip(widths,advances):
            ink.append((edges[-1],edges[-1]+w))
            edges.append(edges[-1]+a)
        box = [round(start-1.45,3),round(y-1.05*size,3),
               round(edges[-1]+1.45,3),round(y+.4*size,3)]
        assert left<box[0]<box[2]<right and top<box[1]<box[3]<bottom, (design,i,cell,box)
        encode = lambda c: f"<{f['codes'][c]:0{f['size']}x}>"
        split = (i+2*d)%3==1 or design=='books'
        if split:
            # Separate text objects for detached groups.
            first = 0
            for k,c in enumerate(v):
                if shifts[k] or k==len(v)-1:
                    chars = ''.join(encode(ch)[1:-1] for ch in v[first:k+1])
                    ops.append(f"0 g BT /F{weight} {size} Tf {edges[first]:.4f} {720-y:.4f} Td <{chars}> Tj ET")
                    first = k+1
        else:
            chars = ' '.join(encode(ch)+(f' {-gap}' if gap else '') for ch,gap in zip(v,shifts))
            ops.append(f"0 g BT /F{weight} {size} Tf {start} {720-y:.4f} Td [{chars}] TJ ET")
        cells.append(dict(value=v,style=style,cell=cell,ruled=ruled,merged=merged,baseline=y,face=weight,size=size,
                          box=box,edges=edges,ink=ink,split=split,shifts=shifts))

    def segment(x,y,r,b,width):
        ops.append(f'0.26 G {width} w {x} {720-y} m {r} {720-b} l S')

    def pair(xs, y, z, size, faces, offsets, form='box', alignment='RL',
             stroke=.61, merged='none'):
        l,mid,r=xs
        # Edge order is left, top, right, bottom.
        sides=[[1]*4 for _ in range(2)]
        if form=='box':
            for left,right in zip(xs,xs[1:]):
                ops.append(f'0.31 G {stroke} w {left} {720-z} {right-left} {z-y} re S')
        elif form=='open':
            sides=[[0]*4 for _ in range(2)]
        elif form!='grid':
            if form=='cap':
                segment(l,y,r,y,stroke)
                for s in sides:
                    s[3]=0
            else:
                segment(l,y,r,y,stroke)
                segment(l,z,r,z,stroke)
            if form!='ends':
                segment(l,y,l,z,stroke)
                segment(r,y,r,z,stroke)
            else:
                sides[0][0]=sides[1][2]=0
            span={'lower':.5,'upper':.25,'center':.5,'absent':0,'ends':1,'cap':1}[form]
            sides[0][2]=sides[1][0]=span
            if span:
                start={'lower':.5,'center':.25}.get(form,0)
                segment(mid,y+start*(z-y),mid,y+(start+span)*(z-y),stroke)
        for j in range(2):
            margin=rng.choice([2.75,3.2,4.4,5.15,6.7,7.9])
            place([xs[j],y,xs[j+1],z],size,faces[j],min(sides[j])==1,
                  alignment[j],margin,offsets[j],merged)
            cells[-1]['side_fraction']=sides[j]

    if design=='salt':
        label(35,51,'Saltworks dispatch register',17)
        label(202,79,'Plant')
        label(383,79,'Harbor')
        top=94.5
        for k,height in enumerate([25,57,19,72,32,24,110,23,48,41]):
            bottom=top+height
            xs=[95+(k%3)*7.5,300-(k%4)*15.5,519-(k%5)*4.5]
            label(28,top+height/2+3,LABELS[k],9)
            if k in [3,6]:
                ops.append(f'0.61 G 0.37 w {xs[0]-3.5} {720-bottom-3.5} {xs[2]-xs[0]+7} {height+7} re S')
            offsets=[(0,0),(-11,-9),(0,0),(18,18),(-4,4),(0,0),(-34,29),(0,0),(-6,-5),(3,3)]
            pair(xs,top,bottom,10.25 if height<=32 else 13.5,[k%2,int(k in [0,6,9])],
                 offsets[k],stroke=[.24,.57,1.22][k%3])
            top=bottom+9
    elif design=='permit':
        label(19,46,'Gebuehren',19)
        xs=[29.5,139,249.5,370,515.5]
        ys=[78.5,94.5,119,190.5,208.5,251]
        for x,title in zip(xs,['West','Hafen','Sued','Mitte']):
            label(x+7,67,title,9)
        for i,x in enumerate(xs):
            segment(x,ys[0],x,ys[-1],.38 if i%2 else 1.29)
        for i,y in enumerate(ys):
            segment(xs[0],y,xs[-1],y,.48 if i%2 else .92)
        for k,(a,b) in enumerate(zip(ys,ys[1:])):
            for side in [0,2]:
                delta=[(0,0),(-1.25,1.5),(-20,-20),(0,0),(1.5,3.75)][k]
                if side and k==2:
                    delta=(16,18)
                pair(xs[side:side+3],a,b,[7.6,9,11.2,8.35,10.1][k],[int(k==4),side//2],
                     delta,'grid','RR' if side and k==1 else 'RL')
    elif design=='books':
        label(42,54,'Bookseller settlements',18)
        label(42,75,'Domestic and international')
        xs=[41.5,157.5,282,386.5,501]
        ys=[101,178,202,248,285,382,402.5,435]
        for k,(a,b) in enumerate(zip(ys,ys[1:])):
            if k%2==0:
                pair(xs[::2],a,b,14.25,[1,k//2%2],
                     [(-19,-19),(4,2),(26,-22),(0,0)][k//2],
                     alignment='CC' if k==2 else 'RL',stroke=1.66,merged='columns')
            else:
                for side in [0,2]:
                    pair(xs[side:side+3],a,b,10,[0,side//2],(0,0),stroke=.38)
    elif design=='theatre':
        label(19,46,'Buehnenkosten',18)
        xs=[18,140.5,275.5,389.5,518]
        ys=[83,145,167,250,278,326.5,355,436.5]
        for x,s in zip(xs,['Saal','Bau','Musik','Licht']):
            label(x+12,74,s,9)
        for side,spans in [(0,[0,2,3,5,6,7]),(2,[0,1,3,4,5,7])]:
            for k,(a,b) in enumerate(zip(spans,spans[1:])):
                large=b==a+2
                dy=[(-21,-18),(22,22),(0,0),(-4,4),(19,-19)][k] if large else (0,0)
                pair(xs[side:side+3],ys[a],ys[b],11.75 if large else 10.5,[int(large),k%2],dy,
                     alignment='LL' if k==3 else 'RL',stroke=.94 if large else .27,
                     merged='rows' if large else 'none')
    else:
        label(33,64,'Forest products',20)
        label(183,91,'North tract')
        label(374,91,'South tract')
        forms=['open','upper','box','ends','center','absent','cap','box','lower','open']
        for k,form in enumerate(forms):
            a=107+53*k
            label(33,a+21,TREES[k],10)
            pair([111.5,313,504.5],a,a+36,12.25,[k%2,int(k in [3,7,8])],
                 (1,-1) if k%3==1 else (0,0),form,stroke=.71)
    assert len(cells)==20
    for i,c in enumerate(cells):
        x,y,z,w=c['cell']
        assert 0<x<z<540 and 0<y<w<720
        for other in cells[:i]:
            a,b,u,t=other['cell']
            assert z<=a or u<=x or w<=b or t<=y
    return '\n'.join(ops).encode(), cells


def render_marks(path, cells):
    with fitz.open(path) as doc:
        assert len(doc)==1
        raster=doc[0].get_pixmap(dpi=288, colorspace=fitz.csGRAY)
        measured = 0
        for c in cells:
            for k,ch in enumerate(c['value']):
                if ch in string.digits:
                    continue
                a,b = c['ink'][k]
                _,y,_,t=c['box']
                assert min(raster.pixel(i,j)[0] for i in range(int(a*4)+1, int(b*4))
                           for j in range(int(y*4)+1,int(t*4)))<120
                measured += 1
    return measured


def generate(writer_path, folder):
    mod = writer(writer_path)
    rng = random.Random(SEED)
    truth = []
    proof = dict(writer=WRITER, seed=SEED, designs={})
    pdfs = folder/'pdfs'
    pdfs.mkdir(parents=True)
    for key,family,stem,w0,w1,locale in DESIGNS:
        fontpaths = [stem+w0,stem+w1]
        fonts = [mod.program(family,p,i,rng) for i,p in enumerate(fontpaths)]
        ops, original = draw(fonts, key, samples(rng, locale))
        details=dict(locale=locale, geometry=family, content=digest(ops), files={},
                     faces=[dict(source=p+'.ttf',sha256=f['hash'],subset=digest(f['data']))
                            for p,f in zip(fontpaths, fonts)],
                     ruled=[c['ruled'] for c in original],
                     merged=[c['merged'] for c in original],
                     side_fraction=[c['side_fraction'] for c in original],
                     baseline=[c['baseline'] for c in original],
                     split=[c['split'] for c in original],
                     shifts=[c['shifts'] for c in original],
                     weight=[c['face'] for c in original], size=[c['size'] for c in original])
        proof['designs'][key]=details
        for mode in MODES:
            maps = [changes(mode,i,locale) for i in (0,1)]
            tables = [str.maketrans(m) for m in maps]
            data=mod.document(ops,fonts,tables)
            ident=f'{rng.getrandbits(80):020x}'
            path=pdfs/(ident+'.pdf')
            assert not path.exists()
            path.write_bytes(data)
            labels = [dict(c,metadata=c['value'].translate(tables[c['face']]).replace(' ','')) for c in original]
            images=mod.verify(path,labels,mode=='clean')
            if mode=='clean':
                details['images']=images
                details['ink_marks']=render_marks(path,original)
            assert images == details['images']
            details['files'][mode] = dict(id=ident,maps=maps,sha256=digest(data))
            truth.append(dict(id=ident,design=key,mode=mode,
                              targets=[dict(rect=c['box'],cell=c['cell'],style=c['style'],
                                            amount=c['value'],metadata=c['metadata']) for c in labels]))
    for name,data in [('truth',truth), ('proof',proof)]:
        payload=(json.dumps(data, separators=(',',':'),sort_keys=True)+'\n').encode()
        (folder/(name+'.json')).write_bytes(payload)
        print(name,len(payload),digest(payload))


if __name__=='__main__':
    if not __debug__:
        raise ValueError('Enable Python assertions')
    cli=argparse.ArgumentParser(description=__doc__)
    cli.add_argument('writer_path',type=Path)
    cli.add_argument('folder',type=Path,nargs='?',default=Path('.'))
    logging.getLogger('fontTools').setLevel(logging.ERROR)
    generate(**vars(cli.parse_args()))
