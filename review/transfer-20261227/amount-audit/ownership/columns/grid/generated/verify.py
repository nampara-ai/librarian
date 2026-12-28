"""Verify the sealed source panel. Never opens reader output."""
from collections import Counter, defaultdict
from pathlib import Path
import json
import re
import subprocess
import sys
import fitz
import grade
from generate import ARMS, digest


def commands(payload,info,height):
    # Check that the literal-space controls actually use one Tj per row.
    records=[]
    for line in payload.decode('cp1252').splitlines():
        if not line.startswith('0 g BT /N '):
            continue
        match=re.fullmatch(r'0 g BT /N ([0-9.]+) Tf ([0-9.]+) ([0-9.]+) Td \((.*)\) Tj ET',line)
        assert match
        pt,x,y,text=match.groups()
        assert float(pt)==info['size']
        records.append([float(x),round(height-float(y),3),re.sub(r'\\([()\\])',r'\1',text)])
    assert records==info['objects']
    return records


def grid_chars(records,step):
    placed={}
    for x,y,s in records:
        for i,c in enumerate(s):
            key=(round(x+step*i,3),y)
            assert key not in placed
            placed[key]=c
    return placed


def verify_objects(mode,info,objects):
    step=info['size']*.6
    cells=[[x,y,s] for [(s,x,y)] in info['parts']]
    if mode=='row':
        assert len(objects)==len({y for _,y,_ in cells})
        assert all(sum(y==a for _,a,_ in cells)>1 for _,y,_ in objects)
    if mode=='trimmed':
        assert objects==[[x+(len(s)-len(s.lstrip()))*step,y,s.strip()]
                         for x,y,s in cells if s.strip()]
    if mode=='cells':
        assert objects==cells
    if mode=='shuffle':
        assert sorted(objects)==sorted(cells) and objects!=cells
    if mode=='scatter':
        assert len(objects)>len(cells)
        assert all(len(s.split())<=1 for _,_,s in objects)
    expected=grid_chars(cells,step)
    got=grid_chars(objects,step)
    if mode=='trimmed':
        expected={pos:c for pos,c in expected.items() if c!=' '}
        got={pos:c for pos,c in got.items() if c!=' '}
    assert expected==got


def geometry(page,doc,info):
    ruled=[]
    for draw in page.get_drawings():
        if draw['type']=='s':
            assert draw['width']>0 and draw['stroke_opacity']==1
            op,=draw['items']
            assert op[0]=='re'
            ruled.append(list(op[1]))
    targets=doc['targets']
    assert ruled==[t['cell'] for t in targets] and all(info['ruled'])
    blocks=page.get_text('rawdict', flags=fitz.TEXT_INHIBIT_SPACES)['blocks']
    chars=[ch for block in blocks for line in block.get('lines',[])
           for span in line['spans'] for ch in span['chars'] if not ch['c'].isspace()]
    groups=[]
    pix=page.get_pixmap(dpi=144,colorspace=fitz.csGRAY)
    raster=pix.samples
    for i,t in enumerate(targets):
        left,top,right,bottom=t['cell']
        for other in targets[:i]:
            a,b,u,v=other['cell']
            assert a>=right or u<=left or b>=bottom or v<=top
        selected=[c for c in chars if left<c['origin'][0]<right and top<c['origin'][1]<bottom]
        assert ''.join(c['c'] for c in selected)==t['amount']==t['metadata']
        assert t['absent']==(t['amount']=='') and not t['ambiguous']
        for c in selected:
            l,y,r,b=c['bbox']
            assert left<l<r<right and top<y<b<bottom
            assert any(min(raster[h*pix.width+int(l*2):h*pix.width+int(r*2)])<135
                       for h in range(int(y*2),int(b*2)))
        groups.append(selected)
    assert digest(raster)==info['fitz144']
    return groups


def tally(targets,groups):
    counts=Counter()
    for i,t in enumerate(targets):
        counts[t['role']]+=1
        if t['style'] not in ('lead_far','trail_far','plus_far','lead_unit','trail_unit'):
            continue
        mark,=[c for c in groups[i] if c['c'] in '+-']
        x,_,u,_=mark['bbox']
        def gap(group):
            return min((max(0,q['bbox'][0]-u,x-q['bbox'][2]) for q in group
                        if q['c'].isdigit()),default=float('inf'))
        l,h,r,b=t['cell']
        near=min((gap(groups[j]) for j,other in enumerate(targets)
                  for a,y,z,v in [other['cell']] if (a==r or z==l) and y==h and v==b),
                 default=float('inf'))
        assert gap(groups[i])!=near
        counts['detached']+=1
        if near<gap(groups[i]):
            counts['nearer_other']+=1
    return counts


def verify(folder):
    grade.ROOT=folder
    docs=grade.read(folder/'truth.json',grade.LOCKS['truth.json'])
    proof=grade.read(folder/'proof.json',grade.LOCKS['proof.json'])['designs']
    assert {d['id'] for d in docs}==set(proof)=={p.stem for p in (folder/'pdfs').glob('*.pdf')}
    assert len(docs)==20
    layouts=defaultdict(list)
    for d in docs:
        layouts[d['design']].append(d)
    assert len(layouts)==4
    counts=Counter()
    amounts=set()
    for family,versions in layouts.items():
        assert {d['mode'] for d in versions}==set(ARMS)
        reference=versions[0]['targets']
        assert len(reference)==36
        images=set()
        for d in versions:
            key=d['id']
            info=proof[key]
            assert d['targets']==reference
            grade.source(d,info)
            path=folder/'pdfs'/(key+'.pdf')
            with fitz.open(path) as pdf:
                page,=pdf
                payload=pdf.xref_stream(page.get_contents()[0])
                assert digest(payload)==info['stream']
                verify_objects(d['mode'],info,commands(payload,info,page.rect.height))
                groups=geometry(page,d,info)
            pgm=subprocess.check_output(['pdftoppm','-singlefile','-gray','-r','144',path])
            assert digest(pgm)==info['poppler144']
            images.add((info['fitz144'],info['poppler144']))
            if d['mode']=='row':
                counts.update(tally(reference,groups))
                for t in reference:
                    if t['role']=='amount':
                        value=''.join(c for c in t['amount'] if c.isdigit())
                        assert len(value)==10 and value not in amounts
                        amounts.add(value)
        assert len(images)==1
    assert len(amounts)==108
    print(json.dumps(counts,sort_keys=True))


if __name__=='__main__':
    if not __debug__:
        raise ValueError('Enable Python assertions')
    verify(Path(sys.argv[1] if len(sys.argv)>1 else '.'))
