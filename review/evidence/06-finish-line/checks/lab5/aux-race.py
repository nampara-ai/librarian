import os,subprocess,json,re,unicodedata
from pathlib import Path
w=Path.cwd()
stats={}
for group in ['unseen4/candidate','unseen4/multilingual','script4/candidate','ledger4/final','headset4/bare-candidate','headset4/native-candidate','headset4/searchable-candidate']:
 inp=w/group/'md'
 out=w/'lab5/race-aux'/group
 for v in ('previous','race'):
  subprocess.run([w/'lab5'/v/'run',inp,out,v],env={**os.environ,'ABLATION':'plain,json' if group.startswith('ledger4') else 'rich,json'},check=True)
 n=m=b=letters=changed=0
 for p in (out/'previous').glob('*.md'):
  n+=1
  q=out/'race'/p.name
  b+=p.read_bytes()!=(inp/p.name).read_bytes()
  m+=p.read_bytes()!=q.read_bytes()
  normalize=lambda f:''.join(c for c in unicodedata.normalize('NFKC',f.read_text()) if c.isalnum())
  letters+=normalize(p)!=normalize(q)
  def blocks(f):return [e['text'] for e in json.loads(f.with_suffix('.json').read_bytes())['elements']]
  changed+=blocks(p)!=blocks(q)
 assert n==len(list(inp.glob('*.md')))
 stats[group]=dict(inputs=n,prior_markdown_mismatches=b,changed_markdown=m,changed_letters_or_numbers=letters,changed_block_text=changed)
 print(group,stats[group],flush=True)
 (w/'lab5/race-aux.json').write_text(json.dumps(stats,indent=2))
