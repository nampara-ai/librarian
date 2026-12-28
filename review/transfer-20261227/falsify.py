"""Secondary checks for accidental matches. Permute two distinct answers or a sign."""
import copy, json, collections, functools
from pathlib import Path
import score as s
s.clean=functools.lru_cache(8192)(s.clean)
def measure(run,g):
    total=collections.Counter()
    for r in json.loads((Path(g)/'truth.json').read_text()):
        text,tables,tier=s.extract(g,r,run)
        grids=list(s.rows(tables))
        for label,v,w in r['rows']:
            if v==w:continue
            total['eligible']+=1
            def check(a,b):
                return s.rowcheck(r,label,[a,b],[],grids,False)['period']
            true=check(v,w)
            rev=check(w,v)
            wrong_v=check(v.strip('()-') if v.startswith(('(','-')) else '-'+v,w)
            wrong_w=check(v,w.strip('()-') if w.startswith(('(','-')) else '-'+w)
            total['period']+=true
            total['swapped']+=rev
            total['both_orders']+=rev*true
            total['reversed_signs']+=wrong_w+wrong_v
            total['both_signs']+=true*(wrong_w+wrong_v)
    return dict(total)
def main():
    out={}
    for rev in ('24a91c8-replay','e706772-replay','894abf5-fast','894abf5-layout','894abf5-standard'):
        for g in ('sliceofficial','slicefinance'):
            if (Path('out')/rev/g/'receipt.json').exists():out[rev+' '+g]=measure(rev,g)
    print(json.dumps(out,indent=2))
if __name__=='__main__':main()
