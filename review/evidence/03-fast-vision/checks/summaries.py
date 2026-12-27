from pathlib import Path
import json,csv,os,hashlib,subprocess,collections,statistics
W=Path.cwd()
D=Path('deliver2')
D.mkdir(exist_ok=True)
read=lambda p:json.loads(Path(p).read_text())
sha=lambda p:hashlib.sha256(Path(p).read_bytes()).hexdigest()
met={'table':['grits_trm_composite','grits_con','table_record_match'],'text_formatting':['semantic_formatting','normalized_title_accuracy','normalized_text_styling','normalized_latex','normalized_code_block'],'text_content':['content_faithfulness','normalized_text_correctness','normalized_order']}
def getpb(z):
 def load(h,g):
  p=W/'runs'/(z+h)/g/'scores.json'
  if not p.is_file():return None
  a=read(p);return a
 result={}
 for g,cols in met.items():
  a,b=[load(h,g)for h in ['dev','hold']]
  if not a or not b:continue
  assert a['n']==a['available'] and b['n']==b['available']
  m=result[g]={}
  for k in cols:
   def group(t):return dict(n=t['counts'].get(k,0),score=t['summary'].get(k,0))
   x,y=group(a),group(b)
   total=x['n']+y['n']
   if not total:continue
   m[k]=dict(dev=x,hold=y,full=dict(score=(x['n']*x['score']+y['n']*y['score'])/total,n=total))
 return result
def getod(z):
 u={'current':'current','vision':'vision','weight':'weight','routed':'vision','assisted':'weight'}[z]
 p=Path('od-'+u+'/report.json')
 if p.exists():return read(p)['engines']['selective'if z in ('assisted','routed')else'librarian']['scores']
 return {}
def timing(z):
 r={}
 for g in met:
  for h in ['dev','hold']:
   p=Path('runs')/(z+h)/g/'run-time.json'
   if p.exists():r[g+'-'+h]=read(p)
 return r
pins=read('pins.json')
pins.update(omnidocbench='aa1ee96d106dbe53d0ae59474d75c6e6d9b53fec',tabula_java='2cdf3b4fd3f7e921dca8cc6814cdd9316be40f0f',tesseract='5.5.0',eng_sha256=sha(os.environ.get('ENG_TRAINEDDATA','/usr/share/tesseract-ocr/5/tessdata/eng.traineddata')),native_freeze_sha256=sha('native-eval/freeze.json'))
profiles={}
for k in ['current','vision','routed','weight','assisted']:
 version={'current':'current','weight':'weight','assisted':'weight','vision':'vision','routed':'vision'}[k]
 commit={'current':'388df9c3a4c7ea65f5162813724152fa2321dcda','weight':'d77d3cc9668d3de98fb3a3d518b8828b5f0ba0a3','vision':'a545311fb685023a8dddfc32548d901101a9641c'}[version]
 p=profiles[k]=dict(commit=commit,sha256=sha(version+'-opt'),ocr='selective' if k in ('routed','assisted')else'off',od=getod(k),pb=getpb(k),raw_time=timing(k)if k!='current'else{})
 print(k,' '.join(m+' '+str(round(p['pb'][g][m]['full']['score'],6))for g,[m,*_] in met.items()if g in p['pb']))
ref=dict(grits_trm_composite=.7213,semantic_formatting=.6466,content_faithfulness=.8445)
r=dict(pins=pins,profiles=profiles,nutrient={'od':read('od-nutrient-rescore.json')['mean'],'pb':ref,'pb_source':'Nutrient DWS (Agentic). Leaderboard entry marked unverified. No local execution.'})
if Path('timing-final.json').is_file():r['paired_timing']=read('timing-final.json')
if Path('timing-quiet.json').is_file():r['timing_separate']=read('timing-quiet.json')
(D/'measurements.json').write_text(json.dumps(r,indent=2)+'\n')
with (D/'scores.csv').open('w')as f:
 c=csv.writer(f)
 c.writerow(['profile','build','ocr','corpus','group','metric','split','scored','score','nutrient_reference_full_only','gap_vs_full_reference'])
 for k,p in profiles.items():
  for g,mm in p['pb'].items():
   for met,vals in mm.items():
    for name,stat in vals.items():
     ext=ref.get(met) if name=='full' else None
     c.writerow([k,p['commit'][:7],p['ocr'],'ParseBench',g,met,name,stat['n'],stat['score'],ext,stat['score']-ext if ext else None])
  for name,vals in p['od'].items():
   for m,v in vals.items():
    if m=='documents':continue
    ext=r['nutrient']['od'][m] if name=='all' else None
    c.writerow([k,p['commit'][:7],p['ocr'],'OpenDataLoader','PDF',m,name,v['count'],v['mean'],ext,v['mean']-ext if ext else None])
if 'table' in profiles['weight']['pb']:
 stats=profiles['weight']['pb']['table']['grits_trm_composite']
 Path('scard.json').write_text(json.dumps(dict(val=stats['full']['score'],hold=stats['hold']['score'],sha=profiles['weight']['commit'][:7])))
