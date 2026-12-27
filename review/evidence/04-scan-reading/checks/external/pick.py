from urllib.parse import quote
import hashlib,json,subprocess,concurrent.futures,pathlib
P=pathlib.Path(__file__).resolve().parent
data=json.load(open(P/'labels.json'));(P/'images').mkdir(exist_ok=True)
rev='aa1ee96d106dbe53d0ae59474d75c6e6d9b53fec'
def name(e):return e['page_info']['image_path']
def has(e,x):return any(not t.get('ignore') and t['category_type']==x and t.get('html' if x=='table' else 'text') for t in e['layout_dets'])
ys=sorted([e for e in data if e['page_info']['page_attribute']['language']=='english'],key=lambda e:hashlib.sha256(name(e).encode()).hexdigest())
z=[e for e in ys if has(e,'table')][:24]
z+=[e for e in ys if has(e,'title') and e not in z][:24]
json.dump(z,open(P/'ground.json','w'));print(len(z),flush=True)
def get(e):
 p=P/'images'/name(e)
 if p.exists():return True
 cmd=['curl','-fLs','--retry','1','--max-time','45','https://huggingface.co/datasets/opendatalab/OmniDocBench/resolve/'+rev+'/images/'+quote(name(e)),'-o',str(p)]
 return subprocess.run(cmd).returncode==0
with concurrent.futures.ThreadPoolExecutor(5) as pool:print(sum(pool.map(get,z)))
