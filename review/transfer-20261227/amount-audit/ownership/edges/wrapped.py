"""Exploratory challenge after the freeze. Is each original reading signed correctly?

Generate new one-page PDFs with intact text, including graphics-only minuses.
Keep every position. Count no readings as abstention. A naked magnitude from
a negative field is wrong even when the reader proposes no edits.
"""
from collections import Counter
from hashlib import sha256
from pathlib import Path
import json
import os
import random
import subprocess
import sys

import fitz

PRIOR, FINAL, WORK, OUTPUT = map(Path, sys.argv[1:])
WORK.mkdir(parents=True)
rng = random.Random(18274665)
kinds = ['plain', 'compact', 'upper', 'lower', 'currency', 'upper_path', 'lower_path', 'wrap_digit']
used = set()
results = []
for page_number in range(6):
    doc = fitz.open()
    page = doc.new_page(width=520, height=700)
    font = ('helv','tiro','cour')[page_number%3]
    size = (10,12,11,13,11,10)[page_number]
    cases = []
    labels = kinds * 3
    rng.shuffle(labels)
    for i, kind in enumerate(labels):
        val = rng.randrange(100000, 10000000)
        assert val not in used
        used.add(val)
        text = f'{val//100:,}.{val%100:02d}'
        left, top = 28+232*(i%2), 26+54*(i//2)
        box = [left, top, left+232, top+54]
        page.draw_rect(box, width=(0.45, 0.8, 1.1)[page_number//2])
        x = left+rng.randint(58,105)
        y = top+30
        expected = text if kind in ('plain', 'wrap_digit') else '-'+text
        def put(x0, y0, value):
            page.insert_text((x0,y0), value, fontname=font, fontsize=size)
        if kind == 'wrap_digit':
            put(x,y-5,text[:-1])
            put(x,y+12,text[-1])
        elif kind in ('upper', 'lower', 'upper_path', 'lower_path'):
            put(x, y, text)
            sy = y + (-16 if kind.startswith('upper') else 16)
            sx = x + fitz.get_text_length(text,fontname=font,fontsize=size) - 5
            if kind.endswith('path'):
                page.draw_line((sx,sy-3),(sx+5,sy-3),width=size/10)
            else:
                put(sx,sy,'-')
        else:
            put(x,y,{'plain':'','compact':'-','currency':'-$ '}[kind]+text)
        cases.append(dict(kind=kind, box=box, expected=expected))
    pdf = WORK / f'{page_number}.pdf'
    doc.save(pdf, no_new_id=True)
    doc.close()
    with fitz.open(pdf) as opened:
        render = sha256(opened[0].get_pixmap(dpi=144).samples).hexdigest()
    for name, exe in (('prior',PRIOR),('final',FINAL)):
        cmd = [exe.resolve(), '--library', os.environ['LIB'], 'audit-digits', pdf.resolve(),
               '--amounts', '--cells', '--pdfium', os.environ['PDFIUM']]
        report = json.loads(subprocess.check_output(cmd))
        readings = report['findings']+report['pages'][0]['unchanged']
        assert not report['pages'][0]['skipped']
        for case in cases:
            l,t,r,b = case['box']
            reads = [f['proposed'] for f in readings for a in [f['bbox']]
                     if l<=a['x']+a['w']/2<r and t<=a['y']+a['h']/2<b]
            state = 'empty' if not reads else 'exact' if reads==[case['expected']] else 'wrong'
            case[name] = dict(result=state,readings=reads)
    results.append(dict(page=page_number,font=font,size=size,render=render,cases=cases))
for name in ['prior','final']:
    print(name, Counter((c['kind'],c[name]['result']) for p in results for c in p['cases']))
OUTPUT.write_text(json.dumps(results,indent=2,sort_keys=True)+'\n')
