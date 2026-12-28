"""Diagnostic proposed spellings on previously exposed cells. No independent raw labels."""
from collections import Counter, defaultdict
from pathlib import Path
import argparse
import json
import sys

import fitz
from score import HERE, read, norm, assign
sys.path.insert(0, str(HERE.parent / 'digit-audit'))
from check_shifts import sources


def run(root, audits):
    fitz.TOOLS.mupdf_display_errors(False)
    private = next(d for d in read(HERE.parent/'font-mapping/public/truth.json') if d['id'] == 's050')
    totals = defaultdict(Counter)
    by_file = {}
    for group, stem, targets in [*sources(root), ('private', 's050', private['targets'])]:
        data = read(audits/(stem+'.json'))
        if len(data['pages']) != 1:
            raise ValueError(stem)
        matched, outside = assign(data['findings'], targets)
        stats = Counter(cells=len(targets), outside=outside)
        for alerts, target in zip(matched, targets, strict=True):
            if not alerts:
                stats['empty'] += 1
            elif len(alerts) == 1 and norm(alerts[0]['proposed']) == norm(target['amount']):
                stats['proposed_match'] += 1
            else:
                stats['unsafe'] += 1
        totals[group].update(stats)
        by_file[stem] = stats
    return dict(group=totals, files=by_file)


if __name__ == '__main__':
    cli = argparse.ArgumentParser(description=__doc__)
    for name in ('root', 'audits'):
        cli.add_argument(name, type=Path)
    print(json.dumps(run(**vars(cli.parse_args())), sort_keys=True, indent=2))
