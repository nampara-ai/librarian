"""Alternate two read-only review commands on matched public synthetic study inputs."""
from pathlib import Path
import argparse,os,sys,subprocess,resource,statistics,time
from audit import validate,read,put,ROOT,HERE,cpu
from review import sha

def main():
    ap=argparse.ArgumentParser(description=__doc__)
    ap.add_argument('--binary',type=Path,default=HERE.parent/'safe-opt')
    ap.add_argument('--library',type=Path,default=HERE.parent/'optical-lab')
    ap.add_argument('--pdfium',type=Path,default=os.environ.get('PDFIUM'))
    ap.add_argument('--out',type=Path,default=HERE/'timing.json')
    args=ap.parse_args()
    assert not args.out.exists()
    assert len(os.sched_getaffinity(0))==1
    lock=validate()
    import json
    seal=read(ROOT/'seal.json')
    assert sha(ROOT/'lock.json')==seal['lock'] and sha(args.binary)==seal['binary']
    truth=read(ROOT/'truth.json')
    assert sha(ROOT/'truth.json')==lock['truth']
    manifest=lock['manifest']
    study=read(ROOT/'predictions-private.json')
    assert sha(ROOT/'predictions-private.json')==seal['outputs']
    groups=sorted({x['group']for x in manifest.values()})
    variants=['clean','degraded','conflicts','degraded']
    def find(i,kind):
        return next(k for k in manifest if manifest[k]['group']==groups[i] and truth[k]['layer']==kind)
    def run(k,profile):
        flags=sum(v['review']for v in study[k][profile])
        exe=HERE/('review.py'if profile=='regular'else'legacy.py')
        path=ROOT/'source'/(k+'.pdf')
        before=sha(path)
        start=cpu();wall=time.perf_counter()
        result=subprocess.run([sys.executable,exe,path,'--binary',args.binary.resolve(),'--library',args.library.resolve(),'--pdfium',args.pdfium.resolve()],check=True,stdout=subprocess.PIPE)
        timing=dict(wall=time.perf_counter()-wall,cpu=cpu()-start)
        x=json.loads(result.stdout)
        assert x['input_sha256']==before==sha(path)
        assert len(x['pages'])==1 and x['pages'][0]['flags']==flags
        assert all('transcript'not in r and'rendered_ocr'not in r for r in x['pages'][0]['comparisons'])
        return timing
    for profile in ['legacy','regular']:run(find(0,'clean'),profile)
    pairs=[]
    for j in range(12):
        k=find(j+1,variants[j%4])
        order=['regular','legacy'] if j%2==0 else ['legacy','regular']
        pairs.append(dict(input=k,order=order,**{p:run(k,p)for p in order}))
        print('timed',j+1,flush=True)
    summary={}
    for kind in ['cpu','wall']:
        samples={profile:[x[profile][kind]for x in pairs]for profile in ['legacy','regular']}
        differences=[b-a for a,b in zip(samples['legacy'],samples['regular'])]
        summary[kind]=dict(total={k:sum(v)for k,v in samples.items()},median={k:statistics.median(v)for k,v in samples.items()},
                           median_paired_change=statistics.median(differences),mean_paired_change=statistics.mean(differences))
    report=dict(setup='12 matched synthetic pairs. Two unscored warmup calls. Alternating order. Includes CLI startup, rasterization, local OCR, comparison, JSON writing. Shared Linux host.',
                script=sha(__file__),seal=sha(ROOT/'seal.json'),logical_CPUs=sorted(os.sched_getaffinity(0)),largest_child_rss_kib=resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss,pairs=pairs,summary=summary)
    put(args.out,report)
    print(summary)
if __name__=='__main__':main()
