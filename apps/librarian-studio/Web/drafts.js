(function () {
  'use strict';
  const {tag,call,error,confirm,dialog,notice}=studioUI;

  function describe(draft) {
    const body=tag('div','draft-fields');
    const values={...draft.fields};
    const labels={originalRole:'Original role',stagedDigest:'Staged image',x:'X',y:'Y'};
    const order=['text','role','originalRole','level','order','x','y','width','height'];
    if (draft.bbox) values.placement=draft.bbox;
    if (draft.cell) values.cell=draft.cell;
    for (const field of [...order,...Object.keys(values).filter(key=>!order.includes(key)).sort()]) {
      const value=values[field];
      if (value==null) continue;
      if (field==='originalRole' && value===values.role) continue;
      const wide=['text','stagedDigest','placement','cell'].includes(field);
      const row=tag('label',wide?'wide':'',labels[field] || studioUI.human(field));
      const input=tag('textarea');
      input.value=typeof value==='object'?JSON.stringify(value,null,2):String(value);
      input.readOnly=true;
      input.rows=wide ? Math.max(2,Math.min(6,Math.max(input.value.split('\n').length,Math.ceil(input.value.length/44)))) : 1;
      row.append(input);
      body.append(row);
    }
    return body;
  }

  window.studioDrafts=function (api) {
    let count=0;
    function changed(dirty,draft,pins=api.pin()) {
      if (!pins.project) return Promise.resolve();
      return call('dirty',{...pins,value:dirty,draft:draft||null});
    }
    function start(total) { count=total || 0; }
    async function keep(pins) {
      count=await call('retainDraft',pins);
    }
    async function forget(key) {
      count=await call('discardDraft',{key});
    }

    async function reconcile(draft) {
      const choice=await dialog('Check the last save',
        'The project must reopen before further edits. Compare these fields with the saved revision. A retained draft stays in memory until you discard it or quit.',
        [['Cancel',null],['Discard and reopen','discard','danger'],['Keep draft and reopen','keep','primary']],
        describe(draft));
      return choice;
    }

    async function recover(index=0) {
      for (;;) {
        const entry=await call('recover',{index});
        if (!entry) { count=0; return notice('No drafts are waiting for recovery.'); }
        const {key,project,revision,draft}=entry;
        count=entry.count;
        const canRestore=entry.matches && api.ready(revision);
        const button=canRestore?(draft.kind==='insert'?'Edit insertion':'Restore fields'):'Open saved project';
        const options=[['Close',null],['Discard','discard','danger']];
        if (count>1) options.push(['Next','next']);
        if (!entry.here || canRestore || api.stale()) options.push([button,'open','primary']);
        const prompt=(index+1)+' of '+count+' · '+project.name+' · page '+draft.page+
          (draft.kind==='block'?' · '+draft.id:' · inserted text')+'\nRevision '+revision.slice(0,12)+'\n\n'+
          (canRestore?'Check the fields before saving. Nothing is committed automatically.':
            entry.here?'The original revision is unavailable. Copy the values you need.':'Reopen the project to check the saved revision.');
        const answer=await dialog('Recover draft',prompt,options,describe(draft));
        if (answer==='next') { index=(index+1)%count; continue; }
        if (answer==='discard') {
          if (!await confirm('Discard this draft?','This removes the in-memory copy. Saved revisions stay unchanged.','Discard draft',true)) continue;
          await forget(key);
          if (!count) return notice('Draft discarded.');
          index=Math.min(index,count-1);
          continue;
        }
        if (answer!=='open') return;
        if (!canRestore) {
          if (!await api.open(project)) return;
          continue;
        }
        if (await api.restore(draft,revision)) {
          await forget(key);
          if (draft.kind==='block') notice('Draft restored. Check it before saving.');
        }
        return;
      }
    }

    // Preserve the same block id and geometry in case the worker lost its
    // acknowledgement. Never submit a second write without a fresh action.
    async function add(draft) {
      const pins=api.pin();
      const label=tag('label','draft-input','Text');
      const input=tag('textarea'); input.spellcheck=false; input.dir='auto'; label.append(input);
      input.value=draft.fields.text;
      function capture() {
        draft.fields.text=input.value;
        return changed(input.value.length>0,draft,pins);
      }
      input.oninput=()=>capture().catch(error);
      if (input.value) await capture();
      let prompt='Create a paragraph at the selected location.';
      for (;;) {
        const action=await dialog('Add text',prompt,
          [['Cancel',false],['Insert',true,'primary']],label);
        if (!action) {
          if (input.value && !await confirm('Discard this insertion?','This text has not been added.','Discard text',true)) continue;
          await changed(false,null,pins);
          return false;
        }
        if (!input.value.trim()) { prompt='Enter some text to insert a paragraph.'; continue; }
        if (input.value.includes('\0') || new TextEncoder().encode(input.value).length>1048576) {
          prompt='Text must fit 1 MiB and contain no null characters.'; continue;
        }
        await capture();
        const {id,page,bbox}=draft;
        try {
          if (!await api.commit({op:'insert_text',id,page,bbox,text:input.value},pins)) continue;
        }
        catch (e) {
          if (api.stale()) {
            await keep(pins);
            notice('Insertion held in Recover drafts. Reopen the project to check the save.',true);
            return false;
          }
          prompt=e?.message || 'Could not save. Check the project and try again.';
          continue;
        }
        await changed(false,null,pins);
        return true;
      }
    }
    return {start,changed,reconcile,recover,add,count:()=>count};
  };
})();
