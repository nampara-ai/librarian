"use strict";
const $ = selector => document.querySelector(selector);
const desk = $("#desk");
const dialog = $("#dialog");
const notice = $("#notice");
const ui = {
  library:null, view:"shelf", query:"", selected:null, offset:0,
  generation:0, listKey:0, openKey:0, pageKey:0, sourceKey:0, modalKey:0,
  jobs:null, batch:null, parse:null, searchTimer:0, pendingSearch:null, tick:0, refresh:0, busy:false,
};
const paths = {
  book:"M12 6Q7 3 2 5v14q6-2 10 1 4-3 10-1V5q-6-2-10 1v14",
  shelf:"M4 4v16M8 4v16M13 4v16M16 5l4 14",
  queue:"M9 6h12M9 12h12M9 18h12M3 5l1 1 2-2M3 11l1 1 2-2M3 17l1 1 2-2",
  pdf:"M5 3h10l4 4v14H5zM14 3v6h5M8 12h8M8 15h3M8 18h6",
  search:"M17 10a7 7 0 1 1-14 0 7 7 0 0 1 14 0ZM15.1 15.1 21 21",
  scan:"M3 9V4h5m8 0h5v5m0 6v5h-5m-8 0H3v-5M7 9h10M7 12h10M7 15h5",
  add:"M12 5v14M5 12h14",close:"M6 6l12 12M6 18 18 6",down:"m6 9 6 6 6-6",
  refresh:"M20 11a8 8 0 1 0-2 7M20 5v6h-6",
  more:"M5 12h.1M12 12h.1M19 12h.1",
  settings:"M3 7h8M15 7h6M9 5h5v4H9ZM3 17h4m5 0h9M7 15h5v4H7Z",
  folder:"M3 6v13h18V6h-9l-2-2H3v2ZM3 10h18",
  export:"M12 15V3M7 8l5-5 5 5M4 13v7h16v-7",
  info:"M21 12a9 9 0 1 1-18 0 9 9 0 0 1 18 0ZM12 11v5M12 8h.01",
  back:"m14 5-7 7 7 7",next:"m10 5 7 7-7 7",
  check:"m4 12 5 5L20 6", right:"M4 12h16m-6-6 6 6-6 6",
  clock:"M21 12a9 9 0 1 1-18 0 9 9 0 0 1 18 0ZM12 7v5l4 2",
  help:"M21 12a9 9 0 1 1-18 0 9 9 0 0 1 18 0ZM9 9a3 3 0 1 1 4.5 2.6Q12 12 12 14M12 17h.01",
  pause:"M8 5v14M16 5v14",stack:"m3 8 9-5 9 5-9 5ZM3 12l9 5 9-5m-18 4 9 5 9-5",
  upload:"M12 17V4M6 10l6-6 6 6M3 16v4h18v-4",
  page:"M5 3h10l4 4v14H5ZM14 3v5h5M8 12h8M8 16h6",
  open:"M13 4h7v7M20 4l-9 9M10 6H4v14h14v-6",
  menu:"M4 6h16M4 12h16M4 18h16", eye:"M2 12q10-16 20 0-10 16-20 0ZM15 12a3 3 0 1 1-6 0 3 3 0 0 1 6 0Z"
};
function icon(name, size=17) {
  const n = document.createElementNS("http://www.w3.org/2000/svg","svg");
  n.setAttribute("viewBox","0 0 24 24");
  n.setAttribute("width",size); n.setAttribute("height",size);
  n.setAttribute("aria-hidden","true");
  const p = document.createElementNS(n.namespaceURI,"path");
  p.setAttribute("d",paths[name]);
  if (name === "more") p.setAttribute("stroke-width","3.5");
  n.append(p);
  return n;
}
function h(tag,attrs,...kids) {
  const el = document.createElement(tag);
  if (typeof attrs === "string") el.className = attrs;
  else if (attrs) for (const [key,value] of Object.entries(attrs)) {
    if (value == null) continue;
    if (key.startsWith("on")) el.addEventListener(key.slice(2),value);
    else if (key.startsWith("aria-") || key.startsWith("data-")) el.setAttribute(key,String(value));
    else el[key] = value;
  }
  el.append(...kids.flat(2).filter(x=>x!==undefined && x!==null && x!==false));
  return el;
}
const div = (cls,...kids) => h("div",cls,...kids);
const span = (cls,...kids) => h("span",cls,...kids);
const small = (...kids) => h("p","muted",...kids);
const heading = text => h("h3",null,text);
const group = (...kids) => div("row",...kids);
const actions = (...kids) => div("actions",...kids);
const pair = (k,v) => div("pair",span("muted",k),span("value",v ?? "—"));
const label = (prompt,input) => h("label","field",prompt,input);
const empty = (title,message,button) => div("blank",heading(title),small(message),button);
const options = (pairs,value) => h("select",{},pairs.map(([v,t])=>h("option",{value:v,selected:value===v},t)));
const filename = str => str?.split(/[\\/]/).filter(Boolean).pop() || str || "Library";
const pathText = path => h("code",{className:"path",dir:"ltr"},path);
const dollars = number => number == null ? "Unknown" : Number(number).toLocaleString("en-US",{style:"currency",currency:"USD",minimumFractionDigits:2,maximumFractionDigits:6});
const count = (n,what) => Number(n).toLocaleString()+" "+what+(n===1 ? "" : "s");
const date = n => n ? new Date(n*1000).toLocaleDateString(undefined,{month:"short",day:"numeric",year:"numeric"}) : "";
const stamp = n => n ? new Date(n*1000).toLocaleString() : "";
const sizeText = bytes => bytes<1024 ? bytes+" B" : bytes<1024*1024 ? (bytes/1024).toFixed(1)+" KB" : (bytes/1048576).toFixed(1)+" MB";
function safe(fn) {
  return (...args) => {try {Promise.resolve(fn(...args)).catch(report)} catch (e) {report(e)}};
}
function btn(title,fn,kind="",symbol) {
  return h("button",{type:"button",className:kind,onclick:safe(fn)},symbol && icon(symbol),title);
}
function tool(title,symbol,fn,kind="") {
  return h("button",{type:"button",className:"tool "+kind,"aria-label":title,title,onclick:safe(fn)},icon(symbol));
}
function flag(text,checked=false) {
  const input=h("input",{type:"checkbox",checked});
  return {input,label:h("label","check",input,text)};
}
function input(placeholder, value="") {
  return h("input",{type:"text",value,placeholder,autocomplete:"off",spellcheck:false});
}
function commandPath(value) {
  if (/^[\w./-]+$/.test(value)) return value;
  if (ui.library.powershell) return "'" + value.replaceAll("'","''") + "'";
  return "'" + value.replaceAll("'","'\\''") + "'";
}
function cli(command) {
  const s=ui.library;
  if ([s?.root,s?.config_path].some(path=>path && /[\r\n\u2018\u2019\u201a\u201b]/u.test(path))) {
    return small("Run librarian "+command+" from a terminal with this library selected.");
  }
  return pathText("librarian"+(s?.root?" --library "+commandPath(s.root):"")+(s?.config_path?" --config "+commandPath(s.config_path):"")+" "+command);
}
function toast(message,error=false) {
  clearTimeout(ui.tick);
  notice.className = error?"warn":"";
  notice.replaceChildren(span("",message),tool("Dismiss","close",()=>{notice.hidden=true}));
  notice.hidden=false;
  if (!error) ui.tick=setTimeout(()=>notice.hidden=true,5100);
}
function clearNotice(){
  clearTimeout(ui.tick);
  notice.hidden=true;
  notice.replaceChildren();
  $("#drop").hidden=true;
}
const moved = new Error("The active view has changed.");
function report(e) {
  if (e===moved || e?.name==="AbortError") return;
  const message=e?.message || String(e);
  const area = dialog.open ? dialog.querySelector(".problem") : $(".local-error");
  if (area) {
    area.textContent = message;
    area.hidden = false;
    area.scrollIntoView({block:"nearest"});
  } else toast(message,true);
}
async function api(action,params={},current=null) {
  const gen=ui.generation;
  const free=action==="open" || action==="state" || action==="disconnect";
  const stale=()=>gen!==ui.generation && action!=="disconnect" || current && !current();
  let result;
  try {
    result=await channel.call(action,free?params:{...params,workspace:ui.library.workspace});
  } catch(e) {
    if(stale())throw moved;
    throw e;
  }
  if(stale())throw moved;
  return result;
}
function sheetDialog(title,wide=false) {
  if (ui.busy) return null;
  const key=++ui.modalKey;
  const body=div("dialog-body");
  const problem=h("div",{className:"problem",role:"alert",hidden:true});
  const foot=div("foot");
  dialog.className=wide?"wide":"";
  dialog.replaceChildren(div("dialog-title",h("h2",{id:"dialog-title"},title),tool("Close","close",dismiss)),body,problem,foot);
  if (!dialog.open) dialog.showModal();
  const alive=()=>dialog.open && key===ui.modalKey;
  return {body,foot,problem,alive,run:async fn=>{
    if (!alive() || ui.busy) return;
    ui.busy=true;
    dialog.setAttribute("aria-busy","true");
    const enabled = [...dialog.querySelectorAll("button,input,textarea,select")].filter(b=>!b.disabled);
    enabled.forEach(b=>b.disabled=true);
    problem.hidden=true;
    let next;
    try {next=await fn()} catch(e) {if(alive())report(e)}
    finally {
      ui.busy=false;
      dialog.removeAttribute("aria-busy");
      enabled.forEach(b=>b.disabled=false);
    }
    if (alive() && typeof next==="function") await next();
  }};
}
function dismiss() {
  if (ui.busy) return;
  ui.modalKey++;
  if (dialog.open) dialog.close();
  dialog.replaceChildren();
}
dialog.addEventListener("cancel",e=>{e.preventDefault();dismiss()});
function pathChoice(title,kind,value="",multiple=false) {
  const path=input(kind==="file" ? "Full path to a file or folder" : "Full path to a folder",value);
  path.id="path-"+kind;
  const row=group(path);
  if(channel.native) for (const k of multiple?["file","sourceFolder"]:[kind]) {
    row.append(btn(multiple ? (k==="file"?"File…":"Folder…") : "Choose…",async()=>{
      const answer=await channel.choose(k);
      if (answer && path.isConnected) {
        path.value=answer;
        path.dispatchEvent(new Event("input",{bubbles:true}));
        path.scrollLeft=path.scrollWidth;
      }
    },"soft"));
  }
  return {input:path,label:div("field",h("label",{htmlFor:"path-"+kind},title),row)};
}
function browse(path,title="Show in Finder") {
  if (!channel.native || !path) return null;
  return btn(title,()=>channel.reveal(path),"soft","folder");
}
const labels = {queued:"Queued",running:"Running",paused:"Paused",cancelled:"Cancelled",failed:"Failed",budget_exhausted:"At limit",prepared:"Prepared",complete:"Complete",needs_review:"Check edition"};
function statusLabel(job,interrupted=false) {
  if(interrupted)return span("state interrupted","Interrupted");
  return span("state "+job.status,labels[job.status]||job.status);
}
function logo() {return span("logo",icon("book",20))}
function lock() {
  ui.generation++;
  ui.busy=false;
  dismiss();
  ui.library=ui.batch=ui.selected=ui.jobs=ui.parse=null;
  ui.query=""; ui.view="shelf"; ui.offset=0;
  clearTimeout(ui.refresh);
  cancelSearch();
  clearNotice();
  const code=h("input",{type:"text",inputMode:"numeric",maxLength:8,placeholder:"00000000",autocomplete:"off",required:true,pattern:"[0-9]{8}","aria-label":"One-time code"});
  const submit=h("button",{type:"submit",className:"primary"},"Connect");
  const problem=h("p",{className:"local-error",role:"alert",hidden:true});
  const form=h("form",{className:"pairing",onsubmit:safe(async e=>{
    e.preventDefault();
    if(submit.disabled)return;
    submit.disabled=true;
    try {await channel.pair(code.value);code.value="";await start()} finally {submit.disabled=false}
  })},code,submit);
  desk.replaceChildren(div("welcome",logo(),h("h1",null,"Connect to Librarian"),
    small("Enter the one-time code from the terminal on this computer."),form,problem,
    small("Press Return in that terminal for a fresh code. Your library stays on this computer.")));
  code.focus();
}
function workspaceDialog() {
  if(channel.native && setupDesk.unsaved())return setupDesk.leave();
  return libraryChooser();
}
function libraryChooser(creating=false,discardSetup=null) {
  const d=sheetDialog(creating?"New library":"Open a library");
  if(!d)return;
  const path=pathChoice(creating?"Empty or new folder":"Library folder","folder",creating?"":ui.library?.root||ui.library?.suggested_root||"");
  const localCreate=flag("Create a library here if needed",false);
  const saved=div("profile-list");
  const open=(root,profile)=>d.run(async()=>{
    if(!root.trim())throw Error("Choose a library folder.");
    const args=creating?{path:root,new_profile:true,create:true}:profile?{path:root,profile}:{path:root,create:localCreate.input.checked};
    if(discardSetup!=null)args.discard_setup=discardSetup;
    const state=await api("open",args);
    return async()=>{
      dismiss();
      await display(state);
      if(creating && ui.library?.workspace===state.workspace)return settingsDialog();
    };
  });
  const submit=()=>open(path.input.value);
  if(creating) {
    d.body.append(path.label,small("Librarian will create a profile and remember it on this Mac. Keep originals, editions and provider settings together. The default for the terminal stays the same."));
    d.foot.append(btn("Back",()=>libraryChooser(false,discardSetup),"plain"),btn("Create library",submit,"primary"));
  }else{
    d.body.append(path.label);
    if(channel.native) {
      d.body.append(small("Open any library for local work. To use its models or installed engines, open its remembered profile or the library chosen at launch."),saved);
      d.foot.append(btn("New library…",()=>libraryChooser(true,discardSetup),"soft"));
      safe(async()=>{
        const info=await api("profiles");
        if(!d.alive())return;
        if(!info.saved.length)return;
        saved.append(heading("Profiles on this Mac"));
        for(const entry of info.saved){
          const name=filename(entry.root)+(entry.active?" · Default":"")+(entry.selected?" · Open":"");
          const select=btn(name,()=>open(entry.root,entry.id),"plain");
          select.title=entry.root;
          const forget=btn("Forget",()=>{
            const ask=sheetDialog("Forget this profile?");
            if(!ask)return;
            ask.body.append(pathText(entry.root),small("Only the shortcut and its setup access are removed. Files, credentials and queued work stay in place. An open profile remains available until you switch or quit."));
            ask.foot.append(btn("Keep",()=>libraryChooser(false,discardSetup),"plain"),btn("Forget",()=>ask.run(async()=>{
              await api("profile_forget",{id:entry.id});
              return ()=>libraryChooser(false,discardSetup);
            }),"danger"));
          },"plain");
          saved.append(div("profile-item",group(select,!entry.active && forget),pathText(entry.root)));
        }
      })();
    }else d.body.append(localCreate.label,small("This choice applies to this paired view. Create a profile in the Mac app to configure a provider."));
    if(ui.library?.warning)d.body.append(div("problem",ui.library.warning));
    d.foot.append(btn("Cancel",dismiss,"plain"),btn("Open library",submit,"primary"));
  }
  path.input.onkeydown=e=>{if(e.key==="Enter")safe(submit)()};
  path.input.focus();
}
async function profileControls(d,state){
  const host=div("profile-list");
  d.body.append(host);
  const info=await api("profiles");
  if(!d.alive())return;
  const saved=info.saved.some(x=>x.selected);
  const buttons=actions();
  if(!saved)buttons.append(btn("Remember profile",()=>d.run(async()=>{
    await api("profile_remember");
    return settingsDialog;
  }),"soft"));
  if(!info.current)buttons.append(btn("Make default…",()=>{
    const confirm=sheetDialog("Use this library by default?");
    if(!confirm)return;
    confirm.body.append(small("This changes the default for the Mac app and the terminal. Running jobs keep their saved settings."),pair("Current",info.active.root),pair("New default",state.root));
    confirm.foot.append(btn("Cancel",settingsDialog,"plain"),btn("Make default",()=>confirm.run(async()=>{
      await api("profile_activate",{previous:info.active});
      return settingsDialog;
    }),"primary"));
  },"soft"));
  host.append(pair("Profile",info.current?"Default for the Mac app and terminal":saved?"Remembered on this Mac":"Chosen at launch"),buttons);
}
function welcome(state) {
  const buttons=actions(btn("Choose a library…",workspaceDialog,"primary","folder"));
  if (channel.native)buttons.append(btn("New library…",()=>libraryChooser(true),"soft"));
  if (!channel.native)buttons.append(btn("Disconnect",()=>api("disconnect"),"plain"));
  desk.replaceChildren(div("welcome",logo(),h("h1",null,"Librarian"),
    small("Bring documents into a searchable library. Read a passage beside the page it came from."),
    state.warning && div("problem",state.warning),buttons));
}
async function start() {
  const state=await api("state");
  return display(state);
}
function display(state) {
  ui.generation++;
  clearTimeout(ui.refresh);
  cancelSearch();
  clearNotice();
  ui.library=state;
  ui.jobs=ui.parse=ui.selected=ui.batch=null;
  ui.query="";ui.view="shelf";ui.offset=0;
  if(!state.workspace){welcome(state);return}
  const search=h("input",{type:"search",id:"search",spellcheck:false,placeholder:"Search all editions","aria-label":"Search all editions",oninput:searchChanged});
  const name=btn(filename(state.root),workspaceDialog,"location");
  name.title=state.root;
  name.append(icon("down",13));
  const header=h("header","top",
    div("identity",logo(),h("strong",null,"Librarian"),name),
    div("search",icon("search"),search),
    btn("Import",()=>importDialog(),"primary","add"));
  const tabs=div("tabs",btn("Library",()=>go("shelf"),"plain","shelf"),btn("Queue",()=>go("queue"),"plain","queue"));
  const nav=h("aside",{id:"nav"},tabs,div("list-head"),h("div",{id:"list",role:"list","aria-label":"Documents"}),
    div("sidefoot",btn("PDF layout",()=>go("parse"),"plain","pdf"),tool("Library settings","settings",settingsDialog),tool("Help","help",helpDialog)));
  const view=h("main",{id:"content",tabIndex:-1});
  const panel=div("panels",nav,view);
  desk.replaceChildren(header,panel);
  if (state.warning)toast(state.warning,true);
  return go("shelf");
}
function selectPane(reading) {
  $(".panels")?.classList.toggle("reading",reading);
}
function backToList() {
  $(".source:not([hidden]) .source-top button")?.click();
  selectPane(false);
  $("#list .entry[aria-current=true]")?.focus({preventScroll:true});
}
function backTool() {
  return tool("Back to list","back",backToList,"compact-only");
}
function go(view) {
  if(!ui.library?.workspace || dialog.open)return;
  cancelSearch();
  ui.view=view;
  ui.query="";ui.offset=0;ui.selected=null;ui.openKey++;ui.pageKey++;ui.sourceKey++;
  $("#search").value="";
  $("#content").replaceChildren();
  selectPane(false);
  return refreshList(true);
}
function cancelSearch(){
  clearTimeout(ui.searchTimer);
  ui.searchTimer=0;
  ui.pendingSearch=null;
}
function searchChanged(){
  cancelSearch();
  const query=$("#search").value;
  ui.query=query.trim();ui.listKey++;
  if(!ui.query){safe(()=>go("shelf"))();return}
  ui.view="search";ui.offset=0;ui.selected=null;ui.openKey++;ui.pageKey++;ui.sourceKey++;
  selectPane(false);
  $(".list-head").replaceChildren();
  $("#list").replaceChildren(h("p",{className:"muted",role:"status"},"Searching…"));
  $("#content").replaceChildren();
  ui.pendingSearch={key:null};
  ui.searchTimer=setTimeout(safe(runSearch),175);
}
function runSearch(){
  clearTimeout(ui.searchTimer);
  ui.searchTimer=0;
  return refreshList(true);
}
function searchKey(key){
  if(ui.pendingSearch){
    ui.pendingSearch.key=key;
    if(ui.searchTimer)return runSearch();
    return;
  }
  const entry=$("#list .entry");
  if(!entry)return;
  if(key==="Enter"){
    entry.click();
    $("#content")?.focus({preventScroll:true});
  } else entry.focus();
}
function pick(key) {
  ui.selected=key;
  document.querySelectorAll("#list [data-key]").forEach(el=>el.setAttribute("aria-current",String(el.dataset.key===key)));
}
function row(key,el,open) {
  const b = h("button",{className:"entry",type:"button","data-key":key,"aria-current":key===ui.selected,onclick:safe(e=>{
    pick(key);
    selectPane(true);
    if(e.isTrusted && e.detail===0)$("#content")?.focus({preventScroll:true});
    return open();
  })},el);
  b.onkeydown=e=>{
    if (!["ArrowUp","ArrowDown"].includes(e.key))return;
    const li=b.parentNode;
    const neighbor=e.key==="ArrowDown"?li.nextElementSibling:li.previousElementSibling;
    if(neighbor){e.preventDefault();neighbor.querySelector("button")?.focus()}
  };
  return h("div",{role:"listitem"},b);
}
function docIcon(name) {
  const ext=filename(name).match(/\.([a-z0-9]{1,5})$/i)?.[1]?.toLowerCase()||"doc";
  return span("file "+ext,icon("page",23),span("",ext.toUpperCase()));
}
function jobRow(job,queue=false){
  const interrupted=queue && job.status==="running" && ui.jobs?.worker_running===false;
  const info=queue?group(statusLabel(job,interrupted),span("muted","#"+job.id)):
    span("sub",job.status==="needs_review"?"Check edition · ":"",date(job.updated));
  const content=div("entry-body",docIcon(job.source),div("copy",h("b",null,job.title),info));
  if (queue && job.status==="running" && !interrupted)content.append(progressBar(job.done,job.total));
  return row("job:"+job.id,content,()=>queue?showJob(job.id):readBook(job.id));
}
function pager(offset,next,move) {
  return group(tool("Previous page","back",()=>move(Math.max(0,offset-50))),tool("Next page","next",()=>move(next)));
}
function pageArrows(offset,next,move) {
  if (!offset && next==null)return null;
  const nav=pager(offset,next,move);
  nav.firstChild.disabled=!offset;
  nav.lastChild.disabled=next==null;
  return nav;
}
function listHeader(caption,next) {
  const refresh=tool("Refresh","refresh",()=>refreshList(false));
  const controls=pageArrows(ui.offset,next,n=>{ui.offset=n;return refreshList(true)});
  $(".list-head").replaceChildren(span("muted",caption),...(controls?[controls]:[]),refresh);
}
function emptyPanel(view,compact=false) {
  const shelf=view==="shelf", queue=view==="queue", parse=view==="parse";
  const title=shelf?"Start your library":queue?"The queue is empty":parse?"Inspect a PDF":"No passages found";
  const message=shelf?"Import a file or folder to create a searchable edition. Originals are kept separately.":queue?"Review a document before starting work. You can pause one job at a time.":parse?"Check page layout, reading order and table structure without adding an edition.":"Try fewer words or a phrase from the original.";
  const link=view==="search" || (parse && compact)?null:btn(parse?"Choose a PDF…":"Import a document…",()=>importDialog(parse?"parse":"extract"),"primary",parse?"pdf":"add");
  return h("div",compact?{className:"welcome compact-empty",role:"listitem"}:"welcome",span("hero",icon(parse?"pdf":queue?"queue":shelf?"book":"search",39)),h("h1",null,title),small(message),link);
}
async function refreshList(fresh=false) {
  const k=++ui.listKey;
  const view=ui.view;
  if (!$("#list"))return;
  const tabs=$(".tabs").children;
  tabs[0].setAttribute("aria-pressed",String(view==="shelf"||view==="search"));
  tabs[1].setAttribute("aria-pressed",String(view==="queue"));
  $(".sidefoot button").classList.toggle("current",view==="parse");
  const list=$("#list"), content=$("#content");
  const oldScroll=list.scrollTop;
  const oldKey=document.activeElement?.dataset?.key;
  if(fresh){list.replaceChildren(small("Loading…"));content.replaceChildren()}
  let data,items,caption,next;
  try {
    if(view==="search"){
      data=await api("search",{query:ui.query,limit:100});
      const query=ui.query, phrase=matchPhrase(query);
      items=data.hits.map(hit=>row("hit:"+hit.job+":"+hit.block,div("copy",h("b",null,hit.title),span("excerpt",literal(hit.snippet,phrase)),span("sub","Edition "+hit.job+" · Passage "+(hit.block+1))),()=>readBook(hit.job,hit.block,query)));
      caption=count(items.length,"candidate passage")+(items.length===100?" · first 100":"");
    } else if(view==="parse"){
      data=await api("parse_history");
      if (k!==ui.listKey)return;
      ui.parse=data.active;
      items=data.items.map(entry=>row("parse:"+entry.key,div("copy",h("b",null,filename(entry.destination)||"PDF layout"),span("sub",(entry.temporary?"Temporary · ":"")+count(entry.pages,"page")+" · "+count(entry.files,"file"))),()=>showParse(entry.key)));
      caption="Layout history";
    } else {
      const queue=view==="queue";
      data=await api(queue?"jobs":"catalog",{offset:ui.offset,limit:50});
      if(k!==ui.listKey)return;
      if(queue)ui.jobs=data;
      next=data.next;
      items=data.items.map(job=>jobRow(job,queue));
      caption=count(data.total,queue?"job":"edition");
    }
  } catch(e) {
    if(k===ui.listKey && e!==moved){
      ui.pendingSearch=null;
      list.replaceChildren(h("div",{className:"problem",role:"alert"},e.message));
    }
    return;
  }
  if(k!==ui.listKey || !list.isConnected)return;
  const intent=view==="search" && !dialog.open && document.activeElement===$("#search") ? ui.pendingSearch?.key : null;
  ui.pendingSearch=null;
  listHeader(caption,next);
  list.replaceChildren(...items);
  if (view==="queue" && ui.batch?.length)list.prepend(batchBar(data));
  if (view==="parse")list.prepend(btn("Parse a PDF…",()=>importDialog("parse"),"soft parse-action","add"));
  const buttons=[...list.querySelectorAll("button[data-key]")];
  const selected=buttons.find(b=>b.dataset.key===ui.selected);
  if (!items.length) {
    if (fresh||!content.childNodes.length)content.replaceChildren(emptyPanel(view));
    if(view!=="parse" || !ui.parse)list.append(emptyPanel(view,true));
  } else if (fresh || (!selected && !content.childNodes.length)) {
    if(intent==="Enter")searchKey(intent);
    else {
      (selected||buttons[0])?.click();
      if(fresh)selectPane(false);
      if(intent==="ArrowDown")searchKey(intent);
    }
  }
  if(view==="parse" && ui.parse)parseBanner();
  const old=oldKey && buttons.find(b=>b.dataset.key===oldKey);
  if(old)old.focus({preventScroll:true});
  list.scrollTop=fresh?0:oldScroll;
  scheduleRefresh();
}
function scheduleRefresh() {
  clearTimeout(ui.refresh);
  if (!ui.library?.workspace)return;
  const trackQueue=ui.view==="queue" && ui.jobs?.worker_running;
  const trackParse=ui.view==="parse" && ui.parse;
  if(!trackParse && !trackQueue)return;
  ui.refresh=setTimeout(safe(async()=>{
    try {
      if (!document.hidden && !dialog.open) {
        if(trackParse)await watchParse();
        else if(ui.view==="queue"){
          await refreshList(false);
          if (ui.view==="queue" && ui.selected?.startsWith("job:"))await updateJob(Number(ui.selected.slice(4)));
        }
      }
    } finally {
      scheduleRefresh();
    }
  }),1100);
}
