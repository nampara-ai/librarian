"""Create matched controls and changed Type 1 ToUnicode statements."""
from collections import Counter
from hashlib import sha256
import json
from pathlib import Path
import random
import string
import subprocess
import sys

import pymupdf as pdf

FACES = [f + ('-' + s if s else '') for f in ['Helvetica', 'Courier', 'Times']
         for s in (['Roman','Bold','Italic','BoldItalic'] if f=='Times'
                   else ['', 'Bold', 'Oblique', 'BoldOblique'])]
DIGITS = string.digits
SIZES = [9,12,16]
NAMES = '50 /two 52 /four 56 /eight 57 /nine'
SEED = 81523644


def amounts(rng):
    pool = list(DIGITS * 6)
    while True:
        rng.shuffle(pool)
        if '0' not in pool[::6]:
            break
    for i in range(10):
        n = int(''.join(pool[i*6:i*6+6]))
        yield ['%s', '(%s)', '-%s', '$%s'][i%4] % f'{n//100:,}.{n%100:02d}'


def make(face, cells, changes=None):
    with pdf.open() as d:
        page = d.new_page(width=420, height=580)
        xref = d.get_new_xref()
        encoding = '/WinAnsiEncoding'
        if changes is not None:
            ref = d.get_new_xref()
            d.update_object(ref, '<<>>')
            chars = DIGITS + ',.-$()'
            pairs = '\n'.join(f'<{ord(c):02x}> <{ord(c.translate(changes)):04x}>' for c in chars)
            cmap = f"""/CIDInit /ProcSet findresource begin
12 dict begin begincmap
/CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def
/CMapName /NumMap def /CMapType 2 def
1 begincodespacerange <00> <FF> endcodespacerange
{len(chars)} beginbfchar
{pairs}
endbfchar
endcmap CMapName currentdict /CMap defineresource pop end end"""
            d.update_stream(ref,cmap.encode())
            encoding = f'<< /Type /Encoding /BaseEncoding /WinAnsiEncoding /Differences [{NAMES}] >> /ToUnicode {ref} 0 R'
        d.update_object(xref, f'<< /Type /Font /Subtype /Type1 /BaseFont /{face} /Encoding {encoding} >>')
        d.xref_set_key(page.xref,'Resources',f'<< /Font << /A {xref} 0 R >> >>')
        ops = ['.65 G .6 w 25 390 m 395 390 l S 25 210 m 395 210 l S']
        for c in cells:
            ops.append(f"BT /A {c['size']} Tf {c['x']} {580-c['base']} Td <{c['text'].encode().hex()}> Tj ET")
        stream = d.get_new_xref()
        d.update_object(stream,'<<>>')
        d.update_stream(stream,'\n'.join(ops).encode())
        page.set_contents(stream)
        data = d.tobytes(no_new_id=True,garbage=1)
    with pdf.open(stream=data,filetype='pdf') as d:
        assert len(d)==1 and not d.is_repaired
        pix = d[0].get_pixmap(dpi=144,colorspace=pdf.csGRAY)
        words = d[0].get_text('words')
        assert len(words)==len(cells)
        for c in cells:
            x,y = c['x'],c['base']
            observed, = [s for l,t,r,b,s,*_ in words if abs(l-x)<.3 and abs((t+b)/2-y)<14]
            assert observed==c['text'].translate(changes or {})
        md = sha256(pix.samples).hexdigest()
    pop = subprocess.check_output(['pdftoppm','-gray','-singlefile','-r','144','-'],input=data)
    assert len(pop)>420*580*4
    return data,[md,sha256(pop).hexdigest()]


def generate(folder):
    if not __debug__:
        raise ValueError('Assertions required')
    rng = random.Random(SEED)
    texts = list(amounts(rng))
    assert Counter(c for t in texts for c in t if c.isdigit())==Counter(DIGITS*6)
    dest = folder/'pdfs'
    dest.mkdir(parents=True)
    docs = {}
    for face in FACES:
        font = pdf.Font(fontname=face)
        cells = []
        for j,size in enumerate(SIZES):
            for i,text in enumerate(texts):
                x,y = 57+186*(i%2),48+j*180+(i//2)*31
                edges = [round(x+font.text_length(text[:k],fontsize=size),3) for k in range(len(text)+1)]
                cells.append(dict(text=text,size=size,x=x,base=y,edges=edges))
        ref,raster = make(face,cells)
        for mode,changes in [('clean',{}), ('swap',str.maketrans('0649','6094'))]:
            data,visible = make(face,cells,changes)
            assert visible==raster
            name = f'{rng.getrandbits(80):020x}'
            (dest/(name+'.pdf')).write_bytes(data)
            docs[name] = dict(face=face,mode=mode,sha256=sha256(data).hexdigest(),raster=raster,
                              reference=sha256(ref).hexdigest(),digits=DIGITS.translate(changes),cells=cells)
    locked = (json.dumps(docs,sort_keys=True,indent=1)+'\n').encode()
    (folder/'key.json').write_bytes(locked)
    print(sha256(locked).hexdigest())


if __name__=='__main__':
    generate(Path(sys.argv[1]))
