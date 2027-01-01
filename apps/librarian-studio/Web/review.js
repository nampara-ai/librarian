(function () {
  'use strict';

  const size = 24;
  const sources = new Map([
    ['document', 'Document'], ['english', 'English'],
    ['alternative_ocr', 'Other OCR'], ['recovery', 'Recovery']
  ]);
  const advice = new Map([
    ['recommend', 'change suggested'], ['keep', 'keep current text'], ['review', 'needs review']
  ]);
  const marks = new Map([['keep', 'Keep'], ['later', 'Later'], [null, 'none']]);

  function prior(origin, decision) {
    const outcome = advice.get(decision);
    const cache = origin?.cached === true ? ', reused' : origin?.cached === false ? ', new' : '';
    switch (origin?.kind) {
      case 'manual': return 'Manual review only';
      case 'inspect_source': return 'Check the source. Neither reading could be confirmed, so the model was skipped.';
      case 'human_mark': return `Human mark: ${marks.get(origin.mark_then) || 'unknown'}`;
      case 'abstain': return 'No verdict (abstained or skipped)';
      case 'invalid_answer': return 'No verdict (invalid answer)';
      case 'votes': return outcome ? `${outcome} (model votes recorded${cache})` : `Model votes recorded${cache}`;
      case 'likelihood': return outcome ? `${outcome} (model score recorded${cache})` : `Model score recorded${cache}`;
      default: return outcome ? `${outcome} (origin unknown)` : '';
    }
  }
  const filters = new Map([
    ['questions', 'All questions'], ['open', 'Open'], ['recommend', 'Recommendations'],
    ['held', 'Held for review'], ['manual', 'Manual checks'], ['human', 'Human assessment'], ['keep', 'Kept'], ['later', 'Later'],
    ['uninspected', 'To inspect'], ['unresolved', 'Unresolved'], ['unaligned', 'Unaligned'], ['settled', 'Already present']
  ]);

  function node(tag, cls, text) {
    const el = document.createElement(tag);
    el.className = cls;
    if (text !== undefined) el.textContent = text;
    return el;
  }

  function excerpt(text, limit = 1024, tail = false) {
    if (text.length <= limit) return text;
    return tail ? '…' + text.slice(-limit) : text.slice(0, limit) + '…';
  }

  const previewLimit = 160;
  function reading(label, text, proposed, full = false) {
    const line = node('span', proposed ? 'rv-reading rv-alt' : 'rv-reading');
    const value = full ? text : excerpt(text, previewLimit);
    if (full) {
      line.setAttribute('role', 'group');
      line.setAttribute('aria-label', `${label} reading`);
    }
    line.append(node('span', 'rv-label', label), node('bdi', 'rv-text', value || '∅'));
    return line;
  }

  function samePair(a, b) {
    return a && b && a.page === b.page && a.block === b.block && a.offset === b.offset &&
      a.current === b.current && a.alternative === b.alternative;
  }

  window.studioReview = function studioReview(root, api) {
    const pane = node('div', 'rv-pane');
    const head = node('div', 'rv-head');
    const list = node('div', 'rv-list');
    const foot = node('div', 'rv-foot');
    pane.append(head, list, foot);
    root.replaceChildren(pane);
    // A request may replace its own button before Return is released.
    pane.addEventListener('keydown', event => {
      if (event.repeat && event.key === 'Enter' && event.target.closest('button')) event.preventDefault();
    });

    let plan, attached, groups, filter, start, selected, target, listeners;
    let manualRows = [];
    // Scope is a view of original question indices. Never renumber a decision.
    let pageView = null, displayed = 0;
    const pageFilters = ['questions','open','recommend','held','manual','human','keep','later'];
    const visible = () => (pageView?.subset ?? groups).get(filter);
    // One receipt per actual reader on this sheet. A null reader means no eligible pages.
    const optical = {held: new Map(), manual: new Map()};
    function clearOptical() {
      optical.held.clear();
      optical.manual.clear();
    }
    function scopeFor(q, origin) {
      if (q.review === true && origin?.kind === 'manual') return 'manual';
      if (origin?.both_require_review === true || origin?.kind === 'inspect_source' || origin?.held === 'recommend' || origin?.held === 'keep') return 'held';
      return null;
    }
    const inspections = new Map(); // Keyed by row object, independent of display order.
    let inspectionWarning = '';
    let blocked = false, pending = false, spent = false, generation = 0;
    const checked = new Set();
    // A suspended review keeps its choices for identity checks, even
    // though they cannot be applied until the replacement sheet arrives.
    const pendingCount = () => spent ? 0 : checked.size;
    let reported = false;
    function reportChecks() {
      const any = pendingCount() > 0;
      if (reported !== any) {
        reported = any;
        api.selectionChanged(any);
      }
    }
    let verified = -1, locationEpoch = 0, locatedRow = null;
    let locationHint = '';

    // The source strip belongs to one inspected row, even if a filter
    // refresh puts another question from the same page at the same index.
    function releaseLocation() {
      dismissPrint?.();
      if (locatedRow) api.release(locatedRow);
      locatedRow = null;
      verified = -1;
      locationHint = '';
    }

    // Navigation revokes only the current inspection, not the checked set or sheet.
    function leaveLocation() {
      locationEpoch++;
      if (verified < 0 && !locationHint) return;
      releaseLocation();
      render();
    }

    function current(i) {
      return i >= 0 && selected === i && verified === i && api.showing(rows()[i], plan);
    }
    let returnTo = null;

    let recovery = null;

    // Keep the previous sheet only for matching choices when show installs a fresh one.
    function suspend(message, {retry, detach, focus = false} = {}) {
      clearOptical();
      generation++;
      releaseLocation();
      pending = spent = false;
      recovery = {message, retry, detach, focus};
      returnTo = retry ? 'retry' : null;
      render();
    }

    function invalidate() {
      clearOptical();
      generation++;
      recovery = null;
      returnTo = null;
      listeners?.abort();
      checked.clear();
      releaseLocation();
      pending = spent = false;
    }

    function clear() {
      invalidate();
      reportChecks();
      plan = groups = target = listeners = null;
      manualRows = [];
      pageView = null;
      inspections.clear();
      inspectionWarning = '';
      attached = false;
      filter = 'questions';
      start = 0;
      selected = -1;
      for (const part of [head, list, foot]) part.replaceChildren();
      // The workspace owns pane visibility, including while a sheet is loading.
    }

    function rows() {
      if (filter === 'unresolved' || filter === 'unaligned' || filter === 'uninspected') return manualRows;
      return filter === 'settled' ? plan.settled : plan.questions;
    }

    // Bind only explicit, unique references into the original OCR array.
    function indexInspections() {
      inspections.clear();
      const data = plan.inspections;
      inspectionWarning = 'Inspection status unavailable.';
      if (typeof data?.error === 'string') {
        inspectionWarning += ` ${excerpt(data.error, 200)}`;
        return;
      }
      if (!Array.isArray(data?.entries) || typeof data.stamp !== 'string' || !data.stamp.trim()) return;

      const rowCounts = new Map(), pairCounts = new Map();
      const count = (map, key) => map.set(key, (map.get(key) || 0) + 1);
      for (const entry of data.entries) {
        count(rowCounts, entry?.unresolved_index);
        count(pairCounts, entry?.pair_id);
      }
      for (const entry of data.entries) {
        const i = entry?.unresolved_index;
        if (!Number.isSafeInteger(i) || i < 0 || !plan.unresolved[i] ||
            rowCounts.get(i) !== 1 ||
            typeof entry.pair_id !== 'string' || !entry.pair_id.trim() ||
            pairCounts.get(entry.pair_id) !== 1 || typeof entry.reviewed !== 'boolean') continue;
        inspections.set(manualRows[i], entry);
      }
      inspectionWarning = inspections.size === data.entries.length ? '' :
        'Some inspection records could not be matched. Total progress unknown.';
    }

    function groupSheet(findings) {
      groups = new Map();
      for (const key of filters.keys()) groups.set(key, []);
      plan.questions.forEach((q, i) => {
        const decision = attached && plan.decisions[i];
        const origin = attached ? plan.origins?.[i] : null;
        groups.get('questions').push(i);
        groups.get(plan.marks[i] ?? 'open').push(i);
        if (decision === 'recommend') groups.get('recommend').push(i);
        const scope = scopeFor(q, origin) ?? (plan.source_checks?.[i] ? 'held' : null);
        if (plan.marks[i] === null && scope) groups.get(scope).push(i);
        if (q.review || decision === 'review') groups.get('human').push(i);
      });
      groups.set('settled', plan.settled.map((_, i) => i));
      // The OCR list and alignment totals overlap. These references never
      // participate in question numbering, marks or the checked set.
      const indices = plan.alignment?.unresolved_indices || [];
      const affected = new Set(indices);
      // Core measures the mark against both neighbors. A finding identifies
      // the source position only, never the reading or a question number.
      const raised = new Map();
      for (const f of findings) {
        if (f.reason !== 'raised_mark' || !f.block) continue;
        for (const slot of f.words || []) raised.set(`${f.page}/${slot}`, f.block);
      }
      manualRows = plan.unresolved.map((q, i) => ({
        ...q, unaligned: affected.has(i),
        raisedMark: q.reason === 'uncertain text geometry' && q.words.length === 1 &&
          q.other_words.length === 1 && q.words[0] !== q.other_words[0] &&
          /^[0-9]{1,3}$/.test(q.alternative) && !!q.block &&
          raised.get(`${q.page}/${q.words[0]}`) === q.block
      }));
      indexInspections();
      for (const q of plan.alignment?.non_ocr || []) manualRows.push({...q, unaligned: true});
      manualRows.sort((a, b) => a.page - b.page);
      manualRows.forEach((q, i) => {
        groups.get('unresolved').push(i);
        if (inspections.get(q)?.reviewed === false) groups.get('uninspected').push(i);
        if (q.unaligned) groups.get('unaligned').push(i);
      });
    }

    function sameReading(a, b) {
      return a && b && a.source === b.source && a.review === b.review &&
        a.current === b.current && a.alternative === b.alternative;
    }

    // Start at the inspected occurrence, then visit the rest in circular document order.
    function matching(anchor) {
      const q = plan.questions[anchor];
      const ids = groups.get('questions').filter(i => sameReading(q, plan.questions[i]));
      const pivot = ids.indexOf(anchor);
      return ids.slice(pivot).concat(ids.slice(0, pivot));
    }

    function withinMatches(ids, matches) {
      const anchor = plan.questions[matches[0]];
      return ids.every(i => sameReading(anchor, plan.questions[i]));
    }

    function switchView(matches) {
      if (locked() || (matches && !withinMatches([...checked], matches))) return;
      pageView = null; // Matches explicitly spans the document.
      filter = matches ? 'matches' : 'questions';
      if (matches) groups.set(filter, matches);
      start = matches || selected < 0 ? 0 : Math.floor(selected / size) * size;
      list.scrollTop = 0;
      render();
      list.querySelector('.rv-selected')?.scrollIntoView({block: 'start'});
      focus();
    }

    function show(sheet, withEdition, findings = [], scope = null) {
      const resume = !plan && Number.isSafeInteger(scope?.page) && scope.page > 0;
      const same = plan && plan.source_blake3 === sheet.source_blake3;
      const old = same && rows()[selected];
      const oldPairId = inspections.get(old)?.pair_id;
      const slot = old ? visible().indexOf(selected) : -1;
      // The plan pins question order. A mark refresh never grants inspection permission.
      const retain = same && plan.source_blake3 && plan.revision && plan.revision === sheet.revision &&
        plan.plan_id && plan.plan_id === sheet.plan_id;
      const saved = retain ? [...checked].filter(i => sheet.marks[i] === null &&
        samePair(plan.questions[i], sheet.questions[i])) : [];
      const matches = retain && groups.get('matches');
      const detached = attached && !withEdition;
      const restoreFocus = recovery?.focus || (retain && returnTo === 'mark');
      invalidate();
      if (restoreFocus) returnTo = resume ? 'page' : 'entry';
      for (const i of saved) checked.add(i);
      plan = sheet;
      attached = withEdition;
      groupSheet(findings);
      if (pageView) {
        const {page, home} = pageView;
        if (retain && (!detached || ![filter, home.filter].some(k => k === 'manual' || k === 'recommend'))) {
          pageView = onPage(page, home);
        } else {
          pageView = null;
          filter = home.filter;
          start = list.scrollTop = 0;
        }
      }
      if (filter === 'matches') {
        if (matches && withinMatches(matches, matches) && withinMatches(saved, matches)) {
          groups.set(filter, matches);
        } else {
          filter = 'questions';
          start = list.scrollTop = 0;
        }
      }
      if (!same || (!attached && !pageView && (filter === 'recommend' || filter === 'manual'))) {
        filter = groups.get('open').length ? 'open' :
          groups.get('uninspected').length ? 'uninspected' :
          groups.get('later').length ? 'later' :
          plan.questions.length ? 'questions' : manualRows.length ? 'unresolved' : 'settled';
        start = list.scrollTop = 0;
      }
      if (resume) {
        // Rebuild both views from this revision. No checked set, question,
        // inspection permission or row number crosses an edit.
        filter = scope.filter;
        const ids = groups.get(filter);
        const near = ids.findIndex(i => plan.questions[i].page >= scope.page);
        pageView = onPage(scope.page, {
          filter, selected: -1, slot: -1, start: near < 0 ? Math.max(0, ids.length - 1) : near, scroll: 0
        });
      }
      const indices = visible();
      selected = old ? indices.find(i => oldPairId ?
        inspections.get(rows()[i])?.pair_id === oldPairId : samePair(rows()[i], old)) ??
        indices[Math.min(slot, indices.length - 1)] ?? -1 : -1;
      const anchor = selected < 0 ? Math.min(start, indices.length - 1) : indices.indexOf(selected);
      start = Math.floor(Math.max(0, anchor) / size) * size;
      render();
    }

    function locked() { return blocked || pending || spent; }
    function busy(value, uncertain = false) {
      // A failed save or refresh can leave the sheet visible but unconfirmed.
      // Ordinary tasks also freeze the desk. Keep the last checks in that case.
      const wasBlocked = blocked;
      blocked = Boolean(value);
      const refresh = 'Refresh the project to confirm the last save and review status.';
      if (uncertain && (plan || recovery) && recovery?.message !== refresh) {
        suspend(refresh);
        return;
      }
      if (blocked === wasBlocked) return;
      if (plan || recovery) render();
    }
    function visiblePane() {
      return pane.isConnected && !pane.closest('[hidden], [inert], [aria-hidden="true"]') && pane.getClientRects().length > 0;
    }
    function focus() { target?.focus(); }

    function button(label, run, cls = '', disabled = false) {
      const b = node('button', cls, label);
      b.type = 'button';
      b.disabled = disabled || locked();
      b.addEventListener('click', run, {signal: listeners.signal});
      return b;
    }

    function changePage(offset) {
      locationEpoch++;
      releaseLocation();
      selected = -1;
      start = offset;
      list.scrollTop = 0;
      render();
      focus();
    }

    // A one-page edition supplies optical-check targets only on that page.
    // Other live conflicts remain visible in Held, without saved votes.
    function opticalTargets(scope) {
      if (!attached || !Object.hasOwn(optical, scope)) return [];
      return (pageView?.subset ?? groups).get(scope)
        .filter(i => scopeFor(plan.questions[i], plan.origins?.[i]) === scope);
    }

    async function checkHeld(reader) {
      const scope = filter;
      if (locked() || pageView) return;
      const ids = opticalTargets(scope);
      if (!ids.length) return;
      const token = generation, sheet = plan, results = optical[scope];
      results.delete(reader);
      results.delete(null);
      pending = true;
      render();
      try {
        const report = await api.checkHeld(sheet, reader, scope);
        if (!report || token !== generation || sheet !== plan) return;
        const same = report.scope === scope && report.source_blake3 === sheet.source_blake3 &&
          report.revision === sheet.revision && report.plan_id === sheet.plan_id &&
          report.mark_revision === sheet.mark_revision && Array.isArray(report.pages) &&
          report.reader === (report.pages.length ? reader : null) &&
          report.questions && Object.keys(report.questions).length === ids.length;
        if (!same || !ids.every(i => {
          const q = sheet.questions[i], row = report.questions[i + 1];
          const paired = row?.status === 'difference' || row?.reason === 'matches_current';
          return row?.page === q.page && (!paired ||
            (q.words?.length === 1 && row.original === q.words[0]));
        })) throw new Error('The print check no longer matches this review. Refresh the project.');
        if (report.reader === null) results.clear();
        results.set(report.reader, report);
      } catch (error) {
        if (token === generation) {
          clearOptical();
          api.error(error);
        }
      } finally {
        if (token === generation) {
          pending = false;
          render();
          if (!locked() && !pane.closest('[hidden], [inert], [aria-hidden="true"]')) {
            const action = head.querySelector(`.rv-read[data-reader="${reader}"]:enabled`);
            (action || head.querySelector('select.rv-filter'))?.focus();
          }
        }
      }
    }

    function printFinding(row) {
      switch (row.status) {
        case 'difference':
          if (row.matches_alternative) return 'Matched the proposed word.';
          if (!row.other) return 'Read a third word.';
          // A direction change in an untrusted word must end before the guidance.
          const finding = document.createDocumentFragment();
          finding.append('Read “', node('bdi', '', row.other), '”. Inspect the print.');
          return finding;
        case 'protected': return 'No comparison. Page flagged or checks incomplete.';
        case 'not_comparable': return 'Needs a single embedded source word.';
        case 'no_text': return 'Found no usable text.';
        case 'no_distinct_match':
          if (row.reason === 'matches_current') return 'Matched the current word. Check the print.';
          if (row.reason === 'unlocated') return 'No OCR word at this position. Inspect the print.';
          if (row.reason === 'ambiguous') return 'Conflicting or overlapping readings. Inspect the print.';
          return 'No distinct match. Compare the print.';
        default: return 'Compare the print.';
      }
    }

    // Compare only located readings for one source word. A third word can
    // exceed the host's display limit. Two withheld words may be identical.
    function disagreement(scope, i) {
      const reports = optical[scope];
      const a = reports.get('vision')?.questions[i + 1];
      const b = reports.get('paddle')?.questions[i + 1];
      if (!a || !b || a.original === undefined || a.original !== b.original) return false;
      function reading(row) {
        if (row.status === 'no_distinct_match' && row.reason === 'matches_current') return 'current';
        if (row.status === 'difference') return row.matches_alternative ? 'proposed' : 'third';
        return null;
      }
      const left = reading(a), right = reading(b);
      if (!left || !right) return false;
      if (left !== right) return true;
      return left === 'third' && !!a.other && !!b.other && a.other !== b.other;
    }

    function offerDisagreements() {
      if (optical[filter].size < 2) return;
      const ids = visible();
      const conflicts = [];
      ids.forEach((i, slot) => { if (disagreement(filter, i)) conflicts.push(slot); });
      if (!conflicts.length) return;
      const label = conflicts.length === 1 ? 'Inspect OCR disagreement' :
        `Next OCR disagreement (${conflicts.length})`;
      const jump = button(label, () => {
        if (locked()) return;
        const after = selected < 0 ? start - 1 : ids.indexOf(selected);
        const slot = conflicts.find(pos => pos > after) ?? conflicts[0];
        start = Math.floor(slot / size) * size;
        return inspect(ids[slot]);
      }, 'rv-filter rv-next');
      if (!pageView) jump.setAttribute('aria-describedby', 'heldReadStatus');
      head.append(jump);
    }

    // A manual System check can finish while the same cards are open.
    function updateReaders() {
      const paddle = head.querySelector('.rv-read[data-reader="paddle"]');
      if (!paddle) return;
      const missing = api.paddleAssets() === false;
      paddle.disabled = locked() || missing;
      head.querySelector('.rv-unavailable').hidden = !missing;
      const select = head.querySelector('select.rv-filter');
      if (missing) select.setAttribute('aria-describedby', 'heldReadStatus');
      else select.removeAttribute('aria-describedby');
    }

    // Keep the page pinned while following a footnote or comparing a second
    // page of the PDF. Only a deliberate click changes the queue.
    function pageScope() {
      if (!pageView || recovery) return null;
      // Edition guidance is detached on edit. Its lists cannot be restored.
      return {page: pageView.page, filter: ['questions','open','keep','later'].includes(filter) ? filter : 'open'};
    }
    function onPage(page, home) {
      const subset = new Map();
      for (const key of pageFilters) {
        subset.set(key, groups.get(key).filter(i => plan.questions[i].page === page));
      }
      return {page, home, subset};
    }

    function shownPage(n) {
      displayed = n;
      const jump = head.querySelector('.rv-local');
      if (!jump) return;
      const here = Number.isSafeInteger(n) && n > 0;
      const available = here && groups.get('questions').some(i => plan.questions[i].page === n);
      jump.hidden = !here || pageView?.page === n;
      jump.textContent = 'Page ' + n;
      jump.disabled = !available || locked();
      jump.title = available ? 'Show only questions on page ' + n : 'No editable questions on page ' + n;
      jump.setAttribute('aria-label',jump.title);
    }

    function jumpToPage() {
      if (locked() || recovery || rows() !== plan.questions || filter === 'matches') return;
      const ids = visible();
      const view = onPage(displayed, pageView?.home ?? {
        filter, selected, question: plan.questions[selected], slot: ids.indexOf(selected),
        first: ids[start], start, scroll: list.scrollTop
      });
      if (!view.subset.get('questions').length) return;
      pageView = view;
      if (!visible().length) filter = 'questions';
      changePage(0);
    }

    function allPages() {
      if (locked() || recovery || !pageView) return;
      const {home} = pageView;
      pageView = null;
      locationEpoch++;
      releaseLocation();
      filter = home.filter;
      const ids = visible();
      // Marks can remove the old anchor from this filter. Restore only
      // list position and selection. Inspect again to authorize a decision.
      const kept = ids.indexOf(home.selected);
      selected = kept >= 0 && samePair(home.question, plan.questions[home.selected]) ? home.selected :
        home.slot < 0 ? -1 : ids[Math.min(home.slot, ids.length - 1)] ?? -1;
      const anchor = selected < 0 ? ids.indexOf(home.first) : ids.indexOf(selected);
      const slot = anchor < 0 ? Math.min(home.start, ids.length - 1) : anchor;
      start = Math.floor(Math.max(0, slot) / size) * size;
      render();
      list.scrollTop = home.scroll;
      const row = list.querySelector('.rv-selected button.rv-open');
      const back = row ?? head.querySelector('.rv-local:enabled') ?? target;
      back?.focus({preventScroll:true});
      if (row) {
        const button = row.getBoundingClientRect(), viewport = list.getBoundingClientRect();
        if (button.top >= viewport.bottom || button.bottom <= viewport.top) {
          row.scrollIntoView({block:'nearest'});
        }
      }
    }

    // Accept creates a new revision and invalidates all checked choices.
    // Never let the scoped view act on or silently clear choices outside it.
    function hiddenChecks() {
      if (!pageView || !checked.size) return 0;
      return checked.size - visible().reduce((n,i) => n + Number(checked.has(i)), 0);
    }

    function header() {
      if (filter === 'matches') {
        const total = groups.get(filter).length;
        target = button('Back to all questions', () => switchView(null), 'rv-filter');
        head.replaceChildren(node('div', 'rv-meta', `${total} matches · ${checked.size} checked`), target,
          node('div', 'rv-note', `Inspect another card to skip. ${impact()}`));
        return;
      }
      const select = node('select', 'rv-filter');
      const scope = pageView?.subset ?? groups;
      select.setAttribute('aria-label', pageView ? 'Review filter for page ' + pageView.page : 'Review filter');
      select.disabled = locked();
      for (const [key, name] of filters) {
        if (!scope.has(key)) continue;
        if (pageView && !attached && key !== filter && (key === 'recommend' || key === 'manual')) continue;
        if (key === 'unaligned' && !groups.get(key).length && filter !== key) continue;
        if (key === 'uninspected' && !inspections.size && filter !== key) continue;
        const option = node('option', '', `${name} (${scope.get(key).length})`);
        option.value = key;
        option.selected = key === filter;
        select.append(option);
      }
      select.addEventListener('change', () => {
        filter = select.value;
        changePage(0);
      }, {signal: listeners.signal});
      const summary = node('div', 'rv-meta rv-counts');
      for (const key of ['open', 'keep', 'later']) {
        const counter = node('span');
        counter.append(node('strong', '', scope.get(key).length), ' ' + filters.get(key));
        summary.append(counter);
      }
      if (pageView) {
        const title = node('div', 'rv-meta rv-page-title');
        title.append(node('strong', '', 'Page ' + pageView.page + ' only'),
          button('All pages', allPages, 'rv-back'));
        const pick = node('div','rv-pick');
        pick.append(select, button('',jumpToPage,'rv-local'));
        head.replaceChildren(title, summary, pick);
        shownPage(displayed);
        if (hasOpenChoice() && !hiddenChecks()) head.append(node('div','rv-note',impact()));
        if (opticalTargets(filter).length) {
          head.append(node('div','rv-note','For OCR across the edition, choose All pages, then ' + filters.get(filter) + '.'));
          offerDisagreements();
        }
        target = select;
        return;
      }
      const count = opticalTargets(filter).length;
      const canCheck = count > 0;
      const reading = filter === 'manual' ? 'manual readings' : 'held words';
      const hint = canCheck && count < groups.get(filter).length ?
        `Check the ${count} of ${groups.get(filter).length} ${reading} covered by this edition · On this Mac` :
        canCheck ? `Check ${reading} in PDF · On this Mac` :
        filter === 'settled' ? 'These readings are already in the text.' :
        rows() === manualRows ? '' :
        groups.get(filter).length === 0 ? '' :
        hasOpenChoice() ? `${impact()} Use Check & next, then Accept checked to apply changes together.` :
        'Clear a mark to reconsider a reading.';
      head.replaceChildren(summary);
      if (manualRows.length && inspectionWarning) {
        head.append(node('div', 'rv-note', inspectionWarning));
      } else if (manualRows.length) {
        const left = groups.get('uninspected').length;
        if (inspections.size) {
          const done = inspections.size - left;
          const label = node('div', 'rv-meta');
          label.append(node('span', '', `OCR pairs · ${done} of ${inspections.size} inspected`),
            node('span', left ? '' : 'rv-complete', `${left} left`));
          const meter = node('progress', 'rv-progress');
          meter.setAttribute('aria-label', 'OCR pairs inspected in this document');
          meter.max = inspections.size;
          meter.value = done;
          head.append(label, meter);
        }
        const other = manualRows.length - inspections.size;
        if (other) head.append(node('div', 'rv-note', `${other} view-only · See Unresolved`));
      }
      if (rows() === plan.questions && displayed > 0) {
        const pick = node('div','rv-pick');
        pick.append(select, button('',jumpToPage,'rv-local'));
        head.append(pick);
        shownPage(displayed);
      } else head.append(select);
      if (hint) head.append(node('div', 'rv-note', hint));
      if (canCheck) {
        const actions = node('div', 'rv-readers');
        const result = node('div', 'rv-note');
        result.id = 'heldReadStatus';
        result.setAttribute('role', 'status');
        for (const [reader, name] of api.heldReaders) {
          const read = button(name, () => checkHeld(reader), 'rv-filter rv-read');
          read.dataset.reader = reader;
          read.setAttribute('aria-label', `Check ${reading} in PDF with ${name} on this Mac`);
          read.setAttribute('aria-describedby', result.id);
          actions.append(read);
        }
        for (const report of optical[filter].values()) {
          const n = report.pages.length;
          result.append(node('div', '', n ? `${api.heldReaders.get(report.reader)} · ${n} ${n === 1 ? 'page' : 'pages'} read` :
            'No eligible pages. No OCR ran.'));
        }
        result.append(node('div', 'rv-unavailable', 'Paddle OCR files unavailable in this copy.'));
        result.append('No edits. OCR can repeat errors. Inspect the print.');
        head.append(actions, result);
        offerDisagreements();
        updateReaders();
      }
      const unaligned = groups.get('unaligned').length;
      if (plan.unaligned > unaligned) {
        head.append(node('div', 'rv-note', `${plan.unaligned} unaligned. Some may have no review row.`));
      } else if (unaligned && (filter === 'unresolved' || filter === 'unaligned')) {
        const count = `${unaligned} of ${manualRows.length} unresolved ${manualRows.length === 1 ? 'reading' : 'readings'}`;
        head.append(node('div', 'rv-note', `${count} could not be matched reliably to editable text. You can still inspect the PDF.`));
      }
      target = select;
    }

    function hasOpenChoice() {
      return rows() === plan.questions && visible().some(i => plan.marks[i] === null);
    }

    function impact() {
      return attached ? 'Accept creates a revision and removes attached edition guidance.' :
        'Accept creates a revision.';
    }

    function canCheck() {
      return !locked() && rows() === plan.questions && current(selected) &&
        plan.marks[selected] === null && !checked.has(selected);
    }

    function checkNext() {
      if (!canCheck()) return;
      checked.add(selected);
      const indices = visible();
      for (let slot = indices.indexOf(selected, start) + 1; slot < indices.length; slot++) {
        const i = indices[slot];
        if (checked.has(i) || plan.marks[i] !== null) continue;
        start = Math.floor(slot / size) * size;
        return inspect(i);
      }
      render();
      focus();
    }

    async function inspect(i) {
      if (locked()) return;
      const token = generation;
      releaseLocation();
      selected = i;
      const epoch = ++locationEpoch, q = rows()[i];
      locationHint = 'Locating…';
      pending = true;
      render();
      try {
        if (await api.locate(q) && token === generation && epoch === locationEpoch && api.showing(q, plan)) {
          locatedRow = q;
          verified = i;
        }
      } catch (error) {
        if (token === generation) api.error(error);
      } finally {
        // release() tests object identity. A sheet replaced during navigation
        // must not leave its old question highlighted on a new revision.
        if (token !== generation || (epoch === locationEpoch && verified < 0)) api.release(q);
        if (token === generation) {
          if (epoch === locationEpoch) locationHint = verified < 0 ? 'Retry location' : '';
          pending = false;
          render();
          if (epoch === locationEpoch && visiblePane()) {
            list.querySelector('.rv-selected')?.scrollIntoView({block: 'start'});
            focus();
          }
        }
      }
    }

    async function setInspection(i, entry) {
      const token = generation, epoch = locationEpoch;
      const valid = () => token === generation && epoch === locationEpoch && !blocked &&
        rows() === manualRows && inspections.get(manualRows[i]) === entry && current(i);
      if (locked() || !valid()) return;
      const action = {op: 'inspection', plan_id: plan.plan_id, mark_revision: plan.mark_revision,
        stamp: plan.inspections.stamp, pair_id: entry.pair_id, reviewed: !entry.reviewed, attach: !!attached};
      returnTo = 'mark';
      pending = true;
      render();
      try {
        if (!valid()) return;
        const ok = await api.decide(action, plan, valid);
        if (token === generation && ok) spent = true;
      } finally {
        if (token === generation) {
          pending = false;
          render();
        }
      }
    }

    async function decide(status, batch = false) {
      if (locked() || (!batch && (!current(verified) || rows() !== plan.questions))) return;
      const ids = batch ? [...checked] : [verified];
      if (!ids.length || (!status && ids.some(i => plan.marks[i] !== null))) return;
      if (!status && hiddenChecks()) return;
      if (pageView || filter === 'matches') {
        const allowed = new Set(visible());
        if (ids.some(i => !allowed.has(i))) return;
      }
      const others = checked.size - Number(checked.has(verified));
      const token = generation, epoch = locationEpoch;
      const valid = () => token === generation && !blocked &&
        (batch || (epoch === locationEpoch && current(ids[0])));
      const action = {op: status ? 'mark' : 'accept', plan_id: plan.plan_id,
        mark_revision: plan.mark_revision, questions: ids.map(i => i + 1)};
      if (status) action.status = status;
      returnTo = status ? 'mark' : batch ? 'batch' : 'single';
      pending = true;
      render();
      try {
        if (!status) {
          const selected = new Set(ids);
          const held = groups.get('held');
          const source = held.filter(i => selected.has(i)).length;
          // Later keeps its own filter, but accepting still detaches its evidence.
          const deferred = attached ? groups.get('later').filter(i => {
            const origin = plan.origins?.[i];
            return origin && (plan.source_checks?.[i] || scopeFor(plan.questions[i], origin) === 'held');
          }).length : 0;
          const pendingChecks = attached ? deferred + held.filter(i => !selected.has(i) && plan.origins?.[i]).length : 0;
          const details = [impact()];
          if (source) details.push(`Check the PDF before accepting ${source === 1 ? 'this held reading' : 'these ' + source + ' held readings'}.`);
          if (pendingChecks) {
            const later = deferred ? ` (${deferred} marked Later)` : '';
            details.push(`Review will close for ${pendingChecks} unselected source ${pendingChecks === 1 ? 'check' : 'checks'}${later}. Cancel to inspect first.`);
          }
          if (batch) {
            const scope = pageView ? 'Apply checked readings on page ' + pageView.page + ' only.' :
              filter === 'matches' ? 'Apply checked matches across all pages of this set.' :
              'Apply all checked readings, including those outside this view.';
            if (!await api.confirm(`Accept ${ids.length} checked ${ids.length === 1 ? 'change' : 'changes'}?`,
              [scope, ...details].join(' '))) return;
          } else if (others || source || pendingChecks) {
            if (others) details.push(`Your other ${others === 1 ? 'checked choice' : `${others} checked choices`} will be cleared. Cancel to use Accept checked instead.`);
            if (!await api.confirm('Accept only this change?', details.join(' '))) return;
          }
        }
        if (!valid()) return;
        const ok = await api.decide(action, plan, valid);
        if (token === generation && ok) spent = true;
      } finally {
        if (token === generation) {
          pending = false;
          render();
        }
      }
    }

    // Private, uncached excerpts. A change of mark need not change the document revision.
    let dismissPrint = null, readingPrint = false;
    async function comparePrint(i, launch) {
      if (!plan || locked() || dismissPrint || rows() !== plan.questions || !current(i) || plan.marks[i] !== null) return;
      if (readingPrint) {
        api.error(new Error('Finishing the previous comparison. Try again in a moment.'));
        return;
      }
      const token = generation, epoch = locationEpoch, sheet = plan, q = sheet.questions[i];
      const edition = !!attached, marks = sheet.mark_revision;
      const currentQuestion = () => token === generation && epoch === locationEpoch && plan === sheet &&
        !locked() && edition === !!attached && rows() === sheet.questions && sheet.questions[i] === q &&
        sheet.mark_revision === marks && sheet.marks[i] === null && current(i);
      const stage = node('div', 'rv-print-grid');
      const status = node('p', 'rv-print-hint', 'Finding examples on the original page…');
      status.setAttribute('role', 'status');
      stage.append(status);
      const lifetime = new AbortController();
      let closeView;
      const panel = window.studioUI.dialog('Digit one or lowercase L?',
        `Page ${q.page} · Question ${i + 1} · Original print may include nearby text.`,
        [['Back to question', null]], stage, (dialog, close) => {
          dialog.classList.add('rv-print');
          closeView = dismissPrint = () => { if (dialog.open) close(null); };
          return dialog.querySelector('button');
        });
      window.addEventListener('blur', closeView, {signal:lifetime.signal});
      document.addEventListener('visibilitychange', () => {
        if (document.hidden) closeView();
      }, {signal:lifetime.signal});
      const live = () => closeView === dismissPrint && stage.isConnected && !document.hidden && currentQuestion();
      const images = [];
      const clearPixels = () => {
        for (const image of images) image.removeAttribute('src');
        images.length = 0;
      };
      const incomplete = () => new Error('The print comparison is incomplete. Inspect the original PDF.');
      function excerpt(crop, label, context) {
        const {width, height, left, length, top, rows, slot} = crop;
        if (![width, height, left, length, top, rows, slot].every(Number.isSafeInteger) || width <= 0 || height <= 0 ||
            width > 1600 || height > 360 || slot < 0 || left < 0 || length <= 0 || left + length > width ||
            top < 0 || rows <= 0 || top + rows > height ||
            typeof crop.png !== 'string' || crop.png.length > 4 * 1024 * 1024) throw incomplete();
        const strip = node('div', context ? 'rv-print-strip rv-print-context' : 'rv-print-strip');
        const ink = node('div', 'rv-print-ink');
        ink.style.setProperty('--pixels', width);
        const image = node('img');
        image.alt = label + ' · source slot ' + slot;
        image.draggable = false;
        image.width = width;
        image.height = height;
        images.push(image);
        image.src = window.studioUI.imageURI(crop);
        const line = node('div', 'rv-print-line');
        line.setAttribute('aria-hidden', 'true');
        // OCR boxes can intersect the strokes themselves. Put all four
        // guides outside the image at every zoom level.
        const sides = node('div', 'rv-print-sides');
        sides.setAttribute('aria-hidden', 'true');
        sides.style.top = 100 * top / height + '%';
        sides.style.height = 100 * rows / height + '%';
        line.style.left = 100 * left / width + '%';
        line.style.width = 100 * length / width + '%';
        ink.append(image, line, sides);
        strip.append(ink);
        return strip;
      }
      function group(title, crops, context = null) {
        const section = node('div', 'rv-print-group');
        section.append(node('h3', '', title));
        for (const c of crops) section.append(excerpt(c, title, false));
        if (context) section.append(excerpt(context, 'Surrounding line', true));
        return section;
      }
      const changed = () => Object.assign(new Error('Refresh before comparing print.'), {code:'stale'});
      function sameEvidence(r) {
        return r?.page === q.page && r.question === i + 1 && r.source_blake3 === sheet.source_blake3 &&
          r.revision === sheet.revision && r.plan_id === sheet.plan_id && r.mark_revision === marks;
      }
      async function confirmPrint() {
        const r = await api.comparePrint(sheet, i + 1, edition, true);
        if (!live()) { closeView(); return false; }
        if (!sameEvidence(r) || r.confirmed !== true || r.slot !== q.words[0]) throw changed();
        return true;
      }
      function unavailable(failure) {
        clearPixels();
        if (!live()) return closeView();
        if (['stale','marks_changed','inspections_changed','refresh_required'].includes(failure?.code)) {
          const moved = failure.code === 'refresh_required';
          suspend(moved ? 'The project changed on disk. Reopen the intended project before reviewing.' :
            'The project or its review marks changed. Refresh from disk before inspecting this word again.',
            {retry: moved ? null : api.refreshReview, focus: true});
          return;
        }
        status.textContent = failure?.code === 'busy' ? 'The project is in use. Try the comparison again shortly.' :
          failure?.code === 'rejected' ? 'No suitable comparison is available. Inspect the original PDF.' :
          'Could not verify these words. Inspect the original PDF.';
        stage.replaceChildren(status);
      }
      async function showPrint() {
        const r = await api.comparePrint(sheet, i + 1, edition);
        if (!live()) return closeView();
        if (!sameEvidence(r)) throw changed();
        if (!r.word || !r.line || r.word.slot !== q.words?.[0] || r.word.slot !== r.line.slot ||
            ![r.digits, r.letters].every(set => Array.isArray(set) && set.length && set.length <= 2)) throw incomplete();
        const samples = [r.word, ...r.digits, ...r.letters];
        if (new Set(samples.map(c => c.slot)).size !== samples.length) throw incomplete();
        const subject = group('Disputed word', [r.word], r.line);
        const digit = group('Possible digit 1', r.digits);
        const letter = group('Possible lowercase l', r.letters);
        await Promise.all(images.map(async image => {
          await image.decode();
          if (image.naturalWidth !== Number(image.getAttribute('width')) ||
              image.naturalHeight !== Number(image.getAttribute('height'))) throw incomplete();
        }));
        if (!live()) return closeView();
        if (!await confirmPrint() || !live()) return closeView();
        stage.style.setProperty('--widest', Math.max(...samples.map(c => c.width)));
        status.textContent = 'The samples share one scale. Margin marks show approximate word positions. Teal marks the surrounding line. If unsure, leave the question open.';
        const zoom = node('button', 'rv-print-zoom', 'Enlarge words');
        zoom.type = 'button';
        zoom.setAttribute('aria-pressed', 'false');
        function resize() {
          const large = stage.classList.toggle('rv-print-expanded');
          zoom.setAttribute('aria-pressed', String(large));
          zoom.textContent = large ? 'Fit words' : 'Enlarge words';
          for (const strip of stage.querySelectorAll('.rv-print-strip:not(.rv-print-context)')) {
            if (large && strip.scrollWidth > strip.clientWidth) {
              strip.tabIndex = 0;
              strip.setAttribute('role', 'group');
              strip.setAttribute('aria-label', strip.querySelector('img').alt);
            } else {
              for (const key of ['tabindex','role','aria-label']) strip.removeAttribute(key);
            }
            const line = strip.querySelector('.rv-print-line').getBoundingClientRect();
            const box = strip.getBoundingClientRect();
            strip.scrollLeft += line.left - box.left + (line.width - strip.clientWidth) / 2;
          }
        }
        zoom.addEventListener('click', async () => {
          if (!live()) return closeView();
          if (readingPrint) return;
          readingPrint = true;
          zoom.setAttribute('aria-busy', 'true');
          try {
            if (await confirmPrint() && live()) resize();
          } catch (failure) {
            unavailable(failure);
          } finally {
            readingPrint = false;
            zoom.removeAttribute('aria-busy');
          }
        }, {signal:lifetime.signal});
        stage.replaceChildren(zoom, subject, digit, letter, status);
      }
      readingPrint = true;
      showPrint().catch(unavailable).finally(() => { readingPrint = false; });
      try { await panel; }
      finally {
        lifetime.abort();
        clearPixels();
        stage.replaceChildren();
        if (closeView === dismissPrint) dismissPrint = null;
        if (currentQuestion() && launch.isConnected) launch.focus({preventScroll:true});
      }
    }

    function controls(card, i, mark) {
      const actions = node('div', 'rv-actions');
      if (mark === null) {
        const box = node('input', 'rv-check');
        box.type = 'checkbox';
        box.checked = checked.has(i);
        box.disabled = locked();
        box.addEventListener('change', () => {
          if (locked() || !current(i)) return render();
          if (box.checked) checked.add(i);
          else checked.delete(i);
          render();
          list.querySelector('.rv-check')?.focus();
        }, {signal: listeners.signal});
        const label = node('label', 'rv-batch');
        label.append(box, node('span', '', 'Include in checked set'));
        card.append(label);
        if (plan.compare_print?.includes(i + 1)) {
          actions.append(button('Compare print', e => comparePrint(i, e.currentTarget)));
        }
        actions.append(button('Accept', () => decide(), 'primary', !!hiddenChecks()));
      } else actions.append(button('Clear mark', () => decide('clear')));
      if (mark !== 'keep') actions.append(button('Keep', () => decide('keep')));
      if (mark !== 'later') actions.append(button('Later', () => decide('later')));
      card.append(actions);
      if (filter === 'matches') return;
      const matches = matching(i);
      if (matches.length < 2) return;
      const outside = !withinMatches([...checked], matches);
      const row = node('div', 'rv-match');
      row.append(button(`Matches (${matches.length})${pageView ? ' · All pages' : ''}`, () => switchView(matches), '', outside));
      if (outside) row.append(node('span', 'rv-note', 'Uncheck unrelated choices or reset before viewing matches.'));
      card.append(row);
    }

    function item(i) {
      const q = rows()[i], question = rows() === plan.questions, settled = filter === 'settled';
      const active = selected === i;
      const located = current(i);
      const card = node('div', active ? 'rv-card rv-selected' : 'rv-card');
      if (located) card.classList.add('rv-current');
      const open = settled ? node('div', 'rv-open') : button('', () => inspect(i), 'rv-open');
      const source = q.raisedMark ? 'Possible raised mark' : sources.get(q.source) || 'Other OCR';
      const meta = node('span', 'rv-meta', `Page ${q.page} · ${source}`);
      if (!settled) {
        const label = located ? (question ? 'Located' : 'Page shown') : active && locationHint ? locationHint : 'Inspect';
        meta.append(node('span', 'rv-link', question && checked.has(i) ? `Checked · ${label}` : label));
        if (active || target.classList.contains('rv-filter')) target = open;
      }
      const currentLabel = settled ? 'Original' : question ? 'Current' : 'Extracted text';
      const otherLabel = settled ? 'In text' : question ? 'Proposed' : q.source ? 'Alternative' : 'Other OCR';
      open.append(meta, reading(currentLabel, q.current), reading(otherLabel, q.alternative, question));
      if (question) {
        const context = node('span', 'rv-context', excerpt(q.left, 220, true));
        context.append(node('strong', '', excerpt(q.current, previewLimit)), document.createTextNode(excerpt(q.right, 220)));
        open.append(context);
      } else if (q.raisedMark && located) {
        open.append(node('span', 'rv-context', 'Position alone cannot confirm a footnote number. Check both readings against the PDF.'));
      }
      const entry = inspections.get(q);
      if (q.unaligned || entry) {
        const status = !entry ? 'No inspection status' : entry.reviewed ? 'Inspected' : 'Not inspected';
        open.append(node('span', entry?.reviewed ? 'rv-complete' : 'rv-warn', `${q.unaligned ? 'Unaligned' : 'Source pair'} · ${status}`));
      }
      if (!question && !settled) open.append(node('span', 'rv-note', 'Raw evidence only. The saved text may differ.'));
      if (q.reason && !(q.source === 'alternative_ocr' && q.reason === 'second reading')) open.append(node('span', 'rv-note', excerpt(q.reason)));
      if (!settled && (q.words.length !== 1 || q.other_words.length > 1)) {
        const count = (n, source) => `${n} ${source} ${n === 1 ? 'word' : 'words'}`;
        const boxes = count(q.words.length, 'source') + (q.other_words.length ? ' · ' + count(q.other_words.length, 'other OCR') : '');
        open.append(node('span', 'rv-note', boxes));
      }
      card.append(open);
      if (q.current.length > previewLimit || q.alternative.length > previewLimit) {
        const details = node('details', 'rv-full');
        details.append(node('summary', 'rv-link', 'Full readings'));
        details.addEventListener('toggle', () => {
          if (!details.open || details.childElementCount > 1) return;
          const text = node('div', 'rv-scroll');
          text.tabIndex = 0;
          text.setAttribute('role', 'region');
          text.setAttribute('aria-label', `Full readings on page ${q.page}: ${currentLabel} and ${otherLabel}`);
          text.append(reading(currentLabel, q.current, false, true), reading(otherLabel, q.alternative, question, true));
          details.append(text);
        }, {signal: listeners.signal});
        card.append(details);
      }
      if (question) {
        const mark = plan.marks[i];
        const tags = node('div', 'rv-tags');
        const origin = attached ? plan.origins?.[i] : null;
        const hint = attached && prior(origin, plan.decisions[i]);
        if (mark || origin?.mark_then) tags.append(node('strong', '', mark ? `Marked ${marks.get(mark)}` : 'Mark cleared'));
        if (origin?.held === 'recommend' || origin?.held === 'keep') {
          const favored = origin.held === 'recommend' ? 'proposal' : 'current text';
          const method = origin.kind === 'votes' ? 'votes' : 'score';
          const reuse = origin.cached === true ? 'reused ' : origin.cached === false ? 'new ' : '';
          tags.append(node('span', 'rv-warn', `Held at cleanup · ${reuse}${method}`));
          tags.append(node('span', 'rv-note', `Model favored the ${favored}.`));
        } else if (hint) {
          tags.append(node('span', 'rv-link', `At cleanup: ${hint}`));
          if (origin?.batch === 'insufficient' || origin?.batch === 'contested') {
            const reason = origin.batch === 'contested' ? 'Check source wording' : 'Insufficient evidence';
            tags.append(node('span', 'rv-warn', `${reason} · review individually`));
          }
        }
        const scope = scopeFor(q, origin);
        if ((plan.source_checks?.[i] || origin?.both_require_review === true) && !origin?.held && origin?.kind !== 'inspect_source') {
          tags.append(node('span', 'rv-warn', 'Both readings need a source check.'));
        }
        if (scope && disagreement(scope, i)) tags.append(node('span', 'rv-warn', 'OCR readers disagree'));
        for (const report of scope ? optical[scope].values() : []) {
          const evidence = report.questions[i + 1];
          if (!evidence) continue;
          const text = node('span', 'rv-note rv-finding');
          // A word excluded before OCR has the same explanation for both readers.
          const skipped = evidence.status === 'not_comparable' ||
            (evidence.status === 'protected' && !report.pages.includes(q.page));
          if (!skipped) text.append(node('b', '', api.heldReaders.get(report.reader)), ' · ');
          text.append(printFinding(evidence));
          tags.append(text);
          if (skipped) break;
        }
        if (origin?.mark_then && origin.kind !== 'human_mark') {
          tags.append(node('span', 'rv-note', `Mark then: ${marks.get(origin.mark_then)}`));
        }
        if (q.review && origin?.kind !== 'manual') tags.append(node('span', 'rv-warn', 'Manual review only'));
        if (tags.childElementCount) card.append(tags);
        if (located) controls(card, i, mark);
      } else if (entry && located) {
        const actions = node('div', 'rv-actions');
        actions.append(button(entry.reviewed ? 'Reopen' : 'Mark inspected', () => setInspection(i, entry)));
        card.append(node('div', 'rv-note', 'Inspection leaves the text unchanged.'), actions);
      }
      return card;
    }

    function footer(count) {
      foot.replaceChildren();
      if (count > size) {
        const range = `${start + 1}–${Math.min(start + size, count)} of ${count}`;
        const nav = node('div', 'rv-meta');
        nav.append(button('Prev', () => changePage(start - size), '', !start), node('span', '', range),
          button('Next', () => changePage(start + size), '', start + size >= count));
        foot.append(nav);
      }
      if (checked.size) {
        if (rows() !== plan.questions) {
          foot.append(node('div', 'rv-note', 'Accept checked edits the questions checked elsewhere.'));
        }
        const hidden = hiddenChecks();
        if (hidden) {
          foot.append(node('div', 'rv-note', `${hidden} checked outside this list. Return to All pages to accept changes.`));
        }
        const countHere = checked.size - hidden;
        const bar = node('div', 'rv-actions');
        bar.append(button(`Accept checked (${countHere})`, () => decide(null, true), 'primary', !!hidden),
          button(pageView ? 'Reset here' : 'Reset', () => {
            if (pageView) visible().forEach(i => checked.delete(i));
            else checked.clear();
            returnTo = 'entry';
            render();
          }, !countHere));
        if (countHere) foot.append(bar);
      }
      if (hasOpenChoice()) {
        const next = button('Check & next', checkNext, 'rv-next', !canCheck());
        if (!next.disabled) {
          const q = plan.questions[selected];
          next.setAttribute('aria-label', `Check & next · Page ${q.page}: ${excerpt(q.current, previewLimit)} → ${excerpt(q.alternative, previewLimit)}`);
          target = next;
        }
        foot.append(next);
      }
    }

    function render() {
      dismissPrint?.();
      reportChecks();
      const scroll = list.scrollTop;
      listeners?.abort();
      listeners = new AbortController();
      if (recovery) {
        head.replaceChildren(node('div', 'rv-note', recovery.message));
        list.replaceChildren();
        foot.replaceChildren();
        target = null;
        if (recovery.retry) {
          target = button('Retry review', recovery.retry, 'primary');
          foot.append(target);
          if (recovery.detach) foot.append(button('Use readings only', recovery.detach));
        }
      } else {
        header();
        const indices = visible();
        list.replaceChildren(...indices.slice(start, start + size).map(item));
        if (!indices.length) {
          const message = pageView ? `No items in this filter on page ${pageView.page}. Choose another filter or return to All pages.` :
            filter === 'uninspected' && !inspectionWarning ? 'No eligible OCR pairs left to inspect. Unresolved readings remain available.' :
            filter === 'open' ? 'No open questions. Choose another filter to see marks or evidence.' :
            'No items in this view.';
          list.append(node('p', 'rv-empty', message));
        }
        footer(indices.length);
        list.scrollTop = scroll;
      }

      // The host may release its busy lock after the decision settles.
      if (!returnTo || locked()) return;
      const destination = returnTo;
      returnTo = null;
      if (!visiblePane()) return;
      if (recovery) return focus();
      const accept = destination === 'batch' ? foot.querySelector('button.primary') :
        destination === 'single' ? list.querySelector('.rv-selected button.primary') : null;
      const entry = list.querySelector(destination === 'page' ? 'button.rv-open:enabled' : '.rv-selected button.rv-open');
      (accept ?? entry ?? head.querySelector('.rv-filter')).focus();
    }

    clear();
    return {show, busy, focus, clear, shownPage, leaveLocation, pageScope, pagePinned: () => !!pageView, closePrint: () => dismissPrint?.(), suspend, updateReaders, suspended: () => !!recovery,
      // The tab signals outstanding actions. View-only evidence stays in the sheet.
      needsReview: () => Boolean(groups && (groups.get('open').length || groups.get('later').length ||
        groups.get('uninspected').length || (manualRows.length && inspectionWarning))),
      pendingCount, checkedCount: () => recovery ? 0 : pendingCount()};
  };
})();
