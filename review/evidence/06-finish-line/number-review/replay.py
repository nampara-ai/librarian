"""Rebuild the cached print readings for the development diagnostic."""
import argparse, os, subprocess, sys, json, tempfile
from pathlib import Path
from review import sha
HERE=Path(__file__).resolve().parent
ROOT=HERE/'legacy_corpus'

def main():
    ap=argparse.ArgumentParser(description=__doc__)
    ap.add_argument('--binary',type=Path,required=True)
    ap.add_argument('--library',type=Path,required=True)
    ap.add_argument('--pdfium',type=Path,default=os.environ.get('PDFIUM'))
    args=ap.parse_args()
    if not args.pdfium:ap.error("Supply --pdfium or PDFIUM")
    manifest_path=ROOT/'manifest.json'
    lock=json.loads((ROOT/'lock.json').read_bytes())
    assert {f:sha(ROOT/f)for f in lock}==lock
    assert not (ROOT/'inputs').exists()
    subprocess.run([sys.executable,ROOT/'generate.py'],cwd=ROOT,check=True)
    cases=json.loads(manifest_path.read_bytes())['cases']
    dest=ROOT/'candidate';dest.mkdir()
    md=dest/'md';md.mkdir()
    needed={uid for uid,v in cases.items()if v['layer']=='absent'}
    assert len(needed)==16
    with tempfile.TemporaryDirectory()as td:
        folder=Path(td)/'inputs';folder.mkdir()
        path=Path(td)/'bin';path.mkdir();(path/'bash').symlink_to('/bin/bash')
        for i in sorted(needed):
            source=ROOT/'inputs'/(i+'.pdf')
            assert sha(source)==cases[i]['input']
            (folder/source.name).write_bytes(source.read_bytes())
        env=dict(os.environ,PATH=str(path),OMP_NUM_THREADS='1',OMP_THREAD_LIMIT='1',OPENBLAS_NUM_THREADS='1',MKL_NUM_THREADS='1',MALLOC_ARENA_MAX='1')
        cmd=[args.binary.resolve(),'--library',args.library.resolve(),'parse',folder,'-o',md,'--create-output','--words','--furniture','--json','--jobs','1','--pdfium',args.pdfium.resolve(),'--ocr=selective']
        logs=[json.loads(row)for row in subprocess.run(cmd,env=env,stdout=subprocess.PIPE,check=True).stdout.splitlines()]
        assert len(logs)==len(needed) and all(v.get('ocr_pages')==1 and 'error'not in v for v in logs)
        assert {f.name[:-len('.layout.json')]for f in md.glob('*.layout.json')}==needed
    (dest/'summary.json').write_text(json.dumps(dict(binary=sha(args.binary),pdfium=sha(args.pdfium),manifest=sha(manifest_path)),indent=2))
    print('Verified',len(needed),'image-only layouts')
if __name__=='__main__':main()
