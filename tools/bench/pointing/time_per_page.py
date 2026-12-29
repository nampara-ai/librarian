"""Processor time to fill a schema, per page, over the development half. Run after run.py, which writes the schemas. usage: time_per_page.py BIN LAYOUTS RUN_DIR"""
import json,sys,subprocess,resource,time
from pathlib import Path
sys.path[:0]=['.']
import split
h=json.load(open('split.json')); L=sys.argv[2]; B=sys.argv[1]; lines=[]; pages=0; 0
for r in split.load():
    lay=Path(L)/(Path(r['pdf']).stem+'.layout.json')
    if h[r['id']][1]!='dev' or not lay.exists(): continue
    n=r['id'].replace('/','__'); pages+=len(json.load(open(lay))['pages']); lines.append(f"{lay}\t{sys.argv[3]}/schemas/{n}.json\t{sys.argv[3]}/o.json")
s=resource.getrusage(resource.RUSAGE_CHILDREN); t=time.time()
subprocess.run([B,'0.5','-'],input='\n'.join(lines)+'\n',text=True,check=True,stderr=subprocess.DEVNULL)
e=resource.getrusage(resource.RUSAGE_CHILDREN); cpu=e.ru_utime+e.ru_stime-s.ru_utime-s.ru_stime
print(L,len(lines),'documents',pages,'pages; processor time per page',f"{1000*cpu/pages:.1f} ms (reading the layout file included); wall {1000*(time.time()-t)/pages:.1f} ms")
