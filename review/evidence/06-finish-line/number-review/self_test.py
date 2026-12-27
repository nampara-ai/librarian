"""Integration fixture using fictitious transfer values and two intentional disagreements."""
import fitz, os, json, subprocess, sys, tempfile
from pathlib import Path
with tempfile.TemporaryDirectory() as temp:
    name=Path(temp)/'sample.pdf'
    with fitz.open() as d:
        p=d.new_page(width=345,height=290)
        pairs=[("Amount due", "-454.08","-464.08"),("Memo code","298761","298761"),("Credit","230.80","230.80"),("Invoice date","18/02/2025","18/03/2025"),("Transfer number","8899337","8899337")]
        for n,(label,v,hidden)in enumerate(pairs):
            p.insert_text((22,45+n*44),label,fontsize=13)
            p.insert_text((197,45+n*44),v,fontsize=13)
        pix=p.get_pixmap(matrix=fitz.Matrix(3,3),colorspace=fitz.csGRAY).tobytes('png')
    with fitz.open() as d:
        p=d.new_page(width=345,height=290)
        p.insert_image(p.rect,stream=pix)
        for n,(label,v,hidden)in enumerate(pairs):
            p.insert_text((22,45+n*44),label,fontsize=13,render_mode=3)
            p.insert_text((197,45+n*44),hidden,fontsize=13,render_mode=3)
        d.save(name)
    before=name.read_bytes()
    cmd=[sys.executable,str(Path(__file__).resolve().with_name('review.py')),str(name),*sys.argv[1:]]
    result=json.loads(subprocess.check_output(cmd))
    assert name.read_bytes()==before
    page=result['pages'][0]
    print(page['tokens'],page['flags'],[q['reason']for q in page['comparisons']])
    assert page['tokens']==5 and [q['review']for q in page['comparisons']]==[True,False,False,True,False]
    assert all('transcript'not in q and 'rendered_ocr'not in q for q in page['comparisons'])
