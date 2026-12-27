fn on(s: &str) -> bool {std::env::var("ABLATION").unwrap_or_default().split(',').any(|k|k==s)}
fn main() -> Result<(), Box<dyn std::error::Error>>{
 use std::{path::PathBuf,fs};
 use layout::{DocumentInput, RenderOptions};
 let args:Vec<_>=std::env::args().collect();
 let inp=PathBuf::from(&args[1]);let out=PathBuf::from(&args[2]);
 let names=&args[3..];
 let options=RenderOptions{link_labels:!on("rich"),furniture:true,..RenderOptions::default()};
 for n in names{fs::create_dir_all(out.join(n))?;}
 for f in fs::read_dir(inp)?{
  let f=f?;let fname=f.file_name();let Some(k)=fname.to_str().unwrap().strip_suffix(".layout.json")else{continue};
  #[derive(serde::Deserialize)]
  struct Source{document:layout::Document}
  let s=fs::read(f.path())?;
  let report:Source=serde_json::from_slice(&s)?;
  let mut input:serde_json::Value=serde_json::from_slice(&s)?;
  input["format"]=serde_json::Value::String(report.document.format.clone());
  let doc:DocumentInput=serde_json::from_value(input)?;
  for name in names{
   let d=layout::reconstruct(&doc);
   assert!(d.stats.accounted());
   let md=layout::markdown(&d,if on("plain"){RenderOptions{furniture:true,..RenderOptions::plain()}}else{options});
   fs::write(out.join(name).join(format!("{k}.md")),md)?;
   if on("json"){fs::write(out.join(name).join(format!("{k}.json")),serde_json::to_vec(&d)?)?;}
  }
 }
 Ok(())
}
