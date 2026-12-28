"""Review complete ruled cells on the third public panel, including detached signs."""
import json
from pathlib import Path
import sys

import pypdfium2 as pdf
from pypdfium2 import raw


def intersects(a, b):
    return (max(a[0], b[0]) < min(a[2], b[2]) and
            max(a[1], b[1]) < min(a[3], b[3]))


def box(f):
    b = f['bbox']
    return b['x'], b['y'], b['x']+b['w'], b['y']+b['h']


def marks(path):
    with pdf.PdfDocument(path) as doc:
        pg = doc[0]
        tp = pg.get_textpage()
        for i in range(tp.count_chars()):
            c = chr(raw.FPDFText_GetUnicode(tp, i))
            if c.isspace():
                continue
            l, b, r, u = tp.get_charbox(i)
            yield i, c, (l, pg.get_height()-u, r, pg.get_height()-b)


def audit(truth, originals, outputs):
    for case in json.loads(truth.read_bytes()):
        key = case['id']
        elements = list(marks(originals / (key+'.pdf')))
        data = json.loads((outputs / (key+'.json')).read_bytes())
        readings = data['pages'][0]['unchanged'] + data['findings']
        for n, target in enumerate(case['targets']):
            cell = target['cell']
            hits = [f for f in readings if intersects(cell, box(f))]
            glyphs = [(i, c) for i, c, bounds in elements if intersects(cell, bounds)]
            text = ''.join(c for _, c in glyphs)
            indices = [i for i, _ in glyphs]
            signs = [i for i, c in glyphs if c in '()+-−']
            if (text != target['amount'] or len(hits) != 1 or hits[0]['proposed'] != text or
                    hits[0]['cell']['indices'] != indices or hits[0]['cell']['sign_indices'] != signs):
                raise ValueError((key, n, text, [f['proposed'] for f in hits]))
        print(key, len(case['targets']), 'complete cells agree')
        if key == 'p008':
            # Manually traced region in the first visible table row, outside the labels.
            rect = (339, 142, 400, 167.5)
            full = ''.join(c for _, c, bounds in elements if intersects(rect, bounds))
            seen = [f['proposed'] for f in readings if intersects(rect, box(f))]
            print('p008 unlabeled wrapped value', full, 'readings', seen)


if __name__ == '__main__':
    audit(*map(Path, sys.argv[1:]))
