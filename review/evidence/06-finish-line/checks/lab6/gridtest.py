from pathlib import Path
import subprocess,json,statistics
P=Path.cwd()
path='crates/librarian-native/src/parse/raster.rs'
old=subprocess.check_output(['git','-C','librarian','show','31ab541:'+path]).decode()
new=(P/'librarian'/path).read_text()
code='use image::{DynamicImage,GrayImage,Luma};use librarian_core::layout::Rect;use std::hint::black_box;use std::time::Instant;\n'
for k,s in [('old',old),('new',new)]:
 part=s[s.index('fn remove_grid('):].split('#[cfg(test)]')[0]
 code+='mod '+k+' { use super::*; '+part.replace('fn remove_grid(', 'pub(super) fn remove_grid(')+'}\n'
code+='''
fn main() {
 let mut inputs=Vec::new();
 for p in std::env::args().skip(1){
  inputs.push(image::load_from_memory(&std::fs::read(p).unwrap()).unwrap());
 }
 for doc in &inputs{
  let (a,b)=old::remove_grid(doc);
  let (c,d)=new::remove_grid(doc);
  assert!(a.as_bytes()==c.as_bytes());
  assert_eq!(format!("{b:?}"),format!("{d:?}"));
  for axis in [true,false]{
   let pixels=doc.to_luma8();
   assert_eq!(format!("{:?}",old::runs(&pixels,axis)),format!("{:?}",new::runs(&pixels,axis)));
  }
 }
 for i in 0..8{
  for which in [i%2,1-i%2]{
   let start=Instant::now();
   for doc in &inputs {
    if which==0{black_box(old::remove_grid(black_box(doc)));}
    else{black_box(new::remove_grid(black_box(doc)));}
   }
   println!("{} {} {}", i,which,start.elapsed().as_secs_f64());
  }
 }
}
'''
(P/'lab6/gridtest.rs').write_text(code)
D=P/'shared/release/deps'
cmd=['rustc','--edition=2024','-C','opt-level=2','-L','dependency='+str(D),P/'lab6/gridtest.rs','-o',P/'lab6/gridtest']
for lib in ['image','librarian_core']:cmd+=['--extern',lib+'='+str(next(D.glob('lib'+lib+'-*.rlib')))]
subprocess.run(cmd,check=True)
src=sorted((P/'newhold5/images').glob('q*'))
rows=subprocess.check_output([P/'lab6/gridtest',*src]).decode().splitlines()
r=[{}for _ in range(8)]
for ln in rows:
 i,w,t=ln.split()
 r[int(i)][['old','new'][int(w)]]=float(t)
out=dict(images=len(src),mismatches=0,pairs=r,median={k:statistics.median(p[k] for p in r)for k in ['old','new']})
print(out)
(P/'lab6/gridtest.json').write_text(json.dumps(out,indent=2))
