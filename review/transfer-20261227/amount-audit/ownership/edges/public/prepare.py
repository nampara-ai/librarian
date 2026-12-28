"""Recreate the locked external controls and validate visible cell edges."""

from pathlib import Path
import argparse
import hashlib
import json
import subprocess

import fitz
from PIL import Image, ImageChops


HERE = Path(__file__).resolve().parent
TRUTH_DIGEST = 'cccfea873869db527c232e144e8cca20c31dcd440fe4aa9a1682b7f803359428'


def sha(data):
    return hashlib.sha256(data).hexdigest()


def check(ok, details):
    if not ok:
        raise ValueError(details)


def acquire(case, root):
    f = root / 'cache' / (case['id'] + '.pdf')
    data = f.read_bytes() if f.exists() else subprocess.check_output([
        'curl', '-qfsSL', '--proto', '=https', '--proto-redir', '=https',
        '--max-time', '60', '--max-filesize', '4800000', case['url']])
    check(sha(data) == case['source_sha256'], f'{f} hash mismatch')
    if not f.exists():
        f.write_bytes(data)
    return data


def verify_page(page, targets):
    # This panel draws full borders as narrow, solid rectangles.
    lines = []
    for item in page.get_drawings():
        b = item['rect']
        if item['type'] != 'f' or not item['fill'] or max(item['fill']) > 0.3:
            continue
        if b.width <= 1 and b.height > 4:
            lines.append(('v', (b.x0+b.x1)/2, b.y0, b.y1))
        if b.height <= 1 and b.width > 4:
            lines.append(('h', (b.y0+b.y1)/2, b.x0, b.x1))
    chars = [(fitz.Rect(c['bbox']), c['c'])
             for block in page.get_text('rawdict', flags=0)['blocks']
             for line in block.get('lines', []) for span in line['spans']
             for c in span['chars'] if not c['c'].isspace()]
    for target in targets:
        left, top, right, bottom = target['cell']
        for axis, at, start, end in [('v',left,top,bottom), ('v',right,top,bottom),
                                     ('h',top,left,right), ('h',bottom,left,right)]:
            check(any(a == axis and abs(q-at) < 0.012 and x <= start+.51 and y >= end-.51
                      for a, q, x, y in lines), (axis, at, start, end))
        for field in ['cell', 'rect']:
            bounds = fitz.Rect(target[field])
            visible = ''.join(c for b, c in sorted(chars, key=lambda e: e[0].x0)
                              if (b.tl+b.br)/2 in bounds).replace('−', '-')
            check(visible == target['amount'], (field, visible, target['amount']))


def pixels(page):
    pix = page.get_pixmap(dpi=144, colorspace=fitz.csRGB, alpha=False)
    return Image.frombytes('RGB', (pix.width,pix.height),pix.samples)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('output_dir', type=Path)
    root = parser.parse_args().output_dir
    for folder in ['cache', 'original']:
        (root / folder).mkdir(parents=True, exist_ok=True)
    truth = (HERE / 'truth.json').read_bytes()
    check(sha(truth) == TRUTH_DIGEST, 'truth hash mismatch')
    proof = dict(truth_sha256=sha(truth), pymupdf=fitz.VersionBind, cases=[])
    fitz.TOOLS.set_icc(False)
    for case in json.loads(truth):
        print(case['id'], flush=True)
        with fitz.open(stream=acquire(case, root), filetype='pdf') as src, fitz.open() as out:
            i = case['page'] - 1
            before = pixels(src[i])
            verify_page(src[i], case['targets'])
            content = sha(src[i].read_contents())
            out.insert_pdf(src, from_page=i, to_page=i)
            original = out.tobytes(garbage=1, no_new_id=True)
        with fitz.open(stream=original, filetype='pdf') as isolated:
            after = pixels(isolated[0])
            check(content == sha(isolated[0].read_contents()), 'content mismatch')
            check(before.size == after.size, 'image dimensions')
            delta = max(hi for lo, hi in ImageChops.difference(before, after).getextrema())
            check(delta <= 4, 'unexpected rendering change')
            verify_page(isolated[0], case['targets'])
        (root / 'original' / (case['id']+'.pdf')).write_bytes(original)
        proof['cases'].append(dict(id=case['id'], original_sha256=sha(original),
                                   source_rgb144_noicc_sha256=sha(before.tobytes()),
                                   page_rgb144_noicc_sha256=sha(after.tobytes()),
                                   max_channel_delta=delta, content_sha256=content,
                                   verified_cells=len(case['targets']),
                                   verified_edges=4*len(case['targets'])))
    (root/'proof.json').write_text(json.dumps(proof,indent=2)+'\n')


if __name__ == '__main__':
    main()
