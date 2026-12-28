"""Describe source evidence after scoring. Does not run the reader."""
from collections import Counter
import ctypes
import json
from pathlib import Path
import sys
import pypdfium2 as pdfium
import pypdfium2.raw as raw


def object_text(page, i):
    obj = raw.FPDFText_GetTextObject(page, i)
    if not obj:
        return ''
    n = raw.FPDFTextObj_GetText(obj, page, None, 0)
    buf = (ctypes.c_ushort * ((n+1)//2))()
    size = raw.FPDFTextObj_GetText(obj, page, buf, n)
    return bytes(buf)[:size].decode('utf-16-le').rstrip(chr(0))


def diagnose(truth, predictions, source):
    index = {(r['id'], r['index']): r for r in predictions}
    totals = {}
    rows = []
    for d in truth:
        key = d['id']
        counts = Counter()
        with pdfium.PdfDocument(source / (key + '.pdf')) as doc:
            page = doc[0]
            tp = page.get_textpage()
            left, _, _, top = page.get_bbox()
            chars = []
            for i in range(tp.count_chars()):
                if raw.FPDFText_IsGenerated(tp, i):
                    continue
                x1, y1, x2, y2 = tp.get_charbox(i)
                chars.append((i, chr(raw.FPDFText_GetUnicode(tp, i)),
                              (x1+x2)*0.5-left, top-(y1+y2)*0.5))
            for j, t in enumerate(d['targets']):
                if t['style'] != 'wide':
                    continue
                l, u, r, b = t['rect']
                hits = [(i,c) for i,c,x,y in chars if l <= x < r and u <= y < b]
                signs = [i for i,c in hits if c in ('-', '−')]
                digits = [i for i,c in hits if c.isdigit()]
                if len(signs) != 1 or not digits:
                    raise ValueError((key, j, hits))
                sign = signs[0]
                text = object_text(tp, sign)
                pad = len(text)>1 and text[0] in ('-', '−') and text[1:].strip(' ') == ''
                distance = min(digits) - sign
                stage = index[key,j]['after']
                counts[stage, pad, distance] += 1
                rows.append(dict(id=key, index=j, stage=stage, padded=pad,
                                 first_digit_offset=distance, object_chars=len(text)))
        if counts:
            totals[key] = [[*k,v] for k,v in sorted(counts.items())]
    return dict(totals=totals, rows=rows)


if __name__ == '__main__':
    base = Path(__file__).resolve().parent / 'reserve'
    truth = json.loads((base / 'public/truth.json').read_bytes())
    scores = json.loads(Path(sys.argv[2]).read_bytes())
    print(json.dumps(diagnose(truth, scores, Path(sys.argv[1])), indent=2, sort_keys=True))
