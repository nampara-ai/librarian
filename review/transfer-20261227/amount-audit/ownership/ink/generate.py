"""Build the sealed sign and line-break challenge with PyMuPDF."""
from pathlib import Path
import hashlib
import json
import random
import subprocess
import sys

import fitz

SEED = 721470037198
STYLES = ('stroke','stroke_far','above','below','currency','wrap','wrap_negative','plain','negative')
# Font, page width, height, columns, horizontal inset, vertical inset, point size.
PAGES = [
    ('helv',612,792,3,30,55,12),
    ('tiro',555,756,2,39,48,14),
    ('cobo',945,475,6,23,60,11),
    ('hebo',625,683,3,44,37,13),
    ('tibo',590,724,2,66,43,15),
    ('cour',876,467,6,34,48,10),
]


def digest(blob):
    return hashlib.sha256(blob).hexdigest()


def write_json(path, obj):
    b=(json.dumps(obj,sort_keys=True,separators=(',',':'))+'\n').encode()
    path.write_bytes(b)
    print(path.name,digest(b))


def edges(start, end, n, rng):
    step=(end-start)/n
    return [start]+[round(start+k*step+step*rng.uniform(-.08,.08),2)
                    for k in range(1,n)]+[end]


def populate(page, box, spec, size, font, align, rng, shade, stroke):
    left,top,right,bottom=box
    style,body=spec
    positive=style in ('plain','wrap')
    numeric=body if positive else '-'+body
    literal='-$'+body if style=='currency' else numeric
    vector=style in ('stroke','stroke_far')
    width=lambda s:fitz.get_text_length(s,fontname=font,fontsize=size)
    y=round((top+bottom)/2+.32*size+rng.uniform(-.18,.18)*size,3)
    mark=None
    parts=[]
    def anchor(w):
        padding=min((right-left-w)/2,rng.uniform(4,10))
        return round({'L':left+padding,'R':right-padding-w,'C':(left+right-w)/2}[align],3)
    def text(x,baseline,s):
        x,baseline=round(x,3),round(baseline,3)
        assert left+1 < x and x+width(s) < right-1
        assert top+1 < baseline-size and baseline+.32*size < bottom-1
        page.insert_text((x,baseline),s,fontname=font,fontsize=size,color=(0,0,0))
        parts.append(dict(x=x,y=baseline,text=s))
    tint=(.925,.947,.966) if shade else (1,1,1)
    page.draw_rect(box,color=(.28,.31,.36),fill=tint,width=stroke)
    if vector:
        length=round(size*rng.uniform(.42,.66),3)
        gap=size*(rng.uniform(1.4,2.5) if style=='stroke_far' else rng.uniform(.14,.35))
        x=anchor(length+gap+width(body))
        h=round(y-size*.295,3)
        thickness=round(size*rng.uniform(.075,.108),3)
        end=round(x+length,3)
        page.draw_line((x,h),(end,h),color=(0,0,0),width=thickness)
        mark=[x,h,end,thickness]
        text(end+gap,y,body)
    elif style in ('above','below'):
        direction=-1 if style=='above' else 1
        dy=size*rng.uniform(1.03,1.46)
        y-=direction*dy/2
        offset=width('-')+size*rng.uniform(.17,.71)
        x=anchor(offset+width(body))
        text(x,y+direction*dy,'-')
        text(x+offset,y,body)
    elif style in ('wrap','wrap_negative'):
        idx=numeric.index(rng.choice(['.',',']))+1
        first,last=numeric[:idx],numeric[idx:]
        leading=size*rng.uniform(1.16,1.46)
        x=anchor(max(width(first),width(last)))
        text(x,y-leading/2,first)
        text(x,y+leading/2,last)
    else:
        text(anchor(width(literal)),y,literal)
    target=dict(cell=box,amount=numeric,style=style)
    detail=dict(literal=literal,parts=parts,mark=mark,size=size,align=align,shade=shade)
    return target,detail


def inspect(data,targets,details):
    with fitz.open(stream=data,filetype='pdf') as doc:
        page,=doc
        traces=page.get_texttrace()
        paths=page.get_drawings()
        pix=page.get_pixmap(dpi=216,colorspace=fitz.csGRAY)
        def near(a,b):
            return abs(a-b)<.01
        def has_ink(left,top,right,bottom):
            return any(pix.pixel(x,y)[0]<120 for x in range(int(left*3),int(right*3))
                       for y in range(int(top*3),int(bottom*3)))
        assert len(traces)==sum(len(t['parts']) for t in details)
        assert len(paths)==18+sum(t['mark'] is not None for t in details)
        for i,(target,item) in enumerate(zip(targets,details,strict=True)):
            l,t,r,b=target['cell']
            for other in targets[:i]:
                x,y,u,v=other['cell']
                assert x>=r or u<=l or y>=b or v<=t
            assert any(op[0]=='re' and all(near(x,y) for x,y in zip(op[1],target['cell']))
                       for path in paths for op in path['items'])
            for part in item['parts']:
                matches=[trace for trace in traces if near(trace['chars'][0][2][0],part['x'])
                         and near(trace['chars'][0][2][1],part['y'])]
                trace,=matches
                assert ''.join(chr(c[0]) for c in trace['chars'])==part['text']
                for _,_,_,(a,h,c,d) in trace['chars']:
                    assert l<a<c<r and t<h<d<b
                    assert has_ink(a,h,c,d)
            joined=''.join(q['text'] for q in item['parts'])
            if item['mark']:
                x,y,end,w=item['mark']
                assert l<x<end<r and t<y<b
                assert any(op[0]=='l' and near(op[1].x,x) and near(op[1].y,y)
                           and near(op[2].x,end) and near(op[2].y,y) and near(path['width'],w)
                           for path in paths for op in path['items'])
                assert has_ink(x+.5,y-w,end-.5,y+w)
                joined='-'+joined
            assert joined==item['literal'] and joined.replace('$','')==target['amount']
        return digest(pix.samples)


def build(root):
    rng=random.Random(SEED)
    values=rng.sample(range(1000000,9945000),108)
    proof=dict(seed=SEED,documents={})
    truth=[]
    out=root/'pdfs'
    out.mkdir(parents=True)
    for i,(font,w,h,ncols,mx,my,base) in enumerate(PAGES):
        key=f'panel-{i+1:02d}'
        doc=fitz.open()
        page=doc.new_page(width=w,height=h)
        xs=edges(mx,w-mx,ncols,rng)
        ys=edges(my,h-my,18//ncols,rng)
        cells=[]
        details=[]
        styles=list(STYLES)*2
        rng.shuffle(styles)
        stroke=[.44,.78,1.1,.33,.64,.85][i]
        for j,style in enumerate(styles):
            row,col=divmod(j,ncols)
            box=[xs[col],ys[row],xs[col+1],ys[row+1]]
            n=values.pop()
            body=f'{n//100:,}.{n%100:02d}'
            align=['R','L','C'][(row+2*col+i)%3]
            size=round(base+rng.uniform(-.85,.8),2)
            shade=i in (1,3,5) and row%2==0
            target,detail=populate(page,box,(style,body),size,font,align,rng,shade,stroke)
            cells.append(target)
            details.append(detail)
        raw=doc.tobytes(garbage=4,deflate=True,no_new_id=True)
        doc.close()
        pix=inspect(raw,cells,details)
        path=out/(key+'.pdf')
        path.write_bytes(raw)
        pgm=subprocess.check_output(['pdftoppm','-r','144','-singlefile','-gray',path])
        proof['documents'][key]=dict(font=font,width=w,height=h,stroke=stroke,cells=details,
            sha256=digest(raw),fitz_gray_216=pix,poppler_pgm_144=digest(pgm))
        truth.append(dict(id=key,targets=cells))
    assert not values
    write_json(root/'truth.json',truth)
    write_json(root/'proof.json',proof)


if __name__=='__main__':
    if not __debug__:
        raise ValueError('Enable Python assertions')
    build(Path(sys.argv[1]))
