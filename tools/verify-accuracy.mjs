/* Accuracy verification: compares MonitorBar's live numbers against
   Windows' own counters.
   Usage:  node tools/verify-accuracy.mjs [cdp-port]
   Requirements: MonitorBar running as a debug build with
   WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9223
*/
import { exec, execSync } from 'node:child_process';

const PORT = process.argv[2] || '9223';
const sleep = ms => new Promise(r => setTimeout(r, ms));

async function connect() {
  const targets = await (await fetch(`http://127.0.0.1:${PORT}/json/list`)).json();
  // the main bar page (not the process-manager window)
  const page = targets.find(t => t.type === 'page' && !/procs\.html/.test(t.url));
  if (!page) throw new Error('no page target');
  const ws = new WebSocket(page.webSocketDebuggerUrl);
  let seq = 0; const pend = new Map();
  const send = (m, p) => new Promise(r => { const i = ++seq; pend.set(i, r); ws.send(JSON.stringify({ id: i, method: m, params: p || {} })); });
  ws.onmessage = e => { const m = JSON.parse(e.data); if (m.id && pend.has(m.id)) { pend.get(m.id)(m.result); pend.delete(m.id); } };
  await new Promise(r => ws.onopen = r);
  await send('Runtime.enable');
  return { ws, ev: async x => (await send('Runtime.evaluate', { expression: x, returnByValue: true, awaitPromise: true })).result.value };
}

function winCpuSamples(n) {
  // async: the app-side sampling must run during the same window, not after it
  return new Promise((resolve, reject) => {
    exec(
      `powershell -NoProfile -Command "1..${n} | ForEach-Object { (Get-CimInstance Win32_PerfFormattedData_PerfOS_Processor | Where-Object Name -eq '_Total').PercentProcessorTime; Start-Sleep -Seconds 1 }"`,
      { encoding: 'utf8', maxBuffer: 1024 * 1024 },
      (err, stdout) => {
        if (err) reject(err);
        else resolve(stdout.split(/\s+/).map(Number).filter(v => !isNaN(v)));
      });
  });
}

function winMem() {
  const out = execSync(`powershell -NoProfile -Command "$os=Get-CimInstance Win32_OperatingSystem; $t=$os.TotalVisibleMemorySize; $u=$t-$os.FreePhysicalMemory; Write-Output ([math]::Round($u/$t*100,2))"`, { encoding: 'utf8' });
  return parseFloat(out.trim());
}

const N = Math.max(5, parseInt(process.argv[3] || "5", 10) || 5);

const { ws, ev } = await connect();
await sleep(1200);

// start windows cpu sampling first so both cover the same window
const cpuWinP = winCpuSamples(N);

const ours = [];
for (let i = 0; i < N; i++) {
  await sleep(1000);
  ours.push(await ev('window.__state.last ? window.__state.last.cpu.usage : -1'));
}
const cpuWin = await cpuWinP;
const memOurs = await ev('window.__state.last ? window.__state.last.memory.usage : -1');
const memWin = winMem();
const gpuInfo = await ev('window.__state.last && window.__state.last.gpu ? JSON.stringify({name: window.__state.last.gpu.name, temp: window.__state.last.gpu.temp}) : "null"');
const tempSrc = await ev('window.__state.last && window.__state.last.temps ? window.__state.last.temps.source : ""');

const avg = a => a.reduce((s, v) => s + v, 0) / a.length;
const cpuOursAvg = avg(ours);
const cpuWinAvg = avg(cpuWin);
const cpuErr = Math.abs(cpuOursAvg - cpuWinAvg);
const memErr = Math.abs(memOurs - memWin);

const line = (name, a, b, err, tol, unit) => {
  const ok = err <= tol;
  console.log(`${ok ? 'PASS' : 'FAIL'}  ${name.padEnd(12)} ours=${a.toFixed(1)}${unit}  windows=${b.toFixed(1)}${unit}  |diff|=${err.toFixed(1)}${unit}`);
};
console.log(`\n=== MonitorBar 准确性校准（${N}s 窗口）===`);
line('CPU(平均)', cpuOursAvg, cpuWinAvg, cpuErr, 5, '%');
line('内存', memOurs, memWin, memErr, 2, '%');
console.log(`INFO  GPU: ${gpuInfo}  温度来源: ${tempSrc || '(无)'}`);
console.log('提示: CPU 为滑动窗口平均，瞬时值受采样相位影响属正常；GPU 为 NVML 硬件计数器（无系统对照）。\n');
ws.close();
process.exitCode = (cpuErr <= 5 && memErr <= 2) ? 0 : 1;
