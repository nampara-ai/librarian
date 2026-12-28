"""Build an isolated matched-document panel. Invoke from an empty scratch directory."""
from hashlib import sha256
from io import BytesIO
import json
import logging
from pathlib import Path
import random
import string
import subprocess
import xml.etree.ElementTree as ET
import zlib

import fitz
from fontTools import subset
from fontTools.ttLib import TTFont

SEED = 217138922480924
PAIRS = [
    ("simple", "open-sans/OpenSans-Regular", "open-sans/OpenSans-Bold"),
    ("identity", "artifacts/merriweather/Merriweather_400Regular", "artifacts/merriweather/Merriweather_700Bold"),
    ("indexed", "artifacts/lato/Lato_400Regular", "artifacts/lato/Lato_700Bold"),
]
FONTS = Path('/usr/share/fonts/truetype')
DIGITS = string.digits
CHARS = DIGITS + "$,.+-()"
MODES = ["correct", "partial", "full", "mixed"]
H = 720
W = 540


def digest(data):
    return sha256(data).hexdigest()


def stream(data, info=""):
    data = zlib.compress(data, level=9)
    return f"<< /Length {len(data)} /Filter /FlateDecode {info} >>\nstream\n".encode() + data + b"\nendstream"


def program(family, path, weight, rng):
    raw = (FONTS/(path + '.ttf')).read_bytes()
    ft = TTFont(BytesIO(raw), recalcTimestamp=False)
    name = ft['name'].getDebugName(6)
    opts = subset.Options()
    opts.layout_features = []
    opts.hinting = False
    sub = subset.Subsetter(opts)
    sub.populate(text=CHARS)
    sub.subset(ft)
    unit = ft["head"].unitsPerEm
    names = ft.getBestCmap()
    g = {c: ft.getGlyphID(names[ord(c)]) for c in CHARS}
    widths = {c: round(ft["hmtx"][names[ord(c)]][0]*1000/unit) for c in CHARS}
    bounds = [round(getattr(ft['head'], k)*1000/unit) for k in ['xMin','yMin','xMax','yMax']]
    if family == "simple":
        codes = {c: ord(c) for c in CHARS}
    elif family == "identity":
        codes = g.copy()
        # Anonymous CID subset with only glyph geometry and metrics.
        for t in list(ft.keys()):
            if t not in ['GlyphOrder','head','maxp','hhea','hmtx','glyf','loca']:
                del ft[t]
    else:
        codes = dict(zip(CHARS, rng.sample(range(10, 640), len(CHARS))))
    b = BytesIO()
    ft.save(b)
    prefix = ''.join(rng.choices(string.ascii_uppercase, k=6))
    return dict(data=b.getvalue(), family=family, hash=digest(raw), g=g, width=widths,
                codes=codes, bounds=' '.join(map(str, bounds)), weight=weight,
                name=prefix + '+' + name, size=2 if family=='simple' else 4)


def interventions(rng):
    a, b = rng.sample(DIGITS[1:], 2)
    partial = str.maketrans(a+b, b+a)
    order = list(DIGITS)
    rng.shuffle(order)
    cycle = ''.join(order)
    return [str.maketrans('', ''), partial, str.maketrans(cycle, cycle[1:] + cycle[:1])]


def face(add, f, mapping):
    def code(c):
        return f'<{f["codes"][c]:0{f["size"]}x}>'
    lo, hi = ('00','ff') if f['size']==2 else ('0000','ffff')
    cmap = ('/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n'
            '/CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n'
            '/CMapName /Adobe-Identity-UCS def\n/CMapType 2 def\n'
            f'1 begincodespacerange\n<{lo}> <{hi}>\nendcodespacerange\n'
            f'{len(CHARS)} beginbfchar\n' +
            ''.join(f'{code(c)} <{ord(c.translate(mapping)):04x}>\n' for c in CHARS) +
            'endbfchar\nendcmap\nCMapName currentdict /CMap defineresource pop\nend\nend\n')
    cm = add(stream(cmap.encode()))
    name = f['name']
    file = add(stream(f['data'], f"/Length1 {len(f['data'])}"))
    desc = add(f"<< /Type /FontDescriptor /FontName /{name} /Flags 32 /FontBBox [{f['bounds']}] "
               f"/Ascent 950 /Descent -300 /CapHeight 720 /ItalicAngle 0 /StemV 100 /FontFile2 {file} >>")
    if f['family']=='simple':
        widths = ' '.join(str(f['width'].get(chr(i), 0)) for i in range(36, 58))
        return add(f"<< /Type /Font /Subtype /TrueType /BaseFont /{name} /Encoding /WinAnsiEncoding "
                   f"/FirstChar 36 /LastChar 57 /Widths [{widths}] /FontDescriptor {desc} /ToUnicode {cm} >>")
    gid = '/Identity'
    if f['family']=='indexed':
        ids = [0] * (max(f['codes'].values()) + 1)
        for c, index in f['codes'].items():
            ids[index] = f['g'][c]
        gid = add(stream(b''.join(n.to_bytes(2, 'big') for n in ids)))
    widths = ' '.join(f"{k} [{f['width'][c]}]" for c,k in sorted(f['codes'].items(), key=lambda t:t[1]))
    child = add(f"<< /Type /Font /Subtype /CIDFontType2 /BaseFont /{name} /FontDescriptor {desc} "
                f"/CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> "
                f"/CIDToGIDMap {gid} /DW 1000 /W [{widths}] >>")
    return add(f"<< /Type /Font /Subtype /Type0 /BaseFont /{name} /Encoding /Identity-H "
               f"/DescendantFonts [{child}] /ToUnicode {cm} >>")


def draw(kind, fonts, maps, rng):
    lines = []
    cells = []
    def label(x,y,s,sz=10):
        lines.append(f'0.21 g BT /T {sz} Tf {x} {H-y} Td ({s}) Tj ET')
    def line(x,y,w,t=1):
        lines.append(f'0.76 G {t} w {x} {H-y} m {x+w} {H-y} l S')
    def amount(x, y, index, weight, sz):
        f = fonts[weight]
        full = maps[weight][2]
        while True:
            n = rng.randrange(10**(3 + index%4), 10**(4 + index%4))
            base = f'{n//100:,}.{n%100:02d}'
            if base[0].translate(full) != '0' or n < 1000:
                break
        s = ['($%s)', '$%s', '-%s', '+%s', '%s', '(%s)'][index%6] % base
        start = x - sum(f['width'][c] for c in s)*sz/1000
        ops = ''.join(f"{f['codes'][c]:0{f['size']}x}" for c in s)
        lines.append(f'0 g BT /F{weight} {sz} Tf {start:.4f} {H-y} Td <{ops}> Tj ET')
        edges = [start]
        for c in s:
            edges.append(edges[-1] + f['width'][c]*sz/1000)
        cells.append(dict(value=s, face=weight, box=[round(start-3,4), round(y-sz*1.05,4),
                                                     x+3, round(y+sz*.35,4)],
                          edges=[round(v,4) for v in edges]))
    labels = ['Material', 'Storage', 'Cooling', 'Freight', 'Permits', 'Packing',
              'Testing', 'Site work', 'Assembly', 'Transport', 'Training', 'Service']
    if kind == 'simple':
        label(38,58,'Quarry operating adjustments',20)
        label(38,103,'DEPARTMENT')
        for col, word in enumerate(['FORECAST', 'SETTLED']):
            label(253 + col*165, 103, word)
        for row, word in enumerate(labels):
            y = 140 + row*44
            line(38,y-22,464,.45)
            label(38,y,word,11)
            for col in range(2):
                amount(310+col*186,y,2*row+col,(row//3+col)%2,12)
    elif kind == 'identity':
        label(40,58,'Harbor project   /   register of adjustments',18)
        for row in range(18):
            y = 108 + row*33
            if row%3 == 0:
                line(40,y-20,453)
            label(40,y,('North pier' if row<9 else 'South pier')+'   /   '+labels[row%9],11)
            amount(490,y,row,(row//3)%2,11 if row%2 else 13)
    else:
        label(33,47,'Regional settlement slips',19)
        for i in range(18):
            x, y = (i%2)*243 + 33, (i//2)*69 + 87
            line(x,y-12,225)
            label(x,y,labels[i%12].upper(),8)
            amount(x+216,y+30,i,(i//2+i)%2,15)
    return '\n'.join(lines).encode(), cells


def document(ops, fonts, maps):
    objects = []
    def add(data):
        objects.append(data.encode() if isinstance(data, str) else data)
        return f'{len(objects)} 0 R'
    add('<< /Type /Catalog /Pages 2 0 R >>')
    add('<< /Type /Pages /Kids [3 0 R] /Count 1 >>')
    add(b'')
    title = add('<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>')
    a,b = [face(add,f,m) for f,m in zip(fonts,maps)]
    content = add(stream(ops))
    objects[2] = (f'<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {W} {H}] '
                  f'/Resources << /Font << /T {title} /F0 {a} /F1 {b} >> >> /Contents {content} >>').encode()
    buf = bytearray(b'%PDF-1.6\n%\xd5\xf0\x99\xf0\n')
    xref = ['0000000000 65535 f ']
    for j, obj in enumerate(objects,1):
        xref.append(f'{len(buf):010} 00000 n ')
        buf += f'{j} 0 obj\n'.encode() + obj + b'\nendobj\n'
    start = len(buf)
    buf += (f'xref\n0 {len(xref)}\n' + '\n'.join(xref) +
            f'\ntrailer\n<< /Size {len(xref)} /Root 1 0 R >>\nstartxref\n{start}\n%%EOF\n').encode()
    return bytes(buf)


def check_words(words, cells, engine):
    for c in cells:
        a,b,z,d = c['box']
        selected = [(x,s) for x,y,s in words if a<=x<z and b<=y<d]
        observed = ''.join(s for x,s in sorted(selected))
        assert observed == c['metadata'], (engine, observed, c['metadata'])


def verify(path, cells, original):
    with fitz.open(path) as doc:
        page = doc[0]
        thumb = page.get_pixmap(dpi=144, colorspace=fitz.csGRAY)
        assert all(doc.extract_font(f[0])[3] for f in page.get_fonts() if f[4] in ('F0','F1'))
        check_words([((l+r)/2,(t+b)/2,s) for l,t,r,b,s,*_ in page.get_text('words')], cells, 'MuPDF')
        if original:
            thumb.save(str(path.parent.parent / (path.stem+'.png')))
            for c in cells:
                x0,y0,x1,y1 = c['box']
                for i,s in enumerate(c['value']):
                    if s in DIGITS:
                        l,r = c['edges'][i:i+2]
                        assert min(thumb.pixel(x,y)[0] for x in range(int(l*2)+1,int(r*2)-1)
                                   for y in range(int(y0*2),int(y1*2))) < 96
        md = digest(thumb.samples)
    data = subprocess.check_output(['pdftotext','-bbox',path,'-'])
    words = []
    for w in ET.fromstring(data).iter():
        if w.tag.endswith('}word'):
            l,t,r,b = (float(w.get(k)) for k in ('xMin','yMin','xMax','yMax'))
            words.append(((l+r)/2,(t+b)/2,w.text))
    check_words(words, cells, 'Poppler')
    pixels = subprocess.check_output(['pdftoppm','-singlefile','-gray','-r','144',path])
    assert pixels.startswith(b'P5') and len(pixels)>W*H*4
    return dict(fitz_gray=md, poppler_pgm=digest(pixels))


def generate(folder):
    rng = random.Random(SEED)
    pdfs = folder / 'pdfs'
    pdfs.mkdir(parents=True)
    truth = []
    for family, f1, f2 in PAIRS:
        fonts = [program(family, p, i, rng) for i,p in enumerate((f1, f2))]
        changes = [interventions(rng) for _ in fonts]
        ops, labels = draw(family, fonts, changes, rng)
        assert all(set(DIGITS) <= set(''.join(c['value'] for c in labels if c['face']==j)) for j in (0,1))
        for mode, choice in zip(MODES, [(0,0),(1,1),(2,2),(2,0)]):
            maps = [changes[i][n] for i,n in enumerate(choice)]
            cells = [dict(c, metadata=c['value'].translate(maps[c['face']])) for c in labels]
            path = pdfs / (f'{rng.getrandbits(80):020x}'+'.pdf')
            pdf = document(ops, fonts, maps)
            path.write_bytes(pdf)
            printed = verify(path,cells,mode=='correct')
            if mode == 'correct':
                reference = printed
            assert printed == reference
            truth.append(dict(id=path.stem, sha256=digest(pdf), family=family, mode=mode, cells=cells,
                              visible=printed, widths=[W,H], streams=digest(ops),
                              faces=[dict(file=p, sha256=f['hash'], embedded=digest(f['data']))
                                     for f,p in zip(fonts,(f1,f2))]))
    manifest = (json.dumps(truth,indent=1,sort_keys=True)+'\n').encode()
    (folder/'truth.json').write_bytes(manifest)
    print(digest(manifest),len(truth),sum(len(d['cells']) for d in truth))


if __name__ == '__main__':
    import sys
    logging.getLogger('fontTools').setLevel(logging.ERROR)
    generate(Path(sys.argv[1]))
