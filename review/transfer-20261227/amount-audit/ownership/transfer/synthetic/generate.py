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
SEED = 398751802146480
DESIGNS = [
    ('grain','simple','liberation/LiberationMono-','Regular','Bold','US'),
    ('loom','indexed','artifacts/dm-sans/DMSans_','400Regular_Italic','700Bold','EU'),
    ('relief','identity','dejavu/DejaVuSerif','','-Bold','US'),
    ('station','indexed','noto/NotoSans-','Regular','BoldItalic','US'),
    ('camera','identity','artifacts/raleway/Raleway_','400Regular','700Bold','EU'),
]
MODES = ['clean', 'swap', 'sign', 'erased', 'intrusion', 'different', 'shift']
LABELS = ['Millet','Rye','Wheat','Sorghum','Barley','Rice','Oats','Corn','Flax','Buckwheat']
FILM = ['Atelier','Kamera','Reise','Kostueme','Ton','Licht','Standort','Bauten','Schnitt','Musik']
# Each source pair shares a row. Capital letters denote detached signs.
TEMPLATES = [
    ('T','u'), ('u','N'), ('u','P'), ('B','n'), ('p','B'),
    ('T','b'), ('t','N'), ('T','N'), ('b','u'), ('d','p')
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
        pairs[-1] = ('p','d')
    rng.shuffle(pairs)
    data = []
    for pair in pairs:
        for kind in pair:
            if kind == 'd':
                data.append(('-', 'dash'))
                continue
            lo,hi = rng.choice([(210,993), (1173,9494), (80710,99624)])
            n = rng.randint(lo, hi)
            precision = rng.choice([0,1,2,2,3]) if n>=1000 else rng.choice([1,2,2,3])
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

    def grid(xs, ys, stroke):
        for x in xs:
            ops.append(f'0.24 G {stroke} w {x} {720-ys[0]} m {x} {720-ys[-1]} l S')
        for y in ys:
            ops.append(f'0.24 G {stroke} w {xs[0]} {720-y} m {xs[-1]} {720-y} l S')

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
            shifts[at_edge] = rng.randint(1210,2950)
        for k in active:
            if not shifts[k]:
                shifts[k] = rng.choice([0,0,8,17,83,107,288])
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
        split = (i+d)%2==0 or design=='loom'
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
        cells.append(dict(value=v,style=style,cell=cell,ruled=ruled,merged=merged,face=weight,size=size,
                          box=box,edges=edges,ink=ink,split=split,shifts=shifts))

    def pair(xs, y, z, size, faces, form, alignment='RL', offset=0, stroke=.5, merged='none'):
        assert len(xs)==3
        if form=='rect':
            for l,r in zip(xs,xs[1:]):
                ops.append(f'0.31 G {stroke} w {l} {720-z} {r-l} {z-y} re S')
        for j in range(2):
            margin=rng.choice([2.65,3.45,3.7,4.15,5.25,6.2])
            place([xs[j],y,xs[j+1],z],size,faces[j],form!='open',
                  alignment[j],margin,offset,merged)

    if design=='grain':
        label(22,41,'Storage receipts',17)
        label(26,74,'Commodity')
        label(194,74,'Booked')
        label(330,74,'Delivered')
        xs=[116,297,509]
        ys=[85,114,158,192,253,285,316,381,417,461,528]
        grid(xs,ys,.38)
        for k,(a,b) in enumerate(zip(ys,ys[1:])):
            delta=[0,-6,2,12,0,-1,-13,2,6,0][k]
            label(26,(a+b)/2+3+delta,LABELS[k])
            pair(xs,a,b,12,[int(k in [3,9]),k%2],'grid',
                 'RR' if k==3 else 'CC' if k==7 else 'RL',delta)
    elif design=='loom':
        label(20,42,'Weberei',18)
        xs=[66,168,285,393,519]
        ys=[99,120,139,161,183,212]
        grid(xs,ys,1.15)
        for l,s in zip(xs,['Garn','Stoff','Farbe','Zoll']):
            label(l+10,88,s,9)
        for k,(a,b) in enumerate(zip(ys,ys[1:])):
            label(21,a+13,['Ost','Mitte','Hafen','West','Nord'][k],8)
            for col in [0,2]:
                pair(xs[col:col+3],a,b,8.3+0.5*(k%3),[int(k==4),int(col==2)],'grid',
                     'LL' if col==2 and k in [1,4] else 'RL',k%3-1)
    elif design=='relief':
        label(24,55,'Relief fund allocations',18)
        label(24,78,'Quarterly disbursements')
        xs=[25,145,269,390,509]
        ys=[108,143,209,252,287,348,390]
        for k,(a,b) in enumerate(zip(ys,ys[1:])):
            if k in [1,4]:
                pair(xs[::2],a,b,15.25,[1,1],'rect','RL' if k==1 else 'CC',
                     11 if k==1 else -9,1.45,'columns')
            else:
                for col in [0,2]:
                    pair(xs[col:col+3],a,b,10.8,[0,k%2],'rect',
                         'RL' if k!=2 else 'LR',0,.63)
    elif design=='station':
        label(26,54,'Station ledger',20)
        xs=[26,140,272,394,515]
        ys=[121,153,211,247,297,343,387]
        for l,s in zip(xs,['East','Central','Bay','Delta']):
            label(l+15,103,s)
        # Two parallel blocks. Opposite pairs span two rows at the ends.
        for side,intervals in [(0,[0,2,3,4,5,6]), (2,[0,1,2,3,4,6])]:
            for r,s in zip(intervals,intervals[1:]):
                span=s-r>1
                pair(xs[side:side+3],ys[r],ys[s],10.5,[r%2,int(span)],
                     'rect','CC' if r==3 else 'RL',(-19 if side else 15) if span else 0,
                     .92 if span else .28,'rows' if span else 'none')
    else:
        label(38,51,'Filmproduktion',19)
        label(172,91,'Projekt')
        label(354,91,'Studio')
        for k in range(10):
            a=111+48*k
            b=a+40
            label(38,a+24,FILM[k],10)
            pair([120,289,503],a,b,12+k%4,[k%2,int(k in [1,4,9])],
                 'open','RL' if k not in [4,8] else 'RR')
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
