from results import scores,refs,read,sha,fields,mnames
from pathlib import Path
import csv,json,collections
dest=Path('deliver4')
def write(f,obj):Path(f).write_text(json.dumps(obj,indent=2,ensure_ascii=False)+'\n')
def sources():
 return {'prior':Path('freeze.raw').read_text().strip(),'rc':Path('freeze.recover').read_text().strip(),'final':Path('freeze.safe').read_text().strip()}
def aggregate():
 a=dict(versions=sources(),binary_sha256={k:sha(k+'-opt')for k in ('raw','recover','safe')},parsebench_reference=refs)
 a['commit']=a['versions']['final']
 pb=a['parsebench']={k:scores(z)for k,z in [('prior_rich','gold'),('prior_labels','oldlabels'),('off','recoverfast'),('paddle','recover'),('paddle_rich','recoverrich'),('multilingual','polyfinal'),('multilingual_rich','polyrich'),('multilingual_rc','mix4'),('multilingual_rc_rich','mix4rich')]}
 a['parsebench_receipts']={z:{h:{g:read(Path('runs',z+h,g,'time.json'))for g in ['text','table']}for h in ['dev','hold']}for z in ['recover','mix4','recoverfast','polyfinal']}
 assert all(j['sha']==a['binary_sha256']['safe' if z in ('recover','polyfinal') else 'recover']for z,w in a['parsebench_receipts'].items()for v in w.values()for j in v.values())
 a['projected']={z:{h:{g:read(Path('projection4',z+h,g,'summary.json'))for g in ['text','table']}for h in ['dev','hold']}for z in ['gold','mix4','recover','polyfinal']}
 a['language_replay']=[read(p)for p in sorted(Path('verification4').glob('*.json'))]
 a['dpbench']=read(dest/'checks/od-safe-paired.json')
 a['prior_dpbench']=read('deliver4/checks/od-previous-paired.json')
 a['dpbench_rc']=read(dest/'checks/od-paired.json')
 a['heading_attribution']=read('heading_losses.json')
 a['formatting_replay']=read('format_layers.json')
 a['reserved_pairs']=read('paired4.json')
 a['reserve_equivalence']={}
 for x,y in [('mix4','polyfinal'),('mix4rich','polyrich')]:
  for g in fields:
   def checks(z):return {p.name:sha(p)for p in Path('runs',z+'hold',g,'md').glob('*.md')}
   old,new=checks(x),checks(y)
   assert old and old.keys()==new.keys()
   a['reserve_equivalence'][x+'_'+g]=dict(count=len(old),changed=sum(old[k]!=new[k] for k in old))
 a['shadow']=read('shadow4/summary.json')
 a['synthetic_fade']=read('pale4/summary.json')
 a['profile_notes']=dict(dpbench='librarian is OCR off. paddle and multilingual are local OCR. All three use final code and plain Markdown.',parsebench='Visible labels in off, paddle, multilingual and multilingual_rc. Rich retains URLs. Off and rc used 33467a8. Final paddle and multilingual used 10efe32. Prior used 903197c.',paired='Paired reserved differences cover local builds. gold = prior rich, oldlabels = prior labels, recover and recoverrich = final Paddle, mix4 and mix4rich = multilingual RC. polyfinal and polyrich = final multilingual labels and rich.',external='See report for release candidate and final assignments, partitions and stress-test limitations.')
 a['timing']=read('memory4.json')
 a['receipts_timing']=read('receipt_memory4.json')
 a['number_review']=read('number-review/report.json')
 a['language_inbox']=read('bilingual4/summary.json')
 a['declared']=read('script4/declared.json')
 a['number_review_pairs']=read('number-review/paired_report.json')
 a['native_diagnostic']=read('title-diagnostic/aggregate.json')
 a['fresh_headings']={k:{t:read('headset4/'+k+'-'+t+'/summary.json')for t in ('baseline','candidate')}for k in ('native','searchable','bare')}
 a['fresh_scans']={k:read('unseen4/'+k+'/summary.json')for k in ('baseline','candidate','multilingual')}
 a['languages']={k:read('script4/'+k+'/summary.json')for k in ('baseline','candidate')}
 a['diagnostic']={k:read('ledger4/'+k+'/summary.json')for k in ('baseline','candidate','final')}
 a['number_test']={k:read('ledger-blind/'+k+'/summary.json')for k in ('baseline','candidate')}
 write(dest/'measurements.json',a)
 with (dest/'scores.csv').open('w')as f:
  w=csv.writer(f)
  w.writerow(['Benchmark','Profile','Subset','Score','Scored','Librarian','Nutrient reference','Difference','95% low','95% high'])
  for prof,v in a['dpbench'].items():
   for sub,items in v.items():
    for m,x in items.items():
     w.writerow(['OpenDataLoader',prof,sub,m,x['n'],x['librarian'],x['nutrient'],x['delta'],*x['page_bootstrap_95']])
  for prof,v in pb.items():
   for m,x in v.items():
    for sub,z in x.items():
     w.writerow(['ParseBench',prof,sub,m,z['n'],z['score'],*([refs[m],z['score']-refs[m]] if sub=='full' else ['','']),'',''])
 return a
if __name__=='__main__':aggregate()
