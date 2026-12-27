"""Run advisory CLI after the blind results. The test harness uses a reference to
assemble comparison batches. Only anonymized PDFs reach the subprocess."""
from measure import *
import tempfile
manifest=W/'script4'/'manifest.json'
data=json.loads(manifest.read_text())['cases']
paths={l:[W/'script4'/'inputs'/(i+'.pdf')for i,v in data.items()if v['language']==l]for l in ('ben','sin','tha')}
cases={'homogeneous_ben':paths['ben'],'homogeneous_sin':paths['sin'],'homogeneous_tha':paths['tha'],'conflict_ben_sin':paths['ben'][:2]+paths['sin'][:2],'mixed_ben_tha':paths['ben'][:3]+paths['tha'][:1]}
report={}
with tempfile.TemporaryDirectory(dir=D)as td:
 for k,files in cases.items():
  tmp=Path(td)/'input.pdf'
  with fitz.open()as doc:
   for i in files:
    with fitz.open(i)as src:doc.insert_pdf(src)
   doc.save(tmp)
  before=sha(tmp)
  resp=subprocess.run([sys.executable,str(D/'advisor.py'),str(tmp)],stdout=subprocess.PIPE,check=True)
  x=json.loads(resp.stdout)
  assert x['automatic_switch']is False and x['sampled']==4 and x['pages']==4
  assert sha(tmp)==before
  report[k]=x
  tmp.unlink()
 out=dict(program=sha(D/'advisor.py'),smoke=sha(Path(__file__)),manifest=sha(manifest),batches=report)
 (D/'smoke.json').write_text(json.dumps(out,indent=2))
 print(report)
