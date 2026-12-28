"""Post hoc triage for the five altered transfer pages. Read-only, no rescoring."""
from collections import Counter
import json
from pathlib import Path
import sys

import pypdfium2 as pdf
from pypdfium2 import raw


def glyphs(path):
    with pdf.PdfDocument(path) as doc:
        pg = doc[0]
        tp = pg.get_textpage()
        text, centers = [], []
        for i in range(tp.count_chars()):
            text.append(chr(raw.FPDFText_GetUnicode(tp, i)))
            l, b, r, t = tp.get_charbox(i)
            centers.append(((l+r)/2, pg.get_height()-(t+b)/2))
        return ''.join(text), centers


def center(b):
    return b['x']+b['w']/2, b['y']+b['h']/2


def inside(point, rect):
    x, y = point
    return rect[0] <= x < rect[2] and rect[1] <= y < rect[3]


def audit(truth, pairs, outputs):
    rows = []
    for source in json.loads(truth.read_bytes()):
        key = source['id']
        a, xy = glyphs(pairs / 'original' / (key+'.pdf'))
        b, uv = glyphs(pairs / 'altered' / (key+'.pdf'))
        if len(a) != len(b):
            raise ValueError(f'PDFium index drift on {key}')
        numeric = [i for i, c in enumerate(a) if c in '-−()+.,' or c.isdecimal()]
        data = json.loads((outputs / (key+'.json')).read_bytes())
        clean_path = outputs.parent / 'original' / (key+'.json')
        clean = {}
        if clean_path.is_file():
            control = json.loads(clean_path.read_bytes())
            clean = {tuple(q['cell']['indices']): q for q in control['pages'][0]['unchanged']}
        for n, f in enumerate(data['findings']):
            targets = [j for j, t in enumerate(source['targets'])
                       if inside(center(f['bbox']), t['rect'])]
            cell = f['cell']
            ids = cell['indices']
            edits = {e['index']: (e['original'], e['proposed']) for e in f['changes']}
            delta = {i: (b[i], a[i]) for i in ids if b[i] != a[i]}
            bounds = cell['bounds']
            x, y = bounds['x'], bounds['y']
            rect = x, y, x+bounds['w'], y+bounds['h']
            unused = [i for i in numeric if i not in ids and inside(xy[i], rect)]
            before = ''.join(a[max(0, min(ids)-8):min(ids)].split())
            risks = []
            if unused:
                risks.append('extra_numeric')
            if before.endswith(('-$', '−$')):
                risks.append('currency_prefix')
            if f['proposed'].startswith(('-', '(')):
                risks.append('signed')
            match = clean.get(tuple(ids))
            rows.append(dict(clean_ownership=match['cell']['ownership'] if match else None,
                             clean_reading=match['proposed'] if match else None,
                             id=key, finding=n, targets=targets,
                             proposal=f['proposed'], risks=risks,
                             unassigned=[(i, a[i]) for i in unused],
                             prefix=before,
                             altered_prefix=''.join(b[max(0,min(ids)-8):min(ids)].split()),
                             indices=len(ids), changes=len(edits),
                             edits_match=(edits == delta),
                             altered_match=(''.join(b[i] for i in ids) == f['original']),
                             intact_match=(''.join(a[i] for i in ids) == f['proposed']),
                             centers_match=all(abs(xy[i][j]-uv[i][j]) < .01
                                               for i in ids for j in (0, 1))))
    return rows


def crops(pairs, dest):
    import fitz
    dest.mkdir(parents=True, exist_ok=True)
    boxes = {
        'p054': [(350,627,550,699)],
        'p153': [(296,563,585,634)],
        'p162': [(30,90,550,216),(356,410,567,483)],
        'p355': [(211,122,551,201),(242,270,548,342),(76,369,521,619)]
    }
    for key, rects in boxes.items():
        with fitz.open(pairs / 'original' / (key+'.pdf')) as doc:
            for n, rect in enumerate(rects):
                pix = doc[0].get_pixmap(matrix=fitz.Matrix(4, 4), clip=fitz.Rect(*rect),
                                        colorspace=fitz.csGRAY)
                pix.save(str(dest / f'{key}-{n}.png'))


if __name__ == '__main__':
    findings = audit(*map(Path, sys.argv[1:4]))
    for label, graded in [('outside', False), ('inside', True)]:
        bucket = [r for r in findings if bool(r['targets']) == graded]
        print(label, len(bucket), 'findings',
              sum(r['indices'] for r in bucket), 'members',
              sum(r['changes'] for r in bucket), 'changes')
        print('mismatches', {k: sum(not r[k] for r in bucket)
                             for k in ('altered_match','intact_match','edits_match','centers_match')})
        print('risks', dict(Counter(k for r in bucket for k in r['risks'])))
        for r in bucket:
            if r['unassigned'] or 'currency_prefix' in r['risks']:
                print(r['id'], r['finding'], r['proposal'], r['unassigned'], repr(r['prefix']),
                      r['clean_ownership'], r['clean_reading'])
    if len(sys.argv) > 4:
        Path(sys.argv[4]).write_text(json.dumps(findings, indent=2)+'\n')
    if len(sys.argv) > 5:
        crops(Path(sys.argv[2]), Path(sys.argv[5]))
