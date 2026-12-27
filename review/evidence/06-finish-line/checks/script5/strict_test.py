"""Test stricter post-study review rule on separate mixed batch combinations.
Only anonymized PDF pixels are passed to the suggestion command."""
from pathlib import Path
import json,hashlib,subprocess,tempfile,sys,fitz
D=Path(__file__).resolve().parent
def sha(f):return hashlib.sha256(f.read_bytes()).hexdigest()
base=D.parent/'bilingual4'
select=json.loads((base/'lock.json').read_text())['cases']
files={k:[base/'input'/(i+'.pdf')for i,x in select.items()if x['language']==k]for k in ('ben','sin','tam','tel')}
second=D.parent/'script4'
known=json.loads((second/'manifest.json').read_text())['cases']
thai=[second/'inputs'/(i+'.pdf')for i,x in known.items()if x['language']=='tha']
groups={'ben+tha':files['ben'][:3]+thai[-1:],'sin+tam':files['sin'][:3]+files['tam'][1:2],'ben+tel':files['ben'][-3:]+files['tel'][-1:],'sin+tha':files['sin'][-3:]+thai[:1],'ben':files['ben'],'sin':files['sin']}
report=dict(reader=sha(D/'advisor.py'),strict=sha(D/'recommend.py'),test=sha(Path(__file__)),cases={})
with tempfile.TemporaryDirectory(dir=D)as folder:
 for name,paths in groups.items():
  src=Path(folder)/'input.pdf'
  with fitz.open()as doc:
   for p in paths:
    with fitz.open(p)as d:doc.insert_pdf(d)
   doc.save(src)
  orig=sha(src)
  row=json.loads(subprocess.check_output([sys.executable,str(D/'recommend.py'),str(src)]))
  assert sha(src)==orig and row['automatic_switch']is False
  src.unlink()
  report['cases'][name]=row
  print(name,row['suggested_pack'],flush=True)
(D/'strict_test.json').write_text(json.dumps(report,indent=2))
