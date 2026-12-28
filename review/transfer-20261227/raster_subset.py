"""Budgeted image control. Select the first two source IDs per cohort, first page per ID."""
import json
from pathlib import Path
for g in ['court','official','papers']:
    root=Path('raster'+g)
    if g=="papers" and not root.exists():continue
    data=json.loads((root/'truth.json').read_text())
    by_id={}
    for doc in data:
        by_id.setdefault(doc['id'].rsplit('p',1)[0],doc)
    take=[by_id[k] for k in sorted(by_id)[:2]]
    unused=root/'unused'
    unused.mkdir(exist_ok=True)
    for doc in data:
        if doc not in take:
            f=root/'pdfs'/(doc['id']+'.pdf')
            f.rename(unused/f.name)
    (root/'truth.json').write_text(json.dumps(take))
