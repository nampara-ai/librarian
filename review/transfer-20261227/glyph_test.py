"""Generate and independently verify deliberately varied non-BMP glyphs."""
from pathlib import Path
from reportlab.pdfbase import ttfonts, pdfmetrics
from reportlab.pdfgen.canvas import Canvas
import collections, random, re, subprocess, sys

def generate():
    # ReportLab 4.4 emits bare five-digit code points. Encode Unicode
    # destinations of the ToUnicode CMap as UTF-16BE for conforming PDFs.
    orig=ttfonts.makeToUnicodeCMap
    def cmap(name,subset):
        return re.sub(r"<([0-9A-F]{5,6})>",lambda m:'<'+chr(int(m[1],16)).encode('utf-16-be').hex().upper()+'>',orig(name,subset))
    ttfonts.makeToUnicodeCMap=cmap
    root=Path('glyphs/pdfs')
    root.mkdir(parents=True,exist_ok=True)
    for style in ['DejaVuMathTeXGyre','DejaVuSans','NotoSansSymbols2-Regular']:
        f=next(Path('/usr/share/fonts').rglob(style+'.ttf'))
        font=ttfonts.TTFont(style,str(f))
        pdfmetrics.registerFont(font)
        pool=sorted(k for k,v in font.face.charToGlyph.items() if k>65535 and v)
        wanted=''.join(map(chr,random.Random(71247061).sample(pool,80)))
        path=root/(style+'.pdf')
        c=Canvas(str(path),invariant=1)
        for j in range(10):
            c.setFont("Helvetica",12)
            c.drawString(65,690-42*j,f'Column {j+1}  USD ({1000+j}.00)')
            c.setFont(style,14)
            for k,ch in enumerate(wanted[8*j:8*j+8]):
                c.drawString(260+k*32,690-42*j,ch)
        c.save()
        assert read_pdf(path)==wanted,style
        print(style,len(wanted))
def keep(s):
    return ''.join(c for c in s if ord(c)>65535)
def read_pdf(p):
    return keep(subprocess.check_output(['pdftotext','-layout',str(p),'-']).decode())
def check(path):
    for f in sorted(Path('glyphs/pdfs').glob('*.pdf')):
        s=(path/f.with_suffix('.md').name).read_text()
        want,got=read_pdf(f),keep(s)
        print(f.stem, len(want), len(got),sum((collections.Counter(want)&collections.Counter(got)).values()),s.count('\ufffd'),want==got)
if __name__=='__main__':
    if len(sys.argv)==1:generate()
    else:check(Path(sys.argv[1]))
