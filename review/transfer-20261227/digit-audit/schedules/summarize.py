"""Run in a transfer scratch directory containing out/{2ea807b,af6d684} and the original labelled folders."""
import sys
import json
from pathlib import Path
from collections import Counter
from diff_schedule import A, B, FAST, MODEL, report
import subprocess

E = Path(sys.argv[1]).resolve()
sys.path.insert(0,str(E))
import score

source = Path(sys.argv[2])
data = {}
alternates = tuple("alt"+prefix+short for prefix in ("slice","raster") for short in ("court","official","finance","papers") if (prefix,short)!=("raster","finance"))
for group in (*FAST, *MODEL, *alternates):
    counts, details = report(source,group)
    entry = dict(**counts,changes=details)
    if group in ('court','official','finance','papers'):
        rows = [score.score(group, rev) for rev in (A, B)]
        entry["rows"]=[score.aggregate(r) for r in rows]
        assert not any(page["tier"] == "missing" for run in rows for page in run)
        for metric in ('grid','period'):
            a = [h[metric] for r in rows[0] for h in r['hits']]
            b = [h[metric] for r in rows[1] for h in r['hits']]
            entry[metric+"_delta"]=dict(Counter(str(x)+"_to_"+str(y) for x,y in zip(a,b,strict=True)))
    if group=='paired':
        raw=subprocess.check_output([sys.executable,"-B", E/"paired/ledger_pilot.py","score","paired/corpus","out/"+B+"/paired","--versus","out/"+A+"/paired"])
        entry['positions']=json.loads(raw)['all']
    data[group]=entry
    print(group,entry,file=sys.stderr,flush=True)
print(json.dumps(data,indent=2))
