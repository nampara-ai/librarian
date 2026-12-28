"""Post-score sensitivity check. Only valid in a panel known to retain separators."""
from collections import Counter
from pathlib import Path
import argparse
import subprocess
import json
import re

from replay_groups import compare, load


def project(layout, flags):
    page, = layout['pages']
    counts, used = Counter(), set()
    for word in page['words']:
        b = word['bbox']
        hits = sorted([f for f in flags if b['x'] <= f['x'] < b['x'] + b['w']
                       and b['y'] <= f['y'] < b['y'] + b['h']], key=lambda f: f['x'])
        if not hits:
            continue
        raw = word['text']
        positions = [i for i, c in enumerate(raw) if c not in ',.']
        if ''.join(f['original'] for f in hits) != ''.join(raw[i] for i in positions):
            continue
        candidate = list(raw)
        for i, hit in zip(positions, hits, strict=True):
            candidate[i] = hit['proposed']
        candidate = ''.join(candidate)
        if not re.fullmatch(r'(?:[0-9]+|[0-9]{1,3}(?:,[0-9]{3})+)(?:\.[0-9]+)?', candidate):
            continue
        used.update(f['index'] for f in hits)
        counts.update(words=1, applied=len(hits), with_separator=int(len(positions) != len(raw)))
        word['text'] = candidate
    assert len(used) == counts['applied']
    counts['abstained'] = len(flags) - len(used)
    return counts


if __name__ == '__main__':
    cli = argparse.ArgumentParser(description=__doc__)
    for name in ('layouts', 'parent', 'brunel'):
        cli.add_argument(name, type=Path)
    args = cli.parse_args()
    truth = load(Path('truth.json'))
    root = Path('punctuation')
    src = root / 'inputs'
    src.mkdir(parents=True)
    result = dict(edits={})
    for stem in truth:
        name = stem + '-shift'
        original = load(args.layouts/(name+'.layout.json'))
        findings = load(Path('audit')/(name+'.audit.json'))
        result['edits'][stem] = project(original, findings)
        (src/(stem+'.layout.json')).write_text(json.dumps(original))
    for k, binary in [('2ea807b', args.parent), ('9f46974', args.brunel)]:
        out = root / k
        subprocess.run([binary.resolve(), out, *sorted(src.glob('*.layout.json'))],check=True)
        total, cases = Counter(), {}
        for stem, ref in truth.items():
            doc = load(out/(stem+'.layout.json'))['document']
            cases[stem] = compare(doc, ref)
            total.update(cases[stem])
        result[k] = dict(all=total, cases=cases)
    print(json.dumps(result, indent=2, sort_keys=True))
