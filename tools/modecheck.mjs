/* One-off mode-switch timing check: records geometry changes every 25 ms. */
const PORT = 9223;
const sleep = ms => new Promise(r => setTimeout(r, ms));
const targets = await (await fetch('http://127.0.0.1:' + PORT + '/json/list')).json();
const page = targets.find(t => t.title === 'MonitorBar');
const ws = new WebSocket(page.webSocketDebuggerUrl);
await new Promise((res, rej) => { ws.onopen = res; ws.onerror = rej; });
let seq = 0;
const pending = new Map();
ws.onmessage = e => {
  const m = JSON.parse(e.data);
  if (m.id && pending.has(m.id)) {
    const p = pending.get(m.id);
    pending.delete(m.id);
    p.resolve(m.result);
  }
};
const send = (method, params = {}) => new Promise(resolve => {
  const id = ++seq;
  pending.set(id, { resolve });
  ws.send(JSON.stringify({ id, method, params }));
});
const ev = async expr => (await send('Runtime.evaluate', { expression: expr, awaitPromise: true, returnByValue: true })).result.value;

async function transition(label, patch) {
  const t0 = Date.now();
  await ev(`(async () => {
    const s = await window.__TAURI__.core.invoke('get_settings');
    Object.assign(s, ${JSON.stringify(patch)});
    await window.__TAURI__.core.invoke('set_settings', { settings: s });
    return true;
  })()`);
  const out = [];
  let last = '';
  for (let i = 0; i < 44; i++) {
    const st = await ev(`(() => ({ w: innerWidth, h: innerHeight, x: screenX, y: screenY, c: document.body.className }))()`);
    const key = st.w + 'x' + st.h + '@' + st.x + ',' + st.y + ' ' + st.c;
    if (key !== last) {
      out.push({ ms: Date.now() - t0, ...st });
      last = key;
    }
    await sleep(25);
  }
  return { label, start: new Date(t0).toISOString().slice(11, 23), steps: out };
}

const result = [];
result.push(await transition('taskbar → side', { mode: 'side', sideDir: 'right', sideMonitor: 0 }));
result.push(await transition('side → bottom', { mode: 'bottom', docked: true, pos: null }));
result.push(await transition('bottom → taskbar', { mode: 'taskbar', docked: false, pos: null }));
console.log(JSON.stringify(result, null, 2));
ws.close();
