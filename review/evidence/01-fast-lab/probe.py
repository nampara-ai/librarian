"""Probe on odd DP-Bench development pages only. Records counts, not TEDS."""
import argparse, json, time, statistics
from pathlib import Path
import fitz, pypdfium2 as pdfium
import numpy as np
from lxml import html
from vision import witness

def truth(path):
    tree=html.fragment_fromstring(path.read_text(encoding='utf8'),create_parent=True)
    tables=[]
    for t in tree.xpath('.//table'):
        rows=t.xpath('.//tr')
        tables.append([len(rows), max((sum(int(c.get("colspan",1)) for c in tr.xpath('./th|./td')) for tr in rows),default=0)])
    return tables

def probe(fn,repeat=3):
    f=pdfium.PdfDocument(str(fn))
    p=f[0]
    ts=[]
    try:
        for _ in range(repeat):
            start=time.perf_counter_ns()
            regions=witness(p)
            ts.append((time.perf_counter_ns()-start)/1e6)
    finally:
        p.close()
        f.close()
    with fitz.open(fn) as doc:
        page=doc[0]
        words=page.get_text('words')
        v=page.find_tables().tables
        return dict(id=fn.stem,words=len(words),ms=round(statistics.median(ts),3),
                    vector=[[t.row_count,t.col_count] for t in v],
                    raster=[r['shape'] for r in regions],regions=regions)

def summarize(results):
    positives=[r for r in results if r['truth']]
    negatives=[r for r in results if not r['truth']]
    print('pages',len(results),'with reference tables',len(positives),'other pages',len(negatives))
    for key in ('vector','raster'):
        print(key,'positive page hits',sum(bool(r[key]) for r in positives),
              'other pages flagged',sum(bool(r[key]) for r in negatives),
              'exact number of tables on positive pages',sum(len(r[key])==len(r['truth']) for r in positives),
              'matching sorted dimensions on positives',sum(sorted(r[key])==sorted(r['truth']) for r in positives))
    print('raster-only hits on positives',sum(bool(r['raster']) and not r['vector'] for r in positives))
    print('gray render + grid proposal, median and p95 of per-page medians (ms)', np.percentile([r['ms'] for r in results],[50,95]).round(2))
    for r in results:
        if r['truth'] or r['raster']:
            print(r['id'][-3:],r['words'],'words; gt',r['truth'],'vector',r['vector'],'raster',r['raster'])

if __name__=='__main__':
    ap=argparse.ArgumentParser()
    ap.add_argument('dataset',type=Path,help='opendataloader-bench checkout')
    ap.add_argument('--out',type=Path,required=True)
    args=ap.parse_args()
    dev=sorted(f for f in (args.dataset/'pdfs').glob('*.pdf') if int(f.stem)%2)
    if len(dev)!=100: raise SystemExit('Need the 100 odd-numbered PDFs')
    data=[]
    for f in dev:
        row=probe(f)
        row['truth']=truth(args.dataset/'ground-truth'/'markdown'/f.with_suffix('.md').name)
        data.append(row)
    with args.out.open('x') as out: json.dump(data,out,indent=2)
    summarize(data)
