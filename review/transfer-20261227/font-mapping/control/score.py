"""Strict printed string at each of fifty prespecified boxes. Pass two --words directories."""
import json
from collections import Counter
from pathlib import Path
import sys

import fitz

from prepare import sha

SHA = '7c46ac46fe9f4917fc6608dbb85344d93bc787297dca8fd0b523d2b072879a67'


def reference(source, cells):
    with fitz.open(source) as doc:
        words = [(0.5*(x0+x1),0.5*(y0+y1),s) for x0,y0,x1,y1,s,*_ in doc[0].get_text('words')]
        stream = doc[0].read_contents()
        enc = dict(zip('0123456789. ',[28,31,29,23,22,21,18,19,15,30,16,20],strict=True))
        for c in cells:
            assert exact(words,c)
            if c['column']=='2023':
                amount = c['value']
                if len(amount)>3 and '.' not in amount:
                    amount=amount[:-3]+' '+amount[-3:]
                payload=bytes(enc[ch] for ch in amount)
                assert stream.count(b'('+payload+b')Tj') == 1


def read(folder, stem):
    path = Path(folder)/(stem+'.layout.json')
    if not path.exists():
        return []
    page, = json.loads(path.read_bytes())['pages']
    out = []
    for w in page['words']:
        b = w['bbox']
        out.append((b['x']+b['w']/2,b['y']+b['h']/2,w['text']))
    return out


def exact(words, cell):
    l,t,r,b = cell['box']
    picked = [(x,text) for x,y,text in words if l<=x<r and t<=y<b]
    joined = ''.join(''.join(t.split()) for _,t in sorted(picked))
    return joined.translate(str.maketrans('−–','--')) == cell['value']


def run(args):
    data = Path('truth.json').read_bytes()
    assert sha(data) == SHA
    manifest = json.loads(data)
    pdf = Path('pdfs')/(manifest['stem']+'.pdf')
    assert sha(pdf.read_bytes()) == manifest['sha256']
    reference(pdf, manifest['cells'])
    if not args:
        print('Reference text and 17 source glyph sequences verified.')
        return
    before,after = (read(folder, manifest['stem']) for folder in args)
    metrics = {name:Counter() for name in ['all','tab','other']}
    for c in manifest['cells']:
        a,b = exact(before,c), exact(after,c)
        for key in ['all','tab' if c['column']=='2023' else 'other']:
            metrics[key].update(targets=1,before=int(a),after=int(b),corrected=int(b and not a),
                                worsened=int(a and not b),remaining=int(not b))
    print(json.dumps(metrics,indent=2))


if __name__ == '__main__':
    run(sys.argv[1:])
