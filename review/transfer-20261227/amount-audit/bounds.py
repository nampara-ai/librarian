"""Post hoc diagnostic. Assume oracle cell geometry, never read a reference amount in the filter."""
from collections import Counter
from pathlib import Path
import argparse
import json
import math

import fitz
from score import HERE, read, assign, norm, inside


def filter_region(rect, box, pix):
    left, top, right, bottom = rect
    a, b = box['x'], box['x']+box['w']
    if not (left <= a < b <= right and top <= box['y'] and box['y']+box['h'] <= bottom):
        return 'overhang'
    # Sample the remaining side strips at 144 dpi. Ignore the outermost
    # pixel at each crop edge. This can catch a sign with no text box.
    y0 = max(0, math.ceil(top*2)+1)
    y1 = min(pix.height, math.floor(bottom*2)-1)
    pixels = pix.samples_mv
    for x0, x1 in ((left, a), (b, right)):
        for x in range(max(0, math.ceil(x0*2)+1), min(pix.width, math.floor(x1*2)-1)):
            column = [pixels[y*pix.stride+x] for y in range(y0, y1)]
            if column and max(column)-min(column) >= 80:
                return 'other_ink'
    return 'kept'


def from_layout(layout):
    # These are tight word unions, not physical borders of table cells.
    for el in layout['document']['elements']:
        for cell in el.get('cells', []):
            b = cell['bbox']
            if b['w'] > 0 and b['h'] > 0:
                yield [b['x'], b['y'], b['x'] + b['w'], b['y'] + b['h']], norm(cell['text'])


def automatic(alert, regions, pix, centers):
    owners = [(r, t) for r, t in regions if inside(alert['bbox'], r)]
    if not owners:
        return 'no_box'
    if len(owners) != 1:
        return 'ambiguous'
    rect, observed = owners[0]
    if norm(alert['original']) != observed:
        return 'different_text'
    if centers:
        if not all(inside(c['bbox'], rect) for c in alert['changes']):
            return 'outside_change'
        return 'kept'
    return filter_region(rect, alert['bbox'], pix)


def compare(audits, scores, pdfs, targets, name, layouts=None, centers=False):
    counts = Counter()
    classified = {(k, i): status for k, i, status, *_ in read(scores)}
    for doc in targets:
        stem = doc['id']
        reports = read(audits/(stem+'.json'))['findings']
        cells = [dict(rect=t['rect']) for t in doc['targets']]
        buckets, outside = assign(reports, cells)
        if layouts is not None:
            regions = list(from_layout(read(layouts/(stem+'.layout.json'))))
        counts['outside'] += outside
        with fitz.open(pdfs/(stem+'.pdf')) as pdf:
            if len(pdf) != 1 or pdf[0].rotation:
                raise ValueError(stem)
            pix = pdf[0].get_pixmap(dpi=144, colorspace=fitz.csGRAY, alpha=False)
            for i, hits in enumerate(buckets):
                if not hits:
                    continue
                if len(hits) != 1:
                    reason = 'multiple'
                elif layouts is not None:
                    reason = automatic(hits[0], regions, pix, centers)
                else:
                    reason = filter_region(cells[i]['rect'], hits[0]['bbox'], pix)
                status = classified[stem, i]
                if status in ('quiet', 'empty'):
                    raise ValueError((name, stem, i))
                key = 'exact' if status == 'exact' else 'unsafe'
                counts[key] += 1
                counts[key+'_'+reason] += 1
    return dict(counts)


def main(audits, results, public, synthetic, wave, layouts=None, centers=False):
    root = [HERE, HERE/'second', HERE/'third'][wave-1]
    prefix = ['sign', 'new', 'last'][wave-1]
    out = {}
    for arm in ['signoriginal', 'signaltered', 'signblind', 'shifted']:
        fake = arm in ('signblind', 'shifted')
        folder = root/('synthetic' if fake else 'public')
        pdfs = synthetic if fake else public/arm.removeprefix('sign')
        key = arm.replace('sign', prefix) if arm != 'shifted' or wave == 1 else prefix+'shifted'
        group = prefix+'blind' if arm == 'shifted' else key
        layout_dir = None if layouts is None else layouts/group
        out[arm] = compare(audits/key, results/(arm+'.json'), pdfs, read(folder/'truth.json'),
                           arm, layout_dir, centers)
    return out


if __name__ == '__main__':
    cli = argparse.ArgumentParser(description=__doc__)
    for name in ('audits', 'results', 'public', 'synthetic'):
        cli.add_argument(name, type=Path)
    cli.add_argument('wave', type=int, choices=[1, 2, 3])
    cli.add_argument('--layouts', type=Path, help='Use actual Fast cells in place of reference regions')
    cli.add_argument('--centers', action='store_true', help='Test changed character centers and full raw spelling')
    args = cli.parse_args()
    if args.centers and args.layouts is None:
        cli.error('--centers requires --layouts')
    print(json.dumps(main(**vars(args)), indent=2, sort_keys=True))
