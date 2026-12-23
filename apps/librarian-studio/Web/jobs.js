(function () {
  'use strict';

  const screens = {
    clean: ['spark', 'Clean with AI', 'Create a new edition with proposed changes. Review the choices before applying any edits.'],
    reread: ['eye', 'Read again with OCR', 'Apple Vision reads the PDF locally. Studio saves the additional readings in a new project and keeps the current revision intact.'],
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

  function recognition(body, clean, pages, model, profiles) {
    const modes = [
      ['focused', 'Focused — gaps and suspect text'],
      ['missing', 'Missing — gaps only'],
      ['all', 'All unread image regions — slower']
    ];
    if (clean) modes.push(['off', 'Off — use existing readings']);
    const mode = field(body, clean ? 'Additional OCR' : 'Coverage', modes);
    if (clean && pages?.some(page => page.local > 0)) mode.value = 'off';
    const note = node('p', 'hint', 'Apple Vision creates a separate OCR project beside the edition. Review against that project.');
    if (clean) body.append(note);
    const more = node('details', 'more');
    more.append(node('summary', '', 'Advanced options'));
    const reader = field(more, 'Apple Vision', [
      ['vision', 'Accurate'], ['vision-fast', 'Fast — may miss detail']
    ]);
    function updateReader() {
      reader.disabled = note.hidden = mode.value === 'off';
    }
    updateReader();
    mode.addEventListener('change', updateReader);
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
    body.append(more);
    return {
      updateProfile() {
        if (profile) profile.parentElement.hidden = model()?.kind !== 'standalone';
      },
      options() {
        const result = { mode: mode.value, reader: reader.value, cache: cache.value };
        if (clean) result.profile = model().kind === 'service' ? model().profile : profile ? profile.value : profiles[0];
        return result;
      }
    };
  }

  function trapTab(event) {
    event.stopPropagation();
    if (event.key !== 'Tab') return;
    const stops = Array.from(event.currentTarget.querySelectorAll('button, input, select, summary'))
      .filter(el => !el.disabled && el.getClientRects().length);
    const index = stops.indexOf(document.activeElement);
    event.preventDefault();
    const next = index < 0 ? (event.shiftKey ? stops.length - 1 : 0) : index + (event.shiftKey ? -1 : 1);
    stops[(next + stops.length) % stops.length]?.focus();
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
      if ((clean || kind === 'export') && info.checkedCount > 0) {
        const pending = info.checkedCount === 1 ? '1 checked change is' : `${info.checkedCount} checked changes are`;
        const output = clean ? 'the new edition' : 'the export';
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
      const submit = node('button', '', manage ? 'Done' : kind === 'verify' ? 'Choose edition…' : 'Choose destination…');
      submit.type = 'submit';
      submit.className = 'primary';
      footer.append(button('Cancel', dismiss));
      if (gap) {
        footer.append(button('Apple Vision first…', () => finish('reread')));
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
        ocr = recognition(body, clean, info.summary?.pages, model, profiles);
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
              if (action === 'service' && typeof reply.profile === 'string') choice.profile = reply.profile;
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
      model, forget, ocrGap,
      async configure() { await open('configure'); },
      async choose(kind, info) {
        if (!['clean', 'reread', 'export', 'verify'].includes(kind)) return null;
        return open(kind, info);
      }
    };
  };
})();
