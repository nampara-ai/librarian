(function () {
  'use strict';
  const {tag,button,notice,error,imageURI,points} = studioUI;
  const clip = (n,a,b) => Math.max(a, Math.min(n,b));
  const sides = ['nw','n','ne','e','se','s','sw','w'];
  const different = (a,b) => !a || !b || ['x','y','w','h'].some(k => Math.abs(a[k]-b[k])>.01);
  const area = r => r.w*r.h;
  const roleVisible = b => !b.removed && b.role!=='hidden' && ['content','index','contents','divider','running'].includes(b.layer);
  const contains = (r,p) => p.x>=r.x && p.y>=r.y && p.x<=r.x+r.w && p.y<=r.y+r.h;
  function fromEdges(base,x,y,right,bottom) {
    // Recomputing an unchanged size as (x + width) - x can lose precision.
    return {x,y,
      w:x===base.x && right===base.x+base.w ? base.w : right-x,
      h:y===base.y && bottom===base.y+base.h ? base.h : bottom-y};
  }
  function clipped(r,w,h) {
    if (!r) return null;
    const x=clip(r.x,0,w), y=clip(r.y,0,h);
    const right=clip(r.x+r.w,0,w), bottom=clip(r.y+r.h,0,h);
    return right>x && bottom>y ? fromEdges(r,x,y,right,bottom) : null;
  }
  function bounds(boxes) {
    let x=Infinity,y=Infinity,r=-Infinity,b=-Infinity;
    for (const box of boxes) {
      if (!box) continue;
      x=Math.min(x,box.x); y=Math.min(y,box.y);
      r=Math.max(r,box.x+box.w); b=Math.max(b,box.y+box.h);
    }
    return r>x && b>y ? {x,y,w:r-x,h:b-y} : null;
  }

  window.studioPaper = function (root,api) {
    const bed=tag('div','bed'), paper=tag('div','sheet'), scan=tag('img','scan');
    const art=tag('div','artwork'), overlay=tag('div','outlines'), hints=tag('div','evidence');
    const hover=tag('div','tracking'), box=tag('div','selection');
    const badge=tag('span','coordinates'), waiting=tag('div','scan-note');
    const cropBar=tag('div','paper-prompt');
    let cropEditor=null;
    for (const target of [root,cropBar]) target.addEventListener('keydown',e=>cropEditor?.keydown(e));
    function closeBar() {
      cropEditor=null;
      cropBar.hidden=true;
      cropBar.className='paper-prompt';
      cropBar.replaceChildren();
    }
    const slot=root.parentElement;
    const lens=tag('div','source-strip'), lensLabel=tag('span','strip-label');
    const windowBox=tag('div','strip-window'), detail=tag('img','strip-image');
    const focusMark=tag('div','strip-target');
    detail.alt='Magnified detail from the source PDF';
    detail.draggable=false;
    windowBox.append(detail,focusMark);
    lens.append(lensLabel,windowBox);
    root.after(lens);
    slot.append(cropBar,waiting);
    scan.alt='Original PDF page';
    scan.draggable=false;
    paper.append(scan,art,overlay,hints,hover,box);
    box.append(badge);
    for (const side of sides) {
      const grip=tag('div','grip '+side);
      grip.dataset.side=side; box.append(grip);
    }
    root.replaceChildren(bed);
    bed.append(paper);
    let page, selected, live=[], mode='edit', tool='cursor', zoom='fit', locked=false;
    let visible=false, crop=null, draw=null, outlined=true, hold=false, drag=null;
    let selectedCell=null, linkedCells=null, markers=null, seq=0, frame=0, resolution=0, zoomFactor=1, delay, ink, firstFrame;
    hide();

    function hide() {
      seq++; frame++;
      clearTimeout(delay);
      page=ink=null; selected=null; selectedCell=linkedCells=null; markers=null; live=[];
      crop=draw=drag=null;
      visible=false;
      firstFrame=null;
      lens.hidden=true; detail.removeAttribute('src');
      closeBar();
      hover.hidden=box.hidden=paper.hidden=waiting.hidden=true;
      scan.removeAttribute('src'); art.replaceChildren(); overlay.replaceChildren(); hints.replaceChildren();
    }
    function ratio(r,el) {
      const s=el.style;
      s.left=r.x/page.width*100+'%'; s.top=r.y/page.height*100+'%';
      s.width=r.w/page.width*100+'%'; s.height=r.h/page.height*100+'%';
    }
    function layer(parent,cls,rect) {
      const el=tag('div',cls);
      ratio(rect,el);
      parent.append(el);
      return el;
    }
    function wordBoxes(indices) { return (indices || []).map(i=>page.words?.[i]?.bbox).filter(Boolean); }
    function original(b) {
      if (page.source_boxes && Object.hasOwn(page.source_boxes,b.id)) return page.source_boxes[b.id];
      if (b.id.startsWith('user-')) return null;
      return b.crop ?? bounds(wordBoxes(b.words)) ?? b.bbox;
    }
    function put(r) {
      const bounds=paper.getBoundingClientRect();
      return {x:clip((r.clientX-bounds.left)/bounds.width*page.width,0,page.width),
              y:clip((r.clientY-bounds.top)/bounds.height*page.height,0,page.height)};
    }
    function setStatus(value) {
      waiting.hidden=!value;
      waiting.textContent=value || '';
    }
    function showRect(rect) {
      const r=clipped(rect,page.width,page.height);
      if (!r) return;
      const f=paper.getBoundingClientRect(), view=root.getBoundingClientRect();
      const x=f.left+(r.x+r.w/2)*f.width/page.width, y=f.top+(r.y+r.h/2)*f.height/page.height;
      const mx=Math.min(view.width*.42,r.w*f.width/page.width/2+20);
      const my=Math.min(view.height*.42,r.h*f.height/page.height/2+20);
      if (x<view.left+mx || x>view.right-mx) root.scrollLeft+=x-view.left-view.width/2;
      if (y<view.top+my || y>view.bottom-my) root.scrollTop+=y-view.top-view.height/2;
    }
    function zoomAt(value,anchor) {
      if (!page || !root.clientWidth || !root.clientHeight) return;
      const f=paper.getBoundingClientRect();
      const r=root.getBoundingClientRect();
      const x=anchor?.clientX ?? r.left+r.width/2, y=anchor?.clientY ?? r.top+r.height/2;
      const px=(x-f.left)/(f.width||1), py=(y-f.top)/(f.height||1);
      zoom=value;
      const maxW=Math.max(120,r.width-60), maxH=Math.max(120,r.height-52);
      const fitW=maxW/page.width, fitH=maxH/page.height;
      const raw=value==='fit' ? Math.min(fitW,fitH) : value==='width' ? fitW : value;
      const scale=Math.min(16000/Math.max(page.width,page.height),Math.max(.0001,raw));
      zoomFactor=scale;
      const w=Math.max(1,Math.round(page.width*scale));
      const h=Math.max(1,Math.round(page.height*scale));
      bed.style.setProperty('--sheet-w',w+'px');
      bed.style.setProperty('--sheet-h',h+'px');
      if (value==='fit') root.scrollTo(0,0);
      else if (f.width && f.height) {
        const after=paper.getBoundingClientRect();
        root.scrollLeft+=after.left+px*after.width-x;
        root.scrollTop+=after.top+py*after.height-y;
      }
      api.zoom(Math.round(scale*100),zoom);
      updateResolution();
    }
    function changeZoom(type) {
      if (type==='in' || type==='out') zoomAt(clip(zoomFactor*(type==='in'?1.25:.8),.15,6));
      else zoomAt(type);
    }
    const ro=new ResizeObserver(()=>{
      if (page && root.clientWidth) { zoomAt(zoom); evidenceStrip(); }
    });
    ro.observe(root);
    root.addEventListener('wheel',e=>{
      if (!page || !(e.metaKey||e.ctrlKey)) return;
      e.preventDefault();
      const d=clip(e.deltaY,-60,60);
      zoomAt(clip(zoomFactor*Math.exp(-d*.006),.15,6),e);
    },{passive:false});

    function updateResolution() {
      if (!visible) return;
      const width=clip(Math.ceil(paper.clientWidth*window.devicePixelRatio/320)*320,1280,3200);
      if (width<=resolution) return;
      clearTimeout(delay);
      delay=setTimeout(()=>fetchFrame(width),150);
    }
    async function fetchFrame(width) {
      const token=++frame, n=page.page.page;
      try {
        const data=await api.frame(n,width);
        if (token!==frame) return;
        if (data.page!==n || !data.info?.frame_width_px) throw new Error('Wrong page preview.');
        const image=new Image();
        image.src=imageURI(data);
        await image.decode();
        if (token!==frame) return;
        resolution=width;
        ink=window.studioInk(page,image);
        scan.src=image.src;
        scan.alt='Source page '+n;
        visible=true;
        setStatus('');
        highlight();
        renderArt();
      } catch (e) {
        if (frame!==token || e?.name==='AbortError') return;
        if (!visible && width>800) return fetchFrame(Math.floor(width/2));
        if (!visible) setStatus('Preview unavailable. Refresh to try again.');
        else notice('Showing the last available resolution.',true);
      }
    }
    // The PDF remains the reference. The working layer sketches the revised placements.
    let printedGrids=new Set();
    function needsProjection(b) {
      if (b.layer==='evidence' || b.layer==='background') return false;
      const region=original(b);
      if (b.edited && !b.removed && b.role==='table' && printedGrids.has(b.id) &&
          page.source_boxes && Object.hasOwn(page.source_boxes,b.id) &&
          region && ['x','y','w','h'].every(k => region[k]===b.bbox[k])) return false;
      return b.edited || b.removed || !region || different(region,b.bbox);
    }
    const projectedCellLimit=800;
    let gridPage=-1, tableGrids=new WeakMap();
    function validTrack(start,span,count) {
      return Number.isSafeInteger(count) && Number.isSafeInteger(start) && start>=0 &&
        Number.isSafeInteger(span) && span>0 && start<=count-span;
    }
    // Boxes may describe only ink. Bracket each cut with the closest ink on
    // either side. A spanning cell contributes only at its two outer edges.
    function tableCuts(b,source,index,span,count,pos,size) {
      if (!Number.isSafeInteger(count) || count<2 || count>projectedCellLimit ||
          count>b.cells.length || !source) return null;
      const origin=source[pos], length=source[size], end=origin+length;
      if (![origin,length,end].every(Number.isFinite) || end<=origin) return null;
      // Source coordinates are f32. Allow rounding at a shared rule.
      const epsilon=4*2**-23*Math.max(1,Math.abs(origin),Math.abs(end));
      const trailing=new Array(count+1).fill(-Infinity), leading=new Array(count+1).fill(Infinity);
      for (const c of b.cells) {
        const first=c[index], n=c[span]??1;
        if (!validTrack(first,n,count)) return null;
        const r=c.bbox;
        if (!r || !r.w || !r.h) continue;
        const a=r[pos], z=a+r[size];
        if (!Number.isFinite(a) || !Number.isFinite(z) || z<=a || a<origin-epsilon || z>end+epsilon) return null;
        leading[first]=Math.min(leading[first],a);
        trailing[first+n]=Math.max(trailing[first+n],z);
      }
      const cuts=[0];
      for (let i=1;i<count;i++) {
        const left=trailing[i], right=leading[i];
        if (!Number.isFinite(left) || !Number.isFinite(right) || left>right+epsilon) return null;
        const cut=((left-origin)+(right-left)/2)/length;
        if (!(cut>cuts[i-1] && cut<1)) return null;
        cuts.push(cut);
      }
      cuts.push(1);
      return cuts;
    }
    function tableGrid(b) {
      if (gridPage!==seq) { gridPage=seq; tableGrids=new WeakMap(); }
      if (!tableGrids.has(b)) {
        const source=page.source_boxes?.[b.id];
        // Never infer from a truncated table. Null cuts mean equal tracks
        // on that axis; a null grid keeps the original source rectangles.
        const bounded=b.cells.length<=projectedCellLimit;
        tableGrids.set(b,needsProjection(b)?{
          x:bounded && tableCuts(b,source,'col','colspan',b.cols,'x','w'),
          y:bounded && tableCuts(b,source,'row','rowspan',b.rows,'y','h')
        }:null);
      }
      return tableGrids.get(b);
    }
    function cellRect(b,c) {
      const grid=mode==='edit' && tableGrid(b);
      if (!grid) return c.bbox;
      const r=b.bbox, cols=c.colspan??1, rows=c.rowspan??1;
      if (!validTrack(c.col,cols,b.cols) || !validTrack(c.row,rows,b.rows)) return {x:r.x,y:r.y,w:0,h:0};
      const x=i=>r.x+r.w*(grid.x?grid.x[i]:i/b.cols);
      const y=i=>r.y+r.h*(grid.y?grid.y[i]:i/b.rows);
      const left=x(c.col), top=y(c.row);
      return {x:left,y:top,w:x(c.col+cols)-left,h:y(c.row+rows)-top};
    }
    // Use the cell's page words, never the movable grid or the edited reading.
    // Only the original frame may supply pixels for a reference comparison.
    async function referenceDetail(model,block,cell) {
      const {row,col,words}=cell, {width,height}=model;
      const current=()=>page===model && selected===block && selectedCell?.row===row &&
        selectedCell?.col===col && !crop && !draw && !drag;
      if (!current() || !block.cells.includes(cell) || !Array.isArray(words) || !words.length ||
          words.length>512 || ![width,height].every(n=>Number.isFinite(n) && n>0)) return null;
      const boxes=[];
      for (const i of words) {
        const r=model.words?.[i]?.bbox;
        if (!Number.isSafeInteger(i) || i<0 || !r || ![r.x,r.y,r.w,r.h].every(Number.isFinite) ||
            r.x<0 || r.y<0 || r.w<=0 || r.h<=0 || r.x+r.w>width+.01 || r.y+r.h>height+.01) return null;
        boxes.push(r);
      }
      const rect=bounds(boxes);
      if (!rect) return null;
      const region=clipped(rect,width,height);
      const n=model.page.page, resolution=Math.min(2560,Math.floor(3200*width/height));
      if (!region || resolution<320) return null;
      const data=await api.frame(n,resolution);
      const meta=data.info;
      if (!current() || data.page!==n || data.version?.source_blake3!==model.version.source_blake3 ||
          !meta || meta.page_width_pt!==width || meta.page_height_pt!==height || meta.x_px!==0 || meta.y_px!==0 ||
          meta.frame_width_px!==meta.width_px || meta.frame_height_px!==meta.height_px ||
          meta.width_px*meta.height_px>9000000) return null;
      const image=new Image();
      image.src=imageURI(data);
      await image.decode();
      if (!current() || image.naturalWidth!==meta.width_px || image.naturalHeight!==meta.height_px) return null;
      const x=meta.width_px/width, y=meta.height_px/height;
      // Round out to whole pixels. Put breathing room in the panel, outside
      // the image, to avoid pulling in ascenders and descenders from other rows.
      const left=Math.floor(region.x*x), top=Math.floor(region.y*y);
      const w=Math.ceil((region.x+region.w)*x)-left, h=Math.ceil((region.y+region.h)*y)-top;
      const scale=Math.min(1,780/w,168/h);
      const detail=tag('canvas','reference-detail');
      detail.width=Math.round(w*scale);
      detail.height=Math.round(h*scale);
      const ctx=detail.getContext('2d');
      if (!ctx || detail.width<2 || detail.height<2) return null;
      ctx.drawImage(image,left,top,w,h,0,0,detail.width,detail.height);
      detail.setAttribute('role','img');
      detail.setAttribute('aria-label','PDF around the source words for this cell on page '+n);
      return detail;
    }
    function extract(src) {
      const image=scan.cloneNode();
      image.className='extracted';
      image.alt='';
      image.style.width=page.width/src.w*100+'%';
      image.style.height=page.height/src.h*100+'%';
      image.style.left=-src.x/src.w*100+'%';
      image.style.top=-src.y/src.h*100+'%';
      return image;
    }
    function tableSymbols(id) {
      const entries=page.table_symbols?.[id], symbols=new Map();
      if (!Array.isArray(entries)) return symbols;
      for (const entry of entries.slice(0,projectedCellLimit)) {
        const {row,col,crop:r}=entry || {};
        if (!Number.isSafeInteger(row) || !Number.isSafeInteger(col) || row<0 || col<0 ||
            !r || ![r.x,r.y,r.w,r.h].every(Number.isFinite)) continue;
        const src=clipped(r,page.width,page.height);
        if (src && Number.isFinite(page.width/src.w + page.height/src.h)) symbols.set(row+':'+col,src);
      }
      return symbols;
    }
    function cellText(cell,c,r) {
      // Reuse the page typesetter so WebKit cannot rewrap a measured line
      // after zooming. Keep room for the inset grid on all four sides.
      if (!c.text || c.text.length>512) return;
      const pad=page.width*.006;
      const bbox={x:0,y:0,w:r.w-pad,h:r.h-pad};
      const lines=tag('span','cell-lines');
      const block={bbox,text:c.text,spans:c.spans,bold:c.header,font_size:11};
      if (window.studioTypeset(lines,block,page)) cell.replaceChildren(lines);
    }
    function renderArt() {
      art.replaceChildren();
      const id=seq;
      if (!visible || mode!=='edit' || crop) return;
      const pictureTasks=[];
      let changes=0;
      function cover(rect,color) {
        const sheet=layer(art,'cover',rect);
        if (color) sheet.style.background=color;
      }
      for (const b of page.blocks) {
        if (!needsProjection(b)) continue;
        const region=original(b);
        if (!b.removed && !roleVisible(b)) continue;
        changes++;
        if (b.removed) { ink(b,region,cover); continue; }
        const dest=layer(art,'projection',b.bbox);
        if (b.role==='picture') {
          if (!b.image_asset) {
            // Scale the correct source region into its independent destination.
            const src=clipped(b.crop || b.bbox,page.width,page.height);
            if (!src) { dest.classList.add('missing-art'); continue; }
            dest.append(extract(src));
          } else pictureTasks.push([dest,b]);
        } else if (b.role==='table' && b.cells?.length) {
          const cells=b.cells.slice(0,projectedCellLimit), symbols=tableSymbols(b.id);
          for (const c of cells) {
            const cell=tag('span','paper-cell',window.studioScripts.display(c));
            const src=symbols.get(c.row+':'+c.col);
            if (src) {
              const slot=tag('span','cell-symbol'), image=extract(src);
              slot.style.setProperty('--aspect',src.w/src.h);
              image.onerror=()=>{ cell.textContent=window.studioScripts.display(c); };
              slot.append(image);
              cell.replaceChildren(slot);
            }
            const r=cellRect(b,c);
            cell.style.left=(r.x-b.bbox.x)/b.bbox.w*100+'%'; cell.style.top=(r.y-b.bbox.y)/b.bbox.h*100+'%';
            cell.style.width=r.w/b.bbox.w*100+'%'; cell.style.height=r.h/b.bbox.h*100+'%';
            if(c.header) cell.style.fontWeight='650';
            if (!src) cellText(cell,c,r);
            dest.append(cell);
          }
          dest.style.fontSize=100*9/page.width+'cqw';
        } else {
          if (!window.studioTypeset(dest,b,page,region)) {
            dest.classList.add('unprojected');
            continue;
          }
        }
        ink(b,region,cover);
      }
      api.approximate(!!changes);
      (async()=>{
        for (const [dest,b] of pictureTasks) {
          if (seq!==id || !dest.isConnected) break;
          try {
            const preview=await api.preview(b.id,clip(Math.ceil(b.bbox.w*2.5),200,1700));
            if (seq!==id || !dest.isConnected) break;
            const image=new Image();
            image.className='replacement'; image.alt=''; image.src=imageURI(preview);
            dest.append(image);
          } catch { dest.classList.add('missing-art'); }
        }
      })();
    }
    // Keep the disputed ink readable without changing zoom for the rest of
    // the document. Only use the original PDF frame, never the edit layer.
    function evidenceStrip() {
      if (!page || !markers || mode!=='source' || !visible || !('alternative' in markers || markers.other_words?.length)) {
        lens.hidden=true;
        detail.removeAttribute('src');
        return;
      }
      const slots=[...(markers.words||[]),...(markers.other_words||[])];
      const r=clipped(bounds(wordBoxes(slots)) || markers.rect,page.width,page.height);
      if (!r) { lens.hidden=true; return; }
      // A raised_mark finding uses consecutive source slots. Include the
      // baseline in the strip, keeping the outline on the disputed ink.
      let line=r;
      if (markers.raisedMark) {
        const i=markers.words[0], neighbors=wordBoxes([i-1,i+1]);
        if (neighbors.length===2) line=clipped(bounds([r,...neighbors]),page.width,page.height) || r;
      }
      lens.hidden=false;
      const w=windowBox.clientWidth,h=windowBox.clientHeight;
      const factor=Math.max(.01,Math.min(5.5,36/r.h,(w-24)/r.w,(h-16)/line.h));
      const shift=(start,span,total,extent)=> {
        const size=total*factor;
        return size<extent ? (extent-size)/2 : clip(extent/2-(start+span/2)*factor,extent-size,0);
      };
      // Center the mark when the full words would run off the strip.
      const across=line.w*factor<=w-24 ? line : r;
      const x=shift(across.x,across.w,page.width,w);
      const y=shift(line.y,line.h,page.height,h);
      if (detail.src!==scan.src) detail.src=scan.src;
      detail.style.cssText='width:'+page.width*factor+'px;height:'+page.height*factor+'px;left:'+x+'px;top:'+y+'px';
      const rect={x:x+r.x*factor,y:y+r.y*factor,w:r.w*factor,h:r.h*factor};
      focusMark.style.cssText='left:'+(rect.x-3)+'px;top:'+(rect.y-4)+'px;width:'+(rect.w+6)+'px;height:'+(rect.h+8)+'px';
      lensLabel.textContent='PDF · '+page.page.page;
    }
    function release(question) {
      if (markers!==question) return;
      markers=null;
      highlight();
    }
    // A page can open without word coordinates if its full reply was too
    // large. Showing the page alone cannot attest to the selected words.
    const markerLimit=1500;
    function locatedWords(question) {
      if (!question.words?.length) return false;
      return [question.words,question.other_words || []].every(group=>
        group.length<=markerLimit && group.every(i=>Number.isSafeInteger(i) && i>=0 &&
          clipped(page.words?.[i]?.bbox,page.width,page.height)));
    }
    async function located(question) {
      const before=seq;
      await firstFrame;
      if (seq!==before || markers!==question || mode!=='source' || !page) return false;
      if (!visible) {
        notice('Refresh to load the original page before reviewing this item.',true);
        return false;
      }
      if (!locatedWords(question)) {
        notice('The PDF could not highlight every word in this reading. Inspect the original before editing.',true);
        return false;
      }
      return true;
    }
    function selectedRect() {
      if (!selectedCell || selected?.role!=='table' || !roleVisible(selected)) return null;
      const {row,col}=selectedCell;
      const i=selected.cells?.findIndex(c=>row>=c.row && row<c.row+(c.rowspan||1) &&
        col>=c.col && col<c.col+(c.colspan||1));
      if (!(i>=0) || (i>=projectedCellLimit && mode==='edit' && needsProjection(selected))) return null;
      return clipped(cellRect(selected,selected.cells[i]),page.width,page.height);
    }
    // The inspector supplies anchors validated against this saved block.
    // Keep object identities so a change of page or revision invalidates them.
    function traceLinks(block,target,related) {
      if (selected!==block || selectedCell?.row!==target.row || selectedCell?.col!==target.col ||
          linkedCells===related) return;
      linkedCells=related;
      highlight();
    }
    function simpleCellMark() {
      return selectedCell && markers && markers.words===selected?.words && Object.keys(markers).length===1;
    }
    function highlight(rect=selectedRect()) {
      evidenceStrip();
      hints.replaceChildren();
      if (rect && visible && !crop && !draw && !drag?.next) {
        if (linkedCells?.size) {
          const projecting=mode==='edit' && needsProjection(selected);
          const cells=selected.cells;
          for (let i=0, n=0; i<cells.length && n<projectedCellLimit; i++) {
            if (projecting && i>=projectedCellLimit) break;
            if (!linkedCells.has(cells[i])) continue;
            const r=clipped(cellRect(selected,cells[i]),page.width,page.height);
            if (r) { layer(hints,'cell-link',r); n++; }
          }
        }
        layer(hints,'cell-focus',rect);
      }
      // A plain source selection would otherwise paint the entire table
      // yellow. Preserve review evidence and competing readings exactly.
      if (!page || !markers || crop || (rect && simpleCellMark())) return;
      const add=(slots,cls)=>{
        for (const r of wordBoxes(slots).slice(0,markerLimit)) layer(hints,cls,r);
      };
      add(markers.words,'marker'); add(markers.other_words,'marker competing');
      if (markers.rect) layer(hints,'marker target',markers.rect);
    }
    function renderSelection() {
      hover.hidden=true;
      box.hidden=crop ? !area(crop) : !(selected && !selected.removed && mode==='edit');
      if (!box.hidden) {
        const r=crop || selected.bbox;
        ratio(r,box);
        box.classList.toggle('low',r.y*zoomFactor<26);
        badge.textContent=crop?'Source crop':studioUI.human(selected.role);
      }
      const rect=selectedRect();
      highlight(rect);
      return rect;
    }
    function select(block,cell=null,marks=null,reveal=true) {
      if (crop||draw) endTool();
      if (block!==selected || cell?.row!==selectedCell?.row || cell?.col!==selectedCell?.col) linkedCells=null;
      selected=block; selectedCell=cell; markers=marks;
      const rect=renderSelection();
      if (reveal && page) {
        const focus=markers && !(rect && simpleCellMark()) && (bounds(wordBoxes([...(markers.words||[]),...(markers.other_words||[])]))||markers.rect);
        showRect(focus || rect || (mode==='source' && block ? original(block) : block?.bbox));
      }
    }
    function outline(value=outlined) {
      outlined=value;
      overlay.hidden=!value || mode==='source' || !!crop;
      overlay.replaceChildren();
      if (overlay.hidden || !page) return;
      const fragment=document.createDocumentFragment();
      for (const b of live.slice(0,2500)) layer(fragment,b.role==='picture'?'picture-outline':'block-outline',b.bbox);
      overlay.append(fragment);
    }
    function load(next, nextMode, reset=false) {
      const reuse=page && page.page.page===next.page.page && !reset && visible;
      seq++; frame++; clearTimeout(delay);
      page=next; mode=nextMode;
      printedGrids=new Set(page.printed_grids);
      live=page.blocks.filter(roleVisible).sort((a,b)=>area(a.bbox)-area(b.bbox) || b.order-a.order);
      selected=selectedCell=linkedCells=markers=drag=crop=draw=null;
      lens.hidden=true; detail.removeAttribute('src');
      closeBar();
      hover.hidden=box.hidden=true;
      paper.hidden=false;
      art.replaceChildren(); hints.replaceChildren();
      visible=!!reuse;
      if (!visible) { ink=null; resolution=0; scan.removeAttribute('src'); setStatus('Rendering page…'); }
      if (reset) zoom='fit';
      zoomAt(zoom);
      if (!reuse) root.scrollTo(Math.max(0,(root.scrollWidth-root.clientWidth)/2),0);
      outline();
      updateTool();
      if (visible) { firstFrame=null; renderArt(); }
      else firstFrame=fetchFrame(clip(Math.ceil(paper.clientWidth*window.devicePixelRatio/320)*320,1280,3200));
    }
    function setMode(next) {
      if (mode===next) return;
      endTool(); mode=next;
      if (mode!=='edit') api.approximate(false);
      outline(); updateTool(); renderArt(); renderSelection();
    }
    function chooseTool(id) {
      endTool(); tool=id; updateTool();
    }
    function updateTool() {
      paper.classList.toggle('panning',tool==='hand'||hold);
      paper.classList.toggle('drawing',!!draw||!!crop);
      paper.classList.toggle('read-only',locked || mode==='source');
      api.tool(tool);
    }
    function busy(value) {
      locked=value;
      if (value && cropEditor?.inserting) return endTool();
      if (value) cancelDrag();
      updateTool();
    }
    function toolBar(label,actions) {
      cropBar.replaceChildren(tag('span','',label),...actions);
      cropBar.hidden=false;
    }
    function startCrop(onInsert=null,opener=document.activeElement) {
      if (locked || !page || mode!=='edit' || (!onInsert && selected?.role!=='picture')) return;
      if (onInsert && !visible) return notice('Wait for the PDF preview before drawing.',true);
      if (crop) { cropEditor.focus(); return; }
      const block=selected;
      cancelDrag();
      tool='cursor'; draw=null; hover.hidden=true;
      const empty={x:0,y:0,w:0,h:0};
      crop=onInsert ? empty : clipped(block.crop || block.bbox,page.width,page.height);
      if (!crop) crop={x:0,y:0,w:page.width,h:page.height};
      const fields={}, group=tag('div','crop-fields');
      group.setAttribute('role','group');
      group.setAttribute('aria-label','PDF source crop in points from the top left');
      for (const [key,name] of Object.entries({x:'X',y:'Y',w:'Width',h:'Height'})) {
        const label=tag('label','',name+' (pt)'), input=tag('input');
        input.type='number'; input.step='any'; input.required=true;
        input.min=key==='x'||key==='y'?0:0.001;
        input.max=key==='x'||key==='w'?page.width:page.height;
        input.addEventListener('input',()=>readField(key));
        fields[key]=input; label.append(input); group.append(label);
      }
      const hint=tag('div','crop-hint'), actions=tag('div','crop-actions');
      hint.setAttribute('role','status');
      const cancel=button('Cancel',null,endTool,'quiet');
      const apply=button(onInsert?'Add image':'Apply crop','check',submit,'primary');
      actions.append(hint,cancel,apply);
      const pageSize=` · ${points(page.width,fields.x)} × ${points(page.height,fields.y)} pt`;
      const baseline={};
      let pending=false, draft;
      function validate() {
        const bad=Object.keys(fields).filter(k=>!fields[k].validity.valid || !Number.isFinite(draft[k]));
        let message='X, Y ≥ 0 · Width, height ≥ 0.001 pt';
        if (bad.some(k=>fields[k].validity.rangeOverflow)) message='Value exceeds page size.';
        if (!bad.length) {
          if (draft.x+draft.w>page.width) bad.push('x','w');
          if (draft.y+draft.h>page.height) bad.push('y','h');
          message='Crop extends beyond the page.';
        }
        for (const k in fields) fields[k].setAttribute('aria-invalid',String(bad.includes(k)));
        hint.textContent=(bad.length?message:'PDF source · top left')+pageSize;
        apply.disabled=pending || !!bad.length;
        return !bad.length;
      }
      function readField(key) {
        // Keep incomplete edits separate from the last valid crop. Never reparse untouched fields.
        const input=fields[key], base=baseline[key];
        const same=input.value!=='' && input.value===base.display;
        input.title=same ? base.full+' pt' : '';
        draft={...draft,[key]:same ? base.full : input.valueAsNumber};
        if (!validate()) return;
        crop=draft; renderSelection(); showRect(crop);
      }
      function sync(r) {
        draft=r;
        for (const k in fields) {
          const input=fields[k];
          input.value=r===empty && (k==='w'||k==='h') ? '' : points(r[k],input);
          baseline[k]={display:input.value,full:r[k]};
          input.title=input.value ? String(r[k])+' pt' : '';
        }
        if (r===empty) {
          for (const input of Object.values(fields)) input.removeAttribute('aria-invalid');
          hint.textContent='Drag on the PDF or enter a rectangle in points from the top left.';
          apply.disabled=true;
        } else validate();
      }
      function focus() { fields.x.focus({preventScroll:true}); fields.x.select(); }
      function restore() {
        if (document.activeElement===document.body || cropBar.contains(document.activeElement) || document.activeElement===root)
          (opener?.isConnected && opener!==document.body && !opener.disabled ? opener : root).focus({preventScroll:true});
      }
      async function submit() {
        if (pending || locked || drag || !crop || apply.disabled || cropEditor!==editor) return;
        const bbox=crop;
        const current=()=>cropEditor===editor && selected===block && crop===bbox &&
          mode==='edit' && !locked && !drag && validate();
        pending=apply.disabled=true;
        try {
          if (onInsert) {
            await onInsert(bbox,current);
            return;
          }
          if (block.image_asset && !await api.confirm('Use the PDF region instead?',
            'The current image will be replaced by a crop from the original page.')) return;
          if (!current()) return;
          await api.edit([{op:'crop',id:block.id,bbox}],block.id);
          if (!cropEditor) restore();
        } catch (e) { if (onInsert && !e?.code) error(e); }
        finally {
          pending=false;
          if (cropEditor===editor) {
            // A cancelled confirmation leaves the same coordinates editable.
            validate(); focus();
          }
        }
      }
      function keydown(e) {
        if (e.isComposing || e.metaKey || e.ctrlKey || e.altKey) return;
        if (e.key!=='Escape' && e.key!=='Enter') return;
        e.preventDefault(); e.stopPropagation();
        if (e.repeat || pending) return;
        if (e.key==='Escape' || cancel.contains(e.target)) endTool();
        else if (apply.disabled) group.querySelector(':invalid,[aria-invalid="true"]')?.focus();
        else submit();
      }
      const editor=cropEditor={sync,focus,restore,keydown,inserting:!!onInsert};
      cropBar.className='crop-editor';
      cropBar.replaceChildren(group,actions); cropBar.hidden=false;
      sync(crop);
      outline(); renderArt(); renderSelection(); updateTool(); showRect(crop); focus();
    }
    function startDraw(kind) {
      endTool(); draw=kind; tool='cursor'; updateTool();
      toolBar('Draw a '+(kind==='text'?'text':'picture')+' box',[
        button('Cancel',null,endTool,'quiet'),
        button('Center on page',null,()=>finishDraw({x:page.width*.25,y:page.height*.4,w:page.width*.5,h:page.height*.2}),'primary')
      ]);
    }
    function endTool() {
      const editor=cropEditor;
      cancelDrag(); crop=draw=null; closeBar();
      updateTool();
      if (editor) { outline(); renderArt(); editor.restore(); }
      renderSelection();
    }
    function finishDraw(rect) {
      const kind=draw;
      endTool();
      if (kind) api.insert(kind,rect);
    }
    function hit(point,cycle=false) {
      const found=live.filter(b=>contains(b.bbox,point));
      const i=found.indexOf(selected);
      if (cycle && i>=0) return found[(i+1)%found.length];
      return found[0] || null;
    }
    // Hit the source, even after an operator has moved the working block.
    // Added text without an original region cannot match a click on the PDF.
    function sourceHit(point) {
      let best=null, size=Infinity;
      for (const b of live) {
        const rect=original(b);
        if (rect && contains(rect,point) && area(rect)<size) {
          best=b;
          size=area(rect);
        }
      }
      return best;
    }
    function cellAt(b,p) {
      if (b?.role!=='table' || !b.cells?.length) return null;
      const projected=mode==='edit' && needsProjection(b);
      // Saved rectangles use single precision. At a shared edge the sum of
      // x and width can differ from the next x, even before undoing zoom.
      // An uncertain border should keep the table selected, never a cell.
      const margin=8 * 2**(-23) * Math.max(1,page.width,page.height);
      let match=null;
      for (const [i,c] of b.cells.entries()) {
        const rect=cellRect(b,c);
        if (!rect) continue;
        const right=rect.x+rect.w, bottom=rect.y+rect.h;
        if (p.x<rect.x-margin || p.x>right+margin ||
            p.y<rect.y-margin || p.y>bottom+margin) continue;
        if (match || (projected && i>=projectedCellLimit) ||
            p.x<=rect.x+margin || p.y<=rect.y+margin ||
            p.x>=right-margin || p.y>=bottom-margin) return null;
        match=c;
      }
      return match?{row:match.row,col:match.col}:null;
    }
    function cancelDrag() {
      if (!drag) return;
      const id=drag.pointer;
      if (crop && drag.next) cropEditor.sync(crop);
      drag=null; paper.classList.remove('dragging');
      if (paper.hasPointerCapture(id)) paper.releasePointerCapture(id);
      renderSelection();
    }
    function begin(e) {
      if (!page || drag || !e.isPrimary || ![0,1].includes(e.button)) return;
      const sourceTap=mode==='source' && api.comparing() && visible && !locked && tool==='cursor' &&
        !hold && e.button===0 && !e.altKey && !e.shiftKey && !e.metaKey && !e.ctrlKey;
      const pan=tool==='hand'||hold||e.button===1||mode==='source';
      if (!pan && (locked || !visible)) return;
      const pos=put(e);
      const side=e.target.dataset.side;
      const block=!pan && !crop && !draw ? (side?selected:hit(pos,e.altKey)) : null;
      const base=crop||block?.bbox;
      let how=pan?'pan':draw || (crop && !side && (!area(crop) || !contains(crop,pos)))?'draw':
        side || ((crop || block && block===selected)?'move':'select');
      e.preventDefault();
      root.focus({preventScroll:true});
      paper.setPointerCapture(e.pointerId);
      drag={pointer:e.pointerId,pos,x:e.clientX,y:e.clientY,scrollX:root.scrollLeft,
            scrollY:root.scrollTop,block,base,how,sourceTap,moved:false,next:null};
      if (pan) paper.classList.add('dragging');
    }
    function change(e) {
      if (!page) return;
      const p=put(e);
      if (!drag) {
        if (tool!=='cursor' || hold || mode!=='edit' || locked || draw || crop) { hover.hidden=true; return; }
        const b=hit(p,e.altKey);
        hover.hidden=!b||b===selected;
        if (!hover.hidden) ratio(b.bbox,hover);
        return;
      }
      const d=drag;
      if (d.pointer!==e.pointerId) return;
      const dx=e.clientX-d.x, dy=e.clientY-d.y;
      if (!d.moved && Math.hypot(dx,dy)<3) return;
      if (!d.moved && d.how!=='pan' && d.how!=='select') hints.querySelectorAll('.cell-focus,.cell-link').forEach(el=>el.remove());
      d.moved=true;
      if (d.how==='pan') {
        root.scrollLeft=d.scrollX-dx; root.scrollTop=d.scrollY-dy;
        return;
      }
      if (d.how==='select') return;
      const w=page.width,h=page.height;
      if (d.how==='draw') {
        d.next={x:Math.min(p.x,d.pos.x),y:Math.min(p.y,d.pos.y),w:Math.abs(p.x-d.pos.x),h:Math.abs(p.y-d.pos.y)};
      } else {
        const start=clipped(d.base,w,h);
        if (!start) return;
        const deltaX=p.x-d.pos.x,deltaY=p.y-d.pos.y;
        let {x,y}=start, r=x+start.w, b=y+start.h;
        const minW=Math.min(start.w,3),minH=Math.min(start.h,3);
        if (d.how==='move') {
          d.next={...start,x:clip(x+deltaX,0,w-start.w),y:clip(y+deltaY,0,h-start.h)};
        } else {
          if (d.how.includes('w')) x=clip(x+deltaX,0,r-minW);
          if (d.how.includes('e')) r=clip(r+deltaX,x+minW,w);
          if (d.how.includes('n')) y=clip(y+deltaY,0,b-minH);
          if (d.how.includes('s')) b=clip(b+deltaY,y+minH,h);
          d.next=fromEdges(start,x,y,r,b);
        }
      }
      hover.hidden=true; box.hidden=false;
      ratio(d.next,box);
      const r=d.next;
      if (crop) cropEditor.sync(r);
      badge.textContent=Math.round(r.w)+' × '+Math.round(r.h)+' pt';
    }
    async function end(e) {
      if (!drag || drag.pointer!==e.pointerId) return;
      const d=drag;
      cancelDrag();
      if (!page || locked) return;
      if (d.how==='pan') {
        if (d.sourceTap && !d.moved && Math.hypot(e.clientX-d.x,e.clientY-d.y)<3 &&
            visible && mode==='source' && api.comparing() && tool==='cursor' && !hold) {
          const block=sourceHit(d.pos);
          if (block) api.select(block.id,cellAt(block,d.pos));
        }
        return;
      }
      if (d.next && (d.next.w<.001 || d.next.h<.001)) return;
      if (d.next && (d.how!=='draw'||Math.min(d.next.w,d.next.h)>=2)) {
        if (crop) { crop=d.next; cropEditor.sync(crop); renderSelection(); return; }
        if (draw) return finishDraw(d.next);
        if (d.block && different(d.next,d.base)) {
          try { await api.place(d.block,d.next); }
          catch { renderSelection(); }
        }
        return;
      }
      if (crop || draw) return;
      const cell=cellAt(d.block,d.pos);
      if (d.block===selected && cell?.row===selectedCell?.row && cell?.col===selectedCell?.col) return;
      api.select(d.block?.id||null,cell);
    }
    paper.addEventListener('pointerdown',begin);
    paper.addEventListener('pointermove',change);
    paper.addEventListener('pointerup',end);
    paper.addEventListener('pointercancel',cancelDrag);
    paper.addEventListener('lostpointercapture',cancelDrag);
    paper.addEventListener('pointerleave',()=>{hover.hidden=true;});
    paper.addEventListener('dblclick',()=>{
      if (selected && !draw && !crop && !locked && mode==='edit' && tool==='cursor') api.focus();
    });
    bed.addEventListener('click',e=>{
      if (e.target===bed && !draw && !crop && !locked && mode==='edit' && tool!=='hand') api.select(null);
    });
    window.addEventListener('blur',()=>{ hold=false; cancelDrag(); updateTool(); });
    function shows(question,model,block) {
      return visible && mode==='source' && page===model && markers===question && selected===block && locatedWords(question) &&
        !selectedCell && !crop && page.page.page===question.page && (selected?.id ?? null)===(question.block ?? null);
    }
    return {load,hide,select,traceLinks,referenceDetail,located,release,shows,mode:setMode,tool:chooseTool,busy,zoom:changeZoom,outline,crop:startCrop,
      draw:startDraw,editingCrop:()=>!!cropEditor,pan(value){ hold=value; updateTool(); },
      cancel(){ const on=!!(crop||draw||drag); if(on) endTool(); return on; }};
  };
})();
