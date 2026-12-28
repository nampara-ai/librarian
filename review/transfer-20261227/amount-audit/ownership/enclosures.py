"""Run the locked geometry trial. Compare both readers and keep all positions."""
from collections import Counter
from pathlib import Path
import json
import os
import subprocess
import sys

from score import HERE, check, digest, inventory, load, score_doc, summarize, validate

ROOT = HERE / 'edges'


def write(path, value):
    path.write_text(json.dumps(value, sort_keys=True, indent=2) + '\n')


def run(public, synthetic, log, version, exe):
    for arm, folder in [('original', public/'original'), ('authored', synthetic/'pdfs'),
                        ('shifted', synthetic/'pdfs')]:
        dest = log / version / arm
        dest.mkdir(parents=True)
        for pdf in sorted(folder.glob('*.pdf')):
            args = [exe.resolve(), '--library', os.environ['LIB'], 'audit-digits',
                    pdf.resolve(), '--amounts', '--pdfium', os.environ['PDFIUM']]
            if version != 'baseline':
                args.append('--cells')
            if arm == 'shifted':
                args.append('--shifted')
            write(dest / (pdf.stem + '.json'), json.loads(subprocess.check_output(args)))
        print(version, arm, flush=True)


def report(rows):
    summary = summarize(rows)
    summary['correct_with_four_edges'] = sum(
        r['all_readings'] == 'exact' and r.get('four_close', False) for r in rows)
    return summary


def score(public, synthetic, log, dest):
    for root in (ROOT, ROOT/'public'):
        for line in (root/'SHA256SUMS').read_text().splitlines():
            sha, name = line.split()
            check(digest(root/name) == sha, name)
    proof = load(ROOT/'synthetic/proof.json')['designs']
    cases = load(ROOT/'public/proof.json')['cases']
    source = {c['id']:c['original_sha256'] for c in cases}
    generated = {v['id']:v['sha256'] for d in proof.values() for v in d['files'].values()}
    summaries = {}
    dest.mkdir(exist_ok=True, parents=True)
    for arm in ('original', 'authored', 'shifted'):
        real = arm == 'original'
        docs = load(ROOT / ('public' if real else 'synthetic') / 'truth.json')
        path = public/'original' if real else synthetic/'pdfs'
        hashes = source if real else generated
        ids = [d['id'] for d in docs]
        check(set(hashes) == set(ids) and len(set(ids)) == len(ids), arm)
        inventory(path, 'pdf', ids)
        for version in ['baseline', 'prior', 'final']:
            inventory(log / version / arm, 'json', ids)
        for version in ['prior', 'final']:
            rows, outside, work = [], Counter(), Counter()
            for doc in docs:
                name = doc['id']
                check(digest(path/(name+'.pdf')) == hashes[name], name)
                before, after = [load(log/v/arm/(name+'.json')) for v in ('baseline', version)]
                validate(before, 1, False)
                work.update(validate(after, 1, True))
                detail, other = score_doc(doc, arm, before, after, proof)
                outside.update(other)
                for r in detail:
                    if real:
                        r['border'] = 'ruled'
                    elif r['border'] == 'open':
                        sides = proof[r['design']]['side_fraction'][r['target']]
                        if any(sides):
                            r['border'] = 'partial'
                rows.extend(detail)
            summary = dict(work=work, totals=report(rows), outside=outside)
            for key in ('border', 'merged', 'design', 'mode', 'style'):
                values = sorted({r[key] for r in rows if key in r})
                if values:
                    summary[key] = {v: report([r for r in rows if r[key] == v]) for v in values}
            summaries[version + '_' + arm] = summary
            # Retain paired position-level results, including withheld readings.
            name = version + '_' + arm + '.json'
            (dest/name).write_text('[\n' + ',\n'.join(json.dumps(r, sort_keys=True) for r in rows) + '\n]\n')
    write(dest/'summary.json', summaries)


if __name__ == '__main__':
    mode, public, synthetic, log, arg = sys.argv[1:]
    if mode == 'score':
        score(Path(public), Path(synthetic), Path(log), Path(arg))
    else:
        check(mode in ('baseline', 'prior', 'final'), mode)
        run(Path(public), Path(synthetic), Path(log), mode, Path(arg))
