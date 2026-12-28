"""Independent matched statement designs. Pass the pinned synthetic PDF writer and a fresh output directory."""
import argparse
from hashlib import sha256
import importlib.util
import json
import logging
from pathlib import Path
import random
import subprocess
import string

import fitz

WRITER = 'df3625f89c1554356ce9ac968680d9bf32f68620ea2f4c7952a3828a421a441e'
SEED = 7419538624497
DESIGNS = [
    ('harvest','indexed','noto/NotoSerifDisplay-','Regular','Bold','US'),
    ('alpine','identity','dejavu/DejaVuSerifCondensed','','-Bold','EU'),
    ('fleet','simple','dejavu/DejaVuSans','','-Bold','US'),
    ('coast','indexed','artifacts/inter/Inter_','400Regular','700Bold','EU'),
    ('loans','identity','noto/NotoSansDisplay-','Regular','BoldItalic','US'),
    ('steel','simple','artifacts/lato/Lato_','400Regular','700Bold','EU'),
    ('neutral','indexed','dejavu/DejaVuSansMono','','-Bold','US'),
]
MODES = ['clean','swap','sign','erased','intrusion','different','shift']
# Auxiliary entry and signed series entry. The latter changes sides.
PAIRS = [
    ('plain','compact'), ('plain','far'), ('plain','far'), ('missing','far'),
    ('dash','far'), ('parentheses','compact'), ('plus','far'),
    ('plain','currency_signed'), ('wrap','far'), ('currency','missing'),
    ('wrap_negative','reverse'), ('plain','dash')
]
TITLES = ['Harvest allocations','Alpenverein','Fleet register','Kuestenfonds',
          'Loan repayments','Stahlhandel','Clearing entries']


def digest(data):
    return sha256(data).hexdigest()


def writer(path):
    assert digest(path.read_bytes()) == WRITER
    spec = importlib.util.spec_from_file_location('writer', path)
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def changes(mode, weight, locale):
    group, dec = (',', '.') if locale == 'US' else ('.', ',')
    if mode == 'clean':
        return {}
    if mode == 'swap':
        return {',':'.', '.':','}
    if mode == 'sign':
        return {'-':'+','+':'-','(':'[',')':']'}
    if mode == 'erased':
        return {'(':' ',')':' ','+':' ','-':' ',dec:' ',group:' ','$':' '}
    if mode == 'intrusion':
        return {group:'-', dec:'+', '-':dec, '+':group}
    if mode == 'different':
        return {'(':'k',')':'l','-':'j','+':'h','$':'s'} if weight else {',':'.','.':',','1':'7','7':'1'}
    assert mode == 'shift'
    letters = 'klmnopqrst' if weight else 'DEFGHIJKLM'
    return {**dict(zip(string.digits, letters)), '(':':', ')':';', '-':'~', '+':'=', ',':'.', '.':','}


def draw(fonts, design, locale, pool):
    ops,cells=[],[]
    d=[s[0] for s in DESIGNS].index(design)
    rng=random.Random(SEED+d*33)

    def label(x,y,s,size=10):
        ops.append(f'0.16 g BT /T {size} Tf {x} {720-y} Td ({s}) Tj ET')

    def grid(xs,ys,width):
        for x in xs:
            ops.append(f'0.34 G {width} w {x} {720-ys[0]} m {x} {720-ys[-1]} l S')
        for y in ys:
            ops.append(f'0.34 G {width} w {xs[0]} {720-y} m {xs[-1]} {720-y} l S')

    def body():
        n=pool.pop()
        text=f'{n//100:,}.{n%100:02d}'
        return text if locale=='US' else text.translate(str.maketrans(',.','.,'))

    def place(rect, lane, kind, weight, size, align, anchor, mark_x,
              ruled, ambiguous=False, offset=0):
        l,t,r,b=rect
        font=fonts[weight]
        baseline=round((t+b)/2+.33*size+offset,3)
        width=lambda text: sum(font['width'][c] for c in text)*size/1000
        fragments=[]
        letters=[]
        def run(text,x,y):
            # One independently positioned text object per component.
            x,y=round(x,4),round(y,4)
            encoded=''.join(f"{font['codes'][c]:0{font['size']}x}" for c in text)
            ops.append(f'0 g BT /F{weight} {size} Tf {x} {720-y:.4f} Td <{encoded}> Tj ET')
            fragments.append([x,y,len(text)])
            for c in text:
                letters.append((c,x,y,x+width(c)))
                x+=width(c)

        if kind=='dash':
            run('-',mark_x-width('-')/2,baseline)
        elif kind!='missing':
            value=body()
            def align_x(s):
                return anchor-width(s) if align=='R' else anchor
            if kind in ('lead_detached','trail_detached','mid_lead','mid_trail'):
                x=align_x(value)
                neg_x=mark_x-width('-')/2
                if kind in ('lead_detached','mid_lead'):
                    assert neg_x+width('-')<x-1
                    run('-',neg_x,baseline)
                    run(value,x,baseline)
                else:
                    assert x+width(value)<neg_x-1
                    run(value,x,baseline)
                    run('-',neg_x,baseline)
            elif kind in ('wrap','wrap_negative'):
                s=('-' if kind=='wrap_negative' else '')+value
                first,last=s[:-2],s[-2:]
                leading=size*1.30
                run(first,align_x(first),baseline-leading/2)
                run(last,align_x(last),baseline+leading/2)
            else:
                s={'plain':value,'plus':'+'+value,'parentheses':'('+value+')',
                   'currency':'$'+value, 'lead_currency':'-$'+value,
                   'trail_currency':'$'+value+'-', 'lead_inline':'-'+value,
                   'trail_inline':value+'-'}[kind]
                x=align_x(s)
                # Align digits across the entire signed series.
                if kind=='lead_inline' and align=='L':
                    x-=width('-')
                elif kind=='trail_inline' and align=='R':
                    x+=width('-')
                elif kind=='lead_currency' and align=='L':
                    x-=width('-$')
                elif kind=='trail_currency' and align=='R':
                    x+=width('-')
                run(s,x,baseline)
        if letters:
            box=[round(min(p[1] for p in letters)-1.15,3),
                 round(min(p[2] for p in letters)-1.04*size,3),
                 round(max(p[3] for p in letters)+1.15,3),
                 round(max(p[2] for p in letters)+.36*size,3)]
        else:
            box=[l+1.5,t+1.5,r-1.5,b-1.5]
        assert l<box[0]<box[2]<r and t<box[1]<box[3]<b,(design,len(cells),rect,kind,box)
        text=''.join(p[0] for p in letters)
        cells.append(dict(cell=rect,box=box,value=text,face=weight,size=size,style=kind,
                          lane=lane,ruled=ruled,ambiguous=ambiguous,parts=fragments,
                          baseline=baseline,letters=letters))

    label(27,43,TITLES[d],18)
    if design=='neutral':
        # Deliberately indistinguishable midpoint marks. The author assigns
        # the mark to one of three slots without a visible ownership cue.
        kinds=['tail','head','placeholder','missing']*3
        rng.shuffle(kinds)
        center=278
        for row,role in enumerate(kinds):
            y=82+46*row
            xs=[69]+{'tail':[center+8,center+25],'head':[center-25,center-8],
                     'placeholder':[center-18,center+18],
                     'missing':[center-18,center+18]}[role]+[489]
            kinds_row=['mid_trail' if role=='tail' else 'plain',
                       'dash' if role=='placeholder' else 'missing',
                       'mid_lead' if role=='head' else 'plain']
            label(34,y+20,chr(65+row))
            for col,kind in enumerate(kinds_row):
                place([xs[col],y,xs[col+1],y+34],f'neutral_{col}',kind,0,
                      12.5,'R' if col==0 else 'L',center-36 if col==0 else center+36,
                      center,False,role!='missing')
    else:
        # Each block has an aligned auxiliary column and a recurring sign slot.
        # Entries in the sign slot may be sparse, attached or detached.
        rows=list(PAIRS)
        rng.shuffle(rows)
        if design=='harvest':
            blocks=[([81,273,515],94,45,12,12.4,True,False)]
        elif design=='alpine':
            blocks=[([65,285,497],87,47,12,12.6,False,False)]
        elif design=='fleet':
            blocks=[([99,251,508],85,39,12,12,True,True)]
        elif design=='coast':
            blocks=[([78,290,474],91,43,12,13.4,False,True)]
        elif design=='loans':
            blocks=[([23,139,264],103,68,6,9.65,True,False),
                    ([280,401,522],137,68,6,9.65,False,True)]
        else:
            blocks=[([79,249,456],87,37,6,10.9,False,False),
                    ([104,312,497],382,41,6,11.6,True,True)]
        for slot,(xs,top,height,count,size,leading,ruled) in enumerate(blocks):
            a,seam,b=xs
            ys=[top+height*k for k in range(count+1)]
            for x,caption in zip(xs, ('Forecast','Actual') if locale=='US' else ('Plan','Ist')):
                label(x+16,top-13,caption)
            if ruled:
                grid(xs,ys,[.44,.87,.33,1.15,.59,.72][d])
            step=(1 if leading else -1)
            # Stroke midpoint is fixed relative to the gutter. Numeric edges
            # stay aligned regardless of whether the sign is near or far.
            mark=seam+step*[6.3,7.2,6.8,7.1,5.7,6.4][d]
            signed_anchor=seam+step*[37,43,46,36,29,39][d]
            unsigned_anchor=seam-step*[5.8,7.3,6.2,5.4,5.2,7.1][d]
            for row in range(count):
                if design!='loans':
                    label(32,ys[row]+height/2+3,chr(65+row),9)
                other,signed=rows.pop()
                signed={'compact':'lead_inline' if leading else 'trail_inline',
                        'reverse':'trail_inline' if leading else 'lead_inline',
                        'far':'lead_detached' if leading else 'trail_detached',
                        'currency_signed':'lead_currency' if leading else 'trail_currency'}.get(signed,signed)
                for col,kind in enumerate([other,signed] if leading else [signed,other]):
                    main=(col==1)==leading
                    anchor=signed_anchor if main else unsigned_anchor
                    weight=int(row in (count-1,count//2) or (design=='loans' and slot==1))
                    position=mark if main else (xs[col]+xs[col+1])/2
                    align='R' if col==0 else 'L'
                    place([xs[col],ys[row],xs[col+1],ys[row+1]],
                          f'{slot}_'+('series' if main else 'other'),kind,weight,
                          size,align,anchor,position,ruled)
        assert not rows
    for i,c in enumerate(cells):
        l,t,r,b=c['cell']
        assert 0<l<r<540 and 0<t<b<720
        for other in cells[:i]:
            a,y,u,v=other['cell']
            assert l>=u or a>=r or t>=v or y>=b
    return '\n'.join(ops).encode(),cells


def inspect(document, source, labels, original):
    with fitz.open(document) as pdf:
        page,=pdf
        data=page.get_text('rawdict',flags=fitz.TEXT_INHIBIT_SPACES)
        chars=[c for block in data['blocks'] for line in block.get('lines',[])
               for span in line['spans'] for c in span['chars']]
        if original:
            ink=page.get_pixmap(dpi=288,colorspace=fitz.csGRAY)
        for cell,expected in zip(source,labels,strict=True):
            l,t,r,b=cell['cell']
            inside=[c for c in chars if l<=c['origin'][0]<r and t<=c['origin'][1]<b]
            assert ''.join(c['c'] for c in inside)==expected,(cell['style'],inside,expected)
            for c,(_,x,y,z) in zip(inside,cell['letters'],strict=True):
                a,v=c['origin']
                assert abs(x-a)<.01 and abs(v-y)<.01
                if original:
                    size=cell['size']
                    assert min(ink.pixel(col,row)[0] for col in range(int(4*x)+1,int(4*z))
                               for row in range(int(4*(y-.98*size)),int(4*(y+.3*size))))<120
        gray=page.get_pixmap(dpi=144,colorspace=fitz.csGRAY)
        if original:
            gray.save(str(document.parent.parent/(document.stem+'.png')))
    pgm=subprocess.check_output(['pdftoppm','-singlefile','-gray','-r','144',document])
    return dict(fitz_gray=digest(gray.samples),poppler_pgm=digest(pgm))


def generate(writer_path,folder):
    mod=writer(writer_path)
    rng=random.Random(SEED)
    pool=random.Random(SEED+177).sample(range(1100000,9600000),250)
    truth=[]
    proof=dict(writer=WRITER,seed=SEED,designs={})
    pdfs=folder/'pdfs'
    pdfs.mkdir(parents=True)
    for key,family,stem,w0,w1,locale in DESIGNS:
        paths=[stem+w0,stem+w1]
        fonts=[mod.program(family,p,i,rng) for i,p in enumerate(paths)]
        ops,source=draw(fonts,key,locale,pool)
        details=dict(locale=locale,geometry=family,content=digest(ops),files={},
                     faces=[dict(source=p+'.ttf',sha256=f['hash'],subset=digest(f['data']))
                            for p,f in zip(paths,fonts)])
        for prop,alias in [('ruled','ruled'),('lane','lane'),('face','weight'),('size','size'),
                           ('baseline','baseline'),('parts','parts')]:
            details[alias]=[c[prop] for c in source]
        proof['designs'][key]=details
        for mode in MODES:
            maps=[changes(mode,i,locale) for i in (0,1)]
            tables=[str.maketrans(m) for m in maps]
            data=mod.document(ops,fonts,tables)
            ident=f'{rng.getrandbits(80):020x}'
            path=pdfs/(ident+'.pdf')
            assert not path.exists()
            path.write_bytes(data)
            labels=[c['value'].translate(tables[c['face']]) for c in source]
            images=inspect(path,source,labels,mode=='clean')
            if mode=='clean':
                details['images']=images
            assert details['images']==images
            details['files'][mode]=dict(id=ident,maps=maps,sha256=digest(data))
            truth.append(dict(id=ident,mode=mode,design=key,
                              targets=[dict(cell=c['cell'],rect=c['box'],amount=c['value'],
                                            metadata=text.replace(' ',''),style=c['style'],
                                            ambiguous=c['ambiguous'],absent=c['style']=='missing')
                                       for c,text in zip(source,labels,strict=True)]))
    for name,data in [('truth',truth),('proof',proof)]:
        payload=(json.dumps(data,separators=(',',':'),sort_keys=True)+'\n').encode()
        (folder/(name+'.json')).write_bytes(payload)
        print(name,len(payload),digest(payload))


if __name__=='__main__':
    if not __debug__:
        raise ValueError('Enable Python assertions')
    cli=argparse.ArgumentParser(description=__doc__)
    cli.add_argument('writer_path',type=Path)
    cli.add_argument('folder',type=Path,nargs='?',default=Path('.'))
    logging.getLogger('fontTools').setLevel(logging.ERROR)
    generate(**vars(cli.parse_args()))
