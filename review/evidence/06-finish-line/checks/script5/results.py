from measure import *
from collections import Counter
def score(g):
 record=D/(g+'.cache')
 data=json.loads(record.read_text());pages=data.pop('picks')
 source=W/g/('lock.json' if g=='bilingual4'else'manifest.json')
 meta=json.loads(source.read_text())['cases']
 assert set(meta)==set(pages)and data['program']==sha(D/'advisor.py')
 inputs=W/g/('input'if g=='bilingual4'else'inputs')
 assert all(sha(inputs/(uid+'.pdf'))==meta[uid]['input']for uid in pages)
 data.update(manifest=sha(source),sealed_predictions=sha(record),pages=len(pages),groups={})
 for lang in sorted(set(v['language']for v in meta.values())):
  ids=[k for k,v in meta.items()if v['language']==lang]
  readings=[pages[i]for i in ids]
  votes=Counter(propose(y)or'abstain'for y in readings)
  faded=Counter(propose(pages[i])or'abstain'for i in ids if meta[i]['kind'].startswith('faded'))
  data['groups'][lang]=dict(n=len(ids),votes=dict(votes),faded_votes=dict(faded),batch=choose(readings) if len(readings)<=LIMIT else None)
 data['votes']=dict(Counter(propose(y)or'abstain'for y in pages.values()))
 out=D/(g+'-results.json');out.write_text(json.dumps(data,indent=2,sort_keys=True))
 print(g,len(pages),data['votes'],data['elapsed_s'],data['peak_self_kib'],data['peak_child_kib'])
 for k,v in data['groups'].items():print(k,v)
if __name__=='__main__':score(sys.argv[1])
