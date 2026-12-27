from pathlib import Path
s=Path('librarian/crates/librarian-native/src/parse/ink/stroke.rs').read_text()
s=s.replace('const HALO: f32 = 1.1;', 'static mut HALO: f32 = 1.1;\nstatic mut FLOOR:f32=0.18;').replace('(look.stroke - HALO)','(look.stroke - unsafe {HALO})').replace('.clamp(0.18, 0.5)', '.clamp(unsafe {FLOOR}, 0.5)')
Path('weightlab.rs').write_text('''
struct Look { size:f32, stroke:f32,letters:usize,dense:bool,real:bool,neutral:bool,prev:bool }
mod stroke {
'''+s+'''
pub fn config(a:f32,b:f32){unsafe{HALO=a;FLOOR=b;}}
}
fn main(){
    let data=std::fs::read_to_string("styletest.dat").unwrap();
    let mut pages = std::collections::BTreeMap::<u32,std::collections::BTreeMap<u32,Vec<Look>>>::new();
    for row in data.lines(){
        let v:Vec<f32>=row.split_whitespace().map(|s|s.parse().unwrap()).collect();
        pages.entry(v[0] as u32).or_default().entry(v[1] as u32).or_default().push(Look{size:v[3],stroke:v[4],letters:v[5]as usize, dense:false,real:v[6]>0.,prev:v[7]>0.,neutral:v[8]>0.});
    }
    let pages:Vec<Vec<Vec<Look>>>=pages.into_values().map(|m|m.into_values().collect()).collect();
    for h in [1.10,0.65,0.35,0.0] {
     for threshold in [0.18,0.26,0.34,0.42] {
       stroke::config(h,threshold);
       let (mut tp,mut fp,mut controls,mut missing,mut changed)=(0,0,0,0,0);
       for p in &pages {
           if let Some(labels)=stroke::bold(p) {
             for (l,hit) in p.iter().flatten().zip(labels.into_iter().flatten()){
               if l.prev != hit {changed+=1;}
               if l.real {if hit{tp+=1;}else{missing+=1;}}
               else if hit {fp+=1; if l.neutral {controls+=1;}}
             }
           }
       }
       let f1=2.*tp as f32/((2*tp+fp+missing)as f32);
       println!("{h} {threshold} {tp} {fp} {controls} {missing} {changed} {f1:.3}");
     }
    }
}
''')
