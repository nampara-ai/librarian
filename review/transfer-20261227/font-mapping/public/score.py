"""Blind visual amount check. Supply layouts from --words for all original PDFs."""
import argparse
import hashlib
import json
import math
from pathlib import Path
import re
from collections import Counter, defaultdict

SIGNS = re.compile(r'[()+\-]')
NUMBER = r'(?:[0-9]+|[0-9]{1,3}(?:,[0-9]{3})+)(?:\.[0-9]+)?'
FORM = re.compile(r'(?:[+-]?' + NUMBER + r'|\(' + NUMBER + r'\))')


def compare(expected, actual):
    cleaned = ''.join(actual.split()).replace('−', '-').replace('–', '-')
    if not cleaned:
        return 'missing'
    if cleaned.startswith('$'):
        cleaned = cleaned[1:]
    elif cleaned.startswith('($'):
        cleaned = '(' + cleaned[2:]
    if cleaned == expected:
        return 'exact'
    if SIGNS.sub('', cleaned) == SIGNS.sub('', expected):
        if not SIGNS.search(expected):
            return 'extra_sign'
        if not SIGNS.search(cleaned):
            return 'missing_sign'
        return 'changed_sign'
    if FORM.fullmatch(cleaned):
        return 'wrong_number'
    if not re.search('[0-9]', cleaned):
        return 'unreadable'
    return 'malformed'


def get_page(layout, number, source):
    matching = [p for p in layout['pages'] if p['number'] == number]
    if len(matching) != 1:
        raise ValueError(f"Expected one page {number} in {source['id']}")
    page = matching[0]
    for d in ('width','height'):
        if not math.isclose(float(page[d]), source[d], abs_tol=1):
            raise ValueError(f"Page size mismatch for {source['id']}, page {number}")
    items = []
    for w in page['words']:
        b = w['bbox']
        x, y = float(b['x']) + float(b['w']) / 2, float(b['y']) + float(b['h']) / 2
        if not math.isfinite(x) or not math.isfinite(y):
            raise ValueError('Nonfinite word center')
        items.append((x,y,w['text']))
    return items


def evaluate(truth, directory, visible=False):
    cases = []
    counts = Counter()
    by_id, by_kind = defaultdict(Counter), defaultdict(Counter)
    for doc in truth:
        stem = doc['id']
        expected_paths = [directory / f"{stem}.layout.json", directory / f"{stem}.pdf.layout.json"]
        files = [path for path in expected_paths if path.is_file()]
        if len(files) != 1:
            raise FileNotFoundError(f"Expected exactly one layout for {stem} under {directory}")
        layout = json.loads(files[0].read_text(encoding='utf-8'))
        if visible:
            for page_data in layout["pages"]:
                page_data["words"] = [w for w in page_data["words"]
                                      if not w.get("excluded") and not w.get("hidden")]
        pages = {page: get_page(layout, page, doc) for page in {r['page'] for r in doc['targets']}}
        taken = set()
        for index, target in enumerate(doc['targets']):
            page = target['page']
            left,top,right,bottom = target['rect']
            found=[]
            for j,(x,y,word) in enumerate(pages[page]):
                if left<=x<right and top<=y<bottom:
                    if (page,j) in taken:
                        raise ValueError('Overlapping truth windows')
                    taken.add((page,j))
                    found.append((x,j,word))
            observed = ' '.join(w[2] for w in sorted(found))
            result = compare(target['amount'], observed)
            cases.append(dict(id=stem,index=index,kind=doc['kind'],**target,observed=observed,
                              words=len(found),result=result))
            counts[result] += 1
            by_id[stem][result] += 1
            by_kind[doc['kind']][result] += 1
    return dict(documents=len(truth),n=len(cases),totals=counts,by_id=by_id,by_kind=by_kind,cases=cases)


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument('--layouts', required=True, type=Path)
    cli.add_argument('--truth', type=Path, default=Path(__file__).with_name('truth.json'))
    cli.add_argument('--out', required=True, type=Path)
    cli.add_argument("--visible", action="store_true", help="Drop excluded and hidden evidence")
    args = cli.parse_args()
    payload = args.truth.read_bytes()
    report = evaluate(json.loads(payload), args.layouts, args.visible)
    report['truth_sha256'] = hashlib.sha256(payload).hexdigest()
    args.out.write_text(json.dumps(report, indent=2, ensure_ascii=True)+'\n')
    print(json.dumps({k:v for k,v in report.items() if k!='cases'}, sort_keys=True))


if __name__ == '__main__':
    main()
