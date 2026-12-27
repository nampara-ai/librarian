"""Run inference on content only. Freeze predictions before loading references."""
from advisor import *
import resource
def sha(f):return hashlib.sha256(f.read_bytes()).hexdigest()
D=Path(__file__).resolve().parent
W=D.parent
def run(g):
 root=W/g
 inputs=root/('input'if g=='bilingual4'else'inputs')
 a={};start=time.monotonic()
 for p in sorted(inputs.glob('*.pdf'),key=lambda p:sha(p)):
  with fitz.open(p)as doc:
   assert len(doc)==1
   a[p.stem]=examine(doc[0])
  if len(a)%8==0:print(len(a),time.monotonic()-start,flush=True)
 elapsed=time.monotonic()-start
 data=dict(program=sha(D/'advisor.py'),picks=a,elapsed_s=elapsed,peak_self_kib=resource.getrusage(resource.RUSAGE_SELF).ru_maxrss,peak_child_kib=resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss)
 with (D/(g+'.cache')).open('x')as f:json.dump(data,f)
if __name__=='__main__':run(sys.argv[1])
