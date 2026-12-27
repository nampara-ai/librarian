from pathlib import Path
import json,re,sys,collections
out=Path('geom5')
truth=json.loads((out/'truth.json').read_text())
for group in sorted(set(v['case']for v in truth.values())):
 for stage in ['initial',sys.argv[1]]:
  total=matched=n=exact=0
  for k,v in truth.items():
   if v['case']!=group:continue
   md=(out/stage/(k+'.md')).read_text();titles=re.findall('^#{1,6} +(.+)',md,re.M)
   total+=len(v['headings']);matched+=sum(t in titles for t in v['headings']);n+=len(titles);exact+=int(v['headings']==titles)
  print(group,stage,'exact pages',exact,'tp',matched,'truth',total,'found',n)
