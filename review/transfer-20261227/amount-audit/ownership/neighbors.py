"""Post hoc diagnostic on clean printed positions, one vote per physical place."""
from collections import Counter
import json
from pathlib import Path
import sys

import fitz

from score import check, load


def closer(doc, root):
    with fitz.open(root/'pdfs'/(doc['id']+'.pdf')) as pdf:
        raw = pdf[0].get_text('rawdict', flags=fitz.TEXT_INHIBIT_SPACES)
    chars = [c for b in raw['blocks'] for line in b['lines']
             for span in line['spans'] for c in span['chars']]
    cells = []
    for t in doc['targets']:
        x, y, u, v = t['cell']
        seq = [c for c in chars for a,b,d,e in [c['bbox']]
               if x <= (a+d)/2 < u and y <= (b+e)/2 < v]
        check(''.join(c['c'] for c in seq) == t['amount'], doc['id'])
        cells.append(seq)

    def gap(mark, seq):
        left, _, right, _ = mark['bbox']
        return min((max(0, a-right, left-d) for c in seq if c['c'].isdigit()
                    for a,_,d,_ in [c['bbox']]), default=float('inf'))

    for i,t in enumerate(doc['targets']):
        if t['style'] != 'wide':
            continue
        seq = cells[i]
        mark = max((c for c in seq if c['c'] in '+-()'), key=lambda m:gap(m,seq))
        x,y,u,v = t['cell']
        for j, other in enumerate(doc['targets']):
            a,b,d,e = other['cell']
            if y==b and v==e and (x==d or u==a) and gap(mark,cells[j]) < gap(mark,seq):
                yield i, j
                break


root, results, out = map(Path, sys.argv[1:])
proof = load(root/'proof.json')['designs']
rows = {(r['id'],r['target']):r for r in load(results) if r['mode']=='clean'}
data = []
counts = Counter()
for doc in load(root/'truth.json'):
    if doc['mode'] != 'clean':
        continue
    for i,j in closer(doc,root):
        r = rows[doc['id'],i]
        lines = proof[doc['design']].get('baseline')
        offset = 'unknown' if lines is None else ('same' if lines[i]==lines[j] else 'staggered')
        label = (r['border'], offset, r['all_readings'])
        counts[label] += 1
        data.append(dict(design=doc['design'], target=i, neighbor=j, alignment=offset,
                         border=r['border'], result=r['all_readings'], box=r.get('four_close')))
out.write_text(json.dumps(data, sort_keys=True, indent=2)+'\n')
print(len(data), counts)
