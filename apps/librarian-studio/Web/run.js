(function () {
  'use strict';
  const {$,call,tag,notice,error,dialog,quantity,pairs}=studioUI;
  const titles={doctor:'System check',import:'Import PDF',reread:'Read with OCR',clean:'Clean with AI',
    'check-held':'Check held words',verify:'Verify edition',export:'Export Markdown',image:'Stage image'};
  const labels={doctor:'Checking local tools',import:'Preparing import',reread:'Planning reread',clean:'Preparing proposal',
    'check-held':'Reading held words from the original PDF',verify:'Checking edition inventory',export:'Preparing export',image:'Selecting or staging image'};
  const phases={read:'Reading PDF',check_held:'Checking print for held words',reread:'Checking regions and list markers',prepare:'Preparing comparisons',
    connect:'Preparing model',compare:'Comparing readings',publish:'Preparing edition'};
  const checks={check_paint:'Checking for covered text',check_ink:'Checking OCR against print'};
  window.studioRuns=function (api) {
    let current=null, last=null, started=0, interval=0, stopping=false, showingPage=false;
    const setup=window.studioSetup({call});
    function time(ms) {return (ms/1000).toFixed(ms<1000?2:1)+' s';}
    function paintModel() {
      const model=setup.model(), button=$('runtime');
      const text=tag('span','',model?.name || 'Local models');
      button.replaceChildren(studioUI.icon(model?.kind==='service'?'server':'cpu'),text);
      button.title=model ? 'Model settings · '+model.name : 'Local model settings';
      button.setAttribute('aria-label',button.title);
      const local=$('local');
      const service=model?.kind==='service';
      local.classList.toggle('service',service);
      local.replaceChildren(tag('i'),service?'Local service selected':'On this Mac');
    }
    function progress(e) {
      if (!current || e.kind!==current || stopping) return;
      if (e.started) {
        started=performance.now();
        $('progress').hidden=false;
        if (current==='check-held') $('progress').querySelector('button').focus({preventScroll:true});
        return;
      }
      let record;
      try { record=JSON.parse(e.record); } catch {return;}
      const {phase,step,done,total,pages,page,region,regions}=record;
      const checking=step==='check_paint'||step==='check_ink';
      showingPage=checking;
      const model=step==='checking_model';
      const images=step==='images';
      const saving=step==='saving';
      const label=checking?checks[step]:model?'Verifying local model':images?'Preparing images':
        saving?'Saving and verifying edition':phases[phase]||labels[current];
      $('phase').textContent=label;
      const meter=$('jobMeter');
      meter.setAttribute('aria-label',label);
      // A sparse source check reports the current page, not a completion percentage.
      const max=images?regions:total??pages, value=images?region:done??page;
      if (checking) {
        meter.removeAttribute('value');
        $('step').textContent='Page '+page+' / '+pages;
      } else if (model||saving||(phase==='publish'&&!images)||!Number.isFinite(value)||!(max>0)) {
        meter.removeAttribute('value');
        $('step').textContent=time(performance.now()-started);
      } else {
        meter.max=max; meter.value=images?value-1:value;
        $('step').textContent=(images?'Region ':'')+value+' / '+max;
      }
    }
    function start(kind) {
      current=kind; stopping=false; showingPage=false; started=performance.now();
      $('step').textContent='';
      $('phase').textContent=labels[kind];
      $('jobMeter').removeAttribute('value');
      $('jobMeter').setAttribute('aria-label',labels[kind]);
      // Native confirmation and save panels run before the helper starts.
      $('progress').hidden=true;
      const stop=$('progress').querySelector('button');
      stop.disabled=false;
      interval=setInterval(()=>{
        if (!$('jobMeter').hasAttribute('value') && !showingPage) $('step').textContent=time(performance.now()-started);
      },400);
    }
    function done() {
      clearInterval(interval);
      $('progress').hidden=true;
      current=null;
    }
    async function cancel() {
      if (!current || stopping) return;
      stopping=true;
      $('progress').querySelector('button').disabled=true;
      $('phase').textContent='Stopping after current work…';
      try { await call('cancel'); } catch (e) { error(e); }
    }
    async function execute(kind,params) {
      start(kind);
      try { return await call('job',{...params,kind}); }
      finally { done(); }
    }
    async function checkHeld(sheet) {
      if (current) throw new Error('Finish the current job before checking held words.');
      const result=await execute('check-held',{...api.pins(),plan_id:sheet.plan_id,mark_revision:sheet.mark_revision});
      if (result?.cancelled) return null;
      if (!result?.ok) throw new Error(result?.message || 'Unable to check the printed words. Refresh the review.');
      return result.report;
    }
    async function stage() {
      if (current) return null;
      const pin=api.pins();
      const result=await execute('image',pin);
      if (!result) return null;
      if (!result.ok) { error(result.message); return null; }
      const now=api.pins();
      if (!pin.revision || now.project!==pin.project || now.revision!==pin.revision ||
          result.report?.version?.revision!==pin.revision) {
        error('The image does not match the current project revision. Refresh and select it again.');
        return null;
      }
      return result.report.asset;
    }
    function remember(result,source) {
      last={...result,source};
      const link=$('resultLink');
      link.hidden=false;
      link.textContent=(result.ok?'Completed':result.cancelled?'Stopped':'Check result')+' · '+titles[result.kind];
    }
    function ranges(pages) {
      const result=[];
      for (let i=0;i<pages.length;i++) {
        const first=pages[i];
        while (pages[i+1]===pages[i]+1) i++;
        result.push(first===pages[i]?String(first):first+'–'+pages[i]);
      }
      return result.join(', ');
    }
    function pageGroup(body,label,pages,warning=false) {
      if (!pages?.length) return;
      const row=tag('div',warning?'ocr-pages warn':'ocr-pages');
      row.append(tag('strong','',label+' · '+pages.length.toLocaleString()),tag('span','',ranges(pages)));
      body.append(row);
    }
    async function reviewOCR(params) {
      const result=await execute('reread',{...params,planOnly:true});
      if (!result || result.cancelled) return;
      if (!result.ok) { await display(result); return; }
      const r=result.report;
      const blocked=r.scan && r.protected>0;
      const canRun=r.pages>0 && !blocked;
      const info=tag('div','ocr-plan');
      const settings={focused:'Focused',missing:'Missing regions',all:'All unread regions',scan:'Scan pages'};
      const title=blocked?'Choose other pages':r.pages?'Review OCR plan':'No eligible pages';
      const body=blocked?'A scan cannot replace protected pages. Change the selection to continue.':
        !r.pages?'The current selection has no work for this mode. No OCR ran.':
        r.scan?'The new project will replace all text, links and bookmarks on the listed pages. Check each scan for missing text.':
        'Apple Vision will check these pages in a new project. The original project stays unchanged.';
      info.append(pairs([['Coverage',settings[params.mode]],
        ['Apple Vision',params.reader==='vision-fast'?'Fast':'Accurate'],
        ['Results cache',{reuse:'Reuse',fresh:'Refresh',off:'Off'}[params.cache]],
        [r.scan?'Whole pages':'OCR regions',r.regions],
        ['List markers to check',r.scan?null:r.marker_probes]]));
      pageGroup(info,blocked?'Eligible PDF pages':'PDF pages to read',r.page_numbers);
      pageGroup(info,blocked?'Protected pages':'Protected pages skipped',r.protected_pages,true);
      if (r.protected) info.append(tag('p','',r.scan?
        'Edit history, covered text, redactions or incomplete annotation checks can protect a page from replacement.':
        'Pages with an edit history stay protected, including after Undo.'));
      if (r.scan && canRun) info.append(tag('p','','The copy keeps the original PDF. Scanning cannot certify redaction.'));
      const choices=[['Cancel','cancel'],['Change settings…','change']];
      if (canRun) choices.push([r.scan?'Save scanned copy…':'Create OCR copy…','run','primary']);
      return dialog(title,body,choices,info);
    }
    function summary(result) {
      const r=result.report;
      if (result.kind==='doctor' && typeof r.rip_ready==='boolean') {
        const present=yes=>yes?'Installed':'Unavailable';
        return [['PDFium',r.rip_ready?'Loaded':'Unavailable'],['Apple Vision helper',present(r.vision_present)],
          ['GGUF scorer',present(r.ranker_present)],['GGUF generation engine',present(r.server_present)]];
      }
      if (!result.ok) return [];
      const copy=[['Sensitive copy',r.sensitive_copy?'Yes':'No'],['Affected pages',r.sensitive_page_count]];
      switch(result.kind) {
        case 'import': return [['Pages',r.pages],['Words',r.words],['Blocks',r.blocks],['Findings',r.findings]];
        case 'reread':
          if (r.plan_only) return [['Eligible pages',r.pages],['Protected pages',r.protected],['OCR regions',r.regions],['List marker probes',r.marker_probes]];
          if (r.scan) return [['Pages rendered',r.pages_rendered],['New OCR calls',r.recognized],
            ['OCR cache hits',r.cached],['Prior words replaced',r.words_replaced],['Words in scans',r.words_added]];
          return [['Eligible pages',r.pages],['Protected pages skipped',r.protected],
          ['Eligible OCR regions',r.regions],['List marker probes',r.marker_probes],
          ['Pages rendered',r.pages_rendered],['New OCR calls',r.recognized],['OCR cache hits',r.cached],
          ['Marker pages from cache',r.marker_pages_cached],['List markers found',r.list_markers_found],
          ['Words added',r.words_added],['New conflicts',r.new_conflicts]];
        case 'clean':return [['Questions',r.questions],['Suggested changes',r.recommended],['Keep original',r.kept],
          ['Needs review',r.review],['Unresolved spans',r.unresolved],['Model requests',r.requests],
          ['Cached comparisons',r.cached],['Invalid answers',r.invalid_answers],['Abstentions',r.abstentions],
          ['Images',r.images],...copy];
        case 'verify':return [['Edition type',r.proposal?'Proposal':'Export'],['Inventory files',r.files],
          ['Inventory bytes',r.bytes],['Expected receipt digest',r.pinned?'Matched':'Not supplied'],
          ['Project revision',r.project_checked?'Matched':'Not compared'],['Proposed changes',r.proposed_changes],
          ['Review marks',!r.proposal?null:r.marks_current===true?'Current':r.marks_current===false?'Changed':'Not compared']];
        case 'export':return [['Images',r.images],['Pages needing OCR',r.pages_needing_ocr],...copy];
        default:return [];
      }
    }
    async function display(item=last) {
      if (!item) return;
      const {ok,cancelled,project,edition,kind,report,source}=item;
      const headers={doctor:'System check',import:'Project created',clean:'Proposed edition saved',
        reread:report.plan_only?'Reread plan':'Reread project saved',
        verify:report.marks_current===false?'Inventory matches · review marks changed':'Edition inventory matches',
        export:'Markdown exported'};
      const header=ok?headers[kind]:kind==='doctor' && report.rip_ready===false?'PDF import unavailable':
        cancelled?'Operation stopped':titles[kind]+' failed';
      const detail=[];
      if (!ok) detail.push(item.message || 'Check the source and destination.');
      if (ok && cancelled) detail.push('The operation finished before it could be stopped.');
      if (kind==='doctor' && typeof report.rip_ready==='boolean') {
        detail.push('Only PDFium was tested. The other entries show installed tools. No OCR, model or service was run.');
      }
      if (report.sensitive_copy) detail.push('Internal copy only. Affected pages: '+report.sensitive_page_count+'. Covered text or other sensitive material may be visible. Check before sharing.');
      if (kind==='import' && ok) detail.push('The project includes the original PDF and unreviewed extraction. Keep it with your working files.');
      if (kind==='clean' && ok) {
        if (Number.isInteger(report.eligible)) {
          const compared = report.fresh_comparisons + report.cached_comparisons;
          const held = report.withheld_keeps + report.withheld_recommendations;
          detail.push(`Completed ${compared} of ${report.eligible} eligible comparisons. ${report.manual_only} questions required manual review.`);
          if (report.human_kept || report.human_deferred) detail.push(`Your review decisions kept ${report.human_kept} readings and deferred ${report.human_deferred}.`);
          if (held) detail.push(`Both readings were plausible in ${held} cases. Check them against the page.`);
          if (report.pages_needing_ocr) detail.push(`Pages still needing OCR in this project · ${report.pages_needing_ocr}`);
        }
        if (report.requests===0) detail.push('No new model comparisons were requested.');
        detail.push(report.recommended?'Review proposed changes against the PDF. They have not been applied to the project.':'No changes were recommended.');
        if (report.review || report.unresolved) detail.push('Some readings still need human review.');
      }
      if (kind==='export' && ok) {
        if (report.pages_needing_ocr) detail.push('Some image regions still need OCR. The exported text may be incomplete.');
        detail.push('Keep the receipt with the project. Check the Markdown and each image before sharing.');
      }
      if (kind==='reread' && ok) {
        if (report.scan_no_text?.length) detail.push('No text was found on some scanned pages. Check the original before using this copy.');
        if (report.scan && !report.plan_only) detail.push('These scans replaced the text layer, links and bookmarks on the selected pages in the new project.');
        if (report.plan_only) detail.push('Plan only. No OCR ran and no project was created.');
        else {
          detail.push('The original project remains available.');
          if (!report.recognized) detail.push(report.cached?'OCR readings came from cache.':'No new OCR readings were requested.');
          if (report.new_conflicts) detail.push('Compare conflicting readings with the source PDF.');
        }
        if (!report.pages) detail.push('No eligible regions or list markers were found.');
        if (report.protected) detail.push('Pages protected by edit history are excluded from rereading.');
      }
      if (kind==='verify' && ok) {
        if (report.marks_current===false) detail.push('The project revision matches, but review marks have changed since publication. Review the current marks and regenerate the proposal before applying changes.');
        if (report.proposal && !report.project_checked) detail.push('To check the proposal and review marks, verify again against the project used for publication.');
        if (report.proposal && report.proposed_changes===0) detail.push('This proposal has no changes to apply.');
        if (!report.pinned) detail.push('No independent receipt digest was supplied. The inventory was checked against the included receipt.');
        detail.push('Verification checks file integrity. Check source accuracy and sensitive content separately.');
      }
      if (!ok && project) detail.push('A project exists at the destination. Open it to check what was saved.');
      if (!ok && edition) detail.push('An output folder exists. Check its receipt before using it.');
      if (edition) detail.push(edition.name);
      else if (project) detail.push(project.name);
      const info=tag('div');
      info.append(pairs([...summary(item),['Elapsed',time(item.elapsed)]]));
      pageGroup(info,'Scanned pages without text',report.scan_no_text,true);
      if (!report.scan || report.scan_no_text?.length!==report.pages) {
        pageGroup(info,report.plan_only?'PDF pages in plan':report.scan?'Scanned PDF pages':'PDF pages checked',report.page_numbers);
      }
      pageGroup(info,'Protected pages skipped',report.protected_pages,true);
      if (report.receipt_blake3) info.append(tag('p','','Receipt digest (BLAKE3)'),tag('code','break',report.receipt_blake3));
      const actions=[['Done','done']];
      if (edition || project) actions.push(['Show in Finder','show']);
      if (edition) actions.push(['Verify','verify']);
      if (project) actions.push([ok && kind==='clean'?'Review':'Open project','open','primary']);
      const answer=await dialog(header,detail.join('\n\n'),actions,info);
      if (answer==='show') return call('reveal',{ticket:(edition||project).ticket});
      if (answer==='open') return api.open(project,ok && kind==='clean');
      if (answer==='verify') {
        // A combined clean publishes against its new OCR project, not the parent.
        const publicationSource=ok ? project?.ticket || source : undefined;
        const saved=await execute('verify',{ticket:edition.ticket,...(publicationSource?{publicationSource}:{})});
        if (saved) await display({...saved,source});
      }
    }
    async function run(kind,item) {
      if (current) return;
      if (kind==='models') {
        await setup.configure();
        return paintModel();
      }
      if (kind==='result') return display();
      if (kind==='doctor') {
        const check=await execute(kind,{});
        if (check) await display(check);
        return;
      }
      const info=api.info();
      let params=api.pins();
      if (kind==='import') {
        params.ticket=item.ticket; params.custom=!!item.custom;
        if (item.scan===true) {
          const answer=await dialog('Scan from pixels?',
            'Create a new project using OCR on every rendered page. This ignores PDF text and bookmarks and is slower than a normal import.\n\nThe project retains the original PDF. Scanning cannot certify redaction.',
            [['Cancel','cancel'],['Scan from pixels','scan','primary']]);
          if (answer!=='scan') return;
          params.scan=true;
        }
      } else {
        if (kind!=='verify' && !info.hasProject) return notice('Open a project first.');
        if (kind!=='verify' && info.summary?.reading_hold) return notice(info.summary.reading_hold,true);
        if (kind==='clean') {
          // A reread can corroborate embedded words without adding any active words.
          const plan=await execute('reread',{...params,mode:'focused',planOnly:true});
          if (!plan || plan.cancelled) return;
          if (!plan.ok) {
            if (!plan.existing_only) return display(plan);
            const answer=await dialog('OCR plan unavailable',
              'Studio could not check for additional readings. Continue with the existing text only? Missing text may be left out.',
              [['Cancel','cancel'],['Use existing text','existing']]);
            if (answer!=='existing') return;
            info.focusedPages=null;
          } else info.focusedPages=plan.report.pages;
        }
        const rereadOptions={};
        let options=await setup.choose(kind,kind==='reread'?{...info,rereadOptions}:info);
        if (kind==='export' && options==='reread') {
          kind='reread';
          options=await setup.choose(kind,{...info,rereadOptions});
        }
        paintModel();
        if (kind==='reread') {
          while (options) {
            const decision=await reviewOCR({...params,...options});
            if (decision==='run') break;
            if (decision!=='change') return;
            options=await setup.choose(kind,{...info,rereadOptions});
          }
          if (!options) return;
          const currentPin=api.pins();
          if (params.project!==currentPin.project || params.revision!==currentPin.revision) {
            throw new Error('The project changed. Refresh and check the plan again.');
          }
        }
        if (!options) return;
        Object.assign(params,options);
        if (kind==='verify') {
          const folder=await call('pick',{kind:'edition'});
          if (!folder) return;
          params.ticket=folder.ticket;
        }
        if (kind==='clean') {
          const plan=await api.plan();
          if (plan.revision!==params.revision) throw new Error('Review changed. Refresh before cleaning.');
          params.marks=plan.mark_revision;
        }
      }
      const result=await execute(kind,params);
      if (!result) return;
      remember(result,params.project);
      if (kind==='import' && result.ok && result.project) {
        const opened=await api.open(result.project,false);
        if (opened) {
          const {pages,words}=result.report;
          const gap=ocrGap();
          const imported=quantity(pages,'page')+' imported';
          if (gap) {
            const text=words===0?'No words extracted. ':'';
            notice(`${imported}. ${text}${gap}. Choose OCR to read with Apple Vision, then open the new project.`,true);
          } else notice(imported+' in '+time(result.elapsed));
          return;
        }
      }
      await display();
    }
    function ocrGap() {
      const info=api.info();
      return setup.ocrGap(info.summary?.pages,info.pendingOcrCount);
    }
    paintModel();
    return {run,stage,checkHeld,progress,cancel,ocrGap,active:()=>current,clear(){
      last=null; $('resultLink').hidden=true;
    }};
  };
})();
