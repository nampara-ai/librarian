(function () {
  'use strict';

  var MAX_SOURCE = 60000;
  var MAX_LINES = 3000;
  var MAX_INLINE = 12000;
  var MAX_DELIMS = 1500;
  var MAX_DEPTH = 12;
  var MAX_NEST = 24;
  var ESCAPABLE = '!"#$%&\'()*+,-./:;<=>?@[\\]^_`{|}~';
  var SPACE = /\s/;
  var PUNCT = /[\p{P}\p{S}]/u;
  var doc = window.document;
  var tables = new WeakMap();

  function el(tag) {
    return doc.createElement(tag);
  }

  function tx(v) {
    return doc.createTextNode(v);
  }

  function blank(l) {
    for (var k = 0; k < l.length; k++) {
      if (l[k] !== ' ' && l[k] !== '\t') return false;
    }
    return true;
  }

  function ltrim(l) {
    var k = 0;
    while (k < l.length && (l[k] === ' ' || l[k] === '\t')) k++;
    return l.slice(k);
  }

  function rtrim(l) {
    var k = l.length;
    while (k > 0 && (l[k - 1] === ' ' || l[k - 1] === '\t')) k--;
    return l.slice(0, k);
  }

  function trim(l) {
    return rtrim(ltrim(l));
  }

  function indent(l) {
    var col = 0;
    for (var k = 0; k < l.length; k++) {
      if (l[k] === ' ') col++;
      else if (l[k] === '\t') col += 4 - (col % 4);
      else break;
    }
    return col;
  }

  function stripCols(l, n) {
    var col = 0, k = 0;
    while (k < l.length && col < n) {
      if (l[k] === ' ') {
        col++;
        k++;
      } else if (l[k] === '\t') {
        var w = 4 - (col % 4);
        if (col + w > n) return ' '.repeat(col + w - n) + l.slice(k + 1);
        col += w;
        k++;
      } else {
        break;
      }
    }
    return l.slice(k);
  }

  const replacements = {
    "\u00ad": "", "‘": "'", "’": "'", "“": '"', "”": '"', "‐": "-", "‑": "-",
    "ς": "σ", "ﬀ": "ff", "ﬁ": "fi", "ﬂ": "fl", "ﬃ": "ffi", "ﬄ": "ffl", "ﬅ": "st", "ﬆ": "st"
  };
  function fold(s) {
    const starts = [], ends = [];
    let value = "";
    for (const part of s.matchAll(/\P{M}\p{M}*|\p{M}+/gu)) {
      const hi = part.index + part[0].length;
      for (const cp of part[0].normalize("NFD")) {
        let mapped = replacements[cp] ?? cp.toLowerCase();
        if (/\p{White_Space}/u.test(mapped)) {
          if (!value) continue;
          if (value.endsWith(" ")) { ends[ends.length-1] = hi; continue; }
          mapped = " ";
        }
        for (let j=0; j<mapped.length; j++) { starts.push(part.index); ends.push(hi); }
        value += mapped;
      }
    }
    return {value: value.replace(/ $/,""), starts, ends};
  }

  const word = /[\p{Alphabetic}\p{N}\p{M}]/u;
  function nextPoint(s,i) {
    return i>=0 && i<s.length ? String.fromCodePoint(s.codePointAt(i)) : "";
  }
  function prevPoint(s,i) {
    return nextPoint(s,i-(i>1 && /[\udc00-\udfff]/.test(s[i-1]) ? 2 : 1));
  }
  function joins(end,near,far) {
    return word.test(end) && word.test(near) ||
      /\p{N}/u.test(end) && /[.,٫٬]/.test(near) && /\p{N}/u.test(far);
  }
  function findAll(text, needle) {
    const out = [];
    if (!needle || !text) return out;
    const q = fold(needle).value;
    if (!q) return out;
    const {value,starts,ends} = fold(text);
    let k = value.indexOf(q);
    while (k>=0 && out.length<160) {
      const end = k + q.length;
      const left = prevPoint(value,k), right = nextPoint(value,end);
      const accepted = !joins(nextPoint(q,0),left,prevPoint(value,k-left.length)) &&
        !joins(prevPoint(q,q.length),right,nextPoint(value,end+right.length));
      if (accepted) out.push([starts[k],ends[end-1]]);
      k = value.indexOf(q,k+(accepted?q.length:1));
    }
    return out;
  }

  function marker(plain, needle) {
    return { m: findAll(plain, needle), i: 0, off: 0 };
  }

  function put(parent, v, mk) {
    if (!v) return;
    var start = mk.off, end = start + v.length, at = start, ms = mk.m;
    while (mk.i < ms.length && ms[mk.i][1] <= start) mk.i++;
    for (var j = mk.i; j < ms.length && ms[j][0] < end; j++) {
      var a = ms[j][0] > start ? ms[j][0] : start;
      var b = ms[j][1] < end ? ms[j][1] : end;
      if (a > at) parent.appendChild(tx(v.slice(at - start, a - start)));
      var mark = el('mark');
      mark.appendChild(tx(v.slice(a - start, b - start)));
      parent.appendChild(mark);
      at = b;
    }
    if (at < end) parent.appendChild(tx(v.slice(at - start)));
    mk.off = end;
  }

  function runsOf(s) {
    var map = Object.create(null), k = 0;
    while (k < s.length) {
      if (s[k] === '`') {
        var j = k;
        while (j < s.length && s[j] === '`') j++;
        (map[j - k] || (map[j - k] = [])).push(k);
        k = j;
      } else {
        k++;
      }
    }
    return map;
  }

  function nextRun(map, len, from) {
    var a = map[len];
    if (!a) return -1;
    var lo = 0, hi = a.length;
    while (lo < hi) {
      var mid = (lo + hi) >> 1;
      if (a[mid] < from) lo = mid + 1;
      else hi = mid;
    }
    return lo < a.length ? a[lo] : -1;
  }

  function codeText(v) {
    v = v.split('\n').join(' ');
    if (v.length > 1 && v[0] === ' ' && v[v.length - 1] === ' ' && !blank(v)) v = v.slice(1, -1);
    return v;
  }

  function tokenize(s) {
    var runs = runsOf(s), toks = [], buf = '', n = s.length, k = 0, delims = 0;
    function flush() {
      if (buf) {
        toks.push({ t: 'x', v: buf });
        buf = '';
      }
    }
    while (k < n) {
      var c = s[k];
      if (c === '<' && s.startsWith('<br>',k)) {
        flush();
        toks.push({t:"br"});
        k += 4;
        continue;
      }
      if (c === '<' && s.startsWith('<a id="lib-',k)) {
        const target = /^<a id="(lib-[0-9a-f]{64})"><\/a>/.exec(s.slice(k,k+96));
        if (target) {
          flush();
          toks.push({t:'target',key:target[1]});
          k+=target[0].length;
          continue;
        }
      }
      if (c === '[' && s[k-1] !== '!') {
        if (s[k+1] === '^') {
          const note = /^\[\^([^\[\]\\"\x00-\x1f\x7f]{1,256})\]/u.exec(s.slice(k,k+515));
          if (note && note[1].trim() === note[1] && new TextEncoder().encode(note[1]).length<=256) {
            const definition=s[k+note[0].length]===':' && (k===0 || !s.slice(Math.max(0,k-4),k).split('\n').pop().trim());
            flush();
            if (definition) {
              toks.push({t:'target',key:'note:'+note[1]});
              toks.push({t:'x',v:note[0]});
            } else {
              toks.push({t:'reference',key:'note:'+note[1],v:note[0]});
            }
            k+=note[0].length;
            continue;
          }
        }
        const link = /^\[((?:\\.|[^\]\\\n]){1,1024})\]\(#(lib-[0-9a-f]{64})\)/.exec(s.slice(k,k+1120));
        if (link) {
          flush();
          toks.push({t:'reference',key:link[2],v:link[1].replace(/\\(.)/g,'$1')});
          k+=link[0].length;
          continue;
        }
      }
      if (c === '\\') {
        var d = s[k + 1];
        if (d === '\n') {
          flush();
          toks.push({ t: 'br' });
          k += 2;
          while (k < n && (s[k] === ' ' || s[k] === '\t')) k++;
          continue;
        }
        if (d !== undefined && ESCAPABLE.indexOf(d) >= 0) {
          buf += d;
          k += 2;
          continue;
        }
        buf += c;
        k++;
        continue;
      }
      if (c === '`') {
        var j = k;
        while (j < n && s[j] === '`') j++;
        var close = nextRun(runs, j - k, j);
        if (close < 0) {
          buf += s.slice(k, j);
          k = j;
          continue;
        }
        flush();
        toks.push({ t: 'c', v: codeText(s.slice(j, close)) });
        k = close + (j - k);
        continue;
      }
      if (c === '*' || c === '_') {
        var e = k;
        while (e < n && s[e] === c) e++;
        var before = k > 0 ? s[k - 1] : ' ', after = e < n ? s[e] : ' ';
        var bs = SPACE.test(before), as = SPACE.test(after);
        var bp = PUNCT.test(before), ap = PUNCT.test(after);
        var left = !as && (!ap || bs || bp);
        var right = !bs && (!bp || as || ap);
        flush();
        toks.push({
          t: 'd',
          ch: c,
          len: e - k,
          rem: e - k,
          open: c === '*' ? left : left && (!right || bp),
          close: c === '*' ? right : right && (!left || ap),
          opens: [],
          closes: []
        });
        delims++;
        k = e;
        continue;
      }
      if (c === '\n') {
        var m = buf.length;
        while (m > 0 && buf[m - 1] === ' ') m--;
        var hard = buf.length - m >= 2;
        if (m < buf.length) buf = buf.slice(0, m);
        flush();
        toks.push(hard ? { t: 'br' } : { t: 'x', v: ' ' });
        k++;
        while (k < n && (s[k] === ' ' || s[k] === '\t')) k++;
        continue;
      }
      buf += c;
      k++;
    }
    flush();
    return { toks: toks, delims: delims };
  }

  function emphasis(toks) {
    var head = null, tail = null, id = 0, floors = Object.create(null);
    for (var k = 0; k < toks.length; k++) {
      var t = toks[k];
      if (t.t !== 'd') continue;
      t.k = k;
      t.prev = tail;
      t.next = null;
      if (tail) tail.next = t;
      else head = t;
      tail = t;
    }
    function drop(d) {
      if (d.prev) d.prev.next = d.next;
      else head = d.next;
      if (d.next) d.next.prev = d.prev;
      else tail = d.prev;
    }
    var c = head, next;
    while (c) {
      if (!c.close) {
        c = c.next;
        continue;
      }
      var key = c.ch + (c.len % 3) + (c.open ? 'o' : 'c');
      var floor = key in floors ? floors[key] : -1;
      var o = c.prev;
      while (o && o.k > floor) {
        if (o.ch === c.ch && o.open &&
            !((o.close || c.open) && (o.len + c.len) % 3 === 0 && (o.len % 3 !== 0 || c.len % 3 !== 0))) {
          break;
        }
        o = o.prev;
      }
      if (o && o.k > floor) {
        var use = o.rem >= 2 && c.rem >= 2 ? 2 : 1;
        o.rem -= use;
        c.rem -= use;
        id++;
        o.opens.push({ id: id, n: use });
        c.closes.push({ id: id, n: use });
        o.next = c;
        c.prev = o;
        if (o.rem === 0) drop(o);
        if (c.rem === 0) {
          next = c.next;
          drop(c);
          c = next;
        }
      } else {
        floors[key] = c.k - 1;
        next = c.next;
        if (!c.open) drop(c);
        c = next;
      }
    }
  }

  function build(toks) {
    var root = { c: [] }, stack = [root], muted = Object.create(null);
    function top() {
      return stack[stack.length - 1];
    }
    function text(v) {
      if (!v) return;
      var c = top().c, last = c[c.length - 1];
      if (last && last.t === 'x') last.v += v;
      else c.push({ t: 'x', v: v });
    }
    for (var k = 0; k < toks.length; k++) {
      var t = toks[k], q;
      if (t.t === 'x') {
        text(t.v);
        continue;
      }
      if (t.t !== 'd') {
        top().c.push(t);
        continue;
      }
      for (q = 0; q < t.closes.length; q++) {
        var cl = t.closes[q];
        if (muted[cl.id]) text(t.ch.repeat(cl.n));
        else if (stack.length > 1 && top().id === cl.id) stack.pop();
      }
      text(t.ch.repeat(t.rem));
      for (q = t.opens.length - 1; q >= 0; q--) {
        var op = t.opens[q];
        if (stack.length > MAX_NEST) {
          muted[op.id] = true;
          text(t.ch.repeat(op.n));
        } else {
          var nd = { t: op.n === 2 ? 'strong' : 'em', id: op.id, c: [] };
          top().c.push(nd);
          stack.push(nd);
        }
      }
    }
    return root.c;
  }

  function parseInline(src) {
    if (src.length > MAX_INLINE) return [{ t: 'x', v: src.split('\n').map(trim).join(' ') }];
    var r = tokenize(src);
    if (r.delims <= MAX_DELIMS) emphasis(r.toks);
    return build(r.toks);
  }

  function plainOf(nodes) {
    var s = '';
    for (var k = 0; k < nodes.length; k++) {
      var nd = nodes[k];
      if (nd.t === 'target') continue;
      if (nd.t === 'x' || nd.t === 'c' || nd.t === 'reference') s += nd.v;
      else if (nd.t === 'br') s += '\n';
      else s += plainOf(nd.c);
    }
    return s;
  }

  function emit(nodes, parent, mk) {
    for (var k = 0; k < nodes.length; k++) {
      var nd = nodes[k], e;
      if (nd.t === 'x') {
        put(parent, nd.v, mk);
      } else if (nd.t === 'target') {
        e = el('span');
        e.dataset.anchor = nd.key;
        parent.appendChild(e);
      } else if (nd.t === 'reference') {
        e = el('button');
        e.type = 'button';
        e.dataset.reference = nd.key;
        e.title = nd.key.startsWith('note:')?'Go to footnote':'Go to reference';
        put(e,nd.v,mk);
        parent.appendChild(e);
      } else if (nd.t === 'br') {
        parent.appendChild(el('br'));
        mk.off += 1;
      } else if (nd.t === 'c') {
        e = el('code');
        put(e, nd.v, mk);
        parent.appendChild(e);
      } else {
        e = el(nd.t === 'strong' ? 'strong' : 'em');
        emit(nd.c, e, mk);
        parent.appendChild(e);
      }
    }
  }

  function inline(parent, src, needle) {
    var nodes = parseInline(src), plain = plainOf(nodes);
    emit(nodes, parent, marker(plain, needle));
    return plain;
  }

  function plain(parent, text, needle) {
    var p = el('p'), lines = text.split('\n'), nodes = [];
    for (var k = 0; k < lines.length; k++) {
      if (k) nodes.push({ t: 'br' });
      nodes.push({ t: 'x', v: lines[k] });
    }
    emit(nodes, p, marker(text, needle));
    parent.appendChild(p);
  }

  function fenceOpen(l) {
    if (indent(l) > 3) return null;
    var t = ltrim(l), ch = t[0];
    if (ch !== '`' && ch !== '~') return null;
    var k = 0;
    while (k < t.length && t[k] === ch) k++;
    if (k < 3) return null;
    if (ch === '`' && t.indexOf('`', k) >= 0) return null;
    return { ch: ch, len: k, ind: l.length - t.length };
  }

  function fenceClose(l, f) {
    if (indent(l) > 3) return false;
    var t = trim(l), k = 0;
    while (k < t.length && t[k] === f.ch) k++;
    return k >= f.len && k === t.length;
  }

  function atx(l) {
    if (indent(l) > 3) return null;
    var t = ltrim(l), k = 0;
    while (k < t.length && t[k] === '#') k++;
    if (k < 1 || k > 6) return null;
    if (k < t.length && t[k] !== ' ' && t[k] !== '\t') return null;
    var s = trim(t.slice(k)), e = s.length;
    while (e > 0 && s[e - 1] === '#') e--;
    if (e === 0) s = '';
    else if (e < s.length && (s[e - 1] === ' ' || s[e - 1] === '\t')) s = rtrim(s.slice(0, e));
    return { t: 'h', level: k, v: s };
  }

  function isHr(l) {
    if (indent(l) > 3) return false;
    var ch = '', count = 0;
    for (var k = 0; k < l.length; k++) {
      var c = l[k];
      if (c === ' ' || c === '\t') continue;
      if (c !== '-' && c !== '*' && c !== '_') return false;
      if (ch && c !== ch) return false;
      ch = c;
      count++;
    }
    return count >= 3;
  }

  function setext(l) {
    if (indent(l) > 3) return 0;
    var t = trim(l);
    if (!t) return 0;
    var ch = t[0];
    if (ch !== '=' && ch !== '-') return 0;
    for (var k = 1; k < t.length; k++) {
      if (t[k] !== ch) return 0;
    }
    return ch === '=' ? 1 : 2;
  }

  function quoteStrip(l) {
    if (indent(l) > 3) return null;
    var t = ltrim(l);
    if (t[0] !== '>') return null;
    return t[1] === ' ' || t[1] === '\t' ? t.slice(2) : t.slice(1);
  }

  function item(l) {
    var ind = indent(l);
    if (ind > 3) return null;
    var t = ltrim(l), k = 0, ordered = false;
    if (t[0] === '-' || t[0] === '+' || t[0] === '*') {
      k = 1;
    } else {
      while (k < t.length && k < 10 && t[k] >= '0' && t[k] <= '9') k++;
      if (k === 0 || k > 9 || (t[k] !== '.' && t[k] !== ')')) return null;
      ordered = true;
      k++;
    }
    var rest = t.slice(k);
    if (rest && rest[0] !== ' ' && rest[0] !== '\t') return null;
    var sp = 0;
    while (sp < rest.length && (rest[sp] === ' ' || rest[sp] === '\t')) sp++;
    var empty = sp === rest.length;
    if (empty || sp > 4) sp = 1;
    return {
      ordered: ordered,
      ch: t[k - 1],
      start: ordered ? parseInt(t.slice(0, k - 1), 10) : 0,
      off: ind + k + sp,
      first: empty ? '' : rest.slice(sp),
      empty: empty
    };
  }

  function cells(l) {
    var t = trim(l), out = [], cur = '', lead = t[0] === '|', trail = false;
    for (var k = 0; k < t.length; k++) {
      var c = t[k];
      if (c === '\\' && k + 1 < t.length) {
        var d = t[k + 1];
        cur += d === '|' ? '|' : c + d;
        k++;
        trail = false;
        continue;
      }
      if (c === '|') {
        out.push(cur);
        cur = '';
        trail = k === t.length - 1;
        continue;
      }
      cur += c;
    }
    out.push(cur);
    if (lead) out.shift();
    if (trail) out.pop();
    return out.map(trim);
  }

  function delimCell(c) {
    var a = 0, b = c.length;
    if (c[a] === ':') a++;
    if (b > a && c[b - 1] === ':') b--;
    if (b <= a) return false;
    for (var k = a; k < b; k++) {
      if (c[k] !== '-') return false;
    }
    return true;
  }

  function tableAt(lines, i) {
    if (i + 1 >= lines.length) return 0;
    var h = lines[i], d = lines[i + 1];
    if (indent(h) > 3 || indent(d) > 3 || h.indexOf('|') < 0 || d.indexOf('|') < 0 || d.indexOf('-') < 0) return 0;
    var dc = cells(d);
    if (!dc.length || dc.length > 128) return 0;
    for (var k = 0; k < dc.length; k++) {
      if (!delimCell(dc[k])) return 0;
    }
    return cells(h).length === dc.length ? dc.length : 0;
  }

  function interrupts(lines, i) {
    var l = lines[i];
    if (fenceOpen(l) || atx(l) || isHr(l) || quoteStrip(l) !== null) return true;
    var it = item(l);
    if (it && !it.empty && (!it.ordered || it.start === 1)) return true;
    return tableAt(lines, i) > 0;
  }

  function blocks(lines, depth) {
    if (depth > MAX_DEPTH) return [{ t: 'plain', v: lines.map(rtrim).join('\n').trim() }];
    var out = [], i = 0, n = lines.length, l, k;
    while (i < n) {
      var line = lines[i];
      if (blank(line)) {
        i++;
        continue;
      }

      if (indent(line) >= 4) {
        var code = [];
        while (i < n && (blank(lines[i]) || indent(lines[i]) >= 4)) {
          code.push(stripCols(lines[i], 4));
          i++;
        }
        while (code.length && blank(code[code.length - 1])) code.pop();
        out.push({ t: 'code', v: code.join('\n') });
        continue;
      }

      var f = fenceOpen(line);
      if (f) {
        var body = [];
        i++;
        while (i < n && !fenceClose(lines[i], f)) {
          body.push(stripCols(lines[i], f.ind));
          i++;
        }
        i++;
        out.push({ t: 'code', v: body.join('\n') });
        continue;
      }

      var h = atx(line);
      if (h) {
        out.push(h);
        i++;
        continue;
      }

      if (isHr(line)) {
        out.push({ t: 'hr' });
        i++;
        continue;
      }

      if (quoteStrip(line) !== null) {
        var inner = [];
        while (i < n) {
          l = lines[i];
          var s = quoteStrip(l);
          if (s !== null) {
            inner.push(s);
            i++;
            continue;
          }
          if (blank(l) || !inner.length) break;
          var prev = inner[inner.length - 1];
          if (blank(prev) || fenceOpen(prev) || indent(prev) >= 4 || item(l) || interrupts(lines, i)) break;
          inner.push(l);
          i++;
        }
        out.push({ t: 'quote', b: blocks(inner, depth + 1) });
        continue;
      }

      var it = item(line);
      if (it) {
        var list = { t: 'list', ordered: it.ordered, start: it.start, items: [], loose: false };
        var gap = false;
        while (i < n) {
          var cur = item(lines[i]);
          if (!cur || cur.ordered !== it.ordered || cur.ch !== it.ch || isHr(lines[i])) break;
          if (gap) list.loose = true;
          var part = [cur.first];
          i++;
          while (i < n) {
            l = lines[i];
            if (blank(l)) {
              part.push('');
              i++;
              continue;
            }
            if (indent(l) >= cur.off) {
              part.push(stripCols(l, cur.off));
              i++;
              continue;
            }
            if (blank(part[part.length - 1]) || item(l) || interrupts(lines, i)) break;
            part.push(ltrim(l));
            i++;
          }
          gap = false;
          while (part.length > 1 && blank(part[part.length - 1])) {
            part.pop();
            gap = true;
          }
          for (k = 1; k < part.length; k++) {
            if (blank(part[k])) list.loose = true;
          }
          list.items.push(blocks(part, depth + 1));
        }
        out.push(list);
        continue;
      }

      if (depth === 0 && line === '<table>') {
        const html = htmlTable(lines, i);
        if (html) {
          out.push(html);
          i = html.next;
          continue;
        }
      }
      var cols = tableAt(lines, i);
      if (cols) {
        var head = cells(line), rows = [], firstLine = i;
        i += 2;
        while (i < n && !blank(lines[i]) && !interrupts(lines, i)) {
          if ((rows.length + 1) * cols > 60000) break;
          var raw = cells(lines[i]), row = [];
          if (raw.length > cols) break;
          for (k = 0; k < cols; k++) row.push(raw[k] || '');
          rows.push(row);
          i++;
        }
        out.push({ t: 'table', head: head, rows: rows, line: depth ? null : firstLine });
        continue;
      }

      var para = [ltrim(line)], level = 0;
      i++;
      while (i < n) {
        l = lines[i];
        if (blank(l)) break;
        level = setext(l);
        if (level) {
          i++;
          break;
        }
        if (interrupts(lines, i)) break;
        para.push(ltrim(l));
        i++;
      }
      var text = rtrim(para.join('\n'));
      out.push(level ? { t: 'h', level: level, v: text } : { t: 'p', v: text });
    }
    return out;
  }

  function htmlTable(lines, i) {
    const rows = [], start = i++;
    const pattern = /<(td|th)(?: rowspan="([1-9]\d{0,3})")?(?: colspan="([1-9]\d{0,3})")?>((?:[^<]|<br>)*)<\/\1>/gy;
    while (i < lines.length && lines[i] !== '</table>') {
      const line = lines[i++];
      if (!line.startsWith('<tr>') || !line.endsWith('</tr>')) return null;
      const row = [];
      let at = 4;
      while (at < line.length - 5) {
        pattern.lastIndex = at;
        const m = pattern.exec(line);
        if (!m || row.length >= 1024 || Number(m[3]) > 1000) return null;
        const value = m[4].replaceAll('<br>', '\n').replaceAll('&lt;', '<').replaceAll('&gt;', '>').replaceAll('&quot;', '"').replaceAll('&amp;', '&');
        row.push({ tag: m[1], rowspan: Number(m[2] || 1), colspan: Number(m[3] || 1), value });
        at = pattern.lastIndex;
      }
      rows.push(row);
    }
    if (i >= lines.length || !rows.length) return null;
    return { t: 'table', line: start, rows, next: i + 1 };
  }

  function cell(tag, raw, needle, line, row, column) {
    const e = el(tag);
    let text;
    if (typeof raw === 'string') {
      text = inline(e, raw, needle);
    } else {
      e.rowSpan = raw.rowspan;
      e.colSpan = raw.colspan;
      text = raw.value;
      put(e, text, marker(text, needle));
    }
    e.setAttribute('data-cell', text);
    if (line != null) {
      e.setAttribute('data-line', line);
      e.setAttribute('data-row', row);
      e.setAttribute('data-column', column);
    }
    e.tabIndex = row === 0 && column === 0 ? 0 : -1;
    e.title = 'Inspect source';
    if (!text) e.setAttribute('aria-label', 'Empty cell');
    return e;
  }

  function drawTable(b, parent, needle) {
    const table = el('table'), body = el('tbody');
    if (b.head) {
      const head = el('thead'), tr = el('tr');
      b.head.forEach((s,c) => tr.appendChild(cell('th',s,needle,b.line,0,c)));
      head.appendChild(tr);
      table.appendChild(head);
    }
    table.appendChild(body);
    parent.appendChild(table);
    const total = b.rows.length, lead = b.head ? 1 : 0;
    const batch = Math.max(1, Math.min(250, Math.floor(1500 / (b.head || b.rows[0]).length)));
    const chunks = Math.ceil(total / batch), loaded = [], firsts = new Map();
    const more = el('button');
    let shown = 0, gaps = [], jumps = null;
    function load(k) {
      let at = 0;
      while (at < loaded.length && loaded[at] < k) at++;
      const rows = doc.createDocumentFragment(), end = Math.min(total, (k + 1) * batch);
      for (let r = k * batch; r < end; r++) {
        const tr = el('tr');
        b.rows[r].forEach((s,c) => tr.appendChild(cell(b.head ? 'td' : s.tag,s,needle,b.line,r+lead,c)));
        rows.appendChild(tr);
      }
      const first = rows.firstChild;
      body.insertBefore(rows, at < loaded.length ? firsts.get(loaded[at]) : null);
      loaded.splice(at, 0, k);
      firsts.set(k, first);
      shown += end - k * batch;
    }
    function reach(td, k) {
      const button = el('button');
      button.type = 'button';
      button.className = 'soft table-more';
      button.textContent = 'Show rows '+(k * batch + 1 + lead)+'–'+(Math.min(total, (k + 1) * batch) + lead);
      button.addEventListener('click', () => go(reveal(k)));
      td.appendChild(button);
    }
    function arrange() {
      gaps.forEach(g => g.remove());
      gaps = [];
      for (let j = 1; j < loaded.length; j++) {
        const from = loaded[j - 1] + 1, to = loaded[j] - 1;
        if (from > to) continue;
        const tr = el('tr'), td = el('td');
        td.colSpan = b.head ? b.head.length : b.rows[0].reduce((n, c) => n + c.colspan, 0);
        reach(td, from);
        if (to > from) {
          td.appendChild(tx(' '));
          reach(td, to);
        }
        tr.appendChild(td);
        body.insertBefore(tr, firsts.get(loaded[j]));
        gaps.push(tr);
      }
      if (loaded[loaded.length - 1] + 1 < chunks) more.textContent = 'Show more rows · '+shown+' of '+total;
      else more.remove();
      if (loaded.length === chunks) tables.delete(table);
    }
    function reveal(k) {
      if (!firsts.has(k)) {
        load(k);
        arrange();
      }
      return firsts.get(k);
    }
    function go(tr) {
      const next = tr?.cells[0];
      next?.focus({ preventScroll: true });
      next?.scrollIntoView({block: 'nearest', inline: 'nearest'});
    }
    if (!total) return;
    load(0);
    if (chunks > 1) {
      more.type = 'button';
      more.className = 'soft table-more';
      more.addEventListener('click', () => go(reveal(loaded[loaded.length - 1] + 1)));
      parent.appendChild(more);
      arrange();
    }
    if (chunks <= 1 || b.line == null) return;
    tables.set(table, { line: b.line, show(row) {
      const r = row - lead, k = Math.floor(r / batch);
      if (r < 0 || r >= total || firsts.has(k)) return;
      if (jumps === null) jumps = !!b.head || !b.rows.some(x => x.some(c => c.rowspan > 1));
      if (jumps) reveal(k);
    } });
  }

  function locate(root, line, row, column) {
    if (![line, row, column].every(n => Number.isSafeInteger(n) && n >= 0)) return null;
    const at = '[data-cell][data-line="'+line+'"][data-row="'+row+'"][data-column="'+column+'"]';
    const found = root.querySelector(at);
    if (found) return found;
    for (const table of root.querySelectorAll('table')) {
      const t = tables.get(table);
      if (t && t.line === line) {
        t.show(row);
        return table.querySelector(at);
      }
    }
    return null;
  }

  function draw(bs, parent, needle, tight) {
    for (var k = 0; k < bs.length; k++) {
      var b = bs[k], e, q;
      if (b.t === 'p') {
        if (tight) {
          inline(parent, b.v, needle);
        } else {
          e = el('p');
          inline(e, b.v, needle);
          parent.appendChild(e);
        }
      } else if (b.t === 'h') {
        e = el('h' + b.level);
        inline(e, b.v, needle);
        parent.appendChild(e);
      } else if (b.t === 'code') {
        var pre = el('pre');
        e = el('code');
        put(e, b.v, marker(b.v, needle));
        pre.appendChild(e);
        parent.appendChild(pre);
      } else if (b.t === 'hr') {
        parent.appendChild(el('hr'));
      } else if (b.t === 'quote') {
        e = el('blockquote');
        draw(b.b, e, needle, false);
        parent.appendChild(e);
      } else if (b.t === 'list') {
        e = el(b.ordered ? 'ol' : 'ul');
        if (b.ordered && b.start !== 1) e.setAttribute('start', String(b.start));
        for (q = 0; q < b.items.length; q++) {
          var li = el('li');
          draw(b.items[q], li, needle, !b.loose);
          e.appendChild(li);
        }
        parent.appendChild(e);
      } else if (b.t === 'table') {
        drawTable(b, parent, needle);
      } else {
        plain(parent, b.v, needle);
      }
    }
  }

  function render(markdown, find) {
    var frag = doc.createDocumentFragment();
    var src = String(markdown == null ? '' : markdown).replace(/\r\n?/g, '\n').replace(/\u0000/g, '\uFFFD');
    var needle = typeof find === 'string' ? find : '';
    if (src.length <= 2000000 && (src.startsWith('|') || src.startsWith('<table>\n'))) {
      const lines = src.split('\n');
      if (lines.length <= 50000) {
        const html = lines[0] === '<table>' && htmlTable(lines, 0);
        if (html && !lines.slice(html.next).some(l => !blank(l))) {
          drawTable(html, frag, needle);
          return frag;
        }
        const cols = tableAt(lines,0);
        if (cols && lines.slice(2).every(l => blank(l) || l.startsWith('|') && l.endsWith('|'))) {
          const rows = [];
          for (const l of lines.slice(2)) {
            if (blank(l)) break;
            const row = cells(l);
            if (row.length !== cols) break;
            rows.push(row);
          }
          if (!lines.slice(rows.length+2).some(l => !blank(l))) {
            drawTable({head: cells(lines[0]), line: 0, rows}, frag, needle);
            return frag;
          }
        }
      }
    }
    if (src.length > MAX_SOURCE) {
      var raw = el('pre');
      raw.appendChild(tx(src));
      frag.appendChild(raw);
      return frag;
    }
    var lines = src.split('\n');
    if (lines.length > MAX_LINES) {
      frag.appendChild(tx(src));
      return frag;
    }
    draw(blocks(lines, 0), frag, needle, false);
    return frag;
  }

  window.LibrarianEdition = Object.freeze({ render, findAll, locate });
})();
