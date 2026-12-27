"""Three synthetic CLI smoke cases. Run on one isolated CPU against the specified build."""
from pathlib import Path
from tempfile import TemporaryDirectory
import argparse, hashlib, json, os, resource, subprocess, sys, time
import fitz

root=Path(__file__).resolve().parent
def sha(p):
    with Path(p).open('rb') as f:return hashlib.file_digest(f,'sha256').hexdigest()

def form(file):
    with fitz.open() as doc:
        p=doc.new_page(width=345,height=290)
        rows=[("Amount due", "-454.08","-464.08"),("Memo code","298761","298761"),
              ("Credit","230.80","230.80"),("Invoice date","18/02/2025","18/03/2025"),
              ("Transfer number","8899337","8899337")]
        for n,(label,v,h) in enumerate(rows):
            p.insert_text((22,45+n*44),label,fontsize=13)
            p.insert_text((197,45+n*44),v,fontsize=13)
        pix=p.get_pixmap(matrix=fitz.Matrix(3,3),colorspace=fitz.csGRAY).tobytes("png")
    with fitz.open() as d:
        p=d.new_page(width=345,height=290)
        p.insert_image(p.rect,stream=pix)
        for n,(label,v,h) in enumerate(rows):
            p.insert_text((22,45+n*44),label,fontsize=13,render_mode=3)
            p.insert_text((197,45+n*44),h,fontsize=13,render_mode=3)
        d.save(file,no_new_id=True)

def main():
    ap=argparse.ArgumentParser(description=__doc__)
    ap.add_argument('--binary',type=Path,required=True)
    ap.add_argument('--library',type=Path,required=True)
    ap.add_argument('--pdfium',type=Path,default=os.environ.get('PDFIUM'))
    ap.add_argument('--review',type=Path,default=root/'kit/review.py')
    ap.add_argument('--output',type=Path,required=True)
    args=ap.parse_args()
    assert not args.output.exists()
    assert len(os.sched_getaffinity(0))==1
    report=dict(program=sha(__file__),binary=sha(args.binary),review=sha(args.review),
                pdfium=sha(args.pdfium),affinity=sorted(os.sched_getaffinity(0)),cases={})
    with TemporaryDirectory()as t:
        work=Path(t)
        form(work/'form.pdf')
        with fitz.open() as doc:
            doc.new_page(width=250,height=175)
            doc.save(work/'blank.pdf',no_new_id=True)
        (work/'invalid.pdf').write_bytes(b"Fictional document. File extension is incorrect.\n")
        for name in ('form','blank','invalid'):
            doc=work/(name+'.pdf');before=sha(doc)
            cmd=[sys.executable,'-B',args.review.resolve(),doc,'--binary',args.binary.resolve(),
                 '--library',args.library.resolve(),'--pdfium',args.pdfium.resolve()]
            if name=='form':cmd.append('--recheck')
            a=time.perf_counter()
            x=subprocess.run(cmd,env=dict(os.environ,OPENBLAS_NUM_THREADS='1',MKL_NUM_THREADS='1',
                OMP_NUM_THREADS='1',OMP_THREAD_LIMIT='1'),stdout=subprocess.PIPE,stderr=subprocess.PIPE,timeout=45)
            elapsed=time.perf_counter()-a
            r=dict(elapsed_s=elapsed,returncode=x.returncode,input_preserved=before==sha(doc),input_sha256=before)
            assert r['input_preserved']
            if name=='invalid':
                r.update(empty_stdout=not x.stdout,traceback=b'Traceback' in x.stderr)
                r['expected']=x.returncode>0 and not x.stdout
            elif x.returncode:
                r.update(expected=False,empty_stdout=not x.stdout)
            else:
                res=json.loads(x.stdout)
                assert res['review_sha256']==report['review'] and res['engine_sha256']==report['binary'] and res['input_sha256']==before
                assert len(res['pages'])==1
                page=res['pages'][0]
                flags=[y['review']for y in page['comparisons']]
                assert all('transcript'not in y and 'rendered_ocr'not in y for y in page['comparisons'])
                r.update(tokens=page['tokens'],flags=page['flags'],raw_flags=page['raw_flags'],
                    notices=page['notices'],reasons=[y['reason']for y in page['comparisons']],redacted=True)
                r['expected']=(flags==[True,False,False,True,False] if name=='form' else
                               not flags and 'no_detected_hidden_numeric_tokens'in page['notices'])
            report['cases'][name]=r
            print(name,r,flush=True)
    report['largest_child_max_rss_kib']=resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss
    report['all_expected']=all(x['expected']for x in report['cases'].values())
    assert sha(args.binary)==report['binary'] and sha(args.review)==report['review']
    with args.output.open('x')as f:json.dump(report,f,indent=2)
    if not report['all_expected']:raise SystemExit(1)

if __name__=='__main__':main()
