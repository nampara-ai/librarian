"""Diagnostic only. Hide one extracted candidate at a time from the comparator."""
from pathlib import Path
from unittest.mock import patch
from collections import Counter
import argparse, json, fitz
import review
HERE=Path(__file__).resolve().parent
def read(p):return json.loads(p.read_bytes())

def adjacent(a,b):
    x=min(a[2],b[2])-max(a[0],b[0])
    y=min(a[3],b[3])-max(a[1],b[1])
    return x>0 and y>0

def run(path):
    m=read(path/'manifest.json')['cases']
    prints={v['image']:k for k,v in m.items()if v['layer']=='absent'}
    stats=Counter({k:0 for k in ['clean_sheets','existing_alerts','masked_runs','detected','no_alert','off_target_alerts',
                                  'masked_runs_with_extra_fragments','new_alerts']})
    for k,meta in sorted(m.items()):
        if meta['layer']!='clean':continue
        source=path/'inputs'/(k+'.pdf')
        assert review.sha(source)==meta['input']
        layout=read(path/'candidate/md'/(prints[meta['image']]+'.layout.json'))['pages'][0]
        with fitz.open(source)as doc:
            page=doc[0]
            candidates,notices=review.hidden(page)
            assert len(candidates)==12
            original=review.compare_page(page,layout,check_omissions=True)
            stats['clean_sheets']+=1
            stats['existing_alerts']+=original['omission_flags']
            for i,(_,box,_)in enumerate(candidates):
                reduced=candidates[:i]+candidates[i+1:]
                with patch.object(review,'hidden',return_value=(reduced,list(notices))):
                    result=review.compare_page(page,layout,check_omissions=True)
                flags=[r for r in result['omissions']if r not in original['omissions']]
                assert all('transcript'not in r and 'rendered_ocr'not in r for r in flags)
                n=sum(adjacent(box,r['bounds_pt'])for r in flags)
                stats.update(masked_runs=1,detected=int(n>0),no_alert=int(n==0),
                             off_target_alerts=len(flags)-n,masked_runs_with_extra_fragments=int(n>1),
                             new_alerts=len(flags))
    return dict(design='One hidden candidate withheld in memory per replay. Real cached OCR of synthetic print. Variants share a source. No PDF was rewritten.',
                script=review.sha(__file__),method=review.sha(HERE/'review.py'),
                manifest=review.sha(path/'manifest.json'),binary=read(path/'candidate/summary.json')['binary'],
                counts=dict(stats))

if __name__=='__main__':
    ap=argparse.ArgumentParser(description=__doc__)
    ap.add_argument('--corpus',type=Path,default=HERE/'legacy_corpus')
    ap.add_argument('--output',type=Path,required=True)
    args=ap.parse_args()
    report=run(args.corpus)
    with args.output.open('x')as f:json.dump(report,f,indent=2)
    print(report['counts'])
