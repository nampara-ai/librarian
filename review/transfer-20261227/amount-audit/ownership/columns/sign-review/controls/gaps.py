"""Post-freeze diagnostic. Vary heading content and spacing independently.

One four-row pattern. The legend and heading specify polarity. Do not
pool these dependent observations with unfamiliar reports or blind pairs.
"""
from hashlib import sha256
import itertools
import json
from pathlib import Path
import sys

import fitz
import pypdfium2 as pd

import run


def make(face, gap, variant, signed):
    xs = (80, 140, 200 + gap, 260 + gap)
    doc = fitz.open()
    p = doc.new_page(width=385, height=225)
    heading = {'words': ['North', 'South', 'East', 'West'],
               'quarter': ['Q1 North', 'Q1 South', 'Q2 East', 'Q2 West'],
               'short': list('ABCD')}[variant]
    legend = ('Two net changes. A leading dash indicates a negative change.' if signed else
              'Four sales columns. Dashes indicate unavailable figures. All amounts are positive.')
    p.insert_text((10, 20), legend, fontsize=8)
    truth = []

    def put(x, y, s, font, size):
        left = x - fitz.get_text_length(s, fontname=font, fontsize=size)
        p.insert_text((left, y), s, fontsize=size, fontname=font)

    for i, (x, label) in enumerate(zip(xs, heading, strict=True)):
        if i % 2 or not signed:
            put(x, 48, label, 'hebo', 8)
    for r, pair in enumerate([('92561', '38328'), ('29385', '83418'),
                              ('95281', '24168'), ('55622', '33416')]):
        for i, amount in enumerate(pair):
            y = 80 + r * 30
            x = xs[2*i+1]
            if r in (0, 3):
                put(xs[2*i], y, '-', face, 13)
                sign = '-' if signed else ''
            else:
                sign = ''
            put(x, y, amount, face, 13)
            truth.append(dict(x=x, y=y, amount=sign+amount))
    data = doc.tobytes(no_new_id=True)
    doc.close()
    with pd.PdfDocument(data) as view:
        image = view[0].render(scale=2).to_pil()
        strip = image.crop((0, 120, image.width, image.height))
        digest = sha256(strip.tobytes()).hexdigest()
    return data, truth, digest


def main(folder, *readers):
    folder.mkdir(exist_ok=True, parents=True)
    for face, gap, variant in itertools.product(['helv', 'tiro'], [0, 40],
                                                ['words', 'quarter', 'short']):
        for signed in (False, True):
            key = f'{face}_{gap}_{variant}_{int(signed)}'
            data, truth, pixels = make(face, gap, variant, signed)
            path = folder/(key+'.pdf')
            if not path.exists():
                path.write_bytes(data)
            if path.read_bytes() != data:
                raise ValueError(key)
            if signed and pixels != first:
                raise ValueError('numeric rows differ')
            first = pixels
            for label, reader in zip(('before','after'), readers):
                report = json.loads((reader/(key+'.json')).read_bytes())
                metrics = run.score(truth, report)
                if metrics['extra']:
                    raise ValueError(key)
                print(label, key, sha256(data).hexdigest(), pixels,
                      *(s.get('value', '?') for s in metrics['slots']))


if __name__ == '__main__':
    main(*map(Path, sys.argv[1:]))
