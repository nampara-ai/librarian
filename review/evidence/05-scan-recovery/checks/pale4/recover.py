"""Conservatively lift faint dark text on bright paper. Keep input geometry."""
import numpy as np
from scipy.ndimage import maximum_filter, uniform_filter, label, find_objects
from PIL import Image
import sys

def recover(im):
    """Return the original PIL object on abstention, else a new grayscale image."""
    if min(im.size)<220 or max(im.size)>4200 or im.width*im.height>6000000:
        return im,'size'
    paper=np.array(im.convert('L'),dtype=np.uint8)
    if np.median(paper[::4,::4])<158:
        return im,'dark'
    # Use local paper estimates, where slow illumination drift can exceed the ink signal.
    scale=max(1,min(im.size)//420)
    lum=paper.astype(np.float32)
    base=uniform_filter(lum,3)
    background=uniform_filter(maximum_filter(base,10*scale+1),6*scale+1)
    residual=background-lum
    noise=float(np.median(np.abs(np.diff(lum[::6,::3],axis=1))))
    high=float(np.quantile(residual[::2,::2],.997))
    if not max(9.,3.5*noise)<high<110.:
        return im,'range'
    # Require many plausible, well-populated rows of independent glyph-like marks.
    cutoff=max(6.,2.5*noise,.37*high)
    mask=residual>=cutoff
    if not .002<mask.mean()<.18:
        return im,'density'
    blobs,n=label(mask)
    if n>min(mask.size/60,25000):
        return im,'clutter'
    centers=[]
    for item in find_objects(blobs):
        if item is None:continue
        y,x=item
        h,w=y.stop-y.start,x.stop-x.start
        if 3*scale<=h<=25*scale and scale<=w<=40*scale and .11<=w/h<=3.2:
            centers.append((x.start+x.stop,y.start+y.stop))
    if len(centers)<20:return im,'components'
    xs,ys=np.array(centers).T
    occupied=np.bincount(ys//(19*scale))
    if (occupied>=5).sum()<3 or np.ptp(xs)<im.width*.45:
        return im,'rows'
    # Map background noise to white and dark marks to near black, keeping antialiasing.
    floor=max(2.,noise*1.6,.08*high)
    mapped=np.clip(255-(residual-floor)*232/(high-floor),0,255).astype(np.uint8)
    return Image.fromarray(mapped),'lift'

if __name__=='__main__':
    import pathlib
    with Image.open(sys.argv[1]) as src:
        if pathlib.Path(sys.argv[2]).exists():raise ValueError('Output already exists')
        out,why=recover(src)
        out.save(sys.argv[2]); print(why)
