"""Check the locked source panel without opening any reader outputs."""
from collections import Counter
from pathlib import Path
import subprocess
import fitz
import grade
from generate import DIGEST,STYLES


def verify(root):
    grade.ROOT=root
    docs=grade.read(root/'truth.json',grade.LOCKS['truth.json'])
    proof=grade.read(root/'proof.json',grade.LOCKS['proof.json'])['designs']
    values=set()
    for doc in docs:
        key=doc['id']
        info=proof[key]
        raw,owner,cells=grade.source(doc,info)
        assert Counter(t['style'] for t in doc['targets'])==Counter(STYLES*3)
        for i,t in enumerate(doc['targets']):
            if t['role']=='amount':
                value=''.join(c for c in t['amount'] if c.isdigit())
                assert len(value)==9 and value not in values
                values.add(value)
            else:
                assert t['amount']=='-'
        path=root/'pdfs'/(key+'.pdf')
        with fitz.open(path) as pdf:
            page,=pdf
            pix=page.get_pixmap(dpi=144,colorspace=fitz.csGRAY)
            assert DIGEST(pix.samples)==info['fitz144']
            data=page.get_text('rawdict',flags=fitz.TEXT_INHIBIT_SPACES)
            chars=[ch for block in data['blocks'] for line in block.get('lines',[])
                   for span in line['spans'] for ch in span['chars']]
            for t in doc['targets']:
                l,y,r,b=t['cell']
                picked=[q for q in chars if l<q['origin'][0]<r and y<q['origin'][1]<b]
                assert ''.join(q['c'] for q in picked).replace(' ','')==t['amount']
                for q in picked:
                    x,h,u,v=q['bbox']
                    assert l<x<u<r and y<h<v<b
                    if q['c']!=' ':
                        assert min(pix.pixel(a,z)[0] for a in range(int(x*2),int(u*2))
                                   for z in range(int(h*2),int(v*2)))<160
        assert DIGEST(subprocess.check_output(['pdftoppm','-singlefile','-gray','-r','144',path]))==info['poppler144']
    assert len(values)==165
    print('Verified 165 distinct amounts plus 15 zero controls.')


if __name__=='__main__':
    import sys
    if not __debug__:
        raise ValueError('Enable assertions')
    verify(Path(sys.argv[1] if len(sys.argv)>1 else '.'))
