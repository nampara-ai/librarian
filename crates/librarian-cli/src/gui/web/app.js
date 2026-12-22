"use strict";
function jump(name,value=""){
  if(!ui.library || ui.busy)return;
  if(name==="leave"){ $("#drop").hidden=true;return }
  if(dialog.open){
    if(name==="source"){
      const field=dialog.querySelector("#path-file");
      $("#drop").hidden=true;
      if(field){field.value=value;field.focus()}else toast("Finish this sheet before dropping a file.");
    }
    return;
  }
  switch(name) {
    case "workspace":return workspaceDialog();
    case "import":return importDialog();
    case "source":$("#drop").hidden=true;return importDialog("extract",value);
    case "drag":$("#drop").hidden=false;return;
    case "help":if(ui.library.workspace)return helpDialog();break;
    case "search":if(!$("#search")?.offsetWidth)backToList();$("#search")?.focus();$("#search")?.select();return;
    default:if(ui.library.workspace)return go(name);
  }
}
for(const cmd of ["workspace","import","source","drag","leave","help","search","shelf","queue","parse"]){
  window.addEventListener("library:"+cmd,safe(e=>jump(cmd,e.detail)));
}
document.addEventListener("keydown",safe(e=>{
  if(e.isComposing||dialog.open||!ui.library)return;
  if(e.key==="Escape"){
    const close=$(".source:not([hidden]) .source-top button");
    if(close && e.target.id!=="search"){e.preventDefault();close.click()}
    else if(ui.query){
      e.preventDefault();$("#search").value="";return go("shelf");
    }
    else if($(".panels.reading"))backToList();
    return;
  }
  if(e.target.id==="search" && (e.key==="ArrowDown"||e.key==="Enter")){
    e.preventDefault();
    return searchKey(e.key);
  }
  if(e.defaultPrevented||e.altKey||!(e.metaKey||e.ctrlKey))return;
  const action={f:"search",o:e.shiftKey?"workspace":"import","1":"shelf","2":"queue","3":"parse"}[e.key.toLowerCase()];
  if(action){e.preventDefault();return jump(action)}
}));
window.addEventListener("library:locked",lock);
window.addEventListener("dragover",e=>e.preventDefault());
window.addEventListener("drop",e=>{e.preventDefault();$("#drop").hidden=true});
document.addEventListener("visibilitychange",()=>{if(!document.hidden && ui.library?.workspace)scheduleRefresh()});
if(channel.native)safe(start)();else lock();
