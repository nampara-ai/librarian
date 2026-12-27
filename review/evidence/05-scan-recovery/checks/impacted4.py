"""Repeat every hidden-text input with the post-freeze numeric patch.
The patch can run only in a page with a hidden transcript. No filenames or
case-level comparisons are emitted. Abort on missing word data or any difference.
"""
from perf import *
import tempfile
out=W/'verification4'
out.mkdir(exist_ok=True)
def rerun(h,g):
 d=W/'runs'/('mix4'+h)/g
 if not (d/'time.json').exists():return False
 dest=out/(g+h+'.json')
 if dest.exists():return True
 ids=list((d/'md').glob('*.layout.json'))
 assert len(ids)==json.loads((d/'time.json').read_bytes())['n']
 redo=[]
 for f in ids:
  x=json.loads(f.read_bytes())
  assert len(x['pages'])>0
  if any('words' not in pg or any(w.get('hidden')for w in pg['words']) for pg in x['pages']):redo.append(f.name[:-len('.layout.json')])
 record=dict(group=g,half=h,documents=len(ids),hidden=len(redo),binary=hashlib.sha256(Path('safe-opt').read_bytes()).hexdigest())
 with tempfile.TemporaryDirectory(dir=W) as temp:
  test=Path(temp);sub=test/'src';sub.mkdir()
  for name in redo:shutil.copyfile(d/'pdfs'/(name+'.pdf'),sub/(name+'.pdf'))
  if redo:
   cmd=[W/'safe-opt','--library',W/'optical-lab','parse',sub,'-o',test/'md','--create-output','--link-labels','--words','--furniture','--json','--jobs','2','--pdfium',os.environ['PDFIUM'],'--ocr=multilingual']
   p=subprocess.run(cmd,stdout=subprocess.PIPE,stderr=subprocess.PIPE,env={**os.environ,'TESSDATA_PREFIX':str(W/'readings/lang')})
   assert not p.returncode
  changed=0
  for name in redo:
   fid=name+'.md'
   if (d/'md'/fid).read_bytes()!=(test/'md'/fid).read_bytes():changed+=1
  record['changed_md']=changed
  print(record,flush=True)
  dest.write_text(json.dumps(record))
  if changed:raise RuntimeError('Run a full separate profile')
 return True
if __name__=='__main__':
 while not (W/'safe4ready').exists():time.sleep(3)
 for h in ['dev','hold']:
  for g in ['text','table']:
   while not rerun(h,g):time.sleep(6)
