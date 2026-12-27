"""Compare two local Librarian executables on the same flat directory of PDFs."""
import argparse
import hashlib
import json
import math
import os
from pathlib import Path
import resource
import platform
import random
import statistics
import subprocess
import sys
import tempfile
import time

def digest(path):
    h = hashlib.sha256()
    with path.open('rb') as f:
        for block in iter(lambda: f.read(1 << 20), b''):
            h.update(block)
    return h.hexdigest()

def timed(binary, a, sources):
    env = dict(os.environ, OPENBLAS_NUM_THREADS='1', OMP_NUM_THREADS='1',
               MKL_NUM_THREADS='1', OMP_THREAD_LIMIT='1')
    with tempfile.TemporaryDirectory(prefix='reader-trial-') as tmp:
        out = Path(tmp) / 'exports'
        cmd = [binary, '--library', a.library, 'parse', a.pdfs, '--plain',
               '--furniture', '--words', '--jobs', str(a.jobs), '--create-output',
               '--pdfium', a.pdfium, '-o', out, '--json']
        if a.ocr != 'off':
            cmd.append('--ocr=' + a.ocr)
        start = resource.getrusage(resource.RUSAGE_CHILDREN)
        t = time.monotonic()
        run = subprocess.run(cmd, stdout=subprocess.PIPE, env=env, check=True)
        wall = time.monotonic() - t
        end = resource.getrusage(resource.RUSAGE_CHILDREN)
        cpu = (end.ru_utime+end.ru_stime) - (start.ru_utime+start.ru_stime)
        rows = [json.loads(x) for x in run.stdout.splitlines() if x.strip()]
        if (len(rows) != len(sources) or len(list(out.glob('*.md'))) != len(sources)
            or {Path(x['source']).resolve() for x in rows} != sources
            or any(x.get('already_parsed') or x['pages'] < 1 for x in rows)):
            raise SystemExit('Incomplete or reused outputs. Timing comparison aborted.')
        batch = {Path(x['source']).resolve(): tuple(x[k] for k in
                 ('pages', 'ocr_pages', 'structure_pages')) for x in rows}
        ms = sorted(float(x['timing_ms']['total']) for x in rows)
        service = [sum(x["timing_ms"][k] for k in ["open","extract","layout"]) for x in rows]
        gap = [x['timing_ms']['total'] - s for x,s in zip(rows,service)]
        def p95(values):
            return sorted(values)[math.ceil(.95*len(values))-1]
        return dict(seconds=wall, cpu_seconds=cpu, stage_ms_p95=p95(service),
                    other_ms_p95=p95(gap), layout_ms_sum=sum(x["timing_ms"]["layout"] for x in rows),
                    context_switches=(end.ru_nvcsw+end.ru_nivcsw)-(start.ru_nvcsw+start.ru_nivcsw),
                    major_faults=end.ru_majflt-start.ru_majflt, parser_ms_p95=ms[math.ceil(.95*len(ms))-1],
                    pages=sum(x['pages'] for x in rows),
                    ocr_pages=sum(x['ocr_pages'] for x in rows),
                    words=sum(x['words'] for x in rows)), batch

def main():
    p = argparse.ArgumentParser(description=__doc__)
    for name in ['before', 'after', 'pdfs', 'library', 'pdfium']:
        p.add_argument(name, type=Path)
    p.add_argument('--pairs', type=int, default=8)
    p.add_argument('--jobs', type=int, default=4)
    p.add_argument('--ocr', choices=['off', 'selective', 'multilingual'], default='off')
    a = p.parse_args()
    if a.pairs < 2 or a.pairs % 2 or a.jobs < 1:
        p.error('Choose an even number of pairs and a positive worker count.')
    bins = dict(before=a.before.resolve(strict=True), after=a.after.resolve(strict=True))
    a.pdfs = a.pdfs.resolve(strict=True)
    src = {x.resolve() for x in a.pdfs.iterdir() if x.is_file() and
           not x.is_symlink() and x.suffix.lower()=='.pdf'}
    if not src or len(src) != len(list(a.pdfs.iterdir())):
        p.error('Use a flat directory containing regular PDFs and no other entries.')
    report = dict(os=platform.system(), machine=platform.machine(), workers=a.jobs,
                  ocr=a.ocr, files=len(src), sha256={k:digest(v) for k,v in bins.items()})
    ref = None
    pairs = []
    for i in range(a.pairs):
        pair = {}
        for k in (('before','after') if i%2 == 0 else ('after','before')):
            pair[k], batch = timed(bins[k], a, src)
            if ref is None:
                ref = batch
            if batch != ref:
                raise SystemExit('Page counts or reader routes changed. Inspect before comparing times.')
        pairs.append(pair)
        print('Completed pair', i+1, file=sys.stderr)
    if a.ocr != 'off' and pairs[0]['after']['ocr_pages'] == 0:
        print('Warning. No page reached OCR.', file=sys.stderr)
    rng = random.Random(20261226)
    def stat(sample, key):
        return statistics.median(row[key]['seconds'] for row in sample)
    def change(sample):
        return stat(sample,'after') / stat(sample,'before') - 1
    vals = sorted(change(rng.choices(pairs, k=len(pairs))) for _ in range(10000))
    report.update(median_s={k:stat(pairs,k) for k in bins},
                  relative_change=change(pairs), descriptive_95=[vals[249], vals[9749]],
                  pairs=pairs)
    print(json.dumps(report,indent=2))

if __name__ == '__main__':
    main()
