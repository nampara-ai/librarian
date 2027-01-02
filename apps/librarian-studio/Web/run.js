(function () {
  'use strict';
  const {$,call,tag,notice,error,dialog,quantity,pairs}=studioUI;
  const titles={doctor:'System check',import:'Import PDF',reread:'Reread',clean:'Clean with AI',
    'check-held':'Check print',verify:'Verify edition',export:'Export Markdown',image:'Stage image'};
  const labels={doctor:'Checking local tools',import:'Preparing import',reread:'Planning reread',clean:'Preparing proposal',
    'check-held':'Checking readings against the original PDF',verify:'Checking edition inventory',export:'Preparing export',image:'Selecting or staging image'};
  const phases={read:'Reading PDF',recover:'Reading visible pages for private review',check_held:'Checking print for held words',reread:'Checking regions and list markers',prepare:'Preparing comparisons',
    connect:'Preparing model',compare:'Comparing readings',publish:'Preparing edition'};
  const rereadModes={
    focused:{name:'Focused'}, all:{name:'All unread regions and damaged PDF lettering'},
    missing:{name:'Missing text and damaged PDF lettering',phase:'Reading missing text',unit:'region'},
    scan:{name:'Scan pages',phase:'Scanning pages',unit:'page'},
    selective:{name:'Selective OCR',phase:'Selective OCR',unit:'region'},
    structure:{name:'Structure',phase:'Inferring layout',unit:'page'}
  };
  const checks={check_paint:'Checking for covered text',check_ink:'Checking OCR against print'};
  const heldReaders=new Map([['vision','macOS Vision'],['paddle','Paddle OCR']]);
  window.studioRuns=function (api) {
    let savedReread=null;
    let paddleAssets, heldLabel;
    let current=null, rereadMode=null, last=null, started=0, interval=0, stopping=false, showingPage=false;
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
        if (current==='check-held' || current==='reread') $('progress').querySelector('button').focus({preventScroll:true});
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
      const rereading=phase==='reread' && !!rereadMode;
      let label=checking?checks[step]:model?'Verifying local model':images?'Preparing images':
        saving?'Saving and verifying edition':phases[phase]||labels[current];
      if (phase==='check_held' && heldLabel) label=heldLabel+' · Page '+page;
      if (rereading) {
        label=saving?(total===0?'Saving unchanged copy':'Saving and verifying copy'):
          total===0?'No eligible work':rereadMode.phase || phases.reread;
        if (page>0) label+=' · Page '+page;
      }
      $('phase').textContent=label;
      const meter=$('jobMeter');
      meter.setAttribute('aria-label',label);
      meter.removeAttribute('aria-valuetext');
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
        const count=rereading && rereadMode.unit ? quantity(max,rereadMode.unit) : max;
        $('step').textContent=(images?'Region ':'')+value+' / '+count;
        if (rereading) meter.setAttribute('aria-valuetext',value+' of '+count+' complete');
      }
    }
    function start(kind,params) {
      current=kind; stopping=false; showingPage=false; started=performance.now();
      rereadMode=kind==='reread' && !params.planOnly ? rereadModes[params.mode] : null;
      heldLabel=kind==='check-held' ? heldReaders.get(params.reader) : null;
      const label=heldLabel ? heldLabel+(params.scope==='manual' ? ' · Checking manual readings' : ' · Checking held words') :
        rereadMode ? rereadMode.phase || 'Preparing reread' : labels[kind];
      $('step').textContent='';
      $('phase').textContent=label;
      $('jobMeter').removeAttribute('value');
      $('jobMeter').removeAttribute('aria-valuetext');
      $('jobMeter').setAttribute('aria-label',label);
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
      start(kind,params);
      try { return await call('job',{...params,kind}); }
      finally { done(); }
    }
    async function checkHeld(sheet,reader,scope) {
      if (current) throw new Error('Finish the current job before checking print.');
      if (!heldReaders.has(reader)) throw new Error('Choose a local reader to check print.');
      if (scope!=='manual' && scope!=='held') throw new Error('Choose a review group to check.');
      const params={...api.pins(),reader,scope,plan_id:sheet.plan_id,mark_revision:sheet.mark_revision};
      // The optional reader needs the signed kit's own files. Vision needs no preflight.
      if (reader==='paddle' && paddleAssets!==true) {
        const check=await checkTools();
        if (stopping || check?.cancelled) return null;
        if (!check?.ok) {
          notice(check?.message || 'System check could not verify the local tools.',true);
          return null;
        }
        if (paddleAssets===false) {
          notice('Paddle OCR files are missing or invalid. Use a Studio package that includes them.',true);
          return null;
        }
        if (paddleAssets!==true) throw new Error('System check could not verify the Paddle OCR files.');
        const now=api.pins();
        if (now.project!==params.project || now.revision!==params.revision) throw new Error('Refresh the review before checking held words.');
      }
      const result=await execute('check-held',params);
      if (stopping || result?.cancelled) return null;
      if (!result?.ok || !result.report) {
        const reason=result?.message || 'Unable to check the printed words. Refresh the review.';
        throw new Error(heldReaders.get(reader)+' · '+reason);
      }
      return result.report;
    }
    async function stage() {
      if (current) return null;
      const pin=api.pins();
      const result=await execute('image',pin);
      // A successful staging reply can race a click on Stop. A staged
      // asset is never permission to insert after cancellation.
      if (stopping || !result || result.cancelled) return null;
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
    function workPages(r) {
      return r.mode==='structure' ? r.structure_pages ?? r.page_numbers : r.page_numbers;
    }
    function rereadPages(info,r,joinsOnly=false) {
      const plan=r.plan_only, layout=r.mode==='structure', selective=r.mode==='selective';
      const blocked=r.scan && r.protected_pages.length>0;
      const listed=new Set();
      function group(label,pages,warning=false) {
        if (!pages?.length) return;
        const numbers=ranges(pages);
        // Keep long sparse lists from pushing warnings and other groups out of view.
        const long=numbers.length>56;
        const row=tag(long?'details':'div',warning?'ocr-pages warn':'ocr-pages');
        const list=tag('span','',numbers);
        // Small selections and warnings can be inspected without retyping a page.
        if (pages.length<=8) list.dataset.pdfPages=pages.join(',');
        row.append(tag(long?'summary':'strong','',label+' · '+pages.length.toLocaleString()),list);
        info.append(row);
        for (const page of pages) listed.add(page);
      }
      if (!plan) {
        group('Scanned pages without text',r.scan_no_text,true);
        // A join belongs to the preceding page, which may be outside the requested pages.
        if (r.detached_pages?.length) {
          group('Joins removed after these pages',r.detached_pages,true);
          info.append(tag('p','','This avoids joining unrelated text. A listed page may be outside your selection.'));
        }
      }
      if (joinsOnly) return listed;
      if (plan && r.mapping_pages?.length) {
        group('Pages with damaged PDF lettering',r.mapping_pages,true);
        info.append(tag('p','',quantity(r.mapping_words,'word')+' may be replaced with local OCR in the copy. The original words stay available for comparison.'));
      } else if (!plan) {
        group('OCR replaced damaged lettering',r.mapping_recovered,true);
        group('Original lettering retained',r.mapping_retained,true);
      }
      if (plan || !r.scan || r.scan_no_text?.length!==r.pages) {
        const label=layout ? (plan?'Pages for layout and tables':'Pages processed for layout') :
          blocked?'Eligible PDF pages':plan?'PDF pages in plan':r.scan?'Scanned PDF pages':'PDF pages processed';
        group(label,workPages(r));
      }
      group(blocked?'Protected pages':layout || selective?'Protected or sensitive pages skipped':'Protected pages skipped',r.protected_pages,true);
      if (r.protected_pages.length) {
        info.append(tag('p','',r.scan || layout || selective ?
          'Edit history, covered text, redactions or incomplete annotation checks can protect a page.' :
          'Pages with edit history stay protected, even after Undo.'));
      }
      if (layout) {
        const skipped=Object.entries(r.structure_skipped || {});
        for (const [reason,label] of [['sideways','Mostly sideways text'],['unopened','Page unavailable'],['no_readable_words','No readable words']]) {
          group('Skipped · '+label,skipped.filter(([,why])=>why===reason).map(([page])=>Number(page)),true);
        }
      }
      return listed;
    }
    async function reviewReread(params,forClean=false) {
      const result=await execute('reread',{...params,planOnly:true});
      if (!result || result.cancelled) return;
      if (!result.ok) { await display(result); return; }
      const r={mode:params.mode,...result.report};
      if (r.plan_only!==true || r.mode!==params.mode || r.scan!==(params.mode==='scan')) {
        throw new Error('The plan does not match this request. Review the settings again.');
      }
      const layout=params.mode==='structure', selective=params.mode==='selective';
      const blocked=r.scan && r.protected_pages.length>0;
      const canRun=!blocked && r.pages>0 && workPages(r).length>0 && (!selective || r.regions>0);
      const info=tag('div','ocr-plan');
      const title=blocked?'Choose other pages':canRun?'Reread plan':
        layout?'No eligible layout pages':selective?'No regions for selective OCR':'No eligible pages';
      const body=blocked?'A scan cannot replace protected pages. Change the selection to continue.':
        !canRun?'No project was created. Try another mode or page selection.':
        layout?'Local models use existing words to infer layout and tables without OCR. Reading order may change.':
        selective?'Apple Vision reads image regions likely to contain text. Some regions may remain unread.':
        r.scan?'The new project will replace text, links and bookmarks on these pages. Check each scan for missing text.':
        'Studio saves the readings in a new project. The original revision stays available.';
      const selected=params.pages;
      const scope=!selected ? 'All pages' : selected.length===1 ? 'Page '+selected[0] :
        selected.length<=10 ? ranges(selected) : quantity(selected.length,'selected page');
      info.append(pairs([['Mode',rereadModes[params.mode].name],['Requested',scope],
        ['Apple Vision',layout || !r.regions ? null : params.reader==='vision-fast'?'Fast English':params.reader==='vision-detect'?'Detect language':'English'],
        ['Results cache',{reuse:'Reuse',fresh:'Refresh',off:'Off'}[params.cache]],
        [r.scan?'Whole pages':'OCR regions',layout?null:r.regions],
        ['List markers to check',r.scan || layout || selective?null:r.marker_probes]]));
      if (canRun && (layout || selective)) info.append(tag('p','','Save outside the original project. The copy keeps skipped pages.'));
      if (canRun && params.cache!=='off') info.append(tag('p','','The original project may store new readings in its local cache.'));
      if (r.scan && canRun) info.append(tag('p','','The copy keeps the original PDF. Scanning cannot certify redaction.'));
      const pages=rereadPages(info,r);
      if (params.pages) {
        const requested=new Set(params.pages);
        if ([...pages].some(n=>!requested.has(n)) || (r.scan && pages.size!==requested.size)) {
          throw new Error('The plan does not match the selected PDF pages. Review the selection again.');
        }
      }
      if (forClean) {
        const action=canRun?'Continue to Clean…':'Use existing readings…';
        return setup.rereadDialog(title,canRun?body:'No additional readings are planned. Continue with existing text?',
          [['Cancel','cancel'],[action,'run','primary']],info,pages,true);
      }
      const choices=[['Cancel','cancel'],['Change settings…','change']];
      if (canRun) choices.push([layout?'Save new project…':r.scan?'Save scanned copy…':'Create OCR copy…','run','primary']);
      return setup.rereadDialog(title,body,choices,info,pages,true);
    }
    function summary(result) {
      const r=result.report;
      if (result.kind==='doctor' && typeof r.rip_ready==='boolean') {
        const present=yes=>yes?'Installed':'Unavailable';
        return [['PDFium',r.rip_ready?'Loaded':'Unavailable'],['Apple Vision helper',present(r.vision_present)],
          ['Paddle OCR files',r.paddle_assets_present===true?'Present':r.paddle_assets_present===false?'Unavailable':'Unknown'],
          ['Structure models',typeof r.structure_installed==='boolean' ? present(r.structure_installed) : 'Unknown'],
          ['GGUF scorer',present(r.ranker_present)],['GGUF generation engine',present(r.server_present)]];
      }
      if (!result.ok) {
        const review=result.privateReview;
        if (review?.status!=='saved') return [];
        const c=review.counts;
        const outcomes=[['Pages with OCR text',c.recognized],['Pages with partial text',c.partial],
          ['Pages rendered white',c.white_render],['Pages with no text detected',c.no_text],
          ['Pages withheld',c.held],['Pages that could not be read',c.failed]];
        return [['Pages attempted',review.pages],...outcomes.filter(([,n])=>n>0)];
      }
      const copy=[['Sensitive copy',r.sensitive_copy?'Yes':'No'],['Sensitive pages',r.sensitive_page_count]];
      switch(result.kind) {
        case 'import': return [['Pages',r.pages],['Words',r.words],['Blocks',r.blocks],['Findings',r.findings]];
        case 'reread':
          if (r.mode==='structure') return [['Mode',rereadModes.structure.name],['Pages rendered',r.pages_rendered]];
          if (r.mode==='selective') return [['Mode',rereadModes.selective.name],['OCR regions',r.regions],
            ['Pages rendered',r.pages_rendered],['OCR calls',r.recognized],['Words added',r.words_added],['New conflicts',r.new_conflicts]];
          if (r.plan_only) return [['Eligible pages',r.pages],['Protected pages',r.protected],['OCR regions',r.regions],['List marker probes',r.marker_probes]];
          if (r.scan) return [['Pages rendered',r.pages_rendered],['New OCR calls',r.recognized],
            ['OCR cache hits',r.cached],['Prior words replaced',r.words_replaced],['Words in scans',r.words_added]];
          return [['Eligible pages',r.pages],['Protected pages skipped',r.protected],
          ['Eligible OCR regions',r.regions],['List marker probes',r.marker_probes],
          ['Pages rendered',r.pages_rendered],['New OCR calls',r.recognized],['OCR cache hits',r.cached],
          ['PDF words displaced',r.mapping_displaced ?? null],
          ['Marker pages from cache',r.marker_pages_cached],['List markers found',r.list_markers_found],
          ['Words added',r.words_added],['New conflicts',r.new_conflicts]];
        case 'clean':return [['Questions',r.questions],['Open at cleanup',r.open_at_cleanup],
          ['Suggested changes',r.recommended],['Keep original',r.kept],
          ['Human assessment',r.review],['Unresolved spans',r.unresolved],['Model requests',r.requests],
          ['Cached comparisons',r.cached],['Invalid answers',r.invalid_answers],['Abstentions',r.abstentions],
          ['Images',r.images],...copy];
        case 'verify': {
          const print=r.print_summary;
          const empty=print && print.pages===0 && print.ink_measured===0 && print.ink_unmeasured===0 &&
            print.contrasting_ink===0 && print.math_signs===0;
          return [['Edition type',r.proposal?'Proposal':'Export'],['Inventory files',r.files],
          ['Inventory bytes',r.bytes],['Expected receipt digest',r.pinned?'Matched':'Not supplied'],
          ['Project revision',r.project_checked?'Matched':'Not compared'],['Proposed changes',r.proposed_changes],
          ['Source measurement report',!r.print_summary?'Unavailable':r.project_checked?'Counts match project':'Receipt only'],
          ['Pages reporting checks',r.print_summary?.pages ?? null],
          ...(!print || empty ? [] : [
            ['Readings with ink measurements',print.ink_measured],
            ['Readings without ink measurements',print.ink_unmeasured],
            ['Contrasting ink',print.contrasting_ink],
            ['Recovered signs',print.math_signs]
          ]),
          ['Review marks',!r.proposal?null:r.marks_current===true?'Current':r.marks_current===false?'Changed':'Not compared']];
        }
        case 'export':return [['Images',r.images],['Pages needing OCR',r.pages_needing_ocr],...copy];
        default:return [];
      }
    }
    async function display(item=last) {
      if (!item) return;
      const {ok,cancelled,project,edition,kind,report,source,recovery}=item;
      const live=!!item.openedTicket && item.openedTicket===api.pins().project;
      const headers={doctor:'System check',import:'Project created',clean:'Proposed edition saved',
        reread:report.plan_only?'Reread plan':'Reread project saved',
        verify:report.marks_current===false?'Inventory matches · review marks changed':'Edition inventory matches',
        export:'Markdown exported'};
      const review=!ok && !cancelled && kind==='import' && item.privateReview;
      const header=ok?headers[kind]:review?.status==='saved'?'Import stopped · Private review saved':
        kind==='doctor' && report.rip_ready===false?'PDF import unavailable':
        cancelled?'Operation stopped':titles[kind]+' failed';
      const detail=[];
      if (!ok) detail.push(item.message || 'Check the source and destination.');
      if (!ok && !cancelled && kind==='import' && !review && item.privateOCRRetry===true) {
        detail.push('To try reading the visible pages, choose File → Import PDF to… and select Try private OCR. Use a private folder for the results.');
      }
      if (review) {
        if (review.status==='saved') {
          if (!project && !recovery) detail.push('No editable project was created.');
          detail.push('Open REVIEW.txt in the private folder. Compare every page with the PDF before using any text.');
          if (!review.ticket) detail.push('Check the .private-recovery folder beside the selected destination. Studio could not confirm its location.');
        } else if (review.status==='unconfirmed') {
          detail.push('Private files were written, but Studio could not confirm the save. Inspect the .private-recovery folder before retrying.');
        } else if (review.status==='occupied') {
          detail.push('The private review location was unavailable. Check for a previous .private-recovery folder or choose a new name.');
        } else detail.push('Private OCR also failed. Check the destination before retrying.');
      }
      if (ok && item.memory_stop) detail.push('Publication finished despite the request to stop for memory pressure. The next cleanup or export will use one renderer.');
      else if (ok && cancelled) detail.push('The operation finished before it could be stopped.');
      if (kind==='doctor' && typeof report.rip_ready==='boolean') {
        detail.push('Only PDFium reports whether it loaded. The other entries show installation status. No OCR, model or service ran.');
      }
      if (report.sensitive_copy) detail.push('Internal copy only. Covered text or other sensitive material may be visible on '+quantity(report.sensitive_page_count,'page')+'. Check before sharing.');
      if (kind==='import' && ok) detail.push('The project includes the original PDF and unreviewed extraction. Keep it with your working files.');
      if (kind==='clean' && ok) {
        if (Number.isInteger(report.eligible)) {
          const compared = report.fresh_comparisons + report.cached_comparisons;
          const held = report.withheld_keeps + report.withheld_recommendations;
          detail.push(`Completed ${compared} of ${report.eligible} eligible comparisons.`);
          const keep = report.keep_at_cleanup ?? report.human_kept;
          const later = report.later_at_cleanup ?? report.human_deferred;
          if (keep || later) detail.push(`You marked ${keep} to keep and ${later} for later.`);
          if (report.review) {
            const reasons=[];
            if (report.manual_only) reasons.push(`${report.manual_only} reserved for manual review`);
            if (report.inspect_source) reasons.push(`${report.inspect_source} with neither reading confirmed`);
            const why=reasons.length?' including '+reasons.join(' and '):'';
            detail.push(quantity(report.review,'question')+' for human assessment'+why+'.');
          }
          if (held) detail.push(`Both readings were plausible in ${held} cases. Check them against the page.`);
          if (report.pages_needing_ocr) detail.push(quantity(report.pages_needing_ocr,'page')+' still '+(report.pages_needing_ocr===1?'needs':'need')+' OCR.');
        }
        if (report.requests===0) detail.push('No new model comparisons were requested.');
        if (Number.isInteger(report.open_at_cleanup)) {
          const count=report.open_at_cleanup;
          const suggested=report.recommended?', including '+quantity(report.recommended,'suggestion'):'';
          detail.push(count ? quantity(count,'question')+(count===1?' was':' were')+' open at cleanup'+suggested+'.' : 'No open questions at cleanup.');
        }
        detail.push(report.recommended?'Check each suggestion against the PDF. No changes were applied to the project.':'No changes were recommended.');
        if ((!Number.isInteger(report.eligible) && report.review) || (report.unresolved && !report.review)) detail.push('Some readings still need human review.');
      }
      if (kind==='export' && ok) {
        if (report.pages_needing_ocr) detail.push('Some image regions still need OCR. The exported text may be incomplete.');
        for (const [key,label] of [['missing','Missing OCR coverage'],['weak','Weak OCR coverage'],['unmeasured','OCR coverage could not be measured']]) {
          const affected=report.recovery_pages?.[key];
          if (affected?.length) {
            const list=ranges(affected.slice(0,12))+(affected.length>12?'…':'');
            detail.push(label+' after PDF lettering recovery on '+quantity(affected.length,'page')+' ('+list+'). Check the original print.');
          }
        }
        const references=report.uncertain_reference_pages;
        if (references?.length) {
          const list=ranges(references.slice(0,12))+(references.length>12?'…':'');
          const where=references.length===1?'page':'pages';
          detail.push('Check edited table references on PDF '+where+' '+list+'. Raised or lowered digits can run into a date or amount. Compare the Markdown with the PDF.');
        }
        const replacements=report.replacement_character_pages;
        if (replacements?.length) {
          const list=replacements.slice(0,8).join(', ')+(replacements.length>8?'…':'');
          detail.push('The export contains the replacement character (\uFFFD) on '+quantity(replacements.length,'page')+' ('+list+'). Check the text against the PDF.');
        }
        detail.push('Keep the receipt with the project. Check the Markdown and each image before sharing.');
      }
      if (kind==='reread' && ok) {
        if (report.plan_only) detail.push('Plan only. No project was created.');
        else if (!report.pages) detail.push('No pages were eligible. The copy keeps the existing readings.');
        else if (report.mode==='structure') {
          detail.push('Check reading order and tables in the copy. Studio used existing words without OCR.');
        } else {
          if (report.mode==='selective') detail.push('Some images may still need OCR. Check the copy for missing text.');
          if (report.scan) detail.push('The scans replaced the text layer, links and bookmarks on the selected pages in the copy.');
          if (report.scan_no_text?.length) detail.push('Some scans returned no text. Check the original before using this copy.');
          if (report.recognized===0) detail.push(report.cached?'OCR readings came from cache.':'No new OCR readings were requested.');
          if (report.mapping_recovered?.length) detail.push('Check the replacement readings against the printed page. The copy retains the original PDF words for comparison.');
          if (report.mapping_retained?.length) detail.push('Some damaged lettering could not be recovered. Inspect the original pages before relying on them.');
          if (report.new_conflicts) detail.push('Compare conflicting readings with the source PDF.');
        }
      }
      if (kind==='verify' && ok) {
        if (!report.print_summary) detail.push('Source measurement coverage is unknown. This edition did not report it.');
        else if (report.print_summary.ink_unmeasured) detail.push('Some source readings have no ink measurement. Inspect the PDF before relying on them.');
        if (report.marks_current===false) detail.push('The project revision matches, but review marks have changed since publication. Review the current marks and regenerate the proposal before applying changes.');
        if (report.proposal && !report.project_checked) detail.push('To check the proposal and review marks, verify again against the project used for publication.');
        if (report.proposal && report.proposed_changes===0) detail.push('This proposal has no changes to apply.');
        if (item.fromPublication && report.pinned) detail.push('The receipt matches the digest recorded when Studio saved this edition.');
        if (!report.pinned) detail.push('No independent receipt digest was supplied. The inventory was checked against the included receipt.');
        detail.push('Verification checks file integrity. Check source accuracy and sensitive content separately.');
      }
      if (recovery) detail.push('A folder exists at the destination. Studio could not confirm its contents. Inspect it in Finder before opening it separately.');
      if (!ok && project) detail.push('A project exists at the destination. Open it to check what was saved.');
      if (!ok && edition) detail.push('An output folder exists. Check its receipt before using it.');
      if (edition) detail.push(edition.name);
      else if (project) detail.push(project.name);
      const info=tag('div');
      if (ok && report.receipt_blake3) {
        const label=kind==='verify'?'Receipt digest (BLAKE3)':'Receipt digest at publication (BLAKE3)';
        const field=tag('label','receipt-digest',label);
        const value=tag('input');
        value.readOnly=true;
        value.spellcheck=false;
        value.value=report.receipt_blake3;
        // WebKit can apply its default caret placement after the first focus.
        // Own the primary press, but leave the native context menu alone.
        value.addEventListener('mousedown',e=>{
          if (e.button!==0 || e.ctrlKey) return;
          e.preventDefault();
          value.focus();
          value.select();
        });
        value.addEventListener('focus',()=>value.select());
        value.addEventListener('click',()=>value.select());
        field.append(value);
        info.append(field);
      }
      info.append(pairs([...summary(item),['Elapsed',time(item.elapsed)]]));
      const showJoins=kind==='clean' && ok && report.detached_pages?.length>0;
      const pages=ok && (kind==='reread' || showJoins) ? rereadPages(info,report,showJoins) : null;
      const actions=[['Done','done']];
      if (review?.ticket) actions.push(['Show private files in Finder','private']);
      if (recovery && edition) actions.push(['Show project folder','recover']);
      if (edition || project || recovery) actions.push([recovery && edition?'Show edition folder':'Show in Finder','show']);
      if (edition) actions.push(['Verify','verify']);
      if (project && !live) actions.push([ok && kind==='clean'?'Review':'Open project','open','primary']);
      const answer=kind==='reread' || showJoins ?
        await setup.rereadDialog(header,detail.join('\n\n'),actions,info,project && !report.plan_only ? pages : null,false) :
        await dialog(header,detail.join('\n\n'),actions,info,d=>{
          // Keep Done as the first action. Shift-Tab selects the receipt for copying.
          if (!info.querySelector('.receipt-digest')) return;
          const done=d.querySelector('footer button');
          done.autofocus=true;
          return done;
        });
      if (answer?.page || answer==='open') {
        // Navigate the already verified live copy without reloading an older
        // revision. Reopening from anywhere else still checks its saved ticket.
        if (live && answer.page) return api.openPage(answer.page);
        const opened=await api.open(project,answer==='open' && ok && kind==='clean',
          answer.page?{page:answer.page}:{});
        if (opened && (kind==='reread' || showJoins)) item.openedTicket=api.pins().project;
        return opened;
      }
      if (answer==='private') return call('reveal',{ticket:review.ticket});
      if (answer==='recover') return call('reveal',{ticket:recovery.ticket});
      if (answer==='show') return call('reveal',{ticket:(edition||project||recovery).ticket});
      if (answer==='verify') {
        // A combined clean publishes against its new OCR project, not the parent.
        const publicationSource=ok ? project?.ticket || source : undefined;
        const check={ticket:edition.ticket};
        if (ok) {
          check.digest=report.receipt_blake3;
          if (publicationSource) check.publicationSource=publicationSource;
        }
        const saved=await execute('verify',check);
        if (saved) await display({...saved,source,fromPublication:ok});
      }
    }
    async function checkTools() {
      // Inventory verifies installed models. A successful inference still
      // depends on the engine being able to load the selected files.
      window.studioSetup.structureInstalled=undefined;
      paddleAssets=undefined;
      const result=await execute('doctor',{});
      if (result?.ok && !result.cancelled && !stopping) paddleAssets=result.report?.paddle_assets_present;
      const installed=result?.report?.structure_installed;
      if (!result?.cancelled && typeof installed==='boolean') {
        window.studioSetup.structureInstalled=installed;
      }
      return result;
    }
    async function canOfferReread() {
      if (typeof window.studioSetup.structureInstalled==='boolean') return true;
      try {
        const check=await checkTools();
        if (check?.cancelled) return false;
      } catch {
        // OCR is independent of structure models.
        notice('Could not check layout models. Run System check to try again.',true);
      }
      return true;
    }
    async function run(kind,item) {
      if (current) return;
      if (kind==='models') {
        await setup.configure();
        return paintModel();
      }
      if (kind==='result') return display();
      if (kind==='doctor') {
        const check=await checkTools();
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
        if (kind==='reread' && !await canOfferReread()) return;
        const resume=savedReread && savedReread.project===params.project && savedReread.revision===params.revision;
        const rereadOptions=resume ? {...savedReread.options} : {};
        let options=await setup.choose(kind,kind==='reread'?{...info,rereadOptions}:info);
        if (kind==='export' && options==='reread') {
          kind='reread';
          if (!await canOfferReread()) return;
          options=await setup.choose(kind,{...info,rereadOptions});
        }
        paintModel();
        if (kind==='reread') {
          while (options) {
            // Store only submitted choices. A plan is always recomputed.
            savedReread={project:params.project,revision:params.revision,options:{...rereadOptions}};
            const decision=await reviewReread({...params,...options});
            if (decision==='run' || decision?.page) {
              const currentPin=api.pins();
              if (params.project!==currentPin.project || params.revision!==currentPin.revision) {
                throw new Error('The project changed. Refresh and check the plan again.');
              }
              if (decision.page) {
                if (await api.openPage(decision.page,{source:true})) {
                  notice('Open Reread to resume with these pages and settings.');
                }
                return;
              }
              break;
            }
            if (decision!=='change') return;
            options=await setup.choose(kind,{...info,rereadOptions});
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
          // Focused estimates cannot predict mapping recoveries in broader modes.
          if (params.mode==='all' || params.mode==='missing') {
            const decision=await reviewReread({project:params.project,revision:params.revision,
              mode:params.mode,reader:params.reader,cache:params.cache || 'reuse'},true);
            if (decision?.page) {
              await api.openPage(decision.page,{source:true});
              return;
            }
            if (decision!=='run') return;
            const pin=api.pins();
            if (pin.project!==params.project || pin.revision!==params.revision) {
              throw new Error('The project changed. Refresh and check the plan again.');
            }
          }
          const plan=await api.plan();
          if (plan.revision!==params.revision) throw new Error('Review changed. Refresh before cleaning.');
          params.marks=plan.mark_revision;
        }
      }
      let result=await execute(kind,params);
      if (!result) return;
      if (kind==='import' && (stopping || result.cancelled)) {
        // The native job may already have finished while its message was
        // queued. A late Stop must not open a PDF or offer a private ticket.
        result={...result,cancelled:true};
        const status=result.privateReview?.status;
        if (status==='saved' || status==='unconfirmed') {
          const saved=status==='saved'?'Private files were saved before Studio could stop.':
            'Private files were written, but Studio could not confirm the save.';
          result.message=saved+' Check the .private-recovery folder for sensitive files before retrying.';
        }
        delete result.privateReview;
      }
      if (kind==='reread' && result.ok) savedReread=null;
      remember(result,params.project);
      if (kind==='import' && result.ok && !result.cancelled && result.project) {
        const opened=await api.open(result.project,false);
        if (opened) {
          const {pages,words}=result.report;
          const gap=ocrGap();
          const imported=quantity(pages,'page')+' imported';
          if (gap) {
            const text=words===0?'No words extracted. ':'';
            notice(`${imported}. ${text}${gap}. Choose Reread to use Apple Vision, then open the new project.`,true);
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
    return {run,stage,checkHeld,heldReaders,paddleAssets:()=>paddleAssets,progress,cancel,ocrGap,active:()=>current,
      forgetReread(){ savedReread=null; },clear(){
      last=null; $('resultLink').hidden=true;
    }};
  };
})();
