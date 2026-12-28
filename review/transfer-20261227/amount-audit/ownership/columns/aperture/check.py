"""Grade every labeled address and inventory all claims, including outside the labels.

python3 -B check.py GROUP INPUTS BASE TRIAL OUTPUT
GROUP is aperture or shared. Each reader directory contains subdirectories for
each arm as in ../run.sh. Only the shared group omits original and altered.
"""
import hashlib
import json
from pathlib import Path
import sys

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
import compare
from grid import ungraded


def check(group, inputs, base, trial, out):
    out.mkdir(exist_ok=True, parents=True)
    arms = {}
    if group == 'aperture':
        compare.fault = compare.run_path(str(HERE/'public'/'prepare.py'))['FAULT']
        for name in ('original', 'altered'):
            arms[name] = (HERE/'public', inputs/'public'/name)
        data, source = HERE/'control', inputs/'control'
    elif group == 'shared':
        data, source = HERE/'shared', inputs
    else:
        raise ValueError(group)
    arms.update(control=(data, source/'original'), full=(data, source/'pdfs'))
    stats = {}
    for arm, (labels, pdfs) in arms.items():
        metrics = compare.compare(arm, labels, pdfs, base, trial, out)
        stats[arm] = metrics
        changes = ungraded.compare(base/arm, trial/arm)
        for key, record in changes.items():
            # Also detect a change of counters or metadata in an identical run.
            def digest(reader):
                doc = json.loads((reader/arm/(key+'.json')).read_bytes())
                return hashlib.sha256(json.dumps(doc, sort_keys=True,
                                      separators=(',', ':')).encode()).hexdigest()
            record['baseline_json'] = digest(base)
            record['trial_json'] = digest(trial)
        (out/(arm+'-runs.json')).write_text(json.dumps(changes, sort_keys=True)+'\n')
    (out/'summary.json').write_text(json.dumps(stats, indent=2, sort_keys=True)+'\n')


if __name__ == '__main__':
    check(sys.argv[1], *map(Path, sys.argv[2:]))
