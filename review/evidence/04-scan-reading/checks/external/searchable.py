from pathlib import Path
from concurrent.futures import ThreadPoolExecutor
import os,subprocess,fitz
P=Path(__file__).parent
(P/'searchable').mkdir(exist_ok=True);(P/'bare').mkdir(exist_ok=True)
def make(inp):
 file=P/'searchable'/(inp.stem+'.pdf')
 if not file.exists():
  subprocess.run(['tesseract',str(inp),str(file.with_suffix('')),'-l','eng','--dpi','200','pdf'],env={**os.environ,'OMP_THREAD_LIMIT':'1'},check=True,stderr=subprocess.DEVNULL)
 doc=fitz.open(file)
 out=fitz.open();page=out.new_page(width=doc[0].rect.width,height=doc[0].rect.height)
 page.insert_image(page.rect,filename=str(inp))
 out.save(P/'bare'/file.name,deflate=True)
 return 1
with ThreadPoolExecutor(3) as pool: print(sum(pool.map(make, sorted((P/'images').glob('*')))))
