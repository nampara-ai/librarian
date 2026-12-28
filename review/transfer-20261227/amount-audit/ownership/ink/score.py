"""Score one direct JSON file per document against complete printed values."""
from collections import Counter, defaultdict
from pathlib import Path
import json
import sys


def score(labels, directory):
    counts=defaultdict(Counter)
    errors=[]
    positions=[]
    for doc in labels:
        output=json.loads((directory/(doc['id']+'.json')).read_bytes())
        page,=output['pages']
        if page['skipped'] or page['readable_runs'] != len(page['unchanged'])+len(output['findings']):
            raise ValueError((doc['id'],'incomplete audit'))
        assigned=defaultdict(list)
        seen=set()
        for read in page['unchanged']+output['findings']:
            box=read['bbox']
            cx,cy=box['x']+box['w']/2,box['y']+box['h']/2
            owners=[i for i,t in enumerate(doc['targets']) for x,y,a,b in [t['cell']]
                    if x<=cx<a and y<=cy<b]
            if len(owners)!=1:
                raise ValueError((doc['id'],'unowned read',read))
            left,top,right,bottom=doc['targets'][owners[0]]['cell']
            if not (left<=box['x'] and box['x']+box['w']<=right and
                    top<=box['y'] and box['y']+box['h']<=bottom):
                raise ValueError((doc['id'],'crossing reading', read))
            cell=read['cell']
            members=cell['indices']
            signs=[v for v,ch in zip(members,read['proposed'],strict=True) if ch in '+-()']
            if (len(set(members)) != len(members) or seen.intersection(members)
                    or signs != cell['sign_indices']):
                raise ValueError((doc['id'],'invalid indices',read))
            seen.update(members)
            assigned[owners[0]].append(read['proposed'])
        for i,t in enumerate(doc['targets']):
            observed=assigned[i]
            accepted=[t['amount']]
            if t['style']=='currency':
                accepted.append('-$'+t['amount'][1:])
            if not observed:
                state='withheld'
            elif len(observed)==1 and observed[0] in accepted:
                state='exact'
            else:
                state='wrong'
                errors.append(dict(id=doc['id'],index=i,style=t['style'],expected=t['amount'],observed=observed))
            positions.append([doc['id'],i,t['style'],state,observed])
            counts[t['style']][state]+=1
            counts['all'][state]+=1
    return dict(counts=counts,errors=errors,positions=positions)


if __name__=='__main__':
    truth=json.loads(Path(sys.argv[1]).read_bytes())
    print(json.dumps(score(truth,Path(sys.argv[2])),indent=2,sort_keys=True))
