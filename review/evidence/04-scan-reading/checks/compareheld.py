"""Check Markdown identity across the last two commits. No individual output."""
from pathlib import Path
import hashlib,json
r={}
for reader,lft,rgt in [('paddle','clean','gold'),('tesseract','cleants','goldts')]:
 for h in ['dev','hold']:
  for g in ['text_content','text_formatting','table']:
   def hashes(z):
    return {p.name:hashlib.sha256(p.read_bytes()).hexdigest() for p in Path('runs',z+h,g,'md').glob('*.md')}
   a,b=hashes(lft),hashes(rgt)
   assert a.keys()==b.keys() and a
   r[reader+'_'+h+'_'+g]=dict(n=len(a),changed=sum(a[k]!=b[k] for k in a))
Path('deliver3/checks/final-output-comparison.json').write_text(json.dumps(r,indent=2))
