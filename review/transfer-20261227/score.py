"""Independent row checks. Run from the private working directory."""
import collections, functools, hashlib, json, random, re, subprocess, sys, unicodedata
from pathlib import Path
import fitz

def clean(s):
    s = unicodedata.normalize("NFKC", s or "").casefold()
    s = s.translate(str.maketrans("−–‐‑’", "----'"))
    return re.sub(r"[\s]+", " ", re.sub(r"[*_`$]|\\\\(?=\W)", "", s)).strip()

@functools.lru_cache(None)
def labelrx(name):
    bits = re.findall(r"[a-z0-9]+|[^\s.]", clean(name))
    return re.compile(r"(?<![a-z0-9])" + r"[\s.]*".join(map(re.escape,bits)) + r"(?![a-z0-9])")

def header(h):
    return re.sub(r"[^\w]", "", clean(h))

@functools.lru_cache(None)
def valrx(v, science):
    v=clean(v)
    neg=v.startswith(("-","("))
    prefix=r"(?:-\s*|\(\s*)" if neg else r"\+\s*" if v.startswith("+") else ""
    core=v.strip("()-+ ").replace(",","").replace(" ","")
    assert re.fullmatch(r"\d+(?:\.\d+)?%?",core),core
    whole,*fract=core.split(".")
    if whole.endswith("%"):whole=whole[:-1]
    bits=[]
    for j,x in enumerate(whole):
        if j and (len(whole)-j)%3==0:bits.append(r"(?:,\s*|\s+)?")
        bits.append(x)
    value="".join(bits)+(r"\." + fract[0] if fract else "%" if core.endswith("%") else "")
    # Accounting parentheses indicate a negative for public financial rows.
    guard=r"(?<![\d.+-])(?<!\d,)" if science else r"(?<![\d.+(-])(?<!\d,)"
    return re.compile(guard+prefix+value+r"(?![\d%]|[.,]\d)")

def matches(s,v,science):
    s=re.sub(r"([+(\-])\s+(?=\d)",r"\1",clean(s))
    return valrx(v,science).search(s)

def sequence(s,vals,science):
    s=re.sub(r"([+(\-])\s+(?=\d)",r"\1",clean(s))
    end=0
    for v in vals:
        m=valrx(v,science).search(s,end)
        if not m:return False
        end=m.end()
    return True

def data_row(table,i):
    return sorted([c for c in table if c['row']==i and c['text'].strip()],key=lambda x:x['col'])

def rows(tables):
    for cells in tables:
        for i in sorted({c['row'] for c in cells}):
            yield cells,i,data_row(cells,i)

def rowcheck(spec,label,values,lines,grids,science):
    rx=labelrx(label)
    # A line must have a label followed by every selected value, without crossing a newline.
    line=False
    for s in lines:
        m=rx.search(s)
        if m:
            line=sequence(s[m.end():],values,science)
            break
    hit=grid=period=False
    for cells,i,rr in grids:
        j=next((j for j,c in enumerate(rr) if rx.search(clean(c['text']))),None)
        if j is None:continue
        hit=True
        body=rr[j+1:]
        def separated(with_headers):
            cursor=0
            for k,v in enumerate(values):
                if science and v.endswith('%') and cursor>0 and sequence(body[cursor-1]['text'],values[k-1:k+1],True):
                    continue
                while cursor<len(body):
                    c=body[cursor];cursor+=1
                    if not matches(c['text'],v,science):continue
                    if with_headers:
                        h=header(spec['headers'][k])
                        prefix=''.join(header(cc['text']) for cc in sorted(cells,key=lambda x:x['row'])
                                       if cc['row']<i and cc['col']<=c['col']<cc['col']+cc.get('colspan',1))
                        if h not in prefix:continue
                    break
                else:return False
            return True
        grid=separated(False)
        period=bool(spec.get("headers")) and grid and separated(True)
        break
    return dict(line=int(line),label_cell=int(hit),grid=int(grid),period=int(period))

def extract(group,r,run):
    name,p=r['id'],r['page']
    if run=='reference':
        path=Path(group)/'pdfs'/(name+'.pdf')
        text=subprocess.check_output(['pdftotext','-layout','-f',str(p),'-l',str(p),str(path),'-']).decode()
        tables=[]
        with fitz.open(path) as doc:
            page=doc[p-1]
            for tab in page.find_tables().tables:
                tables.append([dict(row=i,col=j,text=x or '') for i,row in enumerate(tab.extract()) for j,x in enumerate(row)])
        return text,tables,'reference'
    d=Path('out')/run/group
    path=d/(name+'.layout.json')
    if not path.exists():return '',[],'missing'
    obj=json.loads(path.read_bytes())['document']
    parts=re.split(r'<!-- page (\d+) -->',(d/(name+'.md')).read_text())
    text=dict(zip(parts[1::2],parts[2::2])).get(str(p),parts[0] if len(obj['pages'])==1 else '')
    tables=[t.get('cells',[]) for t in obj['elements'] if t['page']==p and t['role']=='table']
    tier=next((q['tier'] for q in obj['pages'] if q['number']==p),'missing')
    return text,tables,tier

def score(group,run):
    ans=[]
    for r in json.loads((Path(group)/'truth.json').read_text()):
        text,tables,tier=extract(group,r,run)
        lines=[clean(line) for line in text.splitlines() if line.strip()]
        grids=list(rows(tables))
        hits=[rowcheck(r,l,v,lines,grids,group.endswith('papers')) for l,*v in r['rows']]
        ans.append(dict(id=r['id'],page=r['page'],tier=tier,tables=len(tables),hits=hits))
    return ans

def aggregate(data):
    total=collections.Counter()
    for r in data:
        total.update(pages=1,tables=r['tables'],targets=len(r['hits']))
        for h in r['hits']:total.update(h)
    return dict(total)

def compare(a,b,metric):
    def hits(rows):
        d=collections.defaultdict(list)
        for r in rows:d[r['id']].extend(h[metric] for h in r['hits'])
        return d
    x,y=hits(a),hits(b)
    assert x.keys()==y.keys()
    deltas=[];won=lost=0
    for k in x:
        assert len(x[k])==len(y[k])
        changes=[t-s for s,t in zip(x[k],y[k])]
        deltas.append(sum(changes)/len(changes))
        won+=changes.count(1);lost+=changes.count(-1)
    rng=random.Random(71247061)
    n=len(deltas)
    draws=sorted(sum(rng.choices(deltas,k=n))/n for _ in range(10000))
    return dict(base_macro=round(sum(sum(z)/len(z) for z in x.values())/n,5),
                test_macro=round(sum(sum(z)/len(z) for z in y.values())/n,5),
                gains=won,losses=lost,wins=sum(d>0 for d in deltas),ties=deltas.count(0),
                declines=sum(d<0 for d in deltas),ci95=[round(draws[j],5) for j in [249,9749]])
if __name__=='__main__':
    for run in sys.argv[1:]:
        for g in ['court','official','finance','papers']:
            if g=='papers' and not Path('papers/truth.json').is_file():continue
            for pre in ([''] if run=='reference' else ['','slice','raster']):
                group=pre+g
                if run!='reference' and not (Path('out')/run/group/'receipt.json').exists():continue
                target=Path('private')/run/(group+'.json')
                target.parent.mkdir(parents=True,exist_ok=True)
                if target.exists():continue
                ans=score(group,run)
                target.write_text(json.dumps(ans))
                print(run,group,aggregate(ans),flush=True)
