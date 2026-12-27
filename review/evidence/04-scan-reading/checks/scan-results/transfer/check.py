import json,hashlib,subprocess,sys,os
from collections import Counter,defaultdict
from pathlib import Path
p=Path(__file__).resolve().parent
sha=lambda f:hashlib.sha256(f.read_bytes()).hexdigest()
def check():
    lock=json.loads((p/'lock.json').read_text())
    assert all(sha(p/k)==v for k,v in lock.items())
    manifest=json.loads((p/'truth.json').read_text())
    assert len(manifest)==len(list((p/'pdfs').glob('*.pdf')))==48
    assert all(sha(p/'pdfs'/(k+'.pdf'))==v['sha'] for k,v in manifest.items())
    return manifest
def extract(binpath,name,manifest):
    binary=Path(binpath).resolve(strict=True);digest=sha(binary)
    work=p/name;work.mkdir()
    with open(work/'run.log','w') as log:
        cmd=[binary,'--library',work/'lib','parse',p/'pdfs','-o',work/'output','--pdfium',os.environ['PDFIUM'],'--create-output','--words','--jobs','1','--furniture','--json']
        subprocess.run(cmd,stdout=log,stderr=log,check=True)
    assert sha(binary)==digest
    scores=defaultdict(Counter)
    for key,info in manifest.items():
        doc=json.loads((work/'output'/(key+'.layout.json')).read_text())
        tables=[e for e in doc['document']['elements'] if e['role']=='table']
        pred=Counter((c['row'],c['col'],c.get('rowspan',1),c.get('colspan',1),' '.join(c['text'].split()))for t in tables for c in t['cells']if c['text'].strip())
        ref=Counter((r,k,1,1,s)for r,row in enumerate(info['truth'])for k,s in enumerate(row))
        for category in (info['group'],'tables' if ref else 'controls'):
            a=scores[category]
            a['pages']+=1;a['detected']+=bool(tables);a['target_cells']+=ref.total();a['predicted_cells']+=pred.total()
            a['matches']+=(pred&ref).total();a['exact']+=bool(ref and pred==ref and len(tables)==1)
    for group,a in scores.items():
        if a['target_cells']:a['micro_f1']=2*a['matches']/(a['target_cells']+a['predicted_cells'])
    return dict(binary=digest,results=dict(scores))
if __name__=='__main__':
    manifest=check();out=dict(pdfium=sha(Path(os.environ['PDFIUM'])),protocol=sha(p/'lock.json'))
    for arg,group in zip(sys.argv[1:],['baseline','candidate'],strict=True):
        out[group]=extract(arg,group,manifest)
        print(group,out[group]['results']['tables'],out[group]['results']['controls'],flush=True)
    assert check()==manifest
    (p/'results.json').write_text(json.dumps(out,indent=2)+'\n')
