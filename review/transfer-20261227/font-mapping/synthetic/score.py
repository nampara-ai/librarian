"""Compare two --words layout directories at fixed source positions."""
from __future__ import annotations

import argparse
from collections import Counter, defaultdict
import hashlib
import json
import math
from pathlib import Path
import re

MANIFEST = '062bc2fb90ec3d20f5f22904207bdeda595d8ecf51a7f7df99f49f0c2b4c2be1'
WIDTH, HEIGHT = 636, 420
VALUE = re.compile(r'(?P<sign>[+\-]?)\$?(?P<whole>(?:[0-9]{1,3}(?:,[0-9]{3})+|[0-9]+))(?:\.(?P<frac>[0-9]{1,2}))?')


def cents(text):
    """Integer cents for a full US-format amount. U+2212 and accounting negatives apply."""
    text = text.replace('−', '-')
    parens = text.startswith('(') and text.endswith(')')
    m = VALUE.fullmatch(text[1:-1] if parens else text)
    if m is None or (parens and m['sign']):
        return None
    value = int(m['whole'].replace(',', '')) * 100 + int((m['frac'] or '').ljust(2, '0'))
    return -value if parens or m['sign'] == '-' else value


def layout(folder, key):
    candidates = [p for p in (folder / (key + ext) for ext in ('.layout.json','.pdf.layout.json')) if p.exists()]
    if len(candidates) > 1:
        raise ValueError(f'Ambiguous layout for {key}')
    if not candidates:
        return None
    obj = json.loads(candidates[0].read_bytes())
    pages = obj['pages']
    if len(pages) != 1:
        raise ValueError(f'Unexpected page count for {key}')
    page = pages[0]
    sx = WIDTH / float(page.get('width',WIDTH))
    sy = HEIGHT / float(page.get('height',HEIGHT))
    result = []
    for word in page.get('words', []):
        box = word['bbox']
        x = (box['x'] + box['w']/2) * sx
        y = (box['y'] + box['h']/2) * sy
        if not math.isfinite(x+y):
            raise ValueError(f'Invalid coordinates for {key}')
        result.append((x, y, word['text']))
    return result


def classify(words, cell):
    if words is None:
        return 'missing_file', False
    l, t, r, b = cell['box']
    selected = sorted((x, s) for x,y,s in words if l <= x < r and t <= y < b)
    text = ''.join(''.join(s.split()) for x,s in selected)
    if not text:
        return 'empty', False
    if len(set(x for x,s in selected)) < len(selected):
        return 'unreadable', False
    value = cents(text)
    if value is None:
        return 'unreadable', False
    if value != cell['cents']:
        return ('wrong_sign' if -value == cell['cents'] else 'wrong_amount'), False
    return 'correct', text == cell['printed']


def compare(old, new, cells):
    stats = Counter(files=1, amounts=len(cells))
    for c in cells:
        a, raw_a = classify(old, c)
        b, raw_b = classify(new, c)
        stats['before_' + a] += 1
        stats['after_' + b] += 1
        stats['before_literal'] += raw_a
        stats['after_literal'] += raw_b
        transition = {
            (True,True): 'retained', (True,False): 'worsened',
            (False,True): 'corrected', (False,False): 'still_failed'
        }[a == 'correct', b == 'correct']
        stats[transition] += 1
        stats['remaining'] += b != 'correct'
        stats['new_wrong_numeric'] += b.startswith('wrong_') and not a.startswith('wrong_')
        if c['cents'] < 0:
            stats['negative'] += 1
            stats['negative_before'] += a == 'correct'
            stats['negative_after'] += b == 'correct'
    for side in ['before','after']:
        stats[side + '_whole_page'] = int(stats[side + '_correct'] == len(cells))
    return stats


def report(corpus, before, after):
    truth = (corpus/'truth.json').read_bytes()
    if hashlib.sha256(truth).hexdigest() != MANIFEST:
        raise ValueError('Unexpected corpus manifest')
    if not before.is_dir() or not after.is_dir():
        raise FileNotFoundError('Supply the two layout directories')
    data = defaultdict(Counter)
    for key, doc in json.loads(truth).items():
        if hashlib.sha256((corpus/'pdfs'/(key+'.pdf')).read_bytes()).hexdigest() != doc['sha256']:
            raise ValueError(f'Input bytes changed for {key}')
        a,b = layout(before,key), layout(after,key)
        result = compare(a,b,doc['cells'])
        name, mode = doc['naming'], doc['mapping']
        if mode == 'correct':
            stratum = 'controls'
        elif mode == 'conflicting':
            stratum = 'conflicting'
        elif name == 'opaque':
            stratum = 'opaque_without_truth'
        else:
            stratum = 'named_without_truth'
        for group in ('all','face/'+doc['face'],'stratum/'+stratum,'naming/'+name,
                      'mapping/'+mode, 'cell/'+name+'/'+mode):
            data[group].update(result)
    for row in data.values():
        for metric in ['retained','worsened','corrected','still_failed','before_correct','after_correct']:
            row.setdefault(metric, 0)
        assert row['amounts'] == row['after_correct'] + row['remaining']
        assert row['after_correct'] - row['before_correct'] == row['corrected'] - row['worsened']
    return data


if __name__ == '__main__':
    cli = argparse.ArgumentParser(description=__doc__)
    for field in ['corpus','before','after']:
        cli.add_argument(field, type=Path)
    args = cli.parse_args()
    print(json.dumps(report(args.corpus,args.before,args.after),indent=2,sort_keys=True))
