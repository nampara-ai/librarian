"use strict";
function sectionBar(title,...controls) {
  return div("bookbar",backTool(),h("b",{className:"bar-title",title},title),...controls);
}
async function openError(panel, key, task) {
  try {await task()} catch(e) {
    if(ui.openKey===key && panel?.isConnected && e!==moved){
      const error=h("div",{className:"problem",role:"alert"},e.message);
      panel.replaceChildren(sectionBar("Could not open"),div("detail-page",div("measure",error)));
    }
  }
}
function currentReader(view) {
  return ui.openKey===view.open && view.grid.isConnected;
}
function matchPhrase(query) {
  if(!query)return "";
  return query.trim().replace(/^"(.*)"$/,"$1").trim();
}
async function readBook(id, block=null, query="") {
  const open=++ui.openKey;
  const main=$("#content");
  const status=div("loading","Opening edition…");
  main.replaceChildren(status);
  await openError(main,open,async()=>{
    const info=await api("job",{job:id});
    if(ui.openKey!==open)return;
    const title=info.job.title;
    const grid=div("reader");
    const article=h("article",{className:"edition",tabIndex:0,"aria-label":title});
    const rail=h("aside",{className:"source",hidden:true,"aria-label":"Source evidence"});
    grid.append(article,rail);
    const view={info,grid,article,rail,open,id,focus:block,query:matchPhrase(query),offset:0,next:null};
    const toggle=tool("Show source","scan",()=>rail.hidden?sourceAt(view,view.focus??view.offset,view.query):closeSource(view));
    view.toggle=toggle;
    const toolbar=sectionBar(title,toggle,btn("Export",()=>exportBook(info),"soft","export"),tool("Edition details","more",()=>details(info)));
    main.replaceChildren(toolbar,grid);
    await readPage(view,block == null ? 0 : Math.floor(block/40)*40,block);
  });
}
function closeSource(view) {
  ui.sourceKey++;
  const restore=view.rail.contains(document.activeElement);
  view.rail.hidden=true;
  view.rail.replaceChildren();
  view.grid.classList.remove("inspecting");
  view.toggle.setAttribute("aria-label","Show source");
  view.toggle.title="Show source";
  view.article.querySelector(".picked")?.classList.remove("picked");
  if(restore)(view.sourceReturn?.isConnected?view.sourceReturn:view.toggle).focus({preventScroll:true});
  view.sourceReturn=null;
}
function blockNode(view,b) {
  const inspect=(find="")=>sourceAt(view,b.block,find);
  const label=b.page ? "p. "+b.page : "§ "+(b.block+1);
  const cue=btn(label,()=>inspect(view.focus===b.block?view.query:""),"margin");
  cue.title="Inspect source for passage "+(b.block+1);
  cue.setAttribute("aria-label",cue.title);
  const readable=view.remaining>0 || view.focus===b.block;
  const prose=div("prose",readable ? window.LibrarianEdition.render(b.markdown,view.focus===b.block?view.query:"") : h("pre","raw",b.markdown));
  view.remaining-=prose.getElementsByTagName("*").length;
  if(!prose.textContent && b.markdown)prose.textContent=b.markdown;
  const node=h("section",{className:"passage "+b.kind,"data-block":b.block},cue,prose);
  if (b.findings?.length)node.append(btn("Review "+count(b.findings.length,"finding"),()=>sourceAt(view,b.block,"",b.findings),"review-link"));
  prose.addEventListener("click",safe(e=>{
    if (!window.getSelection()?.isCollapsed || e.detail!==1 || e.target.closest("a,button"))return;
    const cell=e.target.closest("[data-cell]");
    return inspect(cell?.dataset.cell || (view.focus===b.block?view.query:""));
  }));
  return node;
}
async function readPage(view,offset,focus=null) {
  if(!currentReader(view))return;
  const key=++ui.pageKey;
  const data=await api("reader",{job:view.id,offset,limit:40});
  if(!currentReader(view) || key!==ui.pageKey)return;
  closeSource(view);
  view.offset=offset;view.next=data.next;
  if(focus!==null && data.next!=null && focus>=data.next && data.next>offset) {
    return readPage(view,data.next,focus);
  }
  view.focus=focus;
  const {job}=view.info;
  const lead=div("lead",span("kicker",filename(job.source).split(".").pop().toUpperCase(),"   /   ",count(data.total,"block"),"   /   ",date(job.updated)),
    h("h1",null,job.title),job.status==="needs_review" && statusLabel(job));
  if(offset>0)lead.prepend(btn("Previous blocks",()=>readPage(view,Math.max(0,offset-40)),"plain","back"));
  const part=div("chapter",lead);
  if(!data.items.length)part.append(empty("No accepted passages","The published file may still contain material.",btn("View Markdown",()=>markdownWindow(view.id),"soft")));
  view.remaining=12000;
  for(const b of data.items)part.append(blockNode(view,b));
  const last=offset+data.items.length;
  if(offset>0 || data.next!=null)part.append(div("end-page",
    offset>0 && btn("Previous",()=>readPage(view,Math.max(0,offset-40)),"soft","back"),
    span("muted",(offset+1)+"–"+last+" of "+data.total),
    data.next!=null && btn("Next",()=>readPage(view,data.next),"soft","next")));
  view.article.replaceChildren(part);
  view.article.scrollTop=0;
  if(focus!==null){
    const node=part.querySelector('[data-block="'+focus+'"]');
    if (!node)throw Error("This passage is no longer in the edition.");
    view.article.scrollTop=Math.max(0,node.offsetTop-view.article.offsetTop-62);
    if($(".panels.reading") || matchMedia("(min-width:982px)").matches)await sourceAt(view,focus,view.query,[],false);
  }
}
function literal(text,find) {
  const holder=document.createDocumentFragment();
  const value=String(text??"");
  const phrase=find?.trim();
  if(!phrase || phrase.length>1024 || value.length>100000)return document.createTextNode(value);
  let last=0,n=0;
  const rx=new RegExp(phrase.replace(/[.*+?^$()|[\]\\]/g,"\\$&"),"giu");
  for (const m of value.matchAll(rx)) {
    holder.append(value.slice(last,m.index),h("mark",null,m[0]));
    last=m.index+m[0].length;
    if(++n>120)break;
  }
  holder.append(value.slice(last));
  return holder;
}
function sourceText(s,find) {
  const loc=[s.page?"Page "+s.page:null,s.element,s.cue?s.cue.start+" – "+s.cue.end:null].filter(Boolean);
  const info=div("source-text",loc.length>0 && span("kicker",loc.join(" · ")),
    s.excerpt!=null?h("blockquote",null,literal(s.excerpt,find)):small("The source has no text excerpt."));
  if(s.start!=null)info.append(span("detail",(s.byte_basis==="observation_text"?"Extracted text":String(s.byte_basis||"Source").replaceAll("_"," "))+" · bytes "+s.start+"–"+s.end));
  return info;
}
function locator(node,rect) {
  if(!rect)return;
  node.append(span("detail","x "+rect.x.toFixed(2)+"   y "+rect.y.toFixed(2)+"   "+rect.w.toFixed(2)+" × "+rect.h.toFixed(2)));
}
async function sourceAt(view,block,find="",findings=[],interactive=true) {
  if(!currentReader(view))return;
  const {grid,article,rail}=view;
  const trigger=document.activeElement;
  const keyboard=interactive && trigger?.matches(":focus-visible");
  const refilter=keyboard && rail.contains(trigger) && trigger.tagName==="INPUT";
  if(interactive)selectPane(true);
  if(!rail.contains(trigger))view.sourceReturn=keyboard?trigger:null;
  const request=++ui.sourceKey;
  const isHere=()=>currentReader(view)&&request===ui.sourceKey;
  view.focus=block;
  article.querySelector(".picked")?.classList.remove("picked");
  const active=article.querySelector('[data-block="'+block+'"]');
  const anchor=active?.getBoundingClientRect().top;
  active?.classList.add("picked");
  const body=div("source-body",small("Checking the original…"));
  const close=tool("Close source","close",()=>closeSource(view));
  rail.replaceChildren(div("source-top",icon("scan"),h("b",null,"Source"),close),body);
  rail.hidden=false;
  grid.classList.add("inspecting");
  if(active && article.clientWidth>0 && anchor)article.scrollTop+=active.getBoundingClientRect().top-anchor;
  view.toggle.setAttribute("aria-label","Hide source"); view.toggle.title="Hide source";
  if(keyboard)close.focus({preventScroll:true});
  const args={job:view.id,block};
  if(find.trim())args.find=find;
  try {
    const evidence=await api("passage",args);
    if(!isHere())return;
    const filter=input("Find a word or cell",find);
    filter.setAttribute("aria-label","Find in this passage");
    const form=h("form",{className:"row",onsubmit:safe(e=>{e.preventDefault();return sourceAt(view,block,filter.value,findings)})},filter,
      h("button",{type:"submit","aria-label":"Find source"},icon("search")));
    const sources=evidence.sources, cells=evidence.matching_cells||[];
    const hits=new Set(evidence.matching_sources||[]);
    const ordered=sources.map((s,index)=>({index,s})).sort((a,b)=>Number(hits.has(b.index))-Number(hits.has(a.index)));
    const choices=div("sources");
    const preview=div("preview");
    const add=(target,index,obj)=>{
      const cell=target==="cell";
      const loc=cell?"Row "+(obj.row+1)+" · Column "+(obj.column+1):(obj.page?"Page "+obj.page : "Source "+(index+1));
      const label=cell?div("cell-info",span("kicker",loc),h("b",null,obj.text)):sourceText(obj,find);
      const item=div("source-item",label);
      if(cell)item.prepend(span("detail","Page "+obj.page+"  ·  "+obj.element));
      if(obj.region)locator(item,obj.region);
      if(cell || obj.has_image) {
        const jump=btn(cell?"See cell":"See original",()=>draw(target,index,item),"soft","eye");
        item.append(jump);
      }
      choices.append(item);
      return item;
    };
    let showing=0;
    async function draw(target,index,item) {
      const call=++showing;
      preview.replaceChildren(small("Rendering source…"));
      choices.querySelector(".showing")?.classList.remove("showing");
      item.classList.add("showing");
      try {
        const img=await api("image",{...args,target,index});
        if(!isHere() || call!==showing)return;
        if (!/^data:image\/(png|jpeg|webp);base64,/.test(img.data_url))throw Error("Unrecognized source image.");
        const label=target==="cell"?"Original table cell":"Original region";
        const crop=h("img",{alt:label,src:img.data_url});
        const imageButton=btn("",()=>imageWindow(img,label),"crop");
        imageButton.setAttribute("aria-label","Enlarge "+label.toLowerCase());
        imageButton.append(crop);
        preview.replaceChildren(imageButton);
        if (item!==choices.firstChild)body.scrollTop=0;
      } catch(e) {if(isHere() && call===showing)preview.replaceChildren(div("problem",e.message))}
    }
    body.replaceChildren(form);
    if(refilter && document.activeElement===close)filter.focus({preventScroll:true});
    if(find && !hits.size && !cells.length)body.append(small("No literal source match. Showing the contributors to this passage."));
    for(const f of findings)body.append(div("problem",typeof f==="string"?f:JSON.stringify(f)));
    for(const warning of evidence.source_warnings||[])body.append(div("problem",warning));
    body.append(preview,choices);
    let imageIndex=null;
    for(const [i,c] of cells.entries()) {
      const item=add("cell",i,c);
      imageIndex??=["cell",i,item];
    }
    for(const {index,s} of ordered){
      const item=add("source",index,s);
      if(s.has_image)imageIndex??=["source",index,item];
    }
    if(!choices.childNodes.length)choices.append(small("No original locator was recorded for this block."));
    const mark=h("details","trace",h("summary",null,"Original and identifiers"),pathText(evidence.original_path),
      span("detail","BLAKE3"),pathText(evidence.original_blake3),span("detail","Edition "+view.id+" · Passage "+(block+1)+" · Block ID "+block));
    body.append(mark);
    if(imageIndex)await draw(...imageIndex);
  } catch(e) {if(isHere())body.replaceChildren(div("problem",e.message))}
}
function imageWindow(img,title) {
  const d=sheetDialog(title,true);
  if (!d)return;
  const picture=h("img",{src:img.data_url,alt:title,className:"full-crop"});
  d.body.append(picture);
  const b=btn("Actual size",()=>{
    b.textContent=picture.classList.toggle("actual")?"Fit width":"Actual size";
  },"soft");
  d.foot.append(b,btn("Done",dismiss,"primary"));
}
function details(info) {
  const d=sheetDialog("Edition details");
  if (!d)return;
  const {job,metadata,blocks}=info;
  d.body.append(heading(job.title),pair("Edition","#"+job.id),pair("Accepted blocks",blocks),
    pair("Updated",stamp(job.updated)),pair("Source",job.source),pair("Published",job.output));
  if(metadata?.summary)d.body.append(small(metadata.summary));
  if(metadata?.tags?.length)d.body.append(small(metadata.tags.join("  ·  ")));
  const links=actions(btn("Verify original",()=>d.run(async()=>{
    const original=await api("original",{job:job.id});
    return ()=>d.body.append(div("report",heading("Original verified"),pathText(original.path),pair("BLAKE3",original.blake3),browse(original.path)));
  }),"soft","check"),btn("Published Markdown",()=>markdownWindow(job.id),"soft"),browse(job.output),btn("Activity and costs",()=>jobWindow(job.id),"soft","clock"),btn("New edition…",()=>importDialog("extract",null,job),"soft"));
  if(info.has_changes)links.append(btn("Edits",()=>changesWindow(job.id),"soft"));
  if(info.settings?.pipeline==="editorial")links.append(btn("Corrections",()=>correctionsWindow(job.id),"soft"));
  d.body.append(links);
  d.foot.append(btn("Done",dismiss,"primary"));
}
function markdownWindow(id,parse=null) {
  const d=sheetDialog("Published Markdown",true);
  if(!d)return;
  const pre=h("pre","raw");
  d.body.append(pre);
  let cursor=0;
  const trail=[];
  async function load(){
    return d.run(async()=>{
      const chunk=await api(parse?"parse_text":"print",{...(parse||{job:id}),offset:cursor});
      return ()=>{
        pre.textContent=chunk.text;d.body.scrollTop=0;
        d.foot.replaceChildren(span("muted","Byte "+chunk.offset+" / "+chunk.bytes));
        if(trail.length)d.foot.append(btn("Previous",()=>{cursor=trail.pop();return load()},"soft"));
        if(chunk.next!=null){d.foot.append(btn("Next",()=>{trail.push(cursor);cursor=chunk.next;return load()},"soft"))}
        d.foot.append(btn("Done",dismiss,"primary"));
      };
    });
  }
  return load();
}
function exportBook(info) {
  const d=sheetDialog("Export edition");
  if(!d)return;
  const target=pathChoice("Destination folder","output",info.job.destination);
  const format=options([["md","Markdown"],["txt","Plain text"],["okf","Open Knowledge Format"]],"md");
  const create=flag("Create the folder if needed");
  const disclosure=small();
  format.onchange=()=>{
    const path=format.value==="md" && ui.library.settings?.publishes_source_path;
    disclosure.textContent=path?"The Markdown header includes the full source path.":format.value==="okf"?"This bundle includes the source filename.":"";
    disclosure.hidden=!disclosure.textContent;
  };
  format.onchange();
  d.body.append(heading(info.job.title),label("Format",format),disclosure,target.label,create.label,small("Exports a separate copy using the current presentation settings. Your accepted edition stays unchanged."));
  d.foot.append(btn("Cancel",dismiss,"plain"),btn("Export",()=>d.run(async()=>{
    const r=await api("export",{job:info.job.id,format:format.value,destination:target.input.value,create_output:create.input.checked});
    return ()=>{
      d.body.replaceChildren(heading("Exported"),pathText(r.path));
      d.foot.replaceChildren(...[browse(r.path),btn("Done",dismiss,"primary")].filter(Boolean));
    };
  }),"primary","export"));
}
