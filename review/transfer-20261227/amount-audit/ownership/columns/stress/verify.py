from collections import Counter
from decimal import Decimal
from pathlib import Path
import json,sys,subprocess
import fitz
from generate import digest,DASH

TRUTH='40ea646a360c216ddcd36c86f09f36c719ddfe9362626bedbf0a47cb248b2abc'
PROOF='00e20e3725162ec0a9c8001335b1acd07de3d3cf1231ce10d4f81ea5c15c39dc'


def signed(s):
    if s in ('',DASH):
        return None
    negative=s.startswith(('-','(')) or s.endswith('-')
    return Decimal(s.strip('()+-%').replace(',',''))*(-1 if negative else 1)


def verify(root):
    t,p=[(root/f).read_bytes() for f in ['truth.json','proof.json']]
    assert digest(t)==TRUTH and digest(p)==PROOF
    data=json.loads(t)
    source=json.loads(p)['designs']
    assert len(data)==len(source)==6
    amounts=set()
    rates=set()
    total=Counter()
    for d in data:
        info=source[d['design']]
        path=root/'pdfs'/(d['id']+'.pdf')
        assert digest(path.read_bytes())==info['sha256']
        assert len(d['targets'])==36
        with fitz.open(path) as pdf:
            page,=pdf
            pix=page.get_pixmap(dpi=144,colorspace=fitz.csGRAY)
            assert digest(pix.samples)==info['fitz144']
            text=page.get_text('rawdict',flags=fitz.TEXT_INHIBIT_SPACES)
            chars=[c for b in text['blocks'] for l in b.get('lines',[]) for s in l['spans'] for c in s['chars']]
            for i,target in enumerate(d['targets']):
                l,t,r,b=target['cell']
                def inside(c):
                    a,y,u,v=c['bbox']
                    return l<(a+u)/2<r and t<(y+v)/2<b
                assigned=[c for c in chars if inside(c)]
                raw=''.join(c['c'] for c in assigned)
                assert raw==target['amount']==target['metadata'],(d['id'],i,raw,target)
                assert target['absent']==(raw=='')
                for ch in assigned:
                    x,y,u,v=ch['bbox']
                    assert l<x<u<r and t<y<v<b
                    assert min(pix.pixel(a,z)[0] for a in range(int(x*2),int(u*2))
                               for z in range(int(y*2),int(v*2)))<160
                total[target['style']]+=1
                total['ambiguous']+=target['ambiguous']
                n=signed(raw)
                if n is not None:
                    items=rates if i%3==2 else amounts
                    assert abs(n) not in items
                    items.add(abs(n))
            for i,description in enumerate(info['rows']):
                a,b,c=[signed(t['amount']) for t in d['targets'][3*i:3*i+3]]
                if b is not None and c is not None:
                    label=description['economic_link']
                    if label=='computed':
                        assert round(100*b/a,2)==c
                    total[label+('_agree' if b*c>0 else '_oppose')]+=1
        pgm=subprocess.check_output(['pdftoppm','-singlefile','-gray','-r','144',path])
        assert digest(pgm)==info['poppler144']
    print(len(amounts),len(rates),total)


if __name__=='__main__':
    if not __debug__:
        raise ValueError('Enable Python assertions')
    verify(Path(sys.argv[1] if len(sys.argv)>1 else '.'))
