(function () {
  'use strict';
  const {$,call,tag,notice,error,dialog,quantity,pairs}=studioUI;
  const titles={import:'Import PDF',reread:'Read with OCR',clean:'Clean with AI',
    verify:'Verify edition',export:'Export Markdown',image:'Stage image'};
  const labels={import:'Preparing import',reread:'Planning reread',clean:'Preparing proposal',
    verify:'Checking edition inventory',export:'Preparing export',image:'Selecting or staging image'};
  const phases={read:'Reading PDF',reread:'Checking regions and list markers',prepare:'Preparing comparisons',
    connect:'Preparing model',compare:'Comparing readings',publish:'Writing edition'};
  window.studioRuns=function (api) {
    let current=null, last=null, started=0, interval=0, stopping=false;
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
      let record;
      try { record=JSON.parse(e.record); } catch {return;}
      const {phase,done,total,pages,page}=record;
      const max=total??pages, value=done??page;
      $('phase').textContent=phases[phase]||labels[current];
      if (Number.isFinite(value) && max>0) {
        $('jobMeter').max=max; $('jobMeter').value=value;
        $('step').textContent=value+' / '+max;
      } else $('jobMeter').removeAttribute('value');
    }
    function start(kind) {
      current=kind; stopping=false; started=performance.now();
      $('step').textContent='';
      $('phase').textContent=labels[kind];
      $('jobMeter').removeAttribute('value');
      $('progress').hidden=false;
      const stop=$('progress').querySelector('button');
      stop.disabled=false;
      interval=setInterval(()=>{
        if (!$('jobMeter').hasAttribute('value')) $('step').textContent=time(performance.now()-started);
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
    function summary(result) {
      if (!result.ok) return [];
      const r=result.report;
      const copy=[['Sensitive copy',r.sensitive_copy?'Yes':'No'],['Affected pages',r.sensitive_page_count]];
      switch(result.kind) {
        case 'import': return [['Pages',r.pages],['Words',r.words],['Blocks',r.blocks],['Findings',r.findings]];
        case 'reread':return [['Eligible pages',r.pages],['Protected pages skipped',r.protected],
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
      const headers={import:'Project created',clean:'Proposed edition saved',
        reread:report.plan_only?'Reread plan':'Reread project saved',
        verify:report.marks_current===false?'Inventory matches · review marks changed':'Edition inventory matches',
        export:'Markdown exported'};
      const header=ok?headers[kind]:cancelled?'Operation stopped':'Could not finish '+titles[kind].toLowerCase();
      const detail=[];
      if (!ok) detail.push(item.message || 'Check the source and destination.');
      if (ok && cancelled) detail.push('The operation finished before it could be stopped.');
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
        let options=await setup.choose(kind,info);
        if (kind==='export' && options==='reread') {
          // Stay in the same workspace change and keep the original revision pin.
          kind='reread';
          options=await setup.choose(kind,info);
        }
        paintModel();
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
    return {run,stage,progress,cancel,ocrGap,active:()=>current,clear(){
      last=null; $('resultLink').hidden=true;
    }};
  };
})();
