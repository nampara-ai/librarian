"""Summarize unique held-out positions, keeping the encoding pairs together."""
from collections import Counter, defaultdict
import json
from pathlib import Path
import sys

HERE = Path(__file__).resolve().parent
ARMS = ('before','after')


def read(path):
    return json.loads(path.read_bytes())


def generated(data):
    groups = defaultdict(dict)
    for r in data['rows']:
        key = (r['design'],r['index'])
        group = groups[key]
        if r['mode'] in group:
            raise ValueError('repeated arm')
        group[r['mode']] = r
    totals = defaultdict(Counter)
    unstable = []
    exceptions = []
    for (d,i),rows in sorted(groups.items()):
        roles = {(r['role'],r['expected']) for r in rows.values()}
        if len(rows)!=5 or len(roles)!=1:
            raise ValueError((d,i,roles))
        role = next(iter(roles))[0]
        if role != 'amount':
            role = 'control'
        totals[role]['n'] += 1
        for arm in ARMS:
            signature = {(r[arm],tuple(r.get(arm+'_read',[]))) for r in rows.values()}
            if len(signature)>1:
                totals[role][arm+'_unstable'] += 1
                unstable.append([d,i,arm])
            states = {r[arm] for r in rows.values()}
            if states=={'exact'}:
                totals[role][arm+'_always_exact'] += 1
            if states=={'empty'}:
                totals[role][arm+'_always_empty'] += 1
            if states-{'empty','exact','unit'}:
                totals[role][arm+'_any_unsafe'] += 1
                exceptions.append([d,i,arm,sorted(states)])
    return dict(totals=totals, unstable=unstable, exceptions=exceptions)


def public(folder):
    transitions = Counter()
    sign = Counter()
    changes = []
    for sub,arm,path in [('public','altered','altered'),('control','control','control')]:
        truth = read(HERE/sub/'truth.json')
        rows = read(folder/(path+'.json'))
        positions = {(d['id'],i) for d in truth for i in range(len(d['targets']))}
        observed = [(r['id'],r['index']) for r in rows if r['role']!='control']
        if positions!=set(observed) or len(positions)!=len(observed):
            raise ValueError('incomplete physical inventory')
        if sub=='public':
            paired = read(folder/'original.json')
            if [(t['id'],t['index']) for t in paired]!=[(t['id'],t['index']) for t in rows]:
                raise ValueError('unpaired originals')
            for old,new in zip(paired,rows,strict=True):
                if (old['before'],old['after']) != (new['before'],new['after']):
                    changes.append([new['id'],new['index'],old['before'],old['after'],new['before'],new['after']])
        sign.update(read(folder/('brunel-'+arm+'.json'))['total'])
        for r in rows:
            if r['role']=='amount':
                transitions[r['before'],r['after']] += 1
    return dict(n=transitions.total(), transitions=[[a,b,n] for (a,b),n in sorted(transitions.items())],
                intact_mapping_differences=changes, sign_comparator=sign)


if __name__=='__main__':
    folder = Path(sys.argv[1]) if len(sys.argv)>1 else HERE/'results'
    print(json.dumps(dict(public=public(folder), generated=generated(read(folder/'generated.json'))),
                     indent=2, sort_keys=True))
