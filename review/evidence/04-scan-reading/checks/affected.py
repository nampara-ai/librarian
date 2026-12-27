"""Repeat every input with any embedded hidden word for the transcript-only follow-up.
Merge model-independent fresh Markdown by name in memory. Emit only aggregate differences.
Do not read test answers. Holdout scoring by whole group whenever any Markdown changed.
"""
from perf import *
import hidden
def patch(profile,old,lib,h,group):
 src=W/'runs'/('sprintfast'+h)/group/'md'
 n,names=hidden.search(src)
 assert names
 parse(profile,'guard',lib,h,group,names)
 root=W/'runs'/(profile+h)/group
 r=root/'md'
 base=W/'runs'/(old+h)/group
 while not (base/'time.json').exists():time.sleep(3)
 current={p.stem for p in r.glob('*.md')}
 assert current==names
 assert {p.stem for p in src.glob('*.md')}=={p.stem for p in (base/'md').glob('*.md')}
 for p in (base/'md').glob('*.md'):
  if p.stem not in names:shutil.copyfile(p,r/p.name)
 rows=[]
 for p in (r/'librarian-parse.jsonl',base/'run.json'):
  if p.name=='librarian-parse.jsonl':p=root/'run.json'
  batch=[json.loads(l)for l in p.read_text().splitlines()]
  rows.extend(x for x in batch if (Path(x['source']).stem in names)==(p==root/'run.json'))
 assert n==len(rows)==len({x['source'] for x in rows})
 receipt=dict(count=n,hidden=len(names),reused=n-len(names),ocr=sum(x['ocr_pages'] for x in rows),structure=sum(x['structure_pages']for x in rows),pages=sum(x['pages'] for x in rows),changed={})
 for g in (['text_formatting','text_content'] if group=='text' else [group]):
  dest=root.parent/g
  prev=W/'runs'/(old+h)/g
  while not (prev/'scores.json').exists():time.sleep(3)
  changed=0
  for f in (prev/'md').glob('*.md'):
   m=dest/'md'/f.name
   if not m.exists():shutil.copyfile(r/f.name,m)
   assert m.read_bytes()==(r/f.name).read_bytes()
   changed+=f.read_bytes()!=m.read_bytes()
  assert len(list((prev/'md').glob('*.md')))==len(list((dest/'md').glob('*.md')))
  receipt['changed'][g]=changed
  print(profile,h,g,'changed',changed,flush=True)
  if changed:score(profile,h,g,old)
  else:shutil.copyfile(prev/'scores.json',dest/'scores.json')
 (root/'replay.json').write_text(json.dumps(receipt,indent=2))
if __name__=='__main__':
 for h in ['dev','hold']:
  for g in ['text','table']:patch(*sys.argv[1:],h,g)
