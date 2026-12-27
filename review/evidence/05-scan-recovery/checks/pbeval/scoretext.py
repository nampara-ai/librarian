"""Fast offline scoring of existing flat Markdown output with the official ParseBench v1 evaluator.
Use --partial only for development deltas. Holdout mode returns aggregates only.
"""
import os, io, contextlib
os.environ.update(LLAMACLOUD_BENCH_LLM_NORMALIZATION="off",HF_HUB_OFFLINE="1",OPENBLAS_NUM_THREADS="1",OMP_NUM_THREADS="1",BENCH_GRITS_PAIR_WORKERS="1",MKL_NUM_THREADS="1")
import argparse, hashlib, json, sys, tempfile, time, math, warnings
from pathlib import Path
from concurrent.futures import ProcessPoolExecutor
from collections import defaultdict
from importlib.metadata import version

def options():
    a=argparse.ArgumentParser(description=__doc__)
    a.add_argument('--data',type=Path,required=True)
    a.add_argument('--md',type=Path,required=True)
    a.add_argument('--group',choices=['table','text_formatting','text_content'],required=True)
    a.add_argument('--out',type=Path,required=True)
    a.add_argument('--jobs',type=int,default=4)
    a.add_argument('--half',choices=['dev','hold','all'],default='dev')
    a.add_argument('--partial',action='store_true',help='Score only the files present. Development only.')
    a.add_argument('--previous',type=Path,help='Reuse previous scores for byte-identical Markdown. Development only.')
    a.add_argument('--details',action='store_true',help='Retain full ParseBench per-rule evidence. Development only.')
    a.add_argument('--repo',type=Path,default=Path(__file__).resolve().parent.parent/'librarian')
    args=a.parse_args()
    if args.half!='dev' and (args.partial or args.details or args.previous):a.error('Detailed output, caches, and partial runs are for development only.')
    if args.out.exists():a.error('Output must be fresh')
    if not args.md.is_dir():a.error('Expected directory of .md files')
    return args

def measure(work):
    global EVAL
    from parse_bench.evaluation.evaluators.parse import ParseEvaluator
    from parse_bench.schemas.pipeline_io import InferenceResult
    from parsebench import result, html_tables
    if EVAL is None:
        # Text order normalizes the entire same page once for each pair.
        # Reuse deterministic string -> string results, leaving rules intact.
        from functools import lru_cache
        from parse_bench.evaluation.metrics.parse import rules_text, rules_bag
        for module in (rules_text,rules_bag):
            for key in ('_strip_and_replace_latex','normalize_text','normalize_text_light'):
                if hasattr(module,key):setattr(module,key,lru_cache(maxsize=1024)(getattr(module,key)))
        EVAL=ParseEvaluator(grits_pair_workers=1)
    tc,p,md,details=work
    source=InferenceResult.model_validate(result(p,tc.file_path,html_tables(md)))
    with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
        r=EVAL.evaluate(source,tc)
    if not r.success: raise ValueError(r.error)
    metrics={m.metric_name:m.value for m in r.metrics}
    for m in r.metrics:
        if m.metric_name=='normalized_text_styling':
            metrics.update({k:v for k,v in m.metadata.items() if k in ('pos_score','neg_score') and isinstance(v,(float,int))})
    return p.stem,metrics,([m.model_dump(mode='json') for m in r.metrics] if details else None)

def digest(content):return hashlib.sha256(content).hexdigest()

EVAL=None

def main():
    args=options()
    start=time.monotonic()
    sys.path.insert(0,str(args.repo.resolve()/'tools/bench'))
    from parsebench import half, __file__ as adapter
    from parse_bench.test_cases.loader import load_test_cases
    group=args.group
    target='content_faithfulness' if group=='text_content' else 'grits_trm_composite'
    data=args.data.resolve()
    raw=(data/(group+'.jsonl')).read_bytes()
    rows=[(Path(json.loads(row)['pdf']),row) for row in raw.decode().splitlines() if row.strip()]
    rows=[(p,row) for p,row in rows if args.half=='all' or half(p)==args.half]
    pages=sorted(set(p for p,row in rows))
    if len({p.stem.casefold() for p in pages})!=len(pages):raise ValueError("Case-insensitive file name collision")
    if not pages:raise ValueError("No matching inputs")
    fingerprint=dict(group=group,half=args.half,data=digest(raw),adapter=digest(Path(adapter).read_bytes()),
                     version=version('parse-bench'),markdown2=version('markdown2'),harness=digest(Path(__file__).read_bytes()))
    paths={p.stem:p for p in pages}
    supplied={p.stem:p for p in args.md.glob('*.md') if p.is_file()}
    missing=set(paths)-set(supplied)
    if missing and not args.partial:raise ValueError(f'{len(missing)} Markdown outputs missing')
    selected=set(paths)&set(supplied)
    if not selected:raise ValueError('No matching outputs')
    cache={}
    if args.previous:
        cache=json.loads(args.previous.read_text())
        if cache.get('fingerprint')!=fingerprint:raise ValueError("Cache uses a different dataset or scorer")
    scores={}; hashes={}; details={}
    with tempfile.TemporaryDirectory() as tmp:
        d=Path(tmp)
        (d/'docs').symlink_to(data/'docs',target_is_directory=True)
        (d/(group+'.jsonl')).write_text(''.join(row+'\n' for p,row in rows if p.stem in selected))
        cases=load_test_cases(d)
        if len(cases)!=len(selected):raise ValueError('Input and test case counts disagree')
        work=[]
        for tc in cases:
            stem=tc.test_id.split('/')[-1]
            md=supplied[stem].read_bytes()
            hashes[stem]=h=digest(md)
            if cache.get('hashes',{}).get(stem)==h and (not args.details or stem in cache.get('details',{})):
                scores[stem]=cache['pages'][stem]
                if args.details:details[stem]=cache['details'][stem]
            else:
                work.append((tc,paths[stem],md.decode('utf8'),args.details))
        if work:
            with ProcessPoolExecutor(max_workers=min(args.jobs,len(work))) as pool:
                for stem,metrics,full in pool.map(measure,work,chunksize=1):
                    scores[stem]=metrics
                    if args.details:details[stem]=full
    if set(scores)!=selected:raise ValueError('Scored IDs disagree')
    values=defaultdict(list)
    for stem,m in scores.items():
        for name,val in m.items():
            if not math.isfinite(val):raise ValueError("Non-finite score")
            values[name].append(val)
    # The stock v1 report averages only emitted metrics. Some pages have only non-headline style rules.
    na=sum(target not in m for m in scores.values())
    if group=='table' and na:raise ValueError(f'Table metric absent in {na} cases')
    summary={k:sum(v)/len(v) for k,v in values.items()}
    record=dict(fingerprint=fingerprint,n=len(scores),primary_not_applicable=na,primary_count=len(scores)-na,available=len(pages),evaluated=len(work),
                summary=summary,counts={k:len(v) for k,v in values.items()})
    if args.half=='dev':
        record.update(pages=scores,hashes=hashes)
        if args.details:record['details']=details
    args.out.parent.mkdir(parents=True,exist_ok=True)
    with args.out.open('x') as f:json.dump(record,f,ensure_ascii=False,allow_nan=False,sort_keys=True)
    wanted=[target,'grits_con','table_record_match','normalized_title_accuracy','normalized_text_styling','normalized_latex','normalized_code_block']
    print(f"{group}/{args.half} pages {len(scores)}/{len(pages)} scored {len(work)} primary-n/a={na} {time.monotonic()-start:.2f}s",
          ' '.join(f'{m}={summary[m]:.6f}({len(values[m])})' for m in wanted if m in summary),flush=True)
if __name__=='__main__':main()
