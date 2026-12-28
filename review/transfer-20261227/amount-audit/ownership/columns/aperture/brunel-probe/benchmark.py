"""Measure pixel band placement against earlier labeled PDF pages."""
from collections import Counter
from hashlib import sha256
from pathlib import Path
import json
import math
import subprocess
import sys

import pypdfium2 as pdfium
import pypdfium2.raw as raw

FAR = {'trail_far', 'lead_far', 'trail_unit', 'lead_unit', 'plus_far', 'wide'}
GRID = 'eb0c81bcb82b15dbc25e012c265981cd5d48a0bc66f85417ffde2864fa1e63f7'


def read(path):
    return json.loads(path.read_bytes())


def check(ok, message):
    if not ok:
        raise ValueError(message)


def points(page):
    left, _, _, top = page.get_bbox()
    tp = page.get_textpage()
    chars = []
    for i in range(tp.count_chars()):
        c = chr(raw.FPDFText_GetUnicode(tp, i))
        if c.isspace() or raw.FPDFText_IsGenerated(tp, i):
            continue
        x, y, r, b = tp.get_charbox(i)
        chars.append((i, (x+r)/2-left, top-(y+b)/2, c))
    return chars


def select(chars, box, sx=1, sy=1):
    l, t, r, b = box
    return frozenset(i for i,x,y,_ in chars if l <= x*sx < r and t <= y*sy < b)


def locate(detector, page, scale, extra_margin=False):
    w, h = page.get_size()
    factor = min(scale, 3600/max(w,h))
    u, v = [math.floor(x*factor+0.5) for x in (w,h)]
    bitmap = pdfium.PdfBitmap.new_native(u,v,raw.FPDFBitmap_Gray)
    bitmap.fill_rect((255,255,255,255),0,0,u,v)
    flags = raw.FPDF_GRAYSCALE | raw.FPDF_RENDER_LIMITEDIMAGECACHE
    raw.FPDF_RenderPageBitmap(bitmap, page, 0, 0, u, v, 0, flags)
    pixels = bitmap.to_pil().tobytes()
    check(len(pixels) == u*v, 'bad raster')
    sx = u/w
    if extra_margin:
        extra = u//2
        pixels = b''.join(pixels[i:i+u] + b'\xff'*extra for i in range(0, len(pixels), u))
        u += extra
    result = subprocess.check_output([detector,str(u),str(v)], input=pixels)
    return [list(map(int,row.split())) for row in result.splitlines()], sx, v/h


def examine(detector, source, doc, digest, prior):
    key = doc['id']
    path = source / (key+'.pdf')
    check(sha256(path.read_bytes()).hexdigest() == digest, key)
    with pdfium.PdfDocument(path) as pdf:
        check(len(pdf)==1, key)
        page = pdf[0]
        cells = doc['targets']
        details = {}
        for factor in (4,3,2):
            bands, sx, sy = locate(detector,page,factor)
            details[factor*72] = bands,sx,sy
        if 'design' in doc:
            details['margin'] = locate(detector,page,4,True)
        # Only the grader sees the PDF text and registered positions.
        chars = points(page)
        expected = [select(chars,t.get('cell',t['rect'])) for t in cells]
        rows = []
        for j,(t,want) in enumerate(zip(cells,expected,strict=True)):
            literal = ''.join(c for i,x,y,c in chars if i in want)
            if t['style'] in FAR:
                check(sum(c.isdigit() for c in literal) > 0 and
                      sum(c in '+-−' for c in literal)==1, (key,j,literal))
            rows.append(dict(index=j, style=t['style'], far=t['style'] in FAR,
                             prior=prior[key,j], states=[]))
        for dpi,(bands,sx,sy) in details.items():
            groups = [select(chars,b[3:7],sx,sy) for b in bands]
            for row,want in zip(rows,expected,strict=True):
                hits = [k for k,g in enumerate(groups) if g & want]
                if not want:
                    outcome = 'blank'
                elif not hits:
                    outcome = 'absent'
                elif len(hits)>1:
                    outcome = 'multiple'
                elif groups[hits[0]] - want:
                    outcome = 'foreign'
                elif groups[hits[0]] != want:
                    outcome = 'partial'
                elif not bands[hits[0]][-1]:
                    outcome = 'no_ink_flag'
                else:
                    outcome = 'isolated'
                row['states'].append(outcome)
        return dict(bands=[len(b[0]) for b in details.values()], rows=rows)


def summarize(pages, n):
    rows = [r for p in pages.values() for r in p['rows']]
    groups = dict(all=rows, far=[r for r in rows if r['far']],
                  withheld_far=[r for r in rows if r['far'] and r['prior']=='empty'],
                  unsafe=[r for r in rows if r['prior'] in ('sign','fragment')])
    return {k:[Counter(r['states'][v] for r in group) for v in range(n)] for k,group in groups.items()}


def run(detector, grid, reserve, original, authored):
    check(sha256(detector.with_name('grid.rs').read_bytes()).hexdigest()==GRID, 'wrong grid.rs')
    result = dict(dpi=[288,216,144], pdfium=str(pdfium.PDFIUM_INFO), pypdfium2=str(pdfium.PYPDFIUM_INFO))
    for key, folder, source, scores in [
            ('reserve', grid/'reserve/public', reserve, grid/'reserve/results/original.json'),
            ('previous', grid/'public', original, grid/'replay/original.json'),
            ('authored', grid/'generated', authored, grid/'replay/generated.json')]:
        proof = read(folder/'proof.json')
        labels = read(folder/'truth.json')
        decisions = read(scores)
        if key=='authored':
            hashes = {k:v['sha256'] for k,v in proof['designs'].items()}
            decisions = decisions['rows']
        else:
            hashes = {p['id']:p['original_sha256'] for p in proof['cases']}
        prior = {(r['id'],r['index']):r['after'] for r in decisions}
        pages = {}
        for doc in sorted(labels, key=lambda d:(d.get('mode')!='row',d['id'])):
            k = doc['id']
            status = examine(detector,source,doc,hashes[k],prior)
            if key=='authored' and doc['mode']!='row':
                check(status==pages[doc['design']+'_row'],k)
            else:
                pages[k] = status
        runs = ['288','216','144'] + (['288_margin'] if key=='authored' else [])
        result[key] = dict(pages=pages, runs=runs, summary=summarize(pages,len(runs)))
        print(key, result[key]['summary']['far'],flush=True,file=sys.stderr)
    return result


if __name__ == '__main__':
    data = run(*(Path(p).resolve() for p in sys.argv[1:-1]))
    out = Path(sys.argv[-1])
    out.mkdir(exist_ok=True)
    for panel in ('reserve','previous','authored'):
        pages = data[panel].pop('pages')
        records = []
        for key, info in pages.items():
            for r in info['rows']:
                records.append(json.dumps(dict(id=key, **r),sort_keys=True))
        data[panel]['bands'] = {k: v['bands'] for k,v in pages.items()}
        (out/(panel+'.json')).write_text('[\n'+',\n'.join(records)+'\n]\n')
    (out/'summary.json').write_text(json.dumps(data,sort_keys=True,indent=2)+'\n')
