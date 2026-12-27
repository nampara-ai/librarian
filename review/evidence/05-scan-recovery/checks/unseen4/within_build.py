"""Optional paired comparison of two profiles of the same candidate.
Run python within_build.py unseen4 candidate multilingual or
python within_build.py script4 selective multilingual.
"""
from pathlib import Path
import sys,json
from score import read
def compare(suite,a,b):
 assert suite in ('unseen4','script4')
 root=Path(__file__).resolve().parents[1]/suite
 if suite=='unseen4':
  import score as mod
  aggregate=mod.aggregates
 else:
  sys.path.insert(0,str(root))
  import evaluate as mod
  aggregate=mod.aggregate
 meta=mod.verify()
 truth=read(root/'truth.json')
 def fetch(stage):
  path=root/stage
  summary=read(path/'summary.json')
  assert summary['exit']==0 and summary['errors']==0 and summary['received']==summary['requested']==len(meta)
  assert summary['identity']['lock']==mod.sha(root/'lock.json')
  observations,digest,missing=mod.capture(path/'md',truth)
  assert digest==summary['output_digest']and missing==summary['missing']
  return summary,observations
 x,old=fetch(a);y,new=fetch(b)
 assert x['identity']==y['identity'] and x['binary']==y['binary']
 assert x.get('profile',{'mode':'selective'})['mode']=='selective' and y['profile']['mode']=='multilingual'
 result=dict(suite=suite,identity=x['identity'],binary=x['binary'],selective=x['output_digest'],multilingual=y['output_digest'],groups={})
 assert x['groups'].keys()==y['groups'].keys()
 for k in x['groups']:
  def match(item):
   if suite=='unseen4':return k==item['kind']or k==item['kind']+'_'+item['language']
   if k=='non_English':return item['language']!='eng'
   if k in ('clean','faded'):return item['language']!='eng' and item['kind'].startswith('faded')==(k=='faded')
   return k==item['language']
  ids=[i for i,r in meta.items()if match(r)]
  group=aggregate(new,ids,meta,old)
  assert group['means']==y['groups'][k]['means'] and group['n']==x['groups'][k]['n']
  result['groups'][k]=dict(n=group['n'],multilingual_minus_selective=group['vs_baseline'])
 return result
if __name__=='__main__':print(json.dumps(compare(*sys.argv[1:]),indent=2))
