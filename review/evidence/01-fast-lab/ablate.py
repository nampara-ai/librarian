"""Run or compare four matched ParseBench v1 development runs through Librarian.
Use trusted local tools only. Each arm has its own fresh output folder.
"""
from pathlib import Path
import subprocess, argparse, sys, hashlib, json, math, statistics, re

ARMS={'fast':[], 'ocr':['--ocr'], 'structure':['--structure','all'], 'both':['--ocr','--structure','all']}
GROUPS={'table':['grits_trm_composite','grits_con','table_record_match'],
        'text_formatting':['semantic_formatting','normalized_title_accuracy',
        'normalized_text_styling','normalized_latex','normalized_code_block']}

def read(path):
    j=json.loads(path.read_text())
    metrics={}
    for r in j['per_example_results']:
        k=r['example_id']
        if k in metrics:raise ValueError('Ambiguous evaluation ID '+k)
        if not r['success']:raise ValueError('Evaluation failed on '+k)
        metrics[k]={m['metric_name']:float(m['value']) for m in r['metrics']}
    if not metrics: raise ValueError('The evaluator did not retain per-example results')
    return metrics

def text_band(path):
    import pypdfium2 as pdf
    doc=pdf.PdfDocument(str(path))
    try:
        count=0
        for i in range(len(doc)):
            p=doc[i]
            t=p.get_textpage()
            try:count+=sum(c.isalnum() for c in t.get_text_bounded())
            finally:t.close();p.close()
    finally:doc.close()
    return 'zero' if count==0 else 'sparse' if count<80 else 'text'

def paired(arms,keys,name):
    chosen=[k for k in keys if all(name in arms[a][k] for a in ARMS)]
    if not chosen:return dict(n=0)
    values={a:statistics.fmean(arms[a][k][name] for k in chosen) for a in ARMS}
    if not all(math.isfinite(v) for v in values.values()):raise ValueError('Non-finite metric')
    f,o,s,b=values.values()
    return dict(n=len(chosen),**values,ocr_minus_fast=o-f,structure_minus_fast=s-f,
                structure_after_ocr=b-o,ocr_after_structure=b-s,interaction=b-s-o+f)

def cases(path):
    data={}
    for line in path.read_text().splitlines():
        p=Path(json.loads(line)['pdf'])
        if p.is_absolute() or '..' in p.parts or len(p.parts)<3:raise ValueError('Unexpected PDF path')
        model=re.sub(r'(?:[\s_-]*(?:page|pg|p)[\s_-]*\d+)+(?:[\s_-].*)?$','',p.stem.lower()) or p.stem.lower()
        if not int(hashlib.sha256(model.encode()).hexdigest(),16)%2:raise ValueError('Expected development examples only')
        k=f'{p.parts[1]}/{p.stem}'
        if k in data and data[k]!=p:raise ValueError('PDF name collision')
        data[k]=p
    if len({p.stem.casefold() for p in data.values()})!=len(data):raise ValueError('Flattened filenames collide')
    return data

def summarize(root):
    out={}
    for g,names in GROUPS.items():
        first=root/'fast'/g/'cases'
        files=cases(first/(g+'.jsonl'))
        arms={}
        for a in ARMS:
            work=root/a/g
            if (work/'cases'/(g+'.jsonl')).read_bytes()!=(first/(g+'.jsonl')).read_bytes():raise ValueError('Mismatched case files')
            arms[a]=read(work/'results'/'_evaluation_report.json')
            if set(arms[a])!=set(files): raise ValueError('Unmatched case IDs in '+a+' '+g)
            for k,f in files.items():
                md=work/'md'/(f.stem+'.md')
                if not md.is_file():raise ValueError('Missing Markdown: '+str(md))
                if names[0] not in arms[a][k]: raise ValueError('Missing primary metric '+k)
        coverage={k:text_band(first/p) for k,p in files.items()}
        out[g]={}
        for band in ['all','zero','sparse','text']:
            keys=sorted(k for k in files if band=='all' or coverage[k]==band)
            scores=out[g][band]={name:paired(arms,keys,name) for name in names}
            if keys:
                for m in scores.values():
                    if m['n']:
                        m['weighted_ocr_delta']=m['ocr_minus_fast']*m['n']/len(files)
                        m['weighted_structure_delta']=m['structure_minus_fast']*m['n']/len(files)
                print(g,band,json.dumps(scores[names[0]],sort_keys=True))
    return out

if __name__=='__main__':
    ap=argparse.ArgumentParser()
    ap.add_argument('out',type=Path)
    ap.add_argument('--repo',type=Path)
    ap.add_argument('--data',type=Path)
    ap.add_argument('--librarian',type=Path)
    ap.add_argument('--pdfium',type=Path)
    ap.add_argument('--library',type=Path)
    ap.add_argument('--reports-only',action='store_true')
    args=ap.parse_args()
    if not args.reports_only:
        if not(args.repo and args.data and args.librarian):ap.error('need --repo --data --librarian to run')
        args.out.mkdir(exist_ok=False,parents=True)
        for a,flags in ARMS.items():
            cmd=[sys.executable,args.repo/'tools/bench/parsebench.py','--librarian',args.librarian.resolve(),
                 '--data',args.data.resolve(),'--out',args.out/a,'--half','dev',
                 '--group','table','--group','text_formatting',*flags]
            for k in ['pdfium','library']:
                path=getattr(args,k)
                if path:cmd.extend(['--'+k,path.resolve()])
            subprocess.run(cmd,check=True)
    result=summarize(args.out)
    with (args.out/'paired-development.json').open('x') as out:json.dump(result,out,indent=2)
