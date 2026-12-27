"""Rebuild exactly the sealed inputs without access to the prior data."""
from pathlib import Path
import json,os,subprocess,sys
from screen import P,funsd,sha
from scorefresh import fingerprint,load
os.chdir(P)
subprocess.run([sys.executable,'fetch.py'],check=True)
funsd()
assert fingerprint()==json.loads((P/'lock.json').read_text())
for g,examples in json.loads((P/'manifest.json').read_text()).items():
 d=P/'inputs'/g
 d.mkdir(parents=True,exist_ok=False)
 for name,digest in examples.items():
  src=P/'source'/g/name
  assert sha(src)==digest
  (d/name).hardlink_to(src)
 print(g,len(load(g)))
print('Verified frozen inputs, methods and protocol',sha(P/'lock.json'))
