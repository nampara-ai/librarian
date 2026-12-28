"""Held-out invoices: fill the schema from stored layouts and print the totals of the official scorer. No document is shown.
usage: ieb.py BIN WEIGHTS|- LAYOUTS OUT.json"""
import json,subprocess,sys,time
from pathlib import Path
H=Path(__file__).parent; B,W,L,O=sys.argv[1:5]; R=H/'data/ieb/f'; T=H/'runs/ieb_tmp'; T.mkdir(parents=True,exist_ok=True)
man=json.load(open(R/'corpus/v1/manifest.json'))['documents']; lines=[]
def layout(d):
    f=Path(d.get('file') or d.get('file_name') or ''); s=Path(L)
    for n in (f"{f.stem}.layout.json",f"{f.name}.layout.json",f"{d['doc_id']}.layout.json"):
        if (s/n).exists(): return s/n
for d in man:
    if (l:=layout(d)): lines.append(f"{l}\t{H}/ieb_schema.json\t{T}/{d['doc_id']}.json")
subprocess.run([B,'0.5',W],input='\n'.join(lines)+'\n',text=True,check=True,stderr=subprocess.DEVNULL)
docs={}
for d in man:
    f=T/f"{d['doc_id']}.json"
    if f.exists(): x=json.load(open(f))['data']; x['line_items']=x.get('line_items') or []; docs[d['doc_id']]=x
json.dump({'system':'librarian','run_date':time.strftime('%Y-%m-%d'),'documents':docs},open(O,'w')); print(len(man),'documents,',len(docs),'filled')
subprocess.run([sys.executable,'-m','scorer.evaluate',str(Path(O).resolve()),'--allow-missing'],cwd=R)
