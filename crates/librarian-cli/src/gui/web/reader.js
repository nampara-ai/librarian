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
    view.trail=[];
    view.returnToText=btn("Back to text",()=>backFromReference(view),"soft","back");
    view.returnToText.hidden=true;
    const toolbar=sectionBar(title,view.returnToText,toggle,btn("Export",()=>exportBook(info),"soft","export"),tool("Edition details","more",()=>details(info)));
    main.replaceChildren(toolbar,grid);
    await readPage(view,block == null ? 0 : Math.floor(block/40)*40,block);
  });
}
function closeSource(view,returnFocus=true) {
  ui.sourceKey++;
  const restore=view.rail.contains(document.activeElement);
  const chosen=view.article.querySelector(".cell-picked");
  const anchor=chosen?.getBoundingClientRect().top;
  chosen?.classList.remove("cell-picked");
  view.rail.hidden=true;
  view.rail.replaceChildren();
  view.grid.classList.remove("inspecting");
  if(chosen && anchor!=null)view.article.scrollTop+=chosen.getBoundingClientRect().top-anchor;
  view.toggle.setAttribute("aria-label","Show source");
  view.toggle.title="Show source";
  view.article.querySelector(".picked")?.classList.remove("picked");
  if(returnFocus && chosen) {
    revealCell(view.article,chosen);
    chosen.focus({preventScroll:true});
  } else if(returnFocus && restore) {
    (view.sourceReturn?.isConnected?view.sourceReturn:view.toggle).focus({preventScroll:true});
  }
  view.sourceReturn=null;
}
function blockNode(view,b) {
  const inspect=(find="")=>sourceAt(view,b.block,find);
  const label=b.page ? "p. "+b.page : "§ "+(b.block+1);
  const cue=btn(label,()=>inspect(view.focus===b.block?view.query:""),"margin");
  cue.title="Inspect source for passage "+(b.block+1);
  cue.setAttribute("aria-label",cue.title);
  const readable=view.remaining>0 || view.focus===b.block || b.kind==="table";
  const body=b.figure!=null?b.markdown.slice(b.markdown.indexOf("\n")+1):b.markdown;
  const prose=div("prose",readable ? window.LibrarianEdition.render(body,view.focus===b.block?view.query:"") : h("pre","raw",body));
  if (b.figure!=null) {
    const picture=btn(b.figure||"View image",()=>inspect(),"soft figure-view","eye");
    picture.setAttribute("aria-label","View image"+(b.figure?" · "+b.figure:""));
    prose.prepend(picture);
  }
  view.remaining-=prose.getElementsByTagName("*").length;
  const onlyAnchor=!prose.textContent.trim() && prose.querySelector("[data-anchor]");
  if(!prose.textContent && b.markdown && !onlyAnchor)prose.textContent=b.markdown;
  const node=h("section",{className:"passage "+b.kind,"data-block":b.block,"data-revision":b.revision},cue,prose);
  if(onlyAnchor && !b.findings?.length)node.hidden=true;
  if (b.findings?.length)node.append(btn("Review "+count(b.findings.length,"finding"),()=>sourceAt(view,b.block,"",b.findings),"review-link"));
  const choose=cell=>{
    const {line,row,column}=cell.dataset;
    const slot=line==null?null:{line:Number(line),row:Number(row),column:Number(column)};
    const text=cell.dataset.cell;
    const find=new TextEncoder().encode(text).length<=1024 ? text : "";
    return sourceAt(view,b.block,find,[],true,cell,slot);
  };
  prose.addEventListener("focusin",e=>{
    const cell=e.target.closest("[data-cell]");
    if (!cell)return;
    const previous=cell.closest("table").querySelector('[data-cell][tabindex="0"]');
    if(previous && previous!==cell)previous.tabIndex=-1;
    cell.tabIndex=0;
  });
  prose.addEventListener("keydown",safe(e=>{
    const cell=e.target.closest("[data-cell]");
    if(e.target.closest("[data-reference]"))return;
    if (!cell || e.metaKey || e.ctrlKey || e.altKey || e.shiftKey)return;
    if(e.key==="Enter" || e.key===" ") {
      e.preventDefault();
      if(!e.repeat)return choose(cell);
    }
    if(!["ArrowUp","ArrowDown","ArrowLeft","ArrowRight","Home","End"].includes(e.key))return;
    e.preventDefault();
    const tr=cell.parentElement, rows=cell.closest("table").rows, step=Number(e.key==="ArrowDown")-Number(e.key==="ArrowUp");
    let row=rows[tr.rowIndex+step];
    if(step && cell.dataset.line!=null && !row?.cells[0]?.hasAttribute("data-cell")) {
      const adjacent=window.LibrarianEdition.locate(prose,Number(cell.dataset.line),Number(cell.dataset.row)+step,0);
      row=adjacent?.parentElement;
    }
    const x=e.key==="Home"?0:e.key==="End"?tr.cells.length-1:cell.cellIndex+Number(e.key==="ArrowRight")-Number(e.key==="ArrowLeft");
    if(row)row.cells[Math.min(row.cells.length-1,x)]?.focus();
  }));
  prose.addEventListener("click",safe(e=>{
    const link=e.target.closest("[data-reference]");
    if(link)return followReference(view,b,link);
    if (!window.getSelection()?.isCollapsed || e.detail>1 || e.target.closest("a,button"))return;
    const cell=e.target.closest("[data-cell]");
    return cell?choose(cell):inspect(view.focus===b.block?view.query:"");
  }));
  return node;
}
async function followReference(view,b,link) {
  const token=++ui.pageKey,source=ui.sourceKey,modal=ui.modalKey;
  const fragment=link.dataset.reference;
  const result=await api("reader_link",{job:view.id,block:b.block,revision:b.revision,fragment},
    ()=>currentReader(view) && token===ui.pageKey && source===ui.sourceKey && link.isConnected && modal===ui.modalKey);
  const from={offset:view.offset,block:b.block,revision:b.revision,query:view.query,focus:view.focus,
    position:link.getBoundingClientRect().top-view.article.getBoundingClientRect().top,
    link:[...link.closest(".passage").querySelectorAll("[data-reference]")].indexOf(link)};
  return readPage(view,Math.floor(result.block/40)*40,result.block,{...result,fragment,from});
}
function backFromReference(view) {
  const last=view.trail.at(-1);
  if(last)return readPage(view,last.offset,last.block,last);
}
function arrive(view,node,landing) {
  const back=!landing.from;
  let mark=node;
  if(back) {
    view.trail.pop();
    mark=node.querySelectorAll("[data-reference]")[landing.link]||node;
  } else {
    if(view.trail.length>=100)view.trail.shift();
    view.trail.push(landing.from);
    if(landing.inline)mark=[...node.querySelectorAll("[data-anchor]")].find(x=>x.dataset.anchor===landing.fragment)||node;
  }
  view.returnToText.hidden=!view.trail.length;
  const dy=mark.getBoundingClientRect().top-view.article.getBoundingClientRect().top;
  view.article.scrollTop+=dy-(back?landing.position:54);
  if(mark.tagName!=="BUTTON")mark.tabIndex=-1;
  mark.focus({preventScroll:true});
}
async function readPage(view,offset,focus=null,landing=null) {
  if(!currentReader(view))return;
  const key=++ui.pageKey,source=ui.sourceKey,modal=ui.modalKey;
  const data=await api("reader",{job:view.id,offset,limit:40},
    ()=>currentReader(view) && key===ui.pageKey && (!landing || (source===ui.sourceKey && modal===ui.modalKey)));
  if(focus!==null && data.next!=null && focus>=data.next && data.next>offset) {
    return readPage(view,data.next,focus,landing);
  }
  if(landing && !data.items.some(b=>b.block===focus && b.revision===landing.revision))throw Error("The linked passage changed. Reopen this edition.");
  closeSource(view,false);
  view.offset=offset;view.next=data.next;
  if(landing)view.query=landing.query||"";
  view.focus=landing && !landing.from?landing.focus:focus;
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
    if(landing)return arrive(view,node,landing);
    view.article.scrollTop=Math.max(0,node.offsetTop-view.article.offsetTop-62);
    if(($(".panels.reading") && !matchMedia("(max-width:660px) and (max-height:365px)").matches) || matchMedia("(min-width:982px)").matches)
      await sourceAt(view,focus,view.query,[],false);
  }
}
function literal(text,find) {
  const holder=document.createDocumentFragment();
  const value=String(text??"");
  const phrase=find?.trim();
  if(!phrase || phrase.length>1024 || value.length>100000)return document.createTextNode(value);
  let last=0;
  for (const [a,b] of window.LibrarianEdition.findAll(value,phrase)) {
    holder.append(value.slice(last,a),h("mark",null,value.slice(a,b)));
    last=b;
  }
  holder.append(value.slice(last));
  return holder;
}
function sourceText(s,find) {
  const loc=[s.page?"Page "+s.page:null,s.element,s.cue?s.cue.start+" – "+s.cue.end:null].filter(Boolean);
  const info=div("source-text",loc.length>0 && span("kicker",loc.join(" · ")),
    s.joined_table && small("This page’s part of a continued table. Byte positions cover the joined table."),
    s.formatted_match && h("blockquote",null,literal(s.formatted_match,find)),
    s.formatted_match && small("Original Markdown"),
    s.excerpt!=null?h("blockquote",null,literal(s.excerpt,find)):small("The source has no text excerpt."));
  if(s.start!=null && s.end>s.start)info.append(span("detail",(s.byte_basis==="observation_text"?"Extracted text":String(s.byte_basis||"Source").replaceAll("_"," "))+" · bytes "+s.start+"–"+s.end));
  return info;
}
function locator(node,rect) {
  if(!rect)return;
  node.append(span("detail","x "+rect.x.toFixed(2)+"   y "+rect.y.toFixed(2)+"   "+rect.w.toFixed(2)+" × "+rect.h.toFixed(2)));
}
function clipBox(node) {
  const r=node.getBoundingClientRect(), left=r.left+node.clientLeft, top=r.top+node.clientTop;
  return {left,top,right:left+node.clientWidth,bottom:top+node.clientHeight};
}
function scrollDelta(a,b,lo,hi) {
  if(a>=lo && b<=hi)return 0;
  if(b-a>hi-lo)return a>=hi || b<=lo ? Math.floor(a-lo) : 0;
  const inset=Math.min(4,(hi-lo-(b-a))/2);
  return a<lo ? Math.floor(a-lo-inset) : Math.ceil(b-hi+inset);
}
function revealCell(article,cell) {
  const table=cell.closest("table"), view=clipBox(article), box=clipBox(table);
  let rect=cell.getBoundingClientRect();
  table.scrollLeft+=scrollDelta(rect.left,rect.right,Math.max(box.left,view.left),Math.min(box.right,view.right));
  rect=cell.getBoundingClientRect();
  article.scrollTop+=scrollDelta(rect.top,rect.bottom,view.top,view.bottom);
}
async function sourceAt(view,block,find="",findings=[],interactive=true,selected=null,slot=null,cellOffset=0) {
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
  article.querySelector(".cell-picked")?.classList.remove("cell-picked");
  const pinned=selected||active;
  const anchor=pinned?.getBoundingClientRect().top;
  selected?.classList.add("cell-picked");
  active?.classList.add("picked");
  const body=div("source-body",small("Checking the original…"));
  const close=tool("Close source","close",()=>closeSource(view));
  const title=h("b",null,"Source");
  rail.replaceChildren(div("source-top",icon("scan"),title,close),body);
  rail.hidden=false;
  grid.classList.add("inspecting");
  if(pinned && article.clientWidth>0 && anchor!=null) {
    article.scrollTop+=pinned.getBoundingClientRect().top-anchor;
    if(selected)revealCell(article,selected);
  }
  view.toggle.setAttribute("aria-label","Hide source"); view.toggle.title="Hide source";
  if(keyboard && (!selected || trigger!==selected || !article.clientWidth))close.focus({preventScroll:true});
  const args={job:view.id,block,revision:active?.dataset.revision};
  if(slot)args.cell=slot;
  if(cellOffset)args.cell_offset=cellOffset;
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
    const score=({s,index})=>hits.has(index)?2:s.formatted_match?1:0;
    const ordered=sources.map((s,index)=>({index,s})).sort((a,b)=>score(b)-score(a));
    const choices=div("sources");
    const preview=div("preview");
    const addresses=new Map();
    const add=(target,index,obj)=>{
      const cell=target==="cell";
      const spanText=(at,n)=>(at+1)+(n>1?"–"+(at+n):"");
      const loc=cell?"Row "+spanText(obj.row,obj.rowspan)+" · Column "+spanText(obj.column,obj.colspan):(obj.page?"Page "+obj.page : "Source "+(index+1));
      const label=cell?div("cell-info",span("kicker",loc),h("b",null,obj.text||"Empty cell")):sourceText(obj,find);
      const item=div("source-item",label);
      if(cell){
       const address=obj.record!=null?"Record "+obj.record:obj.observation!=null?"Observation "+(obj.observation+1):"Page "+obj.page;
       item.prepend(span("detail",address+"  ·  "+obj.element));
       addresses.set(index,{address,loc,display:obj.display});
     }
      if(cell && !obj.has_image && obj.observation==null)item.append(small("No cell image was recorded. Inspect the table under Passage sources."));
      else if(obj.region)locator(item,obj.region);
      if(obj.has_image) {
        const jump=btn(cell?"See cell":"See original",()=>draw(target,index,item,obj.witness,true),"soft","eye");
        item.append(jump);
      }
      choices.append(item);
      return item;
    };
    let showing=0;
    const located=h("p",{className:"muted",role:"status",hidden:true});
    const pickCell=d=>{
      article.querySelector(".cell-picked")?.classList.remove("cell-picked");
      const at=d && active?.isConnected ? window.LibrarianEdition.locate(active,d.line,d.row,d.column) : null;
      located.textContent=at?"":d?"This cell is not drawn in the reading text. Nothing is marked.":"The reading text has no verified position for this cell. Nothing is marked.";
      located.hidden=!!at;
      view.sourceReturn=at;
      if(!at)return;
      at.classList.add("cell-picked");
      if(article.clientWidth>0)revealCell(article,at);
    };
    async function draw(target,index,item,witness,chosen=false) {
      const call=++showing;
      const origin=target==="cell" && addresses.get(index);
      if(chosen && origin)pickCell(origin.display);
      else if(chosen)located.hidden=true;
      title.textContent=origin?origin.loc.replace('Column ','Col '):"Source";
      title.title=origin?origin.address+" · "+origin.loc:"";
      preview.replaceChildren(small("Rendering source…"));
      choices.querySelector(".showing")?.classList.remove("showing");
      item.classList.add("showing");
      try {
        const img=await api("image",{...args,target,index,witness,revision:evidence.revision});
        if(!isHere() || call!==showing)return;
        if (!/^data:image\/(png|jpeg|webp);base64,/.test(img.data_url))throw Error("Unrecognized source image.");
        const label=target==="cell"?"Original table cell":"Original region";
        const crop=h("img",{alt:label,src:img.data_url});
        const imageButton=btn("",()=>imageWindow(img,label),"crop");
        imageButton.setAttribute("aria-label","Enlarge "+label.toLowerCase());
        imageButton.append(crop);
        preview.replaceChildren(imageButton);
        body.scrollTop=0;
      } catch(e) {if(isHere() && call===showing)preview.replaceChildren(div("problem",e.message))}
    }
    body.replaceChildren(form);
    if(refilter && document.activeElement===close)filter.focus({preventScroll:true});
    const result=evidence.cell_resolution;
    const total=evidence.cell_count;
    if(result==="exact")body.append(span("kicker","Original cell"));
    else if(result==="combined")body.append(small("This entry combines "+count(total,"source cell")+". Choose one to inspect."));
    else if(result==="unavailable")body.append(small("No cell could be verified at this position. Inspect the contributing material below."));
    else if(result==="candidates" && selected)body.append(small("The original position is uncertain. "+(total===1?"One possible match":total+" possible matches")+" by text. Choose a cell to inspect."));
    else if(total)body.append(small(count(total,"cell")+" with this text."));
    else if(find && !hits.size && sources.some(s=>s.formatted_match))body.append(small("Found in the reading text after Markdown formatting. The source contains markup between these words."));
    else if(find && !hits.size)body.append(small("No literal source match. Showing the contributors to this passage."));
    else if(find && hits.size)body.append(small("Literal match in "+count(hits.size,"source excerpt")+"."));
    for(const f of findings)body.append(div("problem",typeof f==="string"?f:JSON.stringify(f)));
    for(const warning of evidence.source_warnings||[])body.append(div("problem",warning));
    body.append(located,preview,choices);
    let image=null;
    for(const [i,c] of cells.entries()) {
      const index=evidence.cell_offset+i;
      const item=add("cell",index,c);
      if(result==="exact" && total===1 && c.has_image)image=["cell",index,item,c.witness];
    }
    if(total>cells.length) {
      const start=evidence.cell_offset, end=start+cells.length;
      const show=offset=>sourceAt(view,block,find,findings,true,selected,slot,offset);
      choices.append(group(start>0 && btn("Previous",()=>show(Math.max(0,start-60)),"plain","back"),
        small((start+1)+"–"+end+" of "+total),end<total && btn("Next",()=>show(end),"plain","next")));
    }
    if(total && sources.length)choices.append(span("kicker","Passage sources"));
    for(const {index,s} of ordered){
      const item=add("source",index,s);
      if(!selected && !total && sources.length===1 && s.has_image && (!find || hits.has(index)))image=["source",index,item,s.witness];
    }
    if(!choices.childNodes.length)choices.append(small("No original locator was recorded for this block."));
    const mark=h("details","trace",h("summary",null,"Original and identifiers"),pathText(evidence.original_path),
      span("detail","BLAKE3"),pathText(evidence.original_blake3),span("detail","Edition "+view.id+" · Passage "+(block+1)+" · Block ID "+block));
    body.append(mark);
    if(image)await draw(...image);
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
