"""Rebuild and validate the visually verified financial control pages."""
from concurrent.futures import ThreadPoolExecutor
from hashlib import sha256
import json
from pathlib import Path
import subprocess
import sys

import fitz
import pypdfium2 as pdf
from pypdfium2 import raw

HERE = Path(__file__).resolve().parent
PINS = {
    "manifest.json": "e3bb6d0e4e3ac46b4b655e55ef6d50a4d2df3f2b586e9cd98668156a490c6ae5",
    "truth.json": "bc08704c08fa3948070ac6e00288183a827fa4d642383a83d8ab543c252d2be5",
    "controls.json": "94101635fcb199bfe12a20a6ed8d13ea48c7c36613d624f7befc0e20c91fdfc0"
}


def digest(data):
    return sha256(data).hexdigest()


def load(name):
    data = (HERE / name).read_bytes()
    if digest(data) != PINS[name]:
        raise ValueError(f'Changed {name}')
    return json.loads(data)


def fetch(spec, out):
    path = out / 'pdfs' / (spec['id'] + '.pdf')
    data = path.read_bytes() if path.is_file() else subprocess.check_output([
        'curl', '-qfsSL', '--proto', '=https', '--proto-redir', '=https',
        '--retry', '2', '--max-time', '45', '--max-filesize', '2600000', spec['url']
    ])
    if len(data) != spec['size'] or digest(data) != spec['sha256']:
        raise ValueError(f'Publisher bytes changed {path}')
    if not path.exists():
        path.write_bytes(data)
    return path


def intersects(p, q):
    return min(p[2],q[2]) > max(p[0],q[0]) and min(p[3],q[3]) > max(p[1],q[1])


def check(chars, targets, tight):
    for t in targets:
        a,b,r,d = t['rect']
        if tight:
            hits = [(x,c) for c,x in chars if intersects(x, t['rect'])]
            if any(l < a or y < b or u > r or v > d for (l,y,u,v),_ in hits):
                raise ValueError(f'Clipped source glyph in {t}')
        else:
            hits = [(x,c) for c,x in chars if
                    a < (x[0]+x[2])/2 < r and b < (x[1]+x[3])/2 < d]
        text = ''.join(c for x,c in sorted(hits, key=lambda p:p[0][0]))
        if text != t['amount']:
            raise ValueError(f'Label check failed {text!r} in {t}')


def verify(path, page_no, targets):
    with fitz.open(path) as doc:
        page = doc[page_no]
        if page.rotation:
            raise ValueError('Expected upright page')
        chars = [(c['c'], c['bbox']) for block in page.get_text('rawdict',flags=0)['blocks']
                 for line in block.get('lines',[]) for span in line['spans']
                 for c in span['chars'] if not c['c'].isspace()]
        for t in targets:
            if not page.rect.contains(fitz.Rect(t['rect'])):
                raise ValueError(f'Off-page target {t}')
        check(chars, targets, False)
        image = page.get_pixmap(dpi=144, colorspace=fitz.csRGB, alpha=False)
        proof = dict(contents_sha256=digest(page.read_contents()),
                     mupdf_rgb144_sha256=digest(image.samples),
                     size=[image.width, image.height])
    with pdf.PdfDocument(path) as doc:
        pg = doc[page_no]
        tp = pg.get_textpage()
        left, bottom, right, top = pg.get_bbox()
        proof['pdfium_bbox'] = [left, bottom, right, top]
        proof['height_flipped_to_local_delta'] = [-left, top - pg.get_height()]
        glyphs = []
        for i in range(tp.count_chars()):
            c = chr(raw.FPDFText_GetUnicode(tp, i))
            if c.isspace():
                continue
            x,b,r,t = tp.get_charbox(i)
            glyphs.append((c, (x-left, top-t, r-left, top-b)))
        check(glyphs, targets, True)
        proof['pdfium_rgb144_sha256'] = digest(pg.render(scale=2).to_pil().convert('RGB').tobytes())
    return proof


def balances(case):
    """Check row and column arithmetic without modifying any printed value."""
    key = case['id']
    size = {'w101': 5, 'w125': 4, 'w126': 9, 'w127': 7, 'w128': 5}[key]
    targets = case['targets']

    def dollars(item):
        token = item['amount'].replace('$', '').replace(',', '')
        if token == '-':
            return 0
        if token.startswith('(') and token.endswith(')'):
            return -int(token[1:-1])
        return int(token)

    rows = [[dollars(t) for t in targets[i:i+size]]
            for i in range(0, len(targets), size)]
    horizontal = []
    for row in rows:
        if key == 'w101':
            horizontal.append(sum(row[:4])-row[4])
        elif key in ('w125', 'w128'):
            horizontal.append(sum(row[:3])-row[3])
        elif key == 'w126':
            horizontal.extend([sum(row[:4])-row[4], row[5]+row[6]-row[7],
                               row[4]+row[7]-row[8]])
        elif key == 'w127':
            horizontal.extend([row[0]+row[1]-row[2], sum(row[2:5])-row[5]])

    if key == 'w101':
        groups = [rows[:4], rows[4:]]
    elif key == 'w127':
        groups = [rows[:4], rows[3:]]
    elif key == 'w128':
        groups = [rows[:9], rows[9:13], rows[13:16], rows[15:18],
                  [rows[12], rows[17], rows[18]]]
    else:
        groups = [rows]
    vertical = [sum(col[:-1])-col[-1] for group in groups
                for col in zip(*group, strict=True)]
    residuals = [{i:n for i,n in enumerate(check) if n} for check in (horizontal, vertical)]
    expected = [{0:-2}, {4:2}] if key == 'w101' else [{}, {}]
    if residuals != expected:
        raise ValueError((key, residuals))
    print(key, len(horizontal), 'horizontal checks,', len(vertical), 'vertical checks')


def main(out):
    sources = load('manifest.json')['sources']
    truth = {d['id']:d for d in load('truth.json')}
    controls = {d['id']:d for d in load('controls.json')}
    proof = dict(inputs=PINS, pymupdf=fitz.VersionBind,
                 pypdfium2=str(pdf.PYPDFIUM_INFO), pdfium=str(pdf.PDFIUM_INFO), pages=[])
    for folder in ('pdfs', 'original'):
        (out/folder).mkdir(parents=True, exist_ok=True)
    with ThreadPoolExecutor(max_workers=3) as pool:
        paths = list(pool.map(lambda s:fetch(s,out), sources))
    for source, path in zip(sources, paths, strict=True):
        key = source['id']
        n = source['label_page'] - 1
        case = truth.pop(key)
        balances(case)
        extra = controls.pop(key, {'page':n+1, 'targets':[]})
        if case['page'] != n+1 or extra['page'] != n+1:
            raise ValueError(f'Page mismatch {key}')
        labels = case['targets'] + extra['targets']
        for i, label in enumerate(labels):
            if any(intersects(label['rect'], other['rect']) for other in labels[:i]):
                raise ValueError(f'Overlapping labels {key}')
        isolated = out/'original'/path.name
        with fitz.open(path) as doc:
            if len(doc) != source['pages']:
                raise ValueError(f'Page count mismatch {key}')
            if source['isolation'] == 'insert':
                with fitz.open() as selected:
                    selected.insert_pdf(doc, from_page=n, to_page=n)
                    isolated.write_bytes(selected.tobytes(garbage=1, no_new_id=True))
            else:
                doc.select([n])
                isolated.write_bytes(doc.tobytes(garbage=1, no_new_id=True))
        before = verify(path, n, labels)
        after = verify(isolated, 0, labels)
        if before != after:
            raise ValueError(f'Page changed {key} {before} {after}')
        proof['pages'].append(dict(id=key, page=n+1, labels=len(case['targets']),
                                   controls=len(extra['targets']),
                                   original_sha256=digest(isolated.read_bytes()), **before))
        print(key, len(case['targets']), len(extra['targets']), 'verified', flush=True)
    if truth or controls:
        raise ValueError('Unused labels')
    (out/'proof.json').write_text(json.dumps(proof, indent=2)+'\n')


if __name__ == '__main__':
    main(Path(sys.argv[1] if len(sys.argv)>1 else '.'))
