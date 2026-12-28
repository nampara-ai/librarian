"""Check the frozen reference, all cell boundaries and every source PDF."""
from collections import Counter
from decimal import Decimal
from hashlib import sha256
import json
from pathlib import Path
import subprocess
import sys

import fitz

LOCK = '44993529c747e0911aa259da9a940c967c78bcf4010cdb2fd7809d0d198fc945'
PROOF = '55d55c9ba3de14a7f7feeafab1c8be045f47b4b36f2e549052aae979d186449c'


def digest(data):
    return sha256(data).hexdigest()


def inside(rect, char):
    x0, y0, x1, y1 = rect
    a, b, c, d = char['bbox']
    return x0 <= (a+c)/2 < x1 and y0 <= (b+d)/2 < y1


def border_lines(page):
    """Normalize the two stroke forms used by this authoring panel."""
    lines = []
    for item in page.get_drawings():
        assert item['type']=='s' and item['stroke_opacity']==1 and item['width']>0
        for op in item['items']:
            if op[0]=='l':
                p,q=op[1:]
                lines.append((p.x,p.y,q.x,q.y))
            else:
                assert op[0]=='re'
                x,y,u,v=op[1]
                lines.extend([(x,y,u,y),(x,v,u,v),(x,y,x,v),(u,y,u,v)])
    return lines


def check_border(lines, cell, ruled, expected):
    x,y,u,v=cell
    # Reject a visible internal divider or an unrelated stroke in any allocation.
    for l,a,r,b in lines:
        if l==r:
            assert not (x<l<u and max(a,y)<min(b,v))
        elif a==b:
            assert not (y<a<v and max(l,x)<min(r,u))
        else:
            raise AssertionError('Non-axis-aligned border')
    def fraction(start, end, pieces):
        # Clip and unite collinear pieces, including double-drawn shared edges.
        length=0
        last=start
        for a,b in sorted(pieces):
            length+=max(0,min(b,end)-max(a,last))
            last=max(last,b)
        return length/(end-start)
    def vertical(e):
        return fraction(y,v,[(a,b) for l,a,r,b in lines if l==r==e])
    def horizontal(e):
        return fraction(x,u,[(l,r) for l,a,r,b in lines if a==b==e])
    observed=[vertical(x),horizontal(y),vertical(u),horizontal(v)]
    assert observed==expected, (cell,observed,expected)
    assert (min(observed)==1)==ruled


def check_geometry(page, targets, descriptor, chars):
    lines=border_lines(page)
    for i, t in enumerate(targets):
        x,y,u,v=t['cell']
        a,b,c,d=t['rect']
        assert 0<x<a<c<u<540 and 0<y<b<d<v<720
        for other in targets[:i]:
            l,s,r,z=other['cell']
            assert r<=x or u<=l or v<=s or z<=y
        check_border(lines,t['cell'],descriptor['ruled'][i],descriptor['side_fraction'][i])
        merged = descriptor['merged'][i]
        assert merged in {'none','rows','columns'}
        if merged=='columns':
            # An interior x boundary in the adjacent row ends at this cell.
            assert any(l==r and x<l<u and (a==v or b==y) for l,a,r,b in lines)
        if merged=='rows':
            # The opposite block has a horizontal rule strictly inside
            # this row span. The stroke must stay outside the merged cell.
            assert any(a==b and y<a<v and (r<=x or l>=u) for l,a,r,b in lines)
        assigned = [ch for ch in chars if inside(t['cell'],ch)]
        assert assigned == [ch for ch in chars if inside(t['rect'],ch)]
        for ch in assigned:
            assert abs(ch['origin'][1]-descriptor['baseline'][i])<.001
            l,a,r,b = ch['bbox']
            assert x <= l < r <= u and y <= a < b <= v
        shifts=descriptor['shifts'][i]
        assert len(shifts)==len(t['amount'])==len(assigned)
        for prev,nxt,gap in zip(assigned,assigned[1:],shifts):
            observed=(nxt['bbox'][0]-prev['bbox'][2])/descriptor['size'][i]
            assert abs(observed-gap/1000)<.001, (observed,gap)
        amount=t['amount']
        if amount=='-':
            style='dash'
        elif amount[0].isdigit() and amount[-1].isdigit():
            style='plain'
        elif max(shifts)>=1220:
            style='wide'
        else:
            style='compact'
        assert style==t['style']
        assert {'plain':0,'dash':0,'wide':3225,'compact':268}[style]>=max(shifts)


def layout_type(descriptor,i):
    if descriptor['ruled'][i]:
        return 'ruled'
    return 'partial' if any(descriptor['side_fraction'][i]) else 'open'


def nearest_digit_counts(targets, descriptor, chars, counts):
    """For each widely detached sign, compare horizontal glyph-box gaps."""
    def gap(mark,t):
        a,_,b,_=mark['bbox']
        return min((max(0,ch['bbox'][0]-b,a-ch['bbox'][2]) for ch in chars
                    if inside(t['cell'],ch) and ch['c'].isdigit()),default=float('inf'))

    for i,t in enumerate(targets):
        if t['style']!='wide':
            continue
        shifts=descriptor['shifts'][i]
        sign_index=0 if shifts[0]>=1220 else -1
        mark=[ch for ch in chars if inside(t['cell'],ch)][sign_index]
        assert mark['c'] in '+-()'
        x,y,u,v=t['cell']
        for neighbor in targets:
            l,s,r,z=neighbor['cell']
            if y==s and v==z and (x==r or l==u) and gap(mark,neighbor)<gap(mark,t):
                counts[layout_type(descriptor,i)]+=1
                break


def magnitudes(docs, designs):
    for doc in docs:
        if doc['mode']!='clean':
            continue
        for t in doc['targets']:
            digits=t['amount'].strip('+-()')
            if digits:
                if designs[doc['design']]['locale']=='EU':
                    digits=digits.translate(str.maketrans(',.','.,'))
                yield Decimal(digits.replace(',',''))


def verify(root, previous=()):
    labels, evidence = [(root/file).read_bytes() for file in ('truth.json', 'proof.json')]
    assert digest(labels) == LOCK and digest(evidence) == PROOF
    docs = json.loads(labels)
    designs = json.loads(evidence)['designs']
    assert len(designs) == 5 and len(docs) == 35
    numbers=list(magnitudes(docs, designs))
    assert len(set(numbers))==len(numbers)==95 and min(numbers)>0
    for panel in previous:
        prior=json.loads((panel/'truth.json').read_bytes())
        descriptor=json.loads((panel/'proof.json').read_bytes())['designs']
        assert set(numbers).isdisjoint(magnitudes(prior,descriptor)), panel
    assert {d['id'] for d in docs} == {p.stem for p in (root/'pdfs').glob('*.pdf')}
    by_id = {d['id']: d for d in docs}
    assert len(by_id) == 35
    misleading, styles = Counter(), Counter()
    changed, total = Counter(), Counter()
    for name, descriptor in designs.items():
        files = descriptor['files']
        assert len(files)==7
        control = by_id[files['clean']['id']]['targets']
        assert len(control)==20
        for mode, item in files.items():
            doc = by_id[item['id']]
            assert (doc['design'], doc['mode']) == (name, mode)
            path = root/'pdfs'/(doc['id']+'.pdf')
            assert digest(path.read_bytes()) == item['sha256']
            with fitz.open(path) as pdf:
                page, = pdf
                assert digest(pdf.xref_stream(page.get_contents()[0])) == descriptor['content']
                assert digest(page.get_pixmap(dpi=144, colorspace=fitz.csGRAY).samples) == descriptor['images']['fitz_gray']
                chars = [c for block in page.get_text('rawdict',flags=fitz.TEXT_INHIBIT_SPACES)['blocks']
                         for line in block.get('lines', []) for span in line['spans'] for c in span['chars']]
                check_geometry(page,doc['targets'],descriptor,chars)
                if mode=='clean':
                    nearest_digit_counts(control,descriptor,chars,misleading)
                    for i,entry in enumerate(control):
                        layout=layout_type(descriptor,i)
                        styles[layout+'_'+entry['style']]+=1
                for raw, ref, face in zip(doc['targets'], control, descriptor['weight'], strict=True):
                    assert all(raw[k]==ref[k] for k in ('amount','rect','cell','style'))
                    expected = ''.join(item['maps'][face].get(x,x) for x in raw['amount'])
                    text = ''.join(c['c'] for c in chars if inside(raw['rect'],c))
                    assert text == expected, (name,mode,raw['amount'],repr(text),repr(expected))
                    assert text.replace(' ','')==raw['metadata']
                    assert raw['amount'].isascii() and text.isascii()
                    total[mode] += 1
                    changed[mode] += raw['amount'] != raw['metadata']
            pgm = subprocess.check_output(['pdftoppm','-singlefile','-gray','-r','144',path])
            assert digest(pgm) == descriptor['images']['poppler_pgm']
    assert set(total.values()) == {100} and sum(changed.values()) == 565
    assert sum(v for k,v in styles.items() if k.startswith('ruled_'))==84
    assert sum(v for k,v in styles.items() if k.startswith('partial_'))==12
    assert sum(styles.values())==100
    assert sum(d['merged'].count('columns') for d in designs.values())==8
    assert sum(d['merged'].count('rows') for d in designs.values())==8
    print(json.dumps(dict(placements=total,changed=changed,source_styles=styles,
                          nearer_adjacent_digit=misleading),sort_keys=True))


if __name__ == '__main__':
    if not __debug__:
        raise ValueError('Enable assertions')
    verify(Path(sys.argv[1] if len(sys.argv)>1 else '.'),map(Path,sys.argv[2:]))
