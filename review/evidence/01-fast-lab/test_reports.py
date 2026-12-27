import contextlib,io,json,hashlib,tempfile,unittest
from pathlib import Path
import fitz
from ablate import summarize,ARMS,GROUPS

class MatchedReports(unittest.TestCase):
    def test_matched_and_missing(self):
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp)
            stem=next(f'a{i}' for i in range(10) if int(hashlib.sha256(f'a{i}'.encode()).hexdigest(),16)%2)
            for arm,value in zip(ARMS,[.2,.4,.6,.9]):
                for group,metrics in GROUPS.items():
                    run=root/arm/group
                    src=run/'cases'/'docs'/'src'
                    src.mkdir(parents=True)
                    doc=fitz.open()
                    page=doc.new_page()
                    page.insert_text((80,90),'Item 1')
                    doc.save(src/(stem+'.pdf'))
                    doc.close()
                    (run/'cases'/(group+'.jsonl')).write_text(json.dumps({'pdf':'docs/src/'+stem+'.pdf'}))
                    (run/'md').mkdir()
                    (run/'md'/(stem+'.md')).write_text('Item 1')
                    (run/'results').mkdir()
                    record={'example_id':'src/'+stem,'success':True,'metrics':[{'metric_name':m,'value':value} for m in metrics]}
                    (run/'results'/'_evaluation_report.json').write_text(json.dumps({'per_example_results':[record]}))
            with contextlib.redirect_stdout(io.StringIO()):
                result=summarize(root)
                self.assertAlmostEqual(result['table']['sparse']['grits_con']['ocr_minus_fast'],.2)
                self.assertEqual(result['text_formatting']['zero']['normalized_text_styling']['n'],0)
                self.assertAlmostEqual(result['text_formatting']['all']['normalized_title_accuracy']['interaction'],.1)
                (root/'fast'/'table'/'md'/(stem+'.md')).unlink()
                with self.assertRaisesRegex(ValueError,'Missing Markdown'):summarize(root)
