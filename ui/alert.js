'use strict';
/* Floating alert bubble: shows the latest threshold alert, auto-hides. */

const T = window.__TAURI__;
const invoke = T && T.core ? T.core.invoke : (async () => {});

let hideTimer = null;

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
}

function render(p) {
  if (!p) return;
  const card = document.getElementById('alert');
  card.dataset.level = p.level === 'crit' ? 'crit' : 'warn';
  document.getElementById('al-title').textContent = p.title || '提醒';
  document.getElementById('al-body').textContent = p.body || '';
  const reading = document.getElementById('al-reading');
  if (p.value) {
    document.getElementById('al-value').textContent = p.value;
    document.getElementById('al-note').textContent = p.note || '';
    reading.classList.remove('hidden');
  } else {
    reading.classList.add('hidden');
  }
  scheduleClose(6000);
}

function hide() {
  clearTimeout(hideTimer);
  invoke('close_alert_window').catch(() => {});
}

function scheduleClose(ms) {
  clearTimeout(hideTimer);
  hideTimer = setTimeout(hide, ms);
}

async function boot() {
  try {
    applyTheme(await invoke('get_settings'));
  } catch (e) { /* keep defaults */ }
  try {
    const p = await invoke('get_alert');
    if (p) render(p);
  } catch (e) { /* window is closing */ }
  if (T && T.event) {
    T.event.listen('alert', e => render(e.payload)).catch(() => {});
    T.event.listen('settings', e => applyTheme(e.payload)).catch(() => {});
  }
  if (window.matchMedia) {
    try {
      window.matchMedia('(prefers-color-scheme: dark)').addEventListener('change', () => {
        if (lastThemeSettings && lastThemeSettings.theme === 'auto') applyTheme(lastThemeSettings);
      });
    } catch (_) { /* older engine */ }
  }
}

document.getElementById('alert').addEventListener('click', e => {
  if (e.target.closest('#al-close')) {
    hide();
    return;
  }
  invoke('open_panel_from_alert').catch(() => hide());
});
document.addEventListener('keydown', e => {
  if (e.key === 'Escape') hide();
});

boot();
