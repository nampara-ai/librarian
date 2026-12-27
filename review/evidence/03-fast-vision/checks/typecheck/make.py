import os,resource,json,time,signal,hashlib,random,re,sys,subprocess,math,collections
from pathlib import Path
import fitz
fitz.TOOLS.mupdf_display_errors(False)
fitz.TOOLS.mupdf_display_warnings(False)
P=Path(__file__).resolve().parent
root=P.parent/'sweep'
def digest(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def getwords(page):
 raw=page.get_text('rawdict',flags=fitz.TEXTFLAGS_RAWDICT & ~fitz.TEXT_PRESERVE_IMAGES)
 out=[]
 for block in raw['blocks']:
  for line in block.get('lines',[]):
   if line['dir']!=(1.,0.):continue
   for sp in line['spans']:
    size=sp['size']
    if not 6<=size<=32 or sp.get('alpha',255)<200 or not (sp.get('char_flags',8)&24):continue
    ch=sp['chars']
    if not 0<len(ch)<=3000 or any(len(c['c'])!=1 for c in ch):continue
    text=''.join(c['c']for c in ch)
    for m in re.finditer(r'(?<!\S)[a-zA-Z]{3,32}(?!\S)',text):
     word=m[0];cc=ch[m.start():m.end()];l,base=cc[0]['origin']; r=cc[-1]['bbox'][2]
     if any(c.get('synthetic') for c in cc):continue
     if not (2<=l<r<page.rect.width-2 and size+1<base<page.rect.height-0.3*size):continue
     stretch=(r-l)/fitz.get_text_length(word,fontsize=size)
     if not .65<=stretch<=1.55:continue
     out.append(dict(token=word,x=l,y=base,size=size,w=r-l,scale=stretch,bold=bool(sp['flags']&16),italic=bool(sp['flags']&2)))
     if len(out)>850:return []
 # remove duplicate source lettering and physical collisions
 bands=collections.defaultdict(list);bad=set()
 for i,a in enumerate(out):
  y=int(a['y']//4)
  for b in range(y-2,y+3):
   for j in bands[b]:
    c=out[j]
    if abs(a['y']-c['y'])<.35*min(a['size'],c['size']) and min(a['x']+a['w'],c['x']+c['w'])-max(a['x'],c['x'])>.3*min(a['w'],c['w']):bad.update((i,j))
  bands[y].append(i)
 return [a for i,a in enumerate(out)if i not in bad]
def inspect(src,digest):
 doc=fitz.open(src)
 if doc.is_repaired or doc.needs_pass or not 0<len(doc)<=80:return
 options=[]
 for n in range(min(3,len(doc))):
  page=doc[n]
  if page.rotation or not 250<=page.rect.width<=1000 or not 250<=page.rect.height<=1200:continue
  words=getwords(page)
  if not 40<=len(words)<=850 or sum(not w['bold'] and not w['italic'] for w in words)<10:continue
  score=sum(sum(w[f] for w in words)>=3 for f in ('italic','bold'))
  options.append((score,len(words),-n,words))
 if options:
  _,_,n,words=max(options);n=-n
  entry=dict(path=str(src.relative_to(root)),sha256=digest,page=n,words=words)
  (P/'tmp.json').write_text(json.dumps(entry))
def generate(entry,name):
 src=root/entry['path'];doc=fitz.open(src);page=doc[entry['page']]
 pix=page.get_pixmap(dpi=180,colorspace=fitz.csRGB,alpha=False,annots=False)
 out=fitz.open();p=out.new_page(width=page.rect.width,height=page.rect.height);p.insert_image(p.rect,pixmap=pix)
 shape=p.new_shape()
 for w in entry['words']:
  pt=fitz.Point(w['x'],w['y'])
  shape.insert_text(pt,w['token'],fontname='helv',fontsize=w['size'],render_mode=3,morph=(pt,fitz.Matrix(w['scale'],1)))
 shape.commit()
 out.save(P/'input'/(name+'.pdf'),deflate=True,compression_effort=1)
def guard(fn,*args):
 pid=os.fork()
 if pid==0:
  try:
   resource.setrlimit(resource.RLIMIT_AS,(800<<20,800<<20))
   resource.setrlimit(resource.RLIMIT_CPU,(3,4))
   signal.alarm(7)
   fn(*args)
  except BaseException:
   import traceback;traceback.print_exc();os._exit(1)
  os._exit(0)
 return os.waitpid(pid,0)[1]==0
if __name__=='__main__':
 (P/'input').mkdir()
 rng=random.Random(271828)
 files=sorted(p for d in root.iterdir()for p in d.rglob('*.pdf')if not p.is_symlink() and p.is_file() and p.stat().st_size<2000000)
 rng.shuffle(files);files.sort(key=lambda f:'pdfjs' in str(f))
 seen=set();candidate=[];selected=[];counts=collections.Counter()
 targets=dict(italic=20,bold=28,plain=12)
 for p in files:
  h=digest(p)
  if h in seen:continue
  seen.add(h);(P/'tmp.json').unlink(missing_ok=True)
  if not guard(inspect,p,h) or not (P/'tmp.json').is_file():continue
  e=json.loads((P/'tmp.json').read_text())
  c={s:sum(w[s]for w in e['words'])for s in ('bold','italic')}
  group=next((s for s in ('italic','bold') if c[s]>=3 and counts[s]<targets[s]),None)
  if not sum(c.values()) and counts['plain']<12:group='plain'
  if group:
   e['group']=group;counts[group]+=1;selected.append(e)
  elif max(c.values())>=3 or sum(c.values())==0:candidate.append(e)
  if len(selected)==60 or len(seen)==550:break
 for e in candidate[:60-len(selected)]:e['group']='reserve';selected.append(e)
 print('searched',len(seen),'selected',len(selected),dict(counts),flush=True)
 truth={}
 for i,e in enumerate(selected):
  name='page%03d'%i
  if guard(generate,e,name):truth[name]=e
  if i%10==0:print(i,len(truth),flush=True)
 (P/'truth.json').write_text(json.dumps(truth))
 print(len(truth),'fixtures',sum(len(t['words'])for t in truth.values()),'words',flush=True)
