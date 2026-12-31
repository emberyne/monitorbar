'use strict';
/* MonitorBar frontend: renders metrics pushed from the Rust backend. */

window.__unhandled = [];
window.addEventListener('unhandledrejection', e => {
  const r = e.reason;
  window.__unhandled.push(String((r && (r.stack || r.message)) || r));
});

const T = window.__TAURI__;
const invoke = T && T.core ? T.core.invoke : (async () => { throw new Error('tauri api missing'); });

const HIST_MAX = 120;
const TREND_MS = 10 * 60 * 1000;
const S = {
  settings: null,
  hist: { cpu: [], mem: [], gpu: [], down: [], up: [] },
  trend: [],
  history: [],
  histAt: 0,
  histLoading: false,
  panel: false,
  settingsOpen: false,
  trendOpen: false,
  trendWindow: 60000,
  procTab: 'cpu',
  procData: null,
  last: null,
  fittedOnce: false,
  lastTickMs: 0,
  alerts: {},
  muteUntil: 0,
  alertState: {},
  alertBannerMuted: false,
  bootAt: Date.now(),
  appVersion: '',
  portable: null,
  updateInfo: null,
  updateChecking: false,
  updateInstalling: false,
  updatePhase: '',
  updatePercent: null,
  updateError: '',
  updateChecked: false,
};
const C = {};
const tr = (k, vars) => (window.I18N ? I18N.t(k, vars) : k);
const isEn = () => !!(window.I18N && I18N.getLang() === 'en');

/* ---------- tiny helpers ---------- */

const el = id => document.getElementById(id);
function setText(id, txt) {
  const n = el(id);
  if (!n) return;
  if (n.__t !== txt) { n.__t = txt; n.textContent = txt; }
}
function esc(s) {
  return String(s == null ? '' : s).replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
}
function pad(n) { return String(n).padStart(2, '0'); }
function fmtPct(v) {
  if (v == null || isNaN(v)) return '--';
  return (v < 10 ? v.toFixed(1) : String(Math.round(v))) + '%';
}
function fmtSpeed(bps) {
  let v = Math.max(0, bps || 0);
  const units = ['B/s', 'KB/s', 'MB/s', 'GB/s'];
  let i = 0;
  while (v >= 1024 && i < units.length - 1) { v /= 1024; i++; }
  return (v >= 100 ? String(Math.round(v)) : v.toFixed(1)) + ' ' + units[i];
}
function fmtBytes(b) {
  let v = Math.max(0, b || 0);
  const units = ['B', 'KB', 'MB', 'GB', 'TB'];
  let i = 0;
  while (v >= 1024 && i < units.length - 1) { v /= 1024; i++; }
  return (v >= 100 ? String(Math.round(v)) : v.toFixed(1)) + ' ' + units[i];
}
/* compact rate for the pill: "12.3M" / "987K" */
function fmtRateShort(bps) {
  let v = Math.max(0, bps || 0);
  const units = ['B', 'K', 'M', 'G'];
  let i = 0;
  while (v >= 1024 && i < units.length - 1) { v /= 1024; i++; }
  return (v >= 100 ? String(Math.round(v)) : v.toFixed(1)) + units[i];
}
function fmtGB(b) { const g = (b || 0) / 1073741824; return (g >= 100 ? String(Math.round(g)) : g.toFixed(1)) + 'G'; }
function fmtCap(b) {
  const v = Math.max(0, b || 0);
  if (v < 1073741824) return Math.round(v / 1048576) + ' MB';
  const g = v / 1073741824;
  return g >= 1024 ? (g / 1024).toFixed(1) + ' TB' : Math.round(g) + ' GB';
}
function tempClass(v) { return v >= 85 ? 't-crit' : v >= 70 ? 't-hot' : v >= 50 ? 't-warm' : 't-cool'; }
function setTempBar(id, v) {
  const bar = el(id);
  if (!bar) return;
  bar.className = 'bar-fill temp-fill ' + tempClass(v);
  bar.style.width = Math.max(4, Math.min(100, v)) + '%';
}
function fmtUptime(s) {
  const d = Math.floor(s / 86400), h = Math.floor((s % 86400) / 3600), m = Math.floor((s % 3600) / 60);
  if (isEn()) return (d ? d + 'd ' : '') + h + 'h ' + m + 'm';
  return (d ? d + ' 天 ' : '') + h + ' 小时 ' + m + ' 分';
}
function hexRgb(hex) {
  const m = /^#?([0-9a-f]{6})$/i.exec((hex || '').trim());
  if (!m) return '120,140,180';
  const n = parseInt(m[1], 16);
  return `${(n >> 16) & 255},${(n >> 8) & 255},${n & 255}`;
}
function rgba(hex, a) { return `rgba(${hexRgb(hex)},${a})`; }

/* ---------- colors ---------- */

function cacheColors() {
  const cs = getComputedStyle(document.documentElement);
  const get = n => cs.getPropertyValue(n).trim();
  C.cpu = get('--c-cpu');
  C.mem = get('--c-mem');
  C.gpu = get('--c-gpu');
  C.down = get('--c-down');
  C.up = get('--c-up');
  C.crit = get('--c-crit');
  C.hot = get('--c-hot');
  C.grid = get('--grid');
  C.faint = get('--text-faint');
  C.dim = get('--text-dim');
  C.text = get('--text');
  C.line = get('--line');
  C.tooltipBg = `rgba(${get('--panel-top-rgb')},0.94)`;
  C.rgb = { cpu: hexRgb(C.cpu), mem: hexRgb(C.mem), down: hexRgb(C.down) };
  redrawAll();
  if (S.trendOpen) renderTrends();
}

/* ---------- canvas ---------- */

function ctx2d(cv) {
  const dpr = window.devicePixelRatio || 1;
  const w = cv.clientWidth || 80, h = cv.clientHeight || 20;
  const pw = Math.round(w * dpr), ph = Math.round(h * dpr);
  if (cv.width !== pw || cv.height !== ph) { cv.width = pw; cv.height = ph; }
  const ctx = cv.getContext('2d');
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  return { ctx, w, h };
}

function drawSeries(cv, series, slots, max) {
  if (!cv) return;
  const { ctx, w, h } = ctx2d(cv);
  ctx.clearRect(0, 0, w, h);
  if (series[0] && series[0].grid) {
    ctx.strokeStyle = C.grid || 'rgba(255,255,255,0.055)';
    ctx.lineWidth = 1;
    for (let i = 1; i <= 3; i++) {
      const gy = Math.round((h * i) / 4) + 0.5;
      ctx.beginPath();
      ctx.moveTo(0, gy);
      ctx.lineTo(w, gy);
      ctx.stroke();
    }
  }
  for (const s of series) {
    const pts = (s.points || []).slice(-slots);
    if (pts.length < 2) continue;
    let hi = max;
    if (hi == null) {
      hi = 0;
      for (const p of pts) if (p > hi) hi = p;
      hi = Math.max(hi * 1.2, 1);
    }
    const X = i => (i / (slots - 1)) * (w - 2) + 1;
    const Y = v => h - 1.5 - Math.max(0, Math.min(1, v / hi)) * (h - 3);
    ctx.beginPath();
    let px = X(0), py = Y(pts[0]);
    ctx.moveTo(px, py);
    for (let i = 1; i < pts.length; i++) {
      const x = X(i), y = Y(pts[i]);
      ctx.quadraticCurveTo(px, py, (px + x) / 2, (py + y) / 2);
      px = x; py = y;
    }
    ctx.lineTo(px, py);
    ctx.strokeStyle = s.color;
    ctx.lineWidth = s.weight || 1.7;
    ctx.lineJoin = 'round';
    ctx.lineCap = 'round';
    ctx.stroke();
    if (s.fill) {
      ctx.lineTo(px, h);
      ctx.lineTo(X(0), h);
      ctx.closePath();
      const g = ctx.createLinearGradient(0, 0, 0, h);
      g.addColorStop(0, rgba(s.color, 0.34));
      g.addColorStop(0.55, rgba(s.color, 0.10));
      g.addColorStop(1, rgba(s.color, 0.01));
      ctx.fillStyle = g;
      ctx.fill();
    }
    if (s.dot && pts.length > 1) {
      const lx = X(pts.length - 1), ly = Y(pts[pts.length - 1]);
      ctx.save();
      ctx.beginPath();
      ctx.arc(lx, ly, 2.5, 0, Math.PI * 2);
      ctx.fillStyle = s.color;
      ctx.shadowColor = s.color;
      ctx.shadowBlur = 9;
      ctx.fill();
      ctx.restore();
    }
  }
}

function drawSpark(id, points, color) {
  drawSeries(el(id), [{ points, color, fill: true }], 60, 100);
}
function drawChart(id, series, max) {
  drawSeries(el(id), series, 120, max);
}

function redrawAll() {
  drawSpark('cpu-spark', S.hist.cpu, C.cpu);
  drawSpark('mem-spark', S.hist.mem, C.mem);
  drawSpark('gpu-spark', S.hist.gpu, C.gpu);
  if (S.panel && !S.settingsOpen) {
    drawChart('chart-cpu', [{ points: S.hist.cpu, color: C.cpu, fill: true, grid: true, dot: true }], 100);
    drawChart('chart-mem', [{ points: S.hist.mem, color: C.mem, fill: true, grid: true, dot: true }], 100);
    drawChart('chart-gpu', [{ points: S.hist.gpu, color: C.gpu, fill: true, grid: true, dot: true }], 100);
    drawChart('chart-net', [
      { points: S.hist.down, color: C.down, fill: true, grid: true, dot: true },
      { points: S.hist.up, color: C.up, fill: false, weight: 1.4, dot: true },
    ], null);
  }
}

function push(k, v) {
  const a = S.hist[k];
  a.push(v == null || isNaN(v) ? 0 : v);
  if (a.length > HIST_MAX) a.splice(0, a.length - HIST_MAX);
}

/* ---------- metrics rendering ---------- */

function buildCores() {
  const c = el('core-bars');
  if (!c) return;
  c.innerHTML = '';
  for (let i = 0; i < 16; i++) {
    const d = document.createElement('div');
    d.className = 'core';
    d.innerHTML = '<i></i>';
    c.appendChild(d);
  }
}

function updateCores(cores) {
  const cont = el('core-bars');
  if (!cont) return;
  const kids = cont.children;
  for (let i = 0; i < kids.length; i++) {
    const v = cores && i < cores.length ? Math.max(0, Math.min(100, cores[i])) : null;
    kids[i].style.display = v == null ? 'none' : '';
    if (v != null) {
      const f = kids[i].firstElementChild;
      f.style.height = v.toFixed(0) + '%';
      f.style.background = v >= 80 ? C.crit : v >= 50 ? C.hot : C.cpu;
    }
  }
}

function renderDisks(disks) {
  const c = el('disk-rows');
  const sig = disks.map(d => d.mount + ':' + d.used).join('|');
  if (c.__sig === sig) return;
  c.__sig = sig;
  const shown = disks.slice(0, 4);
  const extra = disks.slice(4);
  let html = shown.map(d => {
    const pct = Math.max(1, Math.min(100, Math.round(d.usage)));
    const free = d.total - d.used;
    const low = d.total > 0 && free / d.total < 0.1;
    const sys = /^C$/i.test(d.mount);
    return `<div class="disk-row"><div class="disk-line">` +
      `<span class="disk-mount${sys ? ' sys' : ''}">${esc(d.mount)}</span>` +
      `<i class="disk-free${low ? ' low' : ''}">${tr('余 {v}', { v: fmtCap(free) })}</i>` +
      `<b>${Math.round(d.used / 1073741824)} / ${Math.round(d.total / 1073741824)} GB</b></div>` +
      `<div class="bar-track"><div class="bar-fill${pct >= 90 ? ' warn' : ''}" style="width:${pct}%"></div></div></div>`;
  }).join('');
  if (extra.length) {
    const total = extra.reduce((s, d) => s + d.total, 0);
    const free = extra.reduce((s, d) => s + (d.total - d.used), 0);
    html += `<div class="disk-more">${tr('另有 {n} 个分区 · 共 {total} · 可用 {free}', {
      n: extra.length, total: fmtBytes(total), free: fmtBytes(free),
    })}</div>`;
  }
  c.innerHTML = html;
}

function onMetrics(m) {
  const t0 = performance.now();
  S.last = m;
  const s = S.settings || {};
  const panelLive = S.panel && !S.settingsOpen;

  if (m.cpu) {
    setText('cpu-v', fmtPct(m.cpu.usage));
    push('cpu', m.cpu.usage);
    drawSpark('cpu-spark', S.hist.cpu, C.cpu);
    if (panelLive) {
      setText('p-cpu-val', fmtPct(m.cpu.usage));
      setText('p-cpu-name', m.cpu.name || '');
      setText('p-cpu-freq', m.cpu.freqMhz ? (m.cpu.freqMhz / 1000).toFixed(2) + ' GHz' : '');
      drawChart('chart-cpu', [{ points: S.hist.cpu, color: C.cpu, fill: true, grid: true, dot: true }], 100);
      updateCores(m.cpu.cores);
    }
  }

  if (m.memory) {
    setText('mem-v', fmtPct(m.memory.usage));
    push('mem', m.memory.usage);
    drawSpark('mem-spark', S.hist.mem, C.mem);
    if (panelLive) {
      setText('p-mem-val', fmtPct(m.memory.usage));
      setText('p-mem-sub', fmtGB(m.memory.used) + ' / ' + fmtGB(m.memory.total));
      drawChart('chart-mem', [{ points: S.hist.mem, color: C.mem, fill: true, grid: true, dot: true }], 100);
      const hasSwap = m.memory.swapTotal > 0;
      el('p-swap-row').classList.toggle('hidden', !hasSwap);
      if (hasSwap) setText('p-swap', fmtGB(m.memory.swapUsed) + ' / ' + fmtGB(m.memory.swapTotal));
    }
  }

  const gpu = m.gpu || null;
  el('sec-gpu').classList.toggle('hidden', !gpu || s.showGpu === false);
  el('card-gpu').classList.toggle('hidden', !gpu);
  if (gpu) {
    setText('gpu-v', Math.round(gpu.usage) + '%');
    push('gpu', gpu.usage);
    drawSpark('gpu-spark', S.hist.gpu, C.gpu);
    if (panelLive) {
      setText('p-gpu-val', Math.round(gpu.usage) + '%');
      setText('p-gpu-name', gpu.name || '');
      setText('p-gpu-mem', fmtGB(gpu.memUsed) + ' / ' + fmtGB(gpu.memTotal));
      setText('p-gpu-temp', gpu.temp != null ? Math.round(gpu.temp) + '°' : '--');
      drawChart('chart-gpu', [{ points: S.hist.gpu, color: C.gpu, fill: true, grid: true, dot: true }], 100);
    }
  }

  const tc = m.temps && m.temps.cpu != null ? m.temps.cpu : null;
  const tg = m.temps && m.temps.gpu != null ? m.temps.gpu : null;
  const hasTemp = s.showTemp !== false && (tc != null || tg != null);
  el('sec-temp').classList.toggle('hidden', !hasTemp);
  el('card-temp').classList.toggle('hidden', tc == null && tg == null);
  if (tc != null || tg != null) {
    const main = tc != null ? tc : tg;
    setText('temp-v', Math.round(main) + '°');
    el('temp-v').className = 'value ' + tempClass(main);
    el('temp-sub').textContent = tc != null && tg != null ? 'GPU ' + Math.round(tg) + '°' : '';
    el('p-t-cpu-row').classList.toggle('hidden', tc == null);
    el('p-t-gpu-row').classList.toggle('hidden', tg == null);
    if (tc != null) { setText('p-t-cpu', Math.round(tc) + '°'); el('p-t-cpu').className = 'tval ' + tempClass(tc); setTempBar('p-t-cpu-bar', tc); }
    if (tg != null) { setText('p-t-gpu', Math.round(tg) + '°'); el('p-t-gpu').className = 'tval ' + tempClass(tg); setTempBar('p-t-gpu-bar', tg); }
    setText('p-temp-src', tr((m.temps && m.temps.source) || ''));
  }
  if (tg != null) {
    setText('gtemp-v', Math.round(tg) + '°');
    el('gtemp-v').className = 'value ' + tempClass(tg);
  }
  el('sec-gtemp').classList.toggle('hidden', tg == null);

  if (m.net) {
    setText('net-down', '↓ ' + fmtSpeed(m.net.downBps));
    setText('net-up', '↑ ' + fmtSpeed(m.net.upBps));
    push('down', m.net.downBps);
    push('up', m.net.upBps);
    if (panelLive) {
      drawChart('chart-net', [
        { points: S.hist.down, color: C.down, fill: true, grid: true, dot: true },
        { points: S.hist.up, color: C.up, fill: false, weight: 1.4, dot: true },
      ], null);
      setText('p-net-down', fmtSpeed(m.net.downBps));
      setText('p-net-up', fmtSpeed(m.net.upBps));
      setText('p-net-totals', tr('累计 ↓') + fmtBytes(m.net.totalDown) + ' · ↑' + fmtBytes(m.net.totalUp));
    }
  }

  const disks = m.disks || [];
  el('card-disk').classList.toggle('hidden', disks.length === 0);
  const showDiskSec = s.showDisk === true && disks.length > 0;
  el('sec-disk').classList.toggle('hidden', !showDiskSec);
  if (showDiskSec) {
    setText('disk-v', disks[0].mount + ' ' + Math.round(disks[0].usage) + '%');
    setText('disk-sub', tr('余 {v}', { v: fmtBytes(disks[0].total - disks[0].used) }));
  }
  let ioR = 0, ioW = 0;
  for (const d of disks) { ioR += d.readBps || 0; ioW += d.writeBps || 0; }
  if (disks.length) {
    setText('disk-io-r', fmtSpeed(ioR));
    setText('disk-io-w', fmtSpeed(ioW));
    setText('diskio-v', fmtRateShort(ioR) + '↓ ' + fmtRateShort(ioW) + '↑');
  }
  el('sec-diskio').classList.toggle('hidden', disks.length === 0);
  if (panelLive && disks.length) renderDisks(disks);

  const batt = m.battery || null;
  el('sec-batt').classList.toggle('hidden', !batt);
  if (batt) {
    setText('batt-v', Math.round(batt.percent) + '%');
    setText('batt-sub', batt.charging ? tr('充电中') : tr('使用电池'));
    el('sec-batt').style.setProperty('--b-color', batt.charging ? 'var(--c-gpu)' : batt.percent < 20 ? 'var(--c-crit)' : 'var(--text-dim)');
  }

  // ring buffer for the trend view: 10 minutes at the current refresh rate
  const nowMs = Date.now();
  S.trend.push({
    t: nowMs,
    cpu: m.cpu ? m.cpu.usage : null,
    mem: m.memory ? m.memory.usage : null,
    gpu: gpu ? gpu.usage : null,
    tc,
    tg,
  });
  const cut = nowMs - TREND_MS - 5000;
  while (S.trend.length > 1 && S.trend[0].t < cut) S.trend.shift();
  if (S.trend.length > 1200) S.trend.splice(0, S.trend.length - 1200);
  if (S.trendOpen) renderTrends();
  updateAlerts(m);
  if (S.settingsOpen) updateMuteUi();

  const now = new Date();
  setText('clock-v', pad(now.getHours()) + ':' + pad(now.getMinutes()));
  if (isEn()) {
    const mons = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'];
    const days = ['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat'];
    setText('clock-d', mons[now.getMonth()] + ' ' + now.getDate() + ' ' + days[now.getDay()]);
  } else {
    setText('clock-d', (now.getMonth() + 1) + '月' + now.getDate() + '日 周' + '日一二三四五六'[now.getDay()]);
  }
  if (panelLive) setText('p-uptime', fmtUptime(m.uptimeSecs || 0));

  // if a value / compact item made the pill wider than the window, grow it
  // back (right edge stays anchored; the left part was being clipped). Only
  // taskbar mode: in bottom mode the AppBar owns the band and the panel is
  // full-width, so this check would fight the AppBar's rounded width and
  // trigger a fit/place loop every ~1s.
  if (!S.panel && !S.settingsOpen && normMode(S.settings || {}) === 'taskbar') {
    const barEl = el('bar');
    if (barEl && barEl.offsetWidth > window.innerWidth + 2 &&
        performance.now() - (S.lastAutoFit || 0) > 800) {
      S.lastAutoFit = performance.now();
      setTimeout(fit, 0);
    }
  }

  if (!S.fittedOnce) { S.fittedOnce = true; setTimeout(fit, 80); }
  S.lastTickMs = performance.now() - t0;
}

/* ---------- threshold alerts ---------- */

const ALERT_COOLDOWN = 10 * 60 * 1000;
const ALERT_BOOT_GRACE = 25000;

function alertDefs(m) {
  const src = (S.settings && S.settings.alerts) || {};
  const a = Object.assign({ enabled: false, cpu: 90, mem: 90, temp: 90, gtemp: 85, disk: 10 }, src);
  const tc = m.temps && m.temps.cpu != null ? m.temps.cpu : null;
  const tg = m.temps && m.temps.gpu != null ? m.temps.gpu : (m.gpu && m.gpu.temp != null ? m.gpu.temp : null);
  let free = null, freeMount = '';
  for (const d of (m.disks || [])) {
    if (!d.total) continue;
    const f = (1 - d.used / d.total) * 100;
    if (free == null || f < free) { free = f; freeMount = d.mount || ''; }
  }
  return [
    { key: 'cpu', label: 'CPU', title: tr('CPU 占用过高'), value: m.cpu ? m.cpu.usage : null, limit: a.cpu, unit: '%', above: true },
    { key: 'mem', label: tr('内存'), title: tr('内存占用过高'), value: m.memory ? m.memory.usage : null, limit: a.mem, unit: '%', above: true },
    { key: 'temp', label: tr('CPU 温度'), title: tr('CPU 温度过高'), value: tc, limit: a.temp, unit: '°C', above: true },
    { key: 'gtemp', label: tr('GPU 温度'), title: tr('GPU 温度过高'), value: tg, limit: a.gtemp, unit: '°C', above: true },
    { key: 'disk', label: freeMount ? tr('磁盘 {m} 余量', { m: freeMount }) : tr('磁盘余量'), title: tr('磁盘空间不足'), value: free, limit: a.disk, unit: '%', above: false },
  ];
}

function updateAlerts(m) {
  const src = (S.settings && S.settings.alerts) || {};
  if (!src.enabled) {
    if (Object.keys(S.alerts).length) {
      S.alerts = {};
      S.alertBannerMuted = false;
      renderAlertUi();
    }
    return;
  }
  const now = Date.now();
  const boot = now - S.bootAt < ALERT_BOOT_GRACE;
  const seen = new Set();
  const due = [];
  for (const d of alertDefs(m)) {
    if (d.value == null) continue;
    seen.add(d.key);
    const over = d.above ? d.value >= d.limit : d.value <= d.limit;
    const clear = d.above ? d.value <= d.limit - 4 : d.value >= d.limit + 4;
    const st = S.alertState[d.key] || (S.alertState[d.key] = { last: 0 });
    if (!over) {
      if (clear) { delete S.alerts[d.key]; st.last = 0; }
      continue;
    }
    const cur = S.alerts[d.key];
    if (cur) { cur.value = d.value; cur.limit = d.limit; }
    else S.alerts[d.key] = { ...d, since: now };
    // notify on crossing and then at most once per cooldown while it stays high
    if (!boot && now - st.last > ALERT_COOLDOWN) {
      st.last = now;
      due.push(S.alerts[d.key]);
    }
  }
  for (const k of Object.keys(S.alerts)) if (!seen.has(k)) delete S.alerts[k];
  renderAlertUi();
  if (due.length) {
    logAlerts(due);
    const muted = S.muteUntil > now || (src.quiet_fullscreen && m.fullscreen);
    if (!muted) {
      // several metrics can cross in the same tick: only pop the most severe one
      const score = a => {
        const over = a.above ? a.value - a.limit : a.limit - a.value;
        const crit = (a.above && a.value >= a.limit + 8) || (!a.above && a.value <= a.limit / 2);
        return (crit ? 1000 : 0) + over;
      };
      due.sort((a, b) => score(b) - score(a));
      fireAlert(due[0]);
    }
  }
}

function alertLevel(a) {
  if (a.above && a.value >= a.limit + 8) return 'crit';
  if (!a.above && a.value <= a.limit / 2) return 'crit';
  return 'warn';
}

function alertEntry(a) {
  return {
    label: a.label,
    value: Math.round(a.value * 10) / 10,
    limit: a.limit,
    unit: a.unit,
    above: a.above,
    level: alertLevel(a),
    at: Date.now(),
  };
}

function logAlerts(list) {
  if (!S.settings) return;
  const arr = Array.isArray(S.settings.alertLog) ? S.settings.alertLog.slice() : [];
  for (const a of list) arr.push(alertEntry(a));
  S.settings.alertLog = arr.slice(-50);
  commit();
  renderAlertHistory();
}

function renderAlertHistory() {
  const card = el('card-alertlog');
  const list = el('alertlog-list');
  if (!card || !list) return;
  const log = (S.settings && Array.isArray(S.settings.alertLog)) ? S.settings.alertLog : [];
  const rows = log.slice(-5).reverse();
  const hidden = rows.length === 0;
  const wasHidden = card.classList.contains('hidden');
  card.classList.toggle('hidden', hidden);
  const total = el('alertlog-total');
  if (total) total.textContent = hidden ? '' : tr('共 {n} 条', { n: log.length });
  if (hidden) {
    list.innerHTML = '';
  } else {
    const fmt = (v, u) => (u === '°C' ? Math.round(v) + '°C' : Math.round(v) + '%');
    list.innerHTML = rows.map(e => {
      const lvl = e.level === 'crit' ? 'crit' : 'warn';
      return `<div class="alog-row"><span class="alog-time">${hm(e.at)}</span>` +
        `<span class="alog-dot ${lvl}"></span><span class="alog-label">${esc(e.label)}</span>` +
        `<b>${fmt(e.value, e.unit)}</b>` +
        `<span class="alog-lim">${e.above ? tr('阈值') : tr('低于')} ${fmt(e.limit, e.unit)}</span></div>`;
    }).join('');
  }
  if (wasHidden !== hidden && S.panel && !S.settingsOpen && !S.trendOpen) setTimeout(fit, 0);
}

function applyLanguage() {
  if (window.I18N) I18N.setLang((S.settings && S.settings.language) || 'auto');
}

function updateMuteUi() {
  const btn = el('btn-mute');
  const st = el('mute-status');
  if (!btn || !st) return;
  const left = S.muteUntil - Date.now();
  if (left > 0) {
    btn.textContent = tr('取消静音');
    st.textContent = tr('剩余 {n} 分钟', { n: Math.ceil(left / 60000) });
  } else {
    S.muteUntil = 0;
    btn.textContent = tr('静音 1 小时');
    st.textContent = tr('未静音');
  }
}

function fireAlert(a) {
  // with the detail panel open the banner (and the red pill) already show it;
  // a floating bubble would cover the panel
  if (S.panel) return;
  const fmt = v => (a.unit === '°C' ? Math.round(v) + '°C' : Math.round(v) + '%');
  const level = alertLevel(a);
  const body = a.above
    ? tr('超过阈值 {v}{u}', { v: fmt(a.limit), u: '' })
    : tr('低于下限 {v}{u}', { v: fmt(a.limit), u: '' });
  invoke('show_alert', {
    title: a.title,
    body,
    level,
    value: fmt(a.value),
    note: a.above ? tr('当前') : tr('余量'),
  }).catch(() => {});
}

function renderAlertUi() {
  const keys = Object.keys(S.alerts);
  const any = keys.length > 0;
  const bar = el('bar');
  if (bar) bar.classList.toggle('alerting', any);
  const map = { cpu: 'sec-cpu', mem: 'sec-mem', temp: 'sec-temp', gtemp: 'sec-gtemp', disk: 'sec-disk' };
  for (const k of Object.keys(map)) {
    const node = el(map[k]);
    if (node) node.classList.toggle('alert-on', keys.includes(k));
  }
  const banner = el('alert-banner');
  if (!banner) return;
  const hideBanner = () => {
    const was = banner.__shown === true;
    banner.classList.add('hidden');
    banner.__shown = false;
    if (was && S.panel && !S.settingsOpen && !S.trendOpen) setTimeout(fit, 0);
  };
  if (!any) {
    S.alertBannerMuted = false;
    banner.__sig = '';
    hideBanner();
    return;
  }
  if (S.alertBannerMuted) {
    hideBanner();
    return;
  }
  const sig = keys.map(k => k + Math.round(S.alerts[k].value)).join(',');
  if (banner.__sig !== sig) {
    banner.__sig = sig;
    const items = keys.map(k => {
      const a = S.alerts[k];
      const fmt = v => (a.unit === '°C' ? Math.round(v) + '°C' : Math.round(v) + '%');
      return `<span><b>${esc(a.label)}</b> <em>${fmt(a.value)}</em> (${a.above ? tr('阈值') : tr('低于')} ${fmt(a.limit)})</span>`;
    });
    banner.innerHTML = `<svg class="ab-icon"><use href="#i-warn"/></svg>` +
      `<div class="ab-text">${items.join(' · ')}</div>` +
      `<button class="ab-close" title="${tr('本次隐藏')}">×</button>`;
  }
  banner.classList.remove('hidden');
  // the strip changes the panel's natural height: re-fit the window
  if (banner.__shown !== true) {
    banner.__shown = true;
    if (S.panel && !S.settingsOpen && !S.trendOpen) setTimeout(fit, 0);
  }
}

/* ---------- trends ---------- */

function hm(ts) {
  if (!ts) return '--:--';
  const d = new Date(ts);
  return pad(d.getHours()) + ':' + pad(d.getMinutes());
}

function trendPoints(ms) {
  const now = Date.now();
  if (ms <= TREND_MS) return S.trend.filter(p => p.t >= now - ms);
  // long windows come from the persisted one-minute history; append the live
  // reading so the right edge is current instead of up to a minute old
  const cut = now - ms;
  const pts = [];
  for (const p of S.history) {
    if (p.t * 1000 >= cut) pts.push({ t: p.t * 1000, cpu: p.cpu, mem: p.mem, gpu: p.gpu, tc: p.tc, tg: p.tg });
  }
  const live = S.trend[S.trend.length - 1];
  if (live && (!pts.length || live.t > pts[pts.length - 1].t + 1000)) pts.push(live);
  return pts;
}

async function loadHistory() {
  try {
    const h = await invoke('get_history');
    S.history = Array.isArray(h) ? h : [];
  } catch (_) {
    S.history = [];
  }
  S.histAt = Date.now();
  if (S.trendOpen) renderTrends();
}

function trendSmoothPath(ctx, pts) {
  if (!pts.length) return;
  ctx.moveTo(pts[0].x, pts[0].y);
  for (let i = 0; i < pts.length - 1; i++) {
    const p0 = pts[i - 1] || pts[i];
    const p1 = pts[i];
    const p2 = pts[i + 1];
    const p3 = pts[i + 2] || p2;
    ctx.bezierCurveTo(
      p1.x + (p2.x - p0.x) / 6, p1.y + (p2.y - p0.y) / 6,
      p2.x - (p3.x - p1.x) / 6, p2.y - (p3.y - p1.y) / 6,
      p2.x, p2.y
    );
  }
}

function trendRoundRect(ctx, x, y, w, h, r) {
  if (ctx.roundRect) {
    ctx.beginPath();
    ctx.roundRect(x, y, w, h, r);
    return;
  }
  ctx.beginPath();
  ctx.moveTo(x + r, y);
  ctx.arcTo(x + w, y, x + w, y + h, r);
  ctx.arcTo(x + w, y + h, x, y + h, r);
  ctx.arcTo(x, y + h, x, y, r);
  ctx.arcTo(x, y, x + w, y, r);
  ctx.closePath();
}

function drawTrendChart(cv, series, max, windowMs, opts) {
  if (!cv) return;
  const { ctx, w, h } = ctx2d(cv);
  ctx.clearRect(0, 0, w, h);
  const padL = 23, padR = 5, padT = 4, padB = 11;
  const cw = Math.max(10, w - padL - padR);
  const ch = Math.max(10, h - padT - padB);
  const t1 = Date.now(), t0 = t1 - windowMs;
  const yOf = v => padT + (1 - Math.min(1, Math.max(0, v / max))) * ch;
  const cols = Math.max(40, Math.round(cw));

  ctx.strokeStyle = C.grid || 'rgba(255,255,255,0.06)';
  ctx.lineWidth = 1;
  for (let i = 0; i <= 2; i++) {
    const gy = Math.round(padT + (ch * i) / 2) + 0.5;
    ctx.beginPath();
    ctx.moveTo(padL, gy);
    ctx.lineTo(padL + cw, gy);
    ctx.stroke();
  }

  // threshold guides (only when alerts are enabled)
  const thresholds = (opts && opts.thresholds) || [];
  for (const th of thresholds) {
    if (!th || th.value == null || th.value <= 0 || th.value > max) continue;
    const ty = Math.round(yOf(th.value)) + 0.5;
    const col = th.color || C.cpu;
    ctx.save();
    ctx.strokeStyle = rgba(col, 0.42);
    ctx.lineWidth = 1;
    ctx.setLineDash([3, 3]);
    ctx.beginPath();
    ctx.moveTo(padL, ty);
    ctx.lineTo(padL + cw, ty);
    ctx.stroke();
    ctx.setLineDash([]);
    if (th.label) {
      ctx.fillStyle = rgba(col, 0.85);
      ctx.font = '8px "Segoe UI", sans-serif';
      ctx.textAlign = 'right';
      ctx.fillText(th.label, padL + cw - 2, ty - 3);
    }
    ctx.restore();
  }

  ctx.save();
  ctx.beginPath();
  ctx.rect(padL, padT, cw, ch);
  ctx.clip();
  for (const s of series) {
    // long windows can contain sleep / offline gaps: break the line instead of
    // bridging them with a fake straight segment
    const runs = [];
    if (windowMs >= 3600000) {
      let cur = [];
      for (const p of s.points) {
        if (p.v == null || p.t < t0 - 2000) continue;
        if (cur.length && p.t - cur[cur.length - 1].t > 4 * 60000) { runs.push(cur); cur = []; }
        cur.push(p);
      }
      if (cur.length) runs.push(cur);
    } else {
      runs.push(s.points);
    }
    let pk = null;
    for (const run of runs) {
      const buckets = new Map();
      for (const p of run) {
        if (p.v == null || p.t < t0 - 2000) continue;
        const bi = Math.max(0, Math.min(cols - 1, Math.floor((p.t - t0) / windowMs * cols)));
        const b = buckets.get(bi);
        if (!b) buckets.set(bi, { t: p.t, v: p.v });
        else { if (p.v > b.v) b.v = p.v; b.t = Math.max(b.t, p.t); }
      }
      const pts = [...buckets.entries()]
        .sort((a, b) => a[0] - b[0])
        .map(([bi, b]) => ({ x: padL + ((bi + 0.5) / cols) * cw, y: yOf(b.v), v: b.v, t: b.t }));
      if (pts.length === 1 && windowMs >= 3600000) {
        // history just started: show the single sample as a dot
        ctx.fillStyle = s.color;
        ctx.beginPath();
        ctx.arc(pts[0].x, pts[0].y, 2.1, 0, Math.PI * 2);
        ctx.fill();
        if (!pk || pts[0].v > pk.v) pk = pts[0];
        continue;
      }
      if (pts.length < 2) continue;
      if (s.fill) {
        const g = ctx.createLinearGradient(0, padT, 0, padT + ch);
        g.addColorStop(0, rgba(s.color, 0.22));
        g.addColorStop(1, rgba(s.color, 0));
        ctx.fillStyle = g;
        ctx.beginPath();
        ctx.moveTo(pts[0].x, padT + ch);
        ctx.lineTo(pts[0].x, pts[0].y);
        trendSmoothPath(ctx, pts);
        ctx.lineTo(pts[pts.length - 1].x, padT + ch);
        ctx.closePath();
        ctx.fill();
      }
      ctx.strokeStyle = s.color;
      ctx.lineWidth = s.weight || 1.6;
      ctx.setLineDash(s.dash ? [3, 3] : []);
      ctx.lineJoin = 'round';
      ctx.lineCap = 'round';
      ctx.beginPath();
      trendSmoothPath(ctx, pts);
      ctx.stroke();
      ctx.setLineDash([]);
      const rp = pts.reduce((a, b) => (b.v > a.v ? b : a), pts[0]);
      if (!pk || rp.v > pk.v) pk = rp;
    }
    if (pk) {
      ctx.fillStyle = s.color;
      ctx.beginPath();
      ctx.arc(pk.x, pk.y, 2.1, 0, Math.PI * 2);
      ctx.fill();
    }
  }
  ctx.restore();

  // hover crosshair + readout
  const hx = cv.__hoverX;
  if (hx != null && hx >= padL && hx <= padL + cw) {
    const ht = t0 + ((hx - padL) / cw) * windowMs;
    const reads = [];
    for (const s of series) {
      let best = null;
      for (const p of s.points) {
        if (p.v == null) continue;
        if (!best || Math.abs(p.t - ht) < Math.abs(best.t - ht)) best = p;
      }
      if (best) reads.push({ s, p: best });
    }
    if (reads.length) {
      ctx.save();
      ctx.strokeStyle = C.dim || 'rgba(200,200,200,0.35)';
      ctx.lineWidth = 1;
      ctx.setLineDash([2, 2]);
      ctx.beginPath();
      ctx.moveTo(Math.round(hx) + 0.5, padT);
      ctx.lineTo(Math.round(hx) + 0.5, padT + ch);
      ctx.stroke();
      ctx.setLineDash([]);
      for (const r of reads) {
        const x = padL + ((r.p.t - t0) / windowMs) * cw;
        const y = yOf(r.p.v);
        ctx.fillStyle = r.s.color;
        ctx.beginPath();
        ctx.arc(x, y, 2.4, 0, Math.PI * 2);
        ctx.fill();
        ctx.strokeStyle = C.tooltipBg || 'rgba(15,17,24,0.94)';
        ctx.lineWidth = 1.2;
        ctx.stroke();
      }
      const d = new Date(reads[0].p.t);
      const timeTxt = pad(d.getHours()) + ':' + pad(d.getMinutes()) + ':' + pad(d.getSeconds());
      const txt = reads.map(r => {
        const name = r.s.label ? r.s.label + ' ' : '';
        const val = r.s.unit === '°C' ? Math.round(r.p.v) + '°C' : Math.round(r.p.v) + '%';
        return name + val;
      }).join(' · ') + '  ' + timeTxt;
      ctx.font = '8.5px "Segoe UI", sans-serif';
      const tw = ctx.measureText(txt).width;
      const bx = Math.max(padL + 1, Math.min(padL + cw - tw - 13, hx - tw / 2 - 6));
      const by = padT + 2;
      ctx.fillStyle = C.tooltipBg || 'rgba(15,17,24,0.94)';
      trendRoundRect(ctx, bx, by, tw + 12, 15, 4);
      ctx.fill();
      ctx.strokeStyle = C.line || 'rgba(255,255,255,0.08)';
      ctx.lineWidth = 1;
      ctx.stroke();
      ctx.fillStyle = C.text || 'rgba(255,255,255,0.94)';
      ctx.textAlign = 'left';
      ctx.fillText(txt, bx + 6, by + 10.5);
      ctx.restore();
    }
  }

  ctx.fillStyle = C.faint || 'rgba(128,128,128,0.55)';
  ctx.font = '8.5px "Segoe UI", sans-serif';
  ctx.textAlign = 'left';
  ctx.fillText(String(Math.round(max)), 2, padT + 8);
  const spanTxt = windowMs >= 86400000 ? tr('24 小时前')
    : windowMs >= 3600000 ? tr('1 小时前')
    : windowMs >= 600000 ? tr('10 分钟前') : tr('1 分钟前');
  ctx.fillText(spanTxt, padL, h - 1);
  ctx.textAlign = 'right';
  ctx.fillText(tr('现在'), w - padR, h - 1);
}

function renderTrends() {
  if (!S.trendOpen) return;
  const win = S.trendWindow;
  const pts = trendPoints(win);
  const note = el('trend-note');
  if (note) {
    if (win > TREND_MS) {
      const oldest = S.history.length ? S.history[0].t * 1000 : 0;
      const hrs = oldest ? (Date.now() - oldest) / 3600000 : 0;
      note.textContent = hrs >= 24 ? tr('1 分钟粒度 · 满 24 小时')
        : hrs >= 1 ? tr('1 分钟粒度 · 已记录 {h} 小时', { h: hrs.toFixed(hrs >= 10 ? 0 : 1) })
        : tr('1 分钟粒度 · 刚开始记录');
    } else {
      note.textContent = tr('峰值取窗口内最高值');
    }
  }
  if (win > TREND_MS && !S.histLoading && Date.now() - S.histAt > 30000) {
    S.histLoading = true;
    loadHistory().finally(() => { S.histLoading = false; });
  }
  const al = Object.assign(
    { enabled: false, cpu: 90, mem: 90, temp: 90, gtemp: 85 },
    (S.settings && S.settings.alerts) || {}
  );
  const threshold = (key, color, unit) =>
    al.enabled ? [{ value: al[key], color, label: tr('阈 {v}{u}', { v: Math.round(al[key]), u: unit }) }] : [];
  const rows = [
    { field: 'cpu', max: 100, cv: 'chart-tr-cpu', now: 'tr-cpu-now', peak: 'tr-cpu-peak', color: C.cpu, unit: '%', label: 'CPU', thresholds: threshold('cpu', C.cpu, '%') },
    { field: 'mem', max: 100, cv: 'chart-tr-mem', now: 'tr-mem-now', peak: 'tr-mem-peak', color: C.mem, unit: '%', label: '内存', thresholds: threshold('mem', C.mem, '%') },
    { field: 'gpu', max: 100, cv: 'chart-tr-gpu', now: 'tr-gpu-now', peak: 'tr-gpu-peak', color: C.gpu, unit: '%', label: 'GPU', thresholds: [] },
  ];
  for (const r of rows) {
    const series = pts.map(p => ({ t: p.t, v: p[r.field] }));
    drawTrendChart(
      el(r.cv),
      [{ color: r.color, points: series, fill: true, label: r.label, unit: r.unit }],
      r.max,
      win,
      { thresholds: r.thresholds }
    );
    const vals = series.filter(p => p.v != null);
    setText(r.now, vals.length ? Math.round(vals[vals.length - 1].v) + r.unit : '--');
    if (!vals.length) { setText(r.peak, ''); continue; }
    let top = vals[0];
    for (const p of vals) if (p.v > top.v) top = p;
    setText(r.peak, tr('峰值 {v} · {t}', { v: Math.round(top.v) + r.unit, t: hm(top.t) }));
  }

  const cpuPts = pts.map(p => ({ t: p.t, v: p.tc }));
  const gpuPts = pts.map(p => ({ t: p.t, v: p.tg }));
  drawTrendChart(el('chart-tr-temp'), [
    { color: C.cpu, points: cpuPts, label: 'CPU', unit: '°C' },
    { color: C.gpu, points: gpuPts, dash: true, label: 'GPU', unit: '°C' },
  ], 110, win, {
    thresholds: al.enabled
      ? [{ value: al.temp, color: C.cpu, label: '' }, { value: al.gtemp, color: C.gpu, label: '' }]
      : [],
  });
  const lastC = [...cpuPts].reverse().find(p => p.v != null);
  const lastG = [...gpuPts].reverse().find(p => p.v != null);
  setText('tr-temp-now', (lastC ? Math.round(lastC.v) + '°' : '--') + ' / ' + (lastG ? Math.round(lastG.v) + '°' : '--'));
  let topT = null;
  for (const p of cpuPts.concat(gpuPts)) if (p.v != null && (!topT || p.v > topT.v)) topT = p;
  setText('tr-temp-peak', topT ? tr('峰值 {v} · {t}', { v: Math.round(topT.v) + '°', t: hm(topT.t) }) : '');
}

/* ---------- processes ---------- */

async function refreshProcs(boot) {
  try {
    S.procData = await invoke('get_processes');
    renderProcs();
  } catch (e) { /* panel may have closed; ignore */ }
  if (boot) {
    // first sample has no previous CPU times -> all zeros; take one more
    setTimeout(() => { if (S.panel && !S.settingsOpen) refreshProcs(false); }, 420);
  }
}

function renderProcs() {
  const d = S.procData;
  if (!d) return;
  const list = (S.procTab === 'cpu' ? d.byCpu : d.byMem) || [];
  el('proc-list').innerHTML = list.map(p => {
    const val = S.procTab === 'cpu'
      ? (p.cpu < 10 ? p.cpu.toFixed(1) : String(Math.round(p.cpu))) + '%'
      : fmtBytes(p.mem);
    return `<div class="proc-row">` +
      `<span class="pname" title="${esc(p.name)}">${esc(p.name)}</span><span class="pval">${val}</span></div>`;
  }).join('');
}

/* ---------- panel & settings ---------- */

function normMode(s) { return s.mode || (s.docked ? 'bottom' : 'taskbar'); }

async function fit() {
  const bar = el('bar');
  const panelEl = el('panel');
  const shown = S.panel && !panelEl.classList.contains('hidden') ? panelEl : null;
  const mode = S.settings ? normMode(S.settings) : 'taskbar';
  const flush = mode === 'taskbar' || mode === 'side' || (mode === 'bottom' && !S.settings.pos);
  const padX = flush ? 0 : 16;
  const padB = flush ? 0 : 8;
  const padT = shown ? 8 : 0; // keeps the panel's rounded corners fully inside the window
  try {
    // the flex column shrinks the panel into the (still small) window; disable
    // that while measuring so we see its natural height — otherwise the panel
    // would measure as 0 and the window could never grow
    if (shown) panelEl.style.flex = 'none';
    const barH = bar.offsetHeight;
    // measure the horizontal bar at its natural width: if the window is
    // currently narrower than the content, offsetWidth would report the clipped
    // width and the window could never grow back (left half of the pill cut off)
    let barW = bar.offsetWidth;
    if (mode !== 'side') {
      const prevW = bar.style.width;
      bar.style.width = 'max-content';
      barW = bar.offsetWidth;
      bar.style.width = prevW;
    }
    let targetW;
    if (mode === 'side') {
      // keep the drawer's design width fixed; measuring width:100% against the
      // current window would create a feedback loop that never shrinks it
      targetW = 300;
    } else if (mode === 'bottom' && S.settings && S.settings.docked) {
      // the docked panel fills the window (width:100%), so measuring it would
      // feed its old width back in; base the window on the bar instead. The
      // AppBar band rounds a few px narrower than the bar, so add slack.
      targetW = Math.ceil(barW + padX) + 24;
    } else {
      targetW = Math.ceil(Math.max(barW, shown ? shown.offsetWidth : 0) + padX);
    }
    // in the side drawer the metric list is replaced by the panel: no gap then
    const targetH = Math.ceil(barH + (shown ? (barH > 0 ? 8 : 0) + shown.offsetHeight : 0) + padT + padB);
    await invoke('fit', { w: targetW, h: targetH, panel: !!shown, barH, barW });
    // the platform's logical→physical size chain is not pixel exact (the window
    // can end up a few px larger, leaving a strip of wallpaper visible beside
    // the pill) — compensate once using the measured delta
    const dw = Math.round(window.innerWidth - targetW);
    const dh = Math.round(window.innerHeight - targetH);
    if (Math.abs(dw) > 1 || Math.abs(dh) > 1) {
      await invoke('fit', { w: targetW - dw, h: targetH - dh, panel: !!shown, barH, barW });
    }
    // window settled: restore the shrinkable layout so an undersized window
    // can never let the panel overlap the pill
    if (shown) panelEl.style.flex = '';
    updateHitRegion();
  } catch (e) { console.error('fit failed', e); }
}

/* the window now sits entirely above the taskbar (AppBar), so its whole
   rectangle belongs to us — no hit-region punches are needed anymore */
function updateHitRegion() {}

let panelOpenedAt = 0;

async function togglePanel(force) {
  const open = typeof force === 'boolean' ? force : !S.panel;
  if (!open && S.settingsOpen) closeSettings();
  if (!open && S.trendOpen) resetTrendView();
  const panelEl = el('panel');
  if (!open && S.panel && !panelEl.classList.contains('hidden') && !S.panelClosing) {
    // brief shrink so the close does not feel abrupt (transform only — no
    // alpha, which would trip the DWM premultiplied-alpha artifacts)
    S.panelClosing = true;
    panelEl.classList.add('closing');
    await new Promise(r => setTimeout(r, 120));
    panelEl.classList.remove('closing');
    S.panelClosing = false;
  }
  S.panel = open;
  panelEl.classList.toggle('hidden', !open);
  document.body.classList.toggle('panel-open', open);
  if (open) {
    // a floating alert bubble would sit right where the panel opens
    invoke('close_alert_window').catch(() => {});
    // reserve the space invisibly, resize the window, then reveal — the panel
    // must never be composited against a stale/smaller window (clipped top,
    // half-transparent first frame)
    panelEl.classList.add('pending');
    refreshProcs(true);
    await fit();
    panelEl.classList.remove('pending');
    panelOpenedAt = performance.now();
  } else {
    await fit();
  }
}

async function openSettings() {
  if (!S.panel) {
    S.panel = true;
    el('panel').classList.remove('hidden');
    document.body.classList.add('panel-open');
  }
  resetTrendView();
  S.settingsOpen = true;
  el('panel').classList.add('mode-settings');
  el('settings').classList.remove('hidden');
  syncSettingsUI();
  await fit();
}

function closeSettings() {
  S.settingsOpen = false;
  el('panel').classList.remove('mode-settings');
  el('settings').classList.add('hidden');
  fit();
}

/* ---------- trend view ---------- */

function resetTrendView() {
  S.trendOpen = false;
  el('panel').classList.remove('mode-trends');
  el('trends').classList.add('hidden');
  const b = el('btn-trends');
  if (b) b.classList.remove('on');
}

async function openTrends() {
  const panelEl = el('panel');
  if (!S.panel) {
    S.panel = true;
    panelEl.classList.remove('hidden');
    document.body.classList.add('panel-open');
  }
  if (S.settingsOpen) {
    S.settingsOpen = false;
    el('settings').classList.add('hidden');
    panelEl.classList.remove('mode-settings');
  }
  S.trendOpen = true;
  panelEl.classList.add('mode-trends');
  el('trends').classList.remove('hidden');
  el('btn-trends').classList.add('on');
  if (S.trendWindow > TREND_MS) await loadHistory();
  renderTrends();
  await fit();
  renderTrends();
}

async function closeTrends() {
  resetTrendView();
  await fit();
}

function segSet(id, v) {
  const seg = el(id);
  if (!seg) return;
  seg.querySelectorAll('button').forEach(b => b.classList.toggle('active', b.dataset.v === v));
}
function setSw(id, v) { const n = el(id); if (n) n.checked = !!v; }

function applySettings() {
  const s = S.settings;
  if (!s) return;
  if (s.theme === 'auto') document.documentElement.removeAttribute('data-theme');
  else document.documentElement.dataset.theme = s.theme;
  const accent = ['classic', 'midnight', 'aurora', 'violet', 'sunset'].includes(s.accent) ? s.accent : 'classic';
  document.documentElement.dataset.accent = accent;
  if (typeof window.applyMonitorAccent === 'function') window.applyMonitorAccent(s);
  // resolved appearance: "auto" follows the OS and picks the accent palette
  const osLight = window.matchMedia && window.matchMedia('(prefers-color-scheme: light)').matches;
  const light = s.theme === 'light' || (s.theme !== 'dark' && osLight);
  document.documentElement.dataset.appearance = light ? 'light' : 'dark';
  const mode = normMode(s);
  document.body.classList.toggle('taskbar', mode === 'taskbar');
  document.body.classList.toggle('glass-bar', mode === 'taskbar' && !!s.glassTaskbar);
  document.body.classList.toggle('mode-side', mode === 'side');
  document.body.classList.toggle('dir-left', mode === 'side' && s.sideDir === 'left');
  document.body.classList.toggle('docked', mode === 'bottom' && !s.pos);
  document.body.classList.remove('align-left', 'align-center', 'align-right');
  document.body.classList.add('align-' + (['left', 'center', 'right'].includes(s.align) ? s.align : 'right'));
  const bar = el('bar');
  // the main bar is anchored by the layout (taskbar / appbar / side drawer);
  // only the process manager window is draggable
  bar.removeAttribute('data-tauri-drag-region');
  const gsd = el('grp-sidedir');
  if (gsd) gsd.classList.toggle('hidden', mode !== 'side');
  const ga = el('grp-align');
  if (ga) ga.classList.toggle('hidden', mode === 'side');
  const gtm = el('grp-taskmon');
  if (gtm) gtm.classList.toggle('hidden', mode !== 'taskbar');
  const gg = el('grp-glassbar');
  if (gg) gg.classList.toggle('hidden', mode !== 'taskbar');
  if (mode === 'taskbar') {
    // taskbar stays a compact pill; details live in the click panel
    document.body.classList.add('compact');
    const cap = Array.isArray(s.compactItems) && s.compactItems.length ? s.compactItems : ['cpu', 'mem'];
    ['cpu', 'mem', 'gpu', 'net', 'temp', 'gtemp', 'disk', 'diskio', 'clock'].forEach(id => {
      const sec = el('sec-' + id);
      if (sec) sec.classList.toggle('compact-on', cap.includes(id));
    });
  } else {
    document.body.classList.remove('compact');
  }
  [['cpu', 'Cpu'], ['mem', 'Mem'], ['gpu', 'Gpu'], ['net', 'Net'], ['temp', 'Temp'], ['disk', 'Disk'], ['clock', 'Clock']].forEach(([id, K]) => {
    const sec = el('sec-' + id);
    if (sec) sec.classList.toggle('hidden', s['show' + K] === false);
  });
  if (s.clickThrough && S.panel) togglePanel(false);
}

function syncSettingsUI() {
  const s = S.settings;
  if (!s) return;
  ['Cpu', 'Mem', 'Gpu', 'Net', 'Temp', 'Disk', 'Clock'].forEach(K => {
    const b = el('mod-' + K);
    if (b) b.classList.toggle('on', s['show' + K] !== false);
  });
  const cap = Array.isArray(s.compactItems) ? s.compactItems : ['cpu', 'mem'];
  document.querySelectorAll('.cap-chip').forEach(ch => ch.classList.toggle('on', cap.includes(ch.dataset.m)));
  segSet('seg-interval', String(s.intervalMs));
  // a dragged pill has no active alignment; any align button restores snapping
  segSet('seg-align', s.barX != null ? '' : s.align);
  segSet('seg-theme', s.theme);
  segSet('seg-lang', s.language || 'auto');
  segSet('seg-accent', s.accent || 'classic');
  setSw('sw-caccent', !!s.customAccent);
  const cac = el('inp-accent');
  if (cac && document.activeElement !== cac) cac.value = s.customAccent || '#0A84FF';
  const alpha = Math.round((typeof s.winAlpha === 'number' ? s.winAlpha : 1) * 100);
  const rng = el('rng-alpha');
  if (rng) rng.value = String(alpha);
  setText('alpha-val', alpha + '%');
  segSet('seg-mode', normMode(s));
  segSet('seg-sidedir', s.sideDir || 'right');
  segSet('seg-sidemon', String(s.sideMonitor || 0));
  segSet('seg-taskmon', String(s.taskbarMonitor || 0));
  setSw('sw-glassbar', !!s.glassTaskbar);
  setSw('sw-ct', s.clickThrough);
  setSw('sw-fs', s.hideFullscreen);
  const al = Object.assign({ enabled: false, cpu: 90, mem: 90, temp: 90, gtemp: 85, disk: 10 }, s.alerts || {});
  setSw('sw-alerts', al.enabled);
  setSw('sw-quietfs', al.quietFullscreen);
  const agrid = document.querySelector('.alert-grid');
  if (agrid) agrid.classList.toggle('off', !al.enabled);
  [['al-cpu', 'cpu'], ['al-mem', 'mem'], ['al-temp', 'temp'], ['al-gtemp', 'gtemp'], ['al-disk', 'disk']].forEach(([id, k]) => {
    const n = el(id);
    if (n && document.activeElement !== n) n.value = String(Math.round(al[k]));
  });
  updateMuteUi();
  setSw('sw-autoupdate', s.autoCheckUpdate !== false);
  if (S.appVersion) setText('app-ver', 'v' + S.appVersion);
  else invoke('app_version').then(v => { S.appVersion = v; setText('app-ver', 'v' + v); renderUpdateUi(); }).catch(() => {});
  if (S.portable == null) invoke('is_portable_build').then(v => { S.portable = !!v; renderUpdateUi(); }).catch(() => {});
  renderUpdateUi();
  invoke('get_autostart').then(v => setSw('sw-auto', v)).catch(() => {});
  const tsrc = S.last && S.last.temps ? (S.last.temps.source || '') : '';
  setText('temp-src', tr(tsrc || '不可用（无热区传感器）'));
  invoke('get_net_interfaces').then(list => {
    const sel = el('sel-iface');
    if (!sel) return;
    const cur = S.settings.netIface || '';
    sel.innerHTML = '<option value="">' + tr('自动（排除虚拟网卡）') + '</option>' +
      list.map(n => `<option value="${esc(n)}">${esc(n)}</option>`).join('');
    sel.value = list.includes(cur) ? cur : '';
  }).catch(() => {});
  const memSub = el('p-mem-sub');
  if (memSub) memSub.title = tr('含系统缓存，与任务管理器“使用中”口径一致');
}

function commit() {
  invoke('set_settings', { settings: S.settings }).catch(e => console.error('set_settings', e));
}

/* ---------- updates ---------- */

const RELEASES_URL = 'https://github.com/emberyne/monitorbar/releases/latest';

function updateErrText(e) {
  const raw = String((e && e.message) || e || '').trim();
  return raw ? tr(raw) : tr('未知错误');
}

function refitAfterUpdateUi() {
  if (S.panel) fit();
}

function renderUpdateUi() {
  const info = S.updateInfo;
  const portable = !!(info && info.portable);
  const downloading = S.updatePhase === 'downloading';
  const installing = S.updatePhase === 'installing';
  const busy = S.updateChecking || S.updateInstalling || downloading || installing;

  const setBtn = el('btn-settings');
  if (setBtn) setBtn.classList.toggle('has-update', !!info);
  const banner = el('update-banner');
  if (banner) banner.classList.toggle('hidden', !info);
  if (info) setText('update-banner-ver', 'v' + info.version);
  if (S.portable != null) setText('app-edition', tr(S.portable ? '绿色版' : '安装版'));

  const btnCheck = el('btn-update');
  if (btnCheck) {
    btnCheck.disabled = busy;
    btnCheck.textContent = tr(S.updateChecking ? '检查中…' : '检查更新');
  }
  const btnInstall = el('btn-install');
  if (btnInstall) {
    btnInstall.classList.toggle('hidden', !info && !downloading && !installing);
    btnInstall.disabled = downloading || installing;
    btnInstall.classList.toggle('on', !busy && !!info && !portable);
    if (installing) btnInstall.textContent = tr('正在安装…');
    else if (downloading) {
      btnInstall.textContent = S.updatePercent == null
        ? tr('下载中…')
        : tr('下载中 {p}%', { p: Math.round(S.updatePercent) });
    } else btnInstall.textContent = tr(portable ? '前往下载' : '下载并安装');
  }

  let msgText;
  let msgErr = false;
  if (installing) {
    msgText = tr('正在安装更新，MonitorBar 会自动重启…');
  } else if (downloading) {
    msgText = S.updatePercent == null
      ? tr('正在下载更新…')
      : tr('正在下载更新 {p}%…', { p: Math.round(S.updatePercent) });
  } else if (S.updateError) {
    msgText = tr(S.updateError.kind === 'install' ? '更新失败：{e}' : '检查失败：{e}', { e: tr(S.updateError.message) });
    msgErr = true;
  } else if (S.updateChecking) {
    msgText = tr('正在检查…');
  } else if (info) {
    msgText = portable
      ? tr('发现新版本 v{v}（绿色版请手动下载替换）', { v: info.version })
      : tr('发现新版本 v{v}', { v: info.version });
  } else if (S.updateChecked && S.appVersion) {
    msgText = tr('已是最新版本（v{v}）', { v: S.appVersion });
  } else if (S.settings && S.settings.autoCheckUpdate === false) {
    msgText = tr('自动检查已关闭，可手动检查更新。');
  } else {
    msgText = tr('启动时自动检查更新（每 24 小时最多一次）。');
  }
  const msg = el('update-msg');
  if (msg) {
    msg.textContent = msgText;
    msg.classList.toggle('err', msgErr);
  }

  const notes = el('update-notes');
  if (notes) {
    const showNotes = !!info && !!info.notes && !S.updateError && !S.updateChecking && !downloading && !installing;
    notes.classList.toggle('hidden', !showNotes);
    if (showNotes) notes.textContent = info.notes;
  }

  const prog = el('update-progress');
  if (prog) {
    prog.classList.toggle('hidden', !downloading && !installing);
    prog.classList.toggle('indeterminate', (downloading && S.updatePercent == null) || installing);
    const fill = el('update-progress-fill');
    if (fill) fill.style.width = (S.updatePercent == null ? 0 : Math.max(0, Math.min(100, S.updatePercent))) + '%';
  }
  const sw = el('sw-autoupdate');
  if (sw && S.settings) sw.checked = S.settings.autoCheckUpdate !== false;
}

async function checkUpdate(manual) {
  if (S.updateChecking || S.updateInstalling || S.updatePhase) return;
  if (manual) {
    S.updateError = null;
    S.updateChecking = true;
    renderUpdateUi();
    refitAfterUpdateUi();
  } else {
    S.updateChecking = true;
  }
  try {
    const info = await invoke(manual ? 'check_update' : 'auto_check_update');
    S.updateChecking = false;
    if (info) {
      S.updateInfo = info;
      S.updateError = null;
      S.updateChecked = false;
    } else if (manual) {
      S.updateInfo = null;
      S.updateChecked = true;
    }
    renderUpdateUi();
    refitAfterUpdateUi();
  } catch (e) {
    S.updateChecking = false;
    if (manual) {
      S.updateError = { kind: 'check', message: updateErrText(e) };
      S.updateChecked = false;
    }
    renderUpdateUi();
    refitAfterUpdateUi();
  }
}

async function installUpdate() {
  const info = S.updateInfo;
  if (!info || S.updateInstalling || S.updatePhase) return;
  if (info.portable || S.portable) {
    invoke('open_external', { url: RELEASES_URL }).catch(() => {});
    return;
  }
  S.updateInstalling = true;
  S.updatePhase = 'downloading';
  S.updatePercent = null;
  S.updateError = null;
  renderUpdateUi();
  refitAfterUpdateUi();
  try {
    await invoke('install_update');
    S.updatePhase = 'installing';
    S.updatePercent = 100;
    renderUpdateUi();
  } catch (e) {
    S.updateInstalling = false;
    S.updatePhase = '';
    S.updatePercent = null;
    S.updateError = { kind: 'install', message: updateErrText(e) };
    renderUpdateUi();
    refitAfterUpdateUi();
  }
}

/* ---------- events ---------- */

function wireEvents() {
  const bar = el('bar');
  let downPos = null;
  let downWin = null;
  // taskbar mode: drag the pill horizontally along the taskbar. The backend
  // clamps to the selected taskbar and persists on release.
  let drag = null;
  let suppressClick = 0;

  async function dragPump() {
    const d = drag;
    if (!d || d.busy || d.target == null) return;
    const x = d.target;
    d.target = null;
    d.busy = true;
    try { await invoke('drag_bar_to', { x }); } catch (_) { /* ignore */ }
    d.busy = false;
    if (drag === d && d.target != null) requestAnimationFrame(dragPump);
  }

  bar.addEventListener('pointerdown', e => {
    downPos = [e.clientX, e.clientY];
    downWin = [window.screenX, window.screenY];
    if (e.button !== 0) return;
    const mode = S.settings ? normMode(S.settings) : 'taskbar';
    if (mode !== 'taskbar' || S.panel || S.settingsOpen) return;
    if (S.settings && S.settings.clickThrough) return;
    drag = { id: e.pointerId, grabDX: e.clientX, startScreenX: e.screenX, moved: false, target: null, busy: false };
    try { bar.setPointerCapture(e.pointerId); } catch (_) { /* synthetic events */ }
  });

  bar.addEventListener('pointermove', e => {
    if (!drag || e.pointerId !== drag.id) return;
    if (!drag.moved) {
      if (Math.abs(e.screenX - drag.startScreenX) < 4) return;
      drag.moved = true;
      document.body.classList.add('bar-dragging');
    }
    drag.target = e.screenX - drag.grabDX;
    requestAnimationFrame(dragPump);
  });

  const finishDrag = async e => {
    if (!drag || (e && e.pointerId !== drag.id)) return;
    const d = drag;
    drag = null;
    document.body.classList.remove('bar-dragging');
    try { bar.releasePointerCapture(d.id); } catch (_) { /* ignore */ }
    if (!d.moved) return;
    // a drag must not leave gesture state behind for the next click
    downPos = null;
    downWin = null;
    suppressClick = performance.now() + 350;
    if (d.target != null) {
      try { await invoke('drag_bar_to', { x: d.target }); } catch (_) { /* ignore */ }
    }
    invoke('end_bar_drag').catch(() => {});
  };
  bar.addEventListener('pointerup', finishDrag);
  bar.addEventListener('pointercancel', finishDrag);

  bar.addEventListener('click', e => {
    // consume this gesture's pointerdown state: a stale one must never
    // suppress a later click (or misfire after a drag)
    const dp = downPos, dw = downWin;
    downPos = null;
    downWin = null;
    if (performance.now() < suppressClick) return;
    // a drag (client movement or the window itself moved) must NOT toggle the panel
    if (dp && Math.hypot(e.clientX - dp[0], e.clientY - dp[1]) > 5) return;
    if (dw && (Math.abs(window.screenX - dw[0]) > 2 || Math.abs(window.screenY - dw[1]) > 2)) return;
    togglePanel();
  });
  bar.addEventListener('contextmenu', async e => {
    e.preventDefault();
    try {
      await invoke('popup_menu');
    } catch (err) {
      await openSettings();
    }
  });
  window.addEventListener('contextmenu', e => e.preventDefault());

  el('btn-close').addEventListener('click', () => togglePanel(false));
  el('btn-settings').addEventListener('click', openSettings);
  el('update-banner').addEventListener('click', () => {
    openSettings().then(() => {
      const grp = el('grp-update');
      if (grp && grp.scrollIntoView) grp.scrollIntoView({ block: 'center', behavior: 'smooth' });
    }).catch(() => {});
  });
  el('btn-trends').addEventListener('click', () => {
    if (S.trendOpen) closeTrends();
    else openTrends();
  });
  el('seg-trend').addEventListener('click', async e => {
    const btn = e.target.closest('button');
    if (!btn) return;
    S.trendWindow = +btn.dataset.v;
    segSet('seg-trend', btn.dataset.v);
    if (S.trendWindow > TREND_MS && Date.now() - S.histAt > 30000) await loadHistory();
    renderTrends();
  });
  ['chart-tr-cpu', 'chart-tr-mem', 'chart-tr-gpu', 'chart-tr-temp'].forEach(id => {
    const cv = el(id);
    if (!cv) return;
    let raf = 0;
    cv.addEventListener('pointermove', e => {
      const r = cv.getBoundingClientRect();
      cv.__hoverX = e.clientX - r.left;
      if (!raf) raf = requestAnimationFrame(() => { raf = 0; if (S.trendOpen) renderTrends(); });
    });
    cv.addEventListener('pointerleave', () => {
      cv.__hoverX = null;
      if (!raf) raf = requestAnimationFrame(() => { raf = 0; if (S.trendOpen) renderTrends(); });
    });
  });
  el('alert-banner').addEventListener('click', e => {
    if (e.target.closest('.ab-close')) {
      S.alertBannerMuted = true;
      renderAlertUi();
    }
  });
  el('card-alertlog').addEventListener('click', e => {
    if (!e.target.closest('#btn-alertlog-clear')) return;
    S.settings.alertLog = [];
    commit();
    renderAlertHistory();
  });
  el('btn-procs').addEventListener('click', () => {
    invoke('open_procs_window').catch(() => {});
  });
  el('btn-back').addEventListener('click', closeSettings);
  el('btn-reset').addEventListener('click', () => invoke('reset_position_cmd').catch(() => {}));

  el('seg-proc').addEventListener('click', e => {
    const btn = e.target.closest('button');
    if (!btn) return;
    S.procTab = btn.dataset.v;
    segSet('seg-proc', S.procTab);
    renderProcs();
  });

  el('settings').addEventListener('click', e => {
    const lhmBtn = e.target.closest('#btn-lhm');
    if (lhmBtn) {
      invoke('open_url', { url: 'https://github.com/LibreHardwareMonitor/LibreHardwareMonitor/releases' }).catch(() => {});
      return;
    }
    const updBtn = e.target.closest('#btn-update');
    if (updBtn) {
      checkUpdate(true);
      return;
    }
    const installBtn = e.target.closest('#btn-install');
    if (installBtn) {
      installUpdate();
      return;
    }
    const muteBtn = e.target.closest('#btn-mute');
    if (muteBtn) {
      S.muteUntil = S.muteUntil > Date.now() ? 0 : Date.now() + 3600000;
      updateMuteUi();
      return;
    }
    const capChip = e.target.closest('.cap-chip');
    if (capChip) {
      const m = capChip.dataset.m;
      let cap = Array.isArray(S.settings.compactItems) ? S.settings.compactItems.slice() : ['cpu', 'mem'];
      if (cap.includes(m)) cap = cap.filter(x => x !== m);
      else cap.push(m);
      if (!cap.length) cap = ['cpu'];
      S.settings.compactItems = cap;
      capChip.classList.toggle('on', cap.includes(m));
      commit();
      return;
    }
    const chip = e.target.closest('.chip');
    if (chip) {
      const K = chip.id.replace('mod-', '');
      S.settings['show' + K] = S.settings['show' + K] === false;
      chip.classList.toggle('on', S.settings['show' + K] !== false);
      commit();
      return;
    }    const btn = e.target.closest('.seg button');
    if (btn) {
      const seg = btn.parentElement;
      const v = btn.dataset.v;
      if (seg.id === 'seg-align') {
        // snapping is a backend action: it also clears a manual drag position
        segSet(seg.id, v);
        invoke('set_bar_align', { align: v }).catch(() => {});
        return;
      }
      if (seg.id === 'seg-interval') S.settings.intervalMs = +v;
      else if (seg.id === 'seg-theme') S.settings.theme = v;
      else if (seg.id === 'seg-lang') S.settings.language = v;
      else if (seg.id === 'seg-accent') S.settings.accent = v;
      else if (seg.id === 'seg-mode') {
        S.settings.mode = v;
        S.settings.docked = v === 'bottom';
        if (v !== 'bottom') S.settings.pos = null;
        segSet(seg.id, v);
        commit();
        if (S.settingsOpen) closeSettings();
        return;
      } else if (seg.id === 'seg-sidedir') {
        S.settings.sideDir = v;
      } else if (seg.id === 'seg-sidemon') {
        S.settings.sideMonitor = +v;
      } else if (seg.id === 'seg-taskmon') {
        S.settings.taskbarMonitor = +v;
      } else return;
      segSet(seg.id, v);
      commit();
    }
  });

  el('settings').addEventListener('input', e => {
    if (e.target.id === 'inp-accent') {
      S.settings.customAccent = e.target.value;
      const sw = el('sw-caccent');
      if (sw && !sw.checked) sw.checked = true;
      applySettings();
      cacheColors();
      return;
    }
    if (e.target.id !== 'rng-alpha') return;
    const v = +e.target.value;
    setText('alpha-val', v + '%');
    S.settings.winAlpha = v / 100;
    // live preview; the release event below persists the value
    if (performance.now() - (S.alphaPreviewAt || 0) > 50) {
      S.alphaPreviewAt = performance.now();
      invoke('set_win_alpha', { alpha: S.settings.winAlpha }).catch(() => {});
    }
  });

  el('settings').addEventListener('change', e => {
    const t = e.target;
if (t.id === 'sw-ct') { S.settings.clickThrough = t.checked; commit(); }
    else if (t.id === 'sw-fs') { S.settings.hideFullscreen = t.checked; commit(); }
    else if (t.id === 'sw-glassbar') { S.settings.glassTaskbar = t.checked; commit(); }
    else if (t.id === 'sel-iface') { S.settings.netIface = t.value || null; commit(); }
    else if (t.id === 'rng-alpha') {
      S.settings.winAlpha = +t.value / 100;
      invoke('set_win_alpha', { alpha: S.settings.winAlpha }).catch(() => {});
      commit();
    }
    else if (t.id === 'sw-auto') {
      invoke('set_autostart', { enable: t.checked }).catch(() => { t.checked = !t.checked; });
    }
    else if (t.id === 'sw-alerts') {
      S.settings.alerts = Object.assign({ cpu: 90, mem: 90, temp: 90, gtemp: 85, disk: 10 }, S.settings.alerts || {});
      S.settings.alerts.enabled = t.checked;
      const grid = document.querySelector('.alert-grid');
      if (grid) grid.classList.toggle('off', !t.checked);
      commit();
    }
    else if (t.id === 'sw-quietfs') {
      S.settings.alerts = Object.assign({ enabled: false }, S.settings.alerts || {});
      S.settings.alerts.quietFullscreen = t.checked;
      commit();
    }
    else if (t.id.startsWith('al-')) {
      const key = t.id.slice(3);
      const bounds = { cpu: [1, 100], mem: [1, 100], temp: [30, 110], gtemp: [30, 110], disk: [1, 50] }[key];
      if (!bounds) return;
      let v = Math.round(Number(t.value));
      if (!isFinite(v)) v = bounds[0];
      v = Math.max(bounds[0], Math.min(bounds[1], v));
      t.value = String(v);
      S.settings.alerts = Object.assign({ enabled: false }, S.settings.alerts || {});
      S.settings.alerts[key] = v;
      commit();
    }
    else if (t.id === 'inp-accent') {
      S.settings.customAccent = t.value;
      const sw = el('sw-caccent');
      if (sw) sw.checked = true;
      commit();
    }
    else if (t.id === 'sw-caccent') {
      if (t.checked) S.settings.customAccent = (el('inp-accent').value || '#0A84FF');
      else S.settings.customAccent = null;
      commit();
    }
    else if (t.id === 'sw-autoupdate') {
      S.settings.autoCheckUpdate = t.checked;
      commit();
      renderUpdateUi();
      if (t.checked) setTimeout(() => { checkUpdate(false); }, 300);
    }
  });
  window.addEventListener('keydown', e => {
    if (e.key === 'Escape') {
      if (S.settingsOpen) closeSettings();
      else if (S.trendOpen) closeTrends();
      else if (S.panel) togglePanel(false);
    }
  });
  window.addEventListener('blur', () => {
    if (!S.panel) return;
    if (window.__holdPanel) return; // debug hold
    if (performance.now() - panelOpenedAt < 1400) return; // focus churn right after opening
    setTimeout(async () => {
      if (!S.panel) return;
      if (performance.now() - panelOpenedAt < 1400) return;
      // ignore transient blur (debugger attach, compositor hiccups): only close
      // when the OS window really lost focus
      try {
        if (await invoke('is_focused')) return;
        // clicking the taskbar / tray / start menu must not close the panel
        if (await invoke('fg_is_taskbar_like')) return;
      } catch (e) {
        return;
      }
      if (S.panel) togglePanel(false);
    }, 180);
  });

  if (window.matchMedia) {
    try {
      window.matchMedia('(prefers-color-scheme: dark)').addEventListener('change', () => {
        if (S.settings && S.settings.theme === 'auto') applySettings();
        cacheColors();
      });
    } catch (e) { /* older engine */ }
  }

  // debug hooks (used by automated checks; harmless in production)
  window.__toggle = togglePanel;
  window.__openSettings = openSettings;
  window.__state = S;
}

/* ---------- init ---------- */

(async function init() {
  try {
    if (!T || !T.event) {
      document.body.classList.add('ready');
      return;
    }
    S.settings = await invoke('get_settings');
    applyLanguage();
    applySettings();
    buildCores();
    cacheColors();
    renderAlertHistory();
    updateMuteUi();
    wireEvents();
    await T.event.listen('metrics', e => onMetrics(e.payload));
    await T.event.listen('refit', () => { fit(); });
    await T.event.listen('settings', e => {
      S.settings = e.payload;
      applyLanguage();
      applySettings();
      cacheColors();
      if (S.settingsOpen) syncSettingsUI();
      renderAlertHistory();
      fit();
    });
    window.addEventListener('languagechange', () => {
      if (!S.settings) return;
      if (S.settingsOpen) syncSettingsUI();
      renderAlertHistory();
      updateMuteUi();
      renderUpdateUi();
      if (S.trendOpen) renderTrends();
      renderProcs();
      const rows = el('disk-rows');
      if (rows) rows.__sig = '';
      if (S.last) renderDisks(S.last.disks || []);
      const host = el('p-host');
      if (host && (host.textContent === '此电脑' || host.textContent === 'This PC')) {
        setText('p-host', I18N.t('此电脑'));
      }
    });
    // clicking the alert bubble opens the detail panel
    await T.event.listen('update-progress', e => {
      const p = e.payload || {};
      const was = S.updatePhase;
      if (p.phase === 'installing') {
        S.updatePhase = 'installing';
        S.updatePercent = 100;
      } else if (p.phase === 'downloading') {
        S.updatePhase = 'downloading';
        S.updatePercent = typeof p.percent === 'number' ? p.percent : null;
      } else return;
      renderUpdateUi();
      if (was !== S.updatePhase) refitAfterUpdateUi();
    });
    await T.event.listen('open-panel', () => {
      S.settingsOpen = false;
      resetTrendView();
      el('panel').classList.remove('mode-settings');
      el('settings').classList.add('hidden');
      togglePanel(true);
    });
    // tray menu → Settings
    await T.event.listen('open-settings', () => {
      openSettings();
    });
    await T.event.listen('hotkey-panel', e => {
      if (e.payload) togglePanel(true);
      else togglePanel();
    });
    await T.event.listen('hotkey-procs', () => {
      invoke('open_procs_window').catch(() => {});
    });
    invoke('app_version').then(v => {
      S.appVersion = v;
      setText('app-ver', 'v' + v);
      renderUpdateUi();
    }).catch(() => {});
    invoke('is_portable_build').then(v => {
      S.portable = !!v;
      renderUpdateUi();
    }).catch(() => {});
    // size/position while still hidden, so a persisted drag position never
    // flashes at the wrong spot before the first fit
    await fit();
    await invoke('ready');
    document.body.classList.add('ready');
    if (document.fonts && document.fonts.ready) document.fonts.ready.then(() => fit());
    setInterval(() => { if (S.panel && !S.settingsOpen) refreshProcs(); }, 3000);
    // automatic update check: shortly after startup, then periodically (the
    // backend throttles actual requests to at most once per 24 h)
    setTimeout(() => { checkUpdate(false); }, 6000);
    setInterval(() => { checkUpdate(false); }, 6 * 60 * 60 * 1000);
    invoke('get_host').then(h => {
      setText('p-host', h.hostname || tr('此电脑'));
      setText('p-os', h.os || '');
    }).catch(() => {});
  } catch (e) {
    window.__initError = String((e && e.stack) || e);
    console.error('init failed', e);
    document.body.classList.add('ready');
  }
})();
