"""Does a confidence fitted on made-up pages hold on the development half? Runs the chooser with its signals, document by document, and scores.
usage: trust_dev.py BIN WEIGHTS LAYOUTS KEEP.json            collects
       trust_dev.py show KEEP.json TRUST.json                prints before and after"""
import sys,json,subprocess,collections
from pathlib import Path
import numpy as np
sys.path[:0]=['.','scorer',str(Path(__file__).resolve().parents[2]/'train/pointing')]
if sys.argv[1]!='show':
    import score, split
    from trust import fullness
    B,W,L,K=sys.argv[1:5]; h=json.load(open('split.json')); out=[]; T=Path('runs/tmp_trust'); T.mkdir(exist_ok=True)
    for r in split.load():
        t,k=h[r['id']]; lay=Path(L)/(Path(r['pdf']).stem+'.layout.json')
        if k!='dev' or not lay.exists(): continue
        (T/'s.json').write_text(r['data_schema']); subprocess.run([B,'0.5',W,'claims'],input=f"{lay}\t{T}/s.json\t{T}/o.json\n",text=True,check=True,stderr=subprocess.DEVNULL)
        p=json.load(open(T/'o.json')); (T/'o.json').unlink(); F={x['path']:x for x in p['fields']}; full=fullness(p['fields'])
        for kind,g,q,tv,pv in score.score(r,p['data'])[2]:
            x=F.get(score.pointer(q)) if q and kind in('exact','wrong','invented') else None
            if x and x['status']=='found' and x.get('signals'):
                if len(x['signals']) in (11,15): x['signals'].append(full(x['path']))
                out.append([t[:8],r['id'],'cell' if x['place']=='cell' else 'single',x['signals'],kind=='exact',x['confidence'],kind,g,x['place']])
    json.dump(out,open(K,'w')); print(len(out))
else:
    from trust import table
    R=json.load(open(sys.argv[2])); W=json.load(open(sys.argv[3]))
    for kind in('single','cell'):
        own=[r for r in R if r[2]==kind]; X=np.array([r[3] for r in own],float); y=np.array([r[4] for r in own],float); by=np.array([r[0] for r in own])
        print(kind,len(y),f"{100*y.mean():.1f}% right"); print('  before'); table(np.array([r[5] for r in own]),y,by); print('  fitted'); table(1/(1+np.exp(-X@np.array(W[kind]))),y,by)
