"""Enforce the slot, dispute, warning and review contracts on the frozen K-02 controls."""
from collections import Counter
import json
from pathlib import Path
import sys


def check(ok, label):
    if not ok:
        raise ValueError(label)


def verify(before, after):
    def pairs(name):
        a, b = (json.loads((root/(name+'.json')).read_bytes()) for root in (before, after))
        check(a.keys() == b.keys(), name)
        for key in a:
            check(a[key]['sha256'] == b[key]['sha256'], key)
            yield key, a[key], b[key]

    slots, warned, reviewed = Counter(), 0, 0
    for key, old, new in pairs('grids'):
        check(not new['extra'] and not new['findings'], key)
        disputed = set()
        for left, right in zip(old['slots'], new['slots'], strict=True):
            check(left['truth'] == right['truth'], key)
            if left['grade'] == 'wrong_sign':
                check(right['grade'] == 'withheld', key)
                mark, = left['signs']
                disputed.add((mark, min(set(left['indices']) - {mark}), left['owner']))
            else:
                check(left == right, key)
            slots[left['grade'], right['grade']] += 1
        evidence = new['disputes']
        check({(d['sign_index'], d['body_index'], d['rule']) for d in evidence} == disputed, key)
        check(len(evidence) == len(disputed), key)
    check(slots == {('wrong_sign', 'withheld'): 32, ('exact', 'exact'): 204,
                    ('withheld', 'withheld'): 4}, slots)

    for key, old, new in pairs('digits'):
        _, _, count, state = key.split('_')
        n = int(count)
        check(all(new[k] == old[k] for k in ('flags', 'sampled', 'decisive')), key)
        flags = [[i, '7', '1', n] for i in range(n)] if state == 'damaged' and n == 4 else []
        check(new['flags'] == flags, key)
        expected = []
        if state == 'damaged' and n in (2, 3):
            expected.append(dict(original='7', alternative='1', total=n+1,
                                 original_support=1, alternative_support=n,
                                 original_index=n, alternative_index=0, width_vetoes=0))
        check(new['review'] == expected, key)
        warned += len(flags)
        reviewed += len(expected)
    check((warned, reviewed) == (16, 8), (warned, reviewed))
    print(dict(slots), warned, reviewed)


if __name__ == '__main__':
    verify(*map(Path, sys.argv[1:]))
