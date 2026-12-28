"""Test the frozen evaluator with external text extraction and manufactured flags."""
from collections import Counter
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

import fitz

from score import evaluate, read, report


def wrong_only(d):
    flags = []
    for cell in d['cells']:
        for i,(orig,v) in enumerate(zip(cell['metadata'],cell['value'])):
            if orig!=v:
                flags.append(dict(page=1, x=sum(cell['edges'][i:i+2])/2,
                                  y=sum(cell['box'][1::2])/2, original=orig, proposed=v))
    return flags


class Trial(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.docs = read(Path('corpus'))

    def test_rendered_references_and_controls(self):
        with TemporaryDirectory(dir='.') as tmp:
            root = Path(tmp)
            for d in self.docs:
                with fitz.open(Path('corpus/pdfs')/(d['id']+'.pdf')) as f:
                    words = [dict(text=s, bbox=dict(x=l,y=t,w=r-l,h=b-t))
                             for l,t,r,b,s,*_ in f[0].get_text('words')]
                layout = dict(pages=[dict(width=540,height=720,number=1,words=words)])
                (root/(d['id']+'.layout.json')).write_text(json.dumps(layout))
                (root/(d['id']+'.audit.json')).write_text(json.dumps(wrong_only(d)))
            row = report(Path('corpus'),root,root,root)['counts']['all']
            self.assertEqual(row['before_metadata_match'],240)
            self.assertEqual(row['before_exact'],107)
            self.assertEqual(row['wrong_digits'],564)
            self.assertEqual(row['sound_digits'],740)
            self.assertEqual(row['hits'],564)
            self.assertEqual(row['correct_repairs'],564)
            self.assertEqual(row['damage'],0)
            self.assertEqual(row['metadata_plus_proposals_exact'],240)
            self.assertEqual(row['after_exact'],107)
            next(root.glob('*.audit.json')).unlink()
            with self.assertRaises(ValueError):
                report(Path('corpus'),root,root)

    def test_duplicates_missing_and_source_mismatch(self):
        d = self.docs[1]
        seen = [c['metadata'] for c in d['cells']]
        a,b = wrong_only(d)[:2]
        row = evaluate(d,seen,[a,a,dict(b,original=b['proposed']),dict(a,x=0)])
        self.assertEqual((row['hits'],row['duplicate_flags'],row['outside_digit']), (2,1,1))
        self.assertEqual(row['source_mismatch'],1)
        self.assertEqual(row['correct_repairs'],0)
        self.assertEqual(row['missed'],row['wrong_digits']-2)

    def test_false_flag_and_damage(self):
        d = self.docs[0]
        seen = [c['metadata'] for c in d['cells']]
        a = wrong_only(self.docs[1])[0]
        b = dict(a,original=a['proposed'],proposed=a['original'])
        row = evaluate(d,seen,[b])
        self.assertEqual(row['false_flags'],1)
        self.assertEqual(row['damage'],1)
        self.assertEqual(row['metadata_plus_proposals_exact'],len(seen)-1)


if __name__=='__main__':
    unittest.main()
