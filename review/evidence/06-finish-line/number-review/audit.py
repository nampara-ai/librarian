"""Lock and score new synthetic forms. No label access during prediction."""
from collections import Counter
from pathlib import Path
import argparse, json, tempfile, subprocess, time, os, resource, shutil
import fitz
import legacy, review
from review import sha
HERE=Path(__file__).resolve().parent
ROOT=HERE/'study'
def read(p):return json.loads(p.read_bytes())
def put(p,v):
    with p.open('x')as f:json.dump(v,f,indent=2,sort_keys=True)
def validate():
    lock=read(ROOT/'lock.json')
    assert {f:sha(HERE/f) for f in lock['files']}==lock['files']
    assert all(sha(ROOT/'source'/(k+'.pdf'))==s['pdf']for k,s in lock['manifest'].items())
    return lock
def cpu():
    return sum(sum(resource.getrusage(k)[:2])for k in (resource.RUSAGE_SELF,resource.RUSAGE_CHILDREN))
def plan(args):
    lock=validate()
    catalog=lock['manifest']
    groups=sorted({v['group'] for v in catalog.values()})
    assert len(groups)==16
    engine=shutil.which('tesseract')
    assert engine
    start=time.monotonic();init=cpu()
    observed={};runtime=Counter()
    with tempfile.TemporaryDirectory(prefix='numbers5-') as t:
        path=Path(t);inputs=path/'input';inputs.mkdir();temp=path/'temp.pdf'
        for group in groups:
            members=sorted(k for k,v in catalog.items()if v['group']==group)
            assert len(members)==3
            pixels=set()
            for n,k in enumerate(members):
                target=temp if n else (inputs/(group+'.pdf'))
                review.render(ROOT/'source'/(k+'.pdf'), target)
                with fitz.open(target)as d:pixels.add(d[0].get_pixmap().digest)
            assert len(pixels)==1
        tools=path/'tools';tools.mkdir();(tools/'bash').symlink_to('/bin/bash')
        cmd=[args.binary.resolve(),'--library',args.library.resolve(),'parse',inputs,'-o',path/'read',
             '--create-output','--words','--json','--jobs','1','--pdfium',args.pdfium.resolve(),'--ocr=selective']
        opt=dict(os.environ,PATH=str(tools),OMP_THREAD_LIMIT='1',OPENBLAS_NUM_THREADS='1',OMP_NUM_THREADS='1',MKL_NUM_THREADS='1',MALLOC_ARENA_MAX='1')
        proc=subprocess.run(cmd,env=opt,stdout=subprocess.PIPE,check=True)
        logs=[json.loads(line)for line in proc.stdout.splitlines()]
        assert len(logs)==16 and all(r.get('ocr_pages')==1 and 'error'not in r for r in logs)
        print('Read all groups',round(cpu()-init,2),flush=True)
        for k,s in sorted(catalog.items()):
            where=ROOT/'source'/(k+'.pdf')
            layout=read(path/'read'/(s['group']+'.layout.json'))
            observed[k]={}
            for title,func,kw in [('legacy',legacy.compare,{}),('strict',review.compare,{'strict':True}),
                                  ('regular',review.compare,{}),('recheck',review.compare,{'recheck':engine})]:
                begin=time.process_time();elapsed=time.monotonic()
                x=func(where,layout,**kw)
                runtime[title+'_process']+=time.process_time()-begin
                runtime[title+'_wall']+=time.monotonic()-elapsed
                assert s['pdf']==sha(where)==x['input_sha256'] and len(x['pages'])==1
                rows=x['pages'][0]['comparisons']
                assert all('transcript'not in it and 'rendered_ocr'not in it for it in rows)
                observed[k][title]=rows
            for title in ['regular','strict','recheck']:
                left=observed[k]['legacy'];right=observed[k][title]
                assert len(left)==len(right)
                for a,b in zip(left,right):
                    assert a['bounds_pt']==b['bounds_pt'] and a['reason']==b['reason']
                    if title=='strict' or a['reason']in ('different_digits','different_symbols'):
                        assert a['review']==b['review']
    p=ROOT/'predictions-private.json';put(p,observed)
    seal=dict(lock=sha(ROOT/'lock.json'),outputs=sha(p),binary=sha(args.binary),pdfium=sha(args.pdfium),tesseract=sha(engine),
              observed_seconds=time.monotonic()-start,cpu_seconds=cpu()-init,comparison_seconds=dict(runtime),affinity=sorted(os.sched_getaffinity(0)),
              largest_child_max_rss_kib=resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss)
    put(ROOT/'seal.json',seal);print('sealed',seal['outputs'])
def score():
    lock=validate();seal=read(ROOT/'seal.json')
    assert sha(ROOT/'lock.json')==seal['lock'] and sha(ROOT/'predictions-private.json')==seal['outputs']
    assert sha(ROOT/'truth.json')==lock['truth']
    truth=read(ROOT/'truth.json');pred=read(ROOT/'predictions-private.json')
    assert set(pred)==set(truth)==set(lock['manifest'])
    result=dict(seal=sha(ROOT/'seal.json'),groups={})
    for layer in ('clean','conflicts','degraded'):
        reports=result['groups'][layer]={}
        for mode in ('legacy','strict','regular','recheck'):
            counts=Counter({k:0 for k in ['sheets','fields','located','changed','caught','unchanged','false','extra','missed','all_caught_sheets','labels','corroborated']})
            kinds={};reasons=Counter()
            for k,meta in truth.items():
                if layer!=meta['layer']:continue
                counts['sheets']+=1
                rows=pred[k][mode][:]
                counts['labels']+=sum(r.get('disposition')=='probable_label'for r in rows)
                counts['corroborated']+=sum(r.get('disposition')=='corroborated_agreement'for r in rows)
                reasons.update(r['reason']for r in rows if r['review'])
                ok=True
                for f in meta['rows']:
                    altered=layer!='clean'and f['altered']is not None
                    if not altered and not f['printed']:continue
                    counts['fields']+=1;counts['changed'if altered else'unchanged']+=1
                    name=f['name']
                    hit=next((j for j,r in enumerate(rows)if abs(r['bounds_pt'][0]-f['x']-f['shift'])<=6 and abs(r['bounds_pt'][3]-f['y'])<=10),None)
                    warning=False
                    if hit is not None:
                        counts['located']+=1
                        warning=rows.pop(hit)['review']
                    else:counts['missed']+=1
                    if warning:counts['caught'if altered else 'false']+=1
                    if altered:
                        seen=kinds.setdefault(name,dict(n=0,caught=0));seen['n']+=1;seen['caught']+=int(warning)
                        if not warning:ok=False
                counts['extra']+=sum(r['review']for r in rows)
                counts['all_caught_sheets']+=int(ok and layer!='clean')
            warnings=counts['caught']+counts['false']+counts['extra']
            reports[mode]=dict(**counts,warnings=warnings,precision=counts['caught']/warnings if warnings else None,
                               recall=counts['caught']/counts['changed'] if counts['changed']else None,kinds=kinds,reasons=reasons)
            print(layer,mode,warnings,counts['caught'],counts['false'],counts['extra'],counts['missed'],flush=True)
    put(ROOT/'summary.json',result)
if __name__=='__main__':
    a=argparse.ArgumentParser(description=__doc__)
    a.add_argument('step',choices=['predict','score'])
    a.add_argument('--binary',type=Path,default=HERE.parent/'safe-opt')
    a.add_argument('--library',type=Path,default=HERE.parent/'optical-lab')
    a.add_argument('--pdfium',type=Path,default=os.getenv('PDFIUM'))
    args=a.parse_args()
    if args.step=='predict':plan(args)
    else:score()
