"""Post-freeze aggregate attribution. Do not publish any case identifiers."""
from perf import *
def digest(d):return {p.name:hashlib.sha256(p.read_bytes()).digest()for p in d.glob('*.md')}
out={}
for h in ['hold','dev']:
 g='text_formatting';z='reconstructed'
 dst=W/'runs'/(z+h)/g;dst.mkdir(parents=True,exist_ok=True)
 for tag in ['gold','recover']:
  d=W/'runs'/(tag+h)/'text'/'md';base=dst/tag
  if not base.exists():subprocess.run([W/'join4/project',d,base,'--furniture','--verify','--rebuild'],stdout=subprocess.PIPE,check=True)
  x=digest(base/'labels');y=digest(base/'rebuilt-labels')
  assert x.keys()==y.keys()
  print(h,tag,len(x),sum(x[i]!=y[i]for i in x),flush=True)
  if tag=='recover':assert x==y
 if not (dst/'md').exists():(dst/'md').symlink_to(dst/'gold'/'rebuilt-labels')
 score(z,h,g,'oldlabels')
 def summary(t):
  a=json.loads((W/'runs'/(t+h)/g/'scores.json').read_text())
  return {k:v for k,v in a['summary'].items()if k in ('normalized_title_accuracy','normalized_text_styling','semantic_formatting')}
 out[h]={v:summary(v)for v in ['oldlabels',z,'recover']}
 Path('format_layers.json').write_text(json.dumps(out,indent=2))
