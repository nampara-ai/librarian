"""Table-only metrics for scan crops. Use bottom-most nonempty column label from the marked header."""
from pathlib import Path
import hashlib,html,itertools,re,sys,unicodedata
from collections import Counter,defaultdict
from bs4 import BeautifulSoup
P=Path(__file__).resolve().parent
W=P.parent
sys.path.insert(0,str(W/'librarian/tools/bench'))
import score
def sha(path):
 with open(path,'rb') as f:return hashlib.file_digest(f,'sha256').hexdigest()
def normalized(t):
 t=unicodedata.normalize('NFKC',t).casefold().replace('−','-').replace('–','-')
 return re.sub(r'[\s*_\x60\u200b\xad]+','',t)
def key(t):return ''.join(x for x in normalized(t) if x.isalnum())
def numeric(t):return bool(re.fullmatch(r'[<>≤≥~≈=]?\(?[-+±]?[\$£€]?(?:\d[\d,]*\.?\d*|\.\d+)%?\)?',t))
def decode(tab):
 rows=tab.find_all('tr')
 n=len(rows); h=0
 used={};cells=[]
 for i,row in enumerate(rows):
  j=0
  if row.find_parent('thead') or (row.find('th') and not row.find('td')):h=max(h,i+1)
  for c in row.find_all(['td','th']):
   while (i,j) in used:j+=1
   r=int(c.get('rowspan',1)); t=int(c.get('colspan',1))
   if not (1<=r<=n-i and 1<=t<=128-j):raise ValueError('invalid_span')
   text=normalized(html.unescape(c.get_text('',strip=True)))
   cells.append((i,j,r,t,text))
   for a in range(i,i+r):
    for b in range(j,j+t):
     if (a,b) in used:raise ValueError('overlap')
     used[a,b]=text
   j+=t
 if not used:raise ValueError('empty')
 w=max(c for r,c in used)+1
 return dict(rows=n,cols=w,header=h or 1,grid=used,cells=cells)
def html_grid(t):
 parts=['<table>']
 for i in range(t['rows']):
  parts.append('<tr>')
  for a,j,r,b,x in t['cells']:
   if a==i:
    parts.append(f'<td rowspan="{r}" colspan="{b}">'+html.escape(x)+'</td>')
  parts.append('</tr>')
 return ''.join(parts)+'</table>'
def features(t):
 vals=defaultdict(Counter)
 rowvals=defaultdict(list); colvals=defaultdict(list)
 for i,j,r,b,v in t['cells']:
  if v:vals['cell'][v]+=1
  if not numeric(v):continue
  vals['number'][v]+=1
  rowvals[i].append(v);colvals[j].append(v)
  if i<t['header'] or j==0 or r*b!=1:continue
  label=key(t['grid'].get((i,0),''))
  heading=next((s for k in reversed(range(t['header'])) if (s:=key(t['grid'].get((k,j),'')))), '')
  if label and heading:vals['number_at_label_pair'][label,heading,v]+=1
 for field,data in [('same_row',rowvals),('same_col',colvals)]:
  for arr in data.values():vals[field].update(itertools.combinations(sorted(arr),2))
 return vals
