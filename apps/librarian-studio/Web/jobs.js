(function () {
  'use strict';

  const screens = {
    clean: ['spark', 'Clean with AI', 'Create a new edition with proposed changes. Review the choices before applying any edits.'],
    reread: ['eye', 'Reread locally', 'The new project keeps the entire PDF, including skipped pages. Your original revision stays available.'],
    export: ['download', 'Export Markdown', 'Export saved changes only. Even a text-only folder includes a receipt with source and editing details. Review each file before sharing.'],
    verify: ['shield', 'Verify an edition', 'Choose an edition folder. Studio checks files against the receipt and checks proposals for consistency. Review the content separately.'],
    configure: ['settings', 'Local model', 'Choose a GGUF file on this Mac or an approved local service. Changes take effect immediately for this session.']
  };

  function node(tag, style, text) {
    const el = document.createElement(tag);
    if (style) el.className = 'setup-' + style;
    if (text !== undefined) el.textContent = text;
    return el;
  }

  function button(text, action) {
    const el = node('button', '', text);
    el.type = 'button';
    el.addEventListener('click', action);
    return el;
  }

  function field(parent, title, choices) {
    const row = node('label', 'field', title);
    const select = node('select');
    for (const [value, caption] of choices) {
      const option = node('option', '', caption);
      option.value = value;
      select.append(option);
    }
    row.append(select);
    parent.append(row);
    return select;
  }

  function check(parent, caption) {
    const box = node('input');
    box.type = 'checkbox';
    const label = node('label', 'check');
    label.append(box, node('span', '', caption));
    parent.append(label);
    return box;
  }

  function projectLine(summary) {
    const row = node('div', 'source');
    const name = node('bdi', 'name', summary?.source?.name || 'Current project');
    name.title = name.textContent;
    row.append(window.studioIcon('file'), name);
    const count = summary?.pages?.length;
    if (count) row.append(node('span', '', count === 1 ? '1 page' : `${count} pages`));
    return row;
  }

  function verification(body, info) {
    const compare = info.hasProject && check(body, 'Also match the open project and replay any proposal');
    const label = node('label', 'digest', 'Expected receipt digest (optional)');
    const input = node('input');
    input.type = 'text';
    input.placeholder = '64 lowercase BLAKE3 hex characters';
    input.autocomplete = 'off';
    input.spellcheck = false;
    input.setAttribute('autocapitalize', 'off');
    input.addEventListener('input', () => input.setCustomValidity(''));
    label.append(input);
    body.append(label, node('p', 'hint', 'Use a digest kept separately to check that the receipt itself has not changed.'));
    return () => {
      const digest = input.value.trim();
      if (digest && !/^[a-f0-9]{64}$/.test(digest)) {
        input.setCustomValidity('Enter exactly 64 lowercase hex characters or leave this blank.');
        input.reportValidity();
        return null;
      }
      const options = { withProject: Boolean(compare && compare.checked) };
      if (digest) options.digest = digest;
      return options;
    };
  }

  // Coverage precedes the exporter's needs_reading filter. Count each page once.
  function ocrGap(pages = [], pending) {
    const { quantity } = window.studioUI;
    if (Number.isSafeInteger(pending) && pending >= 0) {
      return pending ? quantity(pending, 'page') + (pending === 1 ? ' needs OCR' : ' need OCR') : '';
    }
    let unread = 0, imageOnly = 0;
    for (const page of pages) {
      if (page.unexamined_regions > 0) unread++;
      if (page.kind === 'image_only') imageOnly++;
    }
    if (unread) return quantity(unread, 'page') + ' with unread image regions';
    if (imageOnly) return quantity(imageOnly, 'image-only page');
    return '';
  }

  function publishing(body) {
    const format = field(body, 'Markdown', [
      ['reading', 'Reading copy — flowing paragraphs'],
      ['transcript', 'Transcript — page markers and running matter']
    ]);
    const text = check(body, 'Text only');
    body.append(node('p', 'hint', 'Text only skips image rendering. Information in pictures may be missing.'));
    return () => ({ transcript: format.value === 'transcript', textOnly: text.checked });
  }

  const MAX_PAGE_INPUT = 4096;
  const MAX_SELECTED_PAGES = 2000;

  function parsePageSelection(raw, totalPages) {
    if (typeof raw !== 'string' || raw.length > MAX_PAGE_INPUT) {
      return { error: 'Page list is too long. Enter at most 4,096 characters.' };
    }
    if (!Number.isSafeInteger(totalPages) || totalPages < 1) {
      return { error: 'Reload this project to check the page count.' };
    }
    const selected = new Set();
    for (const part of raw.split(',')) {
      const range = /^(\d+)(?:\s*[-–]\s*(\d+))?$/.exec(part.trim());
      if (!range) return { error: 'Separate page numbers and ranges with commas, as in 3, 5–8.' };
      const start = Number(range[1]);
      const end = Number(range[2] ?? range[1]);
      if (!Number.isSafeInteger(start) || start < 1 || !Number.isSafeInteger(end) || end > totalPages) {
        return { error: 'Choose PDF page numbers from 1 to ' + totalPages + '.' };
      }
      if (start > end) return { error: 'Put the smaller page number first, as in 5–8.' };
      for (let page = start; page <= end; page++) {
        selected.add(page);
        if (selected.size > MAX_SELECTED_PAGES) return { error: 'Select at most 2,000 pages at once.' };
      }
    }
    return { pages: Array.from(selected).sort((a, b) => a - b) };
  }

  function recognition(body, clean, info, model, profiles) {
    const {page: current, rereadOptions: previous, focusedPages}=info;
    const pages=info.summary?.pages;
    const structureInstalled = window.studioSetup.structureInstalled === true;
    const modes = [
      ['focused', 'Focused — gaps and suspect text'],
      ['missing', 'Missing text and damaged PDF lettering'],
      ['all', 'All unread regions and damaged PDF lettering']
    ];
    if (clean) modes.push(['off', 'Off — use existing readings']);
    else {
      modes.push(['selective', 'Selective — OCR for likely text in unread images']);
      if (structureInstalled) modes.push(['structure', 'Structure — layout and tables without OCR']);
      modes.push(['scan', 'Scan — replace text from visible print']);
    }
    const mode = field(body, clean ? 'Additional OCR' : 'Mode', modes);
    if (clean && (!focusedPages || pages?.some(page => page.local > 0))) mode.value = 'off';
    if (clean && focusedPages == null) mode.disabled = true;
    if (clean && focusedPages === 0) mode.querySelector('option[value="focused"]').disabled = true;
    const note = node('p', 'hint');
    body.append(note);

    let resolvePages = () => undefined;
    let updateScope = () => {};
    if (!clean) {
      note.id = 'rereadHint';
      note.setAttribute('role', 'status');
      const unavailable = structureInstalled ? '' : 'Structure is unavailable. It needs local layout and table models.';
      const totalPages = pages?.length || 0;
      const currentPage = Number.isSafeInteger(current) && current >= 1 && current <= totalPages ? current : null;
      const scopeChoices = [['all', 'All pages']];
      if (currentPage) scopeChoices.push(['current', `Current page (${currentPage})`]);
      scopeChoices.push(['custom', 'Selected pages']);
      const scope = field(body, 'PDF pages', scopeChoices);
      const allOption = scope.querySelector('option[value="all"]');

      const customRow = node('label', 'field', 'Page numbers');
      // Preserve pasted line breaks. A one-line input can turn two page numbers into one.
      const customInput = node('textarea');
      customInput.rows = 1;
      customInput.addEventListener('keydown', event => {
        if (event.key !== 'Enter' || event.isComposing) return;
        event.preventDefault();
        customInput.form.requestSubmit();
      });
      customInput.placeholder = '3, 5-8';
      customInput.autocomplete = 'off';
      customInput.spellcheck = false;
      customInput.setAttribute('autocapitalize', 'off');
      if (previous?.scope) {
        // A saved Current page means the original page number, even after
        // inspecting a different page. Never rebind it to the new location.
        const changed = previous.scope === 'current' && previous.page !== currentPage;
        scope.value = changed ? 'custom' : previous.scope;
        customInput.value = changed ? String(previous.page) : previous.list;
        if (previous.mode === 'structure' && !structureInstalled) {
          const placeholder = node('option', '', 'Select another mode');
          placeholder.value = '';
          placeholder.disabled = true;
          mode.prepend(placeholder);
          mode.value = '';
          mode.required = true;
        } else mode.value = previous.mode;
        body.append(node('p', 'hint', 'Restored your last page selection. Preview the plan again before saving.'));
      }
      customRow.append(customInput);
      body.append(customRow);

      const pageError = node('p', 'error');
      pageError.setAttribute('role', 'alert');
      pageError.id = 'ocrPageError';
      customInput.setAttribute('aria-describedby', pageError.id);
      body.append(pageError);

      const scanWarning = node('div', 'warning');
      scanWarning.id = 'scanWarning';
      scanWarning.append(window.studioIcon('alert'), node('span', '', 'The new copy loses the prior text, links and bookmarks on these pages. A scan cannot certify redaction.'));
      body.append(scanWarning);

      function clearError() {
        pageError.textContent = '';
        customInput.removeAttribute('aria-invalid');
      }

      // A temporary switch to Scan must not silently narrow All pages.
      // After submitting a plan, its page selection is the new starting point.
      let narrowed = false;
      updateScope = () => {
        const hint = mode.value === 'selective' ? 'Apple Vision may leave some images unread.' :
          mode.value === 'structure' ? 'Reading order and tables may change.' : '';
        const help = [hint, hint && 'Studio skips protected and sensitive pages and uses no cache.', unavailable].filter(Boolean).join(' ');
        note.hidden = !help;
        if (note.textContent !== help) note.textContent = help;
        const isScan = mode.value === 'scan';
        mode.setAttribute('aria-describedby', isScan ? note.id + ' ' + scanWarning.id : note.id);
        allOption.disabled = isScan;
        if (isScan && scope.value === 'all') {
          narrowed = true;
          scope.value = currentPage ? 'current' : 'custom';
        } else if (!isScan && narrowed) {
          scope.value = 'all';
          narrowed = false;
        }
        customRow.hidden = scope.value !== 'custom';
        scanWarning.hidden = !isScan;
        clearError();
      };

      scope.addEventListener('change', () => { narrowed = false; updateScope(); });
      customInput.addEventListener('input', () => { narrowed = false; clearError(); });
      resolvePages = () => {
        if (previous) {
          previous.scope = scope.value;
          previous.page = currentPage;
          previous.list = customInput.value;
        }
        const isScan = mode.value === 'scan';
        if (scope.value === 'all') {
          if (isScan) {
            pageError.textContent = 'Choose specific pages for scan mode.';
            return null;
          }
          return undefined;
        }
        if (scope.value === 'current' && currentPage) {
          return [currentPage];
        }
        const parsed = parsePageSelection(customInput.value, totalPages);
        if (parsed.error) {
          pageError.textContent = parsed.error;
          customInput.setAttribute('aria-invalid', 'true');
          customInput.focus();
          return null;
        }
        return parsed.pages;
      };
    }

    const more = node('details', 'more');
    more.append(node('summary', '', 'Advanced options'));
    const reader = field(more, 'Apple Vision', [
      ['vision', 'English'], ['vision-detect', 'Detect language'], ['vision-fast', 'Fast English — may miss detail']
    ]);
    const ocrCacheOnly = () => clean && model()?.kind === 'service' && model().cacheDecisions !== true;
    const usesCache = () => mode.value !== 'structure' && mode.value !== 'selective' &&
      !(mode.value === 'off' && ocrCacheOnly());
    function updateCache() {
      cache.disabled = !usesCache();
      cache.parentElement.hidden = cache.disabled;
      cache.parentElement.firstChild.textContent = ocrCacheOnly() ? 'OCR cache' : 'Results cache';
    }
    function updateReader() {
      const structure = mode.value === 'structure';
      reader.disabled = structure || mode.value === 'off';
      more.hidden = structure;
      updateCache();
      if (clean) {
        const eligible = focusedPages == null ? 'OCR plan unavailable.' :
          focusedPages ? window.studioUI.quantity(focusedPages, 'page') + ' eligible for focused OCR.' :
          'Focused OCR has no more pages to check.';
        note.textContent = reader.disabled ? eligible + ' Studio will use existing readings.' :
          (mode.value === 'focused' ? eligible + ' ' : '') + 'Apple Vision creates a new project beside the edition. Review against that project.';
      }
      updateScope();
    }
    const captions = {
      likelihood: 'Likelihood — score both readings locally',
      portable: 'Portable — consistent chat choices',
      scored: 'Scored — token log probabilities',
      structured: 'Structured — strict JSON responses'
    };
    const profile = clean && profiles.length > 1 && field(more, 'Comparison',
      profiles.map(value => [value, captions[value]]));
    const cache = field(more, 'Results cache', [
      ['reuse', 'Reuse saved results'], ['fresh', 'Run again and save results'], ['off', 'Neither reuse nor save']
    ]);
    if (previous?.reader) {
      reader.value = previous.reader;
      cache.value = previous.cache;
    } else if (info.summary?.page_readers?.some(p => p.reader === 'vision_detect')) {
      reader.value = 'vision-detect';
    }
    body.append(more);
    updateReader();
    mode.addEventListener('change', updateReader);
    return {
      updateProfile() {
        updateCache();
        if (profile) profile.parentElement.hidden = model()?.kind !== 'standalone';
      },
      options() {
        if (!mode.value) {
          mode.reportValidity();
          return null;
        }
        const selectedPages = resolvePages();
        if (selectedPages === null) return null;
        // Keep the user's advanced choices when returning from a plan that cannot use them.
        if (previous) Object.assign(previous, { mode: mode.value, reader: reader.value, cache: cache.value });
        const result = { mode: mode.value };
        // With no OCR and a bearer token there is no persistent cache to
        // configure. Keep the in-memory page reuse used by the exporter.
        if (usesCache()) result.cache = cache.value;
        else if (!clean) result.cache = 'off';
        if (mode.value !== 'structure') result.reader = reader.value;
        if (selectedPages !== undefined) result.pages = selectedPages;
        if (clean) result.profile = model().kind === 'service' ? model().profile : profile ? profile.value : profiles[0];
        return result;
      }
    };
  }

  function trapTab(event) {
    event.stopPropagation();
    if (event.key !== 'Tab') return;
    const stops = Array.from(event.currentTarget.querySelectorAll('button, input, textarea, select, summary, [tabindex="0"]'))
      .filter(el => !el.disabled && el.getClientRects().length);
    const index = stops.indexOf(document.activeElement);
    event.preventDefault();
    const next = index < 0 ? (event.shiftKey ? stops.length - 1 : 0) : index + (event.shiftKey ? -1 : 1);
    stops[(next + stops.length) % stops.length]?.focus();
  }

  function rereadDialog(title, text, actions, info, pages, planOnly) {
    return window.studioUI.dialog(title, text, actions, info, (dialog, close) => {
      dialog.classList.add('reread-dialog');
      dialog.addEventListener('keydown', trapTab);
      const section = dialog.querySelector('section');
      section.tabIndex = 0;
      section.setAttribute('aria-label', planOnly ? 'Plan details' : 'Reread details');
      const message = section.querySelector(':scope > p');
      if (message) {
        message.id = 'rereadMessage';
        dialog.setAttribute('aria-describedby', message.id);
      }
      if (!pages?.size) return section;

      // This goes to a reported page. It never changes the pages submitted for work.
      const jump = node('form', 'jump');
      const label = node('label', '', 'PDF page');
      const field = node('input');
      field.inputMode = 'numeric';
      field.autocomplete = 'off';
      field.value = String(pages.values().next().value);
      field.addEventListener('focus', () => field.select());
      field.addEventListener('input', () => field.setCustomValidity(''));
      label.append(field);
      const show = node('button', '', planOnly ? 'Show page in original' : 'Open page in copy');
      show.type = 'submit';
      // Retain range text for large lists. A short list uses the same project
      // and page checks as the keyboard jump, including a saved copy's ticket.
      for (const list of info.querySelectorAll('[data-pdf-pages]')) {
        const numbers = list.dataset.pdfPages.split(',').map(Number);
        if (!numbers.every(page => Number.isSafeInteger(page) && pages.has(page))) continue;
        list.classList.add('ocr-links');
        list.replaceChildren(...numbers.map(page => {
          const button = node('button', '', String(page));
          button.type = 'button';
          button.title = planOnly ? 'Show page ' + page + ' in original' : 'Open page ' + page + ' in copy';
          button.setAttribute('aria-label', button.title);
          button.addEventListener('click', () => close({ page }));
          return button;
        }));
      }
      jump.append(label, show);
      jump.addEventListener('submit', event => {
        event.preventDefault();
        const value = field.value.trim();
        if (!/^\d+$/.test(value) || !pages.has(Number(value))) {
          field.setCustomValidity('Enter a PDF page listed above.');
          field.reportValidity();
          return;
        }
        close({ page: Number(value) });
      });
      info.append(jump);
      return section;
    });
  }

  window.studioSetup = function studioSetup(api) {
    let selected = null;
    let active = null;
    const model = () => selected;

    function forget() {
      selected = null;
      active?.();
    }

    function open(kind, info = {}) {
      if (active) return Promise.resolve(null);
      const [icon, title, description] = screens[kind];
      const clean = kind === 'clean';
      const manage = kind === 'configure';
      const rankOnly = studioSetup.rankOnly !== false;
      const profiles = studioSetup.localProfiles || [];
      let intro = manage && !profiles.length ? 'Choose an approved local service for this session. This installation has no bundled GGUF engine.' : description;
      if (rankOnly && (manage || clean)) {
        intro = manage ? 'Choose a GGUF file on this Mac for this session.' : description;
        intro += ' Studio passes text through a local pipe to the bundled engine, which compares the likelihood of both readings.';
      }
      const previous = document.activeElement;
      const dialog = node('dialog', 'dialog');
      dialog.setAttribute('aria-label', title);
      const form = node('form', 'form');
      const header = node('header', 'header');
      header.append(window.studioIcon(icon, 20), node('h2', '', title));
      const body = node('div', 'body');
      if (!manage && (kind !== 'verify' || info.hasProject)) body.append(projectLine(info.summary));
      const gap = kind === 'export' && ocrGap(info.summary?.pages, info.pendingOcrCount);
      if (gap) {
        const warning = node('div', 'warning');
        warning.append(window.studioIcon('alert'), node('span', '', `${gap}. The exported text may be incomplete. To include new readings, run Apple Vision and export from the new project.`));
        body.append(warning);
      }
      if ((clean || kind === 'export' || kind === 'reread') && info.checkedCount > 0) {
        const pending = info.checkedCount === 1 ? '1 checked change is' : `${info.checkedCount} checked changes are`;
        const output = clean ? 'the new edition' : kind === 'reread' ? 'the new project' : 'the export';
        body.append(node('p', 'notice', `${pending} pending. Checked changes have no effect on saved text or ${output} until you accept them.`));
      }
      body.append(node('p', 'intro', intro));
      const sensitive = info.summary?.sensitive_pages?.length;
      if (sensitive && (clean || kind === 'export')) {
        const warning = node('div', 'warning');
        const count = sensitive === 1 ? '1 page needs' : `${sensitive} pages need`;
        warning.append(window.studioIcon('alert'), node('span', '', `${count} review. ${clean ? 'Model requests and the edition' : 'Exported files'} may expose protected text.`));
        body.append(warning);
      }

      let resolve;
      const result = new Promise(done => { resolve = done; });
      function finish(value) {
        if (active !== dismiss) return;
        active = null;
        dialog.close();
        dialog.remove();
        if (previous?.isConnected) previous.focus({ preventScroll: true });
        resolve(value);
      }
      function dismiss() { finish(null); }
      const footer = node('footer', 'footer');
      const submit = node('button', '', manage ? 'Done' : kind === 'verify' ? 'Choose edition…' : kind === 'reread' ? 'Review plan…' : 'Choose destination…');
      submit.type = 'submit';
      submit.className = 'primary';
      footer.append(button('Cancel', dismiss));
      if (gap) {
        footer.append(button('Reread first…', () => finish('reread')));
        submit.textContent = 'Export anyway…';
      }
      footer.append(submit);
      form.append(header, body, footer);
      dialog.append(form);

      const card = node('section', 'model');
      if (clean || manage) body.append(card);
      let readOptions;
      let ocr;
      if (kind === 'verify') readOptions = verification(body, info);
      if (kind === 'export') readOptions = publishing(body);
      if (clean || kind === 'reread') {
        ocr = recognition(body, clean, info, model, profiles);
        readOptions = ocr.options;
      }

      let busy = false;
      if (manage || clean) {
        const status = node('div', 'status');
        status.setAttribute('aria-live', 'polite');
        const actions = node('div', 'actions');
        if (profiles.length) {
          const file = button('Choose GGUF…', () => change('standalone', file));
          actions.append(file);
        }
        if (!rankOnly) {
          const service = button('Local service…', () => change('service', service));
          actions.append(service);
        }
        const clear = button('Forget', () => change('forget', clear));
        const error = node('p', 'error');
        error.setAttribute('role', 'alert');
        actions.append(clear);
        card.append(status, actions, error);

        function refresh() {
          const hosted = selected?.kind === 'service';
          const caption = !selected ? 'Choose a model' : hosted ? 'Local service' : 'Local GGUF';
          status.replaceChildren(node('strong', '', caption));
          if (selected) {
            const name = node('bdi', 'name', selected.name);
            name.title = selected.name;
            status.append(name);
          }
          if (hosted) status.append(node('p', 'notice', `Cleaning sends text excerpts to this service using the ${selected.profile || 'portable'} profile.`));
          if (hosted && selected.cacheDecisions !== true) {
            status.append(node('p', 'hint', 'The service uses a token. Studio saves the edition and review, and skips the model decision cache.'));
          }
          clear.hidden = !selected;
          submit.disabled = clean && !selected;
          ocr?.updateProfile();
        }

        async function change(action, trigger) {
          if (busy || active !== dismiss) return;
          busy = true;
          error.textContent = '';
          form.inert = true;
          try {
            const reply = await api.call('configure', { kind: action });
            if (active !== dismiss || reply == null) return;
            if (action === 'forget' && reply === true) selected = null;
            else if (action !== 'forget' && reply.kind === action && typeof reply.name === 'string' && reply.name.trim()) {
              const choice = { kind: action, name: reply.name };
              if (action === 'service') {
                if (typeof reply.profile === 'string') choice.profile = reply.profile;
                choice.cacheDecisions = reply.cacheDecisions === true;
              }
              selected = Object.freeze(choice);
            } else {
              selected = null;
              error.textContent = 'Choose a model again. Studio could not confirm the selection.';
            }
            refresh();
          } catch (failure) {
            if (active === dismiss) error.textContent = (typeof failure === 'string' ? failure : failure?.message) || 'Could not update the model.';
          } finally {
            if (active === dismiss) {
              busy = false;
              form.inert = false;
              (trigger.hidden ? actions.querySelector('button:not([hidden])') || submit : trigger).focus();
            }
          }
        }
        refresh();
      }

      form.addEventListener('submit', event => {
        event.preventDefault();
        if (busy || submit.disabled || active !== dismiss) return;
        const options = manage ? true : readOptions();
        if (options) finish(options);
      });
      dialog.addEventListener('cancel', event => {
        event.preventDefault();
        if (!busy) dismiss();
      });
      dialog.addEventListener('close', dismiss, { once: true });
      dialog.addEventListener('keydown', trapTab);
      document.body.append(dialog);
      active = dismiss;
      try {
        dialog.showModal();
      } catch (failure) {
        dismiss();
        throw failure;
      }
      return result;
    }

    return {
      model, forget, ocrGap, rereadDialog,
      async configure() { await open('configure'); },
      async choose(kind, info) {
        if (!['clean', 'reread', 'export', 'verify'].includes(kind)) return null;
        return open(kind, info);
      }
    };
  };
})();
