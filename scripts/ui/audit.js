// Parcourt chaque vue à plusieurs largeurs : débordements, champs sans nom, identifiants en
// double, textes suspects, erreurs JavaScript et réponses HTTP en échec.
const fs=require('fs');
(async()=>{
 const pages=await(await fetch('http://127.0.0.1:9333/json/list')).json();
 const ws=new WebSocket(pages.find(p=>p.type==='page').webSocketDebuggerUrl);await new Promise(r=>ws.onopen=r);
 let id=0;const w=new Map(),errs=[];
 ws.onmessage=m=>{const d=JSON.parse(m.data);if(d.id)return w.get(d.id)?.(d);
  if(d.method==='Runtime.exceptionThrown')errs.push('EXC '+(d.params.exceptionDetails.exception?.description||d.params.exceptionDetails.text).slice(0,300));
  if(d.method==='Runtime.consoleAPICalled'&&['error','warning'].includes(d.params.type))errs.push(d.params.type+' '+d.params.args.map(a=>a.value||a.description).join(' ').slice(0,300));
  if(d.method==='Log.entryAdded'&&d.params.entry.level==='error')errs.push('LOG '+d.params.entry.text+' '+(d.params.entry.url||''));
  if(d.method==='Network.responseReceived'&&d.params.response.status>=400)errs.push('HTTP '+d.params.response.status+' '+d.params.response.url)};
 const send=(method,params={})=>new Promise(r=>{w.set(++id,r);ws.send(JSON.stringify({id,method,params}))});
 const sleep=ms=>new Promise(r=>setTimeout(r,ms));
 const ev=async(x)=>{const r=await send('Runtime.evaluate',{expression:`(async()=>{const vis=e=>e&&e.getClientRects().length&&getComputedStyle(e).visibility!=='hidden';const $t=(t,s='button,[role=tab],a,summary')=>[...document.querySelectorAll(s)].find(e=>vis(e)&&(e.innerText||'').trim().startsWith(t));const $leaf=t=>[...document.querySelectorAll('*')].find(e=>!e.childElementCount&&e.innerText===t&&vis(e));${x}})()`,awaitPromise:true,returnByValue:true});return r.result.exceptionDetails?'ERREUR '+r.result.exceptionDetails.exception?.description.split('\n')[0]:r.result.result.value};
 await send('Runtime.enable');await send('Log.enable');await send('Network.enable');
 const audit=`const out=[];const W=innerWidth;if(document.documentElement.scrollWidth>W+1)out.push('PAGE déborde '+document.documentElement.scrollWidth+'>'+W);
  const top=[...document.querySelectorAll('dialog[open],[role=dialog]')].filter(vis).pop()||document.body;
  const ids={};document.querySelectorAll('[id]').forEach(e=>ids[e.id]=(ids[e.id]||0)+1);for(const k in ids)if(ids[k]>1)out.push('id double '+k+' x'+ids[k]);
  const d=e=>e.tagName.toLowerCase()+(e.id?'#'+e.id:'')+'.'+String(e.className.baseVal??e.className).trim().replace(/\\s+/g,'.').slice(0,50)+' "'+(e.innerText||e.placeholder||'').replace(/\\n/g,' ').slice(0,30)+'"';
  for(const e of top.querySelectorAll('button,a[href],input,select,textarea,[role=button],[role=tab]')){if(!vis(e)||e.type==='hidden'||e.matches('.skip-link')||e.closest('details:not([open])')&&!e.closest('summary'))continue;const r=e.getBoundingClientRect();
   const lab=(e.innerText||'').trim()||e.getAttribute('aria-label')||e.getAttribute('aria-labelledby')||e.title||(e.labels&&e.labels.length);
   if(!lab)out.push('sans nom '+d(e));
   if(r.width<24&&r.height<24&&e.type!=='checkbox'&&e.type!=='radio')out.push('petite cible '+Math.round(r.width)+'x'+Math.round(r.height)+' '+d(e));
   let p=e.parentElement,clip=false,defile=false;while(p){const s=getComputedStyle(p);if(/auto|scroll/.test(s.overflowX)){defile=true;break}const q=p.getBoundingClientRect();if(/hidden|clip/.test(s.overflowX)&&(r.right>q.right+2||r.left<q.left-2)){clip=true;break}p=p.parentElement}
   if(clip||(!defile&&r.right>W+2))out.push('coupé '+d(e))}
  for(const e of top.querySelectorAll('button,[role=tab],label,h1,h2,h3')){if(vis(e)&&e.scrollWidth>e.clientWidth+2&&getComputedStyle(e).overflowX==='visible'&&e.clientWidth>0&&getComputedStyle(e).display!=='inline')out.push('texte dépasse '+d(e))}
  if(/undefined|NaN|\\[object/.test(top.innerText))out.push('texte suspect '+top.innerText.match(/.{0,30}(undefined|NaN|\\[object).{0,30}/)[0]);
  return [...new Set(out)].slice(0,14)`;
 const close=`for(let i=0;i<3;i++){const x=[...document.querySelectorAll('dialog[open],[role=dialog]')].filter(vis).pop();if(!x)break;const b=[...x.querySelectorAll('button')].find(b=>/^×$/.test(b.innerText.trim())||/fermer/i.test(b.getAttribute('aria-label')||''));b?b.click():document.dispatchEvent(new KeyboardEvent('keydown',{key:'Escape',bubbles:true}));await new Promise(r=>setTimeout(r,350))}return [...document.querySelectorAll('dialog[open],[role=dialog]')].filter(vis).length`;
 const views=[['tableau',`$t('SERVEURS').click();document.querySelector('button[class*=brand],.brand')?.click()`],['detail',`$t('SERVEURS').click();$leaf('notes').click()`],['conf mcp',`$t('Conf MCP').click()`],['panne',`$leaf('api-interne').click()`],['configurer',`$t('Configurer').click()`,1],['boutique',`document.querySelectorAll('header button').forEach(b=>{if(/Boutique/.test(b.innerText+b.title+b.ariaLabel))b.click()})`,1],['acces',`document.querySelectorAll('header button').forEach(b=>{if(/Accès/.test(b.innerText+b.title+b.ariaLabel))b.click()})`,1],['reglages',`document.querySelectorAll('header button').forEach(b=>{if(/Réglages/.test(b.innerText+b.title+b.ariaLabel))b.click()})`,1],['ajout',`$t('+ Ajouter un serveur').click()`,1],['swarm',`$t('SWARM').click()`],['agents',`$t('Agents','[role=tab]').click()`],['moteurs',`$t('Moteurs','[role=tab]').click()`],['console',`$t('Console','[role=tab]').click()`],['taches',`$t('Tâches','[role=tab]').click()`],['creation',`$t('+ Nouvel agent').click()`]];
 for(const width of (process.argv[2]||'1320,1024,768,390').split(',').map(Number)){
  await send('Emulation.setDeviceMetricsOverride',{width,height:800,deviceScaleFactor:1,mobile:false});await sleep(600);
  if(width<600)await ev("const x=document.getElementById('explorer');if(!x.classList.contains('collapsed'))toggleExplorer()");  console.log('\n##',width);
  for(const[n,x,modal]of views){const a=await ev((width<600&&/detail|panne|ajout|swarm/.test(n)?"if(document.getElementById('explorer').classList.contains('collapsed'))toggleExplorer();":'')+x);await sleep(n==='swarm'||n==='boutique'?1800:700);if(width<600&&n==='swarm')await ev("toggleExplorer()");const r=await ev(audit);
   const s=await send('Page.captureScreenshot',{format:'png'});fs.writeFileSync(require('path').join(require('os').tmpdir(),'mcc-demo-ui',`ui-${width}-${n.replace(/ /g,'')}.png`),Buffer.from(s.result.data,'base64'));
   if(modal){const c=await ev(close);if(c)console.log(n,'fenêtre pas fermée',c)}
   if(a)console.log(n,'→',a);if(r&&r.length)console.log(n,'→\n   '+[].concat(r).join('\n   '))}}
 console.log('\nERREURS',[...new Set(errs)].join('\n')||'aucune');ws.close()})();
