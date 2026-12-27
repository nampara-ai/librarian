"""Focused synthetic checks for the optional number review utility."""
import unittest
from unittest import mock
import fitz
import review
import legacy

LABELS=[('r35t','rest'),('n35t','nest'),('b35t','best')]
def fixture(rows):
    doc=fitz.open()
    page=doc.new_page(width=320,height=80+26*len(rows))
    words=[]
    for i,(shadow,seen,*confidence) in enumerate(rows):
        baseline=34+26*i
        if shadow:
            page.insert_text((116,baseline),shadow,fontname='cour',fontsize=12,render_mode=3)
        if seen is not None:
            words.append(dict(bbox=dict(x=116,y=baseline-10,w=len(seen)*7.2,h=12),text=seen,origin='ocr',
                              confidence=confidence[0] if confidence else .99))
    return doc,dict(width=page.rect.width,height=page.rect.height,words=words)

class Checks(unittest.TestCase):
    def run_page(self, rows, **kwargs):
        doc,sampled=fixture(rows)
        with doc:return review.compare_page(doc[0],sampled,**kwargs)

    def test_corroborating_labels(self):
        a=self.run_page(LABELS)
        self.assertEqual((a['tokens'],a['raw_flags'],a['flags'],a['probable_labels']),(3,3,0,3))
        for row in a['comparisons']:
            self.assertEqual(row['reason'],'missing_print_digits')
            self.assertEqual(row['disposition'],'probable_label')
            self.assertNotIn('transcript',row)
            self.assertNotIn('rendered_ocr',row)
            self.assertGreaterEqual(row['supporting_other_spellings'],1)

    def test_duplicate_spellings_cannot_train_the_rule(self):
        a=self.run_page(LABELS[:2]*6)
        self.assertEqual(a['flags'],12)
        self.assertEqual(a['probable_labels'],0)

    def test_unwitnessed_glyph_keeps_warning(self):
        x=self.run_page(LABELS+[('z0n3','zone')])
        self.assertTrue(x['comparisons'][-1]['review'])
        self.assertEqual(x['flags'],1)

    def test_pure_digits_id_currency_and_dates_stay(self):
        pairs=[('1001','lool'),('01/01/21','January'),('-49.70','removed'),('DC-441','Deleted'),
               ('ab11','abii'),('0r1g','ORIG'),('AA01','AAoi'),('230.99',None),('01234','1234')]
        a=self.run_page(LABELS+pairs)
        self.assertEqual(a['flags'],len(pairs))
        self.assertTrue(all(row['review']for row in a['comparisons'][-len(pairs):]))

    def test_digit_or_sign_conflict_is_never_demoted(self):
        pairs=[('r35t','r3st'),('344.90','344,90'),('301.45','-301.45'),('12/10/2026','12/12/2026')]
        with mock.patch.object(review,'cropped_read',return_value='confirmed')as reread:
            result=self.run_page(LABELS+pairs,recheck='test')
            self.assertEqual(result['flags'],len(pairs))
            self.assertEqual([r['reason']for r in result['comparisons'][-4:]],
                ['different_digits','different_symbols','different_symbols','different_digits'])
            reread.assert_not_called()

    def test_low_confidence_label_keeps_warning(self):
        for score in (None,.32):
            a=self.run_page(LABELS+[('w35t','west',score)])
            self.assertTrue(a['comparisons'][-1]['review'])

    def test_exact_low_confidence_needs_positive_recheck(self):
        fields=[('111.24','111.24',.4)]
        self.assertEqual(self.run_page(fields)['flags'],1)
        for status in ('uncertain','unreadable','unavailable','conflict','confirmed'):
            with mock.patch.object(review,'cropped_read',return_value=status):
                result=self.run_page(fields,recheck='test')
                self.assertEqual(result['flags'],int(status!='confirmed'))
                self.assertEqual(result['raw_flags'],1)
                self.assertEqual(self.run_page(fields,strict=True,recheck='test')['flags'],1)

    def test_crop_budget_fails_closed(self):
        with mock.patch.object(review,'cropped_read',return_value='confirmed')as reread:
            x=self.run_page([('701','701',.43)]*9,recheck='test')
            self.assertEqual(reread.call_count,8)
            self.assertEqual(x['flags'],1)
            self.assertTrue(x['comparisons'][-1]['review'])
            self.assertEqual(x['comparisons'][-1]['crop_check'],'budget_exhausted')

    def test_single_label_and_blank_notice(self):
        self.assertTrue(self.run_page(LABELS[:1])['comparisons'][0]['review'])
        a=self.run_page([('',None)])
        self.assertEqual(a['tokens'],0)
        self.assertIn('no_detected_hidden_numeric_tokens',a['notices'])
        b=self.run_page([('238',None)])
        self.assertEqual(b['flags'],1)
        self.assertIn('no_print_ocr_words',b['notices'])

    def test_strict_preserves_all_original_decisions(self):
        fields=LABELS+[('02.97','2.97'),('3475','3475'),('800','800',.4),('44.53',None)]
        doc,layout=fixture(fields)
        with doc:
            before=legacy.compare_page(doc[0],layout)
            strict=review.compare_page(doc[0],layout,strict=True)
            after=review.compare_page(doc[0],layout)
        self.assertEqual(before['flags'],strict['flags'])
        self.assertEqual(before['flags'],after['raw_flags'])
        for a,b,c in zip(before['comparisons'],strict['comparisons'],after['comparisons'],strict=True):
            self.assertEqual(a['review'],b['review'])
            self.assertEqual(a['reason'],c['reason'])

    def test_unicode_digits_and_sign(self):
        self.assertEqual(review.digits('٢٠٢٣/０５/12'),'20230512')
        self.assertEqual(review.compact('−1 204.00'),'-1204.00')
        self.assertNotEqual(review.compact('(1204.00)'),review.compact('1204.00'))

if __name__=='__main__':unittest.main()
