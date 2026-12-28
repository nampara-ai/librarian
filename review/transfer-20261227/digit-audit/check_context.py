"""Check natural date cases, older public diagnostics and the unaltered cohort."""
import argparse
from collections import Counter, defaultdict
import csv
import json
from pathlib import Path

HERE = Path(__file__).resolve().parent
PRIOR = HERE.parent / "font-mapping"


def read(path):
    return json.loads(path.read_bytes())


def collect(folder, stem, pages):
    coverage = read(folder / (stem + '.coverage.json'))
    flags = read(folder / (stem + '.audit.json'))
    assert [p['page'] for p in coverage] == list(range(1, pages + 1))
    by_page = Counter(r['page'] for r in flags)
    assert all(by_page[p['page']] == p['flagged'] for p in coverage)
    assert sum(p['flagged'] for p in coverage) == len(flags)
    counts = Counter(documents=1, pages=pages, flagged_documents=int(bool(flags)),
                     flagged_pages=len(by_page), skipped_pages=sum(bool(p['skipped']) for p in coverage))
    counts['pages_without_decision'] = sum(p['decisive'] == 0 for p in coverage)
    for p in coverage:
        if p.get('other_ascii') is not None:
            counts['other_ascii'] += p['other_ascii']
        for key in ('native_digits', 'private_use', 'sampled', 'decisive', 'flagged'):
            counts[key] += p[key]
    return counts, flags


def challenges(audit):
    result = {}
    for group, n in [('inkoriginal', 4), ('inkpartial', 4), ('inkfull', 4),
                     ('typehold', 12), ('pua_hold', 8), ('shifted_hold', 10)]:
        folder = audit / group
        paths = sorted(folder.glob('*.audit.json'))
        assert len(paths) == n
        total = Counter()
        for path in paths:
            counts, _ = collect(folder, path.name.removesuffix('.audit.json'), 1)
            assert counts['skipped_pages'] == 0
            total.update(counts)
        result[group] = total
    return result


def cohort(audit):
    sources = read(HERE / 'untouched/manifest.json')['sources']
    result = {}
    for group in ('cohort', 'cohort-plus', 'naturals'):
        folder = audit / group
        assert {f.name.split('.')[0] for f in folder.glob('*.audit.json')} == {d['id'] for d in sources}
        total, reports = Counter(), {}
        for d in sources:
            counts, flags = collect(folder, d['id'], d['pages'])
            total.update(counts)
            reports[d['id']] = dict(counts=counts, flags=flags)
        result[group] = dict(total=total, reports=reports)
    return result


def development(audit, group):
    groups = defaultdict(Counter)
    with (PRIOR / 'development/development.tsv').open() as handle:
        for row in csv.DictReader(handle, delimiter='\t'):
            counts, flags = collect(audit / group, Path(row['file']).stem, 1)
            groups[row['screen']].update(counts)
            groups['all'].update(counts)
    return groups


def inside(flag, rect):
    x0, y0, x1, y1 = rect
    return x0 <= flag['x'] < x1 and y0 <= flag['y'] < y1


def diagnostics(audit, natural, ocr):
    date = read(audit / 'dates.json')
    single = read(audit / 'dates-nine.json')
    for key in ('pages', 'findings'):
        assert [item for item in date[key] if item['page'] == 9] == single[key]
    dates = read(natural)[0]['targets']
    hits = 0
    for target in dates:
        flags = [f for f in date['findings']
                 if f['page'] == target['page'] and inside(f, target['rect'])]
        hits += (len(flags) == 1 and flags[0]['original'] == '\ue543'
                 and flags[0]['proposed'] == target['amount'][0])
    sample = next(d for d in read(PRIOR / 'public/truth.json') if d['id'] == 's050')
    union = read(audit / 'union.json')
    proposals = sorted(union['findings'], key=lambda f: f['x'])
    cells = Counter()
    for t in sample['targets']:
        expected = ''.join(x for x in t['amount'] if x.isdigit())
        candidate = ''.join(f['proposed'] for f in proposals if inside(f, t['rect']))
        cells.update(dict(targets=1, expected_digits=len(expected), proposals=len(candidate),
                          complete_matches=int(candidate == expected)))
    for word in read(ocr)['pages'][0]['words']:
        if (word['origin'] != 'ocr' or word.get('excluded')
                or any(c.isdigit() for c in word['text'])):
            continue
        r = word['bbox']
        rect = (r['x'], r['y'], r['x'] + r['w'], r['y'] + r['h'])
        cells['nondigit_ocr_boxes'] += 1
        cells['intersected_nondigit_ocr_boxes'] += int(any(inside(f, rect) for f in proposals))
    return dict(meridian=dict(captions=len(dates), matched=hits, flags=len(date['findings'])),
                credit_union=dict(page_flags=len(proposals), **cells))


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('audit', type=Path)
    parser.add_argument('natural', type=Path)
    parser.add_argument('ocr', type=Path)
    args = parser.parse_args()
    report = dict(challenges=challenges(args.audit), untouched=cohort(args.audit), development=development(args.audit, 'legacy'),
                  shifted_development=development(args.audit, 'devshift'),
                  diagnostic=diagnostics(args.audit, args.natural, args.ocr))
    print(json.dumps(report, indent=2, sort_keys=True))
