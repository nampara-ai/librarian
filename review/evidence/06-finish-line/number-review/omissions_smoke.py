"""A generated image-backed PDF with one omitted amount and one changed reference."""
import argparse, json, os, random, subprocess, sys, tempfile
from pathlib import Path
import fitz
import review

def exercise(path):
    rand=random.Random(78226)
    vals=[str(rand.randint(110000,980000))for _ in range(6)]
    vals[2]=vals[0]
    wrong=vals[4][:-1]+str((int(vals[4][-1])+2)%10)
    with fitz.open()as d:
        p=d.new_page(width=365,height=300)
        for i,v in enumerate(vals):
            p.insert_text((28,42+42*i),"Ledger entry",fontsize=14)
            p.insert_text((218,42+42*i),v,fontsize=14)
        pix=p.get_pixmap(matrix=fitz.Matrix(3,3),colorspace=fitz.csGRAY).tobytes('png')
    with fitz.open()as d:
        p=d.new_page(width=365,height=300)
        p.insert_image(p.rect,stream=pix)
        for i,v in enumerate(vals):
            p.insert_text((28,42+42*i),"Ledger entry",fontsize=14,render_mode=3)
            if i!=2:p.insert_text((218,42+42*i),wrong if i==4 else v,fontsize=14,render_mode=3)
        d.save(path,no_new_id=True)
    return vals+[wrong]

def main():
    ap=argparse.ArgumentParser(description=__doc__)
    ap.add_argument('--binary',type=Path,required=True)
    ap.add_argument('--library',type=Path,required=True)
    ap.add_argument('--pdfium',type=Path,default=os.environ.get('PDFIUM'))
    ap.add_argument('--output',type=Path,required=True)
    args=ap.parse_args()
    with tempfile.TemporaryDirectory()as temp:
        pdf=Path(temp)/'synthetic.pdf'
        sensitive=exercise(pdf)
        before=review.sha(pdf)
        cmd=[sys.executable,'-B',Path(review.__file__).resolve(),pdf,
            '--binary',args.binary.resolve(),'--library',args.library.resolve(),
            '--pdfium',args.pdfium.resolve(),'--check-omissions']
        p=subprocess.run(cmd,stdout=subprocess.PIPE,timeout=60,check=True)
        result=json.loads(p.stdout)
        assert len(result['pages'])==1
        page=result['pages'][0]
        assert result['input_sha256']==review.sha(pdf)==before
        assert result['engine_sha256']==review.sha(args.binary)
        assert result['review_sha256']==review.sha(review.__file__)
        rows=page['comparisons']+page['omissions']
        assert all('transcript'not in r and 'rendered_ocr'not in r for r in rows)
        assert not any(v in json.dumps(rows)for v in sensitive)
        correct_row=any(abs(r['bounds_pt'][3]-126)<10 for r in page['omissions'])
        changed=any(abs(r['bounds_pt'][3]-210)<10 and r['review']for r in page['comparisons'])
        summary=dict(script=review.sha(__file__),review=result['review_sha256'],binary=result['engine_sha256'],
            pdfium=review.sha(args.pdfium),input_preserved=True,values_redacted=True,omission_located=correct_row,
            mismatch_located=changed,flags=result['flags'],forward_flags=result['forward_flags'],
            omission_flags=result['omission_flags'],coverage=page['coverage'])
        with args.output.open('x')as f:json.dump(summary,f,indent=2)
        print(page['coverage'],correct_row,changed,result['flags'])
        assert correct_row and changed and result['flags']==2
if __name__=='__main__':main()
