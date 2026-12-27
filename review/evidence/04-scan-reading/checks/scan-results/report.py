"""Trace a change in TEDS to structured cell values or presentation.

Run from the experiment root containing librarian/, omni/ground.json and
exams/<run>/md/ with Markdown and --words layout JSON on the same documents.

    python scan-fix/report.py before-searchable weight-searchable

Only aggregate counts and changes leave this check. Original rendered outputs
are scored directly. The JSON comparison includes every cell field except the
inline typography spans, including source word references and rectangle.
"""
from collections import Counter
import json
from pathlib import Path
import sys

W = Path.cwd()
sys.path.insert(0, str(W / 'librarian/tools/bench'))
import score


def inputs(path, name):
    obj = json.loads((path / (name + '.layout.json')).read_text())
    tables = [e['cells'] for e in obj['document']['elements'] if e['role'] == 'table']
    cells = [[{k: v for k, v in c.items() if k != 'spans'} for c in t] for t in tables]
    spans = [[c.get('spans', []) for c in t] for t in tables]
    md = (path / (name + '.md')).read_text()
    rendered = score.extract(score.tables_to_html(md))
    return cells, spans, md, rendered


def audit(versions):
    counts = Counter()
    rows = []
    for e in json.load(open('omni/ground.json')):
        gt = '\n'.join(x['html'] for x in e['layout_dets']
                       if x['category_type'] == 'table' and not x.get('ignore') and x.get('html'))
        if not gt:
            continue
        name = Path(e['page_info']['image_path']).stem
        a, b = [inputs(W / 'exams' / v / 'md', name) for v in versions]
        same = a[0] == b[0]
        changed = a[3] != b[3]
        counts['eligible_pages'] += 1
        counts['identical_cell_records_excluding_styles'] += same
        counts['baseline_predicted_tables'] += len(a[0])
        counts['baseline_predicted_cells'] += sum(len(t) for t in a[0])
        counts['candidate_predicted_tables'] += len(b[0])
        counts['candidate_predicted_cells'] += sum(len(t) for t in b[0])
        counts['changed_table_renderings'] += changed
        counts['changed_renderings_with_only_style_changes'] += changed and same and a[1] != b[1]
        counts['unchanged_renderings'] += not changed
        if changed:
            x, y = [score.tables(gt, z[2]) for z in (a, b)]
            rows.append((same and a[1] != b[1], y[0] - x[0], y[1] - x[1]))
    delta = {}
    for k, v in [('styles_only', [r for r in rows if r[0]]),
                 ('other', [r for r in rows if not r[0]]), ('all_changes', rows)]:
        delta[k] = {
            'pages': len(v),
            'mean_teds_contribution': sum(a for _, a, _ in v) / counts['eligible_pages'],
            'mean_structure_only_contribution': sum(b for _, _, b in v) / counts['eligible_pages'],
            'improved': sum(a > 0 for _, a, _ in v),
            'tied': sum(a == 0 for _, a, _ in v),
            'worse': sum(a < 0 for _, a, _ in v),
            'two_largest_drops_sum': sum(sorted(a for _, a, _ in v if a < 0)[:2]),
        }
    return dict(versions=versions, counts=dict(counts), deltas=delta)


if __name__ == '__main__':
    print(json.dumps(audit(sys.argv[1:]), indent=2))
