"""Re-project both Markdown variants from each immutable layout.
Store aggregate reproduction rates. Re-score using the same official evaluators.
"""
from perf import *
z,target,dest=sys.argv[1:4]
for h in ['dev','hold']:
 for group in ['text','table']:
  base=W/'runs'/(z+h)/group
  while not (base/"time.json").exists():time.sleep(4)
  out=W/'projection4'/(z+h)/group
  out.parent.mkdir(parents=True,exist_ok=True)
  subprocess.run([W/'join4/project',base/'md',out,'--furniture','--verify'],check=True)
  summary=json.loads((out/'summary.json').read_text())
  assert summary['count']==summary[('rich' if dest=='labels' else 'label')+'_hash_matches']
  for g in (['text_content','text_formatting'] if group=='text' else [group]):
   root=W/'runs'/(target+h)/g;d=root/'md';d.mkdir(parents=True,exist_ok=True)
   changed=0
   for k in paths(g,h):
    name=k+'.md'
    left=out/dest/name
    right=base/'md'/name
    os.link(left,d/name)
    changed+=int(left.read_bytes()!=right.read_bytes())
   print(target,h,g,changed,flush=True)
   while not (W/'runs'/(z+h)/g/'scores.json').exists():time.sleep(4)
   if not changed:shutil.copyfile(W/'runs'/(z+h)/g/'scores.json',root/'scores.json')
   else:score(target,h,g,prev=z)
