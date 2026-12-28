from pathlib import Path
import json,sys
from collections import Counter
import pypdfium2 as pdfium
R = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(R))
import check

trace, reader, alternating_root, detached_root, output = map(Path, sys.argv[1:])
records=[]
for group,arm in [('alternating','control'),('detached','original')]:
    grades=json.loads((R/'results/public'/(arm+'.json')).read_text())
    data=json.loads((R/group/'truth.json').read_text())
    for d in data:
        k=d['id']
        tracefile=trace/(k+'.json')
        reports=reader/arm/(k+'.json')
        assert json.loads(tracefile.read_bytes())==json.loads(reports.read_bytes())
        log=[r.split() for r in (trace/(k+'.log')).read_text().splitlines()]
        file=(alternating_root if arm == 'control' else detached_root)/'original'/(k+'.pdf')
        with pdfium.PdfDocument(file) as pdf:
            page=pdf[0]
            tp=page.get_textpage()
            left,_,_,top=page.get_bbox()
            def pos(i):
                x,y,u,v=tp.get_charbox(i)
                return (x+u)/2-left,top-(y+v)/2
            points={i:pos(i) for i in range(tp.count_chars()) if tp.get_text_range(i,1).isdigit()}
        for i,t in enumerate(d['targets']):
            grade,=[r for r in grades if (r['index'],r['id'])==(i,k)]
            if grade['after']!='empty' or grade['role']!='amount':continue
            x,y,u,v=t['rect']
            glyphs=[n for n,(xx,yy) in points.items() if x<=xx<u and y<=yy<v]
            assert len(glyphs)==sum(c.isdigit() for c in t['amount']), (k,i,glyphs,t)
            drops=[[int(a),int(b),z] for tag,a,b,z in (r for r in log if r[0]=='DROP')
                   if any(int(a)<=n<=int(b) for n in glyphs)]
            alternating = i in check.ALTERNATING.get(k, [])
            records.append(dict(id=k,index=i,printed=t['amount'],style=t['style'],alternating=alternating,digits=glyphs,drops=drops))
for label,rows in [('alternating',[r for r in records if r['alternating']]),('wide',[r for r in records if r['style']=='wide']),('all',records)]:
    print(label,len(rows),Counter(tuple(d[-1] for d in r['drops']) for r in rows))
    if label!='all':
        for k in sorted({r['id'] for r in rows}):
            print(k,Counter(tuple(d[-1] for d in r['drops']) for r in rows if r['id']==k))
output.write_text('[\n'+',\n'.join(json.dumps(r,sort_keys=True) for r in records)+'\n]\n')
