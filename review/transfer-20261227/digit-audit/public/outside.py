"""Check all page flags against native digit boxes on clean pages.

This secondary diagnostic uses another extractor as a proxy outside the
visually transcribed cells. It is not hand-verified truth.
"""
from collections import Counter
import json
from pathlib import Path
import sys
import fitz
from measure import read, digits, within
from prepare import CODES


def check(data, audit):
    out = {}
    for group in CODES:
        total = Counter()
        for source in read(data / (group + '.json')):
            stem = source['id']
            with fitz.open(data / 'original' / (stem+'.pdf')) as clean:
                reference = digits(clean[0])
            with fitz.open(data / group / (stem+'.pdf')) as mutated:
                observed = digits(mutated[0])
            assert len(reference) == len(observed)
            total['reference_digits'] += len(reference)
            total['changed'] += sum(x[1] != y[1] for x, y in zip(reference, observed, strict=True))
            seen = set()
            for r in read(audit / ('ink'+group) / (stem+'.audit.json')):
                total['flags'] += 1
                hits = [i for i,(box,_) in enumerate(reference) if within(box, r['x'], r['y'])]
                if len(hits) != 1 or hits[0] in seen:
                    total['ambiguous_or_duplicate'] += 1
                    continue
                i, = hits
                seen.add(i)
                assert reference[i][0] == observed[i][0]
                if observed[i][1] != r['original']:
                    total['extractor_disagreement'] += 1
                elif reference[i][1] == observed[i][1]:
                    total['flag_on_unchanged'] += 1
                elif reference[i][1] == r['proposed']:
                    total['consistent_with_clean_reference'] += 1
                else:
                    total['proposal_disagreement'] += 1
        out[group] = total
    return out


if __name__ == '__main__':
    print(json.dumps(check(*map(Path, sys.argv[1:])), indent=2, sort_keys=True))
