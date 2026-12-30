// Parcourt chaque vue à plusieurs largeurs : débordements, champs sans nom, identifiants en
// double, textes suspects, contraste (WCAG AA), erreurs JavaScript et réponses HTTP en échec.
// node audit.js [largeurs] [sombre|clair]   Code de sortie 1 au moindre défaut.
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
  const px=document.createElement('canvas').getContext('2d',{willReadFrequently:true});const rgba=c=>{px.clearRect(0,0,1,1);px.fillStyle=c;px.fillRect(0,0,1,1);const q=px.getImageData(0,0,1,1).data;return [q[0],q[1],q[2],q[3]/255]};
  const mix=(a,b)=>[0,1,2].map(i=>a[i]*a[3]+b[i]*(1-a[3])).concat(1);const lum=c=>{const f=[0,1,2].map(i=>{const v=c[i]/255;return v<=.03928?v/12.92:((v+.055)/1.055)**2.4});return .2126*f[0]+.7152*f[1]+.0722*f[2]};
  const flou=[];for(const e of top.querySelectorAll('*')){if(!vis(e)||e.closest('svg,[disabled],[aria-disabled=true],[aria-hidden=true],.skip-link,.sr-only'))continue;if(![...e.childNodes].some(n=>n.nodeType===3&&n.data.trim()))continue;
   const s=getComputedStyle(e);let al=1,photo=false;const pile=[],plein=()=>pile.some(x=>x.every(c=>c[3]===1));for(let q=e;q;q=q.parentElement){const t=getComputedStyle(q);al*=+t.opacity;const c=rgba(t.backgroundColor);if(plein())continue;const im=t.backgroundImage;if(/url\\(/.test(im))photo=true;else if(im!=='none'){const g=im.match(/(rgba?|color|oklch|oklab)\\([^()]*\\)/g);if(g)pile.push(g.map(rgba))}if(c[3]&&!plein())pile.push([c])}
   if(photo)continue;let fonds=[[0,0,0,1]];for(const x of pile.reverse()){fonds=x.flatMap(c=>fonds.map(f=>mix(c,f)));if(fonds.length>64)fonds=fonds.slice(0,64)}const fg=rgba(s.color);fg[3]*=al;const k=Math.min(...fonds.map(f=>{const a=lum(mix(fg,f)),b=lum(f);return (Math.max(a,b)+.05)/(Math.min(a,b)+.05)})),z=parseFloat(s.fontSize),gros=z>=24||z>=18.66&&+s.fontWeight>=700;
   if(k<(gros?3:4.5)-.05)flou.push('contraste '+k.toFixed(2)+' '+d(e))}
  out.push(...[...new Set(flou)].slice(0,10));
  return [...new Set(out)].slice(0,20)`;
 const close=`for(let i=0;i<3;i++){const x=[...document.querySelectorAll('dialog[open],[role=dialog]')].filter(vis).pop();if(!x)break;const b=[...x.querySelectorAll('button')].find(b=>/^×$/.test(b.innerText.trim())||/fermer/i.test(b.getAttribute('aria-label')||''));b?b.click():document.dispatchEvent(new KeyboardEvent('keydown',{key:'Escape',bubbles:true}));await new Promise(r=>setTimeout(r,350))}return [...document.querySelectorAll('dialog[open],[role=dialog]')].filter(vis).length`;
 const views=[['tableau',`$t('SERVEURS')?.click();document.querySelector('button[class*=brand],.brand')?.click()`],['detail',`$t('SERVEURS').click();$leaf('notes').click()`],['conf mcp',`const o=$t('Conf MCP');o.click();o.scrollIntoView()`],['panne',`$leaf('api-interne').click()`],['configurer',`$t('Configurer').click()`,1],['boutique',`document.querySelectorAll('header button').forEach(b=>{if(/Boutique/.test(b.innerText+b.title+b.ariaLabel))b.click()})`,1],['acces',`document.querySelectorAll('header button').forEach(b=>{if(/Accès/.test(b.innerText+b.title+b.ariaLabel))b.click()})`,1],['reglages',`document.querySelectorAll('header button').forEach(b=>{if(/Réglages/.test(b.innerText+b.title+b.ariaLabel))b.click()})`,1],['ajout',`$t('+ Ajouter un serveur').click()`,1],['swarm',`$t('SWARM').click()`],['agents',`$t('Agents','[role=tab]').click()`],['moteurs',`$t('Moteurs','[role=tab]').click()`],['console',`$t('Console','[role=tab]').click()`],['taches',`$t('Tâches','[role=tab]').click()`],['creation',`$t('+ Nouvel agent').click()`]];
 let defauts=0;const theme=process.argv[3];
 if(theme)await ev(`document.documentElement.setAttribute('data-theme','${theme==='clair'?'light':'dark'}')`);
 for(const width of (process.argv[2]||'1320,1024,768,390').split(',').map(Number)){
  await send('Emulation.setDeviceMetricsOverride',{width,height:800,deviceScaleFactor:1,mobile:false});await sleep(600);
  if(width>=600)await ev("if(document.getElementById('explorer').classList.contains('collapsed'))toggleExplorer()");
  if(width<600)await ev("const x=document.getElementById('explorer');if(!x.classList.contains('collapsed'))toggleExplorer()");  console.log('\n##',width);
  for(const[n,x,modal]of views){const a=await ev((width<600&&/detail|panne|ajout|swarm/.test(n)?"if(document.getElementById('explorer').classList.contains('collapsed'))toggleExplorer();":'')+x);await sleep(n==='swarm'||n==='boutique'?1800:700);if(width<600&&n==='swarm')await ev("toggleExplorer()");const r=await ev(audit);
   const s=await send('Page.captureScreenshot',{format:'png'});fs.writeFileSync(require('path').join(require('os').tmpdir(),'mcc-demo-ui',`ui-${width}-${n.replace(/ /g,'')}.png`),Buffer.from(s.result.data,'base64'));
   if(modal){const c=await ev(close);if(c){defauts++;console.log(n,'fenêtre pas fermée',c)}}
   if(a||r&&r.length)defauts++;if(a)console.log(n,'→',a);if(r&&r.length)console.log(n,'→\n   '+[].concat(r).join('\n   '))}}
 console.log('\nERREURS',[...new Set(errs)].join('\n')||'aucune');process.exitCode=defauts||errs.length?1:0;ws.close()})();
