"""Small independent end-to-end diagnostic. ReportLab writes original PDFs with native text layers."""
import argparse, hashlib, json, os, resource, subprocess, sys, tempfile, time
from collections import Counter
from pathlib import Path

HERE = Path(__file__).resolve().parent
# Each row specifies a visible and a hidden amount, date and punctuation variant.
FORMS = [
    ("Rental deposit", "1,250.00", "125.00", "12/08/2026", "12/03/2026", "795.80", "795,80"),
    ("Travel expense", "873.06", "873.96", "2024-07-12", "2024-07-17", "1,340.95", "1340.95"),
    ("Parts order", "2.740,50", "2.741,50", "18.03.2025", "18.08.2025", "-423.65", "423.65"),
    ("Labour costs", "5,618.90", "5,681.90", "23-01-2026", "23-01-2025", "21/06/2026", "21-06-2026"),
    ("Inventory transfer", "449.78", "449.18", "2026/11/09", "2026/11/19", "(104.20)", "104.20"),
    ("Freight charges", "9876.54", "987.54", "07.09.2024", "07.09.2021", "390.05", "39005"),
]
NAMES = ["amount","date","punctuation","control","control","control"]
BASE = [72,105,138,171,204,237]


def sha(p):
    with Path(p).open("rb") as f:
        return hashlib.file_digest(f,"sha256").hexdigest()


def create(i,dirty,dst):
    from reportlab.pdfgen import canvas
    from reportlab.lib.colors import HexColor
    import fitz
    title,x,y,date,date_bad,punct,punct_bad = FORMS[i]
    assert ''.join(c for c in punct if c.isdigit()) == ''.join(c for c in punct_bad if c.isdigit())
    visible = [x,date,punct,str(7310058+i*1589),f"{46+i}.{20+i:02}","10/07/2027"]
    shadow = [y,date_bad,punct_bad,*visible[3:]] if dirty else visible[:]
    font = ("Helvetica","Times-Roman","Courier")[i%3]
    size = [13,12,12,11.5,13,11][i]
    c = canvas.Canvas(str(dst), pagesize=(358,274), invariant=1, pageCompression=1)
    c.setTitle("Business record")
    c.setFont("Helvetica-Bold",14)
    c.drawString(20,241,title)
    c.setStrokeGray(.45)
    c.line(20,231,338,231)
    for n,(name,printed,second) in enumerate(zip(
            ["Subtotal","Posting date","Prior entry","Batch number","Service fee","Expiry"],visible,shadow)):
        ypos = 274-BASE[n]
        if (i+n)%3==0:
            c.setFillColor(HexColor("#f1f3f6"))
            c.rect(17,ypos-5,323,23,fill=1,stroke=0)
        c.setFillGray(.12)
        c.setFont("Helvetica",11)
        c.drawString(21,ypos,name)
        xpos = 177 if i%2==0 else 330-c.stringWidth(printed,font,size)
        c.setFont(font,size)
        c.drawString(xpos,ypos,printed)
        c.saveState()
        invisible = c.beginText(xpos,ypos)
        invisible.setFont(font,size)
        invisible.setTextRenderMode(3)
        invisible.textOut(second)
        c.drawText(invisible)
        c.restoreState()
    c.showPage()
    c.save()
    with fitz.open(dst) as doc:
        p=doc[0]
        assert len([s for s in p.get_texttrace() if s["type"]==3])==len(shadow)
        return hashlib.sha256(p.get_pixmap(matrix=fitz.Matrix(2,2)).samples).hexdigest()


def cpu():
    return sum(sum(resource.getrusage(k)[:2]) for k in (resource.RUSAGE_SELF,resource.RUSAGE_CHILDREN))


def main():
    import reportlab
    ap=argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--binary",type=Path,required=True)
    ap.add_argument("--library",type=Path,required=True)
    ap.add_argument("--pdfium",type=Path,default=os.environ.get("PDFIUM"))
    ap.add_argument("--output",type=Path,default=HERE/"paired_report.json")
    args=ap.parse_args()
    assert not args.output.exists()
    review=HERE/"review.py"
    assert sha(review)=="fc1cef7d04f047452c8b9c9af9e21c651295e40bd879c878e505d21156e2b6de"
    budget=cpu(); start=time.monotonic()
    outputs={};files={}
    with tempfile.TemporaryDirectory(prefix="review-forms-") as td:
        for i in range(len(FORMS)):
            pixels=set()
            for dirty in (False,True):
                k=f"{i}-{int(dirty)}"
                path=Path(td)/(k+".pdf")
                pixels.add(create(i,dirty,path))
                before=sha(path)
                cmd=[sys.executable,review,path,"--binary",args.binary.resolve(),
                     "--library",args.library.resolve(),"--pdfium",args.pdfium.resolve(),"--recheck"]
                if cpu()-budget>132:
                    raise RuntimeError("suspending before CPU budget")
                data=json.loads(subprocess.check_output(cmd))
                assert data['input_sha256']==sha(path)==before and len(data['pages'])==1
                assert data['engine_sha256']==sha(args.binary)
                assert all("transcript"not in r and "rendered_ocr"not in r for r in data["pages"][0]["comparisons"])
                outputs[k]=data["pages"][0];files[k]=before
            assert len(pixels)==1
            print("processed pairs",i+1,"cpu",round(cpu()-budget,2),flush=True)
    report=dict(script=sha(__file__),review=sha(review),binary=sha(args.binary),pdfium=sha(args.pdfium),
                ReportLab=reportlab.Version,inputs=files,pairs=len(FORMS),affinity=sorted(os.sched_getaffinity(0)),
                duration_sec=time.monotonic()-start,cpu_sec=cpu()-budget,
                predictions=hashlib.sha256(json.dumps(outputs,sort_keys=True).encode()).hexdigest(),groups={})
    for v,g in enumerate(["clean","conflicting"]):
        counts=Counter({k:0 for k in ["pages","pages_flagged","fields","fields_detected","missed_fields","extra_alerts",
                                       "changed","changed_flagged","unchanged","unchanged_flagged","all_changed_flagged_pages","notices"]})
        reasons=Counter();by_kind={k:Counter()for k in NAMES}
        for i in range(len(FORMS)):
            page=outputs[f"{i}-{v}"]
            counts.update(pages=1,pages_flagged=int(page["flags"]>0),notices=len(page['notices']))
            rows=page['comparisons'][:]
            reasons.update(r["reason"] for r in rows if r["review"])
            ok=True
            for j,baseline in enumerate(BASE):
                changed=(v==1 and j<3)
                target="changed"if changed else "unchanged"
                counts["fields"]+=1;counts[target]+=1
                match=next((t for t,r in enumerate(rows)if abs(r["bounds_pt"][3]-baseline)<10),None)
                if match is not None:
                    counts["fields_detected"]+=1
                    rec=rows.pop(match)
                    by_kind[NAMES[j]][rec["reason"]]+=1
                    counts[target+"_flagged"]+=int(rec["review"])
                    ok &= not changed or rec["review"]
                else:
                    counts["missed_fields"]+=1
                    ok &= not changed
                    by_kind[NAMES[j]]["missed"]+=1
            counts["extra_alerts"]+=sum(r["review"]for r in rows)
            counts["all_changed_flagged_pages"]+=int(ok and v==1)
        report["groups"][g]=dict(**counts,reasons=reasons,by_field=by_kind)
    with args.output.open("x")as fh:
        json.dump(report,fh,indent=2)
    print(json.dumps(report["groups"]))
if __name__=="__main__":
    main()
