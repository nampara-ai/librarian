import compare as c
from pathlib import Path
import json
targets,tcs=c.corpus()
a={k:dict.fromkeys(c.KEYS,.5) for k in targets};b={k:dict.fromkeys(c.KEYS,.75) for k in targets}
assert c.aggregate(targets,a,b)['cluster_bootstrap_95']==[.25,.25]
with open('freeze.json','x') as f:json.dump(c.frozen(),f,indent=2)
print(len(targets),len(tcs))
