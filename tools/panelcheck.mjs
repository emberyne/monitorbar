/* One-off: bottom strip panel open/close geometry (requires CDP on 9223). */
const sleep = ms => new Promise(r => setTimeout(r, ms));
const targets = await (await fetch('http://127.0.0.1:9223/json/list')).json();
const page = targets.find(t => t.title === 'MonitorBar');
const ws = new WebSocket(page.webSocketDebuggerUrl);
await new Promise((res, rej) => { ws.onopen = res; ws.onerror = rej; });
let seq = 0;
const pending = new Map();
ws.onmessage = e => {
  const m = JSON.parse(e.data);
  if (m.id && pending.has(m.id)) { pending.get(m.id)(m.result); pending.delete(m.id); }
};
const send = (method, params = {}) => new Promise(resolve => {
  const id = ++seq; pending.set(id, resolve);
  ws.send(JSON.stringify({ id, method, params }));
});
const ev = async expr => (await send('Runtime.evaluate', { expression: expr, awaitPromise: true, returnByValue: true })).result.value;
const geom = () => ev(`({ w: innerWidth, h: innerHeight, x: screenX, y: screenY })`);

await ev(`(async () => {
  const s = await window.__TAURI__.core.invoke('get_settings');
  Object.assign(s, { mode: 'bottom', docked: true, pos: null });
  await window.__TAURI__.core.invoke('set_settings', { settings: s });
})()`);
await sleep(1500);
const strip = await geom();
await ev(`togglePanel(true)`);
await sleep(1200);
const open = await geom();
await ev(`togglePanel(false)`);
await sleep(1200);
const closed = await geom();
console.log(JSON.stringify({ strip, open, closed }, null, 2));
ws.close();
