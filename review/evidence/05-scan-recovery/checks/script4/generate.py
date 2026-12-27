"""Render a pinned script-routing challenge from Unicode's UDHR translations."""
from pathlib import Path
import sys,io,hashlib,ctypes,subprocess,json,unicodedata,os
from xml.etree import ElementTree as ET
from PIL import Image,ImageDraw,ImageFont,features
from fontTools.ttLib import TTFont
D=Path(__file__).resolve().parent
sys.path.insert(0,str(D.parent/'unseen4'))
from prepare import clean,raster,encode,degrade,key,sha
from score import read,write

revision="e6a1b6f8cb048fba115d6b81bab47875a4eca0d8"
scripts=dict(ben="Bengali",sin="Sinhala",kan="Kannada",tam="Tamil",tel="Telugu",hin="Devanagari",arb="Arabic",tha="Thai",eng="")
styles=['sans','serif','faded_sans','faded_serif']

def wrap(s,lang,font,direction):
 if lang=="tha":
  lib=ctypes.CDLL("libthai.so.0")
  idx=(ctypes.c_int*len(s))()
  n=lib.th_brk(s.encode("tis-620"),idx,len(s))
  assert 0<n<len(s)
  bounds=[0]+list(idx[:n])+[len(s)]
  chunks=[s[a:b] for a,b in zip(bounds,bounds[1:])]
 else:chunks=[x+' 'for x in s.split()]
 out=[];line=''
 for part in chunks:
  if line and font.getlength((line+part).strip(),direction=direction)>1300:out.append(line.strip());line=''
  line+=part
 if line.strip():out.append(line.strip())
 return out

def generate():
 assert features.check("raqm")
 (D/"data").mkdir(exist_ok=True);(D/"inputs").mkdir(exist_ok=True)
 truth={};cases={};sources={}
 root=Path(os.environ.get('NOTO_ROOT','/usr/share/fonts/truetype/noto'))
 for l,script in scripts.items():
  url=f"https://raw.githubusercontent.com/unicode-org/udhr/{revision}/data/udhr/udhr_{l}.xml"
  doc=D/'data'/f"{l}.xml"
  if not doc.exists():subprocess.run(["curl","--retry","3","-fsSL",url,"-o",doc],check=True)
  tree=ET.parse(doc)
  articles=tree.findall('{*}article')
  assert len(articles)==30
  sources[l]=dict(url=url,sha256=sha(doc),fonts={})
  direction="rtl" if l=='arb'else "ltr"
  for j,kind in enumerate(styles):
   name=("NotoNaskhArabic" if j%2 and l=="arb" else ("NotoSerif"if j%2 else "NotoSans")+script)+"-Regular.ttf"
   fp=root/name
   sources[l]['fonts'][name]=sha(fp)
   cmap=TTFont(fp).getBestCmap()
   font=ImageFont.truetype(str(fp),42,layout_engine=ImageFont.Layout.RAQM)
   lo,hi=[(0,8),(8,16),(16,23),(23,30)][j]
   text=" ".join(" ".join(" ".join(p.itertext()).split())for a in articles[lo:hi]for p in a.findall('.//{*}para'))
   text=text.replace("[","").replace("]","")
   missing=set(c for c in text if ord(c) not in cmap)
   assert not missing,(l,kind,missing)
   rows=wrap(text,l,font,direction)[:19]
   assert len(rows)>=12,(l,kind,len(rows))
   im=Image.new("L",(1500,1990),255);draw=ImageDraw.Draw(im)
   opts=dict(direction=direction,anchor='rt'if l=='arb'else'lt',font=font)
   for y,line in enumerate(rows):
    pos=(1400 if l=='arb'else 100,125+89*y)
    box=draw.textbbox(pos,line,**opts)
    assert box[0]>=40 and box[2]<=1460 and box[3]-box[1]<87,(l,kind,box)
    draw.text(pos,line,fill=26,**opts)
   uid=key('udhr-script4/'+l+'/'+kind).hex()[:20]
   buf=encode(im)
   if j>=2:buf=degrade(buf,uid)
   pdf=D/'inputs'/f"{uid}.pdf";raster(buf,pdf)
   assert clean("".join(rows)) and uid not in cases
   truth[uid]=rows
   cases[uid]=dict(input=sha(pdf),language=l,kind=kind,chars=len(clean("".join(rows))))
  print(l,flush=True)
 assert len(set(v["input"] for v in cases.values()))==len(set(clean(''.join(rs))for rs in truth.values()))==len(cases)==36
 write(D/'truth.json',truth)
 manifest=dict(cases=cases,sources=sources,truth=sha(D/'truth.json'))
 if (D/'manifest.json').exists():assert read(D/'manifest.json')==manifest
 else:write(D/'manifest.json',manifest)
 print('verified',len(cases),sum(i['chars'] for i in cases.values()))
if __name__=='__main__':generate()
