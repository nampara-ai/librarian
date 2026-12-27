(function () {
  'use strict';

  const roles = ['title', 'heading', 'paragraph', 'list_item', 'code', 'caption', 'footnote', 'header', 'footer', 'page_number'];
  const visible = ['content', 'index', 'contents', 'divider'];
  const { points } = studioUI;
  const encoder = new TextEncoder();
  const name = value => String(value).replaceAll('_', ' ').replace(/^./, c => c.toUpperCase());
  const relations = new Map([
    ['row', 'Row label'], ['section', 'Section'], ['column', 'Column heading'], ['amount', 'Amount part']
  ]);
  const origins = new Map([
    ['native', 'Native text'], ['ocr_layer', 'Embedded OCR'], ['ocr', 'Local OCR'], ['model', 'Model reading']
  ]);
  const tableCautions = new Map([
    ['unknown_headers', 'Column headings are unclear.'],
    ['inferred_headers', 'Some headings were inferred.'],
    ['inferred_group', 'Some column groups were inferred.'],
    ['inferred_suffix', 'A closing parenthesis was linked to the amount beside it.'],
    ['header_crosses_body', 'A heading extends into the data rows.'],
    ['duplicate_header_path', 'Different columns have the same headings.'],
    ['inferred_period_label', 'Some years were read as row labels.'],
    ['inferred_period_section', 'A section was inferred from a series of years.'],
    ['unresolved_row', 'Some rows or row labels are unclear.'],
    ['ambiguous_amount', 'Some amounts are unclear.'],
    ['total_disagrees', 'A total differs from the sum of its rows.'],
    ['total_unchecked', 'A total could not be checked.'],
    ['page_routed', 'The parser flagged this page for further review.'],
    ['continued_units', 'Units were inferred from an earlier table.'],
    ['band_disagrees', 'The PDF layout suggests different links for some amounts.'],
    ['band_unpaired', 'The PDF layout leaves some labels or amounts unmatched.']
  ]);

  function add(parent, tag, cls, text) {
    const el = document.createElement(tag);
    if (cls) el.className = cls;
    if (text != null) el.textContent = text;
    parent.append(el);
    return el;
  }

  // Textarea indices count UTF-16 units and normalize CR and CRLF to LF.
  function selection(text, range) {
    const bytes = encoder.encode(text);
    const {start, end} = range;
    if (!(Number.isInteger(start) && Number.isInteger(end) && start >= 0 && start <= end && end <= bytes.length)) return null;
    const decoder = new TextDecoder('utf-8', {fatal: true, ignoreBOM: true});
    try {
      return [start, end].map(n => decoder.decode(bytes.subarray(0, n)).replaceAll('\r\n', '\n').length);
    } catch { return null; }
  }

  window.studioInspector = function studioInspector(root, api) {
    let current, externalBusy = false, modified = false;
    root.classList.add('ins-root');

    function draft() {
      return modified ? current.capture() : null;
    }

    let publishing = false;
    function restore(saved) {
      if (publishing || root.inert || !current?.restore) return false;
      return current.restore(saved);
    }

    function notify(value) {
      if (!value && !modified) return;
      modified = value;
      const previous = publishing;
      publishing = true;
      try { api.changed(value, draft()); }
      finally { publishing = previous; }
    }

    function lock(showing = true) {
      root.inert = externalBusy || !!current?.pending;
      root.setAttribute('aria-busy', String(root.inert));
      if (root.inert || !showing) current?.clearTrace?.();
      if (!root.inert && current?.returnToCell) {
        current.returnToCell = false;
        current.focus();
      }
    }

    function busy(value, showing = true) {
      externalBusy = !!value;
      lock(showing);
    }

    function discard() {
      if (current && !root.inert) show(current.state);
    }

    async function save() {
      if (!modified) return;
      if (root.inert) throw new Error('The inspector is busy.');
      await current.save();
    }

    function show(state) {
      current?.abort.abort();
      const view = current = {state, abort: new AbortController()};
      const {signal} = view.abort;
      root.addEventListener('drop', event => event.preventDefault(), {signal});
      const {page, block: b, summary, readOnly} = state;
      root.replaceChildren();
      lock();
      notify(false);
      const body = add(root, 'div', 'ins-body');
      const title = add(body, 'header', 'ins-title');
      add(title, 'h2', '', b ? name(b.role) : 'Page overview');
      if (page) add(title, 'span', 'ins-muted', `Page ${page.page.page}`);
      if (readOnly) note(body, 'Read only', true);
      if (!page) return;
      if (!b) {
        const live = page.blocks.filter(item => !item.removed);
        note(body, `${live.length} live blocks · ${live.filter(item => visible.includes(item.layer) && item.role !== 'hidden').length} in reading view`);
        note(body, `${page.width} × ${page.height} pt`);
        if (summary?.sensitive_pages?.includes(page.page.page)) note(body, 'Sensitive page. Source previews may reveal covered text.', true);
        note(body, 'Select a block on the page or in the list to inspect it.');
        return;
      }

      const {id, role, layer} = b;
      const pageNumber = page.page.page;
      const picture = role === 'picture', table = role === 'table';
      const restricted = ['background', 'evidence'].includes(layer);
      const cells = table ? (b.cells || []).slice().sort((a, z) => a.row - z.row || a.col - z.col) : [];
      // A block selection is not a cell address. Prompts and drafts require an exact anchor.
      const anchors = state.cell == null ? [] : cells.filter(c => c.row === state.cell.row && c.col === state.cell.col);
      const index = anchors.length === 1 ? cells.indexOf(anchors[0]) : -1;
      const cell = cells[index];
      view.cell = cell;
      const missingTarget = state.cell != null && !cell;
      const writable = !readOnly && !b.removed && !missingTarget;
      if (missingTarget && !cells.length) note(body, 'Cell not found. Select a valid target before editing.', true);
      const editable = writable && (picture || !restricted) && (!table || !!cell);
      const before = cell ? cell.text : b.text;
      const live = page.blocks.filter(item => !item.removed).sort((a, z) => a.order - z.order);
      const position = live.findIndex(item => item.id === id) + 1;
      const cleanOnly = [];
      // Keep the exact placement until that specific field is edited. A
      // recovered draft may contain both full coordinates and partial input.
      const exact = new Map();
      function raw(control) {
        const base = exact.get(control);
        return base && control.value === base.display ? base.full : control.value;
      }
      function showPoint(control, value) {
        control.value = points(value);
        exact.set(control, {display: control.value, full: String(value)});
        control.title = String(value) + ' pt';
      }
      // Native field undo restores the display string. Retain its exact
      // initial value even through an intervening invalid entry.
      function pointHint(control) {
        const base = exact.get(control);
        if (base) control.title = control.value === base.display ? base.full + ' pt' : '';
      }
      let roleInput, level, destination, order, asset, assetNote, saveButton, revert, status;
      note(body, `${name(layer)} layer${position ? ` · ${position} of ${live.length} on page` : ''}`);
      if (b.removed) note(body, 'Removed from the project view. The source is unchanged.', true);
      else if (!visible.includes(layer) || role === 'hidden') note(body, 'Outside the reading view.', true);
      const label = add(body, 'label', 'ins-field');
      const caption = add(label, 'span', '', picture ? 'Alternative text' : table ? 'Table text' : 'Block text');
      const editor = add(label, 'textarea', 'ins-editor');
      let updateNavigation;
      if (table && cells.length) updateNavigation = cellNavigation();
      editor.value = before;
      editor.readOnly = !editable;
      editor.spellcheck = false;
      editor.autocomplete = 'off';
      editor.dir = 'auto';
      const initial = editor.value;
      view.focus = focusEditor;
      if (table && !cells.length) note(body, 'No cell selected. This table has no cells.');
      else if (writable && !editable && (!table || cell)) note(body, 'Text on this layer is read only.');
      if (writable && picture) imageTools();
      if (writable && !table && !picture) structure();
      if (writable) placement();
      source();
      if (!writable) return;
      const actions = section('Block actions');
      note(actions, 'Save or discard edits before removing this block.');
      cleanOnly.push(button(actions, 'Remove block…', remove, 'danger'));
      const footer = add(root, 'footer', 'ins-footer');
      status = add(footer, 'span', 'ins-muted');
      status.setAttribute('role', 'status');
      revert = button(footer, 'Discard', discard, 'quiet');
      saveButton = button(footer, 'Save', () => save().catch(() => {}), 'primary');
      const controls = {x: destination.x, y: destination.y, width: destination.w, height: destination.h};
      if (order) controls.order = order;
      if (roleInput) Object.assign(controls, {role: roleInput, level});
      if (editable) controls.text = editor;
      const entries = Object.entries(controls);
      // A number input exposes both unfinished numbers and blank values as ''.
      // Keep raw edit strings and use detached native controls for validation.
      const validators = new Map();
      for (const [, control] of entries) {
        if (control.type !== 'number') continue;
        validators.set(control, control.cloneNode());
        control.type = 'text';
        control.inputMode = 'decimal';
      }
      function numeric(control) {
        const validator = validators.get(control);
        validator.value = raw(control);
        return validator.validity.valid ? validator.valueAsNumber : NaN;
      }
      const original = fields();
      view.capture = () => ({kind: 'block', page: pageNumber, id,
        cell: cell ? {row: cell.row, col: cell.col} : null, fields: fields()});
      view.restore = fill;
      view.save = commit;
      body.addEventListener('input', update, {signal});
      body.addEventListener('change', update, {signal});
      update();

      function fields() {
        const values = {originalRole: role};
        for (const [key, control] of entries) values[key] = raw(control);
        if (picture) values.stagedDigest = asset ?? null;
        return values;
      }

      function targetCurrent() {
        return !signal.aborted && !state.readOnly && !b.removed && state.block?.id === id &&
          state.page?.page.page === pageNumber && b.role === role && b.layer === layer &&
          (state.cell == null || (cell && state.cell.row === cell.row && state.cell.col === cell.col));
      }

      function fill(saved) {
        if (saved?.kind !== 'block' || saved.page !== pageNumber || saved.id !== id || !position || !targetCurrent()) return false;
        if (cell ? saved.cell?.row !== cell.row || saved.cell?.col !== cell.col : saved.cell !== null) return false;
        const values = saved.fields;
        if (!values || typeof values !== 'object' || Array.isArray(values) || values.originalRole !== role ||
            Object.keys(values).length !== Object.keys(original).length) return false;
        // Validate the entire form before changing any control. Invalid edits are
        // recoverable; values the controls would silently normalize are not.
        for (const [key] of entries) {
          const value = values[key];
          if (typeof value !== 'string' || (key === 'text' ? /\r/ : /[\r\n]/).test(value)) return false;
        }
        if (roleInput && values.role !== role && !roles.includes(values.role)) return false;
        const digest = picture ? values.stagedDigest : null;
        if (digest !== null && (typeof digest !== 'string' || !/^[a-f0-9]{64}$/.test(digest) || digest === b.image_asset)) return false;
        for (const [key, control] of entries) {
          if (Object.values(destination).includes(control) && original[key] === values[key]) {
            showPoint(control, Number(original[key]));
          } else {
            if (control.value !== values[key]) control.value = values[key];
            pointHint(control);
          }
          if (values[key] !== original[key]) {
            const panel = control.closest('details');
            if (panel) panel.open = true;
          }
        }
        asset = digest;
        if (asset) assetNote.closest('details').open = true;
        update();
        return true;
      }

      function note(parent, text, warning = false) {
        return add(parent, 'p', warning ? 'ins-warning' : 'ins-muted', text);
      }

      function button(parent, text, run, cls) {
        const el = add(parent, 'button', cls, text);
        el.type = 'button';
        el.addEventListener('click', () => {
          if (!signal.aborted && !root.inert) run();
        }, {signal});
        return el;
      }

      function section(text) {
        const details = add(body, 'details', 'ins-section');
        add(details, 'summary', '', text);
        return add(details, 'div', 'ins-stack');
      }

      function number(parent, text, value, max) {
        const input = add(add(parent, 'label', 'ins-field', text), 'input');
        input.type = 'number';
        input.step = max == null ? 'any' : '1';
        if (max != null) { input.min = '1'; input.max = String(max); }
        input.defaultValue = String(value);
        return input;
      }

      function focusEditor() {
        editor.focus();
        editor.scrollIntoView({block: 'nearest'});
        if (!state.range || editor.value !== initial || (table && !!state.cell !== !!cell)) return;
        const offsets = selection(before, state.range);
        if (!offsets) return;
        editor.setSelectionRange(...offsets);
        // WebKit does not always scroll a programmatic selection into view.
        const mirror = add(label, 'div', 'ins-editor ins-mirror', initial.slice(0, offsets[0]));
        mirror.dir = getComputedStyle(editor).direction;
        const marker = add(mirror, 'span', '', '\u200b');
        mirror.append(initial.slice(offsets[0]));
        editor.scrollTop = marker.offsetTop - editor.clientHeight / 3;
        mirror.remove();
      }

      function cellNavigation() {
        const nav = add(body, 'div', 'ins-stack ins-cells');
        nav.setAttribute('role', 'group');
        nav.setAttribute('aria-label', 'Table cells');
        const row = add(nav, 'div', 'ins-row');
        const r = number(row, 'Row', cell ? cell.row + 1 : '', b.rows);
        const c = number(row, 'Column', cell ? cell.col + 1 : '', b.cols);
        r.required = c.required = true;
        const go = button(row, 'Go', () => {
          if (!r.reportValidity() || !c.reportValidity()) return;
          const y = r.valueAsNumber - 1, x = c.valueAsNumber - 1;
          const matches = covering(y, x);
          if (matches.length > 1) return api.error('More than one cell covers that address.');
          choose(matches[0]);
        });
        row.addEventListener('keydown', event => {
          if (event.key !== 'Enter' || event.isComposing || ![r, c].includes(event.target)) return;
          event.preventDefault();
          event.stopPropagation();
          if (!event.repeat) go.click();
        }, {signal});
        const hint = note(nav, '', true);
        hint.setAttribute('role', 'status');
        // Keep one native Tab stop on either side of the editor. A merged
        // cell has one anchor in the sorted list, regardless of its area.
        const previous = button(nav, 'Previous cell', () => choose(cells[index - 1]));
        nav.append(label);
        const next = button(nav, cell ? 'Next cell' : 'Select first cell', () => choose(cells[index + 1]));
        if (cell) {
          const span = (n, size) => size > 1 ? `${n + 1}–${n + size}` : n + 1;
          caption.textContent = `Cell text · Row ${span(cell.row, cell.rowspan)} · Column ${span(cell.col, cell.colspan)}${cell.header ? ' · Header' : ''}`;
          add(caption, 'span', 'ins-muted', ` · ${index + 1} of ${cells.length}`);
          label.classList.add('ins-selected-cell');
          if (writable && layer === 'content' && api.traceCell && typeof id === 'string' && id.trim() &&
              Number.isSafeInteger(pageNumber) && pageNumber > 0 && b.page === pageNumber &&
              live[position - 1] === b && page.blocks.filter(item => item.id === id).length === 1 &&
              anchor(cell.row, cell.col) === cell) {
            cellTrace(nav, row, hint, anchor, choose);
          }
          const symbols = page.table_symbols?.[id];
          if (Array.isArray(symbols) && symbols.some(s => s?.row === cell.row && s?.col === cell.col)) {
            note(body, 'Illustrated export uses the original symbol image. The existing text is OCR. Saving changed text replaces the symbol.');
          }
        } else {
          hint.textContent = (missingTarget ? 'Cell unavailable. ' : '') + 'No cell selected. Enter a row and column and press Enter or choose Go.';
        }
        updateSteps(false);
        return updateSteps;

        function covering(y, x) {
          return cells.filter(t => y >= t.row && y < t.row + (t.rowspan || 1) && x >= t.col && x < t.col + (t.colspan || 1));
        }

        // Go accepts an address inside a merged cell. A trace must name its exact anchor.
        function anchor(y, x) {
          const matches = covering(y, x);
          const t = matches[0];
          const fits = (n, span, size) => Number.isSafeInteger(n) && n >= 0 && Number.isSafeInteger(size) &&
            Number.isSafeInteger(span) && span > 0 && span <= size - n;
          return matches.length === 1 && t.row === y && t.col === x && typeof t.text === 'string' &&
            fits(y, t.rowspan ?? 1, b.rows) && fits(x, t.colspan ?? 1, b.cols) ? t : null;
        }

        function updateSteps(dirty) {
          go.disabled = dirty;
          previous.disabled = dirty || index <= 0;
          next.disabled = dirty || index + 1 >= cells.length;
          if (cell && dirty !== modified) {
            view.clearTrace?.();
            hint.textContent = !dirty ? '' : view.clearTrace ? 'Save or discard edits before tracing or changing cells.' :
              'Save or discard edits before changing cells.';
          }
        }

        async function choose(target) {
          if (!target) return api.error('No cell covers that address.');
          if (modified || view.pending || signal.aborted || root.inert) return;
          if (target === cell) {
            r.value = String(cell.row + 1);
            c.value = String(cell.col + 1);
            return focusEditor();
          }
          const address = {row: target.row, col: target.col};
          try {
            const selected = await pending(() => api.select(id, address));
            if (selected === false) return;
            // show() replaces the whole view. Never focus a later, unrelated selection.
            const shown = current.state;
            if (current === view || shown.page?.page.page !== page.page.page || shown.block?.id !== id ||
                current.cell?.row !== address.row || current.cell?.col !== address.col || !current.focus) return;
            current.returnToCell = true;
            lock();
          } catch {
            if (!signal.aborted) api.error('Could not select the requested cell.');
          }
        }
      }

      function cellTrace(nav, row, hint, anchor, choose) {
        const toggle = button(row, 'Trace cell', () => panel.hidden ? load() : clear(), 'quiet ins-trace-toggle');
        cleanOnly.push(toggle);
        const panel = add(nav, 'section', 'ins-stack ins-trace');
        panel.id = 'ins-cell-trace';
        panel.setAttribute('aria-label', `Saved cell trace on page ${pageNumber}`);
        toggle.setAttribute('aria-controls', panel.id);
        toggle.setAttribute('aria-description', address(cell));
        const status = note(panel, '');
        status.setAttribute('role', 'status');
        const content = add(panel, 'div', 'ins-stack');
        let request = 0;
        view.clearTrace = clear;
        signal.addEventListener('abort', clear, {once: true});
        clear();

        function address({row, col}) {
          return `Row ${row + 1} · Column ${col + 1}`;
        }

        function clear() {
          ++request;
          panel.hidden = true;
          api.traceLinks?.(b, cell, null);
          content.replaceChildren();
          status.textContent = '';
          if (!modified) hint.textContent = '';
          toggle.textContent = 'Trace cell';
          toggle.setAttribute('aria-expanded', 'false');
        }

        // Leave the editor usable during a read. Even on the same selection,
        // closing the trace or starting a draft retires this particular reply.
        async function load() {
          if (modified || !state.cell || !targetCurrent()) return;
          const ticket = ++request;
          const active = () => request === ticket && current === view && !modified && !root.inert &&
            state.cell != null && targetCurrent();
          hint.textContent = '';
          toggle.textContent = 'Hide trace';
          toggle.setAttribute('aria-expanded', 'true');
          panel.hidden = false;
          status.textContent = 'Tracing saved cell…';
          panel.scrollIntoView({block: 'nearest'});
          try {
            const trace = await api.traceCell(page, b, cell);
            if (active()) render(trace, active);
          } catch (error) {
            if (!active()) return;
            clear();
            if (error?.name === 'AbortError') return;
            toggle.textContent = 'Retry trace';
            hint.textContent = error?.code === 'stale' ? 'The table may have changed. Refresh from disk before tracing.' :
              error?.code === 'refresh_required' ? 'Reopen the project before tracing.' :
              error?.code === 'busy' ? 'The project is busy. Try again shortly.' :
              'Could not trace this saved cell. Try again or refresh from disk.';
          }
        }

        function render(trace, active) {
          const {target, links, amount, review} = trace;
          if (trace.page !== pageNumber || trace.block !== id || target.kind !== 'target' || resolve(target) !== cell ||
              typeof trace.table_edited !== 'boolean' || !Array.isArray(links) || !Array.isArray(review) ||
              !review.every(code => typeof code === 'string')) throw new Error();
          // Publish only after every link resolves to the same saved text in this table.
          const fragment = document.createDocumentFragment();
          value(fragment, target);
          const role = ['header', 'section', 'data', 'total', 'note', 'blank'].includes(trace.row_role) ?
            name(trace.row_role) + ' row' : 'Row role unclear';
          const headers = trace.header_source === 'layout' ? 'Headings from layout' :
            trace.header_source === 'inferred' ? 'Inferred headings' : 'Headings unclear';
          note(fragment, [role, headers, origins.get(trace.origin), trace.table_edited ? 'Table edited' : ''].filter(Boolean).join(' · '));
          note(fragment, 'Check inferred links and saved edits against the printed page.');
          if (amount !== null) showAmount(fragment, amount);
          const related = new Set();
          for (const link of links) {
            if (!relations.has(link.kind)) throw new Error();
            const destination = resolve(link);
            related.add(destination);
            const jump = button(fragment, '', () => { if (active()) choose(destination); }, 'ins-trace-link');
            jump.setAttribute('aria-description', 'Select this cell in the table.');
            const line = add(jump, 'span', 'ins-trace-line');
            add(line, 'span', '', relations.get(link.kind));
            add(line, 'span', 'ins-trace-address', address(link));
            value(jump, link);
          }
          if (review.length) {
            const cautions = new Set(review.map(code => tableCautions.get(code) || 'Check this table against the original.'));
            const group = add(fragment, 'div', 'ins-warning');
            add(group, 'strong', '', 'Table cautions');
            for (const caution of cautions) add(group, 'p', '', caution);
          }
          content.replaceChildren(fragment);
          api.traceLinks?.(b, cell, related);
          const count = links.length === 1 ? '1 related cell' : `${links.length} related cells`;
          status.textContent = `${address(target)} · ${links.length ? count : 'No related cells suggested.'}`;
        }

        function resolve(item) {
          const match = anchor(item.row, item.col);
          if (!match || match.text !== item.text || typeof item.edited !== 'boolean' ||
              typeof item.inferred !== 'boolean') throw new Error();
          return match;
        }

        function value(parent, item) {
          const line = add(parent, 'span', 'ins-trace-line');
          if (item.text) add(line, 'bdi', 'ins-trace-text', item.text).dir = 'auto';
          else add(line, 'em', 'ins-muted', 'Empty cell');
          const state = item.edited ? 'Saved edit' : 'Extraction';
          add(line, 'span', 'ins-muted', state + (item.inferred ? ' · Inferred link' : ''));
        }

        function showAmount(parent, {decimal, symbol, col, parts, header}) {
          if (typeof decimal !== 'string' || !/^-?\d+(?:\.\d+)?$/.test(decimal) ||
              (symbol !== null && typeof symbol !== 'string') ||
              !Array.isArray(parts) || !parts.includes(cell.col) || !parts.includes(col) ||
              !parts.every(x => anchor(cell.row, x)) || !Array.isArray(header) || header.length !== 2 ||
              !anchor(...header)) throw new Error();
          const field = add(parent, 'div', 'ins-trace-amount');
          add(field, 'span', 'ins-muted', 'Suggested amount');
          // Group the integer digits as text. Never round a saved amount through Number.
          const grouped = decimal.replace(/^-?\d+/, whole => {
            const groups = [];
            let end = whole.length;
            const start = whole.startsWith('-') ? 1 : 0;
            for (; end - start > 3; end -= 3) groups.push(whole.slice(end - 3, end));
            groups.push(whole.slice(0, end));
            return groups.reverse().join(',');
          });
          const shown = add(field, 'bdi', '', symbol ? `${symbol} ${grouped}` : grouped);
          shown.dir = 'ltr';
          shown.title = decimal;
          const columns = parts.length > 1 ? `Parts in columns ${parts.map(x => x + 1).join(', ')} · ` : '';
          note(field, `${columns}Digits in column ${col + 1} · Heading in row ${header[0] + 1}, column ${header[1] + 1}`);
        }
      }

      function structure() {
        const row = add(body, 'div', 'ins-row');
        roleInput = add(add(row, 'label', 'ins-field', 'Role'), 'select');
        for (const value of new Set([role, ...roles])) {
          const option = add(roleInput, 'option', '', name(value));
          option.value = value;
        }
        level = number(row, 'Level', b.level ?? 1, 6);
        note(body, 'Changing structure resets continuation. Headers, footers and page numbers move to running matter. Other roles move to content.');
      }

      function placement() {
        const panel = section('Placement and order');
        note(panel, `Destination in points from the top left. Page ${points(page.width)} × ${points(page.height)} pt. Source stays fixed.`);
        destination = {};
        const grid = add(panel, 'div', 'ins-grid');
        for (const [key, text] of Object.entries({x: 'X', y: 'Y', w: 'Width', h: 'Height'})) {
          const field = destination[key] = number(grid, text, b.bbox[key]);
          showPoint(field, b.bbox[key]);
          field.addEventListener('input', () => pointHint(field), {signal});
        }
        if (live.length > 1 && position) {
          order = number(panel, `Page position of ${live.length} live blocks`, position, live.length);
          note(panel, 'Includes all layers. Use 1 to move first.');
        }
      }

      function imageTools() {
        if (summary?.damaged_images?.includes(id)) note(body, 'The attached image could not be verified.', true);
        const panel = section('Image source');
        note(panel, 'A new source moves the picture to content. Cropping replaces any attachment and is applied on the page.');
        cleanOnly.push(button(panel, 'Crop from PDF…', () => api.crop(id)));
        button(panel, 'Choose replacement…', stage);
        assetNote = note(panel, '');
        const undo = button(panel, 'Cancel replacement', () => { asset = null; update(); }, 'quiet');
        undo.hidden = true;
        async function stage() {
          try {
            await pending(async () => {
              const digest = await api.stage();
              if (signal.aborted || digest == null) return;
              if (!/^[a-f0-9]{64}$/.test(digest)) throw new Error();
              asset = digest === b.image_asset ? null : digest;
              update();
            });
          } catch { if (!signal.aborted) api.error('Could not stage the replacement image.'); }
        }
      }

      function source() {
        const panel = section('Source and evidence');
        note(panel, `${name(b.origin)} · ${name(b.evidence)} · ${b.words?.length || 0} block word slots`);
        add(panel, 'bdi', 'ins-id', id);
        if (picture && b.crop && !b.image_asset) {
          const {x, y, w, h} = b.crop;
          note(panel, `PDF crop at ${points(x)}, ${points(y)} · ${points(w)} × ${points(h)} pt`);
        }
        if (page.words && b.words?.length) button(panel, 'Show source words', () => api.evidence(id));
        if (b.removed || !api.preview) return;
        const caption = note(panel, '');
        panel.parentElement.addEventListener('toggle', async () => {
          if (signal.aborted || !panel.parentElement.open || caption.textContent) return;
          caption.textContent = 'Loading saved preview…';
          try {
            const result = await api.preview(id, 960);
            if (signal.aborted) return;
            const {info, png, version} = result;
            if (result.page !== page.page.page || version.revision !== page.version.revision ||
                typeof png !== 'string' || !/^iVBORw0KGgo[A-Za-z0-9+/]*={0,2}$/.test(png)) throw new Error();
            const description = info.whole_page_fallback ? 'Full PDF page' : info.source_rect ? 'Saved PDF region' : 'Saved attachment';
            const img = document.createElement('img');
            img.alt = description;
            img.className = 'ins-preview';
            img.src = 'data:image/png;base64,' + png;
            await img.decode();
            if (signal.aborted) return;
            caption.textContent = description;
            panel.append(img);
          } catch { if (!signal.aborted) caption.textContent = 'Saved preview unavailable.'; }
        }, {signal});
      }

      function changes() {
        const result = [];
        const push = (op, data) => result.push({op, id, ...data});
        if (asset) push('replace_image', {asset});
        const after = editor.value;
        if (editable && after !== initial) {
          if (picture) push('alt', {text: after});
          else if (cell) push('cell', {row: cell.row, col: cell.col, before, after});
          else push('text', {before, after});
        }
        if (roleInput) {
          const target = roleInput.value, heading = target === 'heading';
          level.parentElement.hidden = !heading;
          const depth = heading ? numeric(level) : null;
          if (target !== role || (heading && depth !== (b.level ?? 1))) {
            push('structure', heading ? {role: target, level: depth} : {role: target});
          }
        }
        const bbox = {};
        for (const [key, input] of Object.entries(destination)) bbox[key] = numeric(input);
        if (Object.keys(bbox).some(key => bbox[key] !== b.bbox[key])) push('place', {bbox});
        const n = order ? numeric(order) : position;
        if (n !== position) {
          push('reorder', {after: n === 1 ? null : live[n > position ? n - 1 : n - 2]?.id});
        }
        return result;
      }

      function update() {
        const dirty = changes().length > 0;
        status.textContent = dirty ? 'Unsaved' : 'No changes';
        status.classList.toggle('ins-warning', dirty);
        revert.disabled = saveButton.disabled = !dirty;
        updateNavigation?.(dirty);
        for (const el of cleanOnly) el.disabled = dirty;
        if (assetNote) {
          assetNote.textContent = asset ? `Pending image · ${asset.slice(0, 12)}…` : '';
          assetNote.nextElementSibling.hidden = !asset;
        }
        notify(dirty);
      }

      function invalid(field, message) {
        const details = field.closest('details');
        if (details) details.open = true;
        field.focus();
        api.error(message);
        throw new Error(message);
      }

      async function commit() {
        if (!targetCurrent()) invalid(editor, 'The selected block or cell has changed.');
        const batch = changes();
        for (const change of batch) {
          if (change.op === 'place') {
            const {x, y, w, h} = change.bbox;
            const bad = Object.values(destination).find(input => !Number.isFinite(numeric(input)));
            if (bad || x < 0 || y < 0 || w <= 0 || h <= 0 || x + w > page.width + .001 || y + h > page.height + .001) {
              invalid(bad || destination.x, 'Use a positive size and keep the destination inside the page.');
            }
          } else if (change.op === 'reorder' && !Number.isFinite(numeric(order))) {
            invalid(order, `Choose a whole position from 1 to ${live.length}.`);
          } else if (change.role === 'heading' && !Number.isFinite(change.level)) {
            invalid(level, 'Choose a heading level from 1 to 6.');
          } else if (change.op === 'alt' && restricted && !asset) {
            invalid(editor, 'Crop or replace this hidden image before adding a description.');
          } else if (['text', 'alt', 'cell'].includes(change.op) && (editor.value.includes('\0') || encoder.encode(editor.value).length > 1048576)) {
            invalid(editor, 'Text must fit 1 MiB and contain no null characters.');
          }
        }
        await pending(() => api.edit(batch, id));
      }

      async function pending(work) {
        view.pending = true;
        lock();
        try { return await work(); }
        finally {
          view.pending = false;
          if (!signal.aborted) lock();
        }
      }

      async function remove() {
        try {
          await pending(async () => {
            const ok = await api.confirm(`Remove ${name(role)} on page ${page.page.page}?`,
              `This removes the entire block at position ${position}, including its contents. The source PDF stays unchanged.`);
            if (ok && !signal.aborted && !externalBusy && !modified) await api.edit([{op: 'remove', id}], id);
          });
        } catch { /* The parent reports rejected edits. */ }
      }
    }

    return {show, draft, restore, dirty: () => modified, focus: () => { if (!root.inert) current?.focus?.(); }, discard, busy, save};
  };
})();
