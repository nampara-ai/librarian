from pathlib import Path
import os,tempfile,subprocess,sys,json,hashlib
W=Path.cwd()
binpath=W/'sprint-opt'
d=W/'lab6'
def verify(name,src,reference,options):
    expected={f.stem:f for f in reference.glob('*.md')}
    with tempfile.TemporaryDirectory(dir=d) as base:
        folder=Path(base)/'out'
        cmd=[binpath,'--library',W/'optical-lab','parse',src,'--words','--furniture','--create-output','-o',folder,'--jobs',str(len(os.sched_getaffinity(0))),'--pdfium',os.environ['PDFIUM'],'--json',*options]
        env=dict(os.environ,PATH=str(W/'missing-ts'),OMP_THREAD_LIMIT='1',OPENBLAS_NUM_THREADS='1')
        if '--ocr=multilingual' in options:env.update(PATH=os.environ['PATH'],TESSDATA_PREFIX=str(W/'readings/lang'))
        run=subprocess.run(cmd,check=True,stdout=subprocess.PIPE,env=env)
        rows=[json.loads(x)for x in run.stdout.splitlines()]
        found={p.stem:p for p in folder.glob('*.md')}
        assert found.keys()==expected.keys() and len(found)==len(rows)>0
        changed=sum(p.read_bytes()!=found[k].read_bytes()for k,p in expected.items())
        r=dict(group=name,files=len(rows),pages=sum(x['pages'] for x in rows),ocr=sum(x['ocr_pages']for x in rows),words=sum(x['words']for x in rows),different=changed)
        print(r,flush=True)
        (d/(name+'.json')).write_text(json.dumps(r,indent=2))
        assert not changed
for category in sys.argv[1:]:
    if category=='dp':
        for k,options in [('paddle',['--ocr=selective']),('librarian',[]),('multilingual',['--ocr=multilingual'])]:
            verify('dp-'+k,W/'od/pdfs',W/'od-race/predictions'/k/'markdown',['--plain',*options])
    if category=='fresh':
        for k in ['native','bare','rendered']:
            verify('fresh-'+k,W/'newhold5'/k,W/'lab5/blind'/k/'md',['--ocr=selective'])
    if category=='pb':
        for half in ['dev','hold']:
            for group in ['table','text']:
                verify('pb-'+half+'-'+group,W/'runs'/('recover'+half)/group/'pdfs',W/'lab5/outputs'/('recover'+half)/group/'race',['--ocr=selective','--link-labels'])
