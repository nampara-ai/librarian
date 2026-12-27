from pathlib import Path
import sys,os,hashlib,json
P=Path('lab5');read=lambda p:json.loads(Path(p).read_bytes())
checks={}
for group in ['native','bare','rendered']:
 folder=Path('newhold5')/(group+'-candidate')
 saved=read(folder/'summary.json')
 blind=read(P/'blind/summary.json')[group]
 src=folder/'md'
 compare= P/'blind'/group/'md'
 eq=0;count=0
 for f in src.glob('*.md'):
  count+=1; eq+= f.read_bytes()==(compare/f.name).read_bytes()
 assert count==saved['reported'] and not saved['failed'] and not saved['missing']
 checks[group]=dict(runs=count,early_cli_equal_final=eq,identical_score=saved['all']==blind['after'],identical_digest=saved['output_digest']==blind['output_digest'])
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
for profile in ['recover','recoverfast','polyfinal','recoverrich']:
 for h in ['dev','hold']:
  for g in ['text','table']:
   q=P/'outputs'/(profile+h)/g
   sets=[{p.name:sha(p)for p in (q/k).glob('*.md')}for k in ('previous','current','race')]
   a,b,c=sets
   assert a.keys()==b.keys()==c.keys()
   checks[profile+'-'+h+'-'+g]=dict(n=len(a),reverted=sum(c[k]==a[k]!=b[k]for k in a),identical_to_earlier_candidate=sum(c[k]==b[k] for k in a),new=sum(c[k]not in(a[k],b[k])for k in a),changed_from_prior=sum(c[k]!=a[k]for k in a))
print(json.dumps(checks,indent=2));(P/'consistency.json').write_text(json.dumps(checks,indent=2))
