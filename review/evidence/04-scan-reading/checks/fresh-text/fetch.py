from pathlib import Path
import subprocess,json,hashlib,concurrent.futures
BASE='https://huggingface.co/datasets/allenai/olmOCR-bench/resolve/54a96a6fb6a2bd3b297e59869491db4d3625b711/bench_data'
def sha(path):return hashlib.sha256(Path(path).read_bytes()).hexdigest()
def get(url,dest,maxsize=5_242_880):
 p=Path(dest)
 if p.exists():return True
 temp=p.with_suffix('.part')
 p.parent.mkdir(exist_ok=True,parents=True)
 r=subprocess.run(['curl','-fsL',url,'--max-filesize',str(maxsize),'--retry','1','--max-time','45','-o',str(temp)])
 if r.returncode==0:temp.rename(p);return True
 temp.unlink(missing_ok=True)
 return False
def run(pdf):
 return get(BASE+'/pdfs/'+pdf,Path('source')/pdf)
if __name__=='__main__':
 assert get("https://guillaumejaume.github.io/FUNSD/dataset.zip",'funsd.zip',20_000_000)
 assert sha('funsd.zip')=='c31735649e4f441bcbb4fd0f379574f7520b42286e80b01d80b445649d54761f'
 groups={}
 for k,maxn in [('old_scans',36),('multi_column',36)]:
  assert get(BASE+'/'+k+'.jsonl',k+'.jsonl')
  paths=sorted(set(json.loads(s)['pdf'] for s in Path(k+'.jsonl').read_text().splitlines()),key=lambda s:hashlib.sha256(s.encode()).digest())
  groups[k]=paths[:maxn]
 both=[x for v in zip(*groups.values()) for x in v]
 with concurrent.futures.ThreadPoolExecutor(5) as ex:
  for j in range(0,len(both),10):
   print(j,sum(ex.map(run,both[j:j+10])),flush=True)
   if sum(p.stat().st_size for p in Path('source').rglob('*.pdf'))>=85_000_000:break
 for k,l in groups.items():print(k,sum(1 for pdf in l if (Path('source')/pdf).is_file()))
