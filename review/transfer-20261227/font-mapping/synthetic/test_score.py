"""Scorer checks with fabricated coordinates and independent reading of controls."""
from pathlib import Path
import json
import tempfile
import unittest

import fitz
import score


class PilotTests(unittest.TestCase):
    def test_numeric_grammar(self):
        for label in ['($1,234.56)', '−1234.56', '-$1,234.56']:
            self.assertEqual(score.cents(label), -123456)
        self.assertEqual(score.cents('+$42.1'), 4210)
        self.assertEqual(score.cents('$0'), 0)
        for label in ['abc42', '42?', '42..00', '1,23.45', '−(34.23)', '(+42.77)',
                      '$(42)', '1.230', '1.00-2.00', '�42.11']:
            self.assertIsNone(score.cents(label), label)

    def test_positions(self):
        cell = dict(printed='−13.50', cents=-1350, box=[30,40,120,55])
        expected = [(61,48,'13'),(35,48,'−'),(80,48,'.50')]
        self.assertEqual(score.classify(expected,cell), ('correct',True))
        self.assertEqual(score.classify(expected[::2],cell)[0], 'wrong_sign')
        self.assertEqual(score.classify([(100,48,'−13.51')],cell)[0], 'wrong_amount')
        self.assertEqual(score.classify([(121,48,'−13.50')],cell)[0], 'empty')
        self.assertEqual(score.classify(None,cell)[0], 'missing_file')
        self.assertEqual(score.classify(expected + expected,cell)[0], 'unreadable')
        self.assertEqual(score.compare(expected,[],[cell])['worsened'], 1)
        self.assertEqual(score.compare(None,expected,[cell])['corrected'], 1)

    def test_controls(self):
        corpus = Path('corpus')
        inventory = json.loads((corpus/'truth.json').read_bytes())
        with tempfile.TemporaryDirectory(dir=Path.cwd()) as tmp:
            prior = Path(tmp)
            clean = prior/'clean'
            clean.mkdir()
            for token, spec in inventory.items():
                if spec['mapping'] != 'correct':
                    continue
                with fitz.open(corpus/'pdfs'/(token+'.pdf')) as pdf:
                    words = [
                        dict(text=s, bbox=dict(x=x0,y=y0,w=x1-x0,h=y1-y0))
                        for x0,y0,x1,y1,s,*_ in pdf[0].get_text('words')
                    ]
                page = dict(width=636, height=420, words=words)
                (clean/(token+'.layout.json')).write_text(json.dumps(dict(pages=[page])))
            row = score.report(corpus, prior, clean)['all']
            self.assertEqual(row['corrected'], 18*24)
            self.assertEqual(row['after_whole_page'], 18)
            self.assertEqual(row['remaining'], 60*24)
            self.assertEqual(row['before_missing_file'], 78*24)


if __name__ == '__main__':
    unittest.main()
