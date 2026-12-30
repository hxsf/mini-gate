'use strict';

const $ = selector => document.querySelector(selector);
const pageSize = 8;
const narrow = matchMedia('(max-width: 820px)');
const icon = name => `<svg aria-hidden="true"><use href="#ic-${name}"/></svg>`;
const esc = value => String(value).replace(/[&<>"']/g, c =>
  ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c]);
const pad = n => String(n).padStart(2, '0');

let english = false, dark = false;
try {
  english = localStorage.getItem('language') === 'en';
  dark = localStorage.getItem('theme') === 'dark';
} catch { /* Preferences are optional when site storage is disabled. */ }

function savePreferences() {
  try {
    localStorage.setItem('language', english ? 'en' : 'zh');
    localStorage.setItem('theme', dark ? 'dark' : 'light');
  } catch { /* Keep the current tab's settings. */ }
}
const t = (zh, en) => english ? en : zh;
const views = ['routes', 'upstreams', 'status'];
const labels = () => [t('路由规则', 'Routes'), t('上游组', 'Upstreams'), t('运行状态', 'Status')];
let view = currentView();
let segment = 0, page = 0, selected = 0;
let snapshot, uptime, lastSync, busy = false, failed = false;
let toastTimer;
const editor = $('#editor');
let draft, publishing = false;

function currentView() {
  const hash = location.hash.slice(1);
  return views.includes(hash) ? hash : 'routes';
}

const isRoutes = () => view === 'routes';
const host = rule => rule.host || t('任意主机', 'Any host');
const displayName = name => name.trim() ? name : JSON.stringify(name);
const groupName = () => t('上游组', 'Upstream');
const members = () => t('服务器地址', 'Server address');
const strategy = group => group.servers.length === 1 ? t('单节点', 'Single') : t('轮询', 'Round robin');
const references = name => snapshot.routes.filter(route => route.upstream === name);

function copyButton(value, label) {
  const title = esc(t('复制', 'Copy') + ' ' + value);
  return `<button class="copy" data-copy="${esc(value)}" aria-label="${title}" title="${title}">${label}${icon('copy')}</button>`;
}

function showToast(message) {
  const el = $('#toast');
  el.textContent = message;
  el.hidden = false;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => { el.hidden = true; }, 2100);
}

function renderChrome() {
  document.documentElement.lang = english ? 'en' : 'zh-CN';
  document.documentElement.dataset.theme = dark ? 'dark' : 'light';
  const name = labels()[views.indexOf(view)];
  document.title = name + ' · mini-gate';
  $('h1').textContent = name;
  $('#toggle').title = $('#scrim').ariaLabel = t('切换侧栏', 'Toggle sidebar');
  $('#pending').hidden = !draft;
  if (draft) {
    $('#pending').innerHTML = icon('edit') + t('草稿 ', 'Drafts ') + draft.edits.size;
    $('#pending').title = t('查看待发布的更改', 'Review pending changes');
  }
  $('#theme').innerHTML = icon(dark ? 'sun' : 'moon');
  $('#theme').title = dark ? t('浅色模式', 'Light mode') : t('深色模式', 'Dark mode');
  $('#language').innerHTML = icon('lang') + t('简体中文', 'English');
  $('#language').title = t('Switch to English', '切换至简体中文');
  $('#refresh').innerHTML = icon('refresh') + `<span>${t('刷新', 'Refresh')}</span>`;
  $('#refresh').title = t('刷新', 'Refresh');
  $('#navigation').innerHTML = views.map((key, i) => {
    const count = snapshot?.[key]?.length;
    return `<a href="#${key}" ${view === key ? 'aria-current="page"' : ''}>
      ${icon(['route', 'layers', 'activity'][i])}${labels()[i]}
      ${count == null ? '' : `<small>${count}</small>`}</a>`;
  }).join('');
  $('#shortcuts').innerHTML = snapshot?.upstreams.length ? `
    <h2>${t('上游快捷访问', 'Quick access')}</h2>
    ${snapshot.upstreams.map(g => `<button data-group="${g.index}" title="${esc(displayName(g.name))}">
      ${icon('server')}<span>${esc(displayName(g.name))}</span></button>`).join('')}` : '';
  const version = $('#revision-copy');
  version.hidden = !snapshot;
  if (snapshot) {
    version.innerHTML = `${icon('revision')}<span>${t('配置版本', 'Revision')}</span>
       <code>${esc(snapshot.revision.slice(0, 8))}</code>${icon('copy')}`;
    version.title = t('复制版本号', 'Copy revision') + ' · ' + snapshot.revision;
    version.dataset.copy = snapshot.revision;
  }
  $('#query').placeholder = isRoutes() ? t('搜索主机、路径、上游组…', 'Search host, path, upstream…')
    : t('搜索上游组、服务器地址…', 'Search upstream or address…');
  $('#query').ariaLabel = $('#query').placeholder;
  $('#segments').ariaLabel = t('筛选', 'Filter');
  renderConnection();
}

function timeLabel() {
  return new Date(lastSync).toLocaleTimeString('en-GB', { hour12: false });
}

function renderConnection() {
  const state = failed ? t('连接异常', 'Disconnected')
    : snapshot ? t('管理服务在线', 'Admin API online') : t('正在连接', 'Connecting');
  $('#connection').innerHTML = `<strong><i class="dot"></i>${state}</strong>
    ${snapshot ? `<small>${t('上次同步', 'Last sync')} ${timeLabel()}</small>` : ''}`;
  $('#connection').dataset.state = failed ? 'fail' : snapshot ? 'ok' : '';
  const error = $('#error');
  error.hidden = !failed;
  error.innerHTML = icon('info') + (snapshot
    ? t('同步失败，保留上次读取的数据。请检查管理服务后刷新。', 'Sync failed. Showing the last snapshot. Check the admin service and refresh.')
    : t('无法读取网关数据。请检查管理 API 的连接和响应，点击刷新重试。', 'Cannot load gateway data. Check the admin API and refresh to retry.'));
}

function cellHost(route) {
  return `<span class="host${route.host ? '' : ' any'}">${icon('globe')}<bdi>${esc(host(route))}</bdi></span>`;
}

function groupLabel(name) {
  return `<span class="group-name">${icon('layers')}<bdi>${esc(displayName(name))}</bdi></span>`;
}

function address(group) {
  const extra = group.servers.length - 1;
  return `<span class="address"><code>${esc(group.servers[0])}</code>${extra ? `<small>+${extra}</small>` : ''}</span>`;
}

function tableRow(row) {
  const route = isRoutes();
  const group = route ? row.group : row;
  const fields = route ? [cellHost(row), `<code class="path">${esc(row.path_prefix)}</code>`, groupLabel(row.upstream)]
    : [groupLabel(group.name), strategy(group), references(group.name).length];
  const title = route ? host(row) + ' ' + row.path_prefix + ' → ' + displayName(row.upstream) : displayName(row.name);
  return `<tr data-index="${row.index}" class="${row.index === selected ? 'selected' : ''}">
    <td>${pad(row.index + 1)}</td>
    <td><button class="select-row" title="${esc(title)}" aria-pressed="${row.index === selected}">${fields[0]}</button></td>
    <td>${fields[1]}</td><td>${fields[2]}</td>
    <td>${address(group)}</td><td>${icon('right')}</td></tr>`;
}

function nodeBox(type, label, value) {
  return `<div class="node ${type}"><span class="node-icon">${icon(type)}</span>
    <div><small>${label}</small>${value}</div></div>`;
}

function diagram(row) {
  const group = isRoutes() ? row.group : row;
  const links = isRoutes() ? [row] : references(group.name);
  const left = links.map(r => {
    const text = `<strong>${esc(host(r))}</strong><code class="prefix">${esc(r.path_prefix)}</code>`;
    return nodeBox('globe', t('匹配条件', 'Match'), isRoutes() ? text :
      `<button class="route-link" data-route="${r.index}">${text}</button>`);
  }).join('');
  const right = group.servers.map(server => nodeBox('server', t('服务器', 'Server'),
    copyButton(server, `<code>${esc(server)}</code>`))).join('');
  return `<section class="detail">
    <div class="detail-head">
      <h2>${icon('flow')}${isRoutes() ? t('转发路径', 'Forwarding path') : t('上游详情', 'Upstream details')}</h2>
      <span class="detail-id">${isRoutes() ? t('规则', 'Rule') + ' #' + pad(row.index + 1) : esc(displayName(group.name))}</span>
      ${isRoutes() ? `<button class="text-button" data-group="${group.index}">${t('查看上游组', 'View upstream')}${icon('right')}</button>
        <button class="edit-route" data-edit="${row.index}">${icon('edit')}${t('编辑路由', 'Edit route')}</button>` : ''}
    </div>
    <div class="diagram">
      <div class="nodes">${left || `<span class="unlinked">${t('暂无关联路由', 'No routes assigned')}</span>`}</div>
      <div class="connector ${links.length ? '' : 'inactive'}"></div>
      ${nodeBox('layers', groupName(), `<strong>${esc(displayName(group.name))}</strong><span class="strategy">${strategy(group)}</span>`)}
      <div class="connector"></div><div class="nodes">${right}</div>
    </div>
  </section>`;
}

function renderList() {
  const route = isRoutes();
  const names = route ? [t('全部', 'All'), t('指定主机', 'Exact host'), t('任意主机', 'Any host')]
    : [t('全部', 'All'), t('单节点', 'Single'), t('多节点', 'Multiple')];
  $('#segments').innerHTML = names.map((name, i) =>
    `<button data-segment="${i}" aria-pressed="${segment === i}">${name}</button>`).join('');
  const query = $('#query').value.trim().toLowerCase();
  const filtered = snapshot[view].filter(row => {
    const group = route ? row.group : row;
    const category = (route ? row.host : group.servers.length === 1) ? 1 : 2;
    return (!segment || segment === category) && [row.host, row.path_prefix, group.name, ...group.servers]
      .some(field => field?.toLowerCase().includes(query));
  });
  const lastPage = Math.max(0, Math.ceil(filtered.length / pageSize) - 1);
  page = Math.min(lastPage, page);
  const rows = filtered.slice(page * pageSize, (page + 1) * pageSize);
  const current = rows.find(r => r.index === selected) ?? rows[0];
  selected = current?.index;
  const headings = route
    ? [t('顺序', '#'), t('主机', 'Host'), t('路径前缀', 'Path prefix'), groupName(), members()]
    : ['#', groupName(), t('分配方式', 'Strategy'), t('关联路由', 'Routes'), members()];
  const count = filtered.length;
  const hint = route ? t('按顺序匹配，首条命中生效', 'First matching route wins')
    : t('点击上游组查看关联路由和成员', 'Select a group to see routes and servers');
  $('#content').innerHTML = `<section class="list">
    <table class="${view}" aria-label="${labels()[views.indexOf(view)]}">
      <thead><tr>${headings.map(name => `<th scope="col">${name}</th>`).join('')}<th></th></tr></thead>
      <tbody>${rows.map(tableRow).join('')}</tbody>
    </table>
    ${count ? '' : `<div class="empty">${icon('search')}${t('没有匹配的结果', 'No matching results')}
      <button class="text-button" data-reset>${t('清除筛选', 'Clear filters')}</button></div>`}
    <footer><span>${icon('info')}${hint}</span>
      <span>${lastPage ? `${page * pageSize + 1}–${page * pageSize + rows.length} / ` : ''}
      ${t('共 ' + count + ' 条', count + (count === 1 ? ' result' : ' results'))}
      ${lastPage ? `<button data-page="-1" aria-label="${t('上一页', 'Previous')}" ${page ? '' : 'disabled'}>${icon('right')}</button>
        <button data-page="1" aria-label="${t('下一页', 'Next')}" ${page === lastPage ? 'disabled' : ''}>${icon('right')}</button>` : ''}</span>
    </footer>
  </section>${current ? diagram(current) : ''}`;
  document.querySelectorAll('#shortcuts button').forEach(button => {
    button.classList.toggle('active', !route && Number(button.dataset.group) === selected);
  });
}

function uptimeLabel() {
  const seconds = uptime + (failed ? 0 : Math.floor((Date.now() - lastSync) / 1000));
  const days = Math.floor(seconds / 86400);
  return (days ? days + t(' 天 ', 'd ') : '') + [Math.floor(seconds / 3600) % 24,
    Math.floor(seconds / 60) % 60, seconds % 60].map(pad).join(':');
}

function renderStatus() {
  const { routes, upstreams, revision } = snapshot;
  const endpoints = new Set(upstreams.flatMap(group => group.servers));
  const facts = [
    [t('运行时间', 'Uptime'), `<code id="uptime">${uptimeLabel()}</code>`],
    [t('上次同步', 'Last sync'), timeLabel()],
    [t('配置版本', 'Revision'), copyButton(revision, `<code>${esc(revision)}</code>`)],
    ['ETag', copyButton(snapshot.etag, `<code>${esc(snapshot.etag)}</code>`)]
  ];
  $('#content').innerHTML = `
    <section class="facts"><h2>${icon('activity')}${t('管理服务', 'Admin service')}</h2>
    <dl>${facts.map(([name, value]) => `<div><dt>${name}</dt><dd>${value}</dd></div>`).join('')}</dl></section>
    <section class="facts"><h2>${icon('layers')}${t('配置概览', 'Configuration')}</h2>
    <dl><div><dt>${t('路由规则', 'Routes')}</dt><dd><a href="#routes">${routes.length}${icon('right')}</a></dd></div>
    <div><dt>${t('上游组', 'Upstreams')}</dt><dd><a href="#upstreams">${upstreams.length}${icon('right')}</a></dd></div>
    <div><dt>${t('不同服务器地址', 'Unique addresses')}</dt><dd>${endpoints.size}</dd></div></dl></section>`;
}

function render() {
  renderChrome();
  $('#filters').hidden = !snapshot || view === 'status';
  if (!snapshot) {
    $('#content').innerHTML = failed ? '' : `<p class="empty">${t('正在读取配置…', 'Loading configuration…')}</p>`;
  } else if (view === 'status') {
    renderStatus();
  } else {
    renderList();
  }
}

function openSidebar(open) {
  document.body.classList.toggle('sidebar-open', open);
  $('#scrim').hidden = !open;
  $('#toggle').ariaExpanded = String(narrow.matches ? open : !document.body.classList.contains('collapsed'));
  $('main').inert = narrow.matches && open;
  $('#sidebar').inert = $('#toggle').ariaExpanded === 'false';
}

function navigate(next, index = 0) {
  view = next;
  if (currentView() !== view) history.pushState(null, '', '#' + view);
  page = Math.floor(index / pageSize);
  selected = index;
  segment = 0;
  $('#query').value = '';
  openSidebar(false);
  render();
  window.scrollTo(0, 0);
}

function selectRow(row, focus) {
  selected = Number(row.dataset.index);
  for (const r of document.querySelectorAll('tbody tr')) {
    r.classList.toggle('selected', r === row);
    r.querySelector('button').setAttribute('aria-pressed', String(r === row));
  }
  if (focus) row.querySelector('button').focus();
  $('.detail').outerHTML = diagram(snapshot[view][selected]);
  if (view === 'upstreams') {
    document.querySelectorAll('#shortcuts button').forEach(button => {
      button.classList.toggle('active', Number(button.dataset.group) === selected);
    });
  }
  if (narrow.matches && !focus) $('.detail').scrollIntoView({ block: 'nearest' });
}

$('#language').onclick = () => {
  english = !english;
  savePreferences();
  render();
};
$('#theme').onclick = () => {
  dark = !dark;
  savePreferences();
  renderChrome();
  if (snapshot && view === 'upstreams') renderList();
};
$('#toggle').onclick = () => {
  if (!narrow.matches) document.body.classList.toggle('collapsed');
  openSidebar(narrow.matches);
  if (narrow.matches) $('#navigation a').focus();
};
$('#scrim').onclick = () => openSidebar(false);
narrow.onchange = () => openSidebar(false);
window.onpopstate = () => navigate(currentView());
$('#query').oninput = () => {
  selected = page = 0;
  renderList();
};

document.addEventListener('click', async event => {
  const el = event.target.closest('button, a, tr[data-index]');
  if (!el) return;
  const { copy, group, route, segment: filter, page: step, reset } = el.dataset;
  if (el.matches('a[href^="#"]') && !event.metaKey && !event.ctrlKey) {
    event.preventDefault();
    navigate(el.hash.slice(1));
  } else if (copy != null) {
    try {
      await navigator.clipboard.writeText(copy);
      showToast(t('已复制到剪贴板', 'Copied to clipboard'));
    } catch {
      showToast(t('无法访问剪贴板，请手动复制', 'Clipboard unavailable. Copy manually.'));
    }
  } else if (el.hasAttribute('data-edit')) {
    const index = Number(el.dataset.edit);
    if (draft && draft.base.etag !== snapshot.etag) reviewDraft();
    else editRoute(index);
  } else if (group != null || route != null) {
    navigate(group != null ? 'upstreams' : 'routes', Number(group ?? route));
  } else if (filter != null || reset != null) {
    if (reset != null) $('#query').value = '';
    segment = Number(filter ?? 0);
    selected = page = 0;
    renderList();
    if (event.detail === 0) $('#segments [aria-pressed=true]').focus();
  } else if (step != null) {
    page += Number(step);
    renderList();
    $('.list').scrollIntoView({ block: 'nearest' });
  } else {
    const row = el.closest('tr[data-index]');
    if (row) selectRow(row, event.detail === 0);
  }
});

document.addEventListener('keydown', event => {
  if (editor.open) return;
  if (event.key === 'Escape' && !$('#scrim').hidden) {
    openSidebar(false);
    $('#toggle').focus();
  } else if (event.key === '/' && !$('#filters').hidden && event.target !== $('#query') && $('#scrim').hidden) {
    event.preventDefault();
    $('#query').focus();
  } else if (event.target.matches('.select-row') && ['ArrowDown', 'ArrowUp'].includes(event.key)) {
    event.preventDefault();
    const row = event.target.closest('tr');
    const next = event.key === 'ArrowUp' ? row.previousElementSibling : row.nextElementSibling;
    if (next) selectRow(next, true);
  }
});

// The table always shows the live snapshot. Drafts keep the exact base of the edit.
function openEditor(title, base, body, actions) {
  editor.innerHTML = `<form id="route-form">
    <div class="modal-head">
      ${icon('edit')}<h2 id="editor-title">${title}</h2>
      <button id="dismiss" type="button" class="icon-button" aria-label="${t('关闭', 'Close')}">${icon('close')}</button>
    </div>
    <div class="modal-body">
      ${body}
      <p class="publish-note">${icon('info')}<span>${t('基于', 'Based on')} <code>${esc(base.revision.slice(0, 8))}</code> ·
        ${t('仅本次运行有效，重启后恢复。', 'In-memory only. Restarting restores the file configuration.')}</span></p>
      <p role="alert" id="publish-error" hidden></p>
    </div>
    <div class="modal-actions">${actions}</div>
  </form>`;
  $('#dismiss').onclick = () => editor.close();
  if (!editor.open) editor.showModal();
  editor.scrollTop = 0;
}

function editRoute(index) {
  if (busy) return showToast(t('正在同步，请稍后编辑', 'Syncing. Try again shortly.'));
  const base = draft?.base ?? snapshot;
  const original = base.raw.routes[index];
  const rule = draft?.edits.get(index) ?? original;
  const otherEdits = draft && (draft.edits.size > 1 || !draft.edits.has(index));
  const options = base.upstreams.map(g =>
    `<option value="${g.index}" ${rule.upstream === g.name ? 'selected' : ''}>${esc(displayName(g.name))}</option>`
  ).join('');
  openEditor(t('编辑路由', 'Edit route') + ' #' + pad(index + 1), base, `
    <div class="match-fields">
      <label>${t('主机', 'Host')}
        <input name="host" type="text" spellcheck="false" autocapitalize="off" autocomplete="off"
          placeholder="${t('留空匹配任意主机', 'Any host if empty')}"></label>
      <label>${t('路径前缀', 'Path prefix')}
        <input name="path" type="text" spellcheck="false" autocapitalize="off" autocomplete="off" placeholder="/" required></label>
    </div>
    <label>${groupName()}<select name="upstream">${options}</select></label>
    <div id="targets"></div>`, `
    <button type="button" id="cancel">${t('取消', 'Cancel')}</button>
    <button type="submit" class="${otherEdits ? 'primary' : 'secondary'}">${t('保存草稿', 'Save draft')}</button>
    ${otherEdits ? '' : `<button type="button" class="primary" id="quick">${icon('send')}${t('保存并发布', 'Save & publish')}</button>`}`);
  const form = $('#route-form');
  const { host, path, upstream } = form.elements;
  host.value = rule.host;
  path.value = rule.path_prefix;
  const group = () => base.upstreams[Number(upstream.value)];
  const changed = () => host.value !== original.host || path.value !== original.path_prefix || group().name !== original.upstream;
  function update() {
    path.setCustomValidity(path.value.startsWith('/') ? '' : t('路径前缀应以 / 开头', 'Start the path with /'));
    form.querySelector('[type=submit]').disabled = !changed() && !draft?.edits.has(index);
    if ($('#quick')) $('#quick').disabled = !changed() || base.etag !== snapshot.etag;
    $('#targets').innerHTML = icon('server') + `<div><small>${strategy(group())}</small>
      ${group().servers.map(s => `<code>${esc(s)}</code>`).join('')}</div>`;
  }
  update();
  form.oninput = update;
  $('#cancel').onclick = () => editor.close();
  function edited() {
    return { ...original, host: host.value, path_prefix: path.value, upstream: group().name };
  }
  form.onsubmit = event => {
    event.preventDefault();
    const edits = new Map(draft?.edits);
    if (changed()) edits.set(index, edited());
    else edits.delete(index);
    draft = edits.size ? { base, edits } : null;
    editor.close();
    render();
    showToast(edits.has(index) ? t('已保存到本页草稿', 'Draft saved in this tab') : t('已撤销此条更改', 'Change undone'));
  };
  if ($('#quick')) $('#quick').onclick = () => {
    if (form.reportValidity()) publish(base, new Map([[index, edited()]]));
  };
}

function reviewDraft() {
  if (busy) return showToast(t('正在同步，请稍后编辑', 'Syncing. Try again shortly.'));
  const { base, edits } = draft;
  const stale = base.etag !== snapshot.etag;
  const describe = rule => `${esc(host(rule))} <code>${esc(rule.path_prefix)}</code> → ${esc(displayName(rule.upstream))}`;
  const changes = [...edits].map(([i, rule]) => `
    <button type="button" class="change" data-revise="${i}">
      <small>#${pad(i + 1)}</small><span><del>${describe(base.raw.routes[i])}</del>${describe(rule)}</span>${icon('edit')}
    </button>`).join('');
  openEditor(t('待发布的更改', 'Review changes'), base, changes, `
    <button type="button" id="discard">${t('放弃草稿', 'Discard drafts')}</button>
    <button type="submit" class="primary" ${stale ? 'disabled' : ''}>${icon('send')}
      ${t('发布更改', 'Publish changes')} (${edits.size})</button>`);
  if (stale) publishError(conflictMessage());
  for (const button of editor.querySelectorAll('[data-revise]')) {
    button.onclick = () => editRoute(Number(button.dataset.revise));
  }
  $('#discard').onclick = () => {
    if (!confirm(t('放弃本页全部草稿？', 'Discard all drafts in this tab?'))) return;
    draft = null;
    editor.close();
    render();
  };
  $('#route-form').onsubmit = event => {
    event.preventDefault();
    if (!stale) publish(base, edits);
  };
}

function publishError(message) {
  $('#publish-error').textContent = message;
  $('#publish-error').hidden = false;
}

const conflictMessage = () => t('配置已变更，草稿已保留。请关闭窗口并刷新，核对最新规则后放弃旧草稿、重新编辑。',
  'Configuration changed. Drafts kept. Close and refresh, review the latest rules, then discard the old drafts and edit again.');

async function publish(base, edits) {
  if (publishing || busy) return;
  // Keep all original declarations, including unused groups and repeated addresses.
  const candidate = { ...base.raw, routes: base.raw.routes.map((r, i) => edits.get(i) ?? r) };
  const controls = editor.querySelectorAll('button:enabled, input, select');
  draft = { base, edits };
  renderChrome();
  publishing = true;
  controls.forEach(c => c.disabled = true);
  $('#publish-error').hidden = true;
  try {
    const response = await fetch('/api/config', {
      method: 'PUT', headers: { 'Content-Type': 'application/json', 'If-Match': base.etag },
      body: JSON.stringify(candidate), signal: AbortSignal.timeout(10000)
    });
    if (response.status === 412) {
      publishError(conflictMessage());
      return;
    }
    if ([404, 405].includes(response.status)) {
      publishError(t('此管理服务尚未支持 PUT /api/config。', 'This service does not support PUT /api/config yet.'));
      return;
    }
    const result = await response.json().catch(() => null);
    if (!response.ok) {
      publishError(result?.error || t('发布失败', 'Publish failed') + ' · HTTP ' + response.status);
      return;
    }
    if (response.status !== 200 || !result?.revision) {
      publishError(t('未收到发布版本，草稿已保留。请刷新核对运行配置。', 'Missing revision. Draft kept. Refresh to check the active configuration.'));
      return;
    }
    draft = null;
    editor.close();
    renderChrome();
    await sync(true, true);
    if (!failed) showToast(snapshot.revision === result?.revision
      ? t('已发布，运行配置已更新', 'Published to the running gateway')
      : t('已发布，当前显示最新版本', 'Published. Showing the latest version.'));
    else showToast(t('已发布，请刷新核对运行配置', 'Published. Refresh to check the active configuration.'));
  } catch {
    publishError(t('未能确认发布结果，请刷新核对运行配置。', 'Could not confirm publication. Refresh to check the active configuration.'));
  } finally {
    publishing = false;
    controls.forEach(c => c.disabled = false);
  }
}

$('#pending').onclick = reviewDraft;
editor.oncancel = event => { if (publishing) event.preventDefault(); };
window.addEventListener('beforeunload', event => {
  if (draft || publishing) {
    event.preventDefault();
    event.returnValue = true;
  }
});

async function readAPI(resource) {
  const response = await fetch('/api/' + resource, { cache: 'no-store', signal: AbortSignal.timeout(6000) });
  if (!response.ok) throw Error(resource + ': HTTP ' + response.status);
  return { data: await response.json(), etag: response.headers.get('ETag') };
}

async function loadSnapshot(revision) {
  const { data, etag } = await readAPI('config');
  if (!revision || data.revision !== revision || etag !== '"' + revision + '"') throw Error('Revision mismatch');
  // Pingora's static discovery deduplicates addresses within each group.
  const upstreams = Object.entries(data.config.upstreams).map(([name, group], index) =>
    ({ name, index, servers: [...new Set(group.servers)] }));
  const groups = new Map(upstreams.map(group => [group.name, group]));
  const routes = data.config.routes.map((rule, index) => {
    const group = groups.get(rule.upstream);
    if (!group) throw Error('Unknown upstream');
    return { ...rule, index, group };
  });
  return { revision, etag, raw: data.config, upstreams, routes };
}

async function sync(manual = false, silent = false) {
  if (busy || editor.open) return;
  busy = true;
  $('#refresh').disabled = true;
  $('#content').ariaBusy = 'true';
  try {
    const [{ data: health }, { data: status }] = await Promise.all([readAPI('healthz'), readAPI('status')]);
    if (health.status !== true || !Number.isFinite(status.uptime_secs)) throw Error('Admin API unavailable');
    // A version identifies one complete snapshot. Keep the previous one intact on any failed read.
    const changed = snapshot?.revision !== status.revision;
    const reload = manual || changed || !snapshot;
    if (reload) snapshot = await loadSnapshot(status.revision);
    lastSync = Date.now();
    uptime = status.uptime_secs;
    failed = false;
    if (reload) render();
    else {
      renderConnection();
      if (view === 'status') renderStatus();
    }
    if (manual && !silent) showToast(t('已刷新', 'Refreshed'));
  } catch {
    failed = true;
    renderConnection();
    if (!snapshot) $('#content').replaceChildren();
  } finally {
    $('#content').ariaBusy = 'false';
    $('#refresh').disabled = false;
    busy = false;
  }
}

$('#refresh').onclick = () => sync(true);
setInterval(() => {
  const clock = $('#uptime');
  if (clock && !failed) clock.textContent = uptimeLabel();
}, 1000);
setInterval(() => { if (!document.hidden) sync(); }, 30000);
document.addEventListener('visibilitychange', () => {
  if (!document.hidden && Date.now() - lastSync > 30000) sync();
});
openSidebar(false);
render();
sync();
