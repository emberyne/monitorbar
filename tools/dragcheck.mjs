/* One-off check for taskbar-pill dragging (v1.4.3). */
const PORT = 9223;
const api = 'window.__TAURI__.core';

const targets = await (await fetch(`http://127.0.0.1:${PORT}/json/list`)).json();
const page = targets.find(t => t.title === 'MonitorBar');
if (!page) throw new Error('main window not found');
const ws = new WebSocket(page.webSocketDebuggerUrl);
await new Promise((res, rej) => { ws.onopen = res; ws.onerror = rej; });
let seq = 0;
const pending = new Map();
const errors = [];
ws.onmessage = e => {
  const m = JSON.parse(e.data);
  if (m.id && pending.has(m.id)) {
    const p = pending.get(m.id);
    pending.delete(m.id);
    m.error ? p.reject(new Error(m.error.message)) : p.resolve(m.result);
  } else if (m.method === 'Runtime.exceptionThrown') {
    errors.push(m.params.exceptionDetails.text);
  }
};
const send = (method, params = {}) => new Promise((resolve, reject) => {
  const id = ++seq;
  pending.set(id, { resolve, reject });
  ws.send(JSON.stringify({ id, method, params }));
});
await send('Runtime.enable');
const ev = async expr => {
  const r = await send('Runtime.evaluate', { expression: expr, awaitPromise: true, returnByValue: true });
  if (r.exceptionDetails) throw new Error(r.exceptionDetails.text + ' ' + (r.exceptionDetails.exception?.description || ''));
  return r.result.value;
};

// normalize to right alignment (clears any previous manual x)
await ev(`(async()=>{ await ${api}.invoke('set_bar_align',{align:'right'}); return true; })()`);
await new Promise(r => setTimeout(r, 500));

const base = await ev(`(() => {
  const b = document.getElementById('bar').getBoundingClientRect();
  return { x: screenX, barLeft: b.left, barW: b.width, barX: S.settings.barX };
})()`);

const result = await ev(`(async () => {
  const bar = document.getElementById('bar');
  const b = bar.getBoundingClientRect();
  const grabDX = b.left + Math.min(80, b.width / 2);
  const grabY = b.top + b.height / 2;
  const startScreen = screenX + grabDX;
  const opt = (extra) => Object.assign({ bubbles: true, cancelable: true, button: 0, pointerId: 7, clientY: grabY }, extra);
  bar.dispatchEvent(new PointerEvent('pointerdown', opt({ clientX: grabDX, screenX: startScreen })));
  for (let i = 1; i <= 6; i++) {
    bar.dispatchEvent(new PointerEvent('pointermove', opt({ clientX: grabDX - i * 20, screenX: startScreen - i * 20 })));
    await new Promise(r => setTimeout(r, 35));
  }
  bar.dispatchEvent(new PointerEvent('pointerup', opt({ clientX: grabDX - 120, screenX: startScreen - 120 })));
  await new Promise(r => setTimeout(r, 700));
  return { x: screenX, barX: S.settings.barX, dragging: document.body.classList.contains('bar-dragging') };
})()`);

// panel must not move the pill
const panel = await ev(`(async () => {
  const before = screenX + document.getElementById('bar').getBoundingClientRect().left;
  await togglePanel(true);
  await new Promise(r => setTimeout(r, 1000));
  const after = screenX + document.getElementById('bar').getBoundingClientRect().left;
  const w = innerWidth;
  await togglePanel(false);
  await new Promise(r => setTimeout(r, 700));
  const closed = screenX + document.getElementById('bar').getBoundingClientRect().left;
  return { before, after, closed, panelW: w };
})()`);

// plain click still opens the panel
const click = await ev(`(async () => {
  document.getElementById('bar').click();
  await new Promise(r => setTimeout(r, 500));
  const opened = S.panel;
  await togglePanel(false);
  return opened;
})()`);

// align button restores snapping and clears the manual x
const snap = await ev(`(async () => {
  await ${api}.invoke('set_bar_align',{align:'center'});
  await new Promise(r => setTimeout(r, 700));
  return { barX: S.settings.barX, align: S.settings.align, x: screenX, w: innerWidth };
})()`);

console.log(JSON.stringify({ base, drag: result, panel, clickOpened: click, snap, errors }, null, 2));
ws.close();
