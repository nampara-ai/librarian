"""Use generated image-only layouts to verify all existing forward decisions."""
from collections import Counter
import argparse, json, os, shutil
from pathlib import Path
import review, frozen
HERE=Path(__file__).resolve().parent
def read(p):return json.loads(p.read_bytes())
def compare(root):
    info=read(root/'manifest.json')
    images={v['image']:k for k,v in info['cases'].items()if v['layer']=='absent'}
    tally={}
    for k,v in info['cases'].items():
        if v['layer']=='absent':continue
        src=root/'inputs'/(k+'.pdf')
        assert review.sha(src)==v['input']
        data=read(root/'candidate'/'md'/(images[v['image']]+'.layout.json'))
        for mode,opts in [('regular',{}),('strict',dict(strict=True)),('recheck',dict(recheck=shutil.which('tesseract')))]:
            if mode=='recheck':assert opts['recheck']
            prev=frozen.compare(src,data,**opts)
            new=review.compare(src,data,**opts)
            extra=review.compare(src,data,check_omissions=True,**opts)
            totals=tally.setdefault(mode,{}).setdefault(v['layer'],Counter())
            for a,b,c in zip(prev['pages'],new['pages'],extra['pages'],strict=True):
                assert a['comparisons']==b['comparisons']==c['comparisons']
                assert a['flags']==b['flags']==c['forward_flags']
                assert a['raw_flags']==b['raw_flags']==c['raw_flags']-c['omission_flags']
                assert b['omissions']==[] and not b['coverage']['reverse_checked']
                assert c['coverage']['reverse_checked']
                totals.update(pages=1,tokens=len(a['comparisons']),frozen=a['flags'],current=b['flags'],
                              reverse_added=c['omission_flags'])
    return dict(program=review.sha(__file__),review=review.sha(HERE/'review.py'),
                previous=review.sha(HERE/'frozen.py'),manifest=review.sha(root/'manifest.json'),
                binary=read(root/'candidate'/'summary.json')['binary'],modes=tally,
                identical_forward_decisions=True)
if __name__=='__main__':
    p=argparse.ArgumentParser()
    p.add_argument('--corpus',type=Path,default=HERE/'legacy_corpus')
    p.add_argument('--output',type=Path,required=True)
    args=p.parse_args()
    x=compare(args.corpus)
    with args.output.open('x')as f:json.dump(x,f,indent=2)
    print(x['modes']['regular'])
