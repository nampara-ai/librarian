"""Run after prepare.py and natural.py. Check inputs via one independent layout reader."""
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

import fitz
from prepare import digest
from score import evaluate


GROUPS = {
    'original': {'exact': 96},
    'partial': {'exact': 29, 'wrong_number': 67},
    'full': {'wrong_number': 96},
    'natural': {'malformed': 4},
}


def extract(doc, group, dst):
    raw = (Path(group) / (doc['id'] + '.pdf')).read_bytes()
    if digest(raw) != doc['sha256']:
        raise ValueError('PDF changed')
    with fitz.open(stream=raw, filetype='pdf') as pdf:
        pages = []
        for n in sorted({t['page'] for t in doc['targets']}):
            p = pdf[n-1]
            words = [dict(text=t, bbox=dict(x=a, y=b, w=c-a, h=d-b))
                     for a,b,c,d,t,*_ in p.get_text('words')]
            pages.append(dict(number=n, width=p.rect.width, height=p.rect.height, words=words))
    (dst / (doc['id']+'.layout.json')).write_text(json.dumps(dict(pages=pages)))


class ReaderControl(unittest.TestCase):
    def test_visual_cells(self):
        sources = json.loads(Path(__file__).with_name('sources.json').read_bytes())
        self.assertEqual(sum('(' in t['amount'] for s in sources for t in s['targets']), 4)
        for group, target in GROUPS.items():
            with self.subTest(group=group), TemporaryDirectory(dir='.') as tmp:
                inventory = json.loads(Path(group + '.json').read_bytes())
                for i, doc in enumerate(inventory):
                    if group != 'natural':
                        self.assertEqual(sources[i]['targets'], doc['targets'])
                    extract(doc, group, Path(tmp))
                self.assertEqual(evaluate(inventory, Path(tmp))['totals'], target)


if __name__ == '__main__':
    unittest.main()
