// ── Palette de commandes (Ctrl+K) ─────────────────────────────────────────
// Accès clavier à tout : actions de l'app, serveurs MCP (toutes machines), leurs
// outils et les agents Swarm. Recherche floue insensible aux accents, résultats groupés,
// récents mémorisés (localStorage `mcc.cmdpal.recent`, ids seulement).
const CMDPAL_RECENT_KEY = 'mcc.cmdpal.recent';
const CMDPAL_MAX = 60;
let cmdPalItems = [];
let cmdPalShown = [];
let cmdPalActive = 0;

function cmdPalNorm(t) {
  return String(t || '').toLowerCase().normalize('NFD').replace(/[̀-ͯ]/g, '');
}

/* Score flou : sous-séquence de la requête dans le texte. Bonus aux débuts de mot et
   aux lettres consécutives ; null si la requête n'est pas contenue. Retourne aussi
   les positions trouvées pour le surlignage. */
function cmdPalScore(text, q) {
  if (!q) return {score: 0, hits: []};
  const t = cmdPalNorm(text);
  const direct = t.indexOf(q);
  if (direct >= 0) {
    const hits = [];
    for (let i = 0; i < q.length; i++) hits.push(direct + i);
    const atWord = direct === 0 || /[\s\-_./:·]/.test(t[direct - 1]);
    return {score: 1000 - direct + (atWord ? 200 : 0) - t.length * 0.5, hits};
  }
  let ti = 0;
  let score = 0;
  let prev = -2;
  const hits = [];
  for (let qi = 0; qi < q.length; qi++) {
    const c = q[qi];
    if (c === ' ') continue;
    ti = t.indexOf(c, ti);
    if (ti < 0) return null;
    hits.push(ti);
    score += (ti === prev + 1) ? 12 : 1;
    if (ti === 0 || /[\s\-_./:·]/.test(t[ti - 1])) score += 8;
    prev = ti;
    ti++;
  }
  return {score: score - t.length * 0.2, hits};
}

function cmdPalHighlight(text, hits) {
  const s = String(text || '');
  if (!hits || !hits.length) return esc(s);
  const set = new Set(hits);
  let out = '';
  let open = false;
  for (let i = 0; i < s.length; i++) {
    const h = set.has(i);
    if (h && !open) { out += '<mark>'; open = true; }
    if (!h && open) { out += '</mark>'; open = false; }
    out += esc(s[i]);
  }
  if (open) out += '</mark>';
  return out;
}

function cmdPalRecent() {
  try {
    const v = JSON.parse(localStorage.getItem(CMDPAL_RECENT_KEY) || '[]');
    return Array.isArray(v) ? v.filter(x => typeof x === 'string').slice(0, 6) : [];
  } catch (e) { return []; }
}

function cmdPalRemember(id) {
  try {
    const next = [id].concat(cmdPalRecent().filter(x => x !== id)).slice(0, 6);
    localStorage.setItem(CMDPAL_RECENT_KEY, JSON.stringify(next));
  } catch (e) {}
}

/* Les noms d'outils ne sont pas dans /api/state : ils sont lus à l'ouverture de la
   palette, une fois par serveur tant que son nombre d'outils ne change pas. */
const cmdPalTools = new Map(); // id serveur -> {n, tools}
async function cmdPalLoadTools() {
  const todo = ((state && state.servers) || []).filter(s => s.tools_count > 0
    && !hiddenServers.has(s.id) && (cmdPalTools.get(s.id) || {}).n !== s.tools_count);
  if (!todo.length) return;
  await Promise.all(todo.map(async s => {
    try {
      const r = await fetch('/api/detail?id=' + encodeURIComponent(s.id));
      if (r.ok) cmdPalTools.set(s.id, {n: s.tools_count, tools: (await r.json()).tools_list || []});
    } catch (e) {}
  }));
  const dlg = document.getElementById('cmdPal');
  if (dlg && dlg.open) { cmdPalItems = cmdPalBuild(); cmdPalRender(); }
}
function openTool(id, tool) {
  if (!byId(id)) return;
  expandedTools.add(id + '::' + tool);
  pendingToolFocus = {id, tool};
  toolSearchQuery = '';
  if (selectedId === id && detailCache && activeView !== 'swarm') {
    detailTab = 'outils';
    _sigDetail = '';
    renderDetail();
    return;
  }
  select(id, {detailTab: 'outils'});
}
/* Catalogue construit à l'ouverture (état courant : serveurs, agents, vue active). */
function cmdPalBuild() {
  const items = [];
  const act = (id, label, hint, icon, run, kw) => items.push({id: 'a:' + id, group: 'Actions', label, hint, icon, run, kw: kw || ''});
  act('home', 'Tableau de bord', 'Accueil', 'activity', () => goHome(), 'accueil dashboard');
  act('swarm', 'Vue Essaim', 'Swarm Control', 'hive', () => openSwarmView('overview'), 'swarm orchestrateur');
  act('swarm-agents', 'Agents Swarm', 'Swarm › Agents', 'hive', () => openSwarmView('agents'), 'swarm agents');
  act('swarm-harn', 'Moteurs IA', 'Swarm › Moteurs IA', 'hive', () => openSwarmView('harnesses'), 'harnais claude hermes comptes');
  act('swarm-console', 'Console Swarm', 'Swarm › Console', 'terminal', () => openSwarmView('console'), 'dialoguer chat');
  act('swarm-runs', 'Tâches Swarm', 'Swarm › Tâches', 'hive', () => openSwarmView('runs'), 'run parallele');
  act('store', 'Boutique de serveurs MCP', 'Installer un serveur', 'cart', () => openStore(), 'store catalogue installer');
  act('add', 'Ajouter un serveur', 'Manuel', 'zap', () => toggleAdd(), 'nouveau serveur');
  act('scan', 'Scanner les ports locaux', 'Découverte', 'search', () => doScan(), 'decouverte ports');
  act('scan-net', 'Scanner le réseau local', 'Découverte', 'globe', () => doScanNet(), 'decouverte lan reseau');
  act('machines', 'Machines SSH', 'Ajouter ou gérer', 'monitor', () => openMachineDlg(), 'ssh distant machine');
  act('refresh', 'Re-sonder tous les serveurs', 'Actualiser', 'refresh', () => refreshAll(), 'actualiser rafraichir');
  act('access', 'Accès et sécurité', 'Jetons, appareils', 'lock', () => openAccessDlg(false), 'securite token');
  act('settings', 'Réglages', 'Préférences du client', 'gear', () => openSettingsDlg(), 'parametres preferences');
  act('log', 'Afficher ou replier le journal', 'Événements', 'bell', () => toggleLog(), 'journal logs');
  act('explorer', 'Replier ou déplier l’explorateur', 'Ctrl+B', 'folder', () => toggleExplorer(), 'barre laterale');

  const servers = (state && state.servers) || [];
  servers.forEach(s => {
    if (!s || !s.id || (typeof hiddenServers !== 'undefined' && hiddenServers.has(s.id))) return;
    const host = hostOf(s);
    const port = (s.transport === 'http' && s.transport_info && s.transport_info.port) ? (':' + s.transport_info.port) : '';
    const where = (host === 'local' ? 'local' : host) + port;
    const kind = s.swarm_kind === 'resident' ? 'agent résident' : (s.swarm_kind === 'instance' ? 'orchestrateur' : (s.framework || s.transport || ''));
    items.push({
      id: 's:' + s.id,
      group: 'Serveurs',
      label: s.label || s.id,
      hint: [where, kind].filter(Boolean).join(' · '),
      state: s.state || '',
      run: () => (isSwarmInstance(s) && typeof openSwarmView === 'function' ? openSwarmView('hive', undefined, s.id) : select(s.id)),
      kw: s.id + ' ' + (s.framework || '') + ' ' + where,
    });
  });

  servers.forEach(s => {
    const known = s && cmdPalTools.get(s.id);
    if (!known || hiddenServers.has(s.id)) return;
    known.tools.filter(t => !t.disabled).forEach(t => items.push({
      id: 't:' + s.id + '::' + t.name,
      group: 'Outils',
      label: t.name,
      hint: [s.label || s.id, t.desc].filter(Boolean).join(' · '),
      icon: 'terminal',
      run: () => openTool(s.id, t.name),
      kw: 'outil',
    }));
  });

  const seen = new Set();
  const insts = (typeof swarmData !== 'undefined' && swarmData && swarmData.instances) || [];
  insts.forEach(inst => (inst.agents || []).forEach(ag => {
    if (!ag || !ag.name) return;
    const key = (inst.id || '') + '/' + ag.name;
    if (seen.has(key)) return;
    seen.add(key);
    items.push({
      id: 'g:' + key,
      group: 'Agents',
      label: ag.name,
      hint: [ag.runner, ag.model, inst.label || inst.id].filter(Boolean).join(' · '),
      icon: 'hive',
      run: () => swarmInspectAgent(inst.id, ag.name, ag.runner || ''),
      kw: 'agent ' + (ag.runner || '') + ' ' + (ag.model || ''),
    });
  }));
  return items;
}

function cmdPalFilter(query) {
  const q = cmdPalNorm(query).trim();
  if (!q) {
    const byId = new Map(cmdPalItems.map(it => [it.id, it]));
    const recent = cmdPalRecent().map(id => byId.get(id)).filter(Boolean)
      .map(it => Object.assign({}, it, {group: 'Récents', hits: []}));
    const rest = cmdPalItems.filter(it => it.group === 'Actions' && !recent.some(r => r.id === it.id))
      .map(it => Object.assign({}, it, {hits: []}));
    return recent.concat(rest).slice(0, CMDPAL_MAX);
  }
  const order = {Actions: 0, Agents: 1, Serveurs: 2, Outils: 3};
  const scored = [];
  cmdPalItems.forEach(it => {
    const onLabel = cmdPalScore(it.label, q);
    const onAll = onLabel ? null : cmdPalScore(it.label + ' ' + (it.hint || '') + ' ' + (it.kw || ''), q);
    const m = onLabel || (onAll ? {score: onAll.score - 300, hits: []} : null);
    if (m) scored.push(Object.assign({}, it, {score: m.score, hits: m.hits}));
  });
  // Meilleur score d'abord, puis regroupement stable par catégorie dans cet ordre.
  scored.sort((a, b) => b.score - a.score);
  const groupsSeen = [];
  scored.forEach(it => { if (!groupsSeen.includes(it.group)) groupsSeen.push(it.group); });
  groupsSeen.sort((a, b) => {
    const ia = scored.findIndex(x => x.group === a);
    const ib = scored.findIndex(x => x.group === b);
    return (ia - ib) || ((order[a] || 0) - (order[b] || 0));
  });
  const out = [];
  groupsSeen.forEach(g => scored.filter(x => x.group === g).forEach(x => out.push(x)));
  return out.slice(0, CMDPAL_MAX);
}

function cmdPalRender() {
  const list = document.getElementById('cmdPalList');
  const input = document.getElementById('cmdPalInput');
  const count = document.getElementById('cmdPalCount');
  if (!list || !input) return;
  cmdPalShown = cmdPalFilter(input.value);
  if (cmdPalActive >= cmdPalShown.length) cmdPalActive = Math.max(0, cmdPalShown.length - 1);
  let html = '';
  let lastGroup = '';
  cmdPalShown.forEach((it, i) => {
    if (it.group !== lastGroup) {
      html += `<div class="cmdpal-group" role="presentation">${esc(it.group)}</div>`;
      lastGroup = it.group;
    }
    const lead = it.state
      ? `<span class="dot ${esc(it.state)}" aria-hidden="true"></span>`
      : `<span class="cmdpal-ic" aria-hidden="true">${it.icon === 'hive' ? '⬢' : ic(it.icon || 'link')}</span>`;
    html += `<div class="cmdpal-item${i === cmdPalActive ? ' sel' : ''}" role="option" id="cmdPalOpt${i}" data-idx="${i}" aria-selected="${i === cmdPalActive ? 'true' : 'false'}">`
      + lead
      + `<span class="cmdpal-lbl">${cmdPalHighlight(it.label, it.hits)}</span>`
      + (it.hint ? `<span class="cmdpal-hint">${esc(it.hint)}</span>` : '')
      + `</div>`;
  });
  list.innerHTML = html || `<div class="cmdpal-empty">Aucun résultat pour « ${esc(input.value)} »</div>`;
  input.setAttribute('aria-activedescendant', cmdPalShown.length ? ('cmdPalOpt' + cmdPalActive) : '');
  if (count) setText(count, cmdPalShown.length ? (cmdPalShown.length + ' résultat' + (cmdPalShown.length > 1 ? 's' : '')) : '');
  const sel = document.getElementById('cmdPalOpt' + cmdPalActive);
  if (sel && sel.scrollIntoView) sel.scrollIntoView({block: 'nearest'});
}

function cmdPalMove(delta, abs) {
  if (!cmdPalShown.length) return;
  if (abs === 'start') cmdPalActive = 0;
  else if (abs === 'end') cmdPalActive = cmdPalShown.length - 1;
  else cmdPalActive = (cmdPalActive + delta + cmdPalShown.length) % cmdPalShown.length;
  cmdPalRender();
}

function cmdPalRun(idx) {
  const it = cmdPalShown[idx];
  if (!it) return;
  cmdPalRemember(it.id);
  closeCmdPalette();
  try {
    const r = it.run();
    if (r && typeof r.catch === 'function') r.catch(() => {});
  } catch (e) {
    toast('Commande impossible : ' + (e && e.message ? e.message : e), 'err');
  }
}

function openCmdPalette() {
  const dlg = document.getElementById('cmdPal');
  const input = document.getElementById('cmdPalInput');
  if (!dlg || !input || dlg.open) return;
  closeDiscoverMenu();
  ctxClose(false);
  cmdPalItems = cmdPalBuild();
  cmdPalActive = 0;
  input.value = '';
  cmdPalRender();
  dlg.showModal();
  input.focus();
  cmdPalLoadTools();
}

function closeCmdPalette() {
  const dlg = document.getElementById('cmdPal');
  if (dlg && dlg.open) dlg.close();
}

(function wireCmdPalette() {
  const dlg = document.getElementById('cmdPal');
  const input = document.getElementById('cmdPalInput');
  const list = document.getElementById('cmdPalList');
  if (!dlg || !input || !list) return;
  input.addEventListener('input', () => { cmdPalActive = 0; cmdPalRender(); });
  input.addEventListener('keydown', e => {
    if (e.key === 'ArrowDown') { e.preventDefault(); cmdPalMove(1); }
    else if (e.key === 'ArrowUp') { e.preventDefault(); cmdPalMove(-1); }
    else if (e.key === 'PageDown') { e.preventDefault(); cmdPalMove(8); }
    else if (e.key === 'PageUp') { e.preventDefault(); cmdPalMove(-8); }
    else if (e.key === 'Enter') { e.preventDefault(); cmdPalRun(cmdPalActive); }
    else if (e.key === 'Tab') { e.preventDefault(); cmdPalMove(e.shiftKey ? -1 : 1); }
  });
  list.addEventListener('mousemove', e => {
    const opt = e.target.closest && e.target.closest('.cmdpal-item');
    if (!opt) return;
    const i = Number(opt.dataset.idx);
    if (i !== cmdPalActive) {
      cmdPalActive = i;
      list.querySelectorAll('.cmdpal-item').forEach(el => {
        const on = Number(el.dataset.idx) === i;
        el.classList.toggle('sel', on);
        el.setAttribute('aria-selected', on ? 'true' : 'false');
      });
      input.setAttribute('aria-activedescendant', 'cmdPalOpt' + i);
    }
  });
  list.addEventListener('click', e => {
    const opt = e.target.closest && e.target.closest('.cmdpal-item');
    if (opt) cmdPalRun(Number(opt.dataset.idx));
  });
  // Clic sur le fond (hors carte) : fermer.
  dlg.addEventListener('click', e => { if (e.target === dlg) closeCmdPalette(); });
})();
