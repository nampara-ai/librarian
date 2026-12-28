"""Use the pinned earlier font writer to create an independent private-use test."""
from hashlib import sha256
from importlib.util import spec_from_file_location, module_from_spec
import json
import logging
from pathlib import Path
import random
import string
import sys

WRITER = 'df3625f89c1554356ce9ac968680d9bf32f68620ea2f4c7952a3828a421a441e'
SEED = 1004523386451
LABELS = ['SOLD','LOSS','COST','BILL','BIDS','GOLD','VOID','BOSS']
LETTERS = ''.join(sorted(set(''.join(LABELS))))
FACES = [('identity','lora/Lora'),('indexed','jost/Jost')]


def label_text(cells, ops, fonts, word, style, right, base, size, kind):
    font = fonts[style]
    left = right - sum(font['width'][c] for c in word)*size/1000
    data = ''.join(f"{font['codes'][c]:04x}" for c in word)
    ops.append(f'0 g BT /F{style} {size} Tf {left:.4f} {720-base} Td <{data}> Tj ET')
    edges = [left]
    for c in word:
        edges.append(edges[-1]+font['width'][c]*size/1000)
    cells.append(dict(kind=kind, value=word, face=style, edges=[round(p,4) for p in edges],
                      box=[round(left-2,4), round(base-size*1.05,4), right+2, round(base+size*.35,4)]))


def draw(fonts, rng):
    cells = []
    ops = ['0.12 g BT /T 20 Tf 35 665 Td (Exchange settlement register) Tj ET',
           'BT /T 10 Tf 35 625 Td (STATUS) Tj 185 0 Td (AMOUNT) Tj 177 0 Td (ADJUSTMENT) Tj ET']
    for row in range(16):
        y = 130 + row*36
        ops.append(f'.84 G .6 w 34 {720-y+21} m 504 {720-y+21} l S')
        label_text(cells, ops, fonts, LABELS[row%8], row//8, 91, y, 13, 'label')
        for col in range(2):
            index = row*2+col
            n = rng.randint(1000,99999999)
            num = f'{n//100:,}.{n%100:02d}'
            word = ['$%s','(%s)','+%s','-$%s','%s','($%s)'][index%6] % num
            label_text(cells,ops,fonts,word,(row+col)%2,292+col*205,y,11+row%3,'amount')
    return '\n'.join(ops).encode(), cells


def build(writer, folder):
    assert sha256(writer.read_bytes()).hexdigest() == WRITER
    spec = spec_from_file_location("writer",writer)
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
        ops, labels = draw(fonts, rng)
        encodings = []
        for style in (0,1):
            assert set(string.digits) <= set(''.join(c['value'] for c in labels if c['face']==style))
            keys = ''.join(rng.sample(string.digits,10)) + LETTERS
            values = rng.sample(range(0xe000,0xf900),len(keys))
            encodings.append(dict(zip(keys,values)))
        for mode,n in [('clean',0), ('one',1), ('several',4), ('all',10)]:
            maps = [{ord(k):v for i,(k,v) in enumerate(source.items()) if i<n or (i>=10 and n)}
                    for source in encodings]
            cells = [dict(c,metadata=c['value'].translate(maps[c['face']])) for c in labels]
            out = pdfs/(f'{rng.getrandbits(80):020x}'+'.pdf')
            out.write_bytes(pdf.document(ops,fonts,maps))
            printed = pdf.verify(out,cells,n==0)
            if n==0:
                clean = printed
            assert clean==printed
            references.append(dict(id=out.stem, family=family, mode=mode, cells=cells,
                                   sha256=pdf.digest(out.read_bytes()), visible=printed,
                                   faces=[dict(file=p, sha256=f['hash'], subset=pdf.digest(f['data']))
                                          for p,f in zip(paths,fonts)]))
    data = (json.dumps(references,sort_keys=True,indent=1)+'\n').encode()
    (folder/'truth.json').write_bytes(data)
    print(pdf.digest(data),len(references))


if __name__=='__main__':
    logging.getLogger('fontTools').setLevel(logging.ERROR)
    build(Path(sys.argv[1]),Path(sys.argv[2]))
