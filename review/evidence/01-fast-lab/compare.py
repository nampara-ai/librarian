"""Measure projected dimensions for all odd IDs. No claims about record scores."""
from pathlib import Path
import fitz, json, argparse, pypdfium2 as pdfium
from repair import choose
from probe import truth

def run(folder):
    data=[]
    for f in sorted((folder/'pdfs').glob('*.pdf')):
        if not int(f.stem)%2:continue
        with fitz.open(f) as doc:
            p=doc[0]
            w=p.get_text('words')
            tables=p.find_tables().tables
            src=pdfium.PdfDocument(str(f))
            page=src[0]
            try:
                picks,drawn=choose(tables,w,page)
            finally:
                page.close()
                src.close()
            rec=dict(id=f.stem,native=[[t.row_count,t.col_count] for t in tables],
                     candidate=[[len(grid),len(grid[0])] for action,grid in picks],
                     actions=[act for act,grid in picks],rendered=drawn)
        rec['truth']=truth(folder/'ground-truth'/'markdown'/f.with_suffix('.md').name)
        data.append(rec)
    if len(data)!=100:raise ValueError("Expected 100 development pages.")
    return data

def show(data):
    for k in ['native','candidate']:
        print(k,'exact dimensions on positives',sum(bool(r['truth']) and sorted(r[k])==sorted(r['truth']) for r in data),
              'pages flagged without table reference',sum(bool(r[k]) and not r['truth'] for r in data))
    print('renders',sum(r['rendered'] for r in data))
    for r in data:
        if r['native']!=r['candidate']:print(r)
if __name__=='__main__':
    ap=argparse.ArgumentParser()
    ap.add_argument('dataset',type=Path)
    ap.add_argument('--out',type=Path,required=True)
    a=ap.parse_args()
    d=run(a.dataset)
    show(d)
    with a.out.open('x') as o:json.dump(d,o,indent=2)
