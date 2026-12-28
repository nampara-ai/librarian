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
SEED = 734818002013421
DESIGNS = [
    ('bus','indexed','inter/Inter','400Regular','700Bold','EU'),
    ('postal','identity','cormorant-garamond/CormorantGaramond','400Regular','700Bold_Italic','US'),
    ('quarry','simple','montserrat/Montserrat','400Regular','700Bold','US'),
    ('seed','indexed','poppins/Poppins','400Regular','700Bold_Italic','EU'),
    ('trade','identity','roboto/Roboto','400Regular_Italic','700Bold','US'),
]
MODES = ['clean', 'swap', 'sign', 'erased', 'intrusion', 'different', 'shift']
LABELS = ['Mint', 'Bee', 'Toll', 'Fox', 'Linen', 'Pine', 'Clay', 'River', 'Loft', 'Fern']
# Sign advances in thousandths of an em. Pair separations in page points.
BANDS = [(-34,-9), (33,154), (281,492), (570,897), (1030,1730)]
SEPARATIONS = [4.5, 6.5, 9.5, 18, 49]


def spacings(design, index):
    # Two cycles. Each row inherits its own independent gap and sign treatment.
    d = [entry[0] for entry in DESIGNS].index(design)
    row, side = divmod(index, 2)
    band = (row + 2*d + 3*side + row//5) % 5
    adjustment = random.Random(SEED + d*71 + index).randint(*BANDS[band])
    pair = SEPARATIONS[(2*row + d + row//5) % 5]
    return band, adjustment, pair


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
    def amt(lo, hi, cents):
        n = rng.randint(lo, hi)
        return f'{n:,}.' + ''.join(rng.choices(string.digits, k=cents)) if cents else f'{n:,}'
    pairs = [
        (amt(1000,9300,2), '-'+amt(1400,8900,0)),
        (amt(670,999,2)+'-', amt(4000,24300,2)),
        (amt(540,900,3), '+'+amt(1110,9990,2)),
        ('('+amt(770,2100,2)+')', '-'+amt(7190,99100,2)),
        ('-'+amt(500,990,2), '('+amt(5210,94500,3)+')'),
        ('+'+amt(4310,9400,0), '('+amt(1300,9990,0)+')'),
        ('(0.00)', amt(1120,19900,1)),
        (amt(1200,8300,0)+'-', '+'+amt(314,999,1)),
        ('0.00', '-'),
        ('('+amt(910,9500,2)+')', amt(12000,83000,2)+'-')
    ]
    rng.shuffle(pairs)
    values = [value for pair in pairs for value in pair]
    if locale == 'EU':
        values = [s.translate(str.maketrans(',.','.,')) for s in values]
    return values


def draw(fonts, design, values):
    ops, cells = [], []
    def label(x, y, s, size=10):
        ops.append(f'0.23 g BT /T {size} Tf {x} {720-y} Td ({s}) Tj ET')
    def rule(x, y, width):
        ops.append(f'0.6 G 0.42 w {x} {720-y} m {x+width} {720-y} l S')
    def place(i, x, y, size, weight, from_left):
        f, v = fonts[weight], values[i]
        encoded = [f"<{f['codes'][c]:0{f['size']}x}>" for c in v]
        _, gap, _ = spacings(design, i)
        advance = [f['width'][c]*size/1000 for c in v]
        array = []
        for k,ch in enumerate(v):
            array.append(encoded[k])
            if len(v) > 1 and ((k == 0 and ch in '(+-') or
                                (k+2 == len(v) and v[-1] in ')-')):
                array.append(str(-gap))
                advance[k] += gap*size/1000
        if from_left:
            x = x + sum(advance)
        start = round(x-sum(advance),4)
        edges = [start]
        for w in advance:
            edges.append(edges[-1]+w)
        box = [round(start-1.6,2), round(y-size*1.05,2), round(x+1.6,2), round(y+size*.37,2)]
        ops.append(f"0 g BT /F{weight} {size} Tf {start} {720-y} Td [{' '.join(array)}] TJ ET")
        cells.append(dict(value=v,face=weight,size=size,box=box,edges=edges))
    def pair(r, center, y, size, weight, divider=False):
        _, _, gap = spacings(design, 2*r)
        if divider:
            ops.append(f'0.70 G 0.35 w {center} {720-y-size*.28} m {center} {720-y+size} l S')
        for side in (0,1):
            place(2*r+side,center+(side-.5)*gap,y,size,weight[side],side)
    if design == 'bus':
        label(25,42,'Betriebskosten',17)
        label(202,73,'Linie')
        label(301,73,'Transfer')
        for r in range(10):
            y=95+16*r
            rule(25,y-11,470)
            label(32,y,LABELS[r],8)
            pair(r,282,y,7.8+.55*(r%3),[0,int(r%3==1)])
    elif design == 'postal':
        label(35,56,'Postal remittances',21)
        for r in range(10):
            y=108+55*r
            x=252+(r%2)*24
            rule(35,y-32,460)
            label(38,y-13,('Container  ' if r%2 else 'Packet  ')+LABELS[r])
            pair(r,x,y,14.75+r%3,[r%2,1-r%2],True)
    elif design == 'quarry':
        label(29,65,'Quarry ledger',18)
        for r in range(10):
            y=133+24*r+(r//5)*81
            x=301-60*(r//5)
            if r%5==0:
                label(x-68,y-23,'Tonnage')
                label(x+17,y-23,'Price')
                rule(30,y-15,460)
            label(31,y,LABELS[r])
            pair(r,x,y,10.2, [int(r%5==4),int(r%5==4)],r%5==4)
    elif design == 'seed':
        label(23,68,'Saatgut',18)
        for r in range(10):
            x,y=24+252*(r%2),136+99*(r//2)
            rule(x,y-34,219)
            label(x+4,y-13,LABELS[r])
            pair(r,x+110,y,8.5+(r%2)*1.2, [0,1], True)
    else:
        label(31,63,'Regional trade',20)
        for r in range(10):
            y=122+42*r
            x=231+(r%4)*36
            label(37,y,LABELS[r],10)
            pair(r,x,y,11.25+r%4,[int(r in (0,4,9)), int(r%2==0)])
            if r in (2,5,9):
                rule(36,y+10,447)
    assert len(cells)==20
    for i,c in enumerate(cells):
        x,y,z,w=c['box']
        assert 0<x<z<540 and 0<y<w<720
        for other in cells[:i]:
            a,b,u,t=other['box']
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
                a,b = c['edges'][k:k+2]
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
                              targets=[dict(rect=c['box'],amount=c['value'],metadata=c['metadata']) for c in labels]))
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
