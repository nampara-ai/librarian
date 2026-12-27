import sys,shutil,tempfile,os
from pathlib import Path
R=Path(__file__).resolve().parent
sys.path.insert(0,str(R.parent/'script4'))
from generate import *
from evaluate import aggregate,capture
from multilingual import language_profile
corpora={'ben':('Bengali-BRU','bn_bru'),'sin':('Sinhala-STB','si_stb'),'tel':('Telugu-MTG','te_mtg'),'tam':('Tamil-TTB','ta_ttb')}
os.environ.update(OMP_THREAD_LIMIT='1',OMP_NUM_THREADS='1',OPENBLAS_NUM_THREADS='1')
W=R.parent
root=R/'input';root.mkdir(exist_ok=True)
cases={};truth={};src={};fonts={}
for lang,(repo,slug)in corpora.items():
 url='https://raw.githubusercontent.com/UniversalDependencies/UD_'+repo+'/master/'+slug+'-ud-test.conllu'
 f=R/(slug+'.conllu')
 if not f.is_file():subprocess.run(['curl','-fsSL',url,'-o',f],check=True)
 src[lang]=dict(url=url,sha256=sha(f))
 sentences=sorted(set(x[9:].strip()for x in f.read_text().splitlines()if x.startswith('# text = ')),key=key)
 for j,kind in enumerate(styles):
  name=('NotoSerif'if j%2 else 'NotoSans')+scripts[lang]+'-Regular.ttf'
  fp=Path('/usr/share/fonts/truetype/noto')/name;fonts[name]=sha(fp)
  font=ImageFont.truetype(str(fp),42,layout_engine=ImageFont.Layout.RAQM)
  text=' '.join(sentences[j::4])
  chars=TTFont(fp).getBestCmap()
  text="".join(c if ord(c) in chars else " " for c in text)
  assert not any(ord(c) not in chars and c.isalpha() for c in text)
  lines=wrap(text,lang,font,'ltr')[:16];assert lines
  im=Image.new('L',(1500,max(930,225+90*len(lines))),255);draw=ImageDraw.Draw(im)
  for n,line in enumerate(lines):
   box=draw.textbbox((100,110+90*n),line,anchor='lt',font=font)
   assert box[2]<1490 and box[3]<im.height
   draw.text((100,110+90*n),line,fill=26,anchor='lt',font=font)
  uid=key('tree26/'+lang+kind).hex()[:16]
  b=encode(im);path=root/(uid+'.pdf')
  raster(b if j<2 else degrade(b,uid),path)
  truth[uid]=lines;cases[uid]=dict(input=sha(path),language=lang,kind=kind)
write(R/'truth.json',truth)
manifest=dict(cases=cases,sources=src,fonts=fonts,truth=sha(R/'truth.json'),script=sha(R/'test.py'),protocol=sha(R/'protocol.txt'),scorer=sha(D/'evaluate.py'))
if (R/'lock.json').exists():assert manifest==read(R/'lock.json')
else:write(R/'lock.json',manifest)
print('locked',len(cases),flush=True)
assert len(cases)==16
binary=W/'safe-opt'
profile,extra=language_profile()
groups={k: [i for i,x in cases.items()if x['language']==k]for k in corpora}
report=dict(binary=sha(binary),lock=sha(R/'lock.json'),languages=profile)
prior=None
for stage in ['auto','declared']:
 with tempfile.TemporaryDirectory(dir=R) as tmp:
  p=Path(tmp);out=p/'output';out.mkdir();elapsed=0
  for k,ids in (groups.items() if stage=='declared' else [('auto',list(cases))]):
   source=p/k;source.mkdir()
   for i in ids:os.link(root/(i+'.pdf'),source/(i+'.pdf'))
   library=W/'optical-lab' if k=='auto' else p/'empty'
   conf=p/(k+'.toml')
   conf.write_text('' if k=='auto' else '[processing]\nocr = "tesseract"\nocr_language = "'+k+'"\n')
   result=p/(k+'-out')
   cmd=[binary,'--config',conf,'--library',library,'parse',source,'-o',result,'--create-output','--words','--furniture','--json','--jobs','2','--pdfium',os.environ['PDFIUM'],'--ocr=multilingual' if k=='auto' else '--ocr=selective']
   r=subprocess.run(cmd,env={**os.environ,**extra},stdout=subprocess.PIPE,check=True)
   logs=[json.loads(x)for x in r.stdout.splitlines()]
   assert len(logs)==len(ids) and all(d.get('ocr_pages')==1 and not d.get('structure_pages') and 'error' not in d for d in logs)
   for i in ids:shutil.copyfile(result/(i+'.md'),out/(i+'.md'))
  obs,digest,missing=capture(out,truth)
  assert not missing
  report[stage]=dict(digest=digest,groups={label:aggregate(obs,g,cases,prior)for label,g in dict(groups,all=list(cases)).items()})
  print(stage,report[stage]['groups']['all']['means'],flush=True)
  prior=obs
  write(R/'summary.json',report)
