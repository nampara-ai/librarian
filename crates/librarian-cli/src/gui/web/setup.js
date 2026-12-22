"use strict";
const setupDesk=(()=>{
  let S=null,nav=null,escaped=false;
  const RESET=["Setup was reset because the workspace changed","Workspace changed.","Workspace files changed","Choose a workspace first","Setup is available only","Setup changes only the launch"];
  const REFRESH=["Setup changed since this view was shown","The setup was saved, with one record missing","No setup task is running","A different setup task is selected"];
  const REVISED=new Set(["setup_provider","setup_credential","setup_model","setup_limits","setup_processing","setup_image_reading","setup_verify","setup_commit","secure_key"]);
  const KEEP=new Set(["provider","processing","limits"]);
  const ACCESS={ready:"Verified",unverified:"Saved, not verified",key_missing:"Key missing",not_connected:"Not connected",not_needed:"Not needed"};
  const HINT={unverified:"The saved configuration has not passed a connection check.",key_missing:"The saved configuration refers to a key that is not available.",not_connected:"No provider is connected. Local extraction works without one."};
  const KINDS=[["chat","Chat Completions"],["responses","Responses"],["anthropic","Anthropic Messages"]];
  const TASKS={discover:"Model list",verify:"Connection check",engines:"Local engines"};
  const STATUS={running:"Running",stopping:"Stopping",finished:"Finished",stopped:"Stopped",failed:"Failed",discarded:"Result not applied"};
  const running=t=>t?.status==="running"||t?.status==="stopping";
  const caution=text=>div("caution",text);
  const fault=text=>h("div",{className:"setup-error",role:"alert"},text);
  const message=e=>String(e?.message||e);
  const yes=v=>v==null?"Not applicable":v?"Yes":"No";

  dialog.addEventListener("keydown",e=>{
    if(e.key!=="Escape"||e.isComposing||!nav||nav.modal!==ui.modalKey||!dialog.open)return;
    e.preventDefault();e.stopPropagation();
    escaped=true;setTimeout(()=>{escaped=false});
    if(!ui.busy)safe(nav.back)();
  },true);
  dialog.addEventListener("cancel",e=>{
    if(!nav||nav.modal!==ui.modalKey)return;
    e.preventDefault();e.stopImmediatePropagation();
    if(!escaped&&!ui.busy)safe(nav.back)();
  },true);

  function live(){
    if(S&&(S.gen!==ui.generation||S.workspace!==ui.library?.workspace)){clearTimeout(S.timer);S=null}
    return S;
  }
  function drop(s){if(s&&S===s){clearTimeout(s.timer);S=null}}
  function unsaved(s=live()){return channel.pendingSetup!=null||!!s&&(s.draft.changed||s.draft.credential.source==="held"||running(s.draft.task))}
  function onScreen(s){return s===S&&dialog.open&&s.modal===ui.modalKey}

  function sheet(title,back,view){
    const d=sheetDialog(title);
    if(!d)return null;
    nav={modal:ui.modalKey,back};
    const s=live();
    if(s){s.modal=ui.modalKey;s.view=view;s.d=d;s.line=null}
    return d;
  }
  function show(view="overview"){
    const s=live();
    if(!s)return settingsDialog();
    const focus=s.view===view&&onScreen(s)?document.activeElement?.dataset?.focus:view==="overview"?s.view:null;
    const [title,draw]=VIEWS[view];
    const d=sheet(title,view==="overview"?()=>{dismiss();return settingsDialog()}:()=>show("overview"),view);
    if(!d)return;
    s.line=h("div",{className:"setup-task",role:"status"});
    draw(d,s);
    if(!s.line.isConnected)d.body.prepend(s.line);
    paint(s);
    const target=(focus&&d.body.querySelector('[data-focus="'+focus+'"]:not(:disabled)'))||d.body.querySelector("[data-focus]:not(:disabled)")||d.foot.querySelector("button.primary:not(:disabled)")||d.foot.querySelector("button:not(:disabled)");
    target?.focus();
    watch(s);
  }
  function redraw(s,force=false){
    if(!onScreen(s)||ui.busy)return;
    if(VIEWS[s.view]&&(force||!KEEP.has(s.view)))return show(s.view);
    paint(s);
    watch(s);
  }
  function ended(text){
    const d=sheet("Settings",()=>{dismiss();return settingsDialog()});
    if(!d)return;
    d.body.append(fault(text));
    d.foot.append(btn("Close",dismiss,"plain"),btn("Library settings",settingsDialog,"primary"));
  }

  function paint(s){
    const box=s.line,t=s.draft.task;
    if(!box)return;
    const where={verify:"check",discover:"models",engines:"engines"};
    if(!t||(!running(t)&&where[t.kind]!==s.view&&!(s.view==="overview"&&t.status==="failed"))){
      box.hidden=true;box.replaceChildren();return;
    }
    box.hidden=false;
    box.className="setup-task "+t.status;
    const stop=running(t)&&btn(t.status==="stopping"?"Stopping…":"Stop",()=>halt(s,t),"soft");
    if(stop&&t.status==="stopping")stop.disabled=true;
    box.replaceChildren(div("copy",h("b",null,(TASKS[t.kind]||t.kind)+" · "+(STATUS[t.status]||t.status)),
      t.message&&small(t.message),t.error&&span("detail",t.error),
      t.status==="discarded"&&small("The provider, server, protocol or key changed while it ran."),
      t.kind==="verify"&&running(t)&&small("Stopping ends the worker. A request already sent may still be billed.")));
    if(stop)box.append(stop);
  }
  function watch(s){
    clearTimeout(s.timer);
    const t=s.draft.task;
    if(!running(t)||live()!==s)return;
    s.timer=setTimeout(()=>{
      if(live()!==s||!onScreen(s))return;
      if(ui.busy||s.pending)return watch(s);
      s.pending=poll(s,t.task).catch(report).finally(()=>{s.pending=null});
    },1000);
  }
  async function poll(s,id){
    let reply;
    try{reply=await api("setup_task",{task:id})}
    catch(e){
      if(e===moved||live()!==s)return;
      if(RESET.some(p=>message(e).startsWith(p))){drop(s);if(dialog.open&&s.modal===ui.modalKey&&!ui.busy)ended(message(e));return}
      try{s.draft=await api("setup_state")}catch(f){if(f!==moved&&onScreen(s))report(f);return}
      if(live()===s)redraw(s);
      return;
    }
    if(live()!==s)return;
    s.draft={...reply.draft,task:reply.task};
    if(running(reply.task)){if(onScreen(s))paint(s);watch(s)}
    else redraw(s);
  }

  function change(s,d,action,params,after){
    return d.run(async()=>{
      if(s.pending)await s.pending;
      if(live()!==s)throw Error("Settings closed because the library changed. Open Library settings again.");
      clearTimeout(s.timer);
      let reply;
      try{reply=await api(action,REVISED.has(action)?{revision:s.draft.revision,...params}:params)}
      catch(e){return recover(s,e)}
      if(live()!==s)return;
      s.notices=null;
      return ()=>after(reply);
    });
  }
  async function recover(s,e){
    if(e===moved)throw e;
    const text=message(e);
    if(RESET.some(p=>text.startsWith(p))){drop(s);return ()=>ended(text)}
    if(REFRESH.some(p=>text.startsWith(p))){
      try{s.draft=await api("setup_state")}catch(f){if(f===moved)throw f;watch(s);throw e}
      return ()=>{redraw(s,true);report(e)};
    }
    watch(s);
    throw e;
  }
  function launch(s,d,action,params={}){
    return change(s,d,action,params,r=>{s.draft={...r.draft,task:r.task};show(s.view)});
  }
  function halt(s,t){
    return change(s,s.d,"setup_task",{task:t.task,stop:true},r=>{s.draft={...r.draft,task:r.task};redraw(s)});
  }

  function keyText(x){
    const c=x.credential;
    return {held:"New key, not stored yet",saved:"Saved in the system credential store",session:"Session only",
      session_missing:"Session key not held. Enter it again.",environment:"From "+(c.environment_variable||"an environment variable"),
      none:x.provider.local?"No key supplied":"None"}[c.source]||c.source;
  }
  function keyLong(x){
    const c=x.credential;
    return {held:"A key entered in this setup. It is held in memory and is not stored until you save.",
      saved:"The key of the saved settings, in the system credential store.",
      session:"A session-only key. Librarian holds it until it quits.",
      session_missing:"The saved settings use a session-only key that Librarian no longer holds. Enter it again. A new connection check is then required.",
      environment:"The saved settings read the key from "+(c.environment_variable||"an environment variable")+". The variable is set.",
      none:x.provider.local?"No key. This server runs on this computer.":"No key. The provider is not connected."}[c.source]||c.source;
  }
  function modelText(x){return x.model?x.model+(x.vision_model&&x.vision_model!==x.model?" · vision "+x.vision_model:""):"Not chosen"}
  function limitText(x){
    const l=x.limits;
    return count(l.max_requests,"request")+" · "+Number(l.max_generated_tokens).toLocaleString()+" tokens · "+(l.max_cost==null?"no dollar ceiling":dollars(l.max_cost));
  }
  function checkText(x){
    const c=x.check;
    if(c.covered)return "Covered"+(c.verified_at?" · "+stamp(c.verified_at):"")+(c.image===false?" · text only":"");
    return c.required?"Required before saving":"Not required";
  }
  function modelName(m){return (m.name&&m.name!==m.id?m.name+" ("+m.id+")":m.id)+(m.recommended?" · recommended":"")}
  function facts(m){
    if(!m)return "";
    const price=m.input_price==null&&m.output_price==null?"Price not reported":dollars(m.input_price)+" in / "+dollars(m.output_price)+" out per million tokens";
    return [m.vision===true?"Accepts images":m.vision===false?"Text only":"Image input not reported",
      m.context!=null&&count(m.context,"token")+" context",m.max_output!=null&&Number(m.max_output).toLocaleString()+" output tokens",price].filter(Boolean).join(" · ");
  }
  function recoveryNotes(s){
    const r=s.recovery;
    if(!r)return [];
    return [r.removed_unreferenced_key&&small("An interrupted save was settled. A key it had stored but no configuration used was removed. The earlier settings are in force."),
      r.pending&&caution("An interrupted save is not settled because the system credential store could not be reached. The earlier settings are in force. Open Settings again when the store is available."),
      r.error&&fault(r.error),
      r.terminal_draft&&small("A setup draft from the terminal exists. It is not read or changed here.")].filter(Boolean);
  }

  function overview(d,s){
    const x=s.draft,saved=x.installed;
    d.body.append(pair("Saved settings",[ACCESS[saved.access]||saved.access,saved.provider,saved.model].filter(Boolean).join(" · ")),
      small(x.changed?"Changes to these settings take effect when you save.":"This draft matches the saved settings."),s.line);
    if(s.note)d.body.append(caution(s.note));
    d.body.append(...recoveryNotes(s));
    if(s.notices?.length)d.body.append(h("div",{className:"setup-notes",role:"status"},s.notices.map(n=>small(n))));
    const key=x.credential.source;
    const rows=[
      ["provider","Provider",x.provider.name+(x.provider.local?" · on this computer":"")],
      ["key","API key",keyText(x),!x.provider.local&&(key==="none"||key==="session_missing")],
      ["models","Models",modelText(x),!x.model],
      ["images","Image reading",x.processing.vision?"On":"Off"],
      ["processing","Processing",x.processing.pipeline+" · OCR "+x.processing.ocr],
      ["limits","Limits",limitText(x)],
      ["check","Connection check",checkText(x),x.check.required&&!x.check.covered],
      ["engines","Local engines",x.engines.missing.length?"Missing "+x.engines.missing.join(", "):"Present",x.engines.missing.length>0],
      ["diagnose","Diagnosis","Inspect the saved configuration"]
    ].map(([view,name,value,warn])=>h("button",{type:"button",className:"setup-row"+(warn?" attention":""),"data-focus":view,
      onclick:safe(()=>view==="diagnose"?diagnose(true):show(view))},span("setup-name",name),span("value",value),icon("next",15)));
    const list=div("setup-rows",rows);
    list.onkeydown=e=>{
      if(e.key!=="ArrowDown"&&e.key!=="ArrowUp")return;
      const i=rows.indexOf(document.activeElement);
      if(i<0)return;
      e.preventDefault();
      rows[(i+(e.key==="ArrowDown"?1:rows.length-1))%rows.length].focus();
    };
    d.body.append(list);
    if(!x.save.allowed&&x.save.reason)d.body.append(small(x.save.reason));
    d.body.append(small("Close keeps this draft until you save or discard it, open another library or quit Librarian."));
    const review=btn("Review and save…",()=>show("save"),"primary");
    review.disabled=!x.save.allowed;
    if(unsaved(s)&&!running(x.task))d.foot.append(btn("Discard…",()=>confirmDiscard(s),"plain"));
    d.foot.append(btn("Close",dismiss,"soft"),review);
  }

  function provider(d,s){
    const x=s.draft,cur=x.provider;
    d.body.append(s.line,pair("In this draft",cur.name),pathText(cur.base_url));
    const back=btn("Back",()=>show("overview"),"plain");
    let chosen=cur.id;
    const url=input("https://…",cur.id==="custom"?cur.base_url:"");
    const kind=options(KINDS,cur.id==="custom"?cur.kind:"chat");
    const custom=div("setup-custom",label("Server address",url),label("Protocol",kind));
    custom.hidden=chosen!=="custom";
    const items=s.providers.map(p=>{
      const radio=h("input",{type:"radio",name:"setup-provider",value:p.id,checked:p.id===cur.id,"data-focus":p.id===cur.id?"provider":null});
      radio.onchange=()=>{chosen=p.id;custom.hidden=chosen!=="custom"};
      const lines=[p.id==="custom"?"Enter a server address and protocol":p.local?"Runs on this computer":p.base_url,
        p.recommended&&"Recommended"+(p.recommended_model?" with "+p.recommended_model:""),
        p.vision_score!=null&&"Vision score "+p.vision_score+(p.ranked_model?" for "+p.ranked_model:"")+" · "+s.rank_source+", "+s.rank_date].filter(Boolean);
      return h("label","check",radio,div("copy",h("b",null,p.name),...lines.map(t=>span("detail",t))));
    });
    const apply=()=>{
      const params={provider:chosen};
      if(chosen==="custom"){
        const address=url.value.trim();
        if(!address)throw Error("Enter the server address.");
        if(cur.id==="custom"&&address===cur.base_url&&kind.value===cur.kind)return show("overview");
        params.base_url=address;params.kind=kind.value;
      } else if(chosen===cur.id)return show("overview");
      return change(s,d,"setup_provider",params,r=>{s.draft=r;show(r.provider.local?"models":"key")});
    };
    const list=h("div",{className:"setup-choices",role:"radiogroup","aria-label":"Provider"},items);
    list.onkeydown=e=>{if(e.key==="Enter"){e.preventDefault();safe(apply)()}};
    url.onkeydown=e=>{if(e.key==="Enter"){e.preventDefault();safe(apply)()}};
    d.body.append(list,custom,small("Choosing another provider clears the key, models and dollar ceiling in this draft"+(x.credential.source==="held"?", and drops the key entered in this setup":"")+". Choosing the saved provider again restores its settings."));
    d.foot.append(back,btn("Use this provider",apply,"primary"));
  }

  function key(d,s){
    const x=s.draft,c=x.credential,p=x.provider;
    d.body.append(s.line,pair("Provider",p.name),pair("Key",keyText(x)),small(keyLong(x)));
    if(p.key_url)d.body.append(span("detail","Keys are issued at"),pathText(p.key_url));
    const enter=btn(c.source==="held"?"Enter another key…":"Enter key…",()=>change(s,d,"secure_key",{},r=>{s.draft=r;show("key")}),"primary","settings");
    enter.dataset.focus="enter";
    enter.disabled=running(x.task);
    d.body.append(actions(enter),small("You type the key in a secure macOS sheet. It goes to the Librarian engine and is never shown or kept in this window."));
    if(!c.store_available)d.body.append(caution("No system credential store is available. A key entered here can be used for this session only."));
    const choices={
      saved:["Use the saved key","Returns to the key reference of the saved settings."],
      environment:["Import from "+c.environment_variable,"Copies the value of "+c.environment_variable+" into this setup as a new key. It is stored only if you choose that when saving."],
      none:["Remove the key from this setup","Clears the key reference. No entry is deleted from the system credential store."],
      reconnect:["Reconnect queued jobs on save","After a successful check and save, use the new key for this session and for jobs queued under its existing reference."],
      new_session:["Keep queued jobs separate","Use a new reference. Existing queued jobs keep their previous session reference."]
    };
    if(c.reconnecting)d.body.append(caution("The new key will also reconnect queued jobs when you save."));
    for(const option of c.options){
      const [title,text]=choices[option]||[option,""];
      d.body.append(div("setup-option",btn(title,()=>change(s,d,"setup_credential",{source:option},r=>{s.draft=r;show("key")}),option==="none"?"plain":"soft"),small(text)));
    }
    d.body.append(small("Any change to the key requires a new connection check before saving, unless the saved key is restored."));
    d.foot.append(btn("Back",()=>show("overview"),"plain"));
    if(p.local||c.source!=="none")d.foot.append(btn("Models…",()=>show("models"),"soft"));
  }

  function models(d,s){
    const x=s.draft,list=x.discovery,busy=running(x.task);
    d.body.append(s.line,pair("Text model",x.model||"Not chosen"),pair("Vision model",x.vision_model&&x.vision_model!==x.model?x.vision_model:x.model?"Same as the text model":"Not chosen"));
    d.body.append(small(list.state==="current"?count(list.count,"model")+" listed."+(list.truncated?" The provider returned more than are shown.":""):
      list.state==="stale"?"The list no longer matches the provider or key. List the models again.":"No model list yet."));
    const discover=btn(list.state==="none"?"List models":"List again",()=>launch(s,d,"setup_discover"),list.state==="current"?"soft":"primary","refresh");
    discover.dataset.focus="discover";
    discover.disabled=busy;
    d.body.append(actions(discover),small("Requests the list from "+x.provider.base_url+". Sends the selected credential when required. No document or generation prompt is sent."));
    const back=btn("Back",()=>show("overview"),"plain");
    if(list.state!=="current"||!list.items.length){d.foot.append(back);return}
    const byId=new Map(list.items.map(m=>[m.id,m]));
    const seeing=list.items.filter(m=>m.vision!==false);
    const text=options([["","Choose a model"],...list.items.map(m=>[m.id,modelName(m)])],byId.has(x.model)?x.model:"");
    const vision=options([["","Same as the text model"],...seeing.map(m=>[m.id,modelName(m)])],x.vision_model!==x.model&&seeing.some(m=>m.id===x.vision_model)?x.vision_model:"");
    text.dataset.focus="text";vision.dataset.focus="vision";
    const textFacts=span("detail",facts(byId.get(text.value))),visionFacts=span("detail",facts(byId.get(vision.value)));
    const use=btn("Use these models",()=>{
      if(!text.value)throw Error("Choose a text model.");
      return change(s,d,"setup_model",{model:text.value,vision_model:vision.value||null},r=>{s.draft=r.draft;s.notices=r.notices;show("overview")});
    },"primary");
    use.disabled=!text.value;
    text.onchange=()=>{textFacts.textContent=facts(byId.get(text.value));use.disabled=!text.value};
    vision.onchange=()=>{visionFacts.textContent=facts(byId.get(vision.value))};
    d.body.append(label("Text model",text),textFacts,label("Vision model",vision),visionFacts,
      small("Models with under 16,384 tokens of context or 1,024 output tokens are refused. A changed model requires a new connection check."));
    d.foot.append(back,use);
  }

  function images(d,s){
    const p=s.draft.processing,on=p.vision;
    d.body.append(s.line,pair("Image reading",on?"On":"Off"),pair("Pipeline",p.pipeline),
      small(on?"Page images can go to the vision model. Turning this off selects the fast pipeline and disables provider OCR.":"Only text goes to the provider. Turning this on allows page images to go to a model that accepts them."),
      small("A connection check that sent no image does not cover image reading. Turning it on then requires a new check."));
    const toggle=btn(on?"Turn image reading off":"Turn image reading on",()=>change(s,d,"setup_image_reading",{enabled:!on},r=>{s.draft=r;show("overview")}),"primary");
    toggle.dataset.focus="toggle";
    d.foot.append(btn("Back",()=>show("overview"),"plain"),toggle);
  }

  function integer(value,focus,min=1,max=Number.MAX_SAFE_INTEGER){
    return h("input",{type:"number",min,max,step:1,value,"data-focus":focus});
  }
  function amount(el,name){
    const n=el.valueAsNumber;
    if(!Number.isSafeInteger(n)||!el.validity.valid)throw Error(name+" must be a whole number from "+el.min+" to "+el.max+".");
    return n;
  }
  function processing(d,s){
    const p=s.draft.processing;
    const methods=[["fast","Fast · repair sections"],["editorial","Editorial · review page images"],["archival","Archival · individual blocks"]];
    const pipeline=options(methods,p.pipeline);
    pipeline.dataset.focus="pipeline";
    const local=[["paddle","Built-in OCR"],["tesseract","Tesseract"],["off","Off"]];
    if(p.vision||p.ocr==="vision")local.push(["vision","Vision model"]);
    const ocr=options(local,p.ocr);
    const installed=ui.library.engines.tesseract_languages||[];
    const languages=installed.map(l=>[l,l]);
    if(p.ocr==="tesseract"&&!installed.includes(p.ocr_language)&&p.ocr_language.split("+").every(l=>installed.includes(l)))
      languages.push([p.ocr_language,p.ocr_language]);
    const language=options(languages,languages.some(([l])=>l===p.ocr_language)?p.ocr_language:installed[0]||"");
    const choice=languages.length?label("OCR language",language):caution("No Tesseract languages were found. Choose built-in OCR, or install Tesseract and its language data and reopen this library.");
    const words=integer(p.section_words,"words",200,40000),rounds=integer(p.edit_rounds,"rounds",0,12),pages=integer(p.page_concurrency,"pages",1,16);
    const section=div("setup-custom",label("Target words per section",words),label("Maximum check rounds",rounds));
    const parallel=label("Pages in parallel",pages);
    const hint=small("");
    const apply=btn("Apply",()=>{
      const params={pipeline:pipeline.value,ocr:ocr.value};
      if(ocr.value==="tesseract")params.ocr_language=language.value;
      if(pipeline.value==="editorial")params.page_concurrency=amount(pages,"Pages in parallel");
      if(pipeline.value==="fast"){
        params.section_words=amount(words,"Words per section");
        params.edit_rounds=amount(rounds,"Check rounds");
      }
      return change(s,d,"setup_processing",params,r=>{s.draft=r;show("overview")});
    },"primary");
    function refresh(){
      const needsImages=pipeline.value!=="fast"&&!p.vision;
      section.hidden=pipeline.value!=="fast";
      parallel.hidden=pipeline.value!=="editorial";
      choice.hidden=ocr.value!=="tesseract";
      hint.textContent=needsImages?"Turn on image reading first.":pipeline.value==="fast"?"Repairs sections of extracted text. Zero check rounds skips the later checks.":pipeline.value==="editorial"?"Reviews pages and assembles a continuous edition. The model can receive page images.":"Works block by block for compatibility with older jobs.";
      apply.disabled=needsImages||(ocr.value==="tesseract"&&!language.value);
    }
    pipeline.onchange=ocr.onchange=refresh;
    d.body.append(s.line,label("Cleaning pipeline",pipeline),hint,section,parallel,label("Text recognition",ocr),choice,small("These settings apply to new jobs. Local extraction never sends images to a provider."));
    d.foot.append(btn("Back",()=>show("overview"),"plain"),apply);
    refresh();
  }

  function limits(d,s){
    const l=s.draft.limits;
    const field=integer;
    const requests=field(l.max_requests,"requests"),tokens=field(l.max_generated_tokens,"tokens");
    const cost=l.priced?h("input",{type:"number",min:0,step:"any",value:l.max_cost??"",placeholder:"No dollar ceiling","data-focus":"cost"}):null;
    d.body.append(s.line,label("Requests per job",requests),label("Generated tokens per job",tokens));
    if(cost)d.body.append(label("Cost ceiling per job in USD",cost),small("Leave the cost empty for no dollar ceiling."));
    else d.body.append(small("The chosen models have no published rates, so a dollar ceiling is not available."));
    d.body.append(small("These limits apply to new jobs. Queued jobs keep their own limits. Raise those in Queue under Usage and limits. Changing limits does not require a new connection check."));
    const rpm=integer(l.requests_per_minute,"rpm",1,4294967295),tpm=integer(l.tokens_per_minute,"tpm",1024);
    const concurrency=integer(l.concurrency,"concurrency",1,16),timeout=integer(l.timeout_seconds,"timeout",1,3600);
    d.body.append(heading("Provider limits"),label("Requests per minute",rpm),label("Tokens per minute",tpm),label("Requests in parallel",concurrency),label("Timeout in seconds",timeout));
    const apply=()=>{
      const params={max_requests:amount(requests,"Requests"),max_generated_tokens:amount(tokens,"Generated tokens"),max_cost:null,
        requests_per_minute:amount(rpm,"Requests per minute"),tokens_per_minute:amount(tpm,"Tokens per minute"),
        concurrency:amount(concurrency,"Requests in parallel"),timeout_seconds:amount(timeout,"Timeout")};
      if(cost&&cost.value.trim()){
        const n=cost.valueAsNumber;
        if(!Number.isFinite(n)||n<=0)throw Error("Enter a cost above zero, or leave it empty.");
        params.max_cost=n;
      }
      if(Object.keys(params).every(k=>params[k]===l[k]))return show("overview");
      return change(s,d,"setup_limits",params,r=>{s.draft=r;show("overview")});
    };
    for(const el of [requests,tokens,cost,rpm,tpm,concurrency,timeout].filter(Boolean))el.onkeydown=e=>{if(e.key==="Enter"){e.preventDefault();safe(apply)()}};
    d.foot.append(btn("Back",()=>show("overview"),"plain"),btn("Apply limits",apply,"primary"));
  }

  function check(d,s){
    const x=s.draft,c=x.check,busy=running(x.task);
    d.body.append(s.line,pair("Status",c.covered?"Covered":c.required?"Required before saving":"Not required"));
    if(c.source)d.body.append(pair("Source",c.source==="this_setup"?"Check in this setup":"Saved verification record"));
    if(c.verified_at)d.body.append(pair("Checked",stamp(c.verified_at)));
    if(c.image!=null)d.body.append(pair("Image sent",c.image?"Yes":"No. Covers the fast pipeline with image reading off."));
    if(c.input_tokens!=null)d.body.append(pair("Tokens",Number(c.input_tokens).toLocaleString()+" in / "+Number(c.output_tokens??0).toLocaleString()+" out"));
    if(c.estimated_cost!=null)d.body.append(pair("Estimated cost",dollars(c.estimated_cost)));
    d.body.append(small("Save the draft to keep a successful check. Check again after changing the provider, server, protocol, key or models, or enabling images after a text-only check. If a retest of the saved connection fails, that connection loses verified status immediately."));
    const back=btn("Back",()=>show("overview"),"plain");
    if(!x.connected){
      d.body.append(caution("Choose a model, and a key or a local server, before checking the connection."));
      d.foot.append(back);
      return;
    }
    const agree=flag(c.requests===2?"I accept up to two billed requests, one for each model.":"I accept one billed request to the provider.");
    agree.input.dataset.focus="agree";
    agree.input.disabled=busy;
    const send=btn(c.covered?"Check again":"Send billed check",()=>{
      if(!agree.input.checked)throw Error("Confirm the billed request first.");
      return launch(s,d,"setup_verify",{billed:true,billed_requests:c.requests});
    },"primary");
    send.disabled=true;
    agree.input.onchange=()=>{send.disabled=!agree.input.checked||running(s.draft.task)};
    d.body.append(caution(c.disclosure||"This sends one billed request to the provider."),agree.label);
    d.foot.append(back,send);
  }

  function engines(d,s){
    const e=s.draft.engines,busy=running(s.draft.task);
    d.body.append(s.line,pair("Needed",e.needed.join(", ")||"None"),pair("Missing",e.missing.join(", ")||"None"));
    const back=btn("Back",()=>show("overview"),"plain");
    if(e.bundled){
      d.body.append(small("This preview uses the PDF and OCR engines inside the app. Reinstall the complete preview to replace a missing or damaged engine."));
      if(e.missing.length){d.foot.append(back);return}
    }
    if(!e.missing.length){
      d.body.append(small("The engine manifests are present. Verify checks the files and tries to load them without downloading anything."));
      const verify=btn("Verify engines",()=>launch(s,d,"setup_verify_engines"),"primary");
      verify.disabled=busy;
      verify.dataset.focus="verify";
      d.foot.append(back,verify);
      return;
    }
    d.body.append(small("Downloads pinned engine files into this library and checks them against recorded checksums. Engines stay installed if you discard this setup."));
    const install=btn("Install engines",()=>launch(s,d,"setup_engines"),"primary");
    install.dataset.focus="install";
    install.disabled=busy;
    d.foot.append(back,install);
  }

  function save(d,s){
    const x=s.draft;
    d.body.append(s.line,pair("Provider",x.provider.name),pair("Server",x.provider.base_url),pair("Key",keyText(x)),
      pair("Text model",x.model||"Not chosen"),pair("Vision model",x.vision_model&&x.vision_model!==x.model?x.vision_model:"Same as the text model"),
      pair("Image reading",x.processing.vision?"On":"Off"),pair("Processing",x.processing.pipeline+" · OCR "+x.processing.ocr),pair("Limits",limitText(x)),pair("Connection check",checkText(x)));
    if(x.credential.reconnecting){
      s.store=false;
      d.body.append(caution("Saving reconnects the queued jobs for this session. The key will stay in memory only."));
    }else if(x.save.holding_new_key){
      const store=x.credential.store_available;
      if(s.store==null||!store)s.store=store;
      const keep=h("input",{type:"radio",name:"setup-store",checked:s.store,disabled:!store,"data-focus":store?"store":null,onchange:()=>{s.store=true}});
      const session=h("input",{type:"radio",name:"setup-store",checked:!s.store,"data-focus":store?null:"store",onchange:()=>{s.store=false}});
      d.body.append(heading("New key"),h("div",{className:"setup-choices",role:"radiogroup","aria-label":"Where to keep the new key"},
        h("label","check",keep,div("copy",h("b",null,"Store in the system credential store"),span("detail",store?"Jobs and later sessions can use it.":"No system credential store is available."))),
        h("label","check",session,div("copy",h("b",null,"Use for this session only"),span("detail","Held in memory until Librarian quits. Queued jobs need it entered again after a restart.")))));
    }
    d.body.append(small("Saving writes the key when chosen, the configuration and the verification record in one journaled step. If it is interrupted, the earlier settings stay in force. Queued jobs keep their settings. This does not change which library is active."));
    if(!x.save.allowed)d.body.append(caution(x.save.reason||"This setup cannot be saved yet."));
    const commit=btn("Save settings",()=>change(s,d,"setup_commit",{store_key:!!(s.draft.save.holding_new_key&&s.store)},r=>{
      drop(s);
      if(!r.state?.workspace||r.state.workspace!==ui.library?.workspace){dismiss();return display(r.state)}
      ui.library=r.state;
      toast(r.stored_key?"Settings saved. The key is in the system credential store.":"Settings saved.");
      return settingsDialog();
    }),"primary");
    commit.disabled=!x.save.allowed||running(x.task);
    d.foot.append(btn("Back",()=>show("overview"),"plain"),commit);
  }

  const VIEWS={overview:["Settings",overview],provider:["Provider",provider],key:["API key",key],models:["Models",models],
    images:["Image reading",images],processing:["Processing",processing],limits:["Limits",limits],check:["Connection check",check],engines:["Local engines",engines],save:["Review and save",save]};

  function confirmDiscard(s){
    const d=sheet("Discard unsaved settings?",()=>show("overview"),"confirm");
    if(!d)return;
    d.body.append(small("The draft and any new key will be discarded. Saved settings and installed engines stay in place. If a check of the saved connection failed, discarding cannot restore its verified status."));
    const keep=btn("Keep editing",()=>show("overview"),"plain");
    d.foot.append(keep,btn("Discard",()=>d.run(async()=>{
      if(s.pending)await s.pending;
      clearTimeout(s.timer);
      await api("setup_discard");
      drop(s);
      return ()=>{toast("Unsaved settings discarded.");return settingsDialog()};
    }),"danger"));
    keep.focus();
  }
  function leave(){
    const revision=channel.pendingSetup;
    const stay=()=>live()?show("overview"):settingsDialog();
    const d=sheet("Open another library?",stay,"confirm");
    if(!d)return;
    d.body.append(small("This library has unsaved settings. They are dropped when another library opens. The saved settings stay in force."));
    const keep=btn("Keep editing",stay,"plain");
    d.foot.append(keep,btn("Open another library…",()=>libraryChooser(false,revision),"soft","folder"));
    keep.focus();
  }

  function findings(g){
    const v=g.verification||{},e=g.engines||{},p=g.provider||{};
    const notes=[g.config_error&&fault(g.config_error),
      g.pending_activation&&caution("An interrupted save is pending. Opening Change settings settles it."),
      e.missing?.length&&caution("Missing engines: "+e.missing.join(", ")+". Install them in Change settings under Local engines."),
      HINT[g.access]&&caution(HINT[g.access]),
      g.store_available===false&&caution("No system credential store is available. Keys can be used for one session only."),
      v.verified_at&&v.covers_installed===false&&caution("The recorded check does not cover the saved configuration. Run a connection check.")].filter(Boolean);
    return [...(notes.length?notes:[small("No problems found in the saved configuration.")]),
      heading("Configuration"),pair("Platform",g.platform),pair("Library",g.root),pair("Configuration file",g.config),
      pair("Active profile",yes(g.active_profile)),pair("Access",ACCESS[g.access]||g.access),
      heading("Provider"),pair("Provider",p.id),pair("Protocol",p.kind),pair("Server",p.origin),pair("Text model",p.model),pair("Vision model",p.vision_model),
      heading("Key"),pair("Storage",g.credential_storage),pair("Session key held",yes(g.session_key_present)),
      pair("Environment variable",g.environment_variable?g.environment_variable+(g.environment_present?" · set":" · not set"):"None"),
      pair("Credential store",g.store_available?"Available":"Unavailable"),
      heading("Verification"),pair("Checked",v.verified_at?stamp(v.verified_at):"Never"),pair("Image sent",yes(v.image)),pair("Covers saved settings",yes(v.covers_installed)),
      heading("Engines"),pair("Needed",e.needed?.join(", ")||"None"),pair("Missing",e.missing?.join(", ")||"None"),
      pair("Tesseract languages",g.tesseract_languages?.join(", ")||"None detected"),
      heading("Activity"),pair("Interrupted save",yes(g.pending_activation)),pair("Terminal draft",g.terminal_draft?"Present, not used here":"None"),
      pair("Worker running",yes(g.worker_running))];
  }
  function diagnose(fromSetup=false){
    const back=fromSetup&&live()?()=>show("overview"):()=>settingsDialog();
    const d=sheet("Diagnosis",back,"diagnose");
    if(!d)return;
    const out=h("div",{className:"setup-notes",role:"status"},small("Reading…"));
    d.body.append(small("Reads the saved configuration and the files of this library. Sends no network request and reads no stored key. Engine files are checked for presence, not loaded."),out);
    const run=()=>d.run(async()=>{
      const g=await api("setup_diagnose");
      return ()=>out.replaceChildren(...findings(g));
    });
    const again=btn("Run again",run,"soft","refresh");
    d.foot.append(btn("Back",back,"plain"),again);
    return run();
  }

  function open(d){
    return d.run(async()=>{
      let s=live(),note=null;
      if(s){
        try{s.draft=await api("setup_state")}
        catch(e){if(e===moved)throw e;drop(s);s=null;note="The earlier unsaved setup ended. "+message(e)}
      }
      if(!s){
        const o=await api("setup_open");
        const fresh={gen:ui.generation,workspace:ui.library.workspace,draft:o.draft,providers:o.providers,rank_date:o.rank_date,rank_source:o.rank_source,recovery:o.recovery,store:null,notices:null,timer:0,pending:null};
        S=s=fresh;
      }
      s.note=note;
      return ()=>show("overview");
    });
  }

  return Object.freeze({open,diagnose:()=>diagnose(false),leave,unsaved:()=>unsaved()});
})();
