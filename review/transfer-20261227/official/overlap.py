"""Audit tracked files for official source identities. Run in this sample directory."""
from pathlib import Path, PurePosixPath
import hashlib
import json
import subprocess
import sys
from urllib.parse import unquote, urlparse

def git(*args):
    return subprocess.check_output(["git","--no-optional-locks","-C",sys.argv[1],*args])

commit=git("rev-parse",sys.argv[2] if len(sys.argv)>2 else "HEAD").decode().strip()
docs=json.loads(Path('truth.json').read_text())
print("Commit",commit)
tree=[line.split(b'\t',1) for line in git("ls-tree","-rz",commit).split(b'\0') if line]
blobs={spec.split()[-1].decode():name.decode(errors='replace') for spec,name in tree}
print("Tracked files",len(tree),"PDF filenames",sum(int(f.lower().endswith(b'.pdf')) for _,f in tree))
patterns=[]
hosts=[]
for doc in docs:
    u=urlparse(doc['url'])
    base=PurePosixPath(u.path).name
    pdf=Path('pdfs/'+doc['id']+'.pdf')
    oid=git('hash-object',str(pdf.resolve())).decode().strip()
    patterns.extend([doc['url'],base,unquote(base),oid,hashlib.sha256(pdf.read_bytes()).hexdigest()])
    hosts.append(u.hostname.removeprefix('www.'))
    print(doc['id'],"blob",oid,"match",blobs.get(oid))
print("Source references (URL, basename, Git blob ID or SHA256)")
print([path for path in blobs.values() if any(p.lower() in path.lower() for p in patterns)])
for pats in (patterns,hosts):
    cmd=["git","--no-optional-locks","-C",sys.argv[1],"grep","-I","-i","-l","-F","-f","-",commit]
    z=subprocess.run(cmd,input=("\n".join(pats)+"\n").encode(),stdout=subprocess.PIPE)
    if z.returncode not in (0,1): z.check_returncode()
    print("Domain mentions" if pats is hosts else "Identity mentions",z.stdout.decode())
