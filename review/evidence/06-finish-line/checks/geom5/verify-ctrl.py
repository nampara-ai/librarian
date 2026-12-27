"""Report changes on the local synthetic ledger family."""
from pathlib import Path
import re, json
p=Path('geom5')
t='Credit and Debit Account Summaries'
def audit(folder):
 result=[]
 for i in range(6):
  body=(p/folder/f'ledger-{i}.md').read_text()
  headings=re.findall('^#+ +(.+)$',body,re.M)
  result.append(dict(title=t in headings,column_names=sorted(set(headings)&set('Account Debit Credit Time Status'.split())),words=len(body.split())))
 return result
out={f:audit(f)for f in ['ctrlbase','ctrlnew']}
for i in range(6):
 assert set(out['ctrlbase'][i]['column_names'])>=set(out['ctrlnew'][i]['column_names'])
print({f:sum(v['title']for v in o)for f,o in out.items()})
(p/'proofs/ledger-check.json').write_text(json.dumps(out,indent=2))
