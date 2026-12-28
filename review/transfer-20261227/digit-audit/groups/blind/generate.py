"""Build four blinded grouped-table pairs in an empty directory."""
from hashlib import sha256
import json
from pathlib import Path
import random
import string
import subprocess
import sys

import pymupdf as pdf

DESIGNS = [
    ('Helvetica', 562, 325, [2,3], ['Depot','Transit'],
     'Line In Out Due Late Held', 'Gravel Sand Chalk Slate Lime', 10, 27, True),
    ('Times-Roman', 706, 396, [3,2,2], ['Morning','Noon','Evening'],
     'Zone Open Close Flow Entry Exit Left Right', 'Maple Oak Cedar Elm Ash Fir Birch', 12, 30, False),
    ('Courier', 647, 367, [2,2,2], ['Books','Film','Audio'],
     'Store Gross Net Sold Cost Paid Fees', 'Seaside Valley Summit Gorge Forest Delta', 11, 29, True),
    ('Helvetica-Bold', 486, 434, [2,2], ['Local','Export'],
     'Type Paid Sent Kept Held', 'Caps Boots Ties Belts Shirts Vests Shoes Gloves Coats', 13, 32, False),
]


def create(root):
    if not __debug__:
        raise ValueError('Run with assertions enabled')
    rng = random.Random(44199018)
    dest = root/'pdfs'
    dest.mkdir(parents=True)
    truth = {}
    for i,(face,w,h,spans,heads,leaves,names,sz,dy,money) in enumerate(DESIGNS):
        key = f'g{i+1:02}'
        labels = leaves.split()
        n = sum(spans)
        assert len(labels)==n+1 and len(heads)==len(spans)
        rows = []
        for j,name in enumerate(names.split()):
            row = [name]
            for k in range(n):
                num = rng.randrange(100010,999999)
                text = f'{num//100:,}.{num%100:02d}' if money else str(rng.randrange(11,9930))
                row.append('' if (j*3+k+2*i)%11==2 else text)
            rows.append(row)
        truth[key] = dict(headings=heads,spans=spans,labels=labels,rows=rows)
        left,right = 23,w-23
        first = [119,112,122,108][i]
        edges = [left]+[first+k*(right-first)/n for k in range(n+1)]
        top = 30+i*2
        font = pdf.Font(fontname=face)
        text_ops = []
        def cell(start,end,r,s,align):
            if not s:
                return
            l,b = edges[start],edges[end]
            width = font.text_length(s,fontsize=sz)
            assert width < b-l-8
            x = {'left':l+5,'right':b-5,'center':(l+b+width)/2}[align]
            if align!='left':
                x -= width
            y = top+r*dy+dy*.5+sz*.34
            text_ops.append((x,y,s))
        start = 1
        for a,b in zip(heads,spans,strict=True):
            cell(start,start+b,0,a,'center')
            start += b
        for col,label in enumerate(labels):
            cell(col,col+1,1,label,'left' if col==0 else 'center' if i in (0,2) else 'right')
        for j,row in enumerate(rows):
            for k,s in enumerate(row):
                cell(k,k+1,j+2,s,'left' if not k else 'right')
        start = 1
        rules = [(left,right,0,1),(left,right,2,1),(left,right,len(rows)+2,1)]
        for span in spans:
            rules.append((edges[start]+3,edges[start+span]-3,1,.7))
            start += span
        if i in (0,3):
            rules += [(left,right,j,.35) for j in range(3,len(rows)+2)]
        assert top+(len(rows)+2)*dy<h-15
        renderings = []
        for mode,offset in [('clean',0),('shift',[17,49,25,56][i])]:
            with pdf.open() as d:
                p = d.new_page(width=w,height=h)
                for a,b,r,t in rules:
                    p.draw_line((a,top+r*dy),(b,top+r*dy),color=(.25,),width=t)
                ref = p.insert_font(fontname=face)
                for x,y,s in text_ops:
                    p.insert_text((x,y),s,fontname=face,fontsize=sz)
                code = d.get_new_xref()
                d.update_object(code,'<<>>')
                tr = {ord(c):ord(c)+offset for c in string.digits}
                chars = sorted(set(''.join(s for x,y,s in text_ops))|set(string.digits))
                assert all(chr(v).isalpha() for v in tr.values()) if offset else True
                pairs = '\n'.join(f'<{ord(c):02x}> <{ord(c.translate(tr)):04x}>' for c in chars)
                cmap = f"""/CIDInit /ProcSet findresource begin
12 dict begin begincmap
/CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def
/CMapName /Table def /CMapType 2 def
1 begincodespacerange <00> <FF> endcodespacerange
{len(chars)} beginbfchar
{pairs}
endbfchar
endcmap CMapName currentdict /CMap defineresource pop end end"""
                d.update_stream(code,cmap.encode())
                d.xref_set_key(ref,'ToUnicode',f'{code} 0 R')
                data = d.tobytes(garbage=1,no_new_id=True,deflate=True)
            with pdf.open(stream=data,filetype='pdf') as d:
                assert len(d)==1 and not d.is_repaired
                words = d[0].get_text('words')
                assert len(words)==len(text_ops)
                for x,y,s in text_ops:
                    found, = [word for l,t,r,b,word,*_ in words if abs(l-x)<.2 and t<y<b]
                    assert found==s.translate(tr)
                md = sha256(d[0].get_pixmap(dpi=144,colorspace=pdf.csGRAY).samples).hexdigest()
            pgm = subprocess.check_output(['pdftoppm','-singlefile','-gray','-r','144','-'],input=data)
            assert len(pgm)>4*w*h
            renderings.append((md,sha256(pgm).hexdigest()))
            (dest/f'{key}-{mode}.pdf').write_bytes(data)
        assert renderings[0]==renderings[1]
    locked = (json.dumps(truth,sort_keys=True,indent=2)+'\n').encode()
    (root/'truth.json').write_bytes(locked)
    print(sha256(locked).hexdigest())


if __name__=='__main__':
    create(Path(sys.argv[1]) if len(sys.argv)>1 else Path('.'))
