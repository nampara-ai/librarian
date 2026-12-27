from fetch import sha,get
from pathlib import Path
import concurrent.futures,hashlib,json
pin='27be4271b251c256f695acbade9a801bffe85994'
base='https://raw.githubusercontent.com/zzzDavid/ICDAR-2019-SROIE/'+pin+'/'
def eligible():
 files={r['path']:r['size']for r in json.load(open('zzzDavid-ICDAR-2019-SROIE.gh'))['tree'] if 'size'in r}
 ids=[Path(k).stem for k in files if k.startswith('data/img/') and k.endswith('.jpg') and 'data/box/'+Path(k).stem+'.csv'in files]
 for s in sorted(ids,key=lambda z:hashlib.sha256(('ledger4/'+z).encode()).digest())[:24]:
  for k in ['data/img/'+s+'.jpg','data/box/'+s+'.csv']:
   yield {'name':'receipt-'+Path(k).name,'size':files[k],'browser_download_url':base+k}
if __name__=='__main__':
 with concurrent.futures.ThreadPoolExecutor(6)as e:list(e.map(get,eligible()))
