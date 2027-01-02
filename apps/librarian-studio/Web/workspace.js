(function () {
  'use strict';
  const {$,tag,button,icon,call,active,human,quantity,notice,error,menu,dialog,confirm,pairs}=studioUI;
  const qa = selector => Array.from(document.querySelectorAll(selector));
  const labels={pages:'Pages',sections:'Sections',blocks:'Page blocks',find:'Find text',issues:'Source findings',review:'Review changes'};
  const writes=new Set(['edit','accept','mark','inspection','undo','redo']);
  const pin = ()=>({project:project?.ticket || null,revision:summary?.version?.revision || null});
  const abort = ()=>new DOMException('View changed','AbortError');
  let project=null, summary=null, page=null, selected=null, cell=null, findings=[], plan=null;
  let tab='pages', folded=false, details=true, appearance='edit', track=true, transcript=false;
  let approximate=false, changing=false, saving=false, blocked=false, jobsBusy=false, composing=false, booted=false;
  let generation=0, navTicket=0, paneTicket=0, textTicket=0, checked=0;
  let lastPage=1, history=[], selecting=false;
  let pageTranscript=false, reading=null;
  const comparing=()=>appearance==='compare';
  const paperMode=()=>comparing()?'source':appearance;

  async function send(request) {
    const id=project?.ticket;
    if (!id) throw new Error('Open a project first.');
    const result=await call('session',{project:id,request});
    if (project?.ticket!==id) throw abort();
    if (!result?.ok) {
      const fault=result?.error || {};
      throw Object.assign(new Error(fault.message || 'Could not read the project.'),fault);
    }
    return result.result;
  }
  async function at(action,version=summary.version.revision) {
    const token=generation;
    const value=await send({op:'at',revision:version,action});
    if (generation!==token || summary.version.revision!==version) throw abort();
    const stamp=value.version?.revision || value.revision;
    if (!writes.has(action.op) && stamp!==version) throw new Error('The result is for a different revision. Refresh the project.');
    return value;
  }
  // A full-page frame shows only the source PDF. Edits, undo and redo leave it valid.
  // Block previews follow the revision, so they go through at() and stay uncached.
  const frames=studioUI.frames(async (page,width)=>{
    const source=summary.source.blake3;
    const value=await send({op:'at',revision:summary.version.revision,action:{op:'preview',page,width}});
    if (value.version?.source_blake3!==source) throw new Error('The preview is for a different source. Reopen the project.');
    return value;
  });
  const frame=(n,w)=>frames.fetch(project.ticket,n,w);
  const preview=(block,width)=>at({op:'preview',page:page.page.page,block,width});
  async function restoreCell(target,block,anchor,eligible) {
    if (paper.editingCrop()) return notice('Finish or cancel the PDF rectangle before restoring the cell.',true);
    const {row,col,text:before}=anchor, id=block.id, n=target.page.page;
    const stamp=pin(), ticket=navTicket, snapshot=summary, sheet=plan, attached=!!project?.attached;
    const count=review.pendingCount(), source=target.version.source_blake3;
    const current=()=>sameTarget(stamp) && summary===snapshot && plan===sheet && navTicket===ticket &&
      attached===!!project?.attached && !busy() && !selecting && !blocked && details && !comparing() &&
      page===target && selected===block && cell?.row===row && cell?.col===col && anchor.text===before &&
      !inspector.dirty() && !paper.editingCrop() && target.version.revision===stamp.revision && source &&
      source===summary.source.blake3 && source===summary.version.source_blake3 &&
      review.pendingCount()===count && eligible();
    if (!current()) return notice('Select the edited reference again before restoring.',true);
    let evidence;
    try {
      evidence=await at({op:'reference_preview',page:n,block:id,row,col},stamp.revision);
    } catch {
      if (current()) notice('Cannot verify the original cell. Refresh the project or inspect the PDF.',true);
      return false;
    }
    if (!current() || evidence?.version?.source_blake3!==source || evidence.version.revision!==stamp.revision ||
        evidence.page!==n || evidence.block!==id || evidence.row!==row || evidence.col!==col ||
        typeof evidence.original?.text!=='string' || !Array.isArray(evidence.original.spans)) {
      return notice('Select the edited reference again before restoring.',true);
    }
    let detail;
    if (!snapshot.sensitive_pages?.includes(n)) {
      try { detail=await paper.referenceDetail(target,block,anchor); }
      catch { /* Keep the two text readings available when the PDF cannot be drawn. */ }
    }
    if (!current()) return notice('The selection or review changed. Check the cell and try again.',true);
    const sample=tag('div','reference-sample');
    if (detail) sample.append(tag('span','reference-label','Source PDF'),detail);
    else sample.append(tag('span','reference-label','PDF detail unavailable. Check the original page before restoring.'));
    for (const [name,field] of [['Current',anchor],['First extraction',evidence.original]]) {
      const runs=window.studioScripts.runs(field);
      if (!runs && field.spans?.some(s=>s.superscript || s.subscript)) {
        return notice('Cannot confirm the reference positions. Inspect the cell on the PDF.',true);
      }
      const line=tag('bdi');
      line.dir='auto';
      if (!field.text) line.append(tag('em','','Empty cell'));
      else for (const r of runs || [{text:field.text}]) {
        if (!r.tag) line.append(document.createTextNode(r.text));
        else {
          const part=tag(r.tag,'',r.text);
          part.setAttribute('aria-label',(r.tag==='sup'?'Raised ':'Lowered ')+r.text);
          line.append(part);
        }
      }
      sample.append(tag('span','',name),line);
    }
    const effects=['Restoring replaces all text and formatting in this cell with the first extraction.',
      'Edits elsewhere stay in place. You can undo this change.'];
    if (snapshot.version.can_redo) effects.push('This replaces the redo history.');
    if (count) effects.push('This also clears '+quantity(count,'checked change')+'.');
    if (attached) effects.push('The review edition will detach.');
    const confirmed=await dialog(`Compare row ${row+1}, column ${col+1} on page ${n}`,effects.join(' '),
      [['Cancel',false],['Restore cell',true,'danger']],sample);
    if (confirmed!==true) return false;
    if (!current()) return notice('The selection or review changed. Check the cell and try again.',true);
    return edit([{op:'restore_cell',id,row,col,before}],id,count);
  }
  async function traceCell(target,block,{row,col}) {
    const {revision,source_blake3:source}=target.version;
    // A selection can change on the same page without changing the revision.
    const current=()=>page===target && selected===block && cell?.row===row && cell?.col===col &&
      !blocked && !busy() && !selecting && !inspector.dirty() && details && !comparing();
    if (!current()) throw abort();
    if (!revision || revision!==summary.version.revision || !source ||
        source!==summary.source.blake3 || source!==summary.version.source_blake3) throw new Error();
    const result=await at({op:'trace_cell',page:target.page.page,block:block.id,row,col},revision);
    if (!current()) throw abort();
    if (result.version?.revision!==revision || result.version.source_blake3!==source) throw new Error();
    return result.trace;
  }
  const info=()=>({summary,pendingOcrCount:summary?.pending_ocr_pages?.length,checkedCount:plan?review.checkedCount():0,
    hasProject:!!project,attached:!!project?.attached,page:page?.page.page});
  function id() {
    return 'user-'+Array.from(crypto.getRandomValues(new Uint32Array(3)),n=>n.toString(16).padStart(8,'0')).join('');
  }

  function sameTarget(pins) {
    return pins.project===project?.ticket && pins.revision===summary?.version.revision;
  }
  const drafts=window.studioDrafts({
    pin,stale:()=>blocked,
    ready:rev=>!blocked && summary?.version.revision===rev,
    open:async item=>{
      if (blocked) {
        await refresh();
        if (blocked) return false;
      }
      return change(()=>openProject(item,false,{detach:true}));
    },
    restore:async(draft,revision)=>{
      if (blocked || revision!==summary?.version.revision || busy()) return false;
      const n=draft.page;
      if (!await go({page:n,id:draft.kind==='block'?draft.id:null,cell:draft.cell,reload:true})) return false;
      if (revision!==summary.version.revision) {
        notice('The revision changed. The original draft is still available.',true);
        return false;
      }
      mode('edit');
      if (draft.kind==='insert') return await compose(draft);
      toggleInspector(true);
      const ok=inspector.restore(draft);
      if (!ok) notice('Unable to match all fields. Use Recover drafts to copy them.',true);
      return ok;
    },
    commit:(action,pins)=>{
      if (!sameTarget(pins)) throw new Error('The project changed while editing.');
      return edit([action],action.id);
    }
  });

  async function stage() {
    if (busy() || blocked) return null;
    const target=pin();
    jobsBusy=true; paint();
    try {
      const asset=await setup.stage();
      if (!sameTarget(target)) throw new Error('The project changed while adding an image.');
      return asset;
    } finally { jobsBusy=false; paint(); }
  }

  async function compose(draft) {
    if (busy() || blocked || inspector.dirty()) return false;
    composing=true; paint();
    try { return await drafts.add(draft); }
    finally { composing=false; paint(); }
  }

  async function drawImage(anchor) {
    if (!page || selecting || appearance!=='edit') return;
    const pins=pin(), target=page, n=page.page.page, ticket=navTicket;
    const current=()=>!busy() && !blocked && !selecting && appearance==='edit' &&
      sameTarget(pins) && navTicket===ticket && page===target && page.page.page===n &&
      page.version.revision===pins.revision;
    if (!await permit()) return;
    if (!current()) return notice('The page changed. Start Draw image from PDF again.',true);
    paper.cancel();
    paper.crop(async (bbox,activeCrop)=>{
      if (!current() || !activeCrop() || !await permit() || !current() || !activeCrop()) return;
      const warning=summary.version.can_redo?' This replaces the redo history.':'';
      if (!await confirm(`Add a new image on page ${n}?`,
        'The PDF rectangle becomes a new picture at the same position. Existing blocks stay unchanged.'+warning,
        'Add image')) return;
      if (!current() || !activeCrop() || inspector.dirty()) return;
      const name=id();
      if (target.blocks.some(b=>b.id===name)) return notice('Image ID already in use. Try again.',true);
      return edit([{op:'insert_crop',id:name,page:n,bbox,alt:''}],name);
    },anchor);
  }

  async function applyCrop(changes,id) {
    if (busy() || blocked || selected?.id!==id) return;
    const pins=pin();
    if (!await permit() || !sameTarget(pins) || selected?.id!==id) {
      paper.cancel();
      return notice('Start a new crop after finishing the current edit.',true);
    }
    return edit(changes,id);
  }

  const setup=window.studioRuns({open:openProject,openPage,info,pins:pin,plan:()=>sheet(false)});
  const inspector=window.studioInspector($('inspector'),{
    edit,stage,
    select:(id,cell)=>go({page:page.page.page,id,cell}),crop:()=>{mode('edit'); paper.crop();},
    evidence:id=>{
      const block=page.blocks.find(b=>b.id===id);
      if (block) { review.leaveLocation(); mode('source'); paper.select(block,cell,{words:block.words}); }
    },
    error,confirm,newId:id,preview,traceCell,restoreCell,
    traceLinks:(block,target,related)=>paper.traceLinks(block,target,related),
    changed:(dirty,draft)=>{
      if (!project) return;
      drafts.changed(dirty,draft).catch(error);
      status();
    }
  });
  const paper=window.studioPaper($('surface'),{
    frame,preview,confirm,comparing,edit:applyCrop,select:(id,cell)=>go({page:page.page.page,id,cell}),
    focus:()=>{toggleInspector(true);inspector.focus();},
    approximate:value=>{approximate=value;status();},
    place,insert,
    zoom:(percent,mode)=>{ $('zoom').textContent=percent+'%'; active(cmd('fit'),mode==='fit'); active(cmd('width'),mode==='width'); },
    tool:value=>{ active(cmd('cursor'),value==='cursor'); active(cmd('hand'),value==='hand'); }
  });
  const navigator=window.studioNavigator({
    go,thumb:async n=>studioUI.imageURI(await frame(n,122)),
    sections:async options=>{
      const target=pin();
      const data=await at({op:'sections',...options},target.revision);
      return {...data,target};
    },
    search:async action=>{
      const target=pin();
      const {results}=await at(action,target.revision);
      return {...results,target};
    }
  });
  const review=window.studioReview($('reviewPane'),{
    locate:async q=>{
      if (!plan || !await go({page:q.page,id:q.block,markers:q,reviewing:plan})) return false;
      return paper.located(q);
    },
    refreshReview:refresh,
    comparePrint:async (sheet,question,attach,confirm_only=false)=>{
      const present=()=>!busy() && !selecting && !blocked && !folded && tab==='review' &&
        sheet===plan && !!project?.attached===attach && summary?.source.blake3===sheet.source_blake3;
      if (!present()) throw abort();
      const result=await at({op:'compare_print',question,attach,confirm_only,plan_id:sheet.plan_id,
        mark_revision:sheet.mark_revision},sheet.revision);
      if (!present()) throw abort();
      return result;
    },
    heldReaders:setup.heldReaders,
    paddleAssets:setup.paddleAssets,
    checkHeld:async (sheet,reader,scope)=>{
      if (busy() || selecting || blocked || !project?.attached || sheet!==plan) return null;
      const before=pin();
      jobsBusy=true; paint();
      try {
        const evidence=await setup.checkHeld(sheet,reader,scope);
        if (blocked || !sameTarget(before) || sheet!==plan) throw new Error('Refresh the review before using these results.');
        return evidence;
      } finally { jobsBusy=false; paint(); }
    },
    selectionChanged:value=>{
      if (project) call('reviewSelection',{...pin(),value}).catch(error);
    },
    release:paper.release,
    showing:(q,sheet)=>sheet===plan && paperMode()==='source' && !!page &&
      sheet.revision===summary.version.revision && page.version.revision===sheet.revision &&
      paper.shows(q,page,selected),
    decide,confirm,error
  });
  function cmd(id) {return document.querySelector('[data-cmd="'+id+'"]');}
  function busy() {return composing||changing||saving||jobsBusy||!!setup.active();}
  const embedded=tag('button','','');
  embedded.id='embeddedOcr';
  embedded.type='button';
  embedded.hidden=true;
  embedded.setAttribute('aria-haspopup','dialog');
  $('context').before(embedded);
  const ocrAdvice='Publication checks visible contrast but cannot verify wording. Compare the text with Source. If you suspect stale OCR, Scan from pixels… imports the original PDF as a new project and reads visible pixels independently.';
  embedded.onclick=()=>dialog('Invisible PDF OCR',embedded.title,[['Done',true,'primary']]);
  let lastEmbeddedPages, lastEmbeddedPage;
  function embeddedStatus() {
    const pages=summary?.embedded_pages, current=page?.page.page;
    if (pages===lastEmbeddedPages && current===lastEmbeddedPage) return;
    lastEmbeddedPages=pages;
    lastEmbeddedPage=current;
    embedded.hidden=!Array.isArray(pages) || !pages.length;
    if (embedded.hidden) return;
    const here=pages.includes(current), count=quantity(pages.length,'page');
    embedded.textContent='Embedded OCR · '+(here?'this page':count);
    embedded.title='The reading depends on invisible PDF OCR on '+count+(here?', including this one':'')+'. Treat raw text, searches, proofs and previews as private. '+ocrAdvice;
  }
  function status() {
    if (!booted) return;
    embeddedStatus();
    const dirty=inspector.dirty();
    cmd('refresh').hidden=!blocked || !summary;
    cmd('recover').hidden=blocked || !drafts.count();
    cmd('refresh').disabled=cmd('recover').disabled=busy();
    $('statusText').classList.toggle('warning',blocked||dirty);
    $('statusText').textContent=blocked?'Check the last save':saving?'Saving…':
      dirty?'Unsaved changes · ⌘S to save':summary?
      (summary.damaged_images?.length?quantity(summary.damaged_images.length,'damaged image'):
      summary.sensitive_pages?.length?quantity(summary.sensitive_pages.length,'page')+' flagged for publication':
      summary.version.sequence?'Changes saved locally':'No saved edits'):'Ready';
    if (!summary) { $('context').textContent='Original PDFs stay unchanged'; return; }
    const c=page?.page;
    const stats=c ? [human(c.kind), quantity(page.blocks.length,'block'), c.excluded?quantity(c.excluded,'excluded word'):null] : [];
    const gap=setup.ocrGap();
    if (summary.pixels_only===true) stats.unshift('Scan OCR');
    if (summary.reading_hold) stats.unshift('Reading on hold');
    else if (gap) stats.push(gap);
    if (approximate && appearance==='edit') stats.push('Approximate layout');
    if (project.attached) stats.push('Review edition attached');
    $('context').textContent=stats.filter(Boolean).join('  ·  ');
    $('rev').textContent='r'+summary.version.sequence;
    $('rev').title='Project revision '+summary.version.revision;
  }
  let lastReview=null;
  function historyTarget(name) {
    const {op,page:n,row,col,count}=summary.history?.[name] || {};
    const labels={
      text:'text edit', cell:'table cell edit', restore_cell:'cell restoration', alt:'image description', place:'block placement',
      replace_image:'image replacement', crop:'image crop', structure:'block formatting',
      reorder:'reading order', remove:'block removal', split:'paragraph split', join:'paragraph join',
      insert_image:'inserted image', insert_crop:'inserted PDF crop', insert_text:'inserted text'
    };
    const kind=Object.hasOwn(labels,op)?labels[op]:'';
    const located=Number.isSafeInteger(n) && n>0 && n<=summary.pages.length;
    const index=v=>Number.isSafeInteger(v) && v>=0;
    let text=(kind||'edit')+(located?` on page ${n}`:' (page unknown)');
    if (index(row)) text+=`, row ${row+1}`;
    if (index(col)) text+=`, column ${col+1}`;
    if (count>1 && Number.isSafeInteger(count)) text=`${count} changes, starting with ${text}`;
    const guard=!kind || !located || n!==page?.page.page || count!==1 ||
      ((op==='cell' || op==='restore_cell') && (!index(row) || !index(col)));
    return {verb:name==='undo'?'Undo':'Redo',text,guard};
  }
  function paint() {
    scheduleOffer();
    const open=!!summary, frozen=busy();
    $('start').hidden=open; $('desk').hidden=!open;
    $('crumb').hidden=$('publish').hidden=!open;
    // A reread copy and its parent share a PDF name and may both be at r0.
    const folder=open ? project.name : '';
    const source=open ? summary.source.name : '';
    $('name').textContent=folder;
    $('sourceName').textContent=source;
    $('identity').title=open?'Project · '+folder+'\nSource · '+source:'';
    for(const id of ['open','project','importTo','openMenu','reread','clean','export','models','more','result']) {
      qa('[data-cmd="'+id+'"]').forEach(el=>el.disabled=frozen || (blocked&&['clean','reread','export'].includes(id)));
    }
    const inspecting=details && !comparing();
    inspector.busy(frozen||blocked,inspecting);
    review.busy(frozen||blocked,blocked);
    paper.busy(frozen||blocked);
    status();
    if (!open) return;
    cmd('prev').disabled=changing||!page||page.page.page===1;
    cmd('next').disabled=changing||!page||page.page.page===summary.pages.length;
    for (const name of ['undo','redo']) {
      const control=cmd(name), available=summary.version['can_'+name];
      const {verb,text}=historyTarget(name);
      const label=available?`${verb} ${text}`:`${verb} unavailable`;
      control.disabled=frozen||blocked||!available;
      control.title=label+(name==='undo'?' (⌥⌘Z)':' (⇧⌥⌘Z)');
      control.setAttribute('aria-label',label);
    }
    for (const id of ['addImage','addText','drawImage']) cmd(id).disabled=frozen||blocked||!page;
    $('page').value=String(page?.page.page || lastPage);
    $('total').textContent='/ '+summary.pages.length;
    $('page').disabled=changing;
    $('inspector').setAttribute('aria-hidden',String(!inspecting));
    $('desk').classList.toggle('no-details',!inspecting);
    active(cmd('inspector'),inspecting);
    cmd('inspector').title=comparing()?'Open inspector in Source':'Toggle inspector';
    active(cmd('outlines'),track);
    $('desk').dataset.nav=tab;
    $('desk').classList.toggle('folded',folded);
    qa('[data-tab]').forEach(el=>{
      active(el,!folded && el.dataset.tab===tab);
      if (el.dataset.tab==='issues') el.classList.toggle('flag',findings.length>0);
      if (el.dataset.tab==='review') el.classList.toggle('flag',plan ? review.needsReview() : !!project.attached);
    });
    $('navTitle').textContent=labels[tab];
    $('navCount').textContent=({pages:summary.pages.length,blocks:page?.blocks.length,issues:findings.length})[tab]??'';
    qa('[data-mode]').forEach(el=>{
      active(el,el.dataset.mode===appearance);
      el.disabled=frozen || !page;
    });
    $('pagesView').hidden=appearance==='markdown'; $('markdown').hidden=appearance!=='markdown';
    $('desk').classList.toggle('comparing',comparing());
    $('originalHead').hidden=$('readingPane').hidden=!comparing();
    if (comparing()) {
      qa('[data-reading],#retryReading').forEach(el=>el.disabled=frozen || blocked);
      syncReading();
    } else if (reading) clearReading();
    $('editTools').hidden=appearance!=='edit';
    $('bottom').hidden=appearance==='markdown';
    cmd('outlines').disabled=appearance!=='edit';
  }
  async function permit() {
    if (!inspector.dirty()) return true;
    if (blocked) { notice('Refresh to keep or discard the draft first.',true); return false; }
    const pending=review.pendingCount();
    const effects=['Saving adds this page to edit history. Reread will skip it, even after Undo.'];
    if (pending) {
      const choices=pending===1 ? 'one checked change' : pending+' checked changes';
      effects.push('Saving clears '+choices+'. Cancel to stay here. Discard keeps the checked changes for Review.');
    } else effects.push('Discard drops the changes to this block.');
    if (summary.version.can_redo) effects.push('Saving also replaces the redo history.');
    const result=await dialog('Save the current block?',effects.join(' '),
      [['Cancel','stay'],['Discard','discard','danger'],['Save block','save','primary']]);
    if (result==='discard') { inspector.discard(); return true; }
    if (result!=='save') return false;
    try { await inspector.save(pending); return !blocked && !inspector.dirty(); } catch { return false; }
  }
  async function change(fn,{keep=false}={}) {
    if (busy() || selecting) return false;
    selecting=true;
    try {
      // Entering the busy state suspends input and can clear a PDF rectangle.
      // Keep it until the user explicitly leaves the tool.
      if (paper.editingCrop()) {
        const leave=await dialog('Leave the PDF rectangle?',
          'Finish drawing first to keep these coordinates.',
          [['Keep drawing','stay','primary'],['Discard rectangle','discard','danger']]);
        if (leave!=='discard') return false;
        paper.cancel();
      }
      if (!keep && !await permit()) return false;
      changing=true; paint();
      return await fn();
    } catch(e) { error(e); return false; }
    finally { changing=selecting=false; paint(); }
  }
  function toggleInspector(on=!details) {
    details=on;
    if (window.innerWidth<1060 && details && tab==='review' && !folded) {
      folded=true;
      drawNav(false);
    }
    paint();
  }
  function chooseBlock(block,options={}) {
    selected=block || null;
    cell=options.cell || null;
    inspector.show({summary,page,block:selected,cell,range:options.range||null,readOnly:blocked});
    const markers=options.markers || (paperMode()==='source' && selected ? {words:selected.words}:null);
    paper.select(selected,cell,markers,options.reveal!==false);
    navigator.select(selected);
    if (comparing()) return highlightReading();
    if (selected && !details && !options.reviewing && !options.keepPanels) toggleInspector(true);
    const ticket=navTicket;
    if (options.focus) requestAnimationFrame(()=>{
      if (ticket===navTicket && details && appearance==='edit' && !document.querySelector('dialog[open]')) inspector.focus();
    });
  }
  async function readPage(n) {
    try {return await at({op:'page',page:n,words:true});}
    catch (e) {
      if (e.code!=='response_too_large') throw e;
      const result=await at({op:'page',page:n,words:false});
      notice('Word coordinates for this page exceed the display limit.',true);
      return result;
    }
  }
  async function openPage(n,options={}) {
    if (!Number.isInteger(n)||n<1||n>summary.pages.length) throw new Error('Choose a page from 1 to '+summary.pages.length+'.');
    // Saving a draft in permit() can move a search hit within the same block.
    // The refreshed Find pane owns the ranges for the new revision.
    if (options.range && (!options.matchTarget || !sameTarget(options.matchTarget))) {
      notice('The text changed. Choose the match again in Find.');
      return false;
    }
    // Saving the draft in permit() may have refreshed or retired this sheet.
    if (options.reviewing && options.reviewing!==plan) {
      notice('The review changed. Choose the reading again.');
      return false;
    }
    if (options.sectionTarget && !sameTarget(options.sectionTarget)) {
      notice('The document changed. Choose the heading again in Sections.');
      return false;
    }
    if (!options.reviewing) review.leaveLocation();
    const token=++navTicket;
    const fresh=options.reload||page?.page.page!==n;
    const result=fresh ? await readPage(n) : page;
    if (token!==navTicket || result.version.revision!==summary.version.revision ||
        (options.sectionTarget && !sameTarget(options.sectionTarget)) ||
        (options.range && !sameTarget(options.matchTarget))) return false;
    if (options.reviewing && options.reviewing!==plan) return false;
    if (result.page.page!==n) throw new Error('The project returned a different page. Refresh the project.');
    if (appearance==='markdown') {
      ++textTicket; $('mdText').textContent=''; appearance='edit';
    }
    if (options.source) appearance='source';
    if (!comparing()) {
      if (options.reviewing || options.finding) appearance='source';
      if (options.focus) appearance='edit';
    }
    if (fresh || comparing()) paper.cancel();
    const item=result.blocks.find(b=>b.id===options.id);
    lastPage=n; page=result;
    review.shownPage(n);
    paint();
    if (fresh) {
      approximate=false;
      paper.load(page,paperMode(),options.reset);
      if (tab!=='review') drawNav();
      else if (options.reset) drawNav(false);
    } else paper.mode(paperMode());
    chooseBlock(item,options);
    if (options.id && !item) {
      if (!options.reload) notice('The selected block is unavailable at this revision.',true);
      return false;
    }
    status();
    return true;
  }
  async function go(options) {
    if (busy() || !summary || selecting || (blocked && inspector.dirty())) return false;
    if (!options.reload && !inspector.dirty() && page?.page.page===options.page) {
      try {return await openPage(options.page,options);}
      catch(e) {error(e); return false;}
    }
    return change(()=>openPage(options.page,options));
  }
  async function sheet(attached=project.attached) {
    const data=await at({op:'plan',attach:!!attached,include_alignment:true});
    if (data.source_blake3!==summary.source.blake3) throw new Error('Review sheet belongs to another document.');
    return data;
  }
  async function pullPlan({saved='',focus=false,scope=null}={}) {
    const ticket=++paneTicket, pins=pin();
    const current=()=>ticket===paneTicket && sameTarget(pins);
    plan=null;
    if (summary?.reading_hold) {
      review.clear(); notice(summary.reading_hold,true);
      return false;
    }
    review.suspend('Loading review…',{focus});
    paint();
    try {
      const data=await sheet();
      if (!current()) return false;
      review.show(data,project.attached,findings,scope);
      plan=data; paint();
      return true;
    } catch (e) {
      if (!current()) return false;
      const message=saved?`${saved} Could not refresh review.`:'Could not load review.';
      const guidance=project.attached?' The attached edition could not be confirmed. Use readings only to remove its guidance.':'';
      const retry=detach=>{
        if (!current() || blocked || busy() || selecting) return;
        return change(()=>{
          if (!current() || blocked) return false;
          if (detach) project.attached=false;
          return pullPlan({saved,focus:true,scope});
        },{keep:true});
      };
      review.suspend(message+guidance+(e.message?' '+e.message:''),{
        retry:()=>retry(false),detach:project.attached?()=>retry(true):null
      });
      if (saved) notice(message,true);
      else error(e);
      return false;
    }
  }
  function drawNav(fetchPlan=true) {
    if (!page) return;
    const showing=!folded && tab==='review';
    $('navContent').hidden=showing;
    if (!showing) review.closePrint();
    $('reviewPane').hidden=!showing;
    if (folded || showing) navigator.show(null,null);
    else navigator.show(tab,{summary,page,block:selected,issues:findings});
    if (showing && !plan && fetchPlan && !review.suspended()) pullPlan();
  }
  function tabTo(name,force=false) {
    if (!summary) return;
    folded=!force && name===tab && !folded;
    tab=name;
    if (!folded && name==='review' && window.innerWidth<1060) details=false;
    paint(); drawNav();
    if ((tab==='find' || tab==='sections') && !folded) navigator.focus();
  }
  function clearReading() {
    reading=null;
    $('readingText').textContent='';
    $('readingStatus').textContent='';
    $('retryReading').hidden=true;
    $('readingScroll').scrollTo(0,0);
  }
  // A selection can change the source evidence without changing the page text.
  // A reload, even of the same page number, creates a new page object.
  function syncReading() {
    if (!comparing() || !page) return;
    const n=page.page.page;
    const label='Page '+n;
    $('originalPage').textContent=label;
    $('readingPage').textContent=label+' text';
    qa('[data-reading]').forEach(el=>active(el,(el.dataset.reading==='transcript')===pageTranscript));
    if (blocked || page.version.revision!==summary.version.revision) {
      clearReading();
      $('readingStatus').textContent='Refresh the project to read saved text.';
      return;
    }
    if (reading?.target===page && reading.transcript===pageTranscript) return;
    clearReading();
    reading={target:page,transcript:pageTranscript};
    $('readingStatus').textContent='Loading text for page '+n+'…';
    loadReading(reading,n);
  }
  // Cache only completed replies. A page reload gives us a new identity even
  // when its number and revision match. Marks alone do not change saved text.
  const readingCache=new WeakMap();
  function currentReading(request) {
    return request===reading && comparing() && !blocked && request.target===page &&
      request.transcript===pageTranscript && page.version.revision===summary.version.revision;
  }
  function proofParts(target,{markdown,ranges}) {
    if (!Array.isArray(ranges) || !ranges.length) return null;
    const blocks=new Map(target.blocks.map(b=>[b.id,b]));
    if (blocks.size!==target.blocks.length) return null;
    const bytes=new TextEncoder().encode(markdown);
    // Preserve even a BOM at the beginning of a slice. A split scalar or
    // unpaired surrogate invalidates the entire map, not just one passage.
    const decoder=new TextDecoder('utf-8',{fatal:true,ignoreBOM:true});
    if (decoder.decode(bytes)!==markdown) return null;
    const parts=[];
    let offset=0;
    for (const range of ranges) {
      const {start,end,blocks:ids}=range || {};
      if (!Number.isSafeInteger(start) || !Number.isSafeInteger(end) || start<offset ||
          end<=start || end>bytes.length || !Array.isArray(ids) || !ids.length ||
          ids.length>blocks.size || new Set(ids).size!==ids.length) return null;
      const sources=ids.map(id=>blocks.get(id));
      if (sources.some(b=>!b || typeof b.id!=='string' || !b.id || b.removed ||
          typeof b.role!=='string' || (b.page!=null && b.page!==target.page.page))) return null;
      if (start>offset) parts.push({text:decoder.decode(bytes.subarray(offset,start))});
      const text=decoder.decode(bytes.subarray(start,end));
      if (!text.trim() || /[\r\n]$/.test(text) || /^\s*<!--\s*page\b/i.test(text)) return null;
      parts.push({text,sources});
      offset=end;
    }
    if (offset<bytes.length) parts.push({text:decoder.decode(bytes.subarray(offset))});
    return parts;
  }
  function simpleReading(text,sources) {
    const role=sources[0].role;
    if (!['title','heading','paragraph','list_item','caption','footnote'].includes(role) ||
        sources.some(b=>b.role!==role)) return text;
    if (role==='title' || role==='heading') text=text.replace(/^#{1,6}[ \t]+(?=\S)/,'');
    // Only a lone hard-break escape, never a doubled or literal final slash.
    return text.replace(/([^\\])\\(?=\r?\n)/g,'$1').replace(/([^\\])\\$/, (match,last)=>
      sources[sources.length-1].text?.trimEnd().endsWith('\\') ? match : last);
  }
  function highlightReading() {
    if (!reading?.links || !currentReading(reading)) return;
    for (const node of reading.highlighted) node.classList.remove('is-current');
    const matches=reading.links.get(selected?.id) || [];
    reading.highlighted=matches;
    for (const node of matches) node.classList.add('is-current');
    matches[0]?.scrollIntoView({block:'nearest',inline:'nearest'});
  }
  function proofRun(request,{text,sources}) {
    const node=document.createElement('span');
    const first=sources[0];
    node.className='proof-run';
    node.dataset.role=first.role;
    // Only figure_words adds an unescaped quote to a picture. Decorate
    // this notice after decoding byte ranges. Keep its passage and link.
    const notice=!request.transcript && first.role==='picture' &&
      /(?:^|\n\n)> (The source transcript retains \d+ optically inferred or hidden label words? for this figure\.)$/.exec(text);
    if (notice) {
      const note=document.createElement('span');
      note.className='figure-retention';
      note.textContent=notice[1];
      node.append(text.slice(0,-notice[1].length-2),note);
    } else {
      node.textContent=request.transcript?text:simpleReading(text,sources);
    }
    node.tabIndex=0;
    node.setAttribute('role','button');
    node.title=sources.length===1?'Show this block on the original':
      `Passage from ${sources.length} blocks. Show the first block on the original.`;
    node.setAttribute('aria-description',node.title);
    for (const b of sources) {
      if (!request.links.has(b.id)) request.links.set(b.id,[]);
      request.links.get(b.id).push(node);
    }
    function reveal(e) {
      if (e.defaultPrevented || e.shiftKey || e.altKey || e.metaKey || e.ctrlKey ||
          !currentReading(request) || selecting || busy() || inspector.dirty()) return;
      const selection=window.getSelection();
      if (selection && !selection.isCollapsed && selection.containsNode($('readingText'),true)) return;
      e.preventDefault();
      paper.pan(false); paper.tool('cursor');
      // Ordinary navigation leaves any review location. Only review.locate
      // can establish a new one, after checking the actual source frame.
      go({page:request.target.page.page,id:first.id});
    }
    node.onclick=reveal;
    node.onkeydown=e=>{
      if (!e.repeat && !e.isComposing && (e.key==='Enter' || e.key===' ')) reveal(e);
    };
    return node;
  }
  function renderReading(request,n,{markdown,parts}) {
    const root=$('readingText');
    root.dataset.format=request.transcript?'transcript':'read';
    $('readingStatus').textContent=markdown.trim()?'':`No text for page ${n}. Artwork may have no text.`;
    if (!parts) { root.textContent=markdown; return; }
    request.links=new Map();
    request.highlighted=[];
    const fragment=document.createDocumentFragment();
    for (const part of parts) fragment.append(part.sources?proofRun(request,part):part.text);
    root.replaceChildren(fragment);
    highlightReading();
  }
  async function loadReading(request,n) {
    const {target,transcript}=request;
    try {
      let cache=readingCache.get(target);
      if (!cache) readingCache.set(target,cache=new Map());
      let result=cache.get(transcript);
      if (!result) {
        const action={op:'markdown',page:n,transcript};
        let data;
        try { data=await at({...action,include_ranges:true}); }
        catch (e) {
          const unsupported=/unknown field[^\n]*include_ranges/i.test(e.message);
          if (!currentReading(request) || (e.code!=='response_too_large' && !unsupported)) throw e;
          data=await at(action);
        }
        if (!currentReading(request)) return;
        if (data.page!==n || typeof data.markdown!=='string' ||
            (data.transcript!=null && data.transcript!==transcript)) throw new Error('Unexpected page text response.');
        result={markdown:data.markdown,parts:null};
        try { result.parts=proofParts(target,data); }
        catch { /* Invalid UTF-8 boundary: keep the exact unlinked response. */ }
        cache.set(transcript,result);
      }
      renderReading(request,n,result);
    } catch(e) {
      if (!currentReading(request)) return;
      readingCache.get(target)?.delete(transcript);
      $('readingStatus').textContent=`Could not load text for page ${n}. ${e.message || 'Refresh the project.'}`;
      $('retryReading').hidden=false;
    }
  }
  async function markdown() {
    const epoch=++textTicket;
    $('mdText').textContent='Reading…';
    try {
      const data=await at({op:'markdown',transcript});
      if (epoch===textTicket && appearance==='markdown') {
        $('mdText').textContent=data.markdown;
        $('mdText').scrollTo(0,0);
      }
    } catch(e) {
      if (epoch!==textTicket || appearance!=='markdown') return;
      $('mdText').textContent='Preview unavailable. Export the project to view the complete text.';
      error(e);
    }
  }
  function mode(next) {
    if (!summary || !page) return;
    const source=next==='source' || next==='compare';
    const reflow=source && paperMode()==='source';
    if (!source) review.leaveLocation();
    paper.cancel(); paper.pan(false);
    appearance=next; ++textTicket;
    paint();
    if (next==='markdown') return markdown();
    $('mdText').textContent='';
    paper.mode(paperMode());
    if (!reflow) paper.select(selected,cell,source && selected?{words:selected.words}:null);
  }
  function inspectPage() {
    return at({op:'findings'}).then(data=>{findings=data.findings;});
  }
  function invalidate(restoreChecks=false) {
    ++generation; ++navTicket; ++paneTicket; ++textTicket;
    clearReading();
    plan=null; findings=[]; checked=0;
    if (restoreChecks) review.suspend('Rechecking choices…');
    else review.clear();
    $('mdText').textContent='';
  }
  async function refreshProject(fresh,selection={},options={}) {
    const original=summary;
    if (!fresh) fresh=await send({op:options.disk?'refresh':'snapshot'});
    if (fresh.source.blake3!==original.source.blake3) throw new Error('The project source has changed. Reopen it explicitly.');
    const restoreChecks=options.disk && (review.pendingCount()>0 || review.pagePinned());
    // A confirmed local edit invalidates every prior question. Retain only
    // the requested PDF page and filter, independently of the displayed page.
    const scope=options.saved && fresh.version.revision!==original.version.revision &&
      plan?.revision===original.version.revision && plan.source_blake3===fresh.source.blake3 ?
      review.pageScope() : null;
    invalidate(restoreChecks);
    if (scope) review.suspend('Loading review…');
    summary=fresh;
    // Source frames survive a new revision. The digest check above covers them.
    if (fresh.version.revision!==original.version.revision && project.attached) {
      project.attached=false;
      $('context').title='The attached proposal belongs to a previous revision. Run cleanup on this revision to refresh suggestions.';
    }
    const markdownActive=appearance==='markdown';
    await inspectPage();
    // An automatic selection restore must not close Review on a narrow window.
    await openPage(lastPage,{id:selection.id,cell:selection.cell,reload:true,reveal:false,
      keepPanels:tab==='review' && !folded});
    if (markdownActive) mode('markdown');
    if (scope && !await pullPlan({scope,saved:options.saved,focus:options.focus})) return false;
    if (restoreChecks && !await pullPlan()) return false;
    if (tab==='review') drawNav();
    paint();
    return true;
  }
  async function publish(action,selection={}) {
    if (!project || blocked || saving || changing || jobsBusy) throw new Error('Finish the current operation first.');
    const stamp=pin();
    const reviewSave=action.op==='mark'?'Review status saved':action.op==='inspection'?
      (action.reviewed?'Inspection saved':'Inspection reopened'):null;
    const message=reviewSave?`${reviewSave}. Undo and Redo apply only to edits.`:
      action.op==='undo'?`Undid ${historyTarget('undo').text}.`:
      action.op==='redo'?`Redid ${historyTarget('redo').text}.`:
      action.op==='edit' && action.changes?.length===1 && action.changes[0].op==='restore_cell'?'Original cell restored':
      action.op==='accept'?'Accepted changes saved':'Block saved';
    saving=true; paint();
    let written=false;
    try {
      const result=await at(action);
      written=true;
      if (reviewSave) lastReview=stamp;
      if (project.ticket!==stamp.project || result.refresh_required) throw new Error('The save completed. Refresh to confirm the latest revision.');
      if (action.op==='inspection') {
        if (!result.stamp || result.version?.revision!==summary.version.revision) throw new Error('Refresh to confirm the inspection.');
        if (!await pullPlan({saved:message,focus:true})) return true;
      } else if (action.op==='mark') {
        // With no edition attached a human bookmark changes only the mark
        // vector. Use the acknowledged disk stamp. Rebuild attached advice
        // from the verified receipt, including when Clear unmasks it.
        if (!project.attached && plan && plan.plan_id===action.plan_id &&
            plan.revision===result.version?.revision && plan.mark_revision===action.mark_revision &&
            result.mark_revision && action.questions.every(n=>Number.isSafeInteger(n) && n>0 && n<=plan.marks.length)) {
          const marks=plan.marks.slice();
          for (const n of action.questions) marks[n-1]=action.status==='clear'?null:action.status;
          ++paneTicket;
          plan={...plan,marks,mark_revision:result.mark_revision};
          review.show(plan,false,findings);
        } else if (!await pullPlan({saved:message,focus:true})) {
          // The write was acknowledged even though no replacement sheet was installed.
          return true;
        }
      } else {
        const snapshot=await send({op:'snapshot'});
        if (!result.committed || result.version.revision!==snapshot.version.revision) throw new Error('Refresh to confirm the saved changes.');
        lastReview=null;
        if (!await refreshProject(snapshot,selection,{saved:message,focus:action.op==='accept'})) return true;
      }
      notice(message);
      return true;
    } catch (failure) {
      const uncertain=written || failure.outcome==='unknown' || failure.outcome==='committed' ||
        ['stale','refresh_required','not_durable','transport'].includes(failure.code)||!failure.code;
      if (uncertain) {
        blocked=true;
        notice((written?'Saved. ':failure.outcome==='not_committed'?'Edit refused. ':'Save status uncertain. ')+
          'Refresh and check the project before making another change.',true);
      } else {
        if (failure.code==='marks_changed' || failure.code==='inspections_changed') await pullPlan({focus:true});
        error(failure);
      }
      throw failure;
    } finally { saving=false; paint(); }
  }
  async function edit(changes,focusId,confirmedChecks=0) {
    const count=review.pendingCount();
    if (count && count!==confirmedChecks) {
      const before=pin();
      if (!await leaveChecks('Saving this edit','Save anyway') || !sameTarget(before)) return false;
    }
    return publish({op:'edit',changes},{id:focusId,cell:focusId===selected?.id?cell:null});
  }
  async function place(b,bbox) {
    const version=summary.version.revision;
    if (!await permit() || version!==summary.version.revision || b!==selected) return;
    return edit([{op:'place',id:b.id,bbox}],b.id);
  }
  async function decide(action,current,valid) {
    if (busy() || selecting || blocked || !current || current!==plan) return false;
    if (!await permit() || busy() || selecting || blocked || current!==plan ||
        current.revision!==summary.version.revision || !valid()) return false;
    const question=action.op==='inspection' ? null : current.questions[action.questions[0]-1];
    try { return await publish(action,{id:question?.page===lastPage ? question.block : undefined}); } catch { return false; }
  }
  async function insert(kind,bbox) {
    if (busy() || blocked) return;
    const pins=pin(), n=page.page.page;
    if (!await permit() || !sameTarget(pins) || page?.page.page!==n) return;
    const name=id();
    try {
      if (kind==='image') {
        const asset=await stage();
        if (!asset || !sameTarget(pins) || inspector.dirty()) return;
        return await edit([{op:'insert_image',id:name,page:n,bbox,asset,alt:''}],name);
      }
      await compose({kind:'insert',id:name,page:n,bbox,fields:{text:''}});
    } catch(e) { if (!e.code) error(e); }
  }
  function recall(location) {
    history=history.filter(a=>a.ticket!==location.ticket && a.name!==location.name);
    history.unshift(location); history.length=Math.min(history.length,4);
    const row=$('localHistory');
    row.replaceChildren();
    for (const previous of history) {
      const entry=button(previous.name,'clock',()=>offer(previous),'quiet');
      entry.title=previous.name;
      row.append(entry);
    }
    row.hidden=history.length===0;
  }
  function reset() {
    setup.forgetReread();
    invalidate(); frames.reset(); navigator.clear(); paper.hide();
    page=selected=cell=summary=project=null;
    blocked=approximate=folded=false;
    appearance='edit'; tab='pages'; details=true; lastPage=1;
    pageTranscript=false;
    $('originalPage').textContent=''; $('readingPage').textContent='Page text';
    inspector.show({page:null});
  }
  async function leaveChecks(action,verb,recheck=false) {
    const count=review.pendingCount();
    if (!count) return true;
    const what=count===1?'one checked change':count+' checked changes';
    const detail=recheck
      ? 'You have '+what+'. Refresh keeps unmarked choices only if the revision, review plan and readings still match.'
      : action+' clears '+what+'. Return to Review to accept them first.';
    return await dialog(recheck?'Refresh checked changes?':'Leave checked changes?',detail,
      [['Stay here','stay','primary'],[verb,'leave']])==='leave';
  }
  async function openProject(item,reviewing=false,options={}) {
    const action=options.edition?'Attaching an edition':
      item.ticket===project?.ticket?'Reopening this project':'Opening another project';
    if (!await leaveChecks(action,'Open anyway')) return false;
    const result=await call('open',{ticket:item.ticket,...options});
    reset();
    project=result.project; summary=result.summary;
    drafts.start(result.drafts);
    recall(project);
    if (summary.reading_hold) { tab='find'; appearance='source'; }
    else if (reviewing) { tab='review'; appearance='source'; }
    paint();
    try {
      await inspectPage();
      await openPage(Math.min(options.page || 1,summary.pages.length),{reset:true,reload:true});
      if (summary.reading_hold) notice(summary.reading_hold,true);
      else if (tab==='review' && !plan) await pullPlan();
      return true;
    } catch(e) {
      blocked=true; paint(); error(e);
      return false;
    }
  }
  async function refresh() {
    if (!summary || busy()) return;
    const failed=blocked;
    let draftAction=null;
    if (failed && inspector.dirty()) {
      const draft=inspector.draft();
      if (!draft) return;
      draftAction=await drafts.reconcile(draft);
      if (!draftAction) return;
    }
    await change(async()=>{
      if (failed) {
        const ok=await openProject(project,false,{page:lastPage,detach:true,draftAction});
        if (ok && drafts.count()) {
          notice('Review the saved changes. The unsaved fields are in Recover drafts.',true);
        }
        return ok;
      }
      const count=review.pendingCount();
      if (!await leaveChecks('Refreshing','Refresh',true)) return false;
      try {
        if (!await refreshProject(null,{id:selected?.id,cell},{disk:true})) return false;
        notice(count?'Project refreshed · '+review.pendingCount()+' of '+quantity(count,'checked change')+' retained':'Project refreshed');
      } catch(e) { blocked=true; throw e; }
    },{keep:failed});
  }
  async function attach() {
    const folder=await call('pick',{kind:'edition'});
    if (!folder) return;
    return openProject(project,true,{edition:folder.ticket,page:lastPage});
  }
  async function closeProject() {
    if (!project || !await leaveChecks('Closing this project','Close anyway')) return;
    await call('close',pin()); reset(); setup.clear(); paint();
  }
  // Finder may deliver a document before boot or in the middle of a modal.
  // Yield past all dialog continuations before entering the normal save prompt.
  let waiting=null, scheduled=false;
  function scheduleOffer() {
    if (!waiting || scheduled) return;
    scheduled=true;
    setTimeout(()=>{
      scheduled=false;
      if (!waiting || !booted || selecting || busy() || document.querySelector('dialog[open]')) return;
      const item=waiting;
      waiting=null;
      call('takeOffer',{ticket:item.ticket}).catch(error);
      offer(item).catch(error);
    },0);
  }
  new MutationObserver(scheduleOffer).observe(document.body,{childList:true});
  async function offer(item) {
    if (!item || document.querySelector('dialog[open]') || busy()) return;
    return change(async()=>{
      if (item.kind==='pdf') return setup.run('import',item);
      // Recent may retain a ticket originally opened with an edition.
      // A later edit can detach its guidance without replacing that ticket.
      return openProject(item,item.attached,{detach:item.attached===false});
    });
  }
  async function pick(kind,{custom=false,scan=false}={}) {
    const item=await call('pick',{kind});
    if (item) await offer({...item,custom,scan});
  }
  function stepPage(delta) {
    if (!page) return;
    const n=lastPage+delta;
    if (n>=1 && n<=summary.pages.length) go({page:n});
  }
  function goInput() {
    const field=$('page');
    const n=Number(field.value);
    field.value=String(lastPage); field.blur();
    go({page:n});
  }
  function help() {
    const content=tag('div');
    content.append(pairs([
      ['Open PDF or project','⌘O / ⇧⌘O'],['Find text · Go to page','⌘F / ⌘G'],
      ['Move the page','Hold Space'],['Cycle overlapping blocks','⌥ click'],
      ['Edit the selected block','Double-click'],['Save current block','⌘S'],
      ['Undo / redo a project revision','⌥⌘Z / ⇧⌥⌘Z'],['Fit page · Actual size','⌘0 / ⌘1'],
      ['Cancel a placement','Esc'],['Export Markdown','⌘E']
    ]));
    content.append(tag('p','','PDF imports create new projects in Application Support. Use Show project in Finder to inspect the raw extraction and schemas. Use Import PDF to… to select a destination.'));
    content.append(tag('p','','Reread shows a plan before you save a new project. Selective uses OCR where unread images may contain text. Scan replaces the text layer on specific pages. Structure uses installed models for layout and tables without OCR. System check lists installed tools.'));
    content.append(tag('p','','For an edited table reference, choose Check reference and then Compare with PDF. Cancel leaves the cell as it is. Restoring replaces its text and measured formatting.'));
    content.append(tag('p','','The top bar identifies the active project above its source. Check the project before saving. Placement fields show up to three decimals and keep the full value until edited. Source always shows the PDF. Edit previews approximate placement. Neither editing nor exporting removes sensitive content from the original. Check every proposed change against its source.'));
    return dialog('Studio guide','Open a PDF, inspect its blocks and choose Reread or Clean with AI if needed.',[['Done',true,'primary']],content);
  }
  function fileMenu(where,full=false) {
    const actions=[
      ['Open PDF…','file',()=>command('open'),'⌘O'],
      ['Import PDF to…','download',()=>command('importTo')],
      ['Scan from pixels…','file',()=>command('scanPdf')],
      ['Open project…','folder',()=>command('project'),'⇧⌘O']];
    if (project) {
      for (const existing of history.filter(h=>h.ticket!==project.ticket)) {
        actions.push([existing.name.slice(0,48),'history',()=>offer(existing)]);
      }
    }
    if (full && project) actions.push(null,
      ['Attach review edition…','review',()=>command('attach')],
      ['Verify edition…','shieldCheck',()=>command('verify')],
      ['Refresh from disk','refresh',()=>command('refresh'),'⌘R'],
      ['Show project in Finder','external',()=>command('reveal')],null,
      ['Close project','close',()=>command('close'),'⌘W']);
    if (full) actions.push(null,['System check…','cpu',()=>command('doctor')]);
    if (drafts.count()) actions.push(null,['Recover drafts…','history',()=>command('recover')]);
    menu(where,actions);
  }
  async function runFromDesk(name,anchor) {
    const origin=pin(), navigation=navTicket;
    try { return await change(()=>setup.run(name)); }
    finally {
      // change() restores enabled states after closing the last dialog.
      // Avoid pulling focus out of a new page, dialog or editor.
      if (sameTarget(origin) && navigation===navTicket && !busy() && !selecting &&
          anchor?.isConnected && !anchor.disabled && anchor.getClientRects().length &&
          document.activeElement===document.body && !document.querySelector('dialog[open]')) {
        anchor.focus({preventScroll:true});
      }
    }
  }
  async function command(name,anchor=cmd(name)) {
    try {
      if (document.querySelector('dialog[open]')) return;
      if (name==='cancel') return await setup.cancel();
      if (name==='help') return help();
      if (name==='recover' && !busy()) {
        try { return await drafts.recover(); }
        finally { status(); }
      }
      if (name==='reveal' && project) return await call('reveal',{ticket:project.ticket});
      if (name==='models' && !busy()) return await setup.run(name);
      if (name==='doctor' && !busy()) {
        try { return await setup.run(name); }
        finally { review.updateReaders(); }
      }
      if (!busy()) {
        if (name==='open') return await pick('pdf');
        if (name==='importTo'||name==='scanPdf') return await pick('pdf',{custom:true,scan:name==='scanPdf'});
        if (name==='project') return await pick('project');
        if (name==='verify') return await change(()=>setup.run(name));
        if (name==='result') return await runFromDesk(name,anchor);
      }
      if (!summary) return;
      if (name==='inspector') {
        if (!comparing()) return toggleInspector();
        if (busy() || selecting) return;
        mode('source');
        return toggleInspector(true);
      }
      if (name==='sidebar') return tabTo(tab);
      if (name==='more'||name==='openMenu') return fileMenu(anchor,name==='more');
      if (name==='refresh') return await refresh();
      if (!busy() && name==='close') return await change(closeProject);
      if (!busy() && name==='attach') return await change(attach);
      if (name==='go') { if (appearance==='markdown') mode('edit'); $('page').focus(); $('page').select(); return; }
      if (name==='prev'||name==='next') return stepPage(name==='prev'?-1:1);
      if (name==='find' || name==='sections') return tabTo(name,true);
      if (name==='zoomIn'||name==='zoomOut') return paper.zoom(name==='zoomIn'?'in':'out');
      if (name==='scale') return menu(anchor,[
        ['Fit page','fit',()=>paper.zoom('fit'),'⌘0'],
        ['Fit width','width',()=>paper.zoom('width')],
        ...[.5,.75,1,1.25,1.5,2,3,4].map(v=>[(v*100)+'%',null,()=>paper.zoom(v)])]);
      if (['fit','width','actual'].includes(name)) return paper.zoom(name==='actual'?1:name);
      if (name==='outlines') { track=!track; active(cmd('outlines'),track);return paper.outline(track); }
      if (name==='cursor'||name==='hand') return paper.tool(name);
      if ((name==='transcript'||name==='copyText') && appearance!=='markdown') return;
      if (name==='transcript') {
        transcript=!transcript;
        cmd(name).textContent=transcript?'Show reading copy':'Show transcript';
        return await markdown();
      }
      if (name==='copyText') {
        const selection=window.getSelection();
        selection.selectAllChildren($('mdText'));
        if (document.execCommand('copy')) {selection.removeAllRanges();notice('Markdown copied');}
        else notice('Press ⌘C to copy the selection.');
        return;
      }
      if (busy()) return;
      if (blocked) return notice('Refresh and inspect the project first.',true);
      if (['reread','clean','export'].includes(name)) return await runFromDesk(name,anchor);
      if (name==='save') return await inspector.save();
      if (name==='drawImage') return await drawImage(anchor);
      const historyAction=name==='undo'||name==='redo';
      if (historyAction && !summary.version['can_'+name]) return;
      const before=pin();
      if (!await permit()) return;
      if (historyAction && !sameTarget(before)) return notice('Block saved. Choose the history action again if needed.');
      if (name==='addText'||name==='addImage') {
        mode('edit'); return paper.draw(name==='addText'?'text':'image');
      }
      if (historyAction) {
        const snapshot=summary, reviewPin=lastReview, ticket=navTicket;
        const current=()=>sameTarget(before) && summary===snapshot && lastReview===reviewPin &&
          navTicket===ticket && !busy() && !selecting && !blocked && !inspector.dirty() && summary.version['can_'+name];
        if (!current()) return;
        const {verb,text,guard}=historyTarget(name);
        const selection={id:selected?.id,cell};
        const count=review.pendingCount();
        if (guard || count || (reviewPin && sameTarget(reviewPin))) {
          if (!await confirm(`${verb} ${text}?`,
            (count?'This clears '+quantity(count,'checked change')+'. ':'')+
            'Review marks and inspections are saved separately.',verb)) return;
          if (!current()) return notice('The workspace changed. Check the edit and try again.',true);
        }
        return await publish({op:name},selection);
      }
    } catch(e) { if (!e?.code) error(e); }
  }
  qa('[data-cmd]').forEach(el=>el.onclick=()=>command(el.dataset.cmd,el));
  qa('[data-tab]').forEach(el=>el.onclick=()=>tabTo(el.dataset.tab));
  qa('[data-mode]').forEach(el=>el.onclick=()=>{
    if (busy() || selecting) return;
    const next=el.dataset.mode;
    if (next==='compare' && inspector.dirty()) return change(()=>mode(next));
    mode(next);
  });
  qa('[data-reading]').forEach(el=>el.onclick=()=>{
    if (!comparing() || busy() || blocked) return;
    pageTranscript=el.dataset.reading==='transcript';
    syncReading();
  });
  $('retryReading').onclick=()=>{
    if (!comparing() || busy() || blocked) return;
    $('readingScroll').focus({preventScroll:true});
    clearReading(); syncReading();
  };
  $('page').onkeydown=e=>{
    if (e.key==='Enter') { e.stopPropagation(); goInput(); }
    if (e.key==='Escape') { $('page').value=String(lastPage); $('page').blur(); }
  };
  $('page').onblur=()=>{ $('page').value=String(lastPage); };
  window.addEventListener('keydown',e=>{
    if (e.defaultPrevented || e.isComposing || document.querySelector('dialog[open]')) return;
    if (e.key==='Escape') {paper.cancel();studioUI.dismiss(true);return;}
    const typing=e.target.closest('input,textarea,select,[contenteditable]');
    if (typing && e.metaKey && e.key==='Enter' && $('inspector').contains(typing)) {
      e.preventDefault();
      if (!e.repeat) command('save');
      return;
    }
    if (!page || typing || e.altKey) return;
    if (e.metaKey && e.key.toLowerCase()==='z') {e.preventDefault();command(e.shiftKey?'redo':'undo');return;}
    // Leave navigation and scrolling to the focused reader, list or disclosure.
    if (appearance==='markdown' || e.target.closest('button') ||
        (e.target!==document.body && !$('surface').contains(e.target))) return;
    if (e.code==='Space') {e.preventDefault();paper.pan(true);return;}
    if (e.key==='PageUp'||e.key==='PageDown') {e.preventDefault();stepPage(e.key==='PageUp'?-1:1);}
  });
  window.addEventListener('keyup',e=>{if(e.code==='Space') paper.pan(false);});
  ['drop','dragover'].forEach(type=>document.addEventListener(type,e=>e.preventDefault()));
  window.receive=e=>{
    if (e.type==='offer') {
      waiting=e.item;
      scheduleOffer();
    }
    if (e.type==='command') command(e.id);
    if (e.type==='notice') notice(e.message,true);
    if (e.type==='progress') setup.progress(e);
  };
  call('ready').then(value=>{
    window.studioSetup.rankOnly=value?.rankOnly!==false;
    window.studioSetup.localProfiles=Array.isArray(value?.localProfiles) ? value.localProfiles : [];
    booted=true; paint();
    drafts.start(value?.drafts);
    if (drafts.count()) drafts.recover().catch(error);
  }).catch(e=>{error(e);$('statusText').textContent='Workspace connection failed';});
})();
