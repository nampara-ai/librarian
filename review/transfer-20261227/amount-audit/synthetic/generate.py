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
SEED = 655901768024602041
DESIGNS = [
    ('dock','indexed','ibm-plex-sans/IBMPlexSans','400Regular','700Bold','US'),
    ('market','simple','barlow-condensed/BarlowCondensed','400Regular','700Bold','EU'),
    ('reserve','identity','bodoni-moda/BodoniModa','400Regular','700Bold_Italic','US'),
    ('meter','indexed','dm-mono/DMMono','400Regular','400Regular_Italic','EU'),
    ('grant','identity','nunito/Nunito','400Regular_Italic','700Bold','US'),
]
MODES = ['clean', 'swap', 'sign', 'erased', 'intrusion', 'different', 'shift']
LABELS = ['Dune', 'Lane', 'Bell', 'Reed', 'Kite', 'Lake', 'Elm', 'Spring', 'Wood', 'Flint']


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
        '('+amt(1200,99999,2)+')', '('+amt(1,999,2)+')', '('+amt(10000,320000,0)+')',
        '('+amt(2,999,3)+')', '-'+amt(8,999,2), '-'+amt(2000,95000,2),
        '-'+amt(1000,85555,0), amt(1000,99000,2)+'-', amt(1,999,2)+'-',
        '+'+amt(5000,89000,2), '+'+amt(100,999,2), '+'+amt(500,959,0),
        amt(10,999,3), amt(1300000,9900000,2), amt(1000,84000,0), amt(10,999,0),
        '0.00', '-', '(0.00)', amt(1,99,2)
    ]
    if locale == 'EU':
        values = [s.translate(str.maketrans(',.', '.,')) for s in values]
    rng.shuffle(values)
    return values


def draw(fonts, design, values):
    ops, cells = [], []
    def label(x, y, s, size=10):
        ops.append(f'0.23 g BT /T {size} Tf {x} {720-y} Td ({s}) Tj ET')
    def rule(x, y, width):
        ops.append(f'0.6 G 0.42 w {x} {720-y} m {x+width} {720-y} l S')
    def place(i, x, y, size, weight):
        f, v = fonts[weight], values[i]
        encoded = ''.join(f"{f['codes'][c]:0{f['size']}x}" for c in v)
        advance = [f['width'][c]*size/1000 for c in v]
        start = round(x - sum(advance), 4)
        edges = [start]
        for w in advance:
            edges.append(edges[-1] + w)
        box = [round(start-2,2), round(y-size*1.10,2), x+2, round(y+size*.36,2)]
        ops.append(f'0 g BT /F{weight} {size} Tf {start} {720-y} Td <{encoded}> Tj ET')
        cells.append(dict(value=v, face=weight, size=size, box=box, edges=edges))
    if design == 'dock':
        label(40,60,'Terminal settlements',20)
        label(220,95,'CURRENT')
        label(403,95,'PRIOR')
        for r in range(10):
            y = 130+25*r
            rule(40,y-16,450)
            label(42,y,LABELS[r])
            for j in (0,1):
                place(r*2+j,300+j*180,y,11.25,(r+j)%2)
    elif design == 'market':
        label(32,64,'Bilanz',17)
        for c in range(4):
            label(120+99*c,111,['Umsatz','Kosten','Konten','Summe'][c])
        for r in range(5):
            y = 142+17*r
            label(32,y,LABELS[r],8)
            rule(32,y-11,475)
            for c in range(4):
                place(4*r+c,185+105*c,y,7.25 + .5*((r+c)%3),int(c==3 or r==4))
    elif design == 'reserve':
        label(51,51,'Reserve movements',19)
        for i in range(20):
            y = 104+28*i
            if i%5 == 0:
                rule(51,y-18,432)
            label(54,y,('Central  ' if i < 10 else 'Branch  ')+LABELS[i%10],10)
            place(i,478 if i%5 else 452,y,13 if i%3 else 15,int(i%3==0))
    elif design == 'meter':
        label(34,37,'Verbrauch',17)
        for i in range(20):
            x,y=32+245*(i%2),83+61*(i//2)
            rule(x,y-16,224)
            label(x+5,y,LABELS[i//2]+'  /  '+('Ist' if i%2 else 'Plan'),9)
            place(i,x+220,y+23,12.5,(i//2+i)%2)
    else:
        label(45,63,'Grant review',22)
        for section in range(4):
            x,y=43+section%2*243,125+(section//2)*282
            label(x,y,['East','West','Port','Field'][section],15)
            rule(x,y+7,202)
            for r in range(5):
                line=y+38+37*r
                label(x,line,LABELS[5*(section%2)+r])
                place(5*section+r,x+199,line,9.5+1.25*r, int(r in [2,4]))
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
