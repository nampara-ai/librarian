"""Tiny synthetic spatial matching tests. No images or text from external files."""
from pathlib import Path
import tempfile, unittest, json, random
import fitz
import review

def generated(seed):
    rng=random.Random(seed)
    return str(rng.randint(100000,999999))

A,B,C,D=(generated(i)for i in range(4))

def fixture(shadow, printed, number=1):
    doc=fitz.open()
    p=doc.new_page(width=420,height=300)
    for row,col,text in shadow:
        p.insert_text((35+180*col,45+row*36),text,fontname='cour',fontsize=13,render_mode=3)
    records=[]
    for row,col,text in printed:
        records.append(dict(text=text,origin='ocr',confidence=.97,
             bbox=dict(x=35+180*col,y=34+row*36,w=7.8*len(text),h=13)))
    data=dict(number=number,width=420,height=300,words=records)
    return doc,data

class Omissions(unittest.TestCase):
    def run_page(self,shadow,printed,**kw):
        doc,data=fixture(shadow,printed)
        with doc:return review.compare_page(doc[0],data,check_omissions=True,**kw)

    def test_missing_in_middle(self):
        page=self.run_page([(0,0,A),(2,0,C)],[(0,0,A),(1,0,B),(2,0,C)])
        self.assertEqual((page['forward_flags'],page['omission_flags'],page['flags']),(0,1,1))
        self.assertEqual(page['coverage']['status'],'limited')
        self.assertIn('unmatched_print_numeric_tokens',page['notices'])
        self.assertEqual(page['omissions'][0]['bounds_pt'][1],70)
        self.assertNotIn(B,json.dumps(page))

    def test_repeated_values_match_by_position(self):
        page=self.run_page([(0,0,A),(1,1,A)],[(1,1,A),(0,0,A),(1,0,A),(0,1,A)])
        self.assertEqual(page['omission_flags'],2)
        self.assertEqual(page['coverage']['overlapping_print_candidates'],2)

    def test_wrong_value_is_one_forward_alert(self):
        page=self.run_page([(0,0,A)],[(0,0,B)])
        self.assertEqual((page['flags'],page['omission_flags']),(1,0))
        self.assertEqual(page['comparisons'][0]['reason'],'different_digits')

    def test_unreadable_print(self):
        page=self.run_page([(1,0,D)],[])
        self.assertEqual(page['flags'],1)
        self.assertEqual(page['coverage']['status'],'unavailable')
        self.assertIn('no_print_ocr_words',page['notices'])

    def test_no_hidden_transcript(self):
        page=self.run_page([],[(0,0,A),(1,1,B)])
        self.assertEqual(page['coverage']['status'],'unavailable')
        self.assertEqual(page['omission_flags'],2)
        self.assertIn('no_detected_hidden_numeric_tokens',page['notices'])

    def test_explicit_show_values(self):
        page=self.run_page([],[(1,1,B)],show=True)
        self.assertEqual(page['omissions'][0]['rendered_ocr'],B)

    def test_no_data(self):
        page=self.run_page([],[])
        self.assertEqual(page['flags'],0)
        self.assertEqual(page['coverage']['status'],'unavailable')

    def test_mixed_identifier_outside_detector(self):
        page=self.run_page([(0,0,A)],[(0,0,A),(1,0,'ABCD'+A[0])])
        self.assertEqual(page['coverage']['mixed_print_tokens_outside_detector'],1)
        self.assertEqual(page['coverage']['status'],'limited')

    def test_missing_ordinal_and_mismatched_page(self):
        d,x=fixture([(0,0,A)],[(0,0,A)],number=2)
        with d:
            with self.assertRaises(ValueError):review.compare_page(d[0],x)
            del x['number']
            self.assertIn('page_index_missing',review.compare_page(d[0],x)['notices'])

    def test_ambiguous_shared_box(self):
        page=self.run_page([(0,0,A),(0,0,B)],[(0,0,A)])
        self.assertEqual(page['coverage']['shared_print_candidates'],1)
        self.assertIn('shared_print_numeric_tokens',page['notices'])

    def test_missing_confidence(self):
        d,x=fixture([(0,0,A)],[(0,0,A)])
        del x['words'][0]['confidence']
        with d:page=review.compare_page(d[0],x,check_omissions=True)
        self.assertIn('incomplete_ocr_confidence',page['notices'])

    def test_document_counts_and_default(self):
        d,x=fixture([(0,0,A)],[(0,0,D),(1,0,B)])
        with tempfile.TemporaryDirectory()as tmp:
            path=Path(tmp)/'generated.pdf'
            with d:d.save(path)
            old=review.compare(path,{'pages':[x]})
            full=review.compare(path,{'pages':[x]},check_omissions=True)
            self.assertEqual((old['flags'],full['flags']),(1,2))
            self.assertEqual(full['omission_flags'],1)
            self.assertIn('printed_omissions_not_checked',old['limitations'])
            self.assertNotIn('printed_omissions_not_checked',full['limitations'])
            self.assertEqual(old['pages'][0]['comparisons'],full['pages'][0]['comparisons'])

if __name__=='__main__':unittest.main()
