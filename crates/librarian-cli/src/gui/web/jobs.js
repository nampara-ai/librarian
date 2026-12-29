"use strict";
function processing(settings) {
  const sourceNote=settings?.publishes_source_path && small("The Markdown header includes the full source path.");
  if (!settings || settings.mode==="extract")return div("mode-note",icon("check"),div("",h("b",null,"Local extraction"),small("Uses local engines only. No model requests or engine downloads."),sourceNote));
  const {provider,model,vision_model,vision,ceilings,priced}=settings;
  const limits=ceilings||{};
  const context=settings.pipeline==="editorial"?"the filename, glossary and house style":settings.pipeline==="fast"?"the filename and glossary":"the glossary";
  return div("report",heading("Provider access"),pair("Provider",provider),pair("Server",settings.provider_origin||"Profile unavailable"),pair("Text model",model),
    vision && pair("Vision model",vision_model),pair("Connection",settings.ai.replaceAll("_"," ")),
    pair("Content",vision?"Text and images":"Text"),pair("Per job",count(limits.max_requests,"request")+" · "+Number(limits.max_generated_tokens).toLocaleString()+" generated tokens"),
    pair("Cost ceiling",limits.max_cost==null?"No dollar ceiling":dollars(limits.max_cost)),
    small("The provider may also receive "+context+"."),sourceNote,
    !priced && div("problem","This profile cannot estimate a total price."));
}
function importDialog(mode="extract",sourcePath=null,retry=null,previous=null) {
  if(!ui.library?.workspace)return workspaceDialog();
  const parse=mode==="parse";
  const d=sheetDialog(retry?"Create a new edition":parse?"Parse a PDF":"Import documents");
  if(!d)return;
  const source=pathChoice(parse?"PDF or folder":"File or folder","file",previous?.sources?.[0]||sourcePath||"",true);
  const output=pathChoice("Output folder","output",previous?.destination||ui.library.root.replace(/[\\/]$/,"")+(ui.library.root.includes("\\")?"\\":"/")+(parse?"Layout":"Editions"));
  const create=flag("Create the output folder if needed",previous?.create_output??true);
  const recursive=flag("Include subfolders",previous?.recursive);
  const method=options([["extract","Extract locally"],["clean","Clean with AI"]],mode);
  method.setAttribute("aria-label","Processing");
  const explainer=div("method");
  const switches=parse?[
    ["ocr","Use local OCR for pages without text"],["words","Include positioned words in JSON"],["page_markers","Mark page boundaries"],["furniture","Keep running headers, footers and page numbers"],["plain","Plain text in Markdown"]
  ]:[["body_only","Body only"],["no_vision","Do not send page images"],["transcript","Transcript editing"]];
  const fields=switches.map(([key,title])=>({key,...flag(title,previous?.[key])}));
  const block=h("details","options",h("summary",null,"Options"),!retry && recursive.label,...fields.map(x=>x.label));
  if(retry)d.body.append(heading(retry.title),small("Uses the retained original and the current settings. The earlier edition remains in the library."),pathText(retry.destination));
  else d.body.append(source.label,output.label,create.label);
  if(!parse)d.body.append(label("Processing",method));
  function modeNote() {
    if(parse){explainer.replaceChildren(small("Saves Markdown and layout JSON separately. No model use or searchable library entry."));return}
    const clean=method.value==="clean";
    for(const field of fields)field.label.hidden=!clean&&field.key!=="body_only";
    if(!clean)explainer.replaceChildren(processing(null));
    else explainer.replaceChildren(small("Uses this library’s saved profile. Review the provider, material and limits before you start."));
  }
  method.onchange=modeNote;
  modeNote();
  d.body.append(explainer,block);
  const preview=()=>d.run(async()=>{
    const action=parse?"parse":method.value;
    const values=Object.fromEntries(fields.filter(x=>!x.label.hidden).map(f=>[f.key,f.input.checked]));
    const request={mode:action,...values,...(retry?{retry:retry.id}:{sources:[source.input.value],destination:output.input.value,create_output:create.input.checked,recursive:recursive.input.checked})};
    if(!retry && (!source.input.value.trim() || !output.input.value.trim()))throw Error("Choose a source and an output folder.");
    const checking=small(action==="clean"?"Checking files and verifying the selected contents…":"Checking the selected files…");
    d.body.append(checking);
    try {
      const plan=await api("preview",request);
      return ()=>reviewPlan(plan,request,retry);
    } finally {checking.remove()}
  });
  d.foot.append(btn("Cancel",dismiss,"plain"),btn("Review files",preview,"primary","right"));
  if(!retry)source.input.focus();
}
function jobRefs(items) {return items.map(({id,revision})=>({id,revision}))}
async function runBatch(jobs,mode,resume=false,authorize_paths=false) {
  return api("run",{jobs:jobRefs(jobs),mode,authorize_ai:mode==="clean",resume,authorize_paths});
}
function runNotice() {return small("Once started, processing continues after you close Librarian. You can pause or cancel a job in Queue.")}
function sourceFingerprint(digest) {
  return h("details","options",h("summary",null,"Source fingerprint (BLAKE3)"),pathText(digest));
}
function reviewPlan(plan,request,retry) {
  const parse=plan.mode==="parse",paid=plan.mode==="clean";
  const d=sheetDialog("Review "+count(plan.files.length,"file"));
  const files=div("files",plan.files.map((file,i)=>div("candidate",group(docIcon(file.path),div("copy",pathText(file.path),
    small(file.format+" · "+sizeText(file.bytes)),plan.blake3?.[i]&&sourceFingerprint(plan.blake3[i]))),file.warning&&div("problem",file.warning))));
  const consent=flag("I authorize provider requests for these files within the displayed limits.");
  if(retry)d.body.append(span("detail","Original source"),pathText(retry.source),span("detail","Retained copy"));
  d.body.append(files,span("detail","Output folder"),pathText(plan.destination),parse?small("This runs locally. Published editions are separate from PDF layout files."):processing(plan.settings));
  for(const warning of plan.warnings)d.body.append(small(warning));
  for(const blocker of plan.blockers)d.body.append(div("problem",blocker));
  if(paid)d.body.append(small("A general CLI or terminal worker can also process queued jobs later. If a file changes before it is saved in the library, review it again."),consent.label);
  if(!parse)d.body.append(runNotice());
  const back=btn("Back",()=>importDialog(plan.mode,null,retry,request),"plain","back");
  d.foot.append(back);
  if(plan.blockers.length || !plan.files.length)return;
  const submit=run=>d.run(async()=>{
    if(paid && !consent.input.checked)throw Error("Check the provider and limits before authorizing these jobs.");
    let result;
    try {
      result=parse?await api("parse",{plan:plan.plan}):await api("queue",{plan:plan.plan,authorize_ai:paid,run_now:run});
    } catch(e) {
      if(d.alive()){
        const review=btn("Review again",()=>d.run(async()=>{
          const fresh=await api("preview",request);
          return ()=>reviewPlan(fresh,request,retry);
        }),"primary","right");
        d.foot.replaceChildren(back,review);
        if(paid)consent.label.remove();
      }
      throw e;
    }
    if(parse)return async()=>{dismiss();await go("parse");ui.parse=result;parseBanner();scheduleRefresh()};
    ui.batch=result.jobs.map(j=>j.id);
    let problem;
    if(run) {
      try {await runBatch(result.jobs,plan.mode)} catch(e){problem=e}
    }
    return async()=>{
      dismiss();
      await go("queue");
      if(problem)toast("Saved in the queue. Check these jobs before starting again. "+problem.message,true);
      else toast(count(result.jobs.length,"job")+(run?" submitted":" queued"));
    };
  });
  const controls=[btn(parse?"Parse PDF":paid?"Queue and run with AI":"Extract locally",()=>submit(true),"primary")];
  if(!parse)controls.unshift(btn("Queue only",()=>submit(false),"soft"));
  if(paid){controls.forEach(b=>b.disabled=true);consent.input.onchange=()=>controls.forEach(b=>b.disabled=!consent.input.checked)}
  d.foot.append(...controls);
}
function progressBar(done,total) {
  const el=h("progress",{"aria-label":"Job progress"});
  if(total>0){el.max=total;el.value=Math.min(done,total)}
  return el;
}
function batchBar() {
  const first=ui.batch[0],last=ui.batch[ui.batch.length-1];
  return div("batch",span("","Latest batch · #"+first+(first===last?"":" – #"+last)),tool("Hide batch label","close",()=>{ui.batch=null;$(".batch")?.remove()}));
}
function jobProgress({job,interrupted}) {
  const part=div("running");
  if(job.status==="running" && !interrupted)part.append(progressBar(job.done,job.total));
  part.append(group(statusLabel(job,interrupted),job.stage && job.status!==job.stage && span("muted",job.stage.replaceAll("_"," ")),job.total>0 && span("detail",job.done+" / "+job.total)));
  if(interrupted)part.append(h("div",{className:"caution",role:"status"},"The worker stopped while this job was marked as running. Refresh the job to check its state. To continue, choose Pause, then Resume and review the settings."));
  if(job.error)part.append(div("problem",job.error));
  return part;
}
function controls(detail) {
  const {job}=detail, state=job.status;
  const list=actions();
  if(["complete","needs_review"].includes(state)){
    list.append(btn("Read edition",()=>{if(dialog.open)dismiss();selectPane(true);return readBook(job.id)},"primary","book"),
      btn("Export",()=>exportBook(detail),"soft","export"));
  }
  if(["queued","paused","budget_exhausted","failed"].includes(state)){
    list.append(btn(state==="queued"?"Start this job…":"Resume…",()=>reviewRun(detail),"primary","right"));
  }
  if(["queued","running"].includes(state))list.append(btn("Pause",()=>controlJob(job,"pause"),"soft","pause"));
  if(["queued","running","paused"].includes(state))list.append(btn("Cancel job…",()=>confirmCancel(job),"plain"));
  if(job.mode==="clean")list.append(btn("Usage and limits",()=>budgetWindow(detail),"soft"));
  if(detail.has_changes)list.append(btn("Edits",()=>changesWindow(job.id),"soft"));
  if(!["running","queued"].includes(state))list.append(btn("New edition…",()=>importDialog("extract",null,job),"soft"));
  return list;
}
function jobBody(info) {
  const {job}=info;
  const body=div("activity",jobProgress(info),controls(info),heading("Files"),
    pair("Source",job.source),pair("Output",job.output||job.destination),pair("Last change",stamp(job.updated)));
  if(job.output && channel.native)body.append(browse(job.output));
  body.append(heading("Processing"),pair("Mode",job.mode==="clean"?"AI · "+info.settings.pipeline:"Local extraction"),
    pair("Provider requests",job.requests),pair("Input / output tokens",job.input_tokens+" / "+job.output_tokens),
    pair("Cache hits",job.cache_hits),pair("Recorded cost",dollars(job.cost)));
  if(info.events.length)body.append(heading("Latest events"),...info.events.map(e=>div("event",span("detail",stamp(e.at)),span("",e.message))));
  return body;
}
async function jobWindow(job) {
  const d=sheetDialog("Activity and costs");
  if(!d)return;
  d.body.append(small("Loading…"));
  const info=await api("job",{job});
  if(d.alive()){d.body.replaceChildren(jobBody(info));d.foot.append(btn("Done",dismiss,"primary"))}
}
function jobPanel(info){
  return div("detail-page",div("measure",span("kicker","Job #"+info.job.id),h("h1",null,info.job.title),jobBody(info)));
}
async function showJob(job){
  const key=++ui.openKey;
  const content=$("#content");
  content.replaceChildren(div("loading","Reading job…"));
  await openError(content,key,async()=>{
    const info=await api("job",{job});
    if(key!==ui.openKey)return;
    content.replaceChildren(sectionBar("Job #"+job,tool("Refresh job","refresh",()=>refreshJob(job))),jobPanel(info));
    content.dataset.jobLive=job;
  });
}
async function updateJob(job){
  const key=ui.openKey;
  const page=$("#content .detail-page");
  if(!page || $("#content").dataset.jobLive!==String(job))return;
  const info=await api("job",{job},()=>key===ui.openKey && page.isConnected && !dialog.open);
  if(!window.getSelection()?.isCollapsed)return;
  const focus=page.contains(document.activeElement)?document.activeElement.textContent:null;
  const y=page.scrollTop;
  const next=jobPanel(info);
  page.replaceWith(next);
  next.scrollTop=y;
  if(focus)[...next.querySelectorAll("button")].find(b=>b.textContent===focus)?.focus({preventScroll:true});
}
async function refreshJob(id){
  if(dialog.open)dismiss();
  const generation=ui.generation, open=ui.openKey, entering=ui.view!=="queue";
  if(entering)await go("queue");
  else await refreshList(false);
  if(ui.generation!==generation || ui.view!=="queue" || (!entering && ui.openKey!==open))return;
  if(entering)selectPane(true);
  pick("job:"+id);
  return showJob(id);
}
async function controlJob(job,action){
  if (ui.busy)return;
  const response=await api(action,{job:job.id});
  toast(response.changed?(action==="pause"?"Pause requested.":"Cancelled. Checkpoints are kept."):"This job already changed. Check its current state.");
  return refreshJob(job.id);
}
function confirmCancel(job){
  const d=sheetDialog("Cancel job #"+job.id+"?");
  if(!d)return;
  d.body.append(heading(job.title),small("This stops processing for this document. Its original and completed checkpoints remain in the library."));
  d.foot.append(btn("Keep job",dismiss,"plain"),btn("Cancel job",()=>d.run(async()=>{
    const result=await api("cancel",{job:job.id});
    return ()=>refreshJob(result.job.id);
  }),"danger"));
}
function reviewRun(info){
  const {job,settings}=info;
  const d=sheetDialog((job.status==="queued"?"Start":"Resume")+" job #"+job.id);
  if(!d)return;
  const paid=job.mode==="clean";
  const agree=flag("I authorize these provider requests and limits for this document.");
  d.body.append(heading(job.title),pair("Source",job.source),pair("Destination",job.destination),processing(settings),runNotice());
  if(paid && (settings.ai!=="ready" || !settings.provider_origin)){
    d.body.append(div("problem","This job needs a matching verified provider and an available key. Check the launch profile in Library settings."));
    d.foot.append(btn("Back",dismiss,"plain"),btn("Library settings",settingsDialog,"soft","settings"));
    return;
  }
  const checking=small("Checking this job’s source…");
  d.body.append(checking);
  d.foot.append(btn("Back",dismiss,"plain"));
  return d.run(async()=>{
    let source;
    try {
      source=await api("review_source",{job:job.id,revision:job.revision});
    } finally {checking.remove()}
    return ()=>{
      d.body.append(small(source.retained?"Uses the original kept in this library.":"Uses the current file at this path."));
      if(source.changed)d.body.append(div("problem","The file changed since it was queued. Starting this job approves the current file."));
      if(source.blake3)d.body.append(sourceFingerprint(source.blake3));
      if(source.html)d.body.append(small("Images linked from HTML will not be opened."));
      const start=btn(paid?"Run with AI":"Run locally",()=>d.run(async()=>{
        if(paid && !agree.input.checked)throw Error("Confirm these provider requests first.");
        await runBatch([{id:job.id,revision:source.revision}],job.mode,job.status!=="queued",true);
        return ()=>refreshJob(job.id);
      }),"primary");
      if(paid){d.body.append(agree.label);start.disabled=true;agree.input.onchange=()=>start.disabled=!agree.input.checked}
      d.foot.append(start);
    };
  });
}
function settingsDialog(){
  const d=sheetDialog("Library settings");
  if (!d)return;
  return d.run(async()=>{
    const state=await api("state");
    return ()=>{
      if(!state.workspace || state.workspace!==ui.library.workspace){dismiss();return display(state)}
      ui.library=state;
      const {settings:s,engines}=state;
      const editable=channel.native && state.setup_available===true;
      const pending=editable && setupDesk.unsaved();
      d.body.append(heading("Workspace"),pathText(state.root),actions(btn("Open another…",pending?setupDesk.leave:workspaceDialog,"soft","folder"),browse(state.root)),
        heading("Local engines"),pair("PDFium",engines.pdf?"Installed":"Missing"),
        pair("OCR",engines.paddle?"Installed":"Missing"),pair("Tesseract",state.trusted_profile?(engines.tesseract_languages.join(", ")||"No languages detected"):"Discovery off"));
      if(!state.trusted_profile)d.body.append(small("This folder uses bundled engines or an installed Tesseract for local OCR. Open a trusted library at launch to use its installed engines and provider settings."));
      else if(!editable && (!engines.pdf || !engines.paddle))d.body.append(small("Install missing engines from "+(state.powershell?"PowerShell":"a terminal")+". This downloads files."),cli("engines install"));
      if(state.trusted_profile)d.body.append(heading("Provider"),pair("Connection",s.ai.replaceAll("_"," ")),pair("Server",s.provider_origin),pair("Text model",s.model||"Not selected"),
        pair("Vision model",s.vision_model||"Not selected"));
      if(editable){
        if(state.warning)d.body.append(div("caution",state.warning));
        if(pending)d.body.append(div("caution","This library has unsaved setup changes. They are not saved yet."));
        d.body.append(actions(btn(pending?"Continue setup…":"Change settings…",()=>setupDesk.open(d),pending?"primary":"soft","settings"),btn("Diagnose…",setupDesk.diagnose,"soft")),
          small("Change settings edits a draft of the provider, key, models, image reading, processing, limits, connection check and local engines. Nothing is saved until you choose Save."));
      } else {
        d.body.append(small(!channel.native?"Settings can be changed only in the Librarian app on this Mac. You can review settings here. You cannot enter keys or change settings here. Approved jobs can use saved credentials on the host.":
          "Open a profile from the list, or create a new one in an empty folder, to change settings."));
        if(state.trusted_profile)d.body.append(small("Run setup in "+(state.powershell?"PowerShell":"a terminal")+" to change models and credentials or verify a connection. Verification can incur a charge."),cli("setup"));
      }
      if(editable)safe(profileControls)(d,state);
      if(state.trusted_profile)d.body.append(heading("Configuration"),pathText(state.config_path));
      if(!channel.native)d.body.append(btn("Disconnect",()=>api("disconnect"),"soft"));
      d.foot.append(btn("Done",dismiss,"primary"));
    };
  });
}
function helpDialog(){
  const d=sheetDialog("Using Librarian");
  if(!d)return;
  d.body.append(heading("Import and read"),small("Choose Import, a file or folder, and a destination. Review the full list. Local extraction creates a searchable edition without sending the document to a model."),
    heading("Follow a passage"),small("Click text or its margin to see the contributing material. Drag to select text. A library search can find related terms in different parts of a block. The reader marks consecutive words. In Source, check whether the excerpt contains the words or supplied material that was edited."),
    small("Follow an internal note or reference, then choose Back to text to return. If the destination is missing or ambiguous, Librarian keeps your place."),
    heading("Check a table value"),small("Click a cell or focus the table and move with the arrow keys. Press Enter or Space. Original cell identifies the recorded position, even when a value repeats. Check the row, column and page or record. A combined heading can point to several originals. If the position is uncertain, choose a possible match yourself."),
    small("Choose See cell or See original to inspect an available image. See cell also brings a verified cell into view in the edition. A distant choice loads the rows around it. Close Source to keep using the arrow keys from the marked cell. Choose Show rows to fill a gap. A text file or an empty cell may have no image. Use Find a word or cell for a different question. A search for 17 can find $17 or 17% but skips 217 and 17.50."),
    heading("Work through the queue"),small("Click a job to inspect progress, costs and earlier decisions. A started batch continues when you close Librarian. Queue only leaves work for a later worker. For an interrupted job, refresh its status, choose Pause, then Resume and review the settings."),
    heading("Inspect a PDF"),small("PDF layout saves Markdown and a layout report without creating a searchable edition. Select a run to read its pages and original coordinates."),
    heading("Change settings"),small("Library settings shows the provider, models and local engines. In the Librarian app on this Mac, Change settings edits a draft for the launch, active or remembered profile. Choose Save settings to commit the draft. Close keeps the draft until you save, discard it, open another library or quit. Verify engines checks the local files without downloading anything. The browser and Portal show settings without changing them."),
    small("Type a new API key only in the secure macOS sheet. Choose whether to keep it for this session or store it on this Mac. A connection check sends one billed request, or up to two with separate text and image models. You confirm the number before sending. A passed check is reused until the provider, key or models change, or image reading is turned on after a check without images."),
    heading("Keys"),pair("Search","⌘ / Ctrl F"),pair("Import","⌘ / Ctrl O"),pair("Open a library","⌘ / Ctrl Shift O"),pair("Move in a table","Arrows, Home, End"),pair("Inspect a cell","Enter or Space"),pair("Library, queue, PDF","⌘ / Ctrl 1, 2, 3"),pair("Close a sheet or source","Esc"),pair("Back in Settings","Esc"),
    small("In a Cursive web Portal on macOS, Esc returns to the note. Choose Enter page to come back. Use Close source to resume at the marked cell."),
    btn("Library settings",settingsDialog,"soft","settings"));
  d.foot.append(btn("Done",dismiss,"primary"));
}
async function budgetWindow(info){
  const d=sheetDialog("Usage and limits");
  if(!d)return;
  const {job}=info;
  const {state,explanation,amendments}=await api("budget",{job:job.id});
  if(!d.alive())return;
  const used=state.used;
  const limits=state.ceilings;
  d.body.append(heading(job.title),pair("Requests",used.requests+" / "+limits.max_requests),
    pair("Generated tokens",used.output_tokens+" / "+limits.max_generated_tokens),pair("Held tokens",used.held_tokens),
    pair("Spent",state.priced?dollars(used.cost):"Price unknown"),
    pair("Held",state.priced?dollars(used.held_cost):"Price unknown"),
    pair("Spending limit",limits.max_cost==null?"None":dollars(limits.max_cost)),
    small(explanation));
  if(amendments.length){
    d.body.append(heading("Limit changes"));
    for(const a of amendments)d.body.append(pair(a.ceiling,a.previous+" → "+a.amended+" · "+stamp(a.at)));
  }
  if(!["running","complete","cancelled","needs_review"].includes(job.status)){
    const values=[["max_requests","Requests"],["max_generated_tokens","Generated tokens"]];
    if(limits.max_cost!=null)values.push(["max_cost","Cost in USD"]);
    const inputs=values.map(([key,title])=>({key,title,input:h("input",{type:"number",min:limits[key],step:key==="max_cost"?"any":1,value:limits[key]})}));
    const save=btn("Review higher limits",()=>{
      const diff=inputs.filter(x=>x.input.valueAsNumber!==limits[x.key]);
      if(!diff.length || diff.some(x=>!(x.input.valueAsNumber>limits[x.key]) || !x.input.checkValidity()))throw Error("Enter a larger value for at least one limit. Other limits must stay as they are.");
      const confirm=sheetDialog("Raise these limits?");
      confirm.body.append(heading(job.title),...diff.map(x=>pair(x.title,limits[x.key]+" → "+x.input.valueAsNumber)),small("This raises the limits for job #"+job.id+" only. It will not start the job or reset costs."));
      const update=Object.fromEntries(diff.map(x=>[x.key,x.input.valueAsNumber]));
      confirm.foot.append(btn("Cancel",dismiss,"plain"),btn("Raise limits",()=>confirm.run(async()=>{
        await api("raise",{job:job.id,revision:job.revision,authorize:true,...update});
        return ()=>refreshJob(job.id);
      }),"primary"));
    },"soft");
    d.body.append(h("details","options",h("summary",null,"Raise limits…"),...inputs.map(v=>label(v.title,v.input)),save));
  }
  d.foot.append(btn("Done",dismiss,"primary"));
}
async function changesWindow(id,offset=0){
  const d=sheetDialog("Recorded edits",true);
  if(!d)return;
  const data=await api("changes",{job:id,offset});
  if(!d.alive())return;
  d.body.append(small(count(data.sections,"section")+" · "+data.applied+" applied · "+data.failed+" failed · "+data.unconfirmed+" unconfirmed"));
  for (const edit of data.items){
    d.body.append(heading("§ "+edit.section+"   "+edit.path.join(" / ")),small(count(edit.rounds,"round")+(edit.confirmed?" · Confirmed":" · Unconfirmed")));
    for(const note of edit.notes)d.body.append(small(note));
    for(const change of edit.changes)d.body.append(div("compare",span("detail",change.kind),h("del","",change.before),h("ins","",change.after)));
  }
  const nav=pageArrows(offset,data.next,n=>changesWindow(id,n));
  if(nav)d.foot.append(nav);
  d.foot.append(btn("Done",dismiss,"primary"));
}
async function correctionsWindow(id,offset=0) {
  const d=sheetDialog("Private corrections");
  if(!d)return;
  const data=await api("reviews",{job:id,offset});
  if (!d.alive())return;
  d.body.append(small("Corrections stay in your feedback history. They leave the publication, original and search index intact."));
  if(!data.items.length)d.body.append(small("This edition has no editorial review units."));
  for(const unit of data.items){
    const text=h("textarea",{rows:7,value:unit.markdown,"aria-label":"Replacement text"});
    const reason=input("Reason for this correction");
    const item=h("details","options",h("summary",null,unit.segment+"   "+unit.markdown.slice(0,65)),label("Replacement",text),label("Reason",reason));
    item.append(btn("Save private correction",()=>d.run(async()=>{
      if(!reason.value.trim() || text.value===unit.markdown || !text.value.trim())throw Error("Edit the passage and explain the change.");
      const result=await api("feedback",{job:id,segment:unit.segment,replacement:text.value,reason:reason.value});
      return ()=>item.replaceChildren(h("summary",null,unit.segment+" · Saved feedback #"+result.feedback_id),small(reason.value),h("pre","raw",text.value));
    }),"soft"));
    d.body.append(item);
  }
  const nav=pageArrows(offset,data.next,n=>correctionsWindow(id,n));
  if(nav)d.foot.append(nav);
  d.foot.append(btn("Done",dismiss,"primary"));
}
function parseBanner() {
  if(ui.view!=="parse" || !ui.parse || !$("#list"))return;
  const t=ui.parse;
  $(".parse-banner")?.remove();
  const control=btn("Stop after this PDF",async()=>{
    if(t.task!==ui.parse?.task)return;
    ui.parse=await api("parse_stop",{task:t.task});
    parseBanner();
  },"plain");
  control.disabled=t.status!=="running";
  $("#list").prepend(div("parse-banner",small(t.message),progressBar(t.done,t.total),control));
}
async function watchParse() {
  if(ui.view!=="parse" || !ui.parse)return;
  const key=ui.parse.task;
  const t=await api("parse_status",{task:key},()=>ui.parse?.task===key && ui.view==="parse");
  ui.parse=t;
  if(t.status==="finished" || t.status==="failed"){
    ui.parse=null;
    await refreshList(false);
    if(ui.view!=="parse")return;
    if(t.error)toast(t.error,true);
    else if(t.history_warning)toast("Parsing finished. Open the temporary result to retry saving history.",true);
    else toast(t.result && ui.selected?"Parsing finished. The new result is first in Layout history.":t.message);
    if(t.result && !ui.selected && !dialog.open && window.getSelection()?.isCollapsed) {
      pick("parse:"+t.result);
      await showParse(t.result);
    }
  }else parseBanner();
}
async function showParse(key) {
  const token=++ui.openKey;
  const main=$("#content");
  main.replaceChildren(div("loading","Opening layout…"));
  await openError(main,token,async()=>{
    const data=await api("parse_result",{key});
    if(token!==ui.openKey)return;
    const measure=div("measure");
    const page=div("detail-page",measure);
    main.replaceChildren(sectionBar("PDF layout",btn("New parse",()=>importDialog("parse"),"soft","add")),page);
    const s=data.summary;
    measure.append(span("kicker",count(s.files,"file")+"   /   "+count(s.pages,"page")),h("h1",null,"Reading order"),
      small((s.degraded?s.degraded+" degraded · ":"")+s.failures+" failed · "+s.skipped+" skipped · "+Number(s.seconds).toFixed(2)+" s"));
    if (s.history_warning) {
      const notice=div("problem",h("b",null,"Temporary result"),small(s.history_warning),
        small("Keep the output folder. This entry stays here until you close the workspace or another history save fails."));
      const retry=btn("Retry saving history",async()=>{
        if(token!==ui.openKey || retry.disabled)return;
        retry.disabled=true;
        try {
          await api("parse_save_history",{key},()=>token===ui.openKey);
          if(token!==ui.openKey)return;
          notice.replaceChildren(small("Saved to Layout history."));
          await refreshList(false);
        } finally {retry.disabled=false;}
      },"soft");
      notice.append(retry);
      measure.append(notice);
    }
    for(const [path,why] of data.failures)measure.append(div("problem",pathText(path),why));
    if(!data.files.length)return;
    const select=options(data.files.map((v,index)=>[String(index),filename(v.source)+(v.degradation?' · needs another pass':'')]),"0");
    select.setAttribute("aria-label","Parsed file");
    const stats=div("report"),body=div("layout-page");
    const pager=group();
    pager.classList.add("layout-nav");
    const previous=tool("Previous PDF page","back",()=>draw(number-1));
    const next=tool("Next PDF page","next",()=>draw(number+1));
    const pick=h("input",{type:"number",min:1,"aria-label":"PDF page",className:"page-no"});
    const total=span("muted");
    const progress=h("span",{className:"muted",role:"status"});
    pager.append(previous,pick,total,next,progress);
    measure.append(select,stats,pager,body);
    let number=1, wanted=null, loading=false;
    function move() {
      if(!pick.checkValidity() || !Number.isInteger(pick.valueAsNumber)){
        pick.value=number;
        progress.textContent="Choose a page from 1 to "+pick.max+".";
      }else if(pick.valueAsNumber!==number)draw(pick.valueAsNumber);
    }
    pick.onchange=move;
    pick.onkeydown=e=>{if(e.key==="Enter"){e.preventDefault();move();pick.select()}};
    const current=()=>body.isConnected && ui.openKey===token;
    function draw(n) {
      if(!current())return;
      const file=Number(select.value);
      const chosen=data.files[file];
      if(n<1 || n>chosen.pages)return;
      number=n;
      pick.value=n;
      const focus=document.activeElement;
      previous.disabled=n<=1;
      next.disabled=n>=chosen.pages;
      if((focus===previous && previous.disabled) || (focus===next && next.disabled))pick.focus({preventScroll:true});
      if(pager.offsetTop<page.scrollTop)page.scrollTop=pager.offsetTop;
      progress.textContent="Reading…";
      body.setAttribute("aria-busy","true");
      wanted={key,file,page:n};
      if(!loading)return drain();
    }
    async function drain() {
      loading=true;
      try {
        while(wanted && current()){
          const args=wanted;
          wanted=null;
          let result;
          try {result=await api("parse_page",args)}
          catch(e) {
            if(wanted || !current())continue;
            progress.textContent="";
            body.replaceChildren(div("problem",e.message),btn("Try again",()=>draw(number),"soft"));
            return;
          }
          if(wanted || !current())continue;
          progress.textContent="Page "+result.page;
          const fragment=document.createDocumentFragment();
          fragment.append(heading("Page "+result.page),small(result.tier+" · "+count(result.words,"word")+" · "+Math.round(result.width)+" × "+Math.round(result.height)+" pt"));
          if(result.reasons?.length)fragment.append(small(result.reasons.join(", ")));
          for(const el of result.elements) {
            const line=div("element",span("kicker",el.role),h("p",null,el.text));
            locator(line,el.bbox);
            fragment.append(line);
          }
          body.replaceChildren(fragment);
        }
      } finally {
        loading=false;
        body.removeAttribute("aria-busy");
      }
    }
    function changeFile(){
      const file=Number(select.value);
      const chosen=data.files[file];
      const args={key,file};
      const buttons=actions(btn("Markdown",()=>markdownWindow(null,args),"soft"),browse(chosen.json,"Show JSON"),browse(chosen.markdown,"Show Markdown"));
      stats.replaceChildren(pair("Markdown",chosen.markdown),pair("Layout",chosen.json),small(count(chosen.pages,"page")+" · "+count(chosen.words,"word")+" · "+chosen.ocr_pages+" OCR · "+Math.round(chosen.total_ms)+" ms"),buttons);
      if(chosen.note)stats.prepend(div("problem",chosen.note));
      total.textContent="of "+chosen.pages;
      pick.max=chosen.pages;
      body.replaceChildren();
      return draw(1);
    }
    select.onchange=safe(changeFile);
    await changeFile();
  });
}
