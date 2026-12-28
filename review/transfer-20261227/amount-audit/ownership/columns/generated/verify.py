"""Recheck the locked source pages, physical columns, mapped text and sign distances."""
from collections import Counter, defaultdict
from decimal import Decimal
from hashlib import sha256
import json
from pathlib import Path
import subprocess
import sys

import fitz

TRUTH='d900d9fab5f575dabd627103c506d11fd6efa27597a498cc939db7dd44c659b4'
PROOF='5ffe2dbbe67138167f845e99b7a211eb7ce16891a14b0e51a0142e897eaa60cd'


def digest(b):
    return sha256(b).hexdigest()


def values(docs,proof):
    for doc in docs:
        if doc.get('mode','clean')!='clean':
            continue
        for t in doc['targets']:
            v=t['amount'].strip('()$+-')
            if not v:
                continue
            if 'design' in doc and proof['designs'][doc['design']]['locale']=='EU':
                v=v.translate(str.maketrans(',.','.,'))
            yield Decimal(v.replace(',',''))


def center_in(c,bounds):
    l,t,r,b=bounds
    x,y,u,v=c['bbox']
    return l<=(x+u)/2<r and t<=(y+v)/2<b


def check_lines(page,targets,desc):
    lines=[]
    for path in page.get_drawings():
        assert path['type']=='s' and path['stroke_opacity']==1 and path['width']>0
        for op,a,b in path['items']:
            assert op=='l'
            lines.append((a.x,a.y,b.x,b.y))
    for i,t in enumerate(targets):
        l,y,r,b=t['cell']
        x,h,u,v=t['rect']
        assert 0<l<x<u<r<540 and 0<y<h<v<b<720
        for prev in targets[:i]:
            a,g,c,d=prev['cell']
            assert a>=r or c<=l or g>=b or d<=y
        ruled=desc['ruled'][i]
        for e in (l,r):
            assert any(x==u==e and h<=y and v>=b for x,h,u,v in lines)==ruled
        for e in (y,b):
            assert any(h==v==e and x<=l and u>=r for x,h,u,v in lines)==ruled
        for x,h,u,v in lines:
            assert not (l<x<r and h<b and v>y and x==u)
            assert not (y<h<b and x<r and u>l and h==v)


def check_raster(page,groups,targets):
    raster=page.get_pixmap(dpi=288,colorspace=fitz.csGRAY)
    for chars,t in zip(groups,targets,strict=True):
        if t['absent']:
            blank=page.get_pixmap(clip=fitz.Rect(t['rect']),dpi=144,colorspace=fitz.csGRAY)
            assert min(blank.samples)==255
        for c in chars:
            x,y,u,v=c['bbox']
            assert min(raster.pixel(i,j)[0] for i in range(int(4*x)+1,int(4*u))
                       for j in range(int(4*y)+1,int(4*v)))<120


def check_distances(doc,groups,desc,counts):
    tracks=defaultdict(list)
    for i,t in enumerate(doc['targets']):
        style=t['style']
        if not (style.endswith('detached') or (t['ambiguous'] and '-' in t['amount'])):
            continue
        mark,=[c for c in groups[i] if c['c']=='-']
        x,_,u,_=mark['bbox']
        def distance(other):
            a,_,b,_=other['bbox']
            return max(0,x-b,a-u)
        left,right=t['cell'][0::2]
        neighbors=[g for g,q in zip(groups,doc['targets'],strict=True)
                   if q['cell'][1::2]==t['cell'][1::2]]
        if t['ambiguous']:
            assert abs((x+u)/2-278)<.01
            digits=[c for chars in neighbors for c in chars if c['c'].isdigit()]
            left_gap=min(distance(c) for c in digits if c['bbox'][2]<x)
            right_gap=min(distance(c) for c in digits if c['bbox'][0]>u)
            assert abs(left_gap-right_gap)<.01
            counts['neutral_tie']+=1
            continue
        own=min(distance(c) for c in groups[i] if c['c'].isdigit())
        neighbor=min((distance(c) for g in neighbors if g is not groups[i] for c in g
                      if c['c'].isdigit() and abs(c['origin'][1]-mark['origin'][1])<.05),
                     default=float('inf'))
        tracks[desc['lane'][i]].append((x+u)/2)
        group='ruled' if desc['ruled'][i] else 'open'
        if neighbor==float('inf'):
            counts[group+'_no_aligned_digit']+=1
        elif neighbor<own:
            counts[group+'_nearer_other']+=1
        else:
            counts[group+'_nearer_own']+=1
    for track in tracks.values():
        assert max(track)-min(track)<.01


def check_page(path,doc,desc,reference,distances):
    mode=doc['mode']
    info=desc['files'][mode]
    assert doc['id']==info['id'] and digest(path.read_bytes())==info['sha256']
    with fitz.open(path) as pdf:
        page,=pdf
        assert digest(pdf.xref_stream(page.get_contents()[0]))==desc['content']
        assert digest(page.get_pixmap(dpi=144,colorspace=fitz.csGRAY).samples)==desc['images']['fitz_gray']
        check_lines(page,doc['targets'],desc)
        data=page.get_text('rawdict',flags=fitz.TEXT_INHIBIT_SPACES)
        chars=[c for block in data['blocks'] for line in block.get('lines',[])
               for span in line['spans'] for c in span['chars']]
        groups=[]
        for i,(t,ref) in enumerate(zip(doc['targets'],reference,strict=True)):
            assert all(t[key]==ref[key] for key in t if key!='metadata')
            assert t['absent']==(t['style']=='missing')==(t['amount']=='')
            assert (t['style']=='dash')==(t['amount']=='-')
            selected=[c for c in chars if center_in(c,t['cell'])]
            assert selected==[c for c in chars if center_in(c,t['rect'])]
            groups.append(selected)
            for c in selected:
                x,y,u,v=c['bbox']
                l,h,r,b=t['cell']
                assert l<=x<u<=r and h<=y<v<=b
            text=''.join(c['c'] for c in selected)
            table=info['maps'][desc['weight'][i]]
            assert text==t['amount'].translate(str.maketrans(table))
            assert text.replace(' ','')==t['metadata']
            offset=0
            for x,y,n in desc['parts'][i]:
                a,b=selected[offset]['origin']
                assert abs(x-a)<.01 and abs(y-b)<.01
                assert all(abs(ch['origin'][1]-y)<.01 for ch in selected[offset:offset+n])
                offset+=n
            assert offset==len(selected)
        if mode=='clean':
            check_raster(page,groups,doc['targets'])
            check_distances(doc,groups,desc,distances)
    pgm=subprocess.check_output(['pdftoppm','-singlefile','-gray','-r','144',path])
    assert digest(pgm)==desc['images']['poppler_pgm']


def verify(root,prior):
    t,p=[(root/file).read_bytes() for file in ('truth.json','proof.json')]
    assert digest(t)==TRUTH and digest(p)==PROOF
    docs,proof=json.loads(t),json.loads(p)
    refs={d['design']:d['targets'] for d in docs if d['mode']=='clean'}
    assert len(refs)==7 and len(docs)==49
    assert len({d['id'] for d in docs})==49
    assert {d['id'] for d in docs}=={p.stem for p in (root/'pdfs').glob('*.pdf')}
    nums=list(values(docs,proof))
    assert len(nums)==len(set(nums))==144
    for path in prior:
        old,details=[json.loads((path/file).read_bytes()) for file in ('truth.json','proof.json')]
        assert set(nums).isdisjoint(values(old,details)),path
    distances,changed,source=Counter(),Counter(),Counter()
    for doc in docs:
        design,name=doc['design'],doc['id']
        desc=proof['designs'][design]
        check_page(root/'pdfs'/(name+'.pdf'),doc,desc,refs[design],distances)
        for target in doc['targets']:
            changed[doc['mode']]+=target['amount']!=target['metadata']
            if doc['mode']=='clean':
                group='absent' if target['absent'] else 'dash' if target['amount']=='-' else 'number'
                source[('ambiguous_' if target['ambiguous'] else 'ordinary_')+group]+=1
    assert sum(source.values())==180
    assert sum(changed.values())==858
    assert distances=={'neutral_tie':9,'ruled_nearer_other':10,'open_nearer_other':8,
                       'ruled_no_aligned_digit':8,'open_no_aligned_digit':10}
    print(json.dumps(dict(source=source,changed=changed,distances=distances),sort_keys=True))


if __name__=='__main__':
    if not __debug__:
        raise ValueError('Enable assertions')
    verify(Path(sys.argv[1] if len(sys.argv)>1 else '.'),map(Path,sys.argv[2:]))
