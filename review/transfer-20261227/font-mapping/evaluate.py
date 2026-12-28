"""Compare previously generated --words outputs. Inputs and answers stay separate.

Run in scratch with public/, control/ and synthetic/corpus/ built as in README.md.
Pass the two *fast* output roots, each containing the same group subdirectories.
"""
import argparse
from collections import Counter
from pathlib import Path
import json
import subprocess
import sys
from compare import compare
from public.score import evaluate
from synthetic.score import report

HERE = Path(__file__).resolve().parent


def invoke(file, *args, cwd=None):
    return json.loads(subprocess.check_output([sys.executable, "-B", HERE / file, *args], cwd=cwd))


def positions(truth, before, after, visible=False):
    docs = json.loads(truth.read_bytes())
    old, new = (evaluate(docs, d, visible) for d in (before, after))
    pairs = Counter()
    for a, b in zip(old['cases'], new['cases'], strict=True):
        assert (a['id'], a['index']) == (b['id'], b['index'])
        pairs[a['result'] + '_to_' + b['result']] += 1
    return {'placements': old['n'], 'before': old['totals'], 'after': new['totals'],
            'pairs': pairs, 'by_source_before': old['by_id'], 'by_source_after': new['by_id']}


def trial(a, b):
    results = {}
    for group, key in [('fontblind', 'truth'), ('realsingle', 'single'),
                       ('realpaired', 'paired'), ('realconflict', 'conflict')]:
        results[group] = positions(Path('public') / (key + '.json'), a/group, b/group)
    results['control'] = invoke('control/score.py', a/'fontdisjoint', b/'fontdisjoint', cwd='control')
    results['synthetic'] = report(Path('synthetic/corpus'), a/'fontpairs', b/'fontpairs')
    results['tnum'] = [invoke('development/tnum_spots.py', root/'fontbench') for root in (a,b)]
    results['diff'] = {group: compare(a/group, b/group) for group in
                       ('fontbench', 'fontblind', 'realsingle', 'realpaired', 'realconflict', 'fontdisjoint')}
    return results


if __name__ == '__main__':
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument('before', type=Path)
    cli.add_argument('after', type=Path)
    args = cli.parse_args()
    print(json.dumps(trial(args.before.resolve(), args.after.resolve()), indent=2, sort_keys=True))
