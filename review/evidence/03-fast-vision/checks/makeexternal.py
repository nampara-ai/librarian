from pathlib import Path
import json,csv,shutil,hashlib,collections,io
p=Path('external-tabula')
files=list(sorted(p.rglob('*.pdf'))); ref={p.stem:p for p in p.rglob('*.csv')}
at=Path('extra-tab');at.mkdir(exist_ok=True); (at/'native').mkdir(exist_ok=True)
src={};allstems=collections.Counter(f.stem for f in files)
digests={hashlib.sha256(f.read_bytes()).digest() for u in ('pbdata/docs','od/pdfs','sweep') for f in Path(u).rglob('*.pdf') if f.is_file()}
n=0;shared=0
for i,f in enumerate(files):
 token=hashlib.sha256(f.read_bytes()).digest()
 if token in digests:shared+=1;continue
 digests.add(token);id=f'doc{i:03}';n+=1;shutil.copyfile(f,at/'native'/(id+'.pdf'))
 if f.stem in ref and allstems[f.stem]==1:
  csvdata=ref[f.stem].read_bytes()
  try:csvtext=csvdata.decode('utf-8-sig')
  except UnicodeError:csvtext=csvdata.decode('cp1252')
  src[id]=list(csv.reader(io.StringIO(csvtext)))
print('Tabula',len(files),'distinct novel',n,'duplicates',shared,'paired',len(src)); (at/'truth.json').write_text(json.dumps(src))
