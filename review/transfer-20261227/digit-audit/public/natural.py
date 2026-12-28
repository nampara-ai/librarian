"""Reproduce the independent natural date probe in a fresh working directory."""
import json
from pathlib import Path

import fitz
from prepare import digest, source

SOURCE = dict(
    id='r051', publisher='Meridian Energy',
    url=('https://www.meridianenergy.co.nz/public/Investors/Reports-and-presentations/'
         'Interim-results-and-reports/2012/320eabcc95/'
         'Half-yearly-report-for-the-period-ending-31-December-2011.pdf'),
    source_sha256='0aa1a592d1cf3b2f929ec57654496b80b854ae2e3294ca1c3de711eb26185980',
)
# Four instances of the same printed date reviewed in full caption crops.
SAMPLES = [
    (8, [111,399,120,410]),
    (8, [276,306,286,317]),
    (9, [111,267,121,278]),
    (14, [277,616,286,627]),
]


def prepare_date():
    Path('inputs').mkdir(exist_ok=True)
    Path('natural').mkdir()
    Path('captions').mkdir()
    with source(SOURCE) as pdf:
        raw = Path('inputs/r051.pdf').read_bytes()
        assert digest(raw) == SOURCE['source_sha256'] and len(pdf) == 40
        assert '/zero.LP' in pdf.xref_object(216) and '/three.LP' in pdf.xref_object(216)
        assert b'<1F> <E543>' in pdf.xref_stream(217)
        assert pdf.xref_get_key(219, 'Encoding') == ('xref', '216 0 R')
        assert pdf.xref_get_key(219, 'ToUnicode') == ('xref', '217 0 R')
        doc = dict(SOURCE, kind='natural-date', pages=len(pdf), sha256=digest(raw),
                   width=pdf[7].rect.width, height=pdf[7].rect.height, targets=[])
        for i, (page, rect) in enumerate(SAMPLES):
            p = pdf[page-1]
            assert p.rect == pdf[7].rect and any(f[0] == 219 for f in p.get_fonts())
            left, top, right, bottom = rect
            selected = [t for a,b,c,d,t,*_ in p.get_text('words')
                        if left <= (a+c)/2 < right and top <= (b+d)/2 < bottom]
            assert selected == ['\ue5430'], (page, selected)
            clip = fitz.Rect(left-84, top-3, right+31, bottom+3)
            pix = p.get_pixmap(dpi=360, clip=clip, alpha=False)
            pix.save(f'captions/p{page}-{i}.png')
            doc['targets'].append(dict(page=page, rect=rect, amount='30',
                                       rgb_360=digest(pix.samples)))
    Path('natural/r051.pdf').write_bytes(raw)
    payload = (json.dumps([doc], indent=2)+'\n').encode()
    Path('natural.json').write_bytes(payload)
    print('natural', digest(payload))


if __name__ == '__main__':
    if not __debug__:
        raise RuntimeError('Run with assertions enabled')
    prepare_date()
