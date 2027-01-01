(function () {
  'use strict';
  const { $, tag, icon, human, quantity, error } = window.studioUI;
  const batch = 50;
  const reading = new Set(['content', 'index', 'contents', 'divider']);
  const reasons = new Map([
    ['adjacent_schedules', 'Check the boundary between two schedules'],
    ['redaction_overlap', 'Words touching redaction marks'],
    ['covered_text', 'Words under solid fills'],
    ['overlay_survey_incomplete', 'Incomplete annotation survey'],
    ['redaction_check_incomplete', 'Incomplete redaction check'],
    ['redaction_annotations', 'Redaction marks'],
    ['signature_fields', 'Signature fields']
  ]);
  const visible = b => !b.removed && b.role !== 'hidden' && reading.has(b.layer);
  const groupStart = i => Math.floor(Math.max(0, i) / batch) * batch;
  const compact = text => String(text ?? '').slice(0, 240).replace(/\s+/g, ' ').trim();

  function field(label, value) {
    const input = tag('input');
    input.type = 'search';
    input.placeholder = label;
    input.setAttribute('aria-label', label);
    input.autocomplete = 'off';
    input.spellcheck = false;
    input.value = value;
    return input;
  }

  function action(label, glyph) {
    const button = tag('button', 'icon-only');
    button.type = 'button';
    button.title = label;
    button.setAttribute('aria-label', label);
    button.append(icon(glyph));
    return button;
  }

  function mark(row, current) {
    row.classList.toggle('sel', current);
    if (current) row.setAttribute('aria-current', 'true');
    else row.removeAttribute('aria-current');
  }

  window.studioNavigator = function (api) {
    const root = $('navContent');
    let tab, info, selected, tools, list, pager, primary, controls, rows;
    let scope, filter, find, issueOffset, sensitive, ordered;
    let sectionQuery = '', followSection;
    let observer, loading = false;
    const pending = new Map();
    const inView = new Set();

    // scrollIntoView also moves ancestors outside the navigator.
    function revealRow(row) {
      if (!row) return;
      const box = list.getBoundingClientRect();
      const rect = row.getBoundingClientRect();
      const above = rect.top - box.top - 7;
      const below = rect.bottom - box.bottom + 7;
      if (above < 0) list.scrollTop += above;
      else if (below > 0) list.scrollTop += Math.min(above, below);
    }

    function focusRow(row) {
      row?.focus({ preventScroll: true });
      revealRow(row);
    }

    function resetRows() {
      rows?.abort();
      rows = new AbortController();
      observer?.disconnect();
      observer = null;
      pending.clear();
      inView.clear();
      list.replaceChildren();
      list.scrollTop = 0;
      pager.replaceChildren();
      pager.hidden = true;
    }

    function close() {
      followSection = null;
      if (tab === 'find') find.scroll = list.scrollTop;
      controls?.abort();
      if (list) resetRows();
      root.replaceChildren();
      tab = info = selected = primary = tools = list = pager = ordered = sensitive = null;
    }

    function clear() {
      close();
      sectionQuery = '';
      filter = '';
      scope = 'reading';
      issueOffset = 0;
      find = { query: '', include_hidden: false, include_removed: false, submitted: false,
        result: null, offset: 0, history: [], scroll: 0 };
    }

    function show(next, data) {
      if (!next || !data) return close();
      const revision = data.summary.version.revision;
      if (tab === 'blocks' && next === tab && info.page.page.page === data.page.page.page) {
        if (find.revision !== revision) {
          find.revision = revision;
          resetSearch();
        }
        info = data;
        ordered = data.page.blocks.slice().sort((a, b) => a.order - b.order);
        return select(data.block);
      }
      if (find.revision === revision && tab === 'sections' && next === tab) {
        info = data;
        return select(data.block);
      }
      if (find.revision === revision && tab === 'find' && next === 'find') {
        info = data;
        selected = data.block;
        return;
      }
      close();
      if (find.revision !== revision) {
        find.revision = revision;
        resetSearch();
      }
      tab = next;
      info = data;
      selected = data.block;
      controls = new AbortController();
      tools = tag('div', 'nav-tools');
      list = tag('div', 'scroll-list');
      pager = tag('div', 'nav-paging');
      pager.hidden = true;
      root.append(tools, list, pager);
      if (tab === 'find') return buildFind();
      if (tab === 'sections') return buildSections();
      if (tab === 'blocks') return buildBlocks();
      sensitive = new Set(data.summary.sensitive_pages);
      if (tab === 'issues') return issues(issueOffset);
      pages(groupStart(data.page.page.page - 1));
    }

    function select(block) {
      selected = block;
      if (tab === 'sections') followSection?.();
      if (tab === 'blocks') blocks(true);
    }

    function focus() {
      const target = primary || list?.querySelector('.sel') || list?.querySelector('button');
      if (target === primary && primary) {
        primary.focus({ preventScroll: true });
        primary.select();
      } else focusRow(target);
    }

    function tip(message) {
      const text = tag('div', 'list-tip', message);
      text.setAttribute('role', 'status');
      list.append(text);
    }

    function item(title, detail, destination, leading, signal = false) {
      const row = tag('button', signal ? 'item signal' : 'item');
      row.type = 'button';
      const body = tag('div');
      body.append(tag('div', 'cap', title));
      if (detail) body.append(tag('small', '', detail));
      if (leading) row.append(leading);
      row.append(body);
      const { signal: lifetime } = rows;
      row.addEventListener('click', async event => {
        // A temporary lock can blur the button before select rebuilds it.
        const keep = !event.detail && document.activeElement === row && (tab === 'blocks' || tab === 'find' || tab === 'sections');
        const owner = list;
        const guard = keep && new AbortController();
        if (guard) {
          const relinquish = () => guard.abort();
          const options = { capture: true, signal: guard.signal };
          document.addEventListener('focusin', relinquish, options);
          document.addEventListener('pointerdown', relinquish, options);
        }
        try {
          const ok = await api.go(keep && destination.focus ? { ...destination, focus: false } : destination);
          if (ok === false || !guard || guard.signal.aborted || owner !== list || document.activeElement !== document.body) return;
          // Find retains the exact hit node; never substitute another range in its block.
          const target = tab === 'blocks' ? list.querySelector('.sel') : row;
          if (list.contains(target) && (target === row || target.dataset.block === row.dataset.block)) focusRow(target);
        } catch (e) { if (!lifetime.aborted) error(e); }
        finally { guard?.abort?.(); }
      }, { signal: lifetime });
      list.append(row);
      return row;
    }

    function paging(offset, length, total, move, previous = Math.max(0, offset - batch)) {
      const end = offset + length;
      if (!offset && end >= total) return;
      const back = action('Previous group', 'prev');
      const next = action('Next group', 'next');
      back.disabled = !offset;
      next.disabled = !length || end >= total;
      const options = { signal: rows.signal };
      async function turn(event, start) {
        if (event.detail || document.activeElement !== event.currentTarget) return move(start);
        // Park focus on the surviving list while a search group is in flight.
        const owner = list;
        owner.tabIndex = -1;
        owner.focus({ preventScroll: true });
        await move(start);
        if (owner === list && document.activeElement === owner) focusRow(list.querySelector('button.item'));
      }
      back.addEventListener('click', e => turn(e, previous), options);
      next.addEventListener('click', e => turn(e, end), options);
      const range = tag('span', '', length ? `${offset + 1}–${end} of ${total}` : `0 of ${total}`);
      range.setAttribute('role', 'status');
      pager.append(back, range, next);
      pager.hidden = false;
    }

    // A request can outlive its list. Only its completion releases the shared slot.
    async function pump() {
      if (loading || !observer || document.hidden || !list.clientWidth ||
          getComputedStyle(list).visibility !== 'visible') return;
      const bounds = list.getBoundingClientRect();
      for (const box of inView) {
        const rect = box.getBoundingClientRect();
        if (rect.bottom <= bounds.top || rect.top >= bounds.bottom) continue;
        const number = pending.get(box);
        observer.unobserve(box);
        pending.delete(box);
        inView.delete(box);
        const { signal } = rows;
        loading = true;
        try {
          const uri = await api.thumb(number);
          if (signal.aborted) return;
          if (typeof uri !== 'string' || !uri.startsWith('data:image/png;base64,')) {
            throw new Error('Invalid page preview.');
          }
          const img = tag('img');
          img.alt = '';
          img.draggable = false;
          img.src = uri;
          await img.decode();
          if (!signal.aborted) box.replaceChildren(img);
        } catch (e) {
          if (!signal.aborted) {
            box.title = 'Preview unavailable';
            box.replaceChildren(icon('alert'));
            error(e);
          }
        } finally {
          loading = false;
          pump();
        }
        return;
      }
    }

    function pages(offset) {
      resetRows();
      const all = info.summary.pages;
      const current = info.page.page.page;
      const chunk = all.slice(offset, offset + batch);
      const flagged = new Set(info.issues.map(f => f.page));
      observer = new IntersectionObserver((entries, source) => {
        if (source !== observer) return;
        for (const entry of entries) {
          if (entry.isIntersecting && pending.has(entry.target)) inView.add(entry.target);
          else inView.delete(entry.target);
        }
        pump();
      }, { root: list });
      document.addEventListener('visibilitychange', pump, { signal: rows.signal });
      let active;
      for (const p of chunk) {
        const thumb = tag('span', 'thumb');
        thumb.append(icon('file'));
        const labels = [];
        if (sensitive.has(p.page)) labels.push('Sensitive');
        if (flagged.has(p.page)) labels.push('Findings');
        if (p.local || p.embedded) labels.push(p.local ? 'Local OCR' : 'Embedded OCR');
        else if (p.kind === 'image_only' || (!p.native && p.images)) labels.push('Image only');
        else if (p.native) labels.push('Native text');
        const row = item(`Page ${p.page}`, labels.join(' · '), { page: p.page }, thumb,
          flagged.has(p.page) || sensitive.has(p.page));
        if (p.page === current) active = row;
        pending.set(thumb, p.page);
        observer.observe(thumb);
      }
      tools.replaceChildren();
      if (active) mark(active, true);
      else if (all.length) {
        const jump = tag('button', '', `Current page ${current}`);
        jump.addEventListener('click', () => pages(groupStart(current - 1)), { signal: rows.signal });
        tools.append(jump);
      }
      paging(offset, chunk.length, all.length, pages);
      revealRow(active);
    }

    function buildSections() {
      primary = field('Filter headings', sectionQuery);
      const trail = tag('div', 'section-trail');
      const status = tag('span', 'section-total');
      status.setAttribute('role', 'status');
      const options = { signal: controls.signal };
      tools.append(primary, trail, status);
      let path = [], result, request = 0, delay, queued = false;
      let start = 0;
      const target = () => {
        if (selected && info.page.blocks.includes(selected) && visible(selected)) return selected;
        // A page turn may have no explicit selection.
        let first;
        for (const b of info.page.blocks) {
          if (visible(b) && (!first || b.order < first.order)) first = b;
        }
        return first;
      };
      const span = s => s.last_page === s.page ? String(s.page) : s.page + '–' + s.last_page;
      const context = s => [
        'PDF ' + span(s), 'Level ' + s.level, human(s.evidence),
        s.edited ? 'Edited' : '', s.block_id
      ].filter(Boolean).join(' · ');

      function drawPath(data, here) {
        path = data?.items || [];
        trail.replaceChildren();
        if (!path.length) return;
        const label = tag('div', 'section-here', selected === here ? 'Selection' : 'Page start');
        trail.append(label);
        for (const s of path) {
          const row = tag('button', '', compact(s.title));
          row.type = 'button';
          row.title = s.title + '\n' + context(s);
          row.setAttribute('aria-label', 'Jump to ' + compact(s.title) + ', page ' + s.page);
          row.addEventListener('click', () => api.go({page:s.page, id:s.block_id, sectionTarget:data.target}));
          trail.append(row);
        }
      }

      function highlight(follow) {
        const current = path.at(-1)?.block_id;
        for (const row of list.querySelectorAll('.section-entry')) {
          mark(row, row.dataset.block === current);
        }
        if (follow) revealRow(list.querySelector('.sel'));
      }

      async function display(offset, follow = false) {
        const token = ++request;
        const live = () => token === request && !options.signal.aborted;
        const query = sectionQuery.trim();
        const here = target();
        status.textContent = 'Reading headings…';
        try {
          if (follow) {
            const data = here ? await api.sections({at:here.id}) : null;
            if (!live()) return;
            drawPath(data, here);
            if (!query && path.length) offset = groupStart(path.at(-1).ordinal - 1);
          }
          if (result?.offset !== offset || result?.query !== query) {
            result = null;
            resetRows();
            const data = await api.sections({offset, limit:batch, ...(query ? {query} : {})});
            if (!live()) return;
            start = offset;
            result = {...data, query};
            for (const s of data.items) {
              const row = item(compact(s.title), '', {page:s.page, id:s.block_id, sectionTarget:data.target});
              row.dataset.block = s.block_id;
              row.classList.add('section-entry');
              row.style.setProperty('--tier', String(s.level - 1));
              row.title = s.title + '\n' + context(s);
              const num = tag('span', 'section-page', String(s.page));
              num.setAttribute('aria-label', 'PDF page ' + s.page);
              row.append(num);
              row.setAttribute('aria-label', compact(s.title) + ', level ' + s.level + ', page ' + s.page +
                (s.edited ? ', edited' : ''));
              if (s.edited) row.classList.add('edited');
            }
            if (!data.items.length) {
              tip(query ? 'No matching headings. Clear the filter or search all text in Find.' :
                'No visible headings in this revision. Use Pages or Find text.');
            }
            paging(offset, data.items.length, data.total, n => display(n));
          }
          highlight(follow && !query);
          status.textContent = quantity(result.total, query ? 'result' : 'heading');
        } catch (e) {
          if (!live() || e.name === 'AbortError') return;
          result = null;
          resetRows();
          trail.replaceChildren();
          status.textContent = 'Headings unavailable';
          tip('Refresh the project and try again.');
          error(e);
        }
      }

      // A page change installs the new page before its selection. Coalesce
      // both notifications and discard requests from earlier selections.
      followSection = () => {
        if (queued) return;
        queued = true;
        queueMicrotask(() => {
          queued = false;
          if (options.signal.aborted) return;
          clearTimeout(delay);
          display(start, true);
        });
      };
      function searchSections() {
        sectionQuery = primary.value;
        ++request;
        clearTimeout(delay);
        result = null;
        start = 0;
        resetRows();
        status.textContent = 'Reading headings…';
        delay = setTimeout(() => display(0, true), 150);
      }
      options.signal.addEventListener('abort', () => clearTimeout(delay), {once:true});
      primary.addEventListener('input', searchSections, options);
      primary.addEventListener('keydown', async event => {
        if (event.isComposing) return;
        if (event.key === 'Escape' && primary.value) {
          event.preventDefault();
          primary.value = '';
          searchSections();
          return;
        }
        if (event.key !== 'Enter' && event.key !== 'ArrowDown') return;
        event.preventDefault();
        const owner = primary;
        if (!result) {
          clearTimeout(delay);
          await display(0, true);
        }
        if (!options.signal.aborted && document.activeElement === owner) {
          focusRow(list.querySelector('.sel') || list.querySelector('button.item'));
        }
      }, options);
      list.addEventListener('keydown', event => {
        const row = event.target.closest('.section-entry');
        if (!row || event.metaKey || event.altKey || event.ctrlKey) return;
        if (event.key === 'Escape') {
          event.preventDefault();
          primary.focus();
        } else if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
          event.preventDefault();
          focusRow(event.key === 'ArrowDown' ? row.nextElementSibling : row.previousElementSibling);
        }
      }, options);
      followSection();
    }

    function buildBlocks() {
      ordered = info.page.blocks.slice().sort((a, b) => a.order - b.order);
      primary = field('Filter page blocks', filter);
      const mode = tag('select');
      mode.setAttribute('aria-label', 'Block scope');
      for (const [value, label] of [['reading', 'Reading content'], ['all', 'All layers and removed']]) {
        const option = tag('option', '', label);
        option.value = value;
        mode.append(option);
      }
      mode.value = scope;
      const options = { signal: controls.signal };
      primary.addEventListener('input', () => { filter = primary.value; blocks(false); }, options);
      mode.addEventListener('change', () => { scope = mode.value; blocks(false); }, options);
      tools.append(primary, mode);
      blocks(true);
    }

    function blocks(reveal, offset = 0) {
      const active = document.activeElement;
      const key = reveal && active?.parentElement === list && active.matches(':focus-visible')
        ? active.dataset.block : undefined;
      const scroll = list.scrollTop;
      resetRows();
      const needle = filter.trim().toLowerCase();
      const matches = text => text?.toLowerCase().includes(needle);
      const entries = ordered.filter(b => (scope === 'all' || visible(b)) &&
        (!needle || matches(b.text) || matches(human(b.role)) || matches(human(b.layer)) ||
          b.cells?.some(c => matches(c.text))));
      const index = entries.findIndex(b => b.id === selected?.id);
      const cursor = key == null ? -1 : entries.findIndex(b => String(b.id) === key);
      if (reveal) offset = groupStart(cursor >= 0 ? cursor : index);
      let restore;
      function add(b, outside) {
        const notes = [];
        if (outside) notes.push('Outside filter');
        if (b.removed) notes.push('Removed');
        if (!reading.has(b.layer)) notes.push(human(b.layer));
        if (b.role === 'table') notes.push(`${b.rows} × ${b.cols}`);
        if (b.role === 'picture' && !b.text) notes.push(b.image_asset ? 'Attached image' : 'PDF crop');
        const sample = b.role === 'table' ? b.cells?.slice(0, 4).map(c => compact(window.studioScripts.display(c))).join(' · ') : compact(window.studioScripts.display(b));
        if (sample) notes.push(sample);
        const number = ordered.indexOf(b) + 1;
        const row = item(human(b.role), notes.join(' · '), { page: info.page.page.page, id: b.id },
          tag('span', 'number', number));
        row.dataset.block = b.id;
        if (row.dataset.block === key) restore = row;
        if (b.role === 'picture' && b.bbox) {
          const { x, y, w, h } = b.bbox;
          if ([x, y, w, h].every(Number.isFinite)) {
            row.setAttribute('aria-label', [`Picture ${number}`, `Page ${info.page.page.page}`,
              `PDF points: x ${x}, y ${y}, width ${w}, height ${h}`, ...notes].join(', '));
          }
        }
        mark(row, b.id === selected?.id);
      }
      if (reveal && selected && index < 0) {
        const extra = ordered.find(b => b.id === selected.id);
        if (extra) add(extra, true);
      }
      const chunk = entries.slice(offset, offset + batch);
      for (const b of chunk) add(b, false);
      if (!list.childElementCount) tip('No blocks in this view.');
      paging(offset, chunk.length, entries.length, start => blocks(false, start));
      if (restore && document.activeElement === document.body) {
        list.scrollTop = scroll;
        focusRow(restore);
      } else if (reveal) revealRow(list.querySelector('.sel'));
    }

    function issues(offset) {
      resetRows();
      const all = info.issues;
      issueOffset = Math.min(offset, groupStart(all.length - 1));
      tools.replaceChildren();
      if (sensitive.size) tools.append(tag('span', '', `${quantity(sensitive.size, 'sensitive page')} in this document`));
      const chunk = all.slice(issueOffset, issueOffset + batch);
      for (const f of chunk) {
        const label = reasons.get(f.reason) || human(f.reason);
        const detail = `${label} · ${f.count}`;
        const row = item(`Page ${f.page}${sensitive.has(f.page) ? ' · Sensitive' : ''}`, detail,
          { page: f.page, markers: { words: f.words ?? [] }, finding: f }, null, true);
        mark(row, f.page === info.page.page.page);
      }
      if (!all.length) tip('No source findings recorded.');
      paging(issueOffset, chunk.length, all.length, issues);
    }

    function resetSearch() {
      find.result = null;
      find.offset = find.scroll = 0;
      find.history = [];
    }

    function draft() {
      find.query = primary.value;
      find.submitted = false;
      resetSearch();
      resetRows();
      tip('Press Enter to find literal text throughout the document.');
    }

    function buildFind() {
      primary = field('Find in document', find.query);
      const run = action('Find text', 'search');
      run.classList.add('primary');
      const options = { signal: controls.signal };
      primary.addEventListener('input', draft, options);
      primary.addEventListener('keydown', e => {
        if (e.key !== 'Enter' || e.isComposing) return;
        e.preventDefault();
        e.stopPropagation();
        submit();
      }, options);
      run.addEventListener('click', submit, options);
      tools.append(primary);
      for (const [key, name] of [['include_hidden', 'Hidden'], ['include_removed', 'Removed']]) {
        const label = tag('label');
        const box = tag('input');
        box.type = 'checkbox';
        box.checked = find[key];
        box.setAttribute('aria-label', `Include ${name.toLowerCase()} blocks`);
        box.addEventListener('change', () => { find[key] = box.checked; draft(); }, options);
        label.append(box, name);
        tools.append(label);
      }
      tools.append(run);
      if (find.result) hits();
      else if (find.submitted) search();
      else draft();
    }

    function submit() {
      draft();
      if (!find.query.trim()) return primary.focus({ preventScroll: true });
      if (new TextEncoder().encode(find.query).length > 1024) {
        resetRows();
        tip('Shorten the search to 1,024 UTF-8 bytes or less.');
        return;
      }
      find.submitted = true;
      search();
    }

    async function search() {
      resetRows();
      tip('Searching…');
      const { signal } = rows;
      const { query, include_hidden, include_removed, offset } = find;
      try {
        const result = await api.search({ op: 'search', query, include_hidden, include_removed, offset, limit: batch });
        if (signal.aborted) return;
        find.result = result;
        hits();
      } catch (e) {
        if (signal.aborted) return;
        resetRows();
        tip('Search failed. Press Enter to try again.');
        error(e);
      }
    }

    function hits() {
      resetRows();
      const { offset, total, hits: matches } = find.result;
      for (const h of matches) {
        const cell = h.row == null ? null : { row: h.row, col: h.col };
        const label = cell ? `R${h.row + 1} C${h.col + 1}` : human(h.role);
        const state = h.removed ? 'Removed · ' : !visible(h) ? 'Hidden · ' : '';
        item(`Page ${h.page} · ${label}`, state + h.snippet, { page: h.page, id: h.block_id, cell,
          range: { start: h.start, end: h.end }, matchTarget: find.result.target, focus: true });
      }
      if (!matches.length) tip(total ? 'No more matches.' : 'No matches in this scope.');
      paging(offset, matches.length, total, start => {
        if (start > offset) find.history.push(offset);
        else find.history.pop();
        find.offset = start;
        find.result = null;
        find.scroll = 0;
        return search();
      }, find.history.at(-1));
      list.scrollTop = find.scroll;
    }

    clear();
    return { show, clear, select, focus };
  };
})();
