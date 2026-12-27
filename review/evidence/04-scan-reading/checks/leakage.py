from pathlib import Path
import hashlib,re,json,sys,unicodedata,collections
sys.path.insert(0,'librarian/tools/bench')
from parsebench import half,document
def check(g):
 ps={Path(json.loads(l)['pdf']) for l in Path('pbdata',g+'.jsonl').read_text().splitlines()}
 groups={h:sorted(p for p in ps if half(p)==h) for h in ['dev','hold']}
 def md(p):
  return (Path('runs','current'+half(p),g,'md',p.stem+'.md')).read_text()
 def signature(p):
  s=unicodedata.normalize('NFKC',re.sub(r'<!--.*?-->|<[^>]*>',' ',md(p),flags=re.S)).casefold()
  w=re.findall(r'\w+',re.sub(r'\d+','0',s))
  if len(w)<40:return set()
  return set(hash(' '.join(w[i:i+5])) for i in range(len(w)-4))
 a,b=groups.values();x=list(map(signature,a));y=list(map(signature,b))
 samehash=lambda p:hashlib.sha256((Path('pbdata')/p).read_bytes()).hexdigest()
 seen=set(map(samehash,a))
 overlap=sum(any(len(u&v)>=.8*len(u|v) for v in x if v and .8*len(u)<=len(v)<=1.25*len(u)) for u in y if u)
 return dict(dev=len(a),hold=len(b),ids_in_both=len(set(map(document,a))&set(map(document,b))),identical_pdfs_in_hold=sum(samehash(p)in seen for p in b),hold_with_at_least_40_tokens=sum(map(bool,y)),hold_similar_after_masking_numbers=overlap)
print(json.dumps({g:check(g) for g in ['table','text_formatting','text_content']},indent=2))
