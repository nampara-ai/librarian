"""Compare audit flags with glyph positions anchored to independent visual labels."""
import argparse
import json
from collections import Counter
from pathlib import Path
import fitz
from score import evaluate
from prepare import CODES, digest


def read(path):
    return json.loads(path.read_bytes())


def digits(page):
    result = []
    for block in page.get_text("rawdict", flags=0)["blocks"]:
        for line in block.get("lines", []):
            for span in line["spans"]:
                for item in span["chars"]:
                    if item["c"] in '0123456789':
                        result.append((fitz.Rect(item["bbox"]), item["c"]))
    return result


def number(text):
    return ''.join(c for c in text if c in '0123456789')


def within(box, x, y):
    return box.x0 <= x < box.x1 and box.y0 <= y < box.y1


def count(doc, data, base, audit):
    """Every finding must have a unique expected printed position to earn credit."""
    metrics = Counter()
    label, stem = doc['kind'], doc['id']
    pdf = data / label / (stem + '.pdf')
    assert digest(pdf.read_bytes()) == doc['sha256']
    clean = data / 'original' / (stem + '.pdf')
    with fitz.open(clean) as src, fitz.open(pdf) as changed:
        glyphs = digits(src[0])
        observed = digits(changed[0])
    assert len(glyphs) == len(observed)
    issues = read(audit / ('ink'+label) / (stem+'.audit.json'))
    assert all(issue['page'] == 1 for issue in issues)
    used = set()
    by_index = {}
    for issue in issues:
        hits = [i for i,(box,_) in enumerate(glyphs)
                if within(box, issue['x'], issue['y'])]
        if len(hits) != 1:
            metrics['unmatched_page_flags'] += 1
            continue
        idx, = hits
        if idx in by_index:
            metrics['duplicate_page_flags'] += 1
            continue
        by_index[idx] = issue

    metrics['page_flags'] = len(issues)
    truth = evaluate([doc], base / ('ink'+label))['cases']
    for target, raw in zip(doc['targets'], truth, strict=True):
        loc = fitz.Rect(target['rect'])
        ids = sorted([i for i,(b,_) in enumerate(glyphs)
                      if within(loc, (b.x0+b.x1)/2, (b.y0+b.y1)/2)],
                     key=lambda i: glyphs[i][0].x0)
        assert not used.intersection(ids)
        used.update(ids)
        expected = number(target['amount'])
        assert ''.join(glyphs[i][1] for i in ids) == expected
        mapped = ''.join(observed[i][1] for i in ids)
        assert mapped == expected.translate(str.maketrans(CODES['original'], CODES[label]))
        metrics['amounts'] += 1
        metrics['baseline_exact'] += raw['result'] == 'exact'
        metrics['baseline_digit_series_matches_map'] += number(raw['observed']) == mapped
        metrics['changed_amounts'] += expected != mapped
        metrics['digits'] += len(ids)
        found, candidate = False, ''
        for i in ids:
            box, correct = glyphs[i]
            bounds, text = observed[i]
            assert box == bounds
            wrong = correct != text
            metrics['wrong_digits'] += wrong
            issue = by_index.get(i)
            proposed = text
            if issue:
                metrics['flags'] += 1
                if issue['original'] != text:
                    metrics['inconsistent_original'] += 1
                elif wrong:
                    metrics['detected'] += 1
                    found = True
                    proposed = issue['proposed']
                    metrics['right_proposals'] += proposed == correct
                    metrics['wrong_proposals'] += proposed != correct
                else:
                    metrics['false_flags'] += 1
                    proposed = issue['proposed']
            candidate += proposed
        if expected != mapped:
            metrics['damaged_amounts_flagged'] += found
            metrics['damaged_digit_strings_recoverable'] += candidate == expected
        else:
            metrics['clean_digit_strings_harmed'] += candidate != expected
    metrics['other_positions'] = len(set(by_index) - used)
    metrics['missed_digits'] = metrics['wrong_digits'] - metrics['detected']
    return metrics


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    for arg in ('data', 'base', 'audit'):
        parser.add_argument(arg, type=Path)
    args = parser.parse_args()
    out = {}
    for group in CODES:
        cases = read(args.data / (group + '.json'))
        scores = {doc['id']:count(doc, args.data, args.base, args.audit) for doc in cases}
        total = Counter()
        for row in scores.values():
            total.update(row)
        out[group] = dict(all=total, sources=scores)
    print(json.dumps(out, indent=2, sort_keys=True))
