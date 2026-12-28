"""Regrade the two disputed labels and track all twelve known missing signs.

Run after score.py has verified all inventories. Keep the original truth and
published results intact. The manual decisions live in transfer/OUTSIDE.md.
"""
from pathlib import Path
import json
import sys

from score import HERE, SECOND_FAULT, check, load, score_doc, summarize

baseline, prior, final, output = map(Path, sys.argv[1:])
docs = load(HERE/'transfer/public/truth.json')
for doc in docs:
    if doc['id'] == 'p054':
        for target, top, digits in [(12, 657., '3.144.487,91'), (13, 677., '16.456,97')]:
            t = doc['targets'][target]
            check(t['amount'] == digits, t)
            t.update(amount='-'+digits, style='wrapped')
            t['rect'][1] = top

summary = {}
for group in ('original', 'altered'):
    for name, run in [('prior', prior), ('final', final)]:
        rows = []
        for doc in docs:
            leaf = Path(group)/(doc['id']+'.json')
            r, _ = score_doc(doc, group, load(baseline/leaf), load(run/leaf), {}, SECOND_FAULT)
            rows.extend(r)
        summary[name+'_'+group] = {
            'totals':summarize(rows),
            'by_style':{s:summarize([r for r in rows if r['style']==s])
                        for s in sorted({r['style'] for r in rows})},
            'wrapped':[r for r in rows if r['style']=='wrapped'],
        }

# Look for any reuse, even as a smaller fragment, of the known damaged runs.
cases = []
for key, offsets in [('p054', [85, 89]), ('p355', [9, *range(58, 67)])]:
    leaf = key + '.json'
    old = load(prior/'altered'/leaf)['findings']
    for offset in offsets:
        ref = old[offset]
        indices = set(ref['cell']['indices'])
        row = dict(id=key, finding=offset, omitted='-', proposed=ref['proposed'])
        for name, run in [('prior', prior), ('final', final)]:
            for group in ('original', 'altered'):
                report = load(run/group/leaf)
                hits = [f['proposed'] for f in report['findings']+report['pages'][0]['unchanged']
                        if indices.intersection(f['cell']['indices'])]
                if name == 'prior':
                    check(hits == [ref['proposed']], (key, offset, hits))
                row[name+'_'+group] = hits
        cases.append(row)
summary['reviewed'] = cases
output.write_text(json.dumps(summary, indent=2, sort_keys=True)+'\n')
