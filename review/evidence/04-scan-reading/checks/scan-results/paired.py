"""Page bootstrap for the difference in TEDS between frozen scan treatments.
Recompute changed table renderings only. Both runs share the same references.
Resample pages, including all zero differences, 20000 times with replacement.
"""
import sys, json
from pathlib import Path
import numpy as np
from report import inputs, score, W


def compare(before, after):
    diffs = []
    for e in json.load(open('omni/ground.json')):
        gt = '\n'.join(x['html'] for x in e['layout_dets']
                       if x['category_type'] == 'table' and not x.get('ignore') and x.get('html'))
        if not gt:
            continue
        name = Path(e['page_info']['image_path']).stem
        a, b = [inputs(W / 'exams' / v / 'md', name) for v in (before, after)]
        if a[3] == b[3]:
            diffs.append(0.)
        else:
            values=[]
            for src in (a,b):
                g, p = score.extract(score.tables_to_html(gt)), src[3]
                def page(tables):
                    return '<html><body>\n' + '\n'.join(tables) + '\n</body></html>'
                values.append(score.teds(page(g),page(p), False) if p else 0.)
            diffs.append(values[1]-values[0])
    totals = [json.loads((W/'exams'/v/'stats.json').read_text()) for v in (before,after)]
    assert all(t['tables']==len(diffs) for t in totals)
    x=np.asarray(diffs)
    assert abs(x.mean()-(totals[1]['table_teds']-totals[0]['table_teds']))<1e-9
    rng=np.random.default_rng(20261226)
    boot=x[rng.integers(0,len(x),size=(20000,len(x)))].mean(axis=1)
    return dict(before=before, after=after, n=len(x),
                improved=int((x>1e-8).sum()), declined=int((x< -1e-8).sum()),
                tied=int((abs(x)<=1e-8).sum()), mean=float(x.mean()),
                bootstrap_95=np.percentile(boot,[2.5,97.5]).tolist(),
                leave_one_out_min=float((x.sum()-x.max())/(len(x)-1)),
                leave_one_out_max=float((x.sum()-x.min())/(len(x)-1)))


if __name__=='__main__':
    print(json.dumps(compare(*sys.argv[1:]),indent=2))
