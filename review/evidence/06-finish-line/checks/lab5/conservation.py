"""Compare literal Markdown character inventories. No titles or source identifiers are written."""
from collections import Counter
from pathlib import Path
import json
import re
import unicodedata

def scan(folder):
    return {p.name:p for p in folder.glob('*.md')}

def check(a,b):
    old,new=scan(a),scan(b)
    assert len(old) and old.keys()==new.keys()
    r=dict(inputs=len(old),changed=0,different_ordered_alnum=0,different_alnum_count=0,
           different_digit_count=0,different_numeric_tokens=0)
    def fields(s):
        return Counter(re.findall(r'[-+−]?(?:[$£€¥])?\d+(?:[.,:/]\d+)*(?:%)?',s))
    for name,path in old.items():
        left,right=path.read_bytes(),new[name].read_bytes()
        if left==right:continue
        r['changed']+=1
        left,right=(unicodedata.normalize('NFKC',v.decode()) for v in (left,right))
        a,b=(''.join(c for c in v if c.isalnum()) for v in (left,right))
        r['different_ordered_alnum']+=int(a!=b)
        r['different_alnum_count']+=int(Counter(a)!=Counter(b))
        r['different_digit_count']+=int(Counter(filter(str.isdigit,a))!=Counter(filter(str.isdigit,b)))
        r['different_numeric_tokens']+=int(fields(left)!=fields(right))
    return r

stats={}
for k in ['librarian','paddle','multilingual']:
    stats['dp-'+k]=check(*(Path('od-'+t)/'predictions'/k/'markdown' for t in ('safe','race')))
for k in ['recover','recoverfast','polyfinal','recoverrich']:
    for split in ['dev','hold']:
        for group in ['text','table']:
            base=Path('lab5/outputs')/(k+split)/group
            stats['pb-'+k+'-'+split+'-'+group]=check(base/'previous',base/'race')
for k in ['native','bare','rendered']:
    base=Path('lab5/blind')/k
    stats['fresh-'+k]=check(Path('newhold5')/(k+'-baseline')/'md',base/'md')
Path('lab5/conservation.json').write_text(json.dumps(stats,indent=2))
for group in ['dp','pb','fresh']:
    t=Counter()
    for k,v in stats.items():
        if k.startswith(group):t.update(v)
    print(group,dict(t))
