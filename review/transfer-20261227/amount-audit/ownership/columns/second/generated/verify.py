"""Check intact source PDFs independently of any extraction reader under test."""
from collections import Counter
from decimal import Decimal
import json,sys,subprocess
from pathlib import Path
import fitz
from generate import digest, DASH, SHORT

TRUTH='ca1cef499e4fa373f3003bf84e801cc5603bb3c18f48c43e31f3ab2d0e1bfe12'
PROOF='aad56366ce5d86e458ae3df1b5662d73e20d039cfc9783e364f67633a2380fc0'


def magnitude(token,currency,notation):
    text=token.replace(currency,'').strip('+-()')
    if notation in ('EU','FR'):
        text=text.replace('.','').replace(',','.')
    else:
        text=text.replace(',','').replace(chr(8217),'')
    return Decimal(text)


def cells_on_page(page,entry,proof,counts,magnitudes):
    details=page.get_text('rawdict',flags=fitz.TEXT_INHIBIT_SPACES)
    chars=[ch for block in details['blocks'] for line in block.get('lines',[])
           for span in line['spans'] for ch in span['chars']]
    pix=page.get_pixmap(dpi=144,colorspace=fitz.csGRAY)
    assert digest(pix.samples)==proof['fitz144']
    lines=[]
    for path in page.get_drawings():
        if path['type']=='s':
            for command,a,b in path['items']:
                assert command=='l'
                lines.append((a.x,a.y,b.x,b.y))
    for i,t in enumerate(entry['targets']):
        role=t['role']
        counts[role]+=1
        l,y,r,b=t['cell']
        a,h,u,v=t['rect']
        assert 0<l<a<u<r<page.rect.width and 0<y<h<v<b<page.rect.height
        for other in entry['targets'][:i]:
            x,j,z,k=other['cell']
            assert x>=r or z<=l or j>=b or k<=y
        if proof['ruled'][i]:
            for edge in (l,r):
                assert any(x==z==edge and j<=y and k>=b for x,j,z,k in lines)
            for edge in (y,b):
                assert any(j==k==edge and x<=l and z>=r for x,j,z,k in lines)
        elif i%4:
            # Compare neighboring fills well above the text baseline.
            assert abs(pix.pixel(int(l*2)-4,int(y*2)+5)[0]-
                       pix.pixel(int(l*2)+4,int(y*2)+5)[0])>=3
        assigned=[q for q in chars if l<=q['origin'][0]<r and y<=q['origin'][1]<b]
        text=''.join(q['c'] for q in assigned)
        assert text==''.join(p[0] for p in proof['parts'][i])
        assert text.replace(' ','')==t['amount']==t['metadata']
        assert t['absent']==(role=='missing')==(text=='')
        assert (role=='zero')==(text=='-')
        assert (role=='placeholder')==(text in [DASH,SHORT])
        if role=='amount':
            value=magnitude(t['amount'],proof['currency'],proof['notation'])
            assert value not in magnitudes
            magnitudes.add(value)
            if t['style']=='spaced_minus_currency':
                assert text.startswith('- '+proof['currency'])
            if t['style']=='detached_minus_currency':
                assert [p[0] for p in proof['parts'][i]][:2]==['-',proof['currency']]
        if role=='zero' and i%4<3 and entry['targets'][i+1]['style']=='plain':
            counts['zero_before_plain']+=1
        for q in assigned:
            x,j,z,k=q['bbox']
            assert l<x<z<r and y<j<k<b,(entry['id'],i,q)
            assert a<=(x+z)/2<u and h<=(j+k)/2<v
            if q['c']!=' ':
                assert min(pix.pixel(m,n)[0] for m in range(int(x*2),int(z*2))
                           for n in range(int(j*2),int(k*2)))<160,(entry['id'],i,q)


def verify(root):
    t,p=[(root/f).read_bytes() for f in ['truth.json','proof.json']]
    assert digest(t)==TRUTH and digest(p)==PROOF
    docs=json.loads(t)
    details=json.loads(p)['designs']
    assert len(docs)==len(details)==6
    assert set(details)=={f.stem for f in (root/'pdfs').glob('*.pdf')}
    counts=Counter()
    values=set()
    for d in docs:
        assert len(d['targets'])==56
        proof=details[d['id']]
        path=root/'pdfs'/(d['id']+'.pdf')
        assert digest(path.read_bytes())==proof['sha256']
        with fitz.open(path) as pdf:
            page,=pdf
            cells_on_page(page,d,proof,counts,values)
        pgm=subprocess.check_output(['pdftoppm','-singlefile','-gray','-r','144',path])
        assert digest(pgm)==proof['poppler144']
    assert len(values)==180
    assert counts['date']==counts['reference']==counts['zero']==42
    assert counts['placeholder']==counts['zero_before_plain']==18
    assert counts['missing']==12
    print(json.dumps(counts,sort_keys=True))


if __name__=='__main__':
    if not __debug__:
        raise ValueError('Enable assertions')
    verify(Path(sys.argv[1] if len(sys.argv)>1 else '.'))
