from perf import *
# All PDFs are parsed afresh. Reuse the prior aggregate only for byte-identical output sets.
def run(z,lib,prev,b,h,group):
 parse(z,b,lib,h,group)
 for g in (['text_formatting','text_content'] if group=='text' else [group]):
  dest=W/'runs'/(z+h)/g
  comp=W/'runs'/(prev+h)/g
  def hashes(d):
   return {p.name:hashlib.sha256(p.read_bytes()).hexdigest() for p in (d/'md').glob('*.md')}
  c,d=hashes(comp),hashes(dest)
  assert c.keys()==d.keys()
  n=sum(c[k]!=d[k] for k in c)
  print(z,h,g,len(c),'changed',n,flush=True)
  if n==0:
   shutil.copyfile(comp/'scores.json',dest/'scores.json')
  else:
   score(z,h,g,prev)
if __name__=='__main__':
 z,b,lib,prev=sys.argv[1:]
 for h in ('dev','hold'):
  for g in ('text','table'):
   run(z,lib,prev,b,h,g)
