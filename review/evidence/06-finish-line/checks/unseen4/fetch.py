import hashlib,subprocess,concurrent.futures,json
from pathlib import Path
def sha(p):return hashlib.sha256(Path(p).read_bytes()).hexdigest()
def get(r):
 p=Path('source',r['name']);p.parent.mkdir(exist_ok=True)
 if not p.is_file():
  tmp=p.with_suffix('.'+p.suffix[1:]+'.part')
  proc=subprocess.run(['curl','-fsSL','--retry','1','--max-time','90','--max-filesize',str(r['size']),r['browser_download_url'],'-o',tmp])
  if proc.returncode:print('Failed',p,flush=True);tmp.unlink(missing_ok=True);return
  tmp.rename(p)
 assert p.stat().st_size==r['size']
 print(p,p.stat().st_size,sha(p),flush=True)
if __name__=='__main__':
 assets=[r for r in json.load(open('gh.json'))['assets']if '.val.' in r['name']]
 with concurrent.futures.ThreadPoolExecutor(4)as e:list(e.map(get,assets))
