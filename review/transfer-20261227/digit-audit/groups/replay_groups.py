"""Scratch-only replay of complete, source-matching proposals over synthetic words."""
import argparse
from collections import Counter
import json
from pathlib import Path
import subprocess


def load(path):
    return json.loads(path.read_bytes())


def overlay(layout, findings):
    page, = layout['pages']
    used = set()
    edits = 0
    for word in page['words']:
        b = word['bbox']
        hits = [f for f in findings if b['x'] <= f['x'] < b['x'] + b['w']
                and b['y'] <= f['y'] < b['y'] + b['h']]
        if not hits:
            continue
        hits.sort(key=lambda f: f['x'])
        if ''.join(f['original'] for f in hits) != word['text']:
            continue
        assert all(f['page'] == 1 for f in hits)
        used.update(f['index'] for f in hits)
        edits += len(hits)
        word['text'] = ''.join(f['proposed'] for f in hits)
    assert edits == len(used) <= len(findings)
    return Counter(applied=edits, abstained=len(findings) - edits)


def compare(doc, ref):
    tables = [e for e in doc['elements'] if e['role'] == 'table']
    values = sum(bool(s) for row in ref['rows'] for s in row[1:])
    stats = Counter(tables=len(tables), amounts=values, exact_grid=0, associated=0,
                    wrong_amount=0, misplaced_amount=0, headers=0, preserved_blank=0)
    if len(tables) != 1:
        return stats
    t = tables[0]
    items = {(c['row'], c['col']): c for c in t['cells']}

    def text(i, j):
        return items.get((i,j), {}).get('text', '').strip()

    header = True
    owners = {}
    col = 1
    for title, width in zip(ref['headings'], ref['spans'], strict=True):
        ok = text(0, col) == title and items.get((0,col), {}).get('colspan', 1) == width
        for j in range(col, col + width):
            owners[j] = ok and text(1, j) == ref['labels'][j]
        col += width
        header &= ok
    stats['headers'] = int(header and all(owners.values()) and text(1, 0) == ref['labels'][0])
    exact = (stats['headers'] and t.get('rows') == len(ref['rows']) + 2
             and t.get('cols') == len(ref['labels']))
    for i, row in enumerate(ref['rows'], 2):
        named = text(i, 0) == row[0]
        exact &= named
        for j, value in enumerate(row[1:], 1):
            found = text(i, j)
            exact &= found == value and (i, j) in items
            if not value:
                stats['preserved_blank'] += int(not found and (i, j) in items)
                stats['misplaced_amount'] += int(bool(found))
            else:
                stats['associated'] += int(named and owners[j] and found == value)
                stats['wrong_amount'] += int(named and owners[j] and bool(found) and found != value)
    stats['exact_grid'] = int(exact)
    return stats


if __name__ == '__main__':
    cli = argparse.ArgumentParser(description=__doc__)
    for name in ('layouts','parent','brunel'):
        cli.add_argument(name, type=Path)
    args = cli.parse_args()
    truth = load(Path('truth.json'))
    src = Path('inputs')
    src.mkdir()
    audits = {}
    for stem in truth:
        for kind in ('clean','shift','overlay'):
            name = stem + ('-clean' if kind == 'clean' else '-shift')
            layout = load(args.layouts/(name+'.layout.json'))
            flags = load(Path('audit')/(name+'.audit.json'))
            page, = load(Path('audit')/(name+'.coverage.json'))
            assert page['page'] == 1 and page['flagged'] == len(flags) and not page['skipped']
            if kind == 'clean':
                audits[stem] = dict(clean_flags=len(flags))
            if kind == 'overlay':
                audits[stem].update(overlay(layout, flags))
            (src/(stem+'-'+kind+'.layout.json')).write_text(json.dumps(layout))
    result = dict(audits=audits)
    for k, binary in [('2ea807b', args.parent), ('9f46974', args.brunel)]:
        out = Path(k)
        assert not out.exists()
        subprocess.run([binary.resolve(), out, *sorted(src.glob('*.layout.json'))],check=True)
        result[k] = {}
        for kind in ('clean','shift','overlay'):
            total = Counter()
            per_case = {}
            for stem, ref in truth.items():
                doc = load(out/(stem+'-'+kind+'.layout.json'))['document']
                per_case[stem] = compare(doc, ref)
                total.update(per_case[stem])
            result[k][kind] = dict(all=total, cases=per_case)
    print(json.dumps(result, indent=2, sort_keys=True))
