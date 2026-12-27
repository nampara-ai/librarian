"""Re-render final multilingual rich profile. Reuse only byte-identical complete sets."""
from perf import *
z='polyfinal'
target='polyrich'
prev='mix4rich'
for h in ['dev','hold']:
 for group in ['text','table']:
  base=W/'runs'/(z+h)/group
  while not (base/'time.json').exists():time.sleep(4)
  out=W/'projection4'/(z+h)/group
  out.parent.mkdir(parents=True,exist_ok=True)
  subprocess.run([W/'join4/project',base/'md',out,'--furniture','--verify'],check=True)
  summary=json.loads((out/'summary.json').read_text())
  assert summary['count']==summary['label_hash_matches']
  for g in (['text_content','text_formatting'] if group=='text' else [group]):
   root=W/'runs'/(target+h)/g;d=root/'md';d.mkdir(parents=True,exist_ok=True)
   last=W/'runs'/(prev+h)/g
   changed=0
   for k in paths(g,h):
    name=k+'.md'
    left=out/'rich'/name
    right=last/'md'/name
    if not (d/name).exists():os.link(left,d/name)
    assert (d/name).read_bytes()==left.read_bytes()
    changed+=int(left.read_bytes()!=right.read_bytes())
   print(target,h,g,changed,flush=True)
   while not (last/'scores.json').exists():time.sleep(4)
   if not changed:shutil.copyfile(last/'scores.json',root/'scores.json')
   else:score(target,h,g,prev=prev)
