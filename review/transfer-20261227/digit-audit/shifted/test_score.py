"""Independent text layer and manufactured proposals. No reader output required."""
from pathlib import Path
import json
from tempfile import TemporaryDirectory
import unittest
import fitz
from score import read, report, evaluate


def flag(cell, j, proposed):
    return dict(page=1, x=sum(cell['edges'][j:j+2])/2, y=sum(cell['box'][1::2])/2,
                original=cell['metadata'][j], proposed=proposed)


class Check(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.docs = read(Path('corpus'))

    def test_perfect_proposals(self):
        with TemporaryDirectory(dir='.') as tmp:
            tmp = Path(tmp)
            for d in self.docs:
                flags = [flag(c,j,x) for c in d['cells'] for j,x in enumerate(c['value'])
                         if x.isdigit() and c['metadata'][j]!=x]
                (tmp/(d['id']+'.audit.json')).write_text(json.dumps(flags))
                with fitz.open(Path('corpus/pdfs')/(d['id']+'.pdf')) as f:
                    words = [dict(text=s,bbox=dict(x=l,y=t,w=r-l,h=b-t))
                             for l,t,r,b,s,*_ in f[0].get_text('words')]
                layout = dict(pages=[dict(number=1,width=540,height=720,words=words)])
                (tmp/(d['id']+'.layout.json')).write_text(json.dumps(layout))
            row = report(Path('corpus'), tmp, tmp)['counts']['all']
            self.assertEqual(row['amount_before_matches_metadata'],290)
            self.assertEqual(row['amount_before_exact'],87)
            self.assertEqual(row['correct_repairs'],1229)
            self.assertEqual(row['amount_metadata_plus_proposals_exact'],290)
            self.assertEqual(row['altered_label_damage'],0)
            self.assertEqual(row['amount_corrupted_recoverable'],203)
            self.assertEqual(row['amount_with_altered_digit_flag'],203)
            self.assertEqual(row['alpha_correct_repairs'],182)
            self.assertEqual(row['punct_correct_repairs'],1047)

    def test_symbol_and_wrong_digit(self):
        d = self.docs[1]
        cell = d['cells'][1]
        digit = cell['value'][1]
        a = flag(cell,0,'0')
        b = flag(cell,1,str((int(digit)+1)%10))
        before = [c['metadata'] for c in d['cells']]
        s = evaluate(d,[a,b],before)
        self.assertEqual(s['sound_symbol_damage'],1)
        self.assertEqual(s['wrong_repairs'],1)
        self.assertEqual(s['punct_digit_flagged'],1)
        self.assertEqual(s['punct_wrong_repairs'],1)
        t = evaluate(d,[dict(b, original='x', proposed=digit)],before)
        self.assertEqual(t['source_mismatch'],1)
        self.assertEqual(t['correct_repairs'],0)

    def test_false_positives(self):
        d = self.docs[4]
        a = flag(d['cells'][0],0,'8')
        b = flag(d['cells'][0],1,'5')
        row = evaluate(d,[a,a,b,dict(a,x=0)],['']*len(d['cells']))
        self.assertEqual(row['altered_label_damage'],1)
        self.assertEqual(row['altered_label_flagged'],2)
        self.assertEqual(row['duplicate_flags'],1)
        self.assertEqual(row['outside'],1)


if __name__=='__main__':
    unittest.main()
