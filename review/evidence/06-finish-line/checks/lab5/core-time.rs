use std::{path::PathBuf,fs,time::Instant,hint::black_box};
use serde_json::Value;
fn thread_ms()->f64{
    let mut ts=libc::timespec{tv_sec:0,tv_nsec:0};
    // SAFETY: POSIX returns the clock value in a valid writable timespec.
    let r=unsafe{libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID,&mut ts)};
    assert_eq!(r,0); ts.tv_sec as f64 *1000.0 + ts.tv_nsec as f64 /1e6
}
macro_rules! test {
    ($name:ident,$inputs:expr,$round:expr) => {{
        let before=thread_ms();
        let wall=Instant::now();
        let mut bytes=0usize;
        for doc in &$inputs {
            let d=$name::layout::reconstruct(black_box(doc));
            assert!(d.stats.accounted());
            let s=$name::layout::markdown(&d, $name::layout::RenderOptions{furniture:true,link_labels:true,..Default::default()});
            bytes+=black_box(s.len());
        }
        let elapsed=wall.elapsed().as_secs_f64()*1e3;
        let cpu=thread_ms()-before;
        println!("{} {} {:.5} {:.5} {} {}", $round,stringify!($name),cpu,elapsed,$inputs.len(),bytes);
    }};
}
fn main()->Result<(),Box<dyn std::error::Error>>{
    let mut old=Vec::<before::layout::DocumentInput>::new();
    let mut new=Vec::<after::layout::DocumentInput>::new();
    let mut paths=Vec::<PathBuf>::new();
    for root in std::env::args().skip(1){
        for entry in fs::read_dir(root)?{
            let f=entry?.path();
            if f.to_string_lossy().ends_with(".layout.json"){paths.push(f);}
        }
    }
    paths.sort();
    for path in paths {
        let mut source:Value=serde_json::from_slice(&fs::read(path)?)?;
        let format=source["document"]["format"].clone();
        source["format"]=format; source["document"]=Value::Null;
        old.push(serde_json::from_value(source.clone())?);new.push(serde_json::from_value(source)?);
    }
    for round in 0..=32{
        if round%2==0{test!(before,old,round);test!(after,new,round);}
        else {test!(after,new,round);test!(before,old,round);}
    }
    Ok(())
}
