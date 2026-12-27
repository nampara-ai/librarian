from pathlib import Path
import os,sys,subprocess,hashlib,io,json,fitz,shutil
from PIL import Image
D=Path(__file__).resolve().parent; W=D.parent
sys.path.insert(0,str(W/'unseen4'))
from prepare import source,clean,sha,encode,P
from score import read,write,capture,aggregates
os.environ.update(OPENBLAS_NUM_THREADS='1',OMP_THREAD_LIMIT='1',OMP_NUM_THREADS='1',MKL_NUM_THREADS='1')
def digest(b):return hashlib.sha256(b).hexdigest()
def generate():
 root=D/'input';root.mkdir()
 prior=read(P/'manifest.json')
 hashes={e['pixels']for e in prior['cases'].values()}
 cases={};truth={}
 for l in ['de','es','fr','it','pt']:
  rows=read(P/'source'/(l+'.val.json'))['documents']
  ids=[t['img']['fname']for t in rows if t['img']['fname'] not in prior['selected'][l]]
  n=0
  for f in sorted(ids,key=lambda x:digest(('shadow261226'+x).encode())):
   b,labels=source(l,f)
   if digest(b)in hashes or len(clean(''.join(labels)))<80:continue
   hashes.add(digest(b));key=f'{l}{n}'
   im=Image.open(io.BytesIO(b)).convert('L'); im.thumbnail((980,980),Image.Resampling.LANCZOS)
   raw=subprocess.run(['tesseract','stdin','stdout','--dpi','100','-l','eng','-c','textonly_pdf=1','pdf'],input=encode(im),stdout=subprocess.PIPE,stderr=subprocess.PIPE,check=True).stdout
   path=root/(key+'.pdf')
   with fitz.open(stream=raw,filetype='pdf')as doc:
    assert len(doc)==1 and len(doc[0].get_images())==0
    p=doc[0];p.insert_image(p.rect,stream=b,overlay=False,keep_proportion=False)
    doc.save(path,deflate=True,no_new_id=True)
   cases[key]=dict(language=l,source=f,kind='transcript',pixels=digest(b),pdf=sha(path));truth[key]=labels
   n+=1
   if n==4:break
  assert n==4
 write(D/'truth.json',truth)
 group=dict(cases=cases,truth=sha(D/'truth.json'),program=sha(D/'compare.py'),protocol=sha(D/'protocol.txt'),measurement=sha(P/'score.py'),source_manifest=sha(P/'manifest.json'),reader=sha(shutil.which('tesseract')))
 if (D/'lock.json').exists():
  old=read(D/'lock.json')
  for k,v in cases.items():assert all(v[c]==old['cases'][k][c] for c in ['source','pixels'])
  assert group['truth']==old['truth']
  write(D/'replay.json',group)
 else:write(D/'lock.json',group)
 print('locked',len(cases),flush=True)
 return group
group=generate();prior=None;report={}
for tag in ['raw','safe']:
 assert group['truth']==sha(D/'truth.json') and all(sha(D/'input'/(i+'.pdf'))==v['pdf']for i,v in group['cases'].items())
 binary=W/(tag+'-opt')
 cmd=[binary,'--library',W/'optical-lab','parse',D/'input','-o',D/tag,'--create-output','--words','--furniture','--json','--jobs','1','--pdfium',os.environ['PDFIUM'],'--ocr=selective']
 r=subprocess.run(cmd,env={**os.environ,'PATH':str(W/'empty')},stdout=subprocess.PIPE,check=True)
 rows=[json.loads(x)for x in r.stdout.splitlines()]
 assert len(rows)==20 and all(not x.get('structure_pages') and 'error'not in x for x in rows)
 a,digest_a,missing=capture(D/tag,read(D/'truth.json'))
 report[tag]=dict(sha=sha(binary),ocr=sum(x['ocr_pages']for x in rows),missing=missing,output_digest=digest_a,**aggregates(a,sorted(a),group['cases'],prior))
 prior=a
 write(D/'summary.json',report)
 print(tag,report[tag]['ocr'],report[tag]['means'],flush=True)
