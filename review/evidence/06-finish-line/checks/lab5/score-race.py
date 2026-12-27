from pathlib import Path
import json,os,sys,subprocess,hashlib,statistics
from collections import Counter
def read(p):return json.loads(p.read_bytes())
def digest(d):
 return {p.name:hashlib.sha256(p.read_bytes()).hexdigest() for p in d.glob('*.md')}
w=Path.cwd()
out=w/'lab5'
data={}
for profile in ('recover','recoverfast','polyfinal','recoverrich'):
 for h in ('dev','hold'):
  for group,key in [('text_formatting','semantic_formatting'),('text_content','content_faithfulness'),('table','grits_trm_composite')]:
   base=w/'runs'/(profile+h)/group
   src=out/'outputs'/(profile+h)/('table' if group=='table' else 'text')
   a=digest(base/'md')
   b=digest(src/'previous')
   c=digest(src/'race')
   assert a.keys()<=b.keys() and b.keys()==c.keys(),(profile,h,group,len(a),len(b),len(c))
   miss=sum(a[k]!=b[k] for k in a)
   n=sum(a[k]!=c[k] for k in a)
   print(profile,h,group,'old discrepancies',miss,'changed',n,flush=True)
   stat=read(base/'scores.json')
   assert stat['n']==len(a)
   if n:
    path=out/f'race-{profile}-{h}-{group}.json'
    subprocess.run([w/'pbeval/venv/bin/python','lab5/pbeval5.py',h,group,src,'race'],env={**os.environ,'REFERENCE':profile,'REPORT':str(path)},check=True)
    r=read(path)['race'][key]
   else:
    r=dict(n=stat['counts'][key],score=stat['summary'][key],delta=0,improved=0,lower=0)
   r.update(previous=stat['summary'][key],cases=len(a),previous_mismatches=miss,changed=n)
   data.setdefault(profile,{}).setdefault(group,{})[h]=r
   if h=='hold':
    parts=list(data[profile][group].values())
    tot=sum(v['n']for v in parts)
    full={k:sum(v[k]*v['n']for v in parts)/tot for k in ('previous','score','delta')}
    full.update({k:sum(v[k]for v in parts)for k in ('n','improved','lower','cases','previous_mismatches','changed')})
    print(group,full,flush=True)
    data[profile][group]['full']=full
   (out/'race-pb.json').write_text(json.dumps(data,indent=2))
