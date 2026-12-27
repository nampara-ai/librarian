from fields import *
import pyarrow.parquet as pq, io,json,subprocess,os
from PIL import Image,ImageOps
import fitz
url='https://huggingface.co/datasets/apoidea/pubtabnet-html/resolve/0d58324674ff93825c972f7fdfd2887e0ae0a247/data/validation-00000-of-00001.parquet'
src=P/'public.parquet'
if not src.exists():subprocess.run(['curl','-sfL',url,'--max-filesize','231000000','-o',str(src)],check=True)
assert sha(src)=='b09ed69c1e03ebfcf228c58bf41ed5e560d29a194971e9aff107e07ee6048037'
quarantine=[];ids=set()
def prior(name,markup):
 ids.update(re.findall(r'pmc\d+',name.lower()))
 if '<table' in markup:
  for t in BeautifulSoup(markup,'html.parser').find_all('table'):quarantine.append(key(t.get_text('')))
 else:quarantine.append(key(markup))
for z in json.load(open(W/'omni/labels.json')):
 for block in z['layout_dets']:
  if block.get('category_type')=='table':prior(z['page_info']['image_path'],block.get('html','') or '')
for l in (W/'pbdata/table.jsonl').read_text().splitlines():
 a=json.loads(l);prior(a['pdf'],a.get('expected_markdown','') or '')
for md in (W/'od/ground-truth/markdown').glob('*.md'):prior(md.name,md.read_text())
for md in (W/'sweep').rglob('*.pdf'):ids.update(re.findall(r'pmc\d+',md.name.lower()))
pool='\n'.join(quarantine)
pf=pq.ParquetFile(src)
rows=pf.read(columns=['imgid','html_table']).to_pylist()
order=sorted(range(len(rows)),key=lambda i:hashlib.sha256(('v1-pubtabs-'+str(rows[i]['imgid'])).encode()).digest())
count=Counter();seen=set(); candidates={}
for i in order:
 a=rows[i]
 tab=BeautifulSoup(a['html_table'],'html.parser').find('table')
 if not tab:count['no_table']+=1;continue
 try:t=decode(tab)
 except ValueError:count['invalid_grid']+=1;continue
 if not (4<=t['rows']<=24 and 3<=t['cols']<=12 and len(t['grid'])==t['rows']*t['cols']<=144):count['size_or_ragged']+=1;continue
 f=features(t)
 if f['number_at_label_pair'].total()<4 or len({r[0] for r in f['number_at_label_pair']})<2 or len({r[1] for r in f['number_at_label_pair']})<2:count['numeric_filter']+=1;continue
 label=key(tab.get_text(''))
 if label in pool or label in seen:count['duplicate']+=1;continue
 seen.add(label)
 kind='span' if any(r*b>1 for _,_,r,b,_ in t['cells']) else 'simple'
 if count[kind]>=72:count['reserve_full']+=1;continue
 candidates[i]=(kind,a,html_grid(t));count[kind]+=1
 if count['span']==count['simple']==72:break
print('draw',count,flush=True)
raw={}; ix=0
for b in pf.iter_batches(batch_size=96,columns=['image']):
 for part in b.to_pylist():
  if ix in candidates:raw[ix]=part['image']
  ix+=1
assert ix==len(rows)
counts=Counter(); out=[];labels={}; pics={}
for i,(kind,a,rendered) in candidates.items():
 if counts[kind]>=32:continue
 image=raw[i]
 article=image['path'].split('_')[0].lower()
 if article in ids:counts['document_overlap']+=1;continue
 img=Image.open(io.BytesIO(image['bytes'])).convert('L')
 if img.width>1450 or img.height>1200 or img.width*img.height>1050000:counts['dimensions']+=1;continue
 img=ImageOps.expand(img,border=18,fill=255).resize((2*(img.width+36),2*(img.height+36)),Image.Resampling.LANCZOS)
 name='pub'+str(a['imgid'])
 out.append(dict(id=name,filename=image['path'],kind=kind,source_sha256=hashlib.sha256(image['bytes']).hexdigest(),label_sha256=hashlib.sha256(a['html_table'].encode()).hexdigest()))
 pics[name]=img;labels[name]=a['html_table']
 counts[kind]+=1; ids.add(article)
print('sample',counts,flush=True)
assert counts['span']==counts['simple']==32
(P/'manifest.json').write_text(json.dumps(dict(url=url,source=sha(src),draw=count,counts=counts,selected=out),indent=2)+'\n')
(P/'truth.json').write_text(json.dumps(labels))
for z in ['bare','searchable']:(P/z).mkdir(exist_ok=True)
for name,img in pics.items():
 png=P/'crop.png';img.save(png,dpi=(144,144))
 fname=name+'.pdf'
 if not (P/'searchable'/fname).exists():
  subprocess.run(['tesseract',str(png),str(P/'searchable'/name),'-l','eng','--dpi','144','pdf'],env={**os.environ,'OMP_THREAD_LIMIT':'1'},check=True,stderr=subprocess.DEVNULL)
 with fitz.open(P/'searchable'/fname) as doc:
  outdoc=fitz.open(); page=outdoc.new_page(width=doc[0].rect.width,height=doc[0].rect.height)
  page.insert_image(page.rect,filename=str(png));outdoc.save(P/'bare'/fname,deflate=True);outdoc.close()
 png.unlink()
print('prepared',len(out))
