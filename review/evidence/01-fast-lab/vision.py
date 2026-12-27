"""Small, deterministic grid witness. Returns proposals, never invents text."""
import numpy as np
import pypdfium2 as pdfium

def runs(ink, span):
    # Horizontal binary erosion via doubling. Anchor = left end.
    stripe = ink
    n = 1
    while n < span:
        k = min(n, span-n)
        stripe = stripe[:, :-k] & stripe[:, k:]
        n += k
    if not stripe.size:
        return []
    edges = np.diff(stripe, axis=1, prepend=False, append=False)
    rows, xs = np.nonzero(edges)
    if len(xs)>8000:
        return []
    stripes=[]
    # Merge near-identical observations from neighbouring pixels of a thick rule.
    for y,lo,hi in zip(rows[::2].tolist(),xs[::2].tolist(),xs[1::2].tolist()):
        hi += span-2
        for s in reversed(stripes):
            if y-s[1] > 2: continue
            if min(s[3],hi)-max(s[2],lo) >= .8*max(s[3]-s[2],hi-lo):
                s[1]=y
                s[2]=min(s[2],lo)
                s[3]=max(s[3],hi)
                break
        else:
            stripes.append([y,y,lo,hi])
        if len(stripes)>500:
            return []
    return [((y+z)*.5,lo,hi) for y,z,lo,hi in stripes if z-y <= 5]

def dimensions(bitmap):
    # Designed for a 72 dpi grayscale PDFium image.
    h,w=bitmap.shape
    if min(w,h)<45: return []
    ink=bitmap<213
    hs=runs(ink,max(36,round(w*.095)))
    if len(hs)<3: return []
    vs=runs(ink.T,20)
    if len(vs)<3: return []
    links={}
    for i,(y,left,right) in enumerate(hs):
        for j,(x,top,bottom) in enumerate(vs):
            if left-2<=x<=right+2 and top-2<=y<=bottom+2:
                a,b=i,len(hs)+j
                links.setdefault(a,set()).add(b)
                links.setdefault(b,set()).add(a)
    def distinct(lines):
        pts=[]
        for p in sorted(lines):
            if not pts or p-pts[-1]>3: pts.append(p)
        return pts
    regions=[]
    while links:
        pending=[next(iter(links))]
        seen=set()
        while pending:
            n=pending.pop()
            if n not in seen:
                seen.add(n)
                pending.extend(links.pop(n))
        ys=distinct(hs[i][0] for i in seen if i<len(hs))
        xs=distinct(vs[j-len(hs)][0] for j in seen if j>=len(hs))
        if len(ys)>=3 and len(xs)>=3 and xs[-1]-xs[0]>=w*.14:
            regions.append(dict(box=[xs[0],ys[0],xs[-1],ys[-1]],
                                shape=[len(ys)-1,len(xs)-1],xs=xs,ys=ys))
    return sorted(regions,key=lambda g:(g['box'][1],g['box'][0]))

def witness(page):
    w,h = page.get_size()
    if w*h>4_000_000 or max(w,h)>4000: return []
    bm=page.render(scale=1,grayscale=True)
    try:
        return dimensions(bm.to_numpy().reshape(bm.height,bm.width))
    finally:
        bm.close()

def split_candidate(boxes, words):
    """Reject missing or duplicated word IDs; two multirow grids separated in y.
    Input: visual proposals and (id, center_x, center_y) for a suspect native field.
    Coords in 72 dpi image space, origin top left. Returning None means abstention.
    """
    if len(boxes)!=2 or not words: return None
    top,bottom=sorted(boxes,key=lambda g:g['box'][1])
    if bottom['box'][1]-top['box'][3] < 4: return None
    seen=set()
    parts=[]
    for g in (top,bottom):
        x0,y0,x1,y1=g['box']
        group=[(i,x,y) for i,x,y in words if x0<=x<=x1 and y0<=y<=y1]
        occupied={(np.searchsorted(g['ys'],y,side='right'),np.searchsorted(g['xs'],x,side='right')) for i,x,y in group}
        if len({r for r,c in occupied})<2 or len({c for r,c in occupied})<2: return None
        keys=[i for i,x,y in group]
        if seen.intersection(keys) or len(set(keys))!=len(keys): return None
        seen.update(keys)
        parts.append(keys)
    if len(seen)!=len(words) or seen!={i for i,x,y in words}: return None
    return parts
