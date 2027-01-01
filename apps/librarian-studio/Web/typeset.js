(function () {
  'use strict';
  // Measure at a large em, then work in page points. No layout reads on zoom.
  const pen = document.createElement('canvas').getContext('2d');
  const EM = 100, MAX_TEXT = 16384, MAX_LINES = 256, MAX_WORDS = 4096;
  const positive = n => Number.isFinite(n) && n > 0;
  const valid = r => r && positive(r.w) && positive(r.h) && Number.isFinite(r.x) && Number.isFinite(r.y);
  const median = a => a.sort((x,y) => x-y)[Math.floor(a.length/2)];
  const advance = s => pen.measureText(s).width / EM;

  // Stored offsets are UTF-8 bytes. Never insert display notation into
  // the editable value, its draft or a saved patch.
  const utf8 = new TextEncoder();
  const decode = new TextDecoder('utf-8', {fatal:true, ignoreBOM:true});
  function scriptRuns(field) {
    const text = field?.text, spans = field?.spans;
    if (typeof text !== 'string' || text.length > MAX_TEXT || !Array.isArray(spans) ||
        spans.length > 2048 || !spans.some(s => s?.superscript || s?.subscript)) return null;
    const bytes = utf8.encode(text);
    const runs = [];
    let cursor = 0;
    try {
      for (const s of spans) {
        if (!s?.superscript && !s?.subscript) continue;
        const {start,end} = s;
        if ((s.superscript && s.subscript) || !Number.isSafeInteger(start) ||
            !Number.isSafeInteger(end) || start < cursor || end <= start ||
            end > bytes.length || runs.length >= 256) return null;
        if (start > cursor) runs.push({text:decode.decode(bytes.subarray(cursor,start))});
        runs.push({text:decode.decode(bytes.subarray(start,end)), tag:s.superscript?'sup':'sub'});
        cursor = end;
      }
      if (cursor < bytes.length) runs.push({text:decode.decode(bytes.subarray(cursor))});
    } catch { return null; }
    return runs.map(r => r.text).join('') === text ? runs : null;
  }

  function displayText(field) {
    const runs = scriptRuns(field);
    if (!runs) return field?.text;
    return runs.map(({text,tag}) => {
      if (!tag) return text;
      const digits = tag === 'sup' ? '⁰¹²³⁴⁵⁶⁷⁸⁹' : '₀₁₂₃₄₅₆₇₈₉';
      return text.replace(/[0-9]/g, d => digits[Number(d)]);
    }).join('');
  }
  // Only decorate the read-only overview if its exact sequence of cells
  // and separators is known. Each replacement is still one UTF-16 unit.
  function tableOverview({text, cells}) {
    if (typeof text !== 'string' || !Array.isArray(cells) || cells.length > 65536 ||
        !cells.some(c => c.spans?.some(s => s.superscript || s.subscript))) return text;
    let offset = 0;
    const pieces = [];
    for (let i = 0; i < cells.length; ++i) {
      const cell = cells[i];
      const sep = i === 0 ? '' : cells[i-1].row === cell.row ? ' | ' : '\n';
      if (typeof cell.text !== 'string' || !text.startsWith(sep, offset) ||
          !text.startsWith(cell.text, offset + sep.length)) return text;
      pieces.push(sep, displayText(cell));
      offset += sep.length + cell.text.length;
    }
    return offset === text.length ? pieces.join('') : text;
  }
  window.studioScripts = Object.freeze({runs:scriptRuns, display:displayText, overview:tableOverview});

  function preferredSize(b, page, words) {
    const local = median(words.map(w => w?.size).filter(positive));
    if (local || positive(b.font_size)) return local || b.font_size;
    const r = b.bbox;
    let nearest = Infinity, size = 12;
    for (let i=0; i<Math.min(page.words?.length || 0,MAX_WORDS); i++) {
      const w = page.words[i];
      if (!valid(w?.bbox) || !positive(w.size) || w.rotated || w.excluded) continue;
      const q = w.bbox;
      const d = Math.hypot(q.x+q.w/2-r.x-r.w/2, q.y+q.h/2-r.y-r.h/2);
      if (d < nearest) { nearest = d; size = w.size; }
    }
    return size;
  }

  // Keep source line starts only when the geometry and token boundaries agree.
  // A miner line number alone isn't reliable across columns or OCR passes.
  function anchored(r, region, words, paragraphs, size) {
    if (!words.length || !valid(region) || ['x','y','w','h'].some(k => Math.abs(region[k]-r[k]) > .01)) return;
    const rows = [];
    let length = 0;
    for (const w of words) {
      if (!valid(w?.bbox) || w.rotated || w.excluded || typeof w.text !== 'string') return;
      if ((length += w.text.length) > MAX_TEXT) return;
      const q = w.bbox, mid = q.y + q.h/2;
      if (mid < r.y || mid > r.y+r.h || q.x < r.x-.5 || q.x+q.w > r.x+r.w+.5) return;
      let row = rows[rows.length-1];
      if (!row || mid-row.mid > .5*Math.max(q.h,row.height)) {
        if (rows.length >= MAX_LINES) return;
        row = {mid, height:q.h, left:q.x, right:q.x+q.w, bases:[], sizes:[], count:0};
        rows.push(row);
      }
      if (mid < row.mid-.5*Math.max(q.h,row.height)) return;
      row.left = Math.min(row.left,q.x);
      row.right = Math.max(row.right,q.x+q.w);
      if (positive(w.baseline) && w.baseline >= q.y && w.baseline <= q.y+q.h*1.25) row.bases.push(w.baseline);
      if (positive(w.size)) row.sizes.push(w.size);
      row.count += w.text.match(/\S+/gu)?.length || 0;
    }
    let lines = paragraphs;
    if (lines.length === 1 && rows.length > 1) {
      const tokens = Array.from(lines[0].matchAll(/\S+/gu));
      if (rows.reduce((n,row) => n+row.count,0) !== tokens.length) return;
      let start = 0, index = 0;
      lines = rows.map(row => {
        index += row.count;
        const end = tokens[index]?.index ?? paragraphs[0].length;
        const text = paragraphs[0].slice(start,end).trimEnd();
        start = end;
        return text;
      });
    }
    if (lines.length !== rows.length) return;
    const result = [];
    for (let i=0; i<rows.length; i++) {
      const row = rows[i], text = lines[i];
      const font = median(row.sizes) || size;
      const x = Math.max(0,row.left-r.x), width = Math.min(r.w-x,row.right-row.left);
      const ratio = advance(text)*font/width;
      if (!text.trim() || !positive(width) || ratio < .5 || ratio > 1.55) return;
      const top = i ? (rows[i-1].mid+row.mid)/2 : r.y;
      const bottom = i+1 < rows.length ? (row.mid+rows[i+1].mid)/2 : r.y+r.h;
      result.push({text, x, width, font, top:top-r.y, bottom:bottom-r.y,
        base:median(row.bases)-r.y, center:row.mid-r.y});
    }
    return result;
  }

  function reflow(r, paragraphs, size) {
    // Prefer a modest horizontal squeeze over halving a tight single line.
    if (paragraphs.length === 1 && r.h < 1.6*size && advance(paragraphs[0])*Math.min(size,r.h) <= 1.4*r.w) {
      return [{text:paragraphs[0], x:0, width:r.w, font:size, top:0, bottom:r.h, center:r.h/2}];
    }
    // Cache advances once. Split oversized runs only at grapheme boundaries.
    const cache = new Map();
    const part = text => {
      if (!cache.has(text)) cache.set(text,{text, width:advance(text)});
      return cache.get(text);
    };
    let segmenter;
    const runs = paragraphs.map(p => {
      const parts = [];
      for (const token of p.match(/\S+|\s+/gu) || []) {
        const run = part(token);
        if (run.width*size <= r.w || !Intl.Segmenter) parts.push(run);
        else {
          segmenter ??= new Intl.Segmenter(undefined,{granularity:'grapheme'});
          for (const g of segmenter.segment(token)) parts.push(part(g.segment));
        }
      }
      return parts;
    });
    function wrap(font) {
      const lines = [], limit = r.w*.97/font;
      for (const parts of runs) {
        let line = '', width = 0;
        for (const p of parts) {
          if (width && width+p.width > limit && /\S/u.test(p.text)) {
            lines.push(line.trimEnd());
            if (lines.length >= MAX_LINES) return;
            line = ''; width = 0;
          }
          line += p.text; width += p.width;
        }
        lines.push(line.trimEnd());
        if (lines.length > MAX_LINES) return;
      }
      if (lines.length*font + (lines.length-1)*font*.18 <= r.h) return lines;
    }
    let low = 0, high = Math.min(size,r.h), lines;
    for (let i=0; i<12; i++) {
      const trial = i ? (low+high)/2 : high;
      const fit = wrap(trial);
      if (!fit) high = trial;
      else { low = trial; lines = fit; if (!i) break; }
    }
    if (!lines) return;
    const pitch = Math.min(r.h/lines.length,low*1.22);
    return lines.map((text,i) => ({text, x:0, width:r.w, font:low,
      top:i*pitch, bottom:(i+1)*pitch, center:(i+.5)*pitch}));
  }

  window.studioTypeset = function (dest,b,page,region) {
    dest.style.background = 'transparent';
    const r = b.bbox;
    if (!pen || !valid(r) || !positive(page.width) || typeof b.text !== 'string' || b.text.length > MAX_TEXT) return false;
    const paragraphs = displayText(b).replace(/\t/g,'    ').split(/\r\n|[\r\n\u2028\u2029]/u);
    if (paragraphs.length > MAX_LINES) return false;
    const family = b.role === 'code' ? 'ui-monospace,monospace' : 'Georgia,serif';
    const weight = b.bold || ['heading','title'].includes(b.role) ? 700 : 400;
    pen.font = `${weight} ${EM}px ${family}`;
    const words = Array.isArray(b.words) && b.words.length <= MAX_WORDS ? b.words.map(i => page.words?.[i]) : [];
    const size = preferredSize(b,page,words);
    const rows = anchored(r,region,words,paragraphs,size) || reflow(r,paragraphs,size);
    if (!rows) return false;

    const fragment = document.createDocumentFragment();
    const unit = n => 100*n/page.width+'cqw';
    for (const row of rows) {
      if (!row.text.trim()) continue;
      const m = pen.measureText(row.text);
      const left = Math.max(0,m.actualBoundingBoxLeft || 0)/EM;
      const width = left + Math.max(m.width,m.actualBoundingBoxRight || 0)/EM;
      const ascent = Math.max(.65,(m.actualBoundingBoxAscent ?? 80)/EM);
      const descent = Math.max(.08,(m.actualBoundingBoxDescent ?? 22)/EM);
      const pad = .035, height = row.bottom-row.top;
      const font = Math.min(row.font,height/(ascent+descent+2*pad));
      const sx = Math.min(1,row.width/((width+2*pad)*font));
      if (!positive(font) || !positive(sx) || font*sx < .5) return false;
      const target = Number.isFinite(row.base) ? row.base : row.center+(ascent-descent)*font/2;
      const base = Math.max(row.top+(ascent+pad)*font,Math.min(target,row.bottom-(descent+pad)*font));
      // A zero-leading CSS line centers its font box, not its visible ink.
      const offset = ((m.fontBoundingBoxAscent ?? 92)-(m.fontBoundingBoxDescent ?? 24))/(2*EM);
      const span = document.createElement('span');
      span.dir = 'auto';
      span.textContent = row.text;
      // Reduce WebKit's pixel rounding of small line metrics at fit zoom.
      const factor = Math.max(1,Math.min(4,page.width*.06/font));
      Object.assign(span.style, {
        fontFamily:family, fontWeight:String(weight), fontSize:unit(font*factor), lineHeight:'0',
        whiteSpace:'pre', width:'max-content', transformOrigin:'left top',
        transform:`scale(${sx/factor},${1/factor})`,
        left:unit(row.x+(left+pad)*font*sx), top:unit(base-offset*font)
      });
      fragment.append(span);
    }
    dest.replaceChildren(fragment);
    return true;
  };
})();
