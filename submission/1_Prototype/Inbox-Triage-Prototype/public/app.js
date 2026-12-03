'use strict';

const TYPE_ORDER = ['complaints', 'payments', 'receipts', 'other'];

const TYPE_META = {
  complaints: { label: 'Complaints', color: '#ff6c4c' },
  payments: { label: 'Payments', color: '#8b6cf6' },
  receipts: { label: 'Receipts', color: '#34d399' },
  other: { label: 'Other', color: '#f0a73a' }
};

const SUB_CATEGORIES = {
  complaints: [
    'Delivery & shipping',
    'Damaged item',
    'Wrong item',
    'Billing & charges',
    'Refunds & returns',
    'Account access',
    'Staff & service',
    'Product quality',
    'Cancellation',
    'Other query'
  ],
  payments: [
    'Payment failed',
    'Payment pending',
    'Duplicate charge',
    'Chargeback',
    'Refund status',
    'Payment confirmation',
    'Other payment'
  ],
  receipts: [
    'GST invoice',
    'Invoice correction',
    'Payment receipt',
    'Refund receipt',
    'Duplicate receipt',
    'Other receipt'
  ],
  other: ['Unclassified']
};

const store = {
  emails: [],
  stats: null,
  simulation: { running: true, speed: 1 },
  search: '',
  reviewOnly: false,
  categoryFilter: null,
  selectedId: null,
  connected: false,
  lastEmailId: null,
  view: 'flow',
  inbox: { lane: 'all', severity: 'any', source: 'any', review: false, limit: 50 },
  ai: null,
  rules: null,
  companies: [],
  companyId: null,
  advice: null,
  overview: [],
  adviceSignature: ''
};

const els = { counts: {}, destBodies: {}, destHeads: {}, destinations: {} };
let stateLoaded = false;
let openedOnce = false;
let searchTimer = null;
let toastTimer = null;
let flowRaf = null;
let flowObserver = null;

document.addEventListener('DOMContentLoaded', init);

function init() {
  cacheElements();
  bindEvents();
  initViews();
  initCompanies();
  initTextSize();
  initComposer();
  loadState().finally(connectStream);
  window.setInterval(updateRelativeTimes, 30000);
  window.addEventListener('resize', scheduleFlowDraw);

  if ('ResizeObserver' in window && els.flowCanvas) {
    flowObserver = new ResizeObserver(() => scheduleFlowDraw());
    flowObserver.observe(els.flowCanvas);
  }

  if (document.fonts && document.fonts.ready) {
    document.fonts.ready.then(scheduleFlowDraw).catch(() => {});
  }
}

function cacheElements() {
  const ids = [
    'streamStatus', 'streamLabel', 'searchInput', 'notifyBtn', 'notifyDot', 'settingsBtn',
    'statTotal', 'statHigh', 'statReview', 'statConfidence',
    'toggleBtn', 'toggleLabel', 'burstBtn', 'resetBtn',
    'lastRoute', 'flowCanvas', 'flowLines', 'flowLayer', 'flowSource', 'sourceCount',
    'sourceStream', 'sourceOutlet', 'flowHub', 'hubRate',
    'countComplaints', 'countPayments', 'countReceipts', 'countOther',
    'destComplaints', 'destPayments', 'destReceipts', 'destOther',
    'headComplaints', 'headPayments', 'headReceipts', 'headOther',
    'resultCount', 'filterChip', 'filterLabel', 'clearFilter', 'reviewOnly', 'requestList',
    'backdrop', 'drawer', 'drawerType', 'drawerSubject', 'drawerAvatar',
    'drawerName', 'drawerEmail', 'drawerTime', 'drawerConfidence', 'drawerBar',
    'drawerBody', 'drawerGrid', 'closeDrawer', 'toast', 'drawerSource', 'drawerNote', 'footerEngine',
    'inboxLanes', 'inboxSeverity', 'inboxSource', 'inboxReview', 'inboxClear', 'inboxList', 'inboxMore', 'inboxSummary',
    'aiCard', 'aiPill', 'aiForm', 'aiAccount', 'aiToken', 'aiTokenHint', 'aiModel', 'aiModelNote', 'aiMinConf',
    'aiMinConfOut', 'aiBudget', 'aiSave', 'aiTest', 'aiClearToken', 'aiMessage', 'aiUsage',
    'rulesGrid', 'rulesSummary', 'insightTiles', 'insightGrid', 'insightsSummary',
    'companySelect', 'companyAvatar', 'heroCompany', 'adviceTitle', 'adviceSummary', 'adviceDownload',
    'companyCards', 'adviceHeading', 'adviceMeta', 'adviceTiles', 'adviceList', 'benchCard',
    'companyForm', 'companyName', 'companyProfile', 'companyRemove', 'companyMessage',
    'textSizeBtn', 'composerCompany', 'composerForm', 'composerText', 'composerName', 'composerSubject',
    'composerPreview', 'composerSend', 'composerMessage', 'routeBox',
    'aiReportModel', 'aiReportModelNote', 'adviceAi', 'aiReport', 'aiReportTitle', 'aiReportMeta', 'aiReportWarn',
    'aiReportBody', 'aiReportCopy', 'aiReportDownload', 'aiReportPrint', 'aiReportClose'
  ];

  for (const id of ids) els[id] = document.getElementById(id);

  for (const type of TYPE_ORDER) {
    const title = type.charAt(0).toUpperCase() + type.slice(1);
    els.counts[type] = document.getElementById('count' + title);
    els.destBodies[type] = document.getElementById('dest' + title);
    els.destHeads[type] = document.getElementById('head' + title);
    els.destinations[type] = document.querySelector(`.destination[data-type="${type}"]`);
  }
}

function bindEvents() {
  els.toggleBtn.addEventListener('click', async () => {
    await postControl({ action: store.simulation.running ? 'pause' : 'resume' });
  });

  document.querySelectorAll('.speed__btn').forEach((btn) => {
    btn.addEventListener('click', () => {
      postControl({ action: 'speed', speed: Number(btn.dataset.speed) });
    });
  });

  els.burstBtn.addEventListener('click', async () => {
    await postControl({ action: 'burst' });
    showToast('Injecting 5 sample requests into the stream…', 'success');
  });

  els.resetBtn.addEventListener('click', async () => {
    clearFilters();
    closeDrawer();
    await postControl({ action: 'reset' });
  });

  els.searchInput.addEventListener('input', () => {
    window.clearTimeout(searchTimer);
    searchTimer = window.setTimeout(() => {
      store.search = els.searchInput.value.trim().toLowerCase();
      renderAll();
    }, 70);
  });

  els.reviewOnly.addEventListener('change', () => {
    store.reviewOnly = els.reviewOnly.checked;
    renderAll();
  });

  els.clearFilter.addEventListener('click', () => {
    store.categoryFilter = null;
    renderAll();
  });

  els.filterChip.addEventListener('click', () => {
    store.categoryFilter = null;
    renderAll();
  });

  els.sourceStream.addEventListener('click', handleEmailClick);
  els.sourceStream.addEventListener('keydown', handleEmailKeydown);
  els.requestList.addEventListener('click', handleEmailClick);
  els.requestList.addEventListener('keydown', handleEmailKeydown);
  els.flowCanvas.addEventListener('click', handleSubcatClick);

  els.closeDrawer.addEventListener('click', closeDrawer);
  els.backdrop.addEventListener('click', closeDrawer);
  document.addEventListener('keydown', (event) => {
    if (event.key === 'Escape') closeDrawer();
  });


  if (els.notifyBtn) {
    els.notifyBtn.addEventListener('click', () => {
      resetInbox({ severity: 'high' });
      showView('inbox');
    });
  }

  if (els.settingsBtn) {
    els.settingsBtn.addEventListener('click', () => {
      showView('rules');
      if (els.aiCard) els.aiCard.scrollIntoView({ behavior: 'smooth', block: 'start' });
    });
  }
}

function handleEmailClick(event) {
  const node = event.target.closest('[data-id]');
  if (!node) return;
  const email = store.emails.find((item) => item.id === node.dataset.id);
  if (email) openDrawer(email);
}

function handleEmailKeydown(event) {
  if (event.key !== 'Enter' && event.key !== ' ') return;
  const node = event.target.closest('[data-id]');
  if (!node) return;
  event.preventDefault();
  const email = store.emails.find((item) => item.id === node.dataset.id);
  if (email) openDrawer(email);
}

function handleSubcatClick(event) {
  const button = event.target.closest('.subcat');
  if (!button) return;
  const category = button.dataset.category;
  store.categoryFilter = store.categoryFilter === category ? null : category;
  renderAll();
}

// Loads the company list, then the selected company's inbox. Also used after the stream reconnects.
async function loadState() {
  try {
    await loadCompanies();
    if (!store.companyId) throw new Error('no companies');
    const id = store.companyId;
    const response = await fetch(companyUrl('/state', id), { cache: 'no-store' });
    if (!response.ok) throw new Error('state request failed');
    const snapshot = await response.json();
    if (id !== store.companyId) return;
    applySnapshot(snapshot);
    if (store.view === 'suggestions') loadAdvice();
  } catch (error) {
    setStreamState('offline', 'Server offline');
    setLastRouteText('Could not reach the server. Start it with cargo run, then reload.');
  }
}

function applySnapshot(snapshot) {
  if (!snapshot) return;
  // A reset or a slow response for a company that is no longer selected must not overwrite this inbox.
  if (snapshot.company && snapshot.company.id !== store.companyId) return;
  store.emails = Array.isArray(snapshot.emails) ? snapshot.emails : [];
  store.stats = snapshot.stats || null;
  store.simulation = snapshot.simulation || store.simulation;
  stateLoaded = true;

  renderAll();
  updateStats();
  updateSimUI();

  if (store.emails.length > 0) setLastRoute(store.emails[0], false);
}

function parseEvent(event) {
  try {
    return JSON.parse(event.data);
  } catch (error) {
    return null; // ignore malformed event
  }
}

function connectStream() {
  const source = new EventSource('/api/events');

  source.addEventListener('open', () => {
    store.connected = true;
    if (openedOnce || !stateLoaded) loadState();
    openedOnce = true;
    updateSimUI();
  });

  source.addEventListener('error', () => {
    store.connected = false;
    setStreamState('offline', 'Reconnecting…');
  });

  // The stream carries every company's events; each one names its company and this page shows one.
  source.addEventListener('email:new', (event) => {
    const payload = parseEvent(event);
    if (payload && payload.email && payload.companyId === store.companyId) handleIncoming(payload);
  });

  source.addEventListener('simulation', (event) => {
    const payload = parseEvent(event);
    if (!payload) return;
    const company = store.companies.find((item) => item.id === payload.companyId);
    if (company) company.running = payload.running;
    if (payload.companyId !== store.companyId) return;
    store.simulation = { running: payload.running, speed: payload.speed };
    updateSimUI();
  });

  source.addEventListener('reset', (event) => {
    const snapshot = parseEvent(event);
    if (!snapshot || !snapshot.company || snapshot.company.id !== store.companyId) return;
    applySnapshot(snapshot);
    closeDrawer();
    showToast(`${snapshot.company.name} reset — a fresh inbox has been seeded.`, 'success');
  });

  source.addEventListener('company:added', (event) => {
    const company = parseEvent(event);
    if (company) upsertCompany(company);
  });

  source.addEventListener('company:removed', (event) => {
    const payload = parseEvent(event);
    if (payload) applyCompanyRemoved(payload.id);
  });
}

function handleIncoming(payload) {
  const email = payload.email;
  store.stats = payload.stats || store.stats;
  store.lastEmailId = email.id;

  if (!store.emails.some((item) => item.id === email.id)) {
    store.emails.unshift(email);
    if (store.emails.length > 300) store.emails.length = 300;
  }

  updateStats();
  setLastRoute(email, true);
  renderAll();

  const newId = email.id;
  window.setTimeout(() => {
    if (store.lastEmailId === newId) store.lastEmailId = null;
  }, 1700);

  if (email.severity === 'high') {
    showToast(`High priority · ${email.categoryLabel} from ${email.from.name}`, 'alert');
  }
}

/* ---------- Stats ---------- */

function effectiveStats() {
  if (store.stats) return store.stats;
  return computeLocalStats();
}

function computeLocalStats() {
  const stats = {
    total: store.emails.length,
    complaints: 0,
    payments: 0,
    receipts: 0,
    other: 0,
    highSeverity: 0,
    refunds: 0,
    needsReview: 0,
    avgConfidence: 0,
    byType: { complaints: 0, payments: 0, receipts: 0, other: 0 }
  };
  let confidence = 0;

  for (const email of store.emails) {
    if (stats.byType[email.type] !== undefined) stats.byType[email.type] += 1;
    if (email.severity === 'high') stats.highSeverity += 1;
    if (email.refundStatus !== 'none' && email.refundStatus !== 'n/a') stats.refunds += 1;
    if (email.review) stats.needsReview += 1;
    confidence += Number(email.confidence) || 0;
  }

  stats.complaints = stats.byType.complaints;
  stats.payments = stats.byType.payments;
  stats.receipts = stats.byType.receipts;
  if (stats.total > 0) stats.avgConfidence = Math.round((confidence / stats.total) * 100);
  return stats;
}

function updateStats() {
  const stats = effectiveStats();

  setStatValue(els.statTotal, stats.total);
  setStatValue(els.statHigh, stats.highSeverity);
  setStatValue(els.statReview, stats.needsReview);
  setStatValue(els.statConfidence, `${stats.avgConfidence}%`);

  if (els.hubRate) {
    els.hubRate.textContent = stats.total
      ? aiIsActive() ? `AI on · ${stats.avgConfidence}%` : `${stats.avgConfidence}% match`
      : 'Rules ready';
  }

  if (els.notifyDot) {
    els.notifyDot.style.display = stats.highSeverity > 0 ? 'block' : 'none';
  }
}

function setStatValue(node, value) {
  if (!node) return;
  const next = String(value ?? 0);
  if (node.textContent === next) return;
  node.textContent = next;
  node.classList.remove('bump');
  void node.offsetWidth;
  node.classList.add('bump');
}

function setLastRoute(email, flash) {
  if (!email || !els.lastRoute) return;
  const sender = (email.from && email.from.name) || 'Unknown sender';
  els.lastRoute.innerHTML =
    '<span class="pulse pulse--sm"></span> ' +
    `${escapeHtml(email.typeLabel)} routed to ${escapeHtml(email.categoryLabel)} · ${escapeHtml(sender)}` +
    (email.classifiedBy && email.classifiedBy !== 'rules' ? ' · via Cloudflare AI' : '');

  if (flash) {
    els.lastRoute.classList.remove('bump');
    void els.lastRoute.offsetWidth;
    els.lastRoute.classList.add('bump');
  }
}

function setLastRouteText(text) {
  if (!els.lastRoute) return;
  els.lastRoute.textContent = text;
}

function updateSimUI() {
  const running = Boolean(store.simulation.running);
  els.toggleLabel.textContent = running ? 'Pause' : 'Resume';
  els.toggleBtn.classList.toggle('is-paused', !running);

  document.querySelectorAll('.speed__btn').forEach((btn) => {
    btn.classList.toggle('is-active', Number(btn.dataset.speed) === Number(store.simulation.speed));
  });

  if (store.connected) {
    setStreamState(running ? 'live' : 'paused', running ? 'Live' : 'Paused');
  }
}

function setStreamState(state, label) {
  if (!els.streamStatus) return;
  els.streamStatus.dataset.state = state;
  if (els.streamLabel) els.streamLabel.textContent = label;
}

async function postControl(payload) {
  const id = store.companyId;
  if (!id) return null;
  try {
    const response = await fetch(companyUrl('/control', id), {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(payload)
    });
    if (!response.ok) throw new Error('control request failed');
    const simulation = await response.json();
    if (id === store.companyId) {
      store.simulation = simulation;
      updateSimUI();
    }
    return simulation;
  } catch (error) {
    showToast('Could not reach the local server.', 'alert');
    return null;
  }
}

/* ---------- Rendering ---------- */

// Lists are rebuilt on every event; remember which control had focus so keyboard users keep their place.
function captureFocus() {
  const node = document.activeElement;
  if (!node || node === document.body || els.drawer.contains(node)) return null;
  const container = node.closest('#sourceStream, #requestList, #inboxList, #inboxLanes, .destination__rows');
  if (!container || !container.id) return null;

  let inner = null;
  if (node.dataset.id) inner = `[data-id="${CSS.escape(node.dataset.id)}"]`;
  else if (node.dataset.category) inner = `.subcat[data-category="${CSS.escape(node.dataset.category)}"]`;
  else if (node.dataset.lane) inner = `.chip[data-lane="${CSS.escape(node.dataset.lane)}"]`;
  return inner ? `#${container.id} ${inner}` : null;
}

function restoreFocus(selector) {
  if (!selector) return;
  const next = document.querySelector(selector);
  if (next && next !== document.activeElement) next.focus({ preventScroll: true });
}

function renderAll() {
  const focusSelector = captureFocus();
  if (store.view === 'inbox') {
    renderInbox();
  } else if (store.view === 'insights') {
    renderInsights();
  } else if (store.view === 'flow') {
    const visible = store.emails.filter(matchesFilters);
    renderSource(visible);
    renderDestinations(visible);
    renderRequests(visible);
    renderFilterChip();
    scheduleFlowDraw();
  }
  renderFooter();
  restoreFocus(focusSelector);
}

function matchesFilters(email) {
  if (store.reviewOnly && !email.review) return false;
  if (store.categoryFilter && email.categoryLabel !== store.categoryFilter) return false;
  if (!store.search) return true;
  return searchIndex(email).includes(store.search);
}

function searchIndex(email) {
  if (!email.__searchIndex) {
    email.__searchIndex = [
      email.from && email.from.name,
      email.from && email.from.email,
      email.subject,
      email.body,
      email.typeLabel,
      email.categoryLabel,
      email.groupLabel,
      email.aovLabel,
      email.ltvLabel,
      email.refundLabel,
      email.paymentMethod,
      email.context && email.context.amountText,
      ...(email.tags || [])
    ]
      .filter(Boolean)
      .join(' ')
      .toLowerCase();
  }
  return email.__searchIndex;
}

function renderSource(visible) {
  if (!els.sourceStream) return;
  const items = visible.slice(0, 9);
  els.sourceCount.textContent = String(visible.length);

  if (items.length === 0) {
    els.sourceStream.innerHTML = '<div class="source-empty">Waiting for matching requests…</div>';
    return;
  }

  els.sourceStream.innerHTML = items.map(sourceCardMarkup).join('');
}

function sourceCardMarkup(email) {
  const name = (email.from && email.from.name) || 'Unknown sender';
  const hue = hueFor(name);
  const initials = initialsFor(name);
  const isNew = email.id === store.lastEmailId ? ' is-new' : '';
  const time = relativeTime(email.receivedAt);

  return (
    `<button class="source-card${isNew}" type="button" data-id="${escapeHtml(email.id)}" data-type="${escapeHtml(email.type)}">` +
    `<span class="avatar" style="background:${avatarGradient(hue)}">${escapeHtml(initials)}</span>` +
    '<span class="source-card__body">' +
    `<strong>${escapeHtml(email.subject)}</strong>` +
    `<span>${escapeHtml(name)} · ${escapeHtml(email.categoryLabel)}${aiChip(email)}</span>` +
    '</span>' +
    '<span class="source-card__meta">' +
    `<time class="js-time" data-time="${escapeHtml(email.receivedAt)}">${escapeHtml(time)}</time>` +
    '<span class="source-card__dot"></span>' +
    '</span>' +
    '</button>'
  );
}

function renderDestinations(visible) {
  for (const type of TYPE_ORDER) {
    const items = visible.filter((email) => email.type === type);
    const counts = new Map();

    for (const email of items) {
      const label = email.categoryLabel || 'Other';
      counts.set(label, (counts.get(label) || 0) + 1);
    }

    const labels = getSubcategories(type, counts);
    const max = Math.max(1, ...labels.map((label) => counts.get(label) || 0));
    const total = items.length;

    if (els.counts[type]) els.counts[type].textContent = String(total);
    if (!els.destBodies[type]) continue;

    els.destBodies[type].innerHTML = labels
      .map((label) => {
        const count = counts.get(label) || 0;
        const width = count > 0 ? Math.max(6, Math.round((count / max) * 100)) : 0;
        const active = store.categoryFilter === label ? ' is-active' : '';
        const empty = count === 0 ? ' is-empty' : '';
        const isNew =
          store.lastEmailId &&
          items.some((email) => email.id === store.lastEmailId && email.categoryLabel === label)
            ? ' is-new'
            : '';

        return (
          `<button class="subcat${active}${empty}${isNew}" type="button" data-type="${escapeHtml(type)}" data-category="${escapeHtml(label)}" style="--w:${width}%">` +
          '<span class="subcat__dot"></span>' +
          `<span class="subcat__label">${escapeHtml(label)}</span>` +
          `<span class="subcat__count">${count}</span>` +
          '<span class="subcat__bar"><span></span></span>' +
          '</button>'
        );
      })
      .join('');
  }
}

function getSubcategories(type, counts) {
  const known = SUB_CATEGORIES[type] || [];
  const extra = Array.from(counts.keys())
    .filter((label) => !known.includes(label))
    .sort((a, b) => a.localeCompare(b));
  return [...known, ...extra];
}

function renderRequests(visible) {
  if (!els.requestList) return;
  const items = visible.slice(0, 14);

  if (visible.length === 0) {
    els.resultCount.textContent = 'No requests match this view';
    els.requestList.innerHTML =
      '<div class="request-empty">Nothing here yet. Clear the filters or wait for the next request.</div>';
    return;
  }

  els.resultCount.textContent =
    `${visible.length} request${visible.length === 1 ? '' : 's'} · showing latest ${items.length}`;
  els.requestList.innerHTML = items.map(requestRowMarkup).join('');
}

function requestRowMarkup(email) {
  const name = (email.from && email.from.name) || 'Unknown sender';
  const senderEmail = (email.from && email.from.email) || '';
  const hue = hueFor(name);
  const initials = initialsFor(name);
  const amount = (email.context && email.context.amountText) || '—';
  const isNew = email.id === store.lastEmailId ? ' is-new' : '';
  const time = relativeTime(email.receivedAt);
  const confidence = email.review ? 'Review' : `${email.confidencePct}%`;

  return (
    `<button class="request-row${isNew}" type="button" data-id="${escapeHtml(email.id)}" data-type="${escapeHtml(email.type)}">` +
    '<span class="request-row__sender">' +
    `<span class="avatar" style="background:${avatarGradient(hue)}">${escapeHtml(initials)}</span>` +
    `<span><strong>${escapeHtml(name)}</strong><small>${escapeHtml(senderEmail)}</small></span>` +
    '</span>' +
    '<span class="request-row__main">' +
    `<strong>${escapeHtml(email.subject)}</strong>` +
    `<span>${escapeHtml(email.summary || '')}</span>` +
    '</span>' +
    '<span class="request-row__route">' +
    `<span class="request-row__pills"><span class="type-pill type-pill--${escapeHtml(email.type)}">${escapeHtml(email.typeLabel)}</span>${aiChip(email)}</span>` +
    `<span class="route-label">${escapeHtml(email.categoryLabel)}</span>` +
    '</span>' +
    `<span class="request-row__value">${escapeHtml(amount)}</span>` +
    `<span class="request-row__time js-time" data-time="${escapeHtml(email.receivedAt)}">${escapeHtml(time)}</span>` +
    '<span class="request-row__conf">' +
    `<span class="conf-pill${email.review ? ' is-review' : ''}">${escapeHtml(confidence)}</span>` +
    '</span>' +
    '</button>'
  );
}

function renderFilterChip() {
  if (!els.filterChip) return;
  if (store.categoryFilter) {
    els.filterChip.hidden = false;
    els.filterLabel.textContent = store.categoryFilter;
  } else {
    els.filterChip.hidden = true;
  }
}

/* ---------- Flow lines ---------- */

function scheduleFlowDraw() {
  if (flowRaf) window.cancelAnimationFrame(flowRaf);
  flowRaf = window.requestAnimationFrame(drawFlowLines);
}

function drawFlowLines() {
  flowRaf = null;
  if (!els.flowCanvas || !els.flowLines || !els.flowLayer) return;

  const canvas = els.flowCanvas;
  const svg = els.flowLines;
  if (window.getComputedStyle(svg).display === 'none') {
    els.flowLayer.innerHTML = '';
    return;
  }

  const canvasRect = canvas.getBoundingClientRect();
  if (canvasRect.width < 20 || canvasRect.height < 20) return;

  const width = canvasRect.width;
  const height = canvasRect.height;
  svg.setAttribute('viewBox', `0 0 ${width} ${height}`);

  const relative = (node) => {
    const rect = node.getBoundingClientRect();
    return {
      left: rect.left - canvasRect.left,
      right: rect.right - canvasRect.left,
      top: rect.top - canvasRect.top,
      bottom: rect.bottom - canvasRect.top,
      width: rect.width,
      height: rect.height,
      cx: rect.left - canvasRect.left + rect.width / 2,
      cy: rect.top - canvasRect.top + rect.height / 2
    };
  };

  if (!els.flowSource || !els.flowHub) return;

  const source = relative(els.flowSource);
  const hub = relative(els.flowHub);
  const parts = [];

  let destinationTop = Infinity;
  for (const type of TYPE_ORDER) {
    if (els.destHeads[type]) {
      destinationTop = Math.min(destinationTop, relative(els.destHeads[type]).top);
    }
  }

  const sx = source.right - 2;
  const sy = source.cy;
  const hx = hub.left + 4;
  const riserX = source.right + 18;
  const mainRail = Math.min(hub.cy + 24, destinationTop - 18);
  const railY = Math.min(hub.cy + 24, destinationTop - 18);

  parts.push(
    `<path class="flow-path flow-path--main" d="M ${sx} ${sy} C ${sx + 18} ${sy}, ${riserX} ${sy - 30}, ${riserX} ${sy - 60} L ${riserX} ${mainRail} L ${hx} ${mainRail}" />`
  );

  const hubBottomX = hub.cx;
  const hubBottomY = hub.bottom;

  for (const type of TYPE_ORDER) {
    const destination = els.destinations[type];
    const head = els.destHeads[type];
    const body = els.destBodies[type];
    if (!destination || !head || !body) continue;

    const dest = relative(destination);
    const headRect = relative(head);
    const rows = Array.from(body.querySelectorAll('.subcat'));
    if (rows.length === 0) continue;

    const trunkX = dest.left - 13;
    const headerY = headRect.cy;
    const lastRow = relative(rows[rows.length - 1]);
    const lastY = lastRow.cy;

    parts.push(
      `<path class="flow-path flow-path--${type}" d="M ${hubBottomX} ${hubBottomY} C ${hubBottomX} ${railY}, ${trunkX} ${railY}, ${trunkX} ${railY + 4} L ${trunkX} ${lastY}" />`
    );

    for (const row of rows) {
      const rowRect = relative(row);
      const empty = row.classList.contains('is-empty');
      const rowX = rowRect.left;
      const rowY = rowRect.cy;

      parts.push(
        `<path class="flow-branch flow-branch--${type}${empty ? ' is-empty' : ''}" d="M ${trunkX} ${rowY} C ${trunkX + 7} ${rowY}, ${rowX - 7} ${rowY}, ${rowX} ${rowY}" />`
      );
      parts.push(
        `<circle class="flow-node flow-node--${type}${empty ? ' is-empty' : ''}" cx="${rowX}" cy="${rowY}" r="2" />`
      );
    }

    if (headerY < railY) {
      parts.push(
        `<path class="flow-branch flow-branch--${type}" d="M ${trunkX} ${headerY} L ${trunkX} ${railY}" />`
      );
    }
  }

  els.flowLayer.innerHTML = parts.join('');
}

/* ---------- Drawer ---------- */

function openDrawer(email) {
  store.selectedId = email.id;

  els.drawerType.textContent = email.typeLabel;
  els.drawerType.className = 'drawer__type';
  els.drawerType.dataset.type = email.type;

  els.drawerSubject.textContent = email.subject;

  const name = (email.from && email.from.name) || 'Unknown sender';
  const hue = hueFor(name);
  els.drawerAvatar.textContent = initialsFor(name);
  els.drawerAvatar.style.background = avatarGradient(hue);
  els.drawerName.textContent = name;
  els.drawerEmail.textContent = (email.from && email.from.email) || '';

  const received = new Date(email.receivedAt);
  els.drawerTime.textContent = Number.isNaN(received.getTime()) ? '' : received.toLocaleString();

  els.drawerConfidence.textContent = `${email.confidencePct}%`;
  els.drawerBar.style.width = `${email.confidencePct}%`;
  els.drawerBar.classList.toggle('is-review', Boolean(email.review));

  els.drawerBody.textContent = email.body || '';

  renderDrawerSource(email);
  renderDrawerGrid(email);

  drawerReturnId = email.id;
  els.drawer.classList.add('is-open');
  els.backdrop.classList.add('is-open');
  els.drawer.setAttribute('aria-hidden', 'false');
  document.body.style.overflow = 'hidden';
  els.closeDrawer.focus({ preventScroll: true });
}

function closeDrawer() {
  const wasOpen = els.drawer.classList.contains('is-open');
  store.selectedId = null;
  els.drawer.classList.remove('is-open');
  els.backdrop.classList.remove('is-open');
  els.drawer.setAttribute('aria-hidden', 'true');
  document.body.style.overflow = '';
  if (wasOpen) restoreFocusAfterDrawer();
}

function renderDrawerGrid(email) {
  const context = email.context || {};
  const customer = context.customer || {};
  const items = [
    ['Category', email.categoryLabel],
    ['Routing group', email.groupLabel],
    ['AOV bucket', email.aovLabel],
    ['Order value', context.amountText || '—'],
    ['Customer LTV', `${email.ltvLabel} · ${formatINR(customer.ltv || 0)}`],
    ['Refund', email.refundLabel],
    ['Payment status', titleCase(email.paymentStatus)],
    ['Payment method', email.paymentMethod || '—'],
    ['Severity', titleCase(email.severity)],
    ['Sentiment', titleCase(email.sentiment)],
    ['Order ID', context.orderId || '—'],
    ['Transaction ID', context.txnId || '—']
  ];

  els.drawerGrid.innerHTML = '';
  for (const [label, value] of items) {
    const item = document.createElement('div');
    item.className = 'drawer__item';

    const labelNode = document.createElement('span');
    labelNode.textContent = label;

    const valueNode = document.createElement('strong');
    valueNode.textContent = value || '—';

    item.append(labelNode, valueNode);
    els.drawerGrid.appendChild(item);
  }
}

/* ---------- Helpers ---------- */

function clearFilters() {
  store.search = '';
  store.reviewOnly = false;
  store.categoryFilter = null;
  if (els.searchInput) els.searchInput.value = '';
  if (els.reviewOnly) els.reviewOnly.checked = false;
}

function relativeTime(iso) {
  const time = new Date(iso).getTime();
  if (Number.isNaN(time)) return '';
  const diff = Math.max(0, Date.now() - time);

  if (diff < 45000) return 'just now';
  if (diff < 60000) return `${Math.floor(diff / 1000)}s ago`;
  if (diff < 3600000) return `${Math.floor(diff / 60000)}m ago`;
  if (diff < 86400000) return `${Math.floor(diff / 3600000)}h ago`;
  return `${Math.floor(diff / 86400000)}d ago`;
}

function updateRelativeTimes() {
  document.querySelectorAll('.js-time[data-time]').forEach((node) => {
    node.textContent = relativeTime(node.dataset.time);
  });
}

function hueFor(name) {
  let hue = 0;
  for (let i = 0; i < name.length; i += 1) {
    hue = (hue * 31 + name.charCodeAt(i)) % 360;
  }
  return hue;
}

function avatarGradient(hue) {
  return `linear-gradient(135deg, hsl(${hue} 85% 82%), hsl(${(hue + 32) % 360} 78% 70%))`;
}

function initialsFor(name) {
  return (
    name
      .split(/\s+/)
      .filter(Boolean)
      .slice(0, 2)
      .map((part) => part.charAt(0))
      .join('')
      .toUpperCase() || '?'
  );
}

const INR = new Intl.NumberFormat('en-IN');

function formatINR(amount) {
  return `₹${INR.format(Number(amount) || 0)}`;
}

function titleCase(value) {
  if (!value) return '—';
  if (value === 'n/a') return 'Not applicable';
  return String(value)
    .replace(/_/g, ' ')
    .replace(/\b\w/g, (character) => character.toUpperCase());
}

const ESCAPES = {
  '&': '&amp;',
  '<': '&lt;',
  '>': '&gt;',
  '"': '&quot;',
  "'": '&#39;'
};

function escapeHtml(value) {
  return String(value ?? '').replace(/[&<>"']/g, (character) => ESCAPES[character]);
}

function showToast(text, kind) {
  els.toast.textContent = text;
  els.toast.dataset.kind = kind || 'info';
  els.toast.classList.add('is-visible');
  window.clearTimeout(toastTimer);
  toastTimer = window.setTimeout(() => {
    els.toast.classList.remove('is-visible');
  }, 3600);
}

/* ---------- Views: Live flow / Inbox / Rules & AI / Insights ---------- */

const VIEWS = ['flow', 'inbox', 'rules', 'insights', 'suggestions'];
const INBOX_PAGE = 50;
const LANE_ORDER = ['complaints', 'payments', 'receipts', 'other'];
const SEVERITY_COLORS = { high: '#ff6c4c', medium: '#f0a73a', low: '#34d399' };
const SENTIMENT_COLORS = { negative: '#ff6c4c', neutral: '#b5b4a2', positive: '#34d399' };

let aiPollTimer = null;
let aiDirty = false;
let drawerReturnId = null;

function initViews() {
  document.querySelectorAll('.topnav__item').forEach((item) => {
    item.addEventListener('click', () => showView(item.dataset.view));
  });
  window.addEventListener('hashchange', () => showView(viewFromHash(), { fromHash: true }));

  bindInboxControls();
  bindAiForm();
  els.drawer.addEventListener('keydown', trapDrawerFocus);
  if (els.lastRoute) els.lastRoute.setAttribute('aria-live', 'polite');

  els.searchInput.addEventListener('input', () => {
    if (store.view !== 'flow' && store.view !== 'inbox') showView('inbox');
  });

  showView(viewFromHash(), { fromHash: true });
  refreshAi();
}

function viewFromHash() {
  const name = window.location.hash.replace('#', '').split('/')[0];
  return VIEWS.includes(name) ? name : 'flow';
}

function showView(view, options = {}) {
  if (!VIEWS.includes(view)) view = 'flow';

  // Keep the address bar in sync; the hashchange handler re-enters here.
  if (!options.fromHash && viewFromHash() !== view) {
    window.location.hash = view;
    return;
  }

  store.view = view;
  closeDrawer();

  document.querySelectorAll('.view').forEach((node) => {
    node.hidden = node.dataset.view !== view;
  });
  document.querySelectorAll('.topnav__item').forEach((item) => {
    const active = item.dataset.view === view;
    item.classList.toggle('is-active', active);
    if (active) item.setAttribute('aria-current', 'page');
    else item.removeAttribute('aria-current');
  });

  window.clearInterval(aiPollTimer);
  aiPollTimer = null;
  if (view === 'rules' || view === 'insights') {
    refreshAi();
    aiPollTimer = window.setInterval(refreshAi, 8000);
  }
  window.clearInterval(advicePollTimer);
  advicePollTimer = null;
  if (view === 'suggestions') {
    if (store.advice) renderSuggestions();
    loadAdvice();
    advicePollTimer = window.setInterval(loadAdvice, 8000);
  }
  if (view === 'rules') {
    setAiMessage('', 'info');
    loadRules();
  }

  renderAll();
  window.scrollTo({ top: 0 });
}

function aiIsActive() {
  return Boolean(store.ai && store.ai.configured && store.ai.mode !== 'off');
}

function renderFooter() {
  if (!els.footerEngine) return;
  const ai = store.ai;
  let text = 'Rule-based classifier';
  if (ai && ai.configured && ai.mode !== 'off') {
    text = `Rules + Cloudflare ${ai.modelLabel} · ${ai.mode === 'always' ? 'every email' : 'when unsure'}`;
  } else if (ai && ai.configured) {
    text = 'Rule-based classifier · Cloudflare AI connected but off';
  } else if (ai) {
    text = 'Rule-based classifier · Cloudflare AI not connected';
  }
  els.footerEngine.textContent = text;
}

function aiChip(email) {
  const by = email.classifiedBy;
  if (!by || by === 'rules') return '';
  const label = by === 'ai' ? 'AI' : 'Rules + AI';
  const title = email.aiNote || 'Classified with Cloudflare Workers AI';
  return ` <span class="ai-chip ai-chip--${by === 'ai' ? 'ai' : 'both'}" title="${escapeHtml(title)}">${label}</span>`;
}

/* ---------- Inbox view ---------- */

function resetInbox(overrides = {}) {
  Object.assign(store.inbox, { lane: 'all', severity: 'any', source: 'any', review: false, limit: INBOX_PAGE }, overrides);
}

function bindInboxControls() {
  els.inboxLanes.addEventListener('click', (event) => {
    const chip = event.target.closest('[data-lane]');
    if (!chip) return;
    store.inbox.lane = chip.dataset.lane;
    store.inbox.limit = INBOX_PAGE;
    renderInbox();
  });
  els.inboxSeverity.addEventListener('change', () => {
    store.inbox.severity = els.inboxSeverity.value;
    store.inbox.limit = INBOX_PAGE;
    renderInbox();
  });
  els.inboxSource.addEventListener('change', () => {
    store.inbox.source = els.inboxSource.value;
    store.inbox.limit = INBOX_PAGE;
    renderInbox();
  });
  els.inboxReview.addEventListener('change', () => {
    store.inbox.review = els.inboxReview.checked;
    store.inbox.limit = INBOX_PAGE;
    renderInbox();
  });
  els.inboxClear.addEventListener('click', () => {
    resetInbox();
    store.search = '';
    els.searchInput.value = '';
    renderInbox();
  });
  els.inboxMore.addEventListener('click', () => {
    store.inbox.limit += INBOX_PAGE;
    renderInbox();
  });
  els.inboxList.addEventListener('click', handleEmailClick);
  els.inboxList.addEventListener('keydown', handleEmailKeydown);
}

function inboxMatches(email, ignoreLane) {
  const f = store.inbox;
  if (!ignoreLane && f.lane !== 'all' && email.type !== f.lane) return false;
  if (f.severity !== 'any' && email.severity !== f.severity) return false;
  const by = email.classifiedBy || 'rules';
  if (f.source === 'rules' && by !== 'rules') return false;
  if (f.source === 'ai' && by === 'rules') return false;
  if (f.review && !email.review) return false;
  if (store.search && !searchIndex(email).includes(store.search)) return false;
  return true;
}

function renderInbox() {
  const f = store.inbox;
  const filtered = store.emails.filter((email) => inboxMatches(email, false));
  const shown = filtered.slice(0, f.limit);

  els.inboxSeverity.value = f.severity;
  els.inboxSource.value = f.source;
  els.inboxReview.checked = f.review;

  const laneCounts = { all: 0 };
  for (const email of store.emails) {
    if (!inboxMatches(email, true)) continue;
    laneCounts.all += 1;
    laneCounts[email.type] = (laneCounts[email.type] || 0) + 1;
  }
  els.inboxLanes.innerHTML = ['all', ...LANE_ORDER]
    .map((lane) => {
      const label = lane === 'all' ? 'All' : TYPE_META[lane].label;
      const active = f.lane === lane;
      const dot = lane === 'all' ? '' : `<i class="dot dot--${lane}"></i>`;
      return (
        `<button class="chip${active ? ' is-active' : ''}" type="button" data-lane="${lane}" aria-pressed="${active}">` +
        `${dot}${label}<span>${laneCounts[lane] || 0}</span></button>`
      );
    })
    .join('');

  els.inboxSummary.textContent =
    `${filtered.length} of ${store.emails.length} requests` +
    (filtered.length > shown.length ? ` · showing the latest ${shown.length}` : '');

  els.inboxList.innerHTML = shown.length
    ? shown.map(requestRowMarkup).join('')
    : '<div class="request-empty">No requests match these filters. Clear them or wait for the next email.</div>';

  const remaining = filtered.length - shown.length;
  els.inboxMore.hidden = remaining <= 0;
  if (remaining > 0) els.inboxMore.textContent = `Show ${Math.min(INBOX_PAGE, remaining)} more`;
}

/* ---------- Rules view ---------- */

async function loadRules() {
  if (store.rules) {
    renderRules();
    return;
  }
  try {
    const response = await fetch('/api/rules', { cache: 'no-store' });
    if (!response.ok) throw new Error('rules request failed');
    store.rules = await response.json();
    renderRules();
  } catch (error) {
    els.rulesGrid.innerHTML = '<div class="request-empty">Could not load the rules from the server.</div>';
  }
}

function renderRules() {
  const rules = store.rules;
  if (!rules) return;

  els.rulesSummary.textContent =
    `A lane needs at least ${rules.minEvidence} points of keyword evidence, otherwise the email goes to Other. ` +
    `Below ${Math.round(rules.reviewThreshold * 100)}% confidence it is flagged for review. ` +
    'Inside a lane the first matching category wins, top to bottom.';

  els.rulesGrid.innerHTML = rules.lanes
    .map((lane) => {
      const items = lane.categories
        .map(
          (category, index) =>
            '<li>' +
            `<span class="rule-list__n">${index + 1}</span>` +
            '<div class="rule-list__main">' +
            `<strong>${escapeHtml(category.label)}</strong>` +
            `<p>${escapeHtml(category.hint)}</p>` +
            (category.pattern
              ? `<details><summary>Pattern</summary><code>${escapeHtml(category.pattern)}</code></details>`
              : '') +
            '</div>' +
            '</li>'
        )
        .join('');
      return (
        `<article class="rule-lane" data-type="${escapeHtml(lane.type)}">` +
        `<header><i class="dot dot--${escapeHtml(lane.type)}"></i><h3>${escapeHtml(lane.label)}</h3>` +
        `<span class="count-pill">${lane.categories.length}</span></header>` +
        `<ol class="rule-list">${items}</ol>` +
        '</article>'
      );
    })
    .join('');
}

/* ---------- Cloudflare Workers AI settings ---------- */

function bindAiForm() {
  els.aiForm.addEventListener('input', (event) => {
    aiDirty = true;
    if (event.target === els.aiMinConf) {
      els.aiMinConfOut.textContent = `${Math.round(Number(els.aiMinConf.value) * 100)}%`;
    }
    if (event.target === els.aiModel) updateAiModelNote();
    if (event.target === els.aiReportModel) updateReportModelNote();
  });
  els.aiForm.addEventListener('submit', (event) => {
    event.preventDefault();
    saveAi();
  });
  els.aiTest.addEventListener('click', testAi);
  els.aiClearToken.addEventListener('click', clearAiToken);
}

async function postJson(url, payload) {
  const response = await fetch(url, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(payload || {})
  });
  let data = null;
  try {
    data = await response.json();
  } catch (error) {
    data = null;
  }
  if (!response.ok) {
    throw new Error((data && data.error) || `The server answered ${response.status}. Rebuild and restart it with the latest code.`);
  }
  return data;
}

async function refreshAi() {
  try {
    const response = await fetch('/api/ai', { cache: 'no-store' });
    if (!response.ok) throw new Error('ai status failed');
    store.ai = await response.json();
  } catch (error) {
    store.ai = null;
  }
  renderAi();
  renderFooter();
  updateStats();
  if (store.view === 'insights') renderInsights();
}

function setAiMessage(text, kind) {
  els.aiMessage.textContent = text || '';
  els.aiMessage.dataset.kind = kind || 'info';
}

function selectedAiMode() {
  const checked = els.aiForm.querySelector('input[name="mode"]:checked');
  return checked ? checked.value : 'fallback';
}

async function saveAi(options = {}) {
  const body = {
    model: els.aiModel.value,
    reportModel: els.aiReportModel.value,
    mode: selectedAiMode(),
    minConfidence: Number(els.aiMinConf.value),
    dailyBudget: Number(els.aiBudget.value)
  };
  const account = els.aiAccount.value.trim();
  const token = els.aiToken.value.trim();
  if (account) body.accountId = account;
  if (token) body.apiToken = token;

  els.aiSave.disabled = true;
  try {
    store.ai = await postJson('/api/ai/config', body);
    els.aiToken.value = '';
    els.aiAccount.value = '';
    aiDirty = false;
    if (!options.quiet) setAiMessage('Saved. New emails will use these settings.', 'success');
    renderAi();
    renderFooter();
    updateStats();
    return true;
  } catch (error) {
    setAiMessage(error.message, 'error');
    return false;
  } finally {
    els.aiSave.disabled = false;
  }
}

async function clearAiToken() {
  try {
    store.ai = await postJson('/api/ai/config', { clearToken: true });
    aiDirty = false;
    els.aiToken.value = '';
    setAiMessage('Token removed. The AI is disconnected.', 'success');
    renderAi();
    renderFooter();
    updateStats();
  } catch (error) {
    setAiMessage(error.message, 'error');
  }
}

async function testAi() {
  els.aiTest.disabled = true;
  setAiMessage('Testing the connection…', 'info');
  try {
    if (aiDirty && !(await saveAi({ quiet: true }))) return;
    const result = await postJson('/api/ai/test');
    if (result.ok) {
      const sample = result.sample || {};
      setAiMessage(
        `Connected in ${result.latencyMs} ms. Sample email routed to ${sample.lane} › ${sample.category} (${Math.round((sample.probability || 0) * 100)}%).`,
        'success'
      );
    } else {
      setAiMessage(result.error || 'The test failed.', 'error');
    }
  } catch (error) {
    setAiMessage(error.message, 'error');
  } finally {
    els.aiTest.disabled = false;
    refreshAi();
  }
}

function aiNeuronsPerEmail(model) {
  // Planning figures. Decision models: about 1,250 input tokens per email, measured on the live Clef Flash API
  // (the prompt carries every category description). Chat models: roughly 800 input and 50 output tokens.
  const input = model.kind === 'decision' ? 1250 : 800;
  const output = model.kind === 'decision' ? 0 : 50;
  return (input * (model.neuronsPerMInput || 0) + output * (model.neuronsPerMOutput || 0)) / 1e6;
}

function updateAiModelNote() {
  const ai = store.ai;
  if (!ai) return;
  const model = (ai.catalog || []).find((item) => item.id === els.aiModel.value);
  els.aiModelNote.textContent = model
    ? `${model.note || ''} · about ${aiNeuronsPerEmail(model).toFixed(1)} Neurons per email · ${model.kind === 'decision' ? 'decision model with real probabilities' : 'chat model'}`
    : 'Custom model id';
}

function aiNeuronsPerReport(model) {
  // Planning figure from live calls: about 1,700 input tokens (the report's figures) and 450 output tokens (a short briefing).
  return (1700 * (model.neuronsPerMInput || 0) + 450 * (model.neuronsPerMOutput || 0)) / 1e6;
}

function updateReportModelNote() {
  const ai = store.ai;
  if (!ai) return;
  const model = (ai.catalog || []).find((item) => item.id === els.aiReportModel.value);
  els.aiReportModelNote.textContent = model
    ? `${model.note || ''} · about ${Math.round(aiNeuronsPerReport(model))} Neurons per briefing`
    : 'Custom model id';
}

function fillAiForm(ai) {
  const catalog = ai.catalog || [];
  const options = catalog.map(
    (item) => `<option value="${escapeHtml(item.id)}">${escapeHtml(item.label)}</option>`
  );
  if (!catalog.some((item) => item.id === ai.model)) {
    options.push(`<option value="${escapeHtml(ai.model)}">${escapeHtml(ai.model)}</option>`);
  }
  els.aiModel.innerHTML = options.join('');
  els.aiModel.value = ai.model;
  updateAiModelNote();

  const writers = catalog.filter((item) => item.kind === 'chat');
  const writerOptions = writers.map((item) => `<option value="${escapeHtml(item.id)}">${escapeHtml(item.label)}</option>`);
  if (!writers.some((item) => item.id === ai.reportModel)) {
    writerOptions.push(`<option value="${escapeHtml(ai.reportModel)}">${escapeHtml(ai.reportModelLabel)}</option>`);
  }
  els.aiReportModel.innerHTML = writerOptions.join('');
  els.aiReportModel.value = ai.reportModel;
  updateReportModelNote();

  els.aiAccount.placeholder = ai.accountId ? `${ai.accountId} (saved)` : '32-character account id';
  els.aiToken.placeholder = ai.tokenSet ? '•••••••• (saved)' : 'Workers AI token';
  els.aiTokenHint.textContent = ai.tokenSet ? '· saved, leave empty to keep' : '';

  const radio = els.aiForm.querySelector(`input[name="mode"][value="${ai.mode}"]`);
  if (radio) radio.checked = true;

  els.aiMinConf.value = String(ai.minConfidence);
  els.aiMinConfOut.textContent = `${Math.round(ai.minConfidence * 100)}%`;
  els.aiBudget.value = String((ai.usage && ai.usage.dailyBudget) || 9000);
}

function formatNeurons(value) {
  const number = Number(value) || 0;
  return number >= 100 ? Math.round(number).toLocaleString() : number.toFixed(1);
}

function renderAi() {
  const ai = store.ai;
  if (!els.aiPill) return;

  if (!ai) {
    els.aiPill.dataset.state = 'error';
    els.aiPill.textContent = 'Unavailable';
    els.aiUsage.innerHTML =
      '<p class="ai-muted">The server did not answer <code>/api/ai</code>. Rebuild and restart it with the latest code.</p>';
    return;
  }

  const usage = ai.usage || {};
  let state = 'off';
  let label = 'Not connected';
  if (ai.configured && ai.mode === 'off') {
    state = 'idle';
    label = 'Connected · AI off';
  } else if (ai.configured) {
    state = 'on';
    label = `Active · ${ai.modelLabel}`;
    if (usage.lastError && !usage.lastOkAt) {
      state = 'error';
      label = 'Check settings';
    }
  }
  els.aiPill.dataset.state = state;
  els.aiPill.textContent = label;

  if (!aiDirty) fillAiForm(ai);

  const budget = usage.dailyBudget || 0;
  const used = usage.neuronsToday || 0;
  const pct = budget ? Math.min(100, (used / budget) * 100) : 0;
  const level = pct >= 100 ? 'full' : pct >= 75 ? 'warn' : 'ok';
  const resets = usage.resetsAt
    ? new Date(usage.resetsAt).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' })
    : '';
  const skipped = (usage.skippedBudget || 0) + (usage.skippedRateLimit || 0);
  const cell = (name, value) => `<div><dt>${name}</dt><dd>${Number(value || 0).toLocaleString()}</dd></div>`;

  els.aiUsage.innerHTML =
    '<h3>Today’s usage</h3>' +
    `<div class="meter" data-level="${level}" role="img" aria-label="${Math.round(pct)}% of the daily Neuron budget used"><span style="width:${pct.toFixed(1)}%"></span></div>` +
    `<p class="meter-label"><strong>${formatNeurons(used)}</strong> of ${Number(budget).toLocaleString()} Neurons` +
    (resets ? ` <small>resets at ${escapeHtml(resets)}</small>` : '') +
    '</p>' +
    '<dl class="stat-grid">' +
    cell('AI calls', usage.calls) +
    cell('Succeeded', usage.ok) +
    cell('Errors', usage.errors) +
    cell('Confirmed rules', usage.confirmed) +
    cell('Changed the result', usage.overridden) +
    cell('Unsure, rules kept', usage.lowConfidence) +
    cell('Skipped (limits)', skipped) +
    `<div><dt>Tokens in / out</dt><dd>${Number(usage.inputTokens || 0).toLocaleString()} / ${Number(usage.outputTokens || 0).toLocaleString()}</dd></div>` +
    '</dl>' +
    (usage.lastLatencyMs != null ? `<p class="ai-muted">Last response ${usage.lastLatencyMs} ms</p>` : '') +
    (usage.lastError ? `<p class="ai-error">Last error: ${escapeHtml(usage.lastError)}</p>` : '');
}

/* ---------- Insights view ---------- */

function barRows(rows, max) {
  const top = Math.max(1, max != null ? max : Math.max(0, ...rows.map((row) => row[1])));
  return rows
    .map(([label, value, color]) => {
      const pct = Math.round((value / top) * 100);
      const width = value > 0 ? Math.max(3, pct) : 0;
      return (
        '<div class="bar-row">' +
        `<span class="bar-row__label">${escapeHtml(label)}</span>` +
        `<span class="bar-row__track"><span style="width:${width}%;background:${color}"></span></span>` +
        `<span class="bar-row__value">${value}</span>` +
        '</div>'
      );
    })
    .join('');
}

function insightCard(title, subtitle, body, wide) {
  return (
    `<article class="insight-card${wide ? ' insight-card--wide' : ''}">` +
    `<header><h3>${escapeHtml(title)}</h3>${subtitle ? `<p>${escapeHtml(subtitle)}</p>` : ''}</header>` +
    `${body}</article>`
  );
}

function renderInsights() {
  const emails = store.emails;
  const total = emails.length;
  const count = (predicate) => emails.reduce((n, email) => n + (predicate(email) ? 1 : 0), 0);
  const by = (email) => email.classifiedBy || 'rules';
  const aiTouched = count((email) => by(email) !== 'rules');
  const confirmed = count((email) => by(email) === 'rules+ai');
  const changed = count((email) => by(email) === 'ai');
  const review = count((email) => email.review);
  const high = count((email) => email.severity === 'high');
  const avgConfidence = total
    ? Math.round((emails.reduce((sum, email) => sum + (Number(email.confidence) || 0), 0) / total) * 100)
    : 0;

  const company = currentCompany();
  els.insightsSummary.textContent = total
    ? `Computed from the latest ${total} requests${company ? ` for ${company.name}` : ''}. Updates live.`
    : 'Waiting for the first requests…';

  const tiles = [
    ['Processed', total, 'in the buffer'],
    ['Routed by rules', total - aiTouched, `${total ? Math.round(((total - aiTouched) / total) * 100) : 0}% of requests`],
    ['Cloudflare AI involved', aiTouched, `${confirmed} confirmed · ${changed} changed`],
    ['Needs review', review, 'confidence below the threshold'],
    ['High priority', high, 'urgent or escalating'],
    ['Average confidence', `${avgConfidence}%`, 'across all requests']
  ];
  els.insightTiles.innerHTML = tilesMarkup(tiles);

  // Lane mix
  const laneCounts = LANE_ORDER.map((lane) => [TYPE_META[lane].label, count((email) => email.type === lane), TYPE_META[lane].color]);
  const stack = laneCounts
    .filter((row) => row[1] > 0)
    .map(([label, value, color]) => `<span style="flex:${value};background:${color}" title="${escapeHtml(label)}: ${value}"></span>`)
    .join('');
  const laneCard = insightCard(
    'Lane mix',
    'Where requests were routed',
    `<div class="stack" role="img" aria-label="Lane mix">${stack || '<span style="flex:1;background:#e4e3d6"></span>'}</div>` +
      '<ul class="legend">' +
      laneCounts
        .map(
          ([label, value, color]) =>
            `<li><i class="dot" style="background:${color}"></i>${escapeHtml(label)}<strong>${value}</strong><small>${total ? Math.round((value / total) * 100) : 0}%</small></li>`
        )
        .join('') +
      '</ul>'
  );

  const priorityCard = insightCard(
    'Priority',
    'Urgency of each request',
    barRows(
      ['high', 'medium', 'low'].map((key) => [titleCase(key), count((email) => email.severity === key), SEVERITY_COLORS[key]])
    )
  );

  const sentimentCard = insightCard(
    'Sentiment',
    'Tone of the message',
    barRows(
      ['negative', 'neutral', 'positive'].map((key) => [titleCase(key), count((email) => email.sentiment === key), SENTIMENT_COLORS[key]])
    )
  );

  // Top categories
  const categories = new Map();
  for (const email of emails) {
    const key = `${email.type}|${email.categoryLabel}`;
    categories.set(key, (categories.get(key) || 0) + 1);
  }
  const topCategories = Array.from(categories.entries())
    .sort((a, b) => b[1] - a[1])
    .slice(0, 8)
    .map(([key, value]) => {
      const [type, label] = key.split('|');
      return [label, value, (TYPE_META[type] || TYPE_META.other).color];
    });
  const categoryCard = insightCard('Top routes', 'Most common sub-categories', barRows(topCategories) || '');

  // Order value
  const aov = new Map();
  for (const email of emails) {
    if (!email.aovBucket) continue;
    const entry = aov.get(email.aovBucket) || [email.aovLabel, 0];
    entry[1] += 1;
    aov.set(email.aovBucket, entry);
  }
  const aovRows = Array.from(aov.entries())
    .sort((a, b) => a[0].localeCompare(b[0]))
    .map(([, [label, value]]) => [label, value, '#8b6cf6']);
  const aovCard = insightCard('Order value', 'Amount on the order', barRows(aovRows));

  // Confidence histogram
  const bands = [
    ['Below 60%', (c) => c < 0.6],
    ['60–69%', (c) => c >= 0.6 && c < 0.7],
    ['70–79%', (c) => c >= 0.7 && c < 0.8],
    ['80–89%', (c) => c >= 0.8 && c < 0.9],
    ['90% and up', (c) => c >= 0.9]
  ];
  const confidenceCard = insightCard(
    'Confidence',
    'How sure the classifier was',
    barRows(bands.map(([label, test]) => [label, count((email) => test(Number(email.confidence) || 0)), '#034f46']))
  );

  const sourceCard = insightCard(
    'Who decided',
    'Rules versus Cloudflare AI',
    barRows([
      ['Rules only', total - aiTouched, '#034f46'],
      ['Rules + AI agreed', confirmed, '#8b6cf6'],
      ['AI changed it', changed, '#f0a73a']
    ])
  );

  // Arrivals over the last 60 minutes in 5-minute buckets
  const buckets = new Array(12).fill(0);
  const now = Date.now();
  for (const email of emails) {
    const ageMinutes = (now - new Date(email.receivedAt).getTime()) / 60000;
    if (!Number.isFinite(ageMinutes) || ageMinutes < 0 || ageMinutes >= 60) continue;
    buckets[11 - Math.floor(ageMinutes / 5)] += 1;
  }
  const peak = Math.max(1, ...buckets);
  const timeline =
    '<div class="timeline" role="img" aria-label="Requests per five minutes over the last hour">' +
    buckets
      .map((value, index) => `<span style="height:${Math.max(4, (value / peak) * 100)}%" title="${value} in ${60 - index * 5 - 5}–${60 - index * 5} min ago"></span>`)
      .join('') +
    '</div><div class="timeline-axis"><span>60 min ago</span><span>now</span></div>';
  const timelineCard = insightCard('Arrivals', 'Requests per 5 minutes, last hour', timeline);

  // AI usage
  const ai = store.ai;
  let aiBody = '<p class="ai-muted">Cloudflare AI status is not available.</p>';
  if (ai) {
    const usage = ai.usage || {};
    const budget = usage.dailyBudget || 0;
    const pct = budget ? Math.min(100, ((usage.neuronsToday || 0) / budget) * 100) : 0;
    aiBody =
      `<div class="meter" data-level="${pct >= 100 ? 'full' : pct >= 75 ? 'warn' : 'ok'}"><span style="width:${pct.toFixed(1)}%"></span></div>` +
      `<p class="meter-label"><strong>${formatNeurons(usage.neuronsToday)}</strong> of ${Number(budget).toLocaleString()} Neurons today</p>` +
      `<p class="ai-muted">${ai.configured ? `${escapeHtml(ai.modelLabel)} · ${ai.mode === 'off' ? 'off' : ai.mode === 'always' ? 'every email' : 'when unsure'} · ${Number(usage.calls || 0).toLocaleString()} calls` : 'Not connected. Add your Cloudflare token under Rules &amp; AI.'}</p>`;
  }
  const aiCardHtml = insightCard('Cloudflare Workers AI', 'Free allowance: 10,000 Neurons per day', aiBody);

  els.insightGrid.innerHTML = [laneCard, priorityCard, sentimentCard, categoryCard, aovCard, confidenceCard, sourceCard, timelineCard, aiCardHtml].join('');
}

/* ---------- Drawer extras ---------- */

function renderDrawerSource(email) {
  const by = email.classifiedBy || 'rules';
  const labels = {
    rules: 'Keyword rules',
    'rules+ai': 'Rules, confirmed by Cloudflare AI',
    ai: 'Cloudflare AI (changed the rules’ result)'
  };
  const rows = [['Classified by', labels[by] || by]];
  if (email.aiModel) rows.push(['AI model', email.aiModel]);
  if (email.aiConfidence != null) rows.push(['AI probability', `${Math.round(email.aiConfidence * 100)}%`]);

  els.drawerSource.innerHTML =
    '<div class="drawer__section-title">Classification</div>' +
    '<dl class="source-box">' +
    rows.map(([name, value]) => `<div><dt>${escapeHtml(name)}</dt><dd>${escapeHtml(value)}</dd></div>`).join('') +
    '</dl>' +
    (email.aiNote ? `<p class="source-note">${escapeHtml(email.aiNote)}</p>` : '');

  if (by === 'rules' && !email.aiNote) {
    els.drawerNote.textContent = aiIsActive()
      ? 'The rules were confident, so Cloudflare AI was not asked.'
      : 'Classified by keyword rules. Connect Cloudflare Workers AI under Rules & AI for a second opinion on unclear emails.';
  } else {
    els.drawerNote.textContent = 'Rules always run first; the AI only gets involved when they are unsure.';
  }
}

function restoreFocusAfterDrawer() {
  const id = drawerReturnId;
  drawerReturnId = null;
  if (!id) return;
  const target = document.querySelector(`.view:not([hidden]) [data-id="${CSS.escape(id)}"]`);
  if (target) target.focus({ preventScroll: true });
}

function trapDrawerFocus(event) {
  if (event.key !== 'Tab') return;
  const focusable = Array.from(
    els.drawer.querySelectorAll('button, a[href], input, select, textarea, [tabindex]:not([tabindex="-1"])')
  ).filter((node) => !node.disabled && node.offsetParent !== null);
  if (focusable.length === 0) return;
  const first = focusable[0];
  const last = focusable[focusable.length - 1];
  if (event.shiftKey && document.activeElement === first) {
    event.preventDefault();
    last.focus();
  } else if (!event.shiftKey && document.activeElement === last) {
    event.preventDefault();
    first.focus();
  }
}

/* ---------- Companies and suggestions ---------- */

const COMPANY_STORAGE_KEY = 'inbox-triage.company';
const PRIORITY_LABEL = { high: 'High priority', medium: 'Medium priority', low: 'Low priority' };
const VERDICT_LABEL = { better: 'Better', worse: 'Worse', similar: 'Similar', 'n/a': 'No peers yet' };
// Suggestions that are not about one lane open the inbox with a matching filter instead.
const SUGGESTION_FILTERS = { urgent_queue: { severity: 'high' }, review_backlog: { review: true } };

let advicePollTimer = null;
let adviceTicket = 0;

function companyUrl(suffix, id) {
  return `/api/companies/${encodeURIComponent(id || store.companyId)}${suffix}`;
}

function currentCompany() {
  return store.companies.find((company) => company.id === store.companyId) || null;
}

function initials(name) {
  const words = String(name || '').trim().split(/\s+/).filter(Boolean);
  if (words.length === 0) return '?';
  return (words.length > 1 ? words[0][0] + words[1][0] : words[0].slice(0, 2)).toUpperCase();
}

async function fetchJson(url) {
  const response = await fetch(url, { cache: 'no-store' });
  if (!response.ok) throw new Error(`${url} answered ${response.status}`);
  return response.json();
}

/* ---------- AI-written briefing (Suggestions) ---------- */

const aiReports = {}; // company id -> { report } or { error }
let aiReportBusy = false;

const PRINT_CSS = `
  @page { size: A4; margin: 16mm 15mm; }
  body { font: 11pt/1.5 "Segoe UI", Arial, sans-serif; color: #1a1a1a; }
  h1 { font: 400 24pt Georgia, serif; color: #034f46; margin: 0 0 6pt; }
  h2 { font: 400 16pt Georgia, serif; color: #034f46; margin: 16pt 0 4pt; break-after: avoid; }
  h3 { font-size: 12pt; margin: 12pt 0 3pt; break-after: avoid; }
  h4 { font-size: 11pt; margin: 10pt 0 2pt; }
  p { margin: 0 0 6pt; } li { margin-bottom: 3pt; }
  p.note { background: #fff0d4; border-left: 3pt solid #f0a73a; padding: 6pt 9pt; }
  table { border-collapse: collapse; width: 100%; margin: 6pt 0 10pt; font-size: 10pt; }
  th, td { border: 1px solid #d2d1c1; padding: 3pt 6pt; text-align: left; vertical-align: top; }
  th { background: #f3f2e5; }
  hr { border: 0; border-top: 1px solid #d2d1c1; margin: 14pt 0; }
  tr, li { break-inside: avoid; }
`;

function inlineMarkdown(text) {
  return escapeHtml(text)
    .replace(/\*\*(.+?)\*\*/g, '<strong>$1</strong>')
    .replace(/(^|[^*])\*(?!\s)(.+?)\*(?!\*)/g, '$1<em>$2</em>');
}

// Just enough Markdown for the briefing and the report: headings, lists, check boxes, pipe tables, bold, italics.
// Everything is escaped first, so model output can never inject markup.
function markdownToHtml(markdown, headingOffset = 1) {
  const out = [];
  let list = null;
  let table = null;
  const closeList = () => {
    if (list) out.push(`</${list}>`);
    list = null;
  };
  const closeTable = () => {
    if (!table) return;
    const [head, ...rows] = table;
    out.push(
      `<table><thead><tr>${head.map((cell) => `<th>${inlineMarkdown(cell)}</th>`).join('')}</tr></thead><tbody>` +
        rows.map((row) => `<tr>${row.map((cell) => `<td>${inlineMarkdown(cell)}</td>`).join('')}</tr>`).join('') +
        '</tbody></table>'
    );
    table = null;
  };

  for (const raw of String(markdown || '').split(/\r?\n/)) {
    const line = raw.trimEnd();
    if (/^\s*\|/.test(line)) {
      closeList();
      const cells = line.trim().replace(/^\||\|$/g, '').split('|').map((cell) => cell.trim());
      if (cells.every((cell) => /^:?-{2,}:?$/.test(cell))) continue;
      (table = table || []).push(cells);
      continue;
    }
    closeTable();
    const heading = /^(#{1,6})\s+(.*)$/.exec(line);
    const bullet = /^\s*[-*]\s+(?:\[( |x)\]\s+)?(.*)$/.exec(line);
    const numbered = /^\s*\d+[.)]\s+(.*)$/.exec(line);
    if (heading) {
      closeList();
      const level = Math.min(6, heading[1].length + headingOffset);
      out.push(`<h${level}>${inlineMarkdown(heading[2])}</h${level}>`);
    } else if (bullet) {
      if (list !== 'ul') {
        closeList();
        out.push('<ul>');
        list = 'ul';
      }
      const box = bullet[1] === undefined ? '' : '<span aria-hidden="true">\u2610</span> ';
      out.push(`<li>${box}${inlineMarkdown(bullet[2])}</li>`);
    } else if (numbered) {
      if (list !== 'ol') {
        closeList();
        out.push('<ol>');
        list = 'ol';
      }
      out.push(`<li>${inlineMarkdown(numbered[1])}</li>`);
    } else if (/^-{3,}$/.test(line.trim())) {
      closeList();
      out.push('<hr>');
    } else if (line.trim() === '') {
      closeList();
    } else if (/^>\s?/.test(line)) {
      closeList();
      out.push(`<p class="note">${inlineMarkdown(line.replace(/^>\s?/, ''))}</p>`);
    } else {
      closeList();
      out.push(`<p>${inlineMarkdown(line)}</p>`);
    }
  }
  closeList();
  closeTable();
  return out.join('');
}

function initAiReport() {
  els.adviceAi.addEventListener('click', writeAiReport);
  els.aiReportClose.addEventListener('click', () => {
    delete aiReports[store.companyId];
    renderAiReport();
  });
  els.aiReportCopy.addEventListener('click', copyAiReport);
  els.aiReportDownload.addEventListener('click', downloadAiReport);
  els.aiReportPrint.addEventListener('click', printAiReport);
}

async function writeAiReport() {
  const id = store.companyId;
  if (!id || aiReportBusy) return;
  aiReportBusy = true;
  els.adviceAi.disabled = true;
  els.adviceAi.textContent = 'Writing… up to 30 s';
  try {
    aiReports[id] = { report: await postJson(companyUrl('/report/ai', id)) };
    refreshAi();
  } catch (error) {
    aiReports[id] = { error: error.message };
  } finally {
    aiReportBusy = false;
    els.adviceAi.disabled = false;
    els.adviceAi.textContent = 'Write briefing with AI';
    renderAiReport();
    if (store.companyId === id && !els.aiReport.hidden) els.aiReport.scrollIntoView({ block: 'nearest', behavior: 'smooth' });
  }
}

function renderAiReport() {
  const entry = aiReports[store.companyId];
  els.aiReport.hidden = !entry;
  if (!entry) return;

  const company = currentCompany();
  els.aiReportTitle.textContent = `${company ? company.name : 'This company'}: briefing`;
  els.aiReportWarn.hidden = true;
  const actions = [els.aiReportCopy, els.aiReportDownload, els.aiReportPrint];

  if (entry.error) {
    els.aiReportMeta.textContent = 'The briefing could not be written.';
    els.aiReportBody.innerHTML = `<p class="ai-report__error">${escapeHtml(entry.error)}</p>`;
    actions.forEach((button) => (button.hidden = true));
    return;
  }

  actions.forEach((button) => (button.hidden = false));
  const report = entry.report;
  els.aiReportMeta.textContent =
    `Written by ${report.modelLabel} · ${report.latencyMs.toLocaleString()} ms · ` +
    `${report.inputTokens.toLocaleString()} tokens in, ${report.outputTokens.toLocaleString()} out · about ${formatNeurons(report.neurons)} Neurons`;
  if (report.unverifiedNumbers.length) {
    els.aiReportWarn.hidden = false;
    els.aiReportWarn.textContent =
      `Check these figures before you use the briefing: ${report.unverifiedNumbers.join(', ')}. ` +
      'They are not among the report\u2019s numbers, so the model may have calculated or invented them.';
  }
  els.aiReportBody.innerHTML = markdownToHtml(report.narrative);
}

async function copyAiReport() {
  const entry = aiReports[store.companyId];
  if (!entry || !entry.report) return;
  try {
    await navigator.clipboard.writeText(entry.report.markdown);
    showToast('Briefing copied as Markdown.', 'success');
  } catch (error) {
    showToast('The browser blocked copying. Use Download .md instead.', 'error');
  }
}

function downloadAiReport() {
  const entry = aiReports[store.companyId];
  if (!entry || !entry.report) return;
  const url = URL.createObjectURL(new Blob([entry.report.markdown], { type: 'text/markdown;charset=utf-8' }));
  const link = document.createElement('a');
  link.href = url;
  link.download = `${store.companyId}-ai-briefing.md`;
  document.body.appendChild(link);
  link.click();
  link.remove();
  window.setTimeout(() => URL.revokeObjectURL(url), 2000);
}

// A clean page in a new window (title, briefing, then the facts) so the browser's own "Save as PDF" prints only that.
function printAiReport() {
  const entry = aiReports[store.companyId];
  if (!entry || !entry.report) return;
  const title = `${entry.report.company.name}: AI-written briefing`;
  const page =
    `<!doctype html><html lang="en"><head><meta charset="utf-8"><title>${escapeHtml(title)}</title>` +
    `<style>${PRINT_CSS}</style></head><body>${markdownToHtml(entry.report.markdown, 0)}</body></html>`;
  const win = window.open('', '_blank');
  if (!win) {
    showToast('The browser blocked the new window. Allow pop-ups for this page to save as PDF.', 'error');
    return;
  }
  win.document.open();
  win.document.write(page);
  win.document.close();
  window.setTimeout(() => {
    win.focus();
    win.print();
  }, 400);
}

function initCompanies() {
  els.companySelect.addEventListener('change', () => selectCompany(els.companySelect.value));
  els.companyCards.addEventListener('click', (event) => {
    const button = event.target.closest('[data-company]');
    if (button) selectCompany(button.dataset.company);
  });
  els.adviceList.addEventListener('click', (event) => {
    const button = event.target.closest('[data-open]');
    if (button) openSuggestion(button.dataset.open);
  });
  els.companyForm.addEventListener('submit', addCompany);
  els.companyRemove.addEventListener('click', removeCompany);
  loadProfiles();
  initAiReport();
}

async function loadProfiles() {
  try {
    const profiles = await fetchJson('/api/profiles');
    els.companyProfile.innerHTML = profiles
      .map((profile) => `<option value="${escapeHtml(profile.key)}">${escapeHtml(profile.industry)}</option>`)
      .join('');
  } catch (error) {
    setCompanyMessage('Could not load the list of industries. Is the server running?', 'error');
  }
}

async function loadCompanies() {
  store.companies = await fetchJson('/api/companies');
  if (!store.companies.some((company) => company.id === store.companyId)) {
    let saved = null;
    try {
      saved = window.localStorage.getItem(COMPANY_STORAGE_KEY);
    } catch (error) {
      /* storage blocked: start with the first company */
    }
    const first = store.companies[0];
    store.companyId = store.companies.some((company) => company.id === saved) ? saved : first ? first.id : null;
  }
  renderCompanyChrome();
}

// Everything outside the views that names the selected company: switcher, hero, tab title, report link.
function renderCompanyChrome() {
  const signature = store.companies.map((company) => `${company.id}\u0000${company.name}`).join('\u0001');
  if (els.companySelect.dataset.signature !== signature) {
    els.companySelect.dataset.signature = signature;
    els.companySelect.innerHTML = store.companies
      .map((company) => `<option value="${escapeHtml(company.id)}">${escapeHtml(company.name)}</option>`)
      .join('');
  }
  els.companySelect.value = store.companyId || '';

  const company = currentCompany();
  const name = company ? company.name : 'No company';
  els.companyAvatar.textContent = initials(name);
  els.heroCompany.textContent = name;
  els.composerCompany.textContent = name;
  document.title = `${name} · Inbox Triage`;
  els.companyRemove.disabled = store.companies.length <= 1;
  if (company) {
    els.adviceDownload.href = companyUrl('/report.md', company.id);
    els.adviceDownload.setAttribute('download', `${company.id}-report.md`);
  }
  renderAiReport();
}

function upsertCompany(company) {
  const index = store.companies.findIndex((item) => item.id === company.id);
  if (index === -1) store.companies.push(company);
  else store.companies[index] = { ...store.companies[index], ...company };
  renderCompanyChrome();
  if (store.view === 'suggestions') loadAdvice();
}

function applyCompanyRemoved(id) {
  const known = store.companies.some((company) => company.id === id);
  store.companies = store.companies.filter((company) => company.id !== id);
  if (id === store.companyId) {
    store.companyId = null;
    const next = store.companies[0];
    if (next) selectCompany(next.id);
  }
  renderCompanyChrome();
  if (known && store.view === 'suggestions') loadAdvice();
}

async function selectCompany(id) {
  if (!id || id === store.companyId) return;
  store.companyId = id;
  try {
    window.localStorage.setItem(COMPANY_STORAGE_KEY, id);
  } catch (error) {
    /* storage blocked: the choice just is not remembered */
  }
  store.emails = [];
  store.stats = null;
  store.advice = null;
  store.adviceSignature = '';
  store.lastEmailId = null;
  clearFilters();
  resetInbox();
  closeDrawer();
  resetRouteBox();
  renderCompanyChrome();
  if (store.view === 'suggestions') els.adviceList.innerHTML = '<div class="request-empty">Loading suggestions…</div>';
  await loadState();
}

function setCompanyMessage(text, kind) {
  els.companyMessage.textContent = text;
  els.companyMessage.dataset.kind = kind || 'info';
}

async function addCompany(event) {
  event.preventDefault();
  const name = els.companyName.value.trim();
  if (name.length < 2) {
    setCompanyMessage('Enter a company name of at least 2 characters.', 'error');
    els.companyName.focus();
    return;
  }
  if (!els.companyProfile.value) {
    setCompanyMessage('Pick an industry first.', 'error');
    return;
  }
  try {
    const company = await postJson('/api/companies', { name, profile: els.companyProfile.value });
    els.companyName.value = '';
    upsertCompany(company);
    setCompanyMessage(`${company.name} added. Its inbox starts with 60 sample requests and keeps filling.`, 'success');
    await selectCompany(company.id);
  } catch (error) {
    setCompanyMessage(error.message, 'error');
  }
}

async function removeCompany() {
  const company = currentCompany();
  if (!company || store.companies.length <= 1) return;
  if (!window.confirm(`Remove ${company.name}? Its inbox and suggestions are deleted.`)) return;
  try {
    const response = await fetch(companyUrl('', company.id), { method: 'DELETE' });
    if (!response.ok) {
      let data = null;
      try {
        data = await response.json();
      } catch (error) {
        data = null;
      }
      throw new Error((data && data.error) || 'Could not remove the company.');
    }
    applyCompanyRemoved(company.id);
    setCompanyMessage(`${company.name} removed.`, 'success');
  } catch (error) {
    setCompanyMessage(error.message, 'error');
  }
}

async function loadAdvice() {
  const id = store.companyId;
  if (!id) return;
  const ticket = ++adviceTicket;
  try {
    const [advice, overview] = await Promise.all([fetchJson(companyUrl('/advice', id)), fetchJson('/api/overview')]);
    if (ticket !== adviceTicket || id !== store.companyId) return;
    store.advice = advice;
    store.overview = overview;
    const signature = JSON.stringify([advice.company, advice.suggestions, advice.summary, advice.benchmarks, overview]);
    if (signature === store.adviceSignature) return;
    store.adviceSignature = signature;
    if (store.view === 'suggestions') renderSuggestions();
  } catch (error) {
    if (!store.advice) {
      els.adviceList.innerHTML = '<div class="request-empty">Could not load suggestions. Is the server running?</div>';
    }
  }
}

function tilesMarkup(tiles) {
  return tiles
    .map(
      ([label, value, sub]) =>
        `<article class="tile"><span>${escapeHtml(label)}</span><strong>${escapeHtml(String(value))}</strong><small>${escapeHtml(sub)}</small></article>`
    )
    .join('');
}

function suggestionTarget(suggestion) {
  if (SUGGESTION_FILTERS[suggestion.id]) return { filter: SUGGESTION_FILTERS[suggestion.id], search: '' };
  if (TYPE_META[suggestion.lane]) return { filter: { lane: suggestion.lane }, search: (suggestion.category || '').toLowerCase() };
  return null;
}

function openSuggestion(id) {
  const suggestion = store.advice && store.advice.suggestions.find((item) => item.id === id);
  const target = suggestion && suggestionTarget(suggestion);
  if (!target) return;
  resetInbox(target.filter);
  store.search = target.search;
  els.searchInput.value = target.search;
  showView('inbox');
}

function suggestionMarkup(suggestion) {
  const meta = TYPE_META[suggestion.lane];
  const lane = meta
    ? `<span class="lane-tag"><i class="dot dot--${suggestion.lane}"></i>${escapeHtml(meta.label)}</span>`
    : '<span class="lane-tag">All mail</span>';
  const key = escapeHtml(suggestion.id);
  const open = suggestionTarget(suggestion)
    ? `<footer class="advice-card__foot"><button class="btn btn--sm" type="button" data-open="${key}" data-key="open:${key}">See these emails</button></footer>`
    : '';
  return (
    `<article class="advice-card advice-card--${escapeHtml(suggestion.priority)}">` +
    '<header class="advice-card__head">' +
    `<div class="advice-card__tags"><span class="prio prio--${escapeHtml(suggestion.priority)}">${escapeHtml(PRIORITY_LABEL[suggestion.priority] || '')}</span>${lane}</div>` +
    `<span class="advice-card__headline">${escapeHtml(suggestion.headline)}</span>` +
    '</header>' +
    `<h3>${escapeHtml(suggestion.title)}</h3>` +
    `<p class="advice-card__why">${escapeHtml(suggestion.why)}</p>` +
    '<div class="advice-card__cols">' +
    `<section><h4>Evidence</h4><ul class="evidence">${suggestion.evidence.map((line) => `<li>${escapeHtml(line)}</li>`).join('')}</ul></section>` +
    `<section><h4>What to do</h4><ul class="checklist">${suggestion.actions.map((line) => `<li>${escapeHtml(line)}</li>`).join('')}</ul></section>` +
    '</div>' +
    `${open}</article>`
  );
}

function companyCardsMarkup() {
  return store.overview
    .map((row) => {
      const company = row.company;
      const summary = row.summary;
      const current = company.id === store.companyId;
      const top = row.topSuggestions
        .map(
          (item) =>
            `<li><i class="prio-dot prio-dot--${escapeHtml(item.priority)}" aria-hidden="true"></i>` +
            `<span><span class="sr-only">${escapeHtml(PRIORITY_LABEL[item.priority] || '')}: </span>${escapeHtml(item.title)}</span></li>`
        )
        .join('');
      const id = escapeHtml(company.id);
      return (
        `<article class="company-card${current ? ' is-current' : ''}">` +
        `<header class="company-card__head"><span class="avatar" aria-hidden="true">${escapeHtml(initials(company.name))}</span>` +
        `<div><h3>${escapeHtml(company.name)}</h3><small>${escapeHtml(company.industry)}${company.running ? '' : ' · paused'}</small></div></header>` +
        '<dl class="company-card__stats">' +
        `<div><dt>Requests</dt><dd>${summary.requests}</dd></div>` +
        `<div><dt>High priority</dt><dd>${Math.round(summary.highPriorityPct)}%</dd></div>` +
        `<div><dt>Needs review</dt><dd>${Math.round(summary.needsReviewPct)}%</dd></div>` +
        '</dl>' +
        `<ul class="company-card__list">${top}</ul>` +
        `<button class="btn${current ? ' btn--primary' : ''}" type="button" data-company="${id}" data-key="company:${id}"${current ? ' aria-current="true"' : ''}>` +
        `${current ? 'Viewing' : 'View suggestions'}</button></article>`
      );
    })
    .join('');
}

function benchmarkMarkup(advice) {
  const peers = store.overview.filter((row) => row.company.id !== advice.company.id && row.ready).length;
  const subtitle = peers
    ? `Against the average of ${peers} other ${peers === 1 ? 'company' : 'companies'}`
    : 'Needs another company with at least 20 requests';
  const rows = advice.benchmarks
    .map((item) => {
      const peer = item.peerAverage == null ? '—' : `${item.peerAverage}%`;
      const verdict = item.verdict === 'n/a' ? 'none' : item.verdict;
      return (
        `<tr><th scope="row">${escapeHtml(item.label)}</th><td>${item.value}%</td><td>${peer}</td>` +
        `<td><span class="verdict verdict--${verdict}">${escapeHtml(VERDICT_LABEL[item.verdict] || '')}</span></td></tr>`
      );
    })
    .join('');
  return (
    `<header><h3>Compared with other companies</h3><p>${escapeHtml(subtitle)}</p></header>` +
    '<div class="table-scroll"><table class="bench"><thead><tr><th scope="col">Measure</th><th scope="col">This company</th><th scope="col">Others</th>' +
    `<th scope="col"><span class="sr-only">Verdict</span></th></tr></thead><tbody>${rows}</tbody></table></div>`
  );
}

function renderSuggestions() {
  const advice = store.advice;
  if (!advice) return;
  const view = document.getElementById('view-suggestions');
  const focused = document.activeElement;
  const focusKey = focused && view.contains(focused) && focused.dataset ? focused.dataset.key || null : null;

  const name = advice.company.name;
  const summary = advice.summary;
  const real = advice.suggestions.filter((item) => item.id !== 'collecting' && item.id !== 'healthy');
  const urgent = real.filter((item) => item.priority === 'high').length;

  els.adviceTitle.textContent = `What ${name} should do next`;
  els.adviceSummary.textContent = advice.ready
    ? `Worked out from ${name}'s latest ${summary.requests} requests${summary.topIssue ? `. Biggest single issue: ${summary.topIssue}` : ''}. Every company is judged on its own mail.`
    : `Only ${summary.requests} requests so far. Suggestions start at 20 requests, so they are not based on noise.`;
  els.adviceHeading.textContent = `Suggestions for ${name}`;
  els.adviceMeta.textContent = real.length
    ? `${real.length} ${real.length === 1 ? 'suggestion' : 'suggestions'} · ${urgent} high priority · refreshes as new requests arrive`
    : 'Refreshes as new requests arrive';

  const percent = (value) => `${Math.round(value)}%`;
  els.adviceTiles.innerHTML = tilesMarkup([
    ['Requests', summary.requests, 'in the latest buffer'],
    ['High priority', percent(summary.highPriorityPct), 'urgent or escalating'],
    ['Needs review', percent(summary.needsReviewPct), 'confidence below threshold'],
    ['Negative tone', percent(summary.negativePct), 'upset or frustrated'],
    ['Avg. confidence', percent(summary.avgConfidencePct), 'across all requests'],
    ['AI involved', percent(summary.aiInvolvedPct), 'rules + Cloudflare AI']
  ]);

  els.companyCards.innerHTML = companyCardsMarkup();
  els.adviceList.innerHTML = advice.suggestions.map(suggestionMarkup).join('');
  els.benchCard.innerHTML = benchmarkMarkup(advice);
  renderCompanyChrome();

  if (focusKey) {
    const next = view.querySelector(`[data-key="${CSS.escape(focusKey)}"]`);
    if (next && next !== document.activeElement) next.focus({ preventScroll: true });
  }
}

/* ---------- Text size ---------- */

const TEXT_STORAGE_KEY = 'inbox-triage.text';
const TEXT_SIZES = [
  { key: 'normal', label: 'Normal' },
  { key: 'large', label: 'Large' },
  { key: 'xlarge', label: 'Extra large' }
];

function currentTextIndex() {
  const key = document.documentElement.dataset.text || 'normal';
  return Math.max(0, TEXT_SIZES.findIndex((size) => size.key === key));
}

function describeTextSize() {
  const index = currentTextIndex();
  const next = TEXT_SIZES[(index + 1) % TEXT_SIZES.length];
  els.textSizeBtn.dataset.size = TEXT_SIZES[index].key;
  els.textSizeBtn.setAttribute('aria-label', `Text size: ${TEXT_SIZES[index].label}. Press to change it to ${next.label}.`);
}

function initTextSize() {
  describeTextSize();
  els.textSizeBtn.addEventListener('click', () => {
    const next = TEXT_SIZES[(currentTextIndex() + 1) % TEXT_SIZES.length];
    if (next.key === 'normal') delete document.documentElement.dataset.text;
    else document.documentElement.dataset.text = next.key;
    try {
      window.localStorage.setItem(TEXT_STORAGE_KEY, next.key);
    } catch (error) {
      /* storage blocked: the size is just not remembered */
    }
    describeTextSize();
    scheduleFlowDraw();
    showToast(`Text size: ${next.label}`, 'success');
  });
}

/* ---------- Message box ---------- */

// Darker than the flow colours so the destination is readable as text.
const ROUTE_COLORS = { complaints: '#b8371f', payments: '#5b3fd0', receipts: '#0b7a55', other: '#8a5a06' };
const ROUTE_EMPTY = '<p>Where the message is going will appear here.</p>';
let routeResult = null;

function initComposer() {
  els.composerForm.addEventListener('submit', sendMessage);
  els.composerText.addEventListener('keydown', (event) => {
    if (event.key === 'Enter' && (event.ctrlKey || event.metaKey)) {
      event.preventDefault();
      els.composerForm.requestSubmit();
    }
  });
  els.composerForm.querySelector('.composer__examples').addEventListener('click', (event) => {
    const button = event.target.closest('[data-example]');
    if (!button) return;
    els.composerText.value = button.dataset.example;
    setComposerMessage('', 'info');
    els.composerText.focus();
  });
  els.routeBox.addEventListener('click', (event) => {
    const button = event.target.closest('[data-route]');
    if (!button || !routeResult) return;
    if (button.dataset.route === 'details') {
      openDrawer(routeResult.email);
    } else if (button.dataset.route === 'inbox') {
      resetInbox({ lane: routeResult.email.type });
      store.search = '';
      els.searchInput.value = '';
      showView('inbox');
    }
  });
}

function setComposerMessage(text, kind) {
  els.composerMessage.textContent = text;
  els.composerMessage.dataset.kind = kind || 'info';
}

function resetRouteBox() {
  routeResult = null;
  els.routeBox.className = 'route-box route-box--empty';
  els.routeBox.innerHTML = ROUTE_EMPTY;
  setComposerMessage('', 'info');
}

async function sendMessage(event) {
  event.preventDefault();
  const text = els.composerText.value.trim();
  if (text.replace(/\s/g, '').length < 3) {
    setComposerMessage('Type a message first (a few words at least).', 'error');
    els.composerText.focus();
    return;
  }
  const id = store.companyId;
  if (!id) return;

  els.composerSend.disabled = true;
  els.composerSend.textContent = 'Routing…';
  setComposerMessage('', 'info');
  try {
    const result = await postJson(companyUrl('/messages', id), {
      message: text,
      name: els.composerName.value,
      subject: els.composerSubject.value,
      preview: els.composerPreview.checked
    });
    if (id !== store.companyId) return;
    routeResult = result;
    renderRouteResult(result);
    if (result.added) {
      els.composerText.value = '';
      els.composerSubject.value = '';
    }
  } catch (error) {
    setComposerMessage(error.message, 'error');
  } finally {
    els.composerSend.disabled = false;
    els.composerSend.textContent = 'Route this message';
  }
}

function renderRouteResult(result) {
  const { email, explanation: why, company, added } = result;
  const color = ROUTE_COLORS[email.type] || ROUTE_COLORS.other;
  const steps = why.path
    .map((step, index) => `<li${index === 1 ? ` class="is-dest" style="background:${color}"` : ''}>${escapeHtml(step)}</li>`)
    .join('');
  const words = (list, modifier) =>
    list.length ? `<ul class="route-words${modifier}">${list.map((word) => `<li>${escapeHtml(word)}</li>`).join('')}</ul>` : '';
  const facts = [
    ['Priority', `<span class="prio prio--${escapeHtml(email.severity)}">${escapeHtml(titleCase(email.severity))}</span>`],
    ['Tone', escapeHtml(titleCase(email.sentiment))],
    ['Confidence', `${escapeHtml(String(email.confidencePct))}%${email.review ? ' <small>needs review</small>' : ''}`],
    ['Decided by', escapeHtml(why.decidedBy)]
  ]
    .map(([label, value]) => `<div><dt>${label}</dt><dd>${value}</dd></div>`)
    .join('');
  const state = added
    ? `Added to ${escapeHtml(company.name)}'s inbox. It is in the flow below.`
    : 'Preview only. It was not added to the inbox.';
  const urgent = why.urgent.length
    ? `<section class="route-part"><h4>Urgent words</h4><p>These made it high priority.</p>${words(why.urgent, ' route-words--urgent')}</section>`
    : '';

  els.routeBox.className = 'route-box';
  els.routeBox.innerHTML =
    '<span class="route-box__label">This message is going to</span>' +
    `<h3 class="route-box__dest" style="color:${color}">${escapeHtml(why.headline)}</h3>` +
    `<p class="route-box__state">${state}</p>` +
    `<ol class="route-path" aria-label="Route">${steps}</ol>` +
    `<dl class="route-facts">${facts}</dl>` +
    `<section class="route-part"><h4>Why</h4><p>${escapeHtml(why.because)}</p>${words(why.matched, '')}</section>` +
    urgent +
    `<section class="route-part"><h4>What happens next</h4><p>${escapeHtml(why.nextStep)}</p></section>` +
    '<div class="route-actions"><button class="btn" type="button" data-route="details">Open full details</button>' +
    `${added ? '<button class="btn btn--ghost" type="button" data-route="inbox">Show in inbox</button>' : ''}</div>`;
  els.routeBox.scrollIntoView({ block: 'nearest', behavior: 'smooth' });
}
