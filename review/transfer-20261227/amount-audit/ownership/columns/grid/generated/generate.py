"""Author matched PDF accounting ledgers, independent of the tested reader."""
from io import BytesIO
from pathlib import Path
from hashlib import sha256
from fontTools.ttLib import TTFont
import fitz
import json
import random
import re
import subprocess
import sys
import zlib

SEED = 6109358225701
FONTS = Path('/usr/share/fonts/truetype')
# Identifier, title, font file, point size, slots per column, unit, grouping, decimal
PAGES = [
    ('orchid','Nursery settlements','noto/NotoMono-Regular',10,[24,27,26],'$',',','.'),
    ('ferry','Ferry allocations','artifacts/dm-mono/DMMono_400Regular_Italic',12.5,[27,25],'€','.',','),
    ('glass','Workshop releases','liberation/LiberationMono-Bold',10,[26,25,23,25],'£',' ','.'),
    ('linen','Textile accounts','dejavu/DejaVuSansMono-Bold',12.5,[25,25,27],'CHF',"'",'.'),
]
ARMS = ('row','cells','trimmed','shuffle','scatter')
# Directed pairs exercise both left and right ownership of nearby dashes.
PAIRS = [
    ('zero_right','plain_left'),('plain_right','lead_far'),
    ('trail_far','plain_left'),('plain_right','zero_left'),
    ('zero_right','lead_far'),('trail_far','zero_left'),
    ('plain_right','lead_unit'),('trail_unit','plain_left'),
    ('zero_right','unit_left'),('plain_right','plus_far'),
    ('em_right','plain_left'),('trail_far','lead_far'),
    ('inline','positive'),('parentheses','unit_right'),
    ('space_plain','lead_inline_unit'),('space_zero','space_negative'),
    ('empty','plain_left'),('plain_right','empty'),
]


def digest(data):
    return sha256(data).hexdigest()


def stream(raw, attrs=''):
    blob=zlib.compress(raw,9)
    return f'<< /Length {len(blob)} /Filter /FlateDecode {attrs} >>\nstream\n'.encode()+blob+b'\nendstream'


def literal(text):
    # Deliberately write visible ASCII spaces directly in literal Tj strings.
    return '('+text.replace('\\','\\\\').replace('(','\\(').replace(')','\\)')+')'


def pdf_bytes(commands,rawfont,width,height):
    font=TTFont(BytesIO(rawfont),recalcTimestamp=False)
    assert font['OS/2'].fsType==0
    name=font['name'].getDebugName(6)
    units=font['head'].unitsPerEm
    value=lambda n: round(n*1000/units)
    bbox=' '.join(str(value(getattr(font['head'],k))) for k in ['xMin','yMin','xMax','yMax'])
    objs=[]
    def add(data):
        objs.append(data if isinstance(data,bytes) else data.encode())
        return f'{len(objs)} 0 R'
    add('<< /Type /Catalog /Pages 2 0 R >>')
    add('<< /Type /Pages /Kids [3 0 R] /Count 1 >>')
    add(b'')
    title=add('<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>')
    bold=add('<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold >>')
    raw=add(stream(rawfont,f'/Length1 {len(rawfont)}'))
    desc=add(f'<< /Type /FontDescriptor /FontName /{name} /Flags 33 /FontBBox [{bbox}] '
             f'/Ascent {value(font["hhea"].ascent)} /Descent {value(font["hhea"].descent)} '
             f'/CapHeight 700 /ItalicAngle {font["post"].italicAngle} /StemV 84 /FontFile2 {raw} >>')
    widths=' '.join(['600']*224)
    # Standard simple WinAnsi mapping. No text-map interventions.
    body=add(f'<< /Type /Font /Subtype /TrueType /BaseFont /{name} /Encoding /WinAnsiEncoding '
             f'/FirstChar 32 /LastChar 255 /Widths [{widths}] /FontDescriptor {desc} >>')
    content=add(stream(commands))
    objs[2]=(f'<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {width} {height}] '
             f'/Resources << /Font << /N {body} /T {title} /B {bold} >> >> /Contents {content} >>').encode()
    out=bytearray(b'%PDF-1.6\n%\xc1\xd2\xe3\xf4\n')
    xref=['0000000000 65535 f ']
    for i,obj in enumerate(objs,1):
        xref.append(f'{len(out):010d} 00000 n ')
        out+=f'{i} 0 obj\n'.encode()+obj+b'\nendobj\n'
    pos=len(out)
    out+=('\n'.join(['xref',f'0 {len(xref)}',*xref,'trailer',f'<< /Size {len(xref)} /Root 1 0 R >>',
                     'startxref',str(pos),'%%EOF',''])).encode()
    return bytes(out)


def amount(kind,body,curr,n):
    # Reserve one blank at each edge. The right-hand and left-hand
    # signs have the same spacing to the nearest border.
    left=lambda s: s.ljust(n-2)
    right=lambda s: s.rjust(n-2)
    split=lambda a,b: a+b.rjust(n-2-len(a))
    fields={
        'zero_right':right('-'),'zero_left':left('-'),
        'em_right':right(chr(8212)),'empty':left(''),
        'plain_left':left(body),'plain_right':right(body),
        'lead_far':split('-',body),'trail_far':split(body,'-'),
        'lead_unit':split('- '+curr,body),'trail_unit':split(curr+body,'-'),
        'unit_left':left(curr+body),'unit_right':right(curr+body),
        'plus_far':split('+',body),'inline':right('-'+body),
        'positive':left('+'+body),'parentheses':right('('+body+')'),
        'space_plain':right(body),'lead_inline_unit':left('-'+curr+body),
        'space_zero':right('-'),'space_negative':left('-'+body)
    }
    line=' '+fields[kind]+' '
    assert len(line)==n,(kind,line,n)
    return line


def layout(index,spec,pool):
    family,title,face,size,counts,currency,group,decimal=spec
    rng=random.Random(SEED+index*21)
    ncol=len(counts)
    nrow=36//ncol
    step=size*.6
    xs=[(98,100,86,112)[index]]
    for count in counts:
        xs.append(xs[-1]+step*count)
    row_height=[33,29,39,36][index]
    y=110
    frames=[]
    for row in range(nrow):
        if (family=='ferry' and row==9) or (family=='linen' and row in [4,8]):
            y+=31
        frames.append((y,y+row_height))
        y+=row_height+(7 if family=='orchid' else 0)
    width,height=round(xs[-1]+42),y+82
    static=[]
    def label(x,y,text,pt=10,b=False):
        static.append(f'0.18 g BT /{"B" if b else "T"} {pt} Tf {x:g} {height-y:g} Td {literal(text)} Tj ET')
    label(32,42,title,19,True)
    label(32,68,'Cost ledger     /     May 2025',10)
    label(width-185,42,'OPERATIONS',9,True)
    pairs=PAIRS.copy()
    if ncol==3:
        first=pairs[:12]
        rest=[item for group2 in pairs[12:] for item in group2]
        rng.shuffle(first)
        rng.shuffle(rest)
        kinds=[[rest[i],*first[i]] if i%2==0 else [*first[i],rest[i]] for i in range(nrow)]
    else:
        rng.shuffle(pairs)
        flat=[k for pair in pairs for k in pair]
        kinds=[flat[j:j+ncol] for j in range(0,len(flat),ncol)]
    targets,rows=[],[]
    for r,(a,b) in enumerate(frames):
        if not r or a-frames[r-1][1]>15:
            for col in range(ncol):
                label(xs[col]+9,a-10,['Accrued','Booked','Allocated','Adjusted'][col],10,True)
        baseline=round((a+b)*.5+size*.32,3)+(2 if family=='linen' and r%2 else 0)
        label(33,baseline,'Series '+chr(65+r),9)
        if r%2==0 and family in ('glass','linen'):
            static.append(f'0.95 g {xs[0]} {height-b} {xs[-1]-xs[0]} {b-a} re f')
        line=[]
        for j,(l,u) in enumerate(zip(xs,xs[1:])):
            kind=kinds[r][j]
            role={'zero_left':'zero','zero_right':'zero','space_zero':'zero',
                  'em_right':'placeholder','empty':'missing'}.get(kind,'amount')
            if role=='amount':
                value=pool.pop()
                sep=' ' if kind in ('space_plain','space_negative') else group
                body=f'{value//100:,}'.replace(',',sep)+decimal+f'{value%100:02d}'
            else:
                body=''
            padded=amount(kind,body,currency,counts[j])
            line.append(padded)
            text=padded.strip()
            if text:
                x=l+step*(len(padded)-len(padded.lstrip()))
                rect=[x-1.5,baseline-size*1.1,x+step*len(text)+1.5,baseline+size*.4]
            else:
                rect=[l+2,a+2,u-2,b-2]
            targets.append(dict(cell=[l,a,u,b],rect=[round(coord,3) for coord in rect],
                           amount=text.replace(' ',''),metadata=text.replace(' ',''),style=kind,
                           role=role,absent=role=='missing',ambiguous=False))
            w=[.58,.35,1.14,.73][index]
            static.append(f'0.34 G {w} w {l} {height-b} {u-l} {b-a} re S')
        rows.append(dict(y=baseline,padded=line))
    label(32,y+26,'A hyphen by itself denotes zero. A long dash denotes no entry. Empty cells are pending.',9)
    label(32,y+49,'Currency     /     '+['USD','EUR','GBP','CHF'][index],9)
    return static,targets,rows,xs,width,height


def objects(arm,rows,xs,step,seed):
    rng=random.Random(seed)
    grouped=[]
    for r,record in enumerate(rows):
        y=record['y']
        if arm=='row':
            grouped.append([[xs[0],y,''.join(record['padded'])]])
        else:
            for j,s in enumerate(record['padded']):
                if arm=='trimmed':
                    blanks=len(s)-len(s.lstrip())
                    chunks=[[xs[j]+blanks*step,y,s.strip()]] if s.strip() else []
                elif arm=='scatter':
                    cuts=[0]+[m.start() for m in list(re.finditer(r'\S+',s))[1:]]+[len(s)]
                    chunks=[[xs[j]+a*step,y,s[a:b]] for a,b in zip(cuts,cuts[1:])]
                else:
                    chunks=[[xs[j],y,s]]
                grouped.append(chunks)
    if arm in ('row','cells','trimmed'):
        return [obj for block in grouped for obj in block]
    if arm=='shuffle':
        rng.shuffle(grouped)
        return [obj for block in grouped for obj in block]
    # Preserve within-cell character order while interleaving distant cells.
    mixed=[]
    for j in range(max(map(len,grouped))):
        wave=[block[j] for block in grouped if j<len(block)]
        rng.shuffle(wave)
        mixed.extend(wave)
    return mixed


def make(path):
    root=path/'pdfs'
    root.mkdir(parents=True)
    docs=[]
    proof=dict(seed=SEED,designs={})
    pool=random.Random(SEED).sample(range(1100000000,9770000000),144)
    for i,spec in enumerate(PAGES):
        family,title,font,size,counts,currency,group,decimal=spec
        static,targets,rows,xs,w,h=layout(i,spec,pool)
        rawfont=(FONTS/(font+'.ttf')).read_bytes()
        raster=None
        for arm in ARMS:
            key=family+'_'+arm
            parts=objects(arm,rows,xs,.6*size,SEED+903*i+327)
            commands=list(static)
            for x,y,text in parts:
                commands.append(f'0 g BT /N {size} Tf {x} {h-y:.3f} Td {literal(text)} Tj ET')
            payload='\n'.join(commands).encode('cp1252')
            data=pdf_bytes(payload,rawfont,w,h)
            file=root/(key+'.pdf')
            file.write_bytes(data)
            with fitz.open(file) as pdf:
                pix=pdf[0].get_pixmap(dpi=144,colorspace=fitz.csGRAY)
                if arm=='row':
                    pix.save(str(path/(key+'.png')))
                gray=digest(pix.samples)
            pgm=digest(subprocess.check_output(['pdftoppm','-singlefile','-gray','-r','144',file]))
            if raster is None:
                raster=gray,pgm
            assert (gray,pgm)==raster,(key,gray==raster[0],pgm==raster[1])
            proof['designs'][key]=dict(font=font+'.ttf',font_sha256=digest(rawfont),size=size,
                ruled=[True]*36,parts=[[[s,xs[j],row['y']]] for row in rows for j,s in enumerate(row['padded'])],
                group=group,decimal=decimal,currency=currency,objects=parts,sha256=digest(data),
                stream=digest(payload),fitz144=gray,poppler144=pgm)
            docs.append(dict(id=key,design=family,mode=arm,targets=targets))
    for name,data in [('truth',docs),('proof',proof)]:
        blob=(json.dumps(data,sort_keys=True,separators=(',',':'))+'\n').encode()
        (path/(name+'.json')).write_bytes(blob)
        print(name,digest(blob))


if __name__=='__main__':
    if not __debug__:
        raise ValueError('Enable Python assertions')
    make(Path(sys.argv[1]))
