"""Recommend a specialist for review when every sampled page agrees.
Supply one or several PDFs as a batch. Never switch readers or alter files."""
import json,subprocess,sys,os
from pathlib import Path

def unanimous(row):
 result=dict(row)
 pack=row.get('suggested_pack')
 if row['sampled']<2 or not pack or row['support'].get(pack)!=row['sampled']:
  result.update(suggested_pack=None,action='abstain')
 result.update(rule='all sampled pages must agree',automatic_switch=False)
 return result

if __name__=='__main__':
 if any(x in ('-h','--help')for x in sys.argv[1:]):
  print(__doc__)
  print('Usage: python recommend.py INPUT.pdf [MORE.pdf ...]')
  sys.exit(0)
 cmd=[sys.executable,str(Path(__file__).with_name('advisor.py')),*sys.argv[1:]]
 p=subprocess.run(cmd,stdout=subprocess.PIPE,env={**os.environ,'OPENBLAS_NUM_THREADS':'1','MKL_NUM_THREADS':'1','OMP_NUM_THREADS':'1','OMP_THREAD_LIMIT':'1'})
 if p.returncode:sys.exit(p.returncode)
 print(json.dumps(unanimous(json.loads(p.stdout))))
