"""Compare the old vs final Paddle profile directly with the locked scorer."""
from verify import *
from functools import lru_cache
@lru_cache(maxsize=None)
def once(i,md):
 return measure(truth[i],md)
truth=json.load(open(P/'truth.json'))
base=P/'ppbase/fresh-table/candidate'
final=P/'ppraw/fresh-table/candidate'
result={}
for g,opt in cases:
 name=g+('-selective'if opt else '-fast')
 def series(folder):
  rows=[once(i,(folder/name/(i+'.md')).read_text())for i in sorted(truth)]
  assert summary(rows)==json.load(open(folder/'summary.json'))['cases'][name]['all']
  return rows
 result[name]=delta(series(base),series(final))
 print(name,result[name]['teds'],flush=True)
(P/'same-reader-changes.json').write_text(json.dumps(result,indent=2))
