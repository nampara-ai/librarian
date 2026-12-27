"""Counterfactual application of previously measured profile scores by batch.
Data source metadata forms evaluation batches only after the strip classification."""
from measure import *
summary={}
for g in ['script4','bilingual4']:
 q=json.load(open(D/(g+'-results.json')))
 assert q['program']==sha(D/'advisor.py')
 if g=='script4':a,b=[json.load(open(W/g/f))for f in ['candidate/summary.json','declared.json']];binaries=[a['binary'],b['binary']]
 else:
  d=json.load(open(W/g/'summary.json'))
  a,b=d['auto'],d['declared'];binaries=[d['binary']]*2
 keys=[k for k in q['groups']if k!='eng']
 assert all(q['groups'][k]['n']==a['groups'][k]['n']==b['groups'][k]['n']==4 for k in keys)
 table={}
 for tag in ('automatic','all_declared','if_reviewed_suggestions_accepted'):
  rows=[]
  for k in keys:
   vote=q['groups'][k]['batch']
   use=tag=='all_declared' or tag=='if_reviewed_suggestions_accepted' and vote
   if use and tag!='all_declared':assert vote==k,'No OCR outcome for mismatched packs'
   rows.append((b if use else a)['groups'][k]['means'])
  table[tag]={m:sum(r[m]for r in rows)/len(rows)for m in ('CER','trigram_F1')}
 summary[g]=dict(automatic_binary=binaries[0],declared_binary=binaries[1],pages=4*len(keys),operator_acceptance_projection=table)
(D/'effect.json').write_text(json.dumps(summary,indent=2))
