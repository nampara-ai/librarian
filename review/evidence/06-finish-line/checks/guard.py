"""Offline aggregate regression check for compatible full-run receipts."""
from pathlib import Path
from argparse import ArgumentParser
import json, math, sys
parser=ArgumentParser(description=__doc__)
parser.add_argument('directory',type=Path,nargs='?',default=Path(__file__).resolve().parent)
args=parser.parse_args()
def read(name):return json.loads((args.directory/name).read_bytes())
issues=[]
def verify(expr,message):
 if not expr:issues.append(message)
def same_or_up(x,label):
 verify(math.isfinite(x) and x>=-1e-10,label+' changed by '+str(x))
prior=read('race-previous.json')
checks=0
for profile in ('librarian','paddle','multilingual'):
 for part in ('all','holdout','development'):
  for m,expected in zip(('overall','nid','teds','mhs'),{'all':[200,200,42,107],'holdout':[100,100,25,44],'development':[100,100,17,63]}[part]):
   v=prior[profile][part][m]
   key='/'.join([profile,part,m])
   verify(v['n']==expected,key+' count')
   verify(abs(v['delta']-(v['librarian']-v['previous']))<1e-10,key+' inconsistent delta')
   same_or_up(v['delta'],key)
   verify(v['losses']==0,key+' individual page declines')
   checks+=1
pb=read('race-pb.json')
for profile in ('recover','recoverfast','polyfinal','recoverrich'):
 for group,expected in (('text_content',506),('text_formatting',456),('table',503)):
  g=pb[profile][group]
  verify(g['full']['n']==expected,profile+' '+group+' count')
  for part in ('dev','hold','full'):
   v=g[part];key='/'.join([profile,part,group])
   verify(abs(v['delta']-(v['score']-v['previous']))<1e-10,key+' inconsistent delta')
   same_or_up(v['delta'],key)
   verify(v['lower']==0,key+' individual case declines')
   verify(v['previous_mismatches']==0,key+' baseline replay mismatch')
   checks+=1
for arm in ('native','bare','rendered'):
 entry=read('blind.json')[arm]
 for k,v in entry['paired']['metrics'].items():
  sign=-1 if k in ['negative_page_alarm_rate','plain_marked_rate']else 1
  same_or_up(sign*v['change'],arm+'/'+k)
  checks+=1
for dataset,v in read('race-aux.json').items():
 verify(v['prior_markdown_mismatches']==0,dataset+' prior output mismatches')
 verify(v['changed_letters_or_numbers']==0,dataset+' changed transcript')
 verify(v['changed_block_text']==0,dataset+' changed block text')
inventory=read('conservation.json')
for family,count in [('dp',600),('pb',4040),('fresh',112)]:
 rows=[v for k,v in inventory.items() if k.startswith(family+'-')]
 verify(sum(r['inputs'] for r in rows)==count,family+' output count')
 for k in ['different_alnum_count','different_digit_count','different_numeric_tokens']:
  verify(all(r[k]==0 for r in rows),family+' '+k)
 if family!='dp':verify(all(r['different_ordered_alnum']==0 for r in rows),family+' order')
print(sum(r['inputs'] for r in inventory.values()),'output pairs across modes')
print(checks,'quality comparisons plus auxiliary text checks')
for issue in issues:print('REVIEW',issue)
print('Quality checks passed' if not issues else 'Quality checks need review')
print('Speed and field review are reported separately. A score tie can hide different output.')
if issues:sys.exit(1)

# Latest release checks. Run in a new process only after all previous checks pass.
files=read("lab6/files.json")
for key,expected in {"dp-paddle":200, "dp-librarian":200, "dp-multilingual":200, "fresh-native":33, "fresh-bare":46, "fresh-rendered":33, "pb-dev-text":253, "pb-hold-text":254, "pb-dev-table":211, "pb-hold-table":292}.items():
 if files[key]["files"]!=expected or files[key]["different"]!=0:
  sys.exit("Final output mismatch "+key)
for name in ["packtest.json","packtest36.json"]:
 a,b=read(name),read("lab6/"+name)
 for k in ["auto","approved"]:
  if a[k]["digest"]!=b[k]["digest"]:sys.exit("Language comparison changed")
print("Final CLI checks passed on 1,722 outputs and both language studies")
