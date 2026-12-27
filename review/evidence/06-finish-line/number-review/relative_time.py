"""Estimate the paired elapsed-time ratio for two CLI runs, resampling PDFs."""
import json,random,statistics,sys
from pathlib import Path
src=Path(sys.argv[1])
raw=json.loads(src.read_bytes())
r=random.Random(81461226)
pairs=[(row['legacy']['wall'],row['regular']['wall']) for row in raw['pairs']]
def ratio(x):return sum(b for a,b in x)/sum(a for a,b in x)-1
boot=sorted(ratio(r.choices(pairs,k=len(pairs))) for _ in range(20000))
print(json.dumps(dict(n=len(pairs),observed_ratio_minus_one=ratio(pairs),paired95=[boot[499],boot[19499]],
                      faster=sum(a>b for a,b in pairs),slower=sum(a<b for a,b in pairs),
                      note='This 12-file synthetic check is descriptive. It does not measure interference by concurrent processes.'),indent=2))
