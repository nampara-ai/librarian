"""Prepare the frozen visual experiment in a fresh scratch directory."""
import json
import subprocess
from pathlib import Path
from hashlib import sha256
from copy import deepcopy

import fitz

source = Path(__file__).with_name("truth.json").read_bytes()
assert sha256(source).hexdigest() == "4bd9ceefbf9ac4ff7cd9d20ad5e97ee8dae94325903dcd570feb47a4ee00b948"
records = json.loads(source)
Path('pdfs').mkdir(exist_ok=True)
for record in records:
    file = Path('pdfs') / (record['id'] + '.pdf')
    if not file.exists():
        data = subprocess.check_output([
            "curl", "-qfsSL", "--proto", "=https", "--proto-redir", "=https",
            "--max-time", "90", "--max-filesize", "10000000", record["url"]
        ])
        if sha256(data).hexdigest() != record['sha256']:
            raise ValueError(f"Publisher bytes changed for {file}")
        file.write_bytes(data)
    if sha256(file.read_bytes()).hexdigest() != record['sha256']:
        raise ValueError(f"Unexpected input {file}")

def digest(b):return sha256(b).hexdigest()
def pix(page):
 p=page.get_pixmap(matrix=fitz.Matrix(2,2),alpha=False)
 return digest(p.samples)
def freeze(file,rows):
 path=Path(file)
 path.write_text(json.dumps(rows,indent=2,ensure_ascii=False)+'\n')
 print(file,len(rows),sum(len(d['targets']) for d in rows),digest(path.read_bytes()),flush=True)
def fonts(doc,p):
 return [(tuple(data[1:]),digest(doc.extract_font(data[0])[3]),getmap(doc,data[0])) for data in p.get_fonts() if data[0]]
def getmap(doc,x):
 tp,key=doc.xref_get_key(x,'ToUnicode')
 if tp=='xref':return digest(doc.xref_stream(int(key.split()[0])))
 return key
freeze('truth.json',records)
single=[];paired=[];evidence=[]
for folder in ['single','paired']:Path(folder).mkdir(exist_ok=True)
for d in records:
 stem=d['id'];idx=d['targets'][0]['page']-1
 doc=fitz.open(f'pdfs/{stem}.pdf')
 original=pix(doc[idx])
 before=fonts(doc,doc[idx])
 doc.select([idx])
 out=Path('single')/(stem+'.pdf')
 doc.save(out,garbage=1,no_new_id=True)
 doc.close()
 doc=fitz.open(out)
 after=fonts(doc,doc[0])
 assert pix(doc[0])==original and before==after,stem
 one=deepcopy(d);one.update(original_page=idx+1,original_hash=d['sha256'],sha256=digest(out.read_bytes()),pages=1)
 for target in one['targets']:target['page']=1
 single.append(one)
 e=dict(id=stem,original_page=idx+1,orig_rgb_144dpi_sha256=original,unchanged_fonts_and_cmaps=True,slice_rgb_identical=True)
 evidence.append(e)
 if d['kind']!='named_variant':continue
 selected={'s084':['ArnoPro-Italic'],'s159':['VerlagText-Light','VerlagText-Bold'],'s164':['VoltaModernText-75Bold','VoltaModernText-55Roman']}[stem]
 removed={}
 for xref,ext,kind,font,*rest in doc[0].get_fonts():
  if font.split('+')[-1] in selected and getmap(doc,xref)!='null':
   removed[xref]=dict(name=font,ToUnicode=getmap(doc,xref))
   doc.xref_set_key(xref,'ToUnicode','null')
 assert removed
 new=Path('paired')/('v'+stem[1:]+'.pdf')
 doc.save(new,garbage=0,no_new_id=True)
 doc.close()
 doc=fitz.open(new)
 assert pix(doc[0])==original
 assert [(a,b) for a,b,_ in fonts(doc,doc[0])]==[(a,b) for a,b,_ in before]
 e.update(removed=removed,variant_rgb_identical=True)
 v=deepcopy(one)
 v.update(kind='controlled_no_map',id=new.stem,source=stem,sha256=digest(new.read_bytes()))
 paired.append(v)
 print('paired',new.stem,flush=True)
freeze('single.json',single)
freeze('paired.json',paired)
Path('evidence.json').write_text(json.dumps(evidence,indent=2)+'\n')

# Verify the same visible pages and selected ToUnicode digests as in the
# blind run. The original slice writer minted nondeterministic trailer IDs.
assert json.loads(Path('evidence.json').read_bytes()) == json.loads(
    Path(__file__).with_name('evidence.json').read_bytes()
)
