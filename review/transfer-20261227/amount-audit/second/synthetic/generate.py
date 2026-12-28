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
SEED = 55904571230917
DESIGNS = [
    ('depot','simple','oswald/Oswald','400Regular','700Bold','US'),
    ('trust','identity','playfair-display/PlayfairDisplay','400Regular','700Bold_Italic','EU'),
    ('rental','indexed','space-grotesk/SpaceGrotesk','400Regular','700Bold','US'),
    ('yard','indexed','work-sans/WorkSans','400Regular_Italic','700Bold','EU'),
    ('farm','identity','fraunces/Fraunces','400Regular','700Bold','US'),
]
MODES = ['clean', 'swap', 'sign', 'erased', 'intrusion', 'different', 'shift']
LABELS = ['Acre', 'Ford', 'Pond', 'Brook', 'Birch', 'Hill', 'Bay', 'Pear', 'Park', 'Beach']
# Extra advance after leading / before trailing signs in thousandths of an em.
GAPS = [-22, 0, 260, 760, 1450]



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
    values = [
        '('+amt(1200,97000,2)+')', '('+amt(320,997,2)+')',
        '('+amt(14000,920000,0)+')', '('+amt(66,794,3)+')', '(0.00)',
        '-'+amt(1400,9800,0), '-'+amt(270,991,2), '-'+amt(1700,18000,2),
        amt(850,8400,2)+'-', amt(20,745,3)+'-',
        '+'+amt(220,929,2), '+'+amt(1200,89000,2), '+'+amt(8700,94000,0),
        amt(110,980,1), amt(1500000,9500000,2), amt(1800,56000,0),
        '0.00', '-', amt(1200,9000,3), amt(50,350,2)
    ]
    if locale == 'EU':
        values = [s.translate(str.maketrans(',.', '.,')) for s in values]
    # Each distance receives one parenthesized amount and one leading
    # or trailing minus per design. Rotate the other marks across rows.
    groups = [values[i:i+5] for i in range(0, 20, 5)]
    for group in groups:
        rng.shuffle(group)
    return [value for group in groups for value in group]



def draw(fonts, design, values):
    ops, cells = [], []
    def label(x, y, s, size=10):
        ops.append(f'0.23 g BT /T {size} Tf {x} {720-y} Td ({s}) Tj ET')
    def rule(x, y, width):
        ops.append(f'0.6 G 0.42 w {x} {720-y} m {x+width} {720-y} l S')
    def place(i, x, y, size, weight):
        f, v = fonts[weight], values[i]
        encoded = [f"<{f['codes'][c]:0{f['size']}x}>" for c in v]
        gap = GAPS[i%5]
        advance = [f['width'][c]*size/1000 for c in v]
        array = []
        for k,ch in enumerate(v):
            array.append(encoded[k])
            if len(v) > 1 and ((k == 0 and ch in '(+-') or
                                (k+2 == len(v) and v[-1] in ')-')):
                array.append(str(-gap))
                advance[k] += gap*size/1000
        start = round(x-sum(advance),4)
        edges = [start]
        for w in advance:
            edges.append(edges[-1]+w)
        box = [round(start-1.6,2), round(y-size*1.05,2), x+1.6, round(y+size*.37,2)]
        ops.append(f"0 g BT /F{weight} {size} Tf {start} {720-y} Td [{' '.join(array)}] TJ ET")
        cells.append(dict(value=v,face=weight,size=size,box=box,edges=edges))
    if design == 'depot':
        label(25,48,'Depot closing inventory',16)
        for c,heading in enumerate(['North','South','East','West','Total']):
            label(88+89*c,81,heading,9)
        for r in range(4):
            y=103+13*r
            label(25,y,['Cars','Parts','Cash','Other'][r],7)
            rule(25,y-9,486)
            for c in range(5):
                place(5*r+c,152+89*c,y,7.1+.3*r,int(c==4 or r==3))
    elif design == 'trust':
        label(36,45,'Treuhandkonto',18)
        for r in range(5):
            y=97+113*r
            label(40,y-16,LABELS[r],12)
            rule(38,y-10,465)
            for c in range(4):
                line=y+22+(c//2)*45
                label(40+242*(c%2),line,['Jan','Apr','Jul','Okt'][c])
                place(4*r+c,250+242*(c%2),line,13.5,int(c in [0,3]))
    elif design == 'rental':
        label(48,48,'Rental adjustments',19)
        for i in range(20):
            y=92+i*28
            x=47+(i%3)*12
            label(x,y,('Site  ' if i%2 else 'Level  ')+LABELS[i//2])
            if i%4==0:
                rule(47,y-18,420)
            place(i,455-(i%3)*23,y,14+i%4, i%2)
    elif design == 'yard':
        label(34,49,'Verrechnung',19)
        for c in range(2):
            for r in range(10):
                y=103+r*51
                x=29+c*248
                rule(x,y-12,229)
                label(x,y,LABELS[r]+' / '+('Alt' if c==0 else 'Neu'),9.5)
                place(10*c+r,x+225,y+16,10.5+(r%4)*1.5,int(r%2==0))
    else:
        label(37,59,'Farm remittances',19)
        for r in range(10):
            y=107+19*r+64*(r//5)
            if r%5==0:
                label(209,y-18,'Earned')
                label(395,y-18,'Accrued')
            label(39,y,LABELS[r],9)
            rule(37,y+5,469)
            for c in range(2):
                place(r*2+c,300+191*c,y,8.6+.7*(r%5),int(r in (4,9) or c==1))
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
