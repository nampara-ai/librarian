"""Check the frozen reference, all extracted character centers and every source PDF."""
from collections import Counter
from hashlib import sha256
import json
from pathlib import Path
import subprocess
import sys

import fitz

LOCK = 'c72e9741542fe07be252efa2a44b496bda0c4318cbd0a869802ec1de453b72a9'
PROOF = 'ab10fdf7e3aca61c7293d6ee101ff09e9ca367465612faa57f9666f67481d417'


def digest(data):
    return sha256(data).hexdigest()


def inside(target, char):
    x0, y0, x1, y1 = target['rect']
    a, b, c, d = char['bbox']
    return x0 <= (a+c)/2 < x1 and y0 <= (b+d)/2 < y1


def verify(root):
    labels, evidence = [(root/file).read_bytes() for file in ('truth.json', 'proof.json')]
    assert digest(labels) == LOCK and digest(evidence) == PROOF
    docs = json.loads(labels)
    designs = json.loads(evidence)['designs']
    assert len(designs) == 5 and len(docs) == 35
    assert {d['id'] for d in docs} == {p.stem for p in (root/'pdfs').glob('*.pdf')}
    by_id = {d['id']: d for d in docs}
    assert len(by_id) == 35
    changed, total = Counter(), Counter()
    for name, descriptor in designs.items():
        files = descriptor['files']
        assert len(files)==7
        control = by_id[files['clean']['id']]['targets']
        assert len(control)==20
        for mode, item in files.items():
            doc = by_id[item['id']]
            assert (doc['design'], doc['mode']) == (name, mode)
            path = root/'pdfs'/(doc['id']+'.pdf')
            assert digest(path.read_bytes()) == item['sha256']
            with fitz.open(path) as pdf:
                page, = pdf
                assert digest(pdf.xref_stream(page.get_contents()[0])) == descriptor['content']
                assert digest(page.get_pixmap(dpi=144, colorspace=fitz.csGRAY).samples) == descriptor['images']['fitz_gray']
                chars = [c for block in page.get_text('rawdict',flags=fitz.TEXT_INHIBIT_SPACES)['blocks']
                         for line in block.get('lines', []) for span in line['spans'] for c in span['chars']]
                for raw, ref, face in zip(doc['targets'], control, descriptor['weight'], strict=True):
                    assert (raw['amount'], raw['rect']) == (ref['amount'], ref['rect'])
                    expected = ''.join(item['maps'][face].get(x,x) for x in raw['amount'])
                    text = ''.join(c['c'] for c in chars if inside(raw,c))
                    assert text == expected, (name,mode,raw['amount'],repr(text),repr(expected))
                    assert text.replace(' ','')==raw['metadata']
                    assert raw['amount'].isascii() and text.isascii()
                    total[mode] += 1
                    changed[mode] += raw['amount'] != raw['metadata']
            pgm = subprocess.check_output(['pdftoppm','-singlefile','-gray','-r','144',path])
            assert digest(pgm) == descriptor['images']['poppler_pgm']
    assert set(total.values()) == {100} and sum(changed.values()) == 544
    print(json.dumps(dict(placements=total, changed=changed), sort_keys=True))


if __name__ == '__main__':
    if not __debug__:
        raise ValueError('Enable assertions')
    verify(Path(sys.argv[1] if len(sys.argv)>1 else '.'))
