'use strict';
/* Standalone process manager window */

const T = window.__TAURI__;
const invoke = T && T.core ? T.core.invoke : (async () => { throw new Error('tauri api missing'); });

const S = {
  sort: 'cpu',
  query: '',
  data: [],
  sel: null,
  detail: null,
  detailConfirm: null,
  detailTimer: null,
  confirm: null,
  smooth: new Map(),
  diskSmooth: new Map(),
  io: new Map(),
  ioAt: 0,
  children: new Map(),
  order: [],
  orderSet: new Set(),
  sortAt: 0,
  paused: false,
};
let toastTimer = null;

const el = id => document.getElementById(id);
const tr = (k, vars) => (window.I18N ? I18N.t(k, vars) : k);
const isEn = () => !!(window.I18N && I18N.getLang() === 'en');
function trErr(e) {
  let s = String(e).replace(/^Error:\s*/, '');
  if (isEn()) {
    let m = s.match(/^(.+) 是系统关键进程，已阻止$/);
    if (m) return m[1] + ' is a critical system process; blocked';
    m = s.match(/^(.+)（PID (\d+)）是系统关键进程，已取消整组操作$/);
    if (m) return m[1] + ' (PID ' + m[2] + ') is a critical system process; the operation was cancelled';
    m = s.match(/^无法打开进程（错误码 (\d+)）$/);
    if (m) return 'Cannot open the process (error ' + m[1] + ')';
  }
  return tr(s);
}
const esc = s => String(s == null ? '' : s).replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
function setText(id, txt) {
  const n = el(id);
  if (!n) return;
  if (n.__t !== txt) { n.__t = txt; n.textContent = txt; }
}
function pad2(n) { return String(n).padStart(2, '0'); }
function fmtBytes(b) {
  let v = Math.max(0, b || 0);
  const units = ['B', 'KB', 'MB', 'GB', 'TB'];
  let i = 0;
  while (v >= 1024 && i < units.length - 1) { v /= 1024; i++; }
  return (v >= 100 ? String(Math.round(v)) : v.toFixed(1)) + ' ' + units[i];
}
function fmtSpeed(bps) {
  let v = Math.max(0, bps || 0);
  const units = ['B/s', 'KB/s', 'MB/s', 'GB/s'];
  let i = 0;
  while (v >= 1024 && i < units.length - 1) { v /= 1024; i++; }
  return (v >= 100 ? String(Math.round(v)) : v.toFixed(1)) + ' ' + units[i];
}
function fmtStart(sec) {
  if (!sec) return '—';
  const d = new Date(sec * 1000);
  if (isEn()) {
    const mons = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'];
    return `${mons[d.getMonth()]} ${d.getDate()}, ${pad2(d.getHours())}:${pad2(d.getMinutes())}`;
  }
  return `${d.getMonth() + 1}月${d.getDate()}日 ${pad2(d.getHours())}:${pad2(d.getMinutes())}`;
}
function fmtDur(sec) {
  const s = Math.max(0, Math.round(sec));
  const d = Math.floor(s / 86400);
  const h = Math.floor((s % 86400) / 3600);
  const m = Math.floor((s % 3600) / 60);
  if (isEn()) {
    if (d) return `${d}d ${h}h`;
    if (h) return `${h}h ${m}m`;
    return `${m}m`;
  }
  if (d) return `${d} 天 ${h} 小时`;
  if (h) return `${h} 小时 ${m} 分`;
  return `${m} 分`;
}

function toast(msg) {
  const t = el('pw-toast');
  t.textContent = msg;
  t.classList.remove('hidden');
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => t.classList.add('hidden'), 3200);
}

function reslotNow() {
  S.sortAt = 0;
  S.order = [];
  S.orderSet = new Set();
}

function rebuildChildren() {
  const m = new Map();
  for (const p of S.data) {
    if (!p.ppid) continue;
    let a = m.get(p.ppid);
    if (!a) m.set(p.ppid, a = []);
    a.push(p.pid);
  }
  S.children = m;
}

function descendantCount(pid) {
  let n = 0;
  const seen = new Set([pid]);
  const stack = [pid];
  while (stack.length) {
    const cur = stack.pop();
    for (const c of (S.children.get(cur) || [])) {
      if (seen.has(c)) continue;
      seen.add(c);
      n++;
      stack.push(c);
    }
  }
  return n;
}

function currentProc() {
  return S.sel == null ? null : S.data.find(p => p.pid === S.sel) || null;
}

async function refresh(force) {
  if (S.paused && !force) return;
  try {
    const raw = await invoke('list_processes');
    const now = Date.now();
    const dt = S.ioAt ? Math.max(0.2, (now - S.ioAt) / 1000) : 0;
    const seen = new Set();
    S.data = raw.map(p => {
      seen.add(p.pid);
      // exponential smoothing calms the numbers (and thus the ranking); reset
      // it when a PID was reused by a different process (compare start time)
      const o = S.smooth.get(p.pid);
      const same = o && o.start === p.startTime;
      const v = same
        ? { cpu: o.cpu * 0.65 + p.cpu * 0.35, mem: o.mem * 0.75 + p.mem * 0.25 }
        : { cpu: p.cpu, mem: p.mem };
      S.smooth.set(p.pid, { cpu: v.cpu, mem: v.mem, start: p.startTime });
      // disk column: rate from the cumulative per-process counters
      let disk = 0;
      const prev = S.io.get(p.pid);
      const sameIo = prev && prev.start === p.startTime;
      if (sameIo && dt) {
        const delta = Math.max(0, p.diskRead - prev.r) + Math.max(0, p.diskWritten - prev.w);
        disk = delta / dt;
        const old = S.diskSmooth.get(p.pid);
        if (old != null) disk = old * 0.6 + disk * 0.4;
      }
      if (!sameIo) S.diskSmooth.delete(p.pid);
      S.diskSmooth.set(p.pid, disk);
      S.io.set(p.pid, { r: p.diskRead, w: p.diskWritten, start: p.startTime });
      return { ...p, cpu: v.cpu, mem: v.mem, disk };
    });
    S.ioAt = now;
    for (const k of S.smooth.keys()) if (!seen.has(k)) S.smooth.delete(k);
    for (const k of S.io.keys()) if (!seen.has(k)) S.io.delete(k);
    for (const k of S.diskSmooth.keys()) if (!seen.has(k)) S.diskSmooth.delete(k);
    rebuildChildren();
    // rows keep their position: re-sort at most every ~15s (or on demand),
    // so watching a single process is not a moving-target game
    if (!S.order.length || now - S.sortAt > 15000) {
      const rows = sortedFiltered();
      S.order = rows.map(p => p.pid);
      S.orderSet = new Set(S.order);
      S.sortAt = now;
    }
    if (S.sel != null && !seen.has(S.sel)) closeDetail();
    render();
  } catch (e) { /* window closing */ }
}

function matches(p, q) {
  return !q || p.name.toLowerCase().includes(q) || String(p.pid).includes(q);
}

function sortedFiltered() {
  const q = S.query.trim().toLowerCase();
  const sort = S.sort;
  return S.data
    .filter(p => matches(p, q))
    .sort((a, b) =>
      sort === 'name' ? a.name.localeCompare(b.name) :
      sort === 'mem' ? b.mem - a.mem :
      sort === 'disk' ? (b.disk || 0) - (a.disk || 0) : b.cpu - a.cpu);
}

function render() {
  const list = el('pw-list');
  const q = S.query.trim().toLowerCase();
  const byId = new Map(S.data.map(p => [p.pid, p]));
  // stable order: previous positions first, new processes appended
  let rows = S.order.map(id => byId.get(id)).filter(p => p && matches(p, q));
  for (const p of S.data) {
    if (!S.orderSet.has(p.pid) && matches(p, q)) rows.push(p);
  }
  if (!S.order.length) rows = sortedFiltered();
  const matched = rows.length;
  if (!q && rows.length > 400) rows = rows.slice(0, 400);
  const capNote = rows.length < matched ? tr(' · 显示前 {n}', { n: rows.length }) : '';
  el('pw-count').textContent = tr('{n} 个进程', { n: matched }) + capNote +
    (S.paused ? tr(' · 已暂停') : '');
  if (!rows.length) {
    list.innerHTML = `<div class="pw-empty">${S.data.length ? tr('没有匹配的进程') : tr('正在读取进程…')}</div>`;
  } else {
    list.innerHTML = rows.map(p => {
      const conf = S.confirm === p.pid;
      const cpu = p.cpu < 10 ? p.cpu.toFixed(1) : String(Math.round(p.cpu));
      const disk = p.disk > 512 ? fmtSpeed(p.disk) : '—';
      const gpu = p.gpu > 0.5 ? Math.round(p.gpu) + '%' : '—';
      return `<div class="pw-row${S.sel === p.pid ? ' sel' : ''}" data-pid="${p.pid}">` +
        `<span class="pname" title="${esc(p.exe || p.name)}">${esc(p.name)}</span>` +
        `<span class="ppid">${p.pid}</span>` +
        `<span class="pcpu">${cpu}%</span>` +
        `<span class="pmem">${fmtBytes(p.mem)}</span>` +
        `<span class="pdisk">${disk}</span>` +
        `<span class="pgpu">${gpu}</span>` +
        `<span class="pact"><button class="pv-kill${conf ? ' confirming' : ''}" data-pid="${p.pid}" title="${tr('结束进程')}">${conf ? tr('确认') : '×'}</button></span></div>`;
    }).join('');
  }
  if (S.sel != null) renderDetail();
}

function renderDetail() {
  const box = el('pw-detail');
  const p = currentProc();
  const sel = el('pd-prio');
  if (!p) {
    box.classList.add('hidden');
    sel.disabled = true;
    return;
  }
  box.classList.remove('hidden');
  setText('pd-name', p.name);
  setText('pd-pid', 'PID ' + p.pid);
  const d = S.detail;
  setText('pd-pub', d
    ? (d.publisher ? d.publisher + (d.version ? ' · ' + d.version : '') : (d.version || '—'))
    : tr('读取中…'));
  setText('pd-start', fmtStart(p.startTime));
  setText('pd-up', p.startTime ? fmtDur(Date.now() / 1000 - p.startTime) : '—');
  setText('pd-io', p.disk > 512
    ? tr('读 {r} · 写 {w} · {s}', { r: fmtBytes(p.diskRead), w: fmtBytes(p.diskWritten), s: fmtSpeed(p.disk) })
    : tr('读 {r} · 写 {w}', { r: fmtBytes(p.diskRead), w: fmtBytes(p.diskWritten) }));
  setText('pd-gpu', p.gpu > 0.5 ? Math.round(p.gpu) + '%' : '—');
  if (d && d.priority) {
    if (document.activeElement !== sel) sel.value = d.priority;
    sel.disabled = false;
  } else {
    sel.value = '';
    sel.disabled = true;
  }
  const pe = el('pd-path');
  pe.textContent = p.exe || tr('路径不可用（可能需要管理员权限）');
  pe.title = p.exe || '';
  const n = descendantCount(p.pid);
  el('pd-kill').textContent = S.detailConfirm === 'kill' ? tr('确认结束') : tr('结束进程');
  el('pd-kill').classList.toggle('confirming', S.detailConfirm === 'kill');
  el('pd-tree').textContent = S.detailConfirm === 'tree'
    ? tr('确认结束 {n} 个', { n: n + 1 })
    : (n ? tr('结束进程树 ({n})', { n: n + 1 }) : tr('结束进程树'));
  el('pd-tree').classList.toggle('confirming', S.detailConfirm === 'tree');
}

async function selectProcess(pid) {
  S.sel = pid;
  S.detail = null;
  S.detailConfirm = null;
  render();
  try {
    const d = await invoke('get_process_detail', { pid });
    if (S.sel === pid) {
      S.detail = d;
      renderDetail();
    }
  } catch (_) {
    // process may have exited or access was denied: stop the "loading" label
    if (S.sel === pid) {
      S.detail = { priority: '', publisher: '', version: '' };
      renderDetail();
    }
  }
}

function closeDetail() {
  S.sel = null;
  S.detail = null;
  S.detailConfirm = null;
  clearTimeout(S.detailTimer);
  el('pw-detail').classList.add('hidden');
  render();
}

async function onKillClick(pid) {
  if (S.confirm !== pid) {
    S.confirm = pid;
    render();
    setTimeout(() => {
      if (S.confirm === pid) { S.confirm = null; render(); }
    }, 4000);
    return;
  }
  S.confirm = null;
  try {
    await invoke('kill_process', { pid });
    toast(tr('已结束进程 {pid}', { pid }));
    await refresh(true);
  } catch (e) {
    toast(trErr(e));
    render();
  }
}

async function detailKill(tree) {
  const p = currentProc();
  if (!p) return;
  const stage = tree ? 'tree' : 'kill';
  if (S.detailConfirm !== stage) {
    S.detailConfirm = stage;
    renderDetail();
    clearTimeout(S.detailTimer);
    S.detailTimer = setTimeout(() => {
      if (S.detailConfirm === stage) { S.detailConfirm = null; renderDetail(); }
    }, 4000);
    return;
  }
  S.detailConfirm = null;
  clearTimeout(S.detailTimer);
  try {
    if (tree) {
      const n = await invoke('kill_process_tree', { pid: p.pid });
      toast(tr('已结束 {n} 个进程', { n }));
    } else {
      await invoke('kill_process', { pid: p.pid });
      toast(tr('已结束进程 {pid}', { pid: p.pid }));
    }
    closeDetail();
    await refresh(true);
  } catch (e) {
    toast(trErr(e));
    renderDetail();
  }
}

el('pw-close').addEventListener('click', () => { invoke('close_procs_window').catch(() => window.close()); });
el('pw-refresh').addEventListener('click', () => { S.paused = false; el('pw-pause').classList.remove('paused'); refresh(true); });
el('pw-pause').addEventListener('click', () => {
  S.paused = !S.paused;
  el('pw-pause').classList.toggle('paused', S.paused);
  render();
});

el('pw-search').addEventListener('input', e => {
  S.query = e.target.value;
  reslotNow();
  if (S.paused) render();
  else refresh(true);
});

el('pw-sort').addEventListener('click', e => {
  const btn = e.target.closest('button');
  if (!btn) return;
  S.sort = btn.dataset.v;
  el('pw-sort').querySelectorAll('button').forEach(b => b.classList.toggle('active', b === btn));
  reslotNow();
  if (S.paused) render();
  else refresh(true);
});

el('pw-list').addEventListener('click', e => {
  const btn = e.target.closest('.pv-kill');
  if (btn) {
    onKillClick(+btn.dataset.pid);
    return;
  }
  const row = e.target.closest('.pw-row');
  if (row) selectProcess(+row.dataset.pid);
});

// double-click a row copies "name (PID)"
el('pw-list').addEventListener('dblclick', e => {
  const row = e.target.closest('.pw-row');
  if (!row) return;
  const pid = +row.dataset.pid;
  const p = S.data.find(x => x.pid === pid);
  if (!p) return;
  const text = p.name + ' (' + pid + ')';
  invoke('copy_text', { text }).then(() => toast(tr('已复制：{v}', { v: text }))).catch(() => toast(tr('复制失败')));
});

el('pd-close').addEventListener('click', closeDetail);
el('pd-kill').addEventListener('click', () => detailKill(false));
el('pd-tree').addEventListener('click', () => detailKill(true));
el('pd-copy').addEventListener('click', () => {
  const p = currentProc();
  if (!p) return;
  const text = p.exe || p.name;
  invoke('copy_text', { text }).then(() => toast(tr('已复制路径'))).catch(() => toast(tr('复制失败')));
});
el('pd-prio').addEventListener('change', async e => {
  const p = currentProc();
  if (!p) return;
  const level = e.target.value;
  try {
    await invoke('set_process_priority', { pid: p.pid, level });
    toast(tr('已设置优先级'));
    const d = await invoke('get_process_detail', { pid: p.pid });
    if (S.sel === p.pid) { S.detail = d; renderDetail(); }
  } catch (err) {
    toast(trErr(err));
    e.target.value = (S.detail && S.detail.priority) || '';
  }
});

window.addEventListener('keydown', e => {
  if (e.key !== 'Escape') return;
  if (S.confirm != null) { S.confirm = null; render(); }
  else if (S.detailConfirm) { S.detailConfirm = null; renderDetail(); }
  else if (S.sel != null) closeDetail();
  else invoke('close_procs_window').catch(() => {});
});

/* Follow the widget's appearance and colour preset */
let lastThemeSettings = null;
function applyTheme(s) {
  if (!s) return;
  lastThemeSettings = s;
  if (s.theme === 'auto') document.documentElement.removeAttribute('data-theme');
  else document.documentElement.dataset.theme = s.theme;
  document.documentElement.dataset.accent = s.accent || 'classic';
  const osLight = window.matchMedia && window.matchMedia('(prefers-color-scheme: light)').matches;
  document.documentElement.dataset.appearance =
    (s.theme === 'light' || (s.theme !== 'dark' && osLight)) ? 'light' : 'dark';
  if (window.I18N) I18N.setLang(s.language || 'auto');
  if (typeof window.applyMonitorAccent === 'function') window.applyMonitorAccent(s);
}
invoke('get_settings').then(applyTheme).catch(() => {});
if (T && T.event) T.event.listen('settings', e => applyTheme(e.payload)).catch(() => {});
window.addEventListener('languagechange', () => {
  render();
  if (S.sel != null) renderDetail();
});
if (window.matchMedia) {
  try {
    window.matchMedia('(prefers-color-scheme: dark)').addEventListener('change', () => {
      if (lastThemeSettings && lastThemeSettings.theme === 'auto') applyTheme(lastThemeSettings);
    });
  } catch (_) { /* older engine */ }
}

refresh();
setInterval(refresh, 1500);
