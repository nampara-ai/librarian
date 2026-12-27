from pathlib import Path
import sys,os,json,subprocess
sys.path.insert(0,str(Path.cwd()/'newhold5'))
import score as s
exe=Path(sys.argv[1]).resolve()
root=Path('lab5')/sys.argv[2]
stats={}
for group in ['native','bare','rendered']:
 meta=s.main_data(group)
 assert s.lock(group)==s.read(s.P/(group+'-lock.json'))
 orig=s.P/(group+'-baseline')
 out=root/group
 subprocess.run([exe,orig/'md',out,'md'],check=True,env={**os.environ,'ABLATION':'rich'})
 assert len(list((out/'md').glob('*.md')))==len(meta)
 left,dig=s.observe(meta,orig)
 assert dig==s.read(orig/'summary.json')['output_digest']
 right,r=s.observe(meta,out)
 v=stats[group]=dict(previous=s.totals(left),after=s.totals(right),paired=s.paired(meta,left,right),output_digest=r,changed=sum((p.read_bytes()!=(out/'md'/p.name).read_bytes()) for p in (orig/'md').glob('*.md')))
 print(group,v['changed'],{k:y['change']for k,y in v['paired']['metrics'].items() if y['change']},flush=True)
 (root/'summary.json').write_text(json.dumps(stats,indent=2))
