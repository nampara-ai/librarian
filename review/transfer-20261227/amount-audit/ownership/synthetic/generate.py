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
SEED = 275508599610394581
DESIGNS = [
    ('clinic','indexed','carlito/Carlito','400Regular','700Bold','US'),
    ('museum','identity','jost/Jost','400Regular_Italic','700Bold','EU'),
    ('port','simple','lora/Lora','400Regular','700Bold_Italic','US'),
    ('paper','indexed','manrope/Manrope','400Regular','700Bold','EU'),
    ('orchard','identity','eczar/Eczar','400Regular','700Bold','US'),
]
MODES = ['clean', 'swap', 'sign', 'erased', 'intrusion', 'different', 'shift']
LABELS = ['Facility','Materials','Transport','Staff','Utilities','Security','Repairs',
          'Fees','Tools','Rent']
ARCHIVE = ['GEBAEUDE','MATERIAL','TRANSPORT','PERSONAL','ENERGIE','WACHE','WARTUNG',
           'ABGABEN','WERKZEUG','MIETE']
# Capital letters mark detached signs. Odd-width layouts break some pairs at row ends.
TEMPLATES = [
    ('u', 'N'), ('T','u'), ('u','P'), ('B','n'), ('t','B'),
    ('T','p'), ('b','N'), ('p','u'), ('n','b'), ('u','d')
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
        pairs[-1] = ('d','u')
    rng.shuffle(pairs)
    data = []
    for pair in pairs:
        for kind in pair:
            if kind == 'd':
                data.append(('-', 'dash'))
                continue
            lo,hi = rng.choice([(170,994), (1032,9321), (11488,75659)])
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

    def grid(xs, ys):
        for x in xs:
            ops.append(f'0.42 G 0.52 w {x} {720-ys[0]} m {x} {720-ys[-1]} l S')
        for y in ys:
            ops.append(f'0.42 G 0.52 w {xs[0]} {720-y} m {xs[-1]} {720-y} l S')

    def place(cell, size, weight, ruled, align, margin):
        i = len(cells)
        left,top,right,bottom = cell
        y = round((top+bottom)/2+size*.335,3)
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
            shifts[at_edge] = rng.randint(1190,3330)
        for k in active:
            if not shifts[k]:
                shifts[k] = rng.choice([0,0,12,36,120,268,357])
        widths = [f['width'][c]*size/1000 for c in v]
        advances = [w+s*size/1000 for w,s in zip(widths,shifts)]
        available = right-left-margin-2.1
        assert sum(advances) <= available
        start = round(right-margin-sum(advances) if align=='R' else left+margin, 4)
        edges = [start]
        ink = []
        for w,a in zip(widths,advances):
            ink.append((edges[-1],edges[-1]+w))
            edges.append(edges[-1]+a)
        box = [round(start-1.45,3),round(y-1.05*size,3),
               round(edges[-1]+1.45,3),round(y+.4*size,3)]
        assert left<box[0]<box[2]<right and top<box[1]<box[3]<bottom, (design,i,cell,box)
        encode = lambda c: f"<{f['codes'][c]:0{f['size']}x}>"
        split = (i+d)%3==0 or design=='museum' or (design=='port' and i<10)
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
        cells.append(dict(value=v,style=style,cell=cell,ruled=ruled,face=weight,size=size,
                          box=box,edges=edges,ink=ink,split=split,shifts=shifts))

    def row(xs, y0, y1, size, faces, ruled, order=None):
        n = len(faces)
        assert len(xs)==n+1
        if order is None:
            order = 'RL'*(n//2)
        for j in range(n):
            margin = rng.choice([2.6,2.9,3.1,3.4,3.8,4.6])
            place([xs[j],y0,xs[j+1],y1],size,faces[j],ruled,order[j],margin)

    if design=='clinic':
        label(24,49,'Outpatient services',21)
        label(24,79,'Cost center',10)
        xs = [99,206,302,410,516]
        ys = [89,110,131,152,173,196]
        for x,title in zip(xs,['Current','Prior','Budget','Change']):
            label(x+6,79,title)
        grid(xs,ys)
        for r in range(5):
            label(24,ys[r]+13,LABELS[r],9)
            row(xs,ys[r],ys[r+1],8.85 if r<4 else 10,[int(r==4)]*4,True)
    elif design=='museum':
        label(29,61,'Archiv und Ausstellung',19)
        label(190,107,'Einnahmen')
        label(322,107,'Ausgaben')
        for r in range(10):
            y = 119+48*r+17*(r//5)
            label(29,y+26,ARCHIVE[r],9)
            row([115,302,509],y,y+44,13.5+r%3,[r%2,(r//2)%2],False)
    elif design=='port':
        label(22,58,'Terminal statements',20)
        for k in range(2):
            x,y = 22+252*k,113+22*k
            label(x,y-17,['Container fees','Bulk handling'][k],12)
            xs = [x,x+110,x+235]
            for r in range(5):
                top = y+67*r
                label(x,top+10,LABELS[r+5*k],8.5)
                ruled = r%2==k
                if ruled:
                    for a,b in zip(xs,xs[1:]):
                        ops.append(f'0.30 G 0.7 w {a} {720-top-47} {b-a} 31 re S')
                row(xs,top+16,top+47,11.7,[0,1],ruled)
    elif design=='paper':
        label(26,54,'Papierfabrik',19)
        xs = [22,120,212,311,421,518]
        for x,title in zip(xs,['Rohstoff','Lohn','Versand','Strom','Miete']):
            label(x+3,100,title)
        for r in range(4):
            y = 119+r*60
            label(22,y+9,('Nord','West','Ost','Sued')[r],8)
            row(xs,y+12,y+36,9.25,[int(j==4 or r==3) for j in range(5)],False,
                'RLRLR' if r%2==0 else 'LRLRL')
    else:
        label(33,48,'Orchard returns',22)
        for k in range(2):
            label(33,89+225*k,('Cold storage','Wholesale')[k],14)
            xs = [128,251,379,507] if k==0 else [128,312,507]
            ys = [106+225*k+40*r for r in range(5)]
            grid(xs,ys)
            for r in range(4):
                label(33,ys[r]+23,LABELS[4*k+r],10)
                faces = [int(r==3 or j==1) for j in range(len(xs)-1)]
                row(xs,ys[r],ys[r+1],[12.7,14.9][k],faces,True,
                    ('RLR' if r%2==0 else 'LRL') if k==0 else 'RL')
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
        fontpaths = [f'artifacts/{stem}_{w0}',f'artifacts/{stem}_{w1}']
        fonts = [mod.program(family,p,i,rng) for i,p in enumerate(fontpaths)]
        ops, original = draw(fonts, key, samples(rng, locale))
        details=dict(locale=locale, geometry=family, content=digest(ops), files={},
                     faces=[dict(source=p+'.ttf',sha256=f['hash'],subset=digest(f['data']))
                            for p,f in zip(fontpaths, fonts)],
                     ruled=[c['ruled'] for c in original],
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
