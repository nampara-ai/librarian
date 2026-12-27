"""Conservative candidates for a bad native grid. Never reads reference labels."""
from bisect import bisect_right
from statistics import median
import re
from vision import witness

def centers(words, box):
    l,t,r,b=box
    return [(i,(x+xx)/2,(y+yy)/2,s) for i,(x,y,xx,yy,s,*_) in enumerate(words)
            if l<=(x+xx)/2<=r and t<=(y+yy)/2<=b]

def install(rows,cols,cells,words):
    result=[['' for _ in range(cols)] for _ in range(rows)]
    used=set()
    for (r,c),ids in cells.items():
        if not 0<=r<rows or not 0<=c<cols: return None
        for i in ids:
            if i in used: return None
            used.add(i)
        result[r][c]=' '.join(words[i][4] for i in ids)
    return result

def refit(t,words,grids):
    # Only if native tracks have no content. A smaller visual grid must cover
    # the same words inside the same border, with no interior cut through a word.
    w,h=t.bbox[2]-t.bbox[0],t.bbox[3]-t.bbox[1]
    original=centers(words,t.bbox)
    for g in grids:
        if max(abs(a-b) for a,b in zip(t.bbox,g['box']))>max(3,.01*min(w,h)): continue
        nr,nc=g['shape']
        if nr>t.row_count or nc>t.col_count or (nr,nc)==(t.row_count,t.col_count): continue
        if not original or original!=centers(words,g['box']): continue
        cells={}
        for i,x,y,s in original:
            l,top,r,b=words[i][:4]
            if any(l+1<xcut<r-1 for xcut in g['xs'][1:-1]): break
            if any(top+2<ycut<b-2 for ycut in g['ys'][1:-1]): break
            cell=bisect_right(g['ys'][1:-1],y),bisect_right(g['xs'][1:-1],x)
            cells.setdefault(cell,[]).append(i)
        else:
            if {c for r,c in cells}!=set(range(nc)) or {r for r,c in cells}!=set(range(nr)): continue
            new=install(nr,nc,cells,words)
            if new is not None: return new
    return None

def extend(t,words):
    # A ruled single row sometimes consists of the labels of a borderless table.
    # Demand multiple aligned numeric baselines and stop on prose or a large gap.
    x0,y0,x1,y1=t.bbox
    col=t.rows[0].cells
    if len(col)<3 or any(c is None for c in col):return None
    edges=[b[0] for b in col[1:]]
    head=centers(words,t.bbox)
    if not any(any(c.isalpha() for c in s) for i,x,y,s in head): return None
    cells={}
    for i,x,y,s in head: cells.setdefault((0,bisect_right(edges,x)),[]).append(i)
    if len(cells)!=len(col):return None
    sizes=[words[i][3]-words[i][1] for i,x,y,s in head]
    pitch=max(median(sizes),y1-y0)
    following=sorted(((i,x,y,s) for i,x,y,s in centers(words,(x0,y1,x1,y1+pitch*100)) if y>y1),key=lambda item:item[2])
    rows=[]
    for item in following:
        if not rows or item[2]-rows[-1][0][2]>.3*pitch:rows.append([])
        rows[-1].append(item)
    prev=y1
    count=0
    occupied=set()
    for row in rows:
        if row[0][2]-prev>1.55*pitch:break
        per_col={}
        for i,x,y,s in row: per_col.setdefault(bisect_right(edges,x),[]).append(i)
        if 0 not in per_col or len(per_col)<2: break
        if any(len(ids)>3 for ids in per_col.values()):break
        if any(not re.search(r'\d',''.join(words[i][4] for i in ids)) for c,ids in per_col.items() if c!=0):break
        if any(any(words[i][0]+1<z<words[i][2]-1 for z in edges) for i,x,y,s in row):break
        count+=1
        prev=row[0][2]
        for c,ids in per_col.items():
            cells[count,c]=sorted(ids,key=lambda i:words[i][0])
            occupied.add(c)
    if count<2 or len(occupied)<3:return None
    return install(count+1,len(col),cells,words)

def choose(tables,words,page):
    grids=None
    result=[]
    for t in tables:
        act='keep'
        grid=t.extract()
        rows,cols=t.row_count,t.col_count
        def empty(row):return not any((s or '').strip() for s in row)
        if rows==1:
            revised=extend(t,words)
            if revised is not None:
                grid,act=revised,'extend'
        elif any(empty(row) for row in grid) or any(empty(col) for col in zip(*grid)):
            if grids is None: grids=witness(page)
            revised=refit(t,words,grids)
            if revised is not None:
                grid,act=revised,'refit'
        result.append((act,grid))
    return result,grids is not None
