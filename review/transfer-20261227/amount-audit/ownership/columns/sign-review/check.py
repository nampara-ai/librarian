"""Grade labeled slots and inventory every reading on all included pages.

python -B check.py DETACHED ALTERNATING BEFORE AFTER OUTPUT
The first two directories are from the panel preparation scripts. Each
reader supplies original, altered, control and full subdirectories of JSON.
"""
import hashlib
import json
from pathlib import Path
import sys

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
import compare
from grid import ungraded


# Physical addresses locked in alternating/README.md before scoring.
ALTERNATING = dict(w125=[25, 27, 29, 31],
                       w126=[104, 106, 122, 124, 149, 151, 158, 160],
                       w127=[45, 47, 52, 54, 136, 138],
                       w128=[6, 8, 11, 13, 16, 18, 21, 23, 26, 28,
                             36, 38, 51, 53, 71, 73, 81, 83])


def sparse(out):
    labels = {d['id']: d['targets'] for d in compare.load(HERE/'alternating'/'truth.json')}
    paired, following = [], []
    for r in compare.load(out/'control.json'):
        if r['role'] != 'amount' or r['signed'] or not r['index']:
            continue
        k, i = r['id'], r['index']
        t = labels[k]
        if (t[i-1]['style'] == 'dash' and
                abs(t[i]['rect'][1] - t[i-1]['rect'][1]) < 1.0):
            following.append(r)
        if i in ALTERNATING.get(k, []):
            compare.check(r in following, (k, i))
            paired.append(r)
    compare.check((len(paired), len(following)) == (36, 69), (len(paired), len(following)))
    return dict(alternating=compare.counts(paired), following=compare.counts(following))


def check(detached, alternating, base, trial, out):
    out.mkdir(exist_ok=True, parents=True)
    compare.fault = compare.run_path(str(HERE/'detached'/'prepare.py'))['FAULT']
    arms = {a: (HERE/'detached', detached/a) for a in ('original', 'altered')}
    data = HERE/'alternating'
    arms.update(control=(data, alternating/'original'), full=(data, alternating/'pdfs'))
    stats = {}
    for arm, (labels, pdfs) in arms.items():
        metrics = compare.compare(arm, labels, pdfs, base, trial, out)
        if arm == 'control':
            metrics.update(sparse(out))
        stats[arm] = metrics
        changes = ungraded.compare(base/arm, trial/arm)
        for key, record in changes.items():
            for name, reader in (('before', base), ('after', trial)):
                doc = compare.load(reader/arm/(key+'.json'))
                canonical = json.dumps(doc, sort_keys=True, separators=(',', ':')).encode()
                record[name+'_json'] = hashlib.sha256(canonical).hexdigest()
                record[name+'_disputes'] = [[p['page'], d] for p in doc['pages']
                                            for d in p.get('disputed_signs', [])]
        (out/(arm+'-runs.json')).write_text(json.dumps(changes, sort_keys=True)+'\n')
    (out/'summary.json').write_text(json.dumps(stats, indent=2, sort_keys=True)+'\n')


if __name__ == '__main__':
    check(*map(Path, sys.argv[1:]))
