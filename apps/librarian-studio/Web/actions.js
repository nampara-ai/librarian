(function () {
  'use strict';
  const $ = id => document.getElementById(id);
  const icon = window.studioIcon;
  function tag(kind, cls, text) {
    const el = document.createElement(kind);
    if (cls) el.className = cls;
    if (text !== undefined && text !== null) el.textContent = text;
    return el;
  }
  function button(name, glyph, click, cls='') {
    const el = tag('button',cls);
    if (glyph) el.append(icon(glyph));
    if (name) el.append(tag('span','',name));
    el.type = 'button';
    el.addEventListener('click',click);
    return el;
  }
  function human(s) {
    return String(s ?? '').replaceAll('_',' ').replace(/^./, c => c.toUpperCase());
  }
  // Display units only. Do not feed a rounded label back into an edit.
  function points(value, input) {
    const units = Math.round(value * 1000);
    const rounded = units / 1000;
    if (input && (rounded > Number(input.max) ||
        (value < Number(input.min) && rounded >= Number(input.min)))) {
      return String((units - 1) / 1000);
    }
    return String(rounded);
  }
  function quantity(n, word) {
    return Number(n).toLocaleString() + ' ' + word + (n===1?'':'s');
  }
  function active(el, on) {
    el.classList.toggle('sel',!!on);
    el.setAttribute('aria-pressed',String(!!on));
  }
  async function call(op, params={}) {
    return window.webkit.messageHandlers.studio.postMessage({...params,op});
  }
  document.querySelectorAll('[data-icon]').forEach(el => {
    const size = el.closest('.brand') ? 22 : el.closest('#rail') ? 19 : 16;
    if (el.title && !el.textContent.trim()) el.setAttribute('aria-label',el.title);
    el.prepend(icon(el.dataset.icon,size));
  });

  let timer;
  function notice(message, warn=false) {
    const el = $('message');
    el.textContent = message;
    el.classList.toggle('warning',warn);
    el.hidden = false;
    window.clearTimeout(timer);
    timer = window.setTimeout(()=>{el.hidden=true;},warn?8200:3800);
  }
  $('message').onclick = () => { $('message').hidden=true; };
  const error = e => {
    if (e?.name !== 'AbortError') notice(e?.message || String(e || 'The operation could not finish.'),true);
  };

  const popup = $('menu');
  let menuSource;
  function dismiss(restore=false) {
    if (popup.hidden) return;
    popup.hidden = true;
    popup.replaceChildren();
    if (restore) menuSource?.focus();
    menuSource = null;
  }
  function menu(anchor, list) {
    if (menuSource === anchor) return dismiss(true);
    dismiss();
    menuSource = anchor;
    const rect = anchor.getBoundingClientRect();
    for (const entry of list) {
      if (!entry) { popup.append(tag('hr')); continue; }
      const [label,glyph,fn,key,disabled] = entry;
      const item = button(label,glyph,()=>{ dismiss(); fn(); });
      if (key) item.append(tag('kbd','',key));
      item.disabled = !!disabled;
      item.setAttribute('role','menuitem');
      popup.append(item);
    }
    popup.hidden=false;
    const x = Math.min(rect.x,window.innerWidth - popup.offsetWidth - 12);
    const y = rect.bottom + popup.offsetHeight + 10 > window.innerHeight
      ? rect.top - popup.offsetHeight - 6 : rect.bottom + 6;
    popup.style.left = Math.max(6,x) + 'px';
    popup.style.top = Math.max(6,y) + 'px';
    popup.querySelector('button:enabled')?.focus();
  }
  document.addEventListener('pointerdown',e=>{
    if (!popup.contains(e.target) && !menuSource?.contains(e.target)) dismiss();
  },true);
  window.addEventListener('resize',()=>dismiss());
  popup.addEventListener('keydown',e=>{
    if (e.key==='Escape'||e.key==='Tab') { e.stopPropagation(); dismiss(true); return; }
    if (!['ArrowUp','ArrowDown'].includes(e.key)) return;
    e.preventDefault(); e.stopPropagation();
    const all = Array.from(popup.querySelectorAll('button:enabled'));
    const i = all.indexOf(document.activeElement);
    all[(i+(e.key==='ArrowDown'?1:-1)+all.length)%all.length]?.focus();
  });
  function dialog(title,body,actions,extra,prepare) {
    dismiss();
    const d=tag('dialog','panel');
    const section=tag('section');
    d.setAttribute('aria-label',title);
    section.append(tag('h2','',title));
    if (body) section.append(tag('p','',body));
    if (extra) section.append(extra);
    const foot=tag('footer');
    d.append(section,foot);
    return new Promise(resolve=>{
      const close = id => { d.close(); d.remove(); resolve(id); };
      for (const [label,id,cls] of actions) {
        if (label===null) { foot.append(tag('span','spacer')); continue; }
        foot.append(button(label,null,()=>close(id),cls));
      }
      d.addEventListener('cancel',e=>{e.preventDefault();close(null);});
      const focus=prepare?.(d,close) || d.querySelector('textarea, input');
      document.body.append(d);
      d.showModal();
      focus?.focus();
    });
  }
  async function confirm(title,body,yes='Continue',danger=false) {
    return (await dialog(title,body,[['Cancel',false],[yes,true,danger?'danger':'primary']])) === true;
  }
  function pairs(rows) {
    const node=tag('dl');
    for (const [label,value] of rows) {
      if (value == null) continue;
      node.append(tag('dt','',label),tag('dd','',typeof value==='number'?value.toLocaleString():String(value)));
    }
    return node;
  }

  // Keep only a bounded number of source frames. Never use a frame from another window or project.
  function frames(load) {
    let size=0, epoch=0;
    const cache=new Map(), pending=new Map();
    function reset() { cache.clear(); pending.clear(); size=0; epoch++; }
    function fetch(project,page,width) {
      const key=[project,page,width].join('/');
      if (cache.has(key)) {
        const data=cache.get(key);
        cache.delete(key); cache.set(key,data);
        return Promise.resolve(data);
      }
      if (pending.has(key)) return pending.get(key);
      const token=epoch;
      const task=load(page,width).then(data=>{
        if (token!==epoch) throw new DOMException('Document changed','AbortError');
        const length=data.png.length;
        if (length<12582912) {
          cache.set(key,data); size+=length;
          while (size>16777216 || cache.size>36) {
            const oldest=cache.keys().next().value;
            size-=cache.get(oldest).png.length;
            cache.delete(oldest);
          }
        }
        return data;
      }).finally(()=>{ if (pending.get(key)===task) pending.delete(key); });
      pending.set(key,task);
      return task;
    }
    return {fetch,reset};
  }
  function imageURI(data) {
    if (typeof data?.png !== 'string' || !data.png.startsWith('iVBORw0KGgo')) throw new Error('Preview is not a PNG.');
    return 'data:image/png;base64,'+data.png;
  }
  window.studioUI = {$,tag,button,human,quantity,points,icon,active,call,notice,error,dialog,confirm,pairs,menu,dismiss,frames,imageURI};
})();
