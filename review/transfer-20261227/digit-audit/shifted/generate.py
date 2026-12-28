"""Fresh matched ASCII text mapping challenge using the existing PDF writer."""
from hashlib import sha256
from importlib.util import spec_from_file_location, module_from_spec
import json
import logging
from pathlib import Path
import random
import string
import sys

WRITER = 'df3625f89c1554356ce9ac968680d9bf32f68620ea2f4c7952a3828a421a441e'
SEED = 3522801231091
LABELS = ['SILO','SOIL','BULB','OIL','BOLT','LOGS','LOOM','BOIL','GLUE','BOOT','GELS','LIME']
LETTERS = ''.join(sorted(set(''.join(LABELS))))
FACES = [('identity','carlito/Carlito'), ('indexed','eczar/Eczar')]


def draw(fonts, rng, cards):
    cells = []
    ops = []
    def word(text, style, right, base, size, kind):
        font = fonts[style]
        left = right - sum(font['width'][c] for c in text)*size/1000
        data = ''.join(f"{font['codes'][c]:04x}" for c in text)
        ops.append(f'0 g BT /F{style} {size} Tf {left:.4f} {720-base} Td <{data}> Tj ET')
        edges = [left]
        for c in text:
            edges.append(edges[-1]+font['width'][c]*size/1000)
        box = [round(left-2,4), round(base-size*1.05,4), right+2, round(base+size*.35,4)]
        for c in cells:
            a,b,d,e = c['box']
            assert d<=box[0] or box[2]<=a or e<=box[1] or box[3]<=b
        cells.append(dict(kind=kind, value=text, face=style, edges=[round(p,4) for p in edges], box=box))
    def amount(i, style, right, base, size):
        k = rng.randrange(4,9)
        n = rng.randrange(10**(k-1),10**k)
        num = f'{n//100:,}.{n%100:02d}'
        tag = ['-%s','($%s)','(%s)','+%s','%s','$%s','-$%s'][i%7]
        word(tag % num, style, right, base, size, 'amount')
    if cards:
        ops.append('0.15 g BT /T 21 Tf 33 667 Td (Shop returns by product) Tj ET')
        for i in range(22):
            x,y = 33+246*(i%2), 100+56*(i//2)
            ops.append(f'.65 G .55 w {x} {720-y-30} 229 49 re S')
            word(LABELS[i%12],i%2,x+49,y,11,'label')
            amount(i,(i+i//2)%2,x+218,y+16,14)
    else:
        ops.extend(['0.15 g BT /T 21 Tf 32 665 Td (Warehouse variance detail) Tj ET',
                    'BT /T 9 Tf 32 615 Td (GROUP) Tj 139 0 Td (EAST) Tj 138 0 Td (WEST) Tj 135 0 Td (CENTRAL) Tj ET'])
        for i,name in enumerate(LABELS):
            y = 145+i*46
            ops.append(f'.68 G .7 w 31 {720-y+22} m 510 {720-y+22} l S')
            word(name,i%2,72,y,12,'label')
            for j in range(3):
                amount(3*i+j,(i+j)%2,212+145*j,y,11+i%3)
    for style in (0,1):
        assert set(string.digits)<=set(''.join(c['value'] for c in cells if c['face']==style))
    return '\n'.join(ops).encode(),cells


def mappings(rng):
    def shift(start):
        return ''.join(chr(i) for i in range(start,start+10))
    def scatter():
        while True:
            order = ''.join(rng.sample(string.punctuation,10))
            if all(abs(ord(p)-ord(q))>1 for p,q in zip(order,order[1:])):
                return order
    first, second = shift(38), shift(35)
    yield 'clean', (string.digits, string.digits)
    yield 'one_face', (first, string.digits)
    yield 'two_shifts', (first, second)
    yield 'scattered', (scatter(), scatter())
    yield 'mixed', (shift(65), shift(36))


def build(writer, folder):
    if not __debug__ or sha256(writer.read_bytes()).hexdigest()!=WRITER:
        raise ValueError('Use the pinned writer with assertions enabled')
    spec = spec_from_file_location('writer',writer)
    pdf = module_from_spec(spec)
    spec.loader.exec_module(pdf)
    pdf.CHARS += LETTERS
    rng = random.Random(SEED)
    pdfs = folder/'pdfs'
    pdfs.mkdir(parents=True)
    references = []
    for family, face in FACES:
        paths = ['artifacts/'+face+'_'+weight for weight in ('400Regular','700Bold')]
        fonts = [pdf.program(family,p,j,rng) for j,p in enumerate(paths)]
        ops, labels = draw(fonts,rng, family=='indexed')
        for mode, codes in mappings(rng):
            maps = [str.maketrans(string.digits,seq) for seq in codes]
            if mode=='mixed':
                for m in maps:
                    m.update(str.maketrans(LETTERS,''.join(rng.sample(string.punctuation,len(LETTERS)))))
            cells = [dict(c,metadata=c['value'].translate(maps[c['face']])) for c in labels]
            out = pdfs/(f'{rng.getrandbits(80):020x}'+'.pdf')
            out.write_bytes(pdf.document(ops,fonts,maps))
            printed = pdf.verify(out,cells,mode=='clean')
            if mode=='clean':
                clean = printed
            assert clean==printed
            references.append(dict(id=out.stem, family=family, mode=mode, cells=cells,
                                   sha256=pdf.digest(out.read_bytes()), visible=printed, streams=pdf.digest(ops),
                                   faces=[dict(file=p, sha256=f['hash'], subset=pdf.digest(f['data']),digits=code)
                                          for p,f,code in zip(paths,fonts,codes)]))
    data = (json.dumps(references,sort_keys=True,indent=1)+'\n').encode()
    (folder/'truth.json').write_bytes(data)
    print(pdf.digest(data),len(references))


if __name__=='__main__':
    logging.getLogger('fontTools').setLevel(logging.ERROR)
    build(Path(sys.argv[1]),Path(sys.argv[2]))
