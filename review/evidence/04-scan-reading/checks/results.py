from pathlib import Path
import csv,json,hashlib,collections,statistics,shutil
read=lambda p:json.loads(Path(p).read_text())
sha=lambda p:hashlib.sha256(Path(p).read_bytes()).hexdigest()
out=Path('deliver3')
fields=['table','text_formatting','text_content']
mnames=['grits_trm_composite','semantic_formatting','content_faithfulness']
refs=dict(zip(mnames,[.7213,.6466,.8445]))
def scores(prefix):
 result={}
 for g,k in zip(fields,mnames):
  subtotal=0
  n=0
  r={}
  for half in ('dev','hold'):
   f=Path('runs',prefix+half,g,'scores.json')
   v=read(f)
   assert v['n']==v['available']
   size=v['counts'][k]
   score=v['summary'][k]
   r[half]={'n':size,'inputs':v['n'],'score':score}
   subtotal+=score*size
   n+=size
  r['full']={'n':n,'score':subtotal/n,'inputs':sum(v['inputs']for v in r.values())}
  assert n=={'table':503,'text_formatting':456,'text_content':506}[g]
  result[k]=r
 return result
keys=['old_off','old_tesseract','old_paddle','off','tesseract','paddle']
labels=['weight','assisted','paddle','goldfast','goldts','gold']
def summarize():
 a=dict(commit=Path('freeze.raw').read_text().strip(),sha256=sha('raw-opt'),controls={k:Path('freeze.'+k).read_text().strip() for k in ['track','guard']},parsebench_reference=refs)
 allpb=a['parsebench']={k:scores(t) for k,t in zip(keys,labels)}
 a['parsebench_intermediate']={k:scores(t)for k,t in [('8ed2422_Paddle','sprint'),('8ed2422_Tesseract','sprintts'),('46e70f4_Paddle','clean'),('46e70f4_Tesseract','cleants')] if Path('runs',t+'hold/table/scores.json').exists()}
 receipt=a['parse_receipts']={}
 for k,t in zip(keys[-3:],labels[-3:]):
  receipt[k]={}
  for h in ['dev','hold']:
   for g in ['text','table']:
    folder=Path('runs',t+h,g)
    r=read(folder/'time.json')
    assert r['sha']==a['sha256'] and not r['structure'] and len(r['affinity'])<=4
    entries=[json.loads(l) for l in (folder/'run.json').read_text().splitlines()]
    assert len(entries)==r['n']==len(list((folder/'md').glob('*.md')))
    assert all(x.get('model_calls')==0 for x in entries)
    receipt[k][h+'_'+g]={j:r[j] for j in ['n','pages','ocr','structure','affinity']}
 od=read(out/'checks/od-paired.json')
 a['dpbench']=od
 a['parsebench_paired']=read('goldpaired.json')
 a['timing']=read('timing-raw.json')
 a['outside_text']={k:read('fresh-text/runs/'+v+'/results.json')['groups']for k,v in zip(['old_tesseract','old_paddle','off','tesseract','paddle'],['baseline','ppbase','fast','rawts','rawpp'])}
 for k,g in a['outside_text'].items():
  assert all(not (r['failed']or r['missing']or r['exitcode']or r['structure_pages'])for r in g.values())
 a['outside_table']={}
 for k,v in zip(['old_tesseract','old_paddle','tesseract','paddle'],['baseline','ppbase/fresh-table/candidate','tsraw/fresh-table/candidate','ppraw/fresh-table/candidate']):
  d=read('fresh-table/'+v+'/summary.json')['cases']
  assert all(r['missing']==r['exit']==0 for r in d.values())
  a['outside_table'][k]={k:r['all']for k,r in d.items()}
 a['outside_table_paired']=read('fresh-table/same-reader-changes.json')
 a['blind']={k:read('fresh-blind/'+k+'/summary.json')['cases']['bare-selective']for k in ['baseline','candidate']}
 a['diagnostic']=read('exams/track-searchable/stats.json')
 (out/'measurements.json').write_text(json.dumps(a,indent=2)+'\n')
 with (out/'scores.csv').open('w',newline='') as f:
  w=csv.writer(f);w.writerow(['dataset','scope','metric','profile','n','score','nutrient_full_reference_or_rescored_split','delta'])
  for k,p in allpb.items():
   for m in mnames:
    for h,r in p[m].items():
     w.writerow(['ParseBench',h,m,k,r['n'],r['score'],refs[m]if h=='full'else '',(r['score']-refs[m])if h=='full'else ''])
  for k,p in od.items():
   for h,r in p.items():
    for m,t in r.items():w.writerow(['OpenDataLoader',h,m,k,t['n'],t['librarian'],t['nutrient'],t['delta']])
  for k,p in a['outside_text'].items():
   for g,r in p.items():
    for m,t in r['metrics'].items():w.writerow(['external text',g,m,k,r['files'],t,'',''])
  def tab(dataset,g,k,r):
   for m in ('teds','shape','number_at_label_pair','number','cell','same_row','same_col'):w.writerow([dataset,g,m,k,r['tables'],r[m] if isinstance(r[m],float)else r[m]['f1'],'',''])
  for k,p in a['outside_table'].items():
   for g,r in p.items():tab('PubTabNet 64',g,k,r)
  for k,p in a['blind'].items():tab('PubTabNet 48','bare-selective',k,p['all'])
 return a
if __name__=='__main__':summarize()
