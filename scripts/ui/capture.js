// node capture.js <sortie.png|-> [expression JS à évaluer avant la capture] [open]
const fs = require('fs'), path = require('path');
const [out, expr, open] = process.argv.slice(2);
(async () => {
  const { url } = JSON.parse(fs.readFileSync(path.join(require('os').tmpdir(), 'mcc-demo-ui', 'ready.json')));
  const pages = await (await fetch('http://127.0.0.1:9333/json/list')).json();
  const ws = new WebSocket(pages.find(p => p.type === 'page').webSocketDebuggerUrl);
  await new Promise(r => ws.onopen = r);
  let id = 0; const waiting = new Map();
  ws.onmessage = m => { const d = JSON.parse(m.data); waiting.get(d.id)?.(d); };
  const send = (method, params = {}) => new Promise(r => { waiting.set(++id, r); ws.send(JSON.stringify({ id, method, params })); });
  const sleep = ms => new Promise(r => setTimeout(r, ms));
  await send('Emulation.setDeviceMetricsOverride', { width: 1320, height: 790, deviceScaleFactor: 1.5, mobile: false });
  if (open === 'open') { await send('Page.navigate', { url }); await sleep(6000); }
  if (open === 'reload') { await send('Page.reload'); await sleep(6000); }
  if (expr) {
    const helpers = `const $t=(t,s='button,[role=tab],a,summary')=>[...document.querySelectorAll(s)].find(e=>e.offsetParent&&e.innerText.trim().startsWith(t));`;
    const r = await send('Runtime.evaluate', { expression: `(async()=>{${helpers}\n${expr}})()`, awaitPromise: true, returnByValue: true });
    if (r.result.exceptionDetails) console.log('ERREUR', r.result.exceptionDetails.exception?.description);
    else if (r.result.result.value !== undefined) console.log(r.result.result.value);
    await sleep(1800);
  }
  if (out !== '-') {
    const shot = await send('Page.captureScreenshot', { format: 'png' });
    fs.writeFileSync(out, Buffer.from(shot.result.data, 'base64'));
    console.log('écrit', out);
  }
  ws.close();
})();
