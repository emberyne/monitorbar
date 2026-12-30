/* Drives the MonitorBar webview over CDP: opens the panel/settings, checks for
   JS errors, captures screenshots. Usage:
     node tools/cdp.mjs <command> [outfile]
   commands: panel | settings | bar | errors
*/
import fs from 'node:fs';
import path from 'node:path';

const PORT = 9223;
const cmd = process.argv[2] || 'panel';
const out = process.argv[3] || path.join(process.cwd(), 'tools', `shot-${cmd}.png`);

const sleep = ms => new Promise(r => setTimeout(r, ms));

const targets = await (await fetch(`http://127.0.0.1:${PORT}/json/list`)).json();
const page = targets.find(t => t.type === 'page');
if (!page) { console.error('no page target', targets); process.exit(1); }

const ws = new WebSocket(page.webSocketDebuggerUrl);
let seq = 0;
const pending = new Map();
const errors = [];
const consoleMsgs = [];

function send(method, params = {}) {
  return new Promise((resolve, reject) => {
    const id = ++seq;
    pending.set(id, { resolve, reject });
    ws.send(JSON.stringify({ id, method, params }));
  });
}

ws.onmessage = ev => {
  const m = JSON.parse(ev.data);
  if (m.id && pending.has(m.id)) {
    const { resolve, reject } = pending.get(m.id);
    pending.delete(m.id);
    if (m.error) reject(new Error(m.error.message));
    else resolve(m.result);
    return;
  }
  if (m.method === 'Runtime.exceptionThrown') {
    const d = m.params.exceptionDetails;
    errors.push(
      (d.exception?.description || d.text) +
      (d.stackTrace ? '\n  at ' + d.stackTrace.callFrames.slice(0, 4).map(f => `${f.functionName}@${f.url}:${f.lineNumber}`).join(' | ') : '')
    );
  }
  if (m.method === 'Runtime.consoleAPICalled' && (m.params.type === 'error' || m.params.type === 'warning')) {
    consoleMsgs.push(m.params.type + ': ' + (m.params.args || []).map(a => a.value ?? a.description ?? '').join(' '));
  }
};

await new Promise((r, j) => { ws.onopen = r; ws.onerror = j; });
await send('Runtime.enable');
await send('Page.enable');

const evalJs = async expression => {
  const r = await send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true });
  return r.result.value;
};

try {
  if (cmd === 'panel') {
    await evalJs('window.__toggle(true)');
    await sleep(900);
  } else if (cmd === 'settings') {
    await evalJs('window.__openSettings()');
    await sleep(900);
  } else if (cmd === 'errors') {
    await sleep(200);
  } else {
    await sleep(200);
  }
  const initErr = await evalJs('window.__initError || null');
  const unhandled = await evalJs('window.__unhandled || []');
  const tickMs = await evalJs('window.__state ? window.__state.lastTickMs : -1');
  const last = await evalJs('window.__state && window.__state.last ? JSON.stringify(window.__state.last).slice(0, 600) : null');
  const shot = await send('Page.captureScreenshot', { format: 'png' });
  fs.writeFileSync(out, Buffer.from(shot.data, 'base64'));
  console.log(JSON.stringify({ ok: true, initErr, unhandled, tickMs, lastSample: last, errors, consoleMsgs, shot: out }, null, 2));
} catch (e) {
  console.error('CDP FAILED:', e.message);
  if (errors.length) console.error('page errors:', errors);
  process.exitCode = 1;
} finally {
  ws.close();
}
