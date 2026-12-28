"""Deterministic single-page font-metadata stress set. Outputs stay out of the source tree."""
from __future__ import annotations

import hashlib
import io
import json
from pathlib import Path
import random
import string
import subprocess
import sys
import zlib
from functools import lru_cache

import fitz
from PIL import Image
from fontTools import t1Lib
from reportlab.pdfbase import pdfmetrics
from reportlab.pdfbase.ttfonts import TTFont
from reportlab.pdfgen.canvas import Canvas

SEED = 1849831569
W, H = 636, 420
FONT_SIZE = 13
TYPE1 = ('NimbusRoman-Regular', 'NimbusSans-Regular', 'NimbusMonoPS-Regular')
TTF = ('DejaVuSerif', 'DejaVuSans', 'DejaVuSansMono')
NAMES = ('plain', 'tnum', 'lnum', 'uni', 'opaque')
MAPS = ('correct', 'absent', 'replacement', 'private', 'conflicting')
GLYPHS = dict(zip('0123456789−+(),.$',
                  'zero one two three four five six seven eight nine minus plus parenleft parenright comma period dollar'.split(),
                  strict=True))
LABELS = ('Shipping', 'Site rent', 'Assembly', 'Parts', 'Fuel', 'Consulting', 'Permits', 'Spares')


def digest(data):
    return hashlib.sha256(data).hexdigest()


def setup(face_index):
    rng = random.Random(SEED + face_index)
    symbols = rng.sample(list(GLYPHS), len(GLYPHS))
    codes = {ch: i+65 for i, ch in enumerate(symbols)}
    values = rng.sample(range(100, 9_999_999), 24)
    values[:4] = [0, 1042, 809, 4_507_012]
    rng.shuffle(values)
    cells = []
    for i, value in enumerate(values):
        row, col = divmod(i, 3)
        raw = f'{value//100:,}.{value%100:02d}'
        printed = (raw, '−'+raw, '('+raw+')', '+'+raw, '$'+raw, '($'+raw+')')[i % 6] if value else raw
        if printed.startswith(('−', '(')):
            value = -value
        x, y = 278+158*col, 115+36*row
        cells.append(dict(printed=printed, cents=value, box=[x-133, y-16, x+6, y+8]))
    assert set(''.join(v['printed'] for v in cells)) == set(GLYPHS)
    return codes, cells


def stream(data, attr=''):
    compressed = zlib.compress(data, 9)
    return f'<< /Length {len(compressed)} /Filter /FlateDecode {attr} >>\nstream\n'.encode() + compressed + b'\nendstream'


def pdf_bytes(objects):
    raw = bytearray(b'%PDF-1.5\n%\xe2\xe3\xcf\xd3\n')
    refs = []
    for i, obj in enumerate(objects, 1):
        refs.append(len(raw))
        raw += f'{i} 0 obj\n'.encode() + (obj.encode() if isinstance(obj, str) else obj) + b'\nendobj\n'
    start = len(raw)
    raw += f'xref\n0 {len(refs)+1}\n0000000000 65535 f \n'.encode()
    for pos in refs:
        raw += f'{pos:010d} 00000 n \n'.encode()
    raw += f'trailer\n<< /Size {len(refs)+1} /Root 1 0 R >>\nstartxref\n{start}\n%%EOF\n'.encode()
    return bytes(raw)


def mapped(ch, code, mode):
    if mode == 'replacement':
        return 0xfffd
    if mode == 'private':
        return 0xe000 + code
    if mode == 'conflicting' and ch.isdigit():
        return ord(str((int(ch)+3) % 10))
    return ord(ch)


def cmap(codes, mode):
    names = '\n'.join(f'<{c:02X}> <{mapped(ch,c,mode):04X}>' for ch, c in codes.items())
    return stream(f"""/CIDInit /ProcSet findresource begin
12 dict begin
begincmap
/CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def
/CMapName /Amounts-UCS def
/CMapType 2 def
1 begincodespacerange
<00> <FF>
endcodespacerange
{len(codes)} beginbfchar
{names}
endbfchar
endcmap
CMapName currentdict /CMap defineresource pop
end end
""".encode())


def glyph_name(ch, mode, code):
    if mode == 'opaque':
        return f'g{code:03d}'
    if mode == 'uni':
        return f'uni{ord(ch):04X}.alt'
    if mode in ('tnum', 'lnum') and ch.isdigit():
        return GLYPHS[ch] + '.' + mode
    return GLYPHS[ch]


@lru_cache(None)
def font_program(face_index, naming, canonical=False):
    source = Path('/usr/share/fonts/X11/Type1') / (TYPE1[face_index]+'.pfb')
    t = t1Lib.T1Font(str(source))
    g = t['CharStrings']
    codes = setup(face_index)[0]
    if canonical:
        codes = {ch: 48+i for i,ch in enumerate(GLYPHS)}
    widths, names = {}, {}
    subset = {'.notdef':g['.notdef']}
    encoding = ['.notdef'] * 256
    for ch, code in codes.items():
        record = g[GLYPHS[ch]]
        record.decompile()
        assert record.program[2] == 'hsbw'
        widths[ch] = record.program[1]
        names[ch] = glyph_name(ch, naming, code)
        subset[names[ch]] = record
        encoding[code] = names[ch]
    prefix = ''.join(random.Random(SEED + face_index).choices(string.ascii_uppercase, k=6))
    name = prefix+'+'+TYPE1[face_index]
    t.font.update(FontName=name, Encoding=encoding, CharStrings=subset)
    chunks = t1Lib.findEncryptedChunks(t.createData())
    assert [n for n, _ in chunks] == [0, 1, 0]
    embed = stream(b''.join(chunk for n, chunk in chunks),
                   ' '.join(f'/Length{i} {len(chunk)}' for i, (_,chunk) in enumerate(chunks,1)))
    bbox = ' '.join(map(str,t['FontBBox']))
    descriptor = f'<< /Type /FontDescriptor /FontName /{name} /Flags 4 /FontBBox [{bbox}] /ItalicAngle 0 /Ascent 850 /Descent -250 /CapHeight 700 /StemV 84 /FontFile 7 0 R >>'
    return codes, widths, names, name, embed, descriptor


def labels():
    yield 32, 37, 17, 'Regional operating expenses'
    yield 32, 78, 11, 'Account'
    for i, category in enumerate(('Eastern', 'Central', 'Western')):
        yield 209+158*i, 78, 11, category
    for i, label in enumerate(LABELS):
        yield 32, 115+36*i, 12, label


def type1_pdf(face_index, naming, mode, canonical=False):
    codes, widths, names, name, embed, descriptor = font_program(face_index, naming, canonical)
    _, cells = setup(face_index)
    differences = ' '.join('/'+names[ch] for ch in codes)
    widths_list = ' '.join(str(widths[ch]) for ch in codes)
    mapping = '/ToUnicode 9 0 R' if mode != 'absent' else ''
    font = f"""<< /Type /Font /Subtype /Type1 /BaseFont /{name}
    /FirstChar {min(codes.values())} /LastChar {max(codes.values())}
    /Widths [{widths_list}] /FontDescriptor 6 0 R
    /Encoding << /Type /Encoding /BaseEncoding /WinAnsiEncoding /Differences [{min(codes.values())} {differences}] >>
    {mapping} >>"""
    ops = [f'BT /F1 {size} Tf {x} {H-y} Td ({s}) Tj ET' for x,y,size,s in labels()]
    for cell in cells:
        text = cell['printed']
        x = cell['box'][2]-6-sum(widths[ch] for ch in text)*FONT_SIZE/1000
        y = H-cell['box'][3]+8
        enc = ''.join(f'{codes[ch]:02X}' for ch in text)
        ops.append(f'BT /F2 {FONT_SIZE} Tf {x:.3f} {y} Td <{enc}> Tj ET')
    objs = ['<< /Type /Catalog /Pages 2 0 R >>',
            '<< /Type /Pages /Kids [3 0 R] /Count 1 >>',
            f'<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {W} {H}] /Resources << /Font << /F1 4 0 R /F2 5 0 R >> >> /Contents 8 0 R >>',
            '<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>',
            font, descriptor, embed, stream('\n'.join(ops).encode())]
    if mapping:
        objs.append(cmap(codes, mode))
    return pdf_bytes(objs)


def truetype_pdf(face_index):
    font = TTF[face_index]
    path = Path('/usr/share/fonts/truetype/dejavu') / (font+'.ttf')
    pdfmetrics.registerFont(TTFont(font, str(path)))
    out = io.BytesIO()
    c = Canvas(out, pagesize=(W,H), invariant=1)
    for x,y,size,s in labels():
        c.setFont('Helvetica', size)
        c.drawString(x,H-y,s)
    c.setFont(font, FONT_SIZE)
    for cell in setup(face_index)[1]:
        c.drawRightString(cell['box'][2]-6, H-cell['box'][3]+8, cell['printed'])
    c.save()
    return out.getvalue()


def render(pdf):
    with fitz.open('pdf',pdf) as doc:
        assert len(doc) == 1
        p = doc[0].get_pixmap(dpi=144, colorspace=fitz.csGRAY)
        a = Image.frombytes('L',(p.width,p.height),p.samples)
    raw = subprocess.check_output(['pdftoppm','-singlefile','-r','144','-gray','-'],input=pdf)
    b = Image.open(io.BytesIO(raw)).convert('L')
    assert a.size == b.size == (2*W, 2*H)
    return a,b


def check_reading(pdf, cells):
    with fitz.open('pdf',pdf) as doc:
        for cell in cells:
            got = doc[0].get_textbox(fitz.Rect(cell['box'])).strip()
            assert got == cell['printed'], (cell,got)
    extracted = subprocess.check_output(['pdftotext','-layout','-','-'],input=pdf).decode()
    for cell in cells:
        assert cell['printed'] in extracted.split(),cell


def generate(folder):
    truth = {}
    rng = random.Random(SEED ^ 187223)
    (folder/'pdfs').mkdir(parents=True,exist_ok=False)
    for f in range(len(TYPE1)):
        _,cells = setup(f)
        ref = type1_pdf(f,'plain','correct',True)
        check_reading(ref,cells)
        golden = render(ref)
        for naming, mode in [(n,m) for n in NAMES for m in MAPS] + [('truetype','correct')]:
            token = f'{rng.getrandbits(80):020x}'
            tt = naming == 'truetype'
            data = truetype_pdf(f) if tt else type1_pdf(f,naming,mode)
            pix = render(data)
            if tt:
                check_reading(data,cells)
            else:
                assert all(a.tobytes()==b.tobytes() for a,b in zip(golden,pix)), (f,naming,mode)
            for image in pix:
                for cell in cells:
                    crop = image.crop(tuple(v*2 for v in cell['box']))
                    assert crop.getextrema()[0]<64
            (folder/'pdfs'/(token+'.pdf')).write_bytes(data)
            truth[token] = dict(face=(TTF if tt else TYPE1)[f], naming=naming, mapping=mode,
                                sha256=digest(data), renders=[digest(p.tobytes()) for p in pix], cells=cells)
    raw = json.dumps(truth,sort_keys=True,indent=2).encode()
    (folder/'truth.json').write_bytes(raw)
    print(f'{len(truth)} PDFs {sum(len(r["cells"]) for r in truth.values())} amounts {digest(raw)}')

if __name__ == '__main__':
    generate(Path(sys.argv[1]))
