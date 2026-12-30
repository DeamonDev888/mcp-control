/* ===== Actions ===== */
/* ---- Menu contextuel (clic droit sur une ligne de serveur) ---------------- */
let ctxId = null;
let ctxOpener = null;
/* Entrées du menu contextuel courant : les items ne portent qu'un index
   (data-i), la table ACT relit la fermeture dans ce tableau — aucun code
   n'est jamais construit depuis une valeur reçue. */
let ctxItems = [];
function ctxClose(restore) {
  const m = document.getElementById('ctxmenu');
  const opener = ctxOpener;
  if (m) { m.hidden = true; m.innerHTML = ''; }
  ctxId = null;
  ctxOpener = null;
  if (restore && isFocusableVisible(opener)) {
    try { opener.focus(); } catch (e) {}
  }
}
/* Toast sémantique : toast(msg) neutre, toast(msg,'ok') succès,
   toast(msg,'err') erreur (affichée plus longtemps — un échec se lit) ;
   `ms` surcharge la durée quand le message est long à lire. */
// Marque du pluriel : 0 et 1 sont au singulier en français.
function plS(n) { return Number(n) > 1 ? 's' : ''; }
// Inverse de splitArgs : la ligne relue redonne exactement les mêmes arguments.
function joinArgs(args) {
  return (args || []).map(a => {
    const s = String(a);
    if (s && !/[\s"']/.test(s)) return s;
    if (!s.includes("'")) return "'" + s + "'";
    // Une barre oblique inverse finale reste hors des guillemets : elle les échapperait.
    const fin = s.match(/\\*$/)[0];
    return '"' + s.slice(0, s.length - fin.length).replace(/"/g, '\\"') + '"' + fin;
  }).join(' ');
}
// Découpe une ligne d'arguments comme un shell : "…" et '…' gardent les espaces.
// La barre oblique inverse reste littérale (chemins Windows), sauf devant un guillemet double.
function splitArgs(line) {
  const out = [];
  let cur = '', open = false, quote = '';
  const src = String(line || '');
  for (let i = 0; i < src.length; i++) {
    const c = src[i];
    if (c === '\\' && src[i + 1] === '"' && quote !== "'") { cur += '"'; open = true; i++; continue; }
    if (quote) { if (c === quote) quote = ''; else cur += c; continue; }
    if (c === '"' || c === "'") { quote = c; open = true; continue; }
    if (/\s/.test(c)) { if (open) out.push(cur); cur = ''; open = false; continue; }
    cur += c; open = true;
  }
  if (open) out.push(cur);
  return out;
}
function toast(msg, kind, ms) {
  const t = document.getElementById('toast');
  if (!t) return;
  clearTimeout(toast._t);
  clearTimeout(toast._hideT);
  t.textContent = msg;
  t.classList.remove('ok', 'err', 'warn');
  if (kind) t.classList.add(kind);
  if (typeof t.showPopover === 'function') {
    try {
      if (t.matches(':popover-open')) t.hidePopover();
      t.showPopover();
    } catch (e) {}
  }
  t.classList.add('on');
  toast._t = setTimeout(() => {
    t.classList.remove('on');
    if (typeof t.hidePopover === 'function') {
      toast._hideT = setTimeout(() => {
        if (!t.classList.contains('on')) {
          try { if (t.matches(':popover-open')) t.hidePopover(); } catch (e) {}
        }
      }, 220);
    }
  }, ms || (kind === 'err' ? 3500 : 1600));
}
/* Détail de l'alerte réseau (clic sur la pastille de la barre du Journal) :
   le message complet n'encombre pas la barre, il s'affiche à la demande. */
const NET_WARN_DETAIL = 'Réseau local injoignable : les serveurs distants ne peuvent pas être sondés'
  + ' — VPN actif ? (Proton VPN : activer «\u00a0autoriser les connexions LAN\u00a0»)';
function showNetDetail() {
  toast(NET_WARN_DETAIL, 'err', 6000);
}
function copyText(txt) {
  const done = () => toast('copié', 'ok');
  if (navigator.clipboard && navigator.clipboard.writeText) {
    navigator.clipboard.writeText(txt).then(done).catch(() => { copyFallback(txt); done(); });
  } else { copyFallback(txt); done(); }
}
function copyFallback(txt) {
  const ta = document.createElement('textarea');
  ta.value = txt; ta.className = 'copy-ta';
  document.body.appendChild(ta); ta.select();
  try { document.execCommand('copy'); } catch (e) {}
  document.body.removeChild(ta);
}
function normPath(p) { return String(p || '').replace(/\\/g, '/').replace(/\/+$/, ''); }
// Chemin absolu + relatif (au workdir) : programme du start_cmd, ou fichier de
// script passé en argument quand le programme est un lanceur nu (node, npx,
// python…). Aucun chemin inventé : si rien n'est résolvable, la valeur est vide.
function srvPaths(s) {
  const ti = s.transport_info || {}, sc = s.start_cmd || {};
  const wd = normPath(ti.workdir || sc.workdir || '');
  const prog = ti.program || sc.program || '';
  const args = ti.args || sc.args || [];
  let abs = '';
  if (s.transport === 'stdio') {
    if (prog && /[\\/]/.test(prog)) abs = prog;
    else {
      const fileArg = args.find(a => /\.(js|mjs|cjs|jsx|ts|py|exe|jar|rb|php|sh|bat|cmd)$/i.test(a));
      // à défaut, un chemin absolu passé en argument (ex. server-filesystem C:/Users/X)
      const dirArg = args.find(a => /^[A-Za-z]:[\\/]/.test(a) || /^\/(?![-])/.test(a));
      if (fileArg) abs = (wd ? wd + '/' : '') + String(fileArg).replace(/\\/g, '/').replace(/^\/+/, '');
      else if (dirArg) abs = dirArg;
    }
  } else if (prog) abs = prog;
  const a = normPath(abs);
  const rel = (a && wd && a.toLowerCase().startsWith(wd.toLowerCase() + '/')) ? a.slice(wd.length + 1) : '';
  return { abs: a, rel: rel, workdir: wd };
}
// URL d'un serveur HTTP — variante gardée (la constante srvUrl plus haut ne
// vérifie pas le transport et sert au bloc « Conf agent »).
function ctxUrl(s) {
  if (s.transport === 'stdio') return hybridUrl(s);
  if (s.transport !== 'http') return '';
  const ti = s.transport_info || {};
  return (ti.tls ? 'https://' : 'http://') + hostForUrl(ti.host || '127.0.0.1') + ':' + ti.port + (ti.path || '/mcp');
}
function srvCmd(s) {
  const sc = s.start_cmd || {};
  if (!sc.program) return '';
  return [sc.program].concat(sc.args || []).join(' ');
}
function srvInfoText(s) {
  const p = srvPaths(s);
  const fw = (typeof FRAMEWORKS === 'object' && FRAMEWORKS[s.framework]) ? FRAMEWORKS[s.framework].label : (s.framework || '—');
  const infoState = srvIsLocked(s)
    ? ('VERROUILLÉ (' + (srvLockKind(s) === 'bearer' ? '401 Bearer' : '401 Signature') + ')')
    : s.state;
  const L = [
    'serveur      : ' + s.label,
    'id           : ' + s.id,
    'état         : ' + infoState + (s.enabled ? '' : ' (désactivé)') + (s.auto_restart ? ' · autoboot' : ''),
    'transport    : ' + s.transport + (s.ws ? ' (WS)' : ''),
    'url          : ' + (ctxUrl(s) || '—'),
    'commande     : ' + (srvCmd(s) || '—'),
    'framework    : ' + fw,
    'langage      : ' + (s.lang || '—'),
    'version      : ' + (s.version || '—') + ' · protocole ' + (s.protocol || '—'),
    'nom annoncé  : ' + (s.server_name || '—'),
    'outils       : ' + s.tools_count + '/' + s.tools_total + ((s.tools_disabled || []).length ? ' (' + s.tools_disabled.length + ' off)' : ''),
    'latence      : ' + (s.latency_ms != null ? s.latency_ms + ' ms' : '—'),
    'pid          : ' + (s.pid != null ? s.pid : '—')
  ];
  if (p.abs) L.push('chemin       : ' + p.abs);
  if (p.rel) L.push('chemin rel.  : ' + p.rel);
  if (p.workdir) L.push('workdir      : ' + p.workdir);
  if (s.last_error) L.push('dernière err : ' + s.last_error);
  return L.join('\n');
}
async function openInExplorer(path) {
  if (!path) return;
  const j = await postAction({action: 'open_path', path: path}, {quiet: true});
  toast(j.ok ? 'explorateur ouvert' : ('échec : ' + (j.error || 'inconnu')), j.ok ? 'ok' : 'err');
}
async function fetchServerDetailsBatch(ids) {
  const out = [];
  for (const sid of ids) {
    const base = (state && state.servers ? state.servers : []).find(x => x.id === sid);
    if (!base) continue;
    try {
      const r = await fetch('/api/detail?id=' + encodeURIComponent(sid));
      if (r.ok) {
        out.push(await r.json());
        continue;
      }
    } catch (e) {}
    out.push(base);
  }
  return out;
}
function formatDetailedServerInfo(s) {
  const lines = [srvInfoText(s)];
  const tools = Array.isArray(s.tools_list) ? s.tools_list : [];
  if (tools.length) {
    lines.push('outils (' + tools.length + ') :');
    tools.forEach(t => {
      const st = t.disabled ? ' [OFF]' : '';
      const d = t.desc ? ' — ' + String(t.desc).replace(/\s+/g, ' ').trim() : '';
      lines.push('  - ' + t.name + st + d);
    });
  }
  return lines.join('\n');
}
async function copyMultiServersInfo(ids, asJson) {
  const details = await fetchServerDetailsBatch(ids);
  if (!details.length) return;
  if (asJson) {
    copyText(JSON.stringify(details, null, 2));
    toast('Infos JSON de ' + details.length + ' serveurs copi\u00e9es', 'ok', 2200);
  } else {
    const txt = details.map(formatDetailedServerInfo).join('\n\n' + '='.repeat(48) + '\n\n');
    copyText(txt);
    toast('Infos compl\u00e8tes de ' + details.length + ' serveurs copi\u00e9es', 'ok', 2200);
  }
}
function copyMultiServersMcpConfig(srvs) {
  const mcpServers = {};
  srvs.forEach(s => {
    try {
      const parsed = JSON.parse(mcpJson(s));
      if (parsed && parsed.mcpServers) {
        Object.assign(mcpServers, parsed.mcpServers);
      }
    } catch (e) {}
  });
  copyText(JSON.stringify({mcpServers}, null, 2));
  toast('Config MCP combin\u00e9e (' + srvs.length + ' serveurs) copi\u00e9e', 'ok', 2200);
}
function openBulkSrvMenu(el, ev) {
  const srvs = getSelectedServerObjects();
  if (!srvs.length) return;
  if (ev && ev.stopPropagation) ev.stopPropagation();
  const r = el && el.getBoundingClientRect ? el.getBoundingClientRect() : null;
  const fakeEv = r ? {clientX: r.left, clientY: r.bottom + 4, target: el} : (ev || {});
  multiRowCtx(fakeEv, srvs.map(s => s.id), true);
}
function openBulkToolMenu(el, ev) {
  if (!detailCache) return;
  const tools = getSelectedToolObjects();
  if (!tools.length) return;
  if (ev && ev.stopPropagation) ev.stopPropagation();
  const r = el && el.getBoundingClientRect ? el.getBoundingClientRect() : null;
  const fakeEv = r ? {clientX: r.left, clientY: r.bottom + 4, target: el} : (ev || {});
  multiToolCtx(fakeEv, detailCache.id, tools.map(t => t.name));
}
function multiRowCtx(ev, ids, allowSingle) {
  const srvs = getSelectedServerObjects(ids);
  if (!srvs.length) return;
  if (!allowSingle && srvs.length <= 1) {
    rowCtxSingle(ev, srvs[0].id);
    return;
  }
  const idList = srvs.map(s => s.id);
  const n = srvs.length;
  const items = [];
  const add = (lbl, fn, dis) => items.push({lbl: lbl, fn: fn, dis: !!dis});
  items.push({lbl: ic('activity') + ' ' + esc(n) + ' serveur' + (n > 1 ? 's' : '') + ' s\u00e9lectionn\u00e9' + (n > 1 ? 's' : ''), fn: () => {}, dis: true, hdr: true});
  add('—', null, false);
  add(ic('copy') + ' Copier toutes les infos (' + n + ')', () => bulkSrvAction('copy-info', idList));
  add(ic('copy') + ' Copier toutes les infos en JSON (' + n + ')', () => bulkSrvAction('copy-json', idList));
  add(ic('terminal') + ' Copier la config MCP combin\u00e9e (JSON)', () => bulkSrvAction('copy-mcp', idList));
  add(ic('link') + ' Copier les URLs / commandes', () => bulkSrvAction('copy-urls', idList));
  add(ic('tag') + ' Copier les noms (' + n + ')', () => bulkSrvAction('copy-names', idList));
  add('—', null, false);
  add(ic('refresh') + ' Sonder les ' + n + ' serveur' + (n > 1 ? 's' : ''), () => bulkSrvAction('refresh', idList));
  const startable = srvs.filter(s => s.can_start && s.state !== 'UP');
  if (startable.length) {
    add(ic('play') + ' D\u00e9marrer (' + startable.length + ')', () => bulkSrvAction('start', idList));
  }
  const stoppable = srvs.filter(s => (s.can_start || s.via_ssh) && s.state === 'UP');
  if (stoppable.length) {
    add(ic('stop') + ' Arr\u00eater (' + stoppable.length + ')', () => bulkSrvAction('stop', idList));
  }
  const enabledSrvs = srvs.filter(s => s.enabled);
  if (enabledSrvs.length) {
    add(ic('pause') + ' Mettre en pause (' + enabledSrvs.length + ')', () => bulkSrvAction('pause', idList));
  }
  const pausedSrvs = srvs.filter(s => !s.enabled);
  if (pausedSrvs.length) {
    add(ic('play') + ' Reprendre la supervision (' + pausedSrvs.length + ')', () => bulkSrvAction('resume', idList));
  }
  const allFav = srvs.every(s => s.favorite === true);
  add(ic('star') + (allFav ? ' Retirer des favoris (' + n + ')' : ' \u00c9pingler en favoris (' + n + ')'), () => bulkSrvAction('fav', idList));
  const autoCapable = srvs.filter(s => s.can_start);
  if (autoCapable.length) {
    const allAuto = autoCapable.every(s => s.auto_restart === true);
    add(ic('zap') + (allAuto ? ' D\u00e9sactiver l\u2019autoboot (' + autoCapable.length + ')' : ' Activer l\u2019autoboot (' + autoCapable.length + ')'), () => bulkSrvAction('auto', idList));
  }
  add('—', null, false);
  add(ic('eyeOff') + ' Masquer la s\u00e9lection (' + n + ')', () => bulkSrvAction('hide', idList));
  add(ic('trash') + ' Supprimer la s\u00e9lection (' + n + ')', () => bulkSrvAction('remove', idList));
  add('—', null, false);
  add(ic('check') + ' Tout s\u00e9lectionner (affich\u00e9s)', () => selectAllVisibleServers());
  add(ic('x') + ' Effacer la s\u00e9lection', () => clearSelectedServers());
  showMenu(ev, items);
}
function rowCtx(ev, id) {
  ev.preventDefault();
  ev.stopPropagation();
  if (selectedServers.size > 1 && selectedServers.has(id)) {
    const vis = visibleServerIds();
    const ordered = vis.filter(x => selectedServers.has(x));
    const rest = [...selectedServers].filter(x => !ordered.includes(x));
    multiRowCtx(ev, [...ordered, ...rest]);
    return;
  }
  rowCtxSingle(ev, id);
}
function rowCtxSingle(ev, id) {
  const s = (state && state.servers ? state.servers : []).find(x => x.id === id);
  if (!s) return;
  const p = srvPaths(s);
  const items = [];
  const add = (lbl, fn, dis) => items.push({lbl: lbl, fn: fn, dis: !!dis});
  if (isSwarmInstance(s) && typeof openSwarmView === 'function') {
    const openTab = (tab) => openSwarmView(tab, undefined, s.id);
    items.push({
      lbl: ic('activity') + ' Essaim Swarm \u00b7 ' + esc(s.label || s.id),
      fn: () => {},
      dis: true,
      hdr: true,
    });
    add(ic('activity') + ' Vue d\u2019ensemble (Topologie & A2A)', () => openTab('hive'));
    add(ic('monitor') + ' Agents (configur\u00e9s & cr\u00e9ation)', () => openTab('agents'));
    if (typeof swarmQuickCreate === 'function') {
      add(ic('play') + ' + Cr\u00e9er un nouvel agent ici', () => {
        openTab('agents');
        swarmQuickCreate(s.id);
      }, s.state !== 'UP');
    }
    add(ic('lock') + ' Harnais & Comptes (Local / SSH)', () => openTab('harnesses'));
    add(ic('terminal') + ' Console & Config', () => openTab('console'));
    add(ic('zap') + ' Runs & Parall\u00e8le', () => openTab('runs'));
    if (typeof swarmRefresh === 'function') {
      add(ic('refresh') + ' Actualiser l\u2019essaim', () => swarmRefresh(false));
    }
    if (typeof swarmToggleGuide === 'function') {
      add(ic('star') + ' Afficher / Masquer le Guide 3 \u00e9tapes', () => {
        if (activeView !== 'swarm') openTab('hive');
        swarmToggleGuide();
      });
    }
    add('\u2014', null, false);
    add(ic('gear') + ' Ouvrir la fiche MCP compl\u00e8te', () => select(s.id));
    add('\u2014', null, false);
  } else if (selectedId !== s.id) {
    add(ic('activity') + ' Ouvrir le d\u00e9tail', () => select(s.id));
    add('—', null, false);
  }
  add(ic('copy') + ' Copier toutes les infos', () => copyText(srvInfoText(s)));
  add(ic('terminal') + ' Copier la config MCP (JSON)', () => copyText(mcpJson(s)));
  add(ic('tag') + ' Copier le nom', () => copyText(s.label));
  if (ctxUrl(s)) add(ic('link') + " Copier l'URL", () => copyText(ctxUrl(s)));
  if (srvCmd(s)) add(ic('terminal') + ' Copier la commande', () => copyText(srvCmd(s)));
  add(ic('folder') + ' Copier le chemin', () => copyText(p.abs), !p.abs);
  add(ic('folder') + ' Copier le chemin relatif', () => copyText(p.rel), !p.rel);
  add(ic('external') + " Ouvrir dans l'explorateur", () => openInExplorer(p.abs || p.workdir), !(p.abs || p.workdir));
  add('—', null, false);
  const upd = srvUpdateInfo(s);
  if (upd.hasUpdate) {
    add(ic('download') + ' Mettre \u00e0 jour (' + esc(fmtStoreVer(upd.currentVer)) + ' \u2192 ' + esc(fmtStoreVer(upd.latestVer)) + ')',
        () => updateServerDirect(upd.storeId, upd.host, s.id));
  }
  if (s.can_start) {
    add(s.state === 'UP' ? ic('stop') + ' Arrêter ce serveur' : ic('play') + ' Démarrer ce serveur',
        () => act(s.state === 'UP' ? 'kill' : 'start', s.id));
  } else if (s.via_ssh && s.state === 'UP') {
    add(ic('stop') + ' Arrêter ce serveur', () => act('kill', s.id));
  }
  add(ic('refresh') + ' Sonder maintenant', () => act('refresh', s.id));
  if (s.origin !== 'seed' && (s.transport === 'http' || s.transport === 'stdio')) {
    add(ic('gear') + ' Configurer\u2026', () => configureServerCredentials(s.id));
  }
  if (s.origin !== 'seed' && s.transport === 'http' && s.can_start) {
    add(ic('terminal') + ' Variables d\u2019environnement\u2026', () => configureEnvServer(s.id, 'local'));
  }
  add(s.enabled ? ic('pause') + ' Mettre en pause' : ic('play') + ' Reprendre la supervision',
      () => act('toggle', s.id));
  add(ic('star') + (s.favorite ? ' Retirer des favoris' : ' \u00c9pingler en favori'),
      () => setFavorite(s.id, !s.favorite));
  if (s.can_start) {
    add(ic('zap') + (s.auto_restart ? ' D\u00e9sactiver l\u2019autoboot' : ' Activer l\u2019autoboot'),
        () => setAuto(s.id, !s.auto_restart));
  }
  // Section « Sécurité de CE serveur » : auth MCP Control -> CE serveur seul
  // (RFC 9421 / Ed25519 + variables d'env). À ne pas confondre avec l'écran
  // Accès, qui protège la passerelle (clients IA -> TOUS les serveurs).
  add('—', null, false);
  items.push({lbl: ic('lock') + ' S\u00e9curit\u00e9 de CE serveur uniquement', fn: () => {}, dis: true, hdr: true});
  if (s.transport === 'http') {
    if (s.paired) {
      add(ic('check') + ' Verrouill\u00e9 : n\u2019ob\u00e9it qu\u2019\u00e0 MCP Control (cl\u00e9 ' + esc(s.auth_keyid || 'mcc-server') + ')', null, true);
      add(ic('copy') + ' Copier la cl\u00e9 de ce serveur', () => copyMcpIdentity(s));
      add(ic('refresh') + ' Changer la cl\u00e9 de ce serveur (r\u00e9-appairer)', () => serverRepair(s.id));
      add(ic('trash') + ' D\u00e9verrouiller ce serveur (retirer l\u2019auth)', () => serverUnpair(s.id));
    } else {
      add(ic('shield') + ' Verrouiller ce serveur (n\u2019accepter que MCP Control)', () => serverPair(s.id));
      add(ic('copy') + ' Copier la cl\u00e9 MCP Control (\u00e0 coller dans ce serveur)', () => copyMcpIdentity(s));
    }
  } else {
    add(ic('copy') + ' Copier la cl\u00e9 MCP Control (\u00e0 coller dans ce serveur)', () => copyMcpIdentity(s));
  }
  if (s.transport === 'stdio' || s.can_start) {
    const envOn = hasAuthEnv(s);
    add(
      ic('terminal') + (envOn
        ? ' Ne plus donner la cl\u00e9 \u00e0 ce serveur au d\u00e9marrage'
        : ' Donner la cl\u00e9 \u00e0 ce serveur au d\u00e9marrage (env)'),
      () => toggleServerAuthEnv(s.id, !envOn)
    );
  }
  add(ic('shield') + ' Acc\u00e8s de TOUS les serveurs (passerelle)\u2026', () => openAccessDlg(false));
  add('—', null, false);
  add(ic('eyeOff') + ' Masquer', () => hideServer(s.id));
  add(ic('trash') + ' Supprimer', () => (s.origin === 'seed' ? removeSeedForever(s.id) : removeSrv(s.id)));
  showMenu(ev, items);
}
// Affiche un menu d'entrées {lbl, fn, dis} à la position du curseur (via data-x/data-y : 0 style inline).
const CTX_X_STEPS = [16,48,80,112,144,176,208,240,272,304,336,368,400,448,512,576,640,704,768,832,896,960,1024,1120,1216,1312,1408,1504,1600,1632,1664,1696,1728,1760,1792,1824,1856,1888,1920,1952,1984,2016,2048,2080,2112,2144,2176,2208,2240,2272,2304,2336,2368,2400,2432,2464,2496];
const CTX_Y_STEPS = [16,48,80,112,144,176,208,240,272,304,336,368,400,448,512,576,640,704,768,832,864,896,928,960,992,1024,1056,1088,1120,1152,1184,1216,1248,1280,1312,1344,1376];
function snapStepFloor(val, steps) {
  let best = steps[0];
  for (let i = 0; i < steps.length; i++) {
    if (steps[i] <= val) best = steps[i];
    else break;
  }
  return best;
}
function showMenu(ev, items) {
  const m = document.getElementById('ctxmenu');
  if (!m) return;
  ctxOpener = document.activeElement;
  ctxItems = items;
  m.innerHTML = items.map((it, i) => it.lbl === '—'
    ? '<div class="ctxsep" role="separator"></div>'
    : '<div class="ctxitem' + (it.dis ? ' dis' : '') + (it.hdr ? ' ctx-hdr' : '') + '" role="menuitem" tabindex="-1" data-act="ctx-item" data-i="' + i + '"' + (it.dis ? ' aria-disabled="true"' : '') + '>' + it.lbl + '</div>').join('');
  m.hidden = false;
  const w = m.offsetWidth || 260, h = m.offsetHeight || 220;
  let cx = ev.clientX || 0, cy = ev.clientY || 0;
  if (!cx && !cy && ev.target && ev.target.getBoundingClientRect) {
    const r = ev.target.getBoundingClientRect();
    cx = r.left + 16;
    cy = r.bottom + 4;
  }
  const maxX = Math.max(16, window.innerWidth - w - 8);
  const maxY = Math.max(16, window.innerHeight - h - 8);
  const x = Math.max(16, Math.min(cx || 16, maxX));
  const y = Math.max(16, Math.min(cy || 16, maxY));
  m.dataset.x = String(snapStepFloor(x, CTX_X_STEPS));
  m.dataset.y = String(snapStepFloor(y, CTX_Y_STEPS));
  const first = m.querySelector('.ctxitem:not(.dis)');
  if (first) first.focus();
}
// Clic droit sur un ou plusieurs OUTILS du panneau de détail.
function formatToolInfoText(srvLabel, t) {
  const lines = [
    'outil       : ' + t.name + (t.disabled ? ' [OFF]' : ' [ON]'),
    'serveur     : ' + srvLabel,
  ];
  if (t.desc) lines.push('description : ' + String(t.desc).replace(/\s+/g, ' ').trim());
  if (t.input_schema) {
    lines.push('inputSchema :\n' + JSON.stringify(t.input_schema, null, 2));
  }
  return lines.join('\n');
}
function multiToolCtx(ev, id, names) {
  const tools = getSelectedToolObjects(names);
  const n = tools.length;
  const nameList = tools.map(t => t.name);
  const items = [];
  const add = (lbl, fn, dis) => items.push({lbl: lbl, fn: fn, dis: !!dis});
  items.push({lbl: ic('terminal') + ' ' + esc(n) + ' outil' + (n > 1 ? 's' : '') + ' s\u00e9lectionn\u00e9' + (n > 1 ? 's' : ''), fn: () => {}, dis: true, hdr: true});
  add('—', null, false);
  add(ic('copy') + ' Copier toutes les infos (' + n + ')', () => bulkToolAction('copy-info', id, nameList));
  add(ic('copy') + ' Copier les sch\u00e9mas JSON (' + n + ')', () => bulkToolAction('copy-schema', id, nameList));
  add(ic('tag') + ' Copier les noms (' + n + ')', () => bulkToolAction('copy-names', id, nameList));
  add(ic('copy') + ' Copier \u00ab serveur.outil \u00bb (' + n + ')', () => bulkToolAction('copy-refs', id, nameList));
  add('—', null, false);
  const allExpanded = tools.every(t => expandedTools.has(id + '::' + t.name));
  add(ic('search') + (allExpanded ? ' Replier la s\u00e9lection (' + n + ')' : ' D\u00e9plier la s\u00e9lection (' + n + ')'),
    () => bulkToolAction(allExpanded ? 'collapse' : 'expand', id, nameList));
  const offTools = tools.filter(t => t.disabled);
  if (offTools.length) {
    add(ic('check') + ' R\u00e9activer la s\u00e9lection (' + offTools.length + ')', () => bulkToolAction('on', id, nameList));
  }
  const onTools = tools.filter(t => !t.disabled);
  if (onTools.length) {
    add(ic('x') + ' D\u00e9sactiver la s\u00e9lection (' + onTools.length + ')', () => bulkToolAction('off', id, nameList));
  }
  add('—', null, false);
  add(ic('check') + ' Tout s\u00e9lectionner (affich\u00e9s)', () => selectAllVisibleTools());
  add(ic('x') + ' Effacer la s\u00e9lection', () => clearSelectedTools());
  showMenu(ev, items);
}
function toolCtx(ev, id, name) {
  ev.preventDefault();
  ev.stopPropagation();
  if (selectedTools.size > 1 && selectedTools.has(name)) {
    const vis = visibleToolNames();
    const ordered = vis.filter(x => selectedTools.has(x));
    const rest = [...selectedTools].filter(x => !ordered.includes(x));
    multiToolCtx(ev, id, [...ordered, ...rest]);
    return;
  }
  // state.servers ne porte PAS tools_list : seul detailCache l'expose.
  const s = (state && state.servers ? state.servers : []).find(x => x.id === id) || {};
  const d = (detailCache && detailCache.id === id) ? detailCache : {};
  const t = (d.tools_list || []).find(x => x.name === name) || {name: name, desc: ''};
  const expKey = id + '::' + name;
  const isExp = expandedTools.has(expKey);
  const items = [];
  const add = (lbl, fn, dis) => items.push({lbl: lbl, fn: fn, dis: !!dis});
  add(ic('search') + (isExp ? ' Replier l\u2019inspecteur' : ' Inspecter le sch\u00e9ma & tester'), () => {
    if (expandedTools.has(expKey)) expandedTools.delete(expKey);
    else expandedTools.add(expKey);
    refreshToolsBox();
  });
  add('—', null, false);
  add(ic('copy') + " Copier le nom de l'outil", () => copyText(name));
  add(ic('copy') + ' Copier « serveur.outil »', () => copyText((d.label || s.label || id) + '.' + name));
  if (t.desc) add(ic('copy') + ' Copier la description', () => copyText(t.desc));
  add(ic('copy') + ' Copier le sch\u00e9ma JSON', () => copyToolSchema(name));
  add(ic('terminal') + " Copier l'appel JSON-RPC", () => copyToolRpc(name));
  if (ctxUrl(s)) add(ic('link') + " Copier l'URL + outil", () => copyText(ctxUrl(s) + '   # outil : ' + name));
  add('—', null, false);
  add(t.disabled ? ic('check') + ' Réactiver cet outil' : ic('x') + ' Désactiver cet outil',
      () => toggleTool(id, name));
  showMenu(ev, items);
}
// Clic droit : délégation (plus fiable que des attributs inline sur du HTML
// régénéré à chaque rendu). Ligne serveur → menu serveur, ligne outil → menu outil.
document.addEventListener('contextmenu', (ev) => {  const t = ev.target && ev.target.closest ? ev.target : null;
  if (!t) return;
  const row = t.closest('.srow');
  if (row && row.dataset.id) { ev.preventDefault(); ev.stopPropagation(); rowCtx(ev, row.dataset.id); return; }
  if (row && row.dataset.inst && row.dataset.name && typeof swarmAgentCtx === 'function') {
    ev.preventDefault(); ev.stopPropagation();
    swarmAgentCtx(ev, row.dataset.inst, row.dataset.name, row.dataset.runner || '');
    return;
  }
  const tool = t.closest('.tool');
  if (tool && tool.dataset.tool && selectedId) {
    ev.preventDefault(); ev.stopPropagation(); toolCtx(ev, selectedId, tool.dataset.tool);
  }
});
// Diagnostic : une exception JS non capturée s'écrit dans le TITRE de la
// fenêtre (lisible depuis l'extérieur, ex. PowerShell MainWindowTitle) — le
// webview n'a pas de console accessible sur la build packagée.
window.addEventListener('error', (e) => {
  try { document.title = 'JSERR ' + (e.message || e.error || 'inconnu'); } catch (_) {}
});
window.addEventListener('unhandledrejection', (e) => {
  try { document.title = 'JSERR promesse ' + ((e.reason && e.reason.message) || e.reason || 'inconnu'); } catch (_) {}
});
/* Délégation centrale (lot S2) : un écouteur par TYPE d'événement sur le
   document — plus aucun attribut on* dans la page. Le menu contextuel se
   ferme au clic hors de lui ; l'action du contrôle cliqué passe par la table
   ACT (plus bas). Les plis <details> n'ont pas d'événement `toggle` qui
   bouillonne : on enregistre leur état après le clic sur <summary>.
   Ordre : tous les gestionnaires sont des déclarations hoistées, et ACT
   n'est lue qu'à l'événement — après l'exécution complète du script. */
document.addEventListener('click', (ev) => {
  const t = ev.target;
  if (!t || !t.closest) return;
  if (!t.closest('#ctxmenu')) ctxClose();
  runAction(ev);
});
document.addEventListener('toggle', (ev) => {
  const d = ev.target;
  if (d && d.matches && d.matches('details.fold[data-fold]')) saveFold(d);
}, true);
document.addEventListener('change', runAction);
document.addEventListener('input', runAction);
document.addEventListener('submit', (ev) => { ev.preventDefault(); runAction(ev); });
// Glisser-déposer : les événements HTML5 bouillonnent, on résout la cible au
// plus proche porteur de la classe attendue (ligne serveur ou en-tête de groupe).
const closestOf = (ev, sel) => (ev.target && ev.target.closest ? ev.target.closest(sel) : null);
document.addEventListener('dragstart', (ev) => {
  const r = closestOf(ev, '.srow[data-id]');
  if (r) rowDragStart(ev, r, r.dataset.id);
});
document.addEventListener('dragover', (ev) => {
  const r = closestOf(ev, '.srow[data-id]');
  if (r) { rowDragOver(ev, r); return; }
  const g = closestOf(ev, '.grphead[data-key]');
  if (g) groupDragOver(ev, g);
});
document.addEventListener('dragleave', (ev) => {
  const r = closestOf(ev, '.srow[data-id]');
  if (r) rowDragLeave(ev, r);
  const g = closestOf(ev, '.grphead[data-key]');
  if (g) groupDragLeave(ev, g);
});
document.addEventListener('drop', (ev) => {
  const r = closestOf(ev, '.srow[data-id]');
  if (r) { rowDrop(ev, r); return; }
  const g = closestOf(ev, '.grphead[data-key]');
  if (g) groupDrop(ev, g, g.dataset.key);
});
document.addEventListener('dragend', (ev) => {
  const r = closestOf(ev, '.srow[data-id]');
  if (r) rowDragEnd(ev, r);
});
/* Navigation clavier complète (WCAG 2.2 AA) :
   - Flèches ←/→/↑/↓ dans role="tablist" (Détail, Réglages, Accès)
   - Flèches ↑/↓, Entrée et Alt+↑/Alt+↓ (réordonner) sur les lignes .srow de l'explorateur
   - Ctrl+B : replier / déplier l'explorateur
   - Échap : ferme menu contextuel ou efface filtre et restaure le focus */
document.addEventListener('keydown', (e) => {
  if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'b') {
    e.preventDefault();
    toggleExplorer();
    return;
  }
  const el = document.activeElement;
  const ctxMenu = document.getElementById('ctxmenu');
  if (ctxMenu && !ctxMenu.hidden) {
    const items = [...ctxMenu.querySelectorAll('.ctxitem:not(.dis)')];
    const idx = items.indexOf(el);
    if (e.key === 'Escape') {
      e.preventDefault();
      ctxClose(true);
      return;
    }
    if (e.key === 'Tab') {
      ctxClose(false);
      return;
    }
    if (items.length && (e.key === 'ArrowDown' || e.key === 'ArrowUp' || e.key === 'Home' || e.key === 'End')) {
      e.preventDefault();
      let next = 0;
      if (e.key === 'ArrowDown') next = idx >= 0 ? (idx + 1) % items.length : 0;
      else if (e.key === 'ArrowUp') next = idx >= 0 ? (idx - 1 + items.length) % items.length : items.length - 1;
      else if (e.key === 'End') next = items.length - 1;
      items[next].focus();
      return;
    }
    if ((e.key === 'Enter' || e.key === ' ') && idx >= 0) {
      e.preventDefault();
      items[idx].click();
      return;
    }
  }
  const discMenu = document.getElementById('discoverMenu');
  const tbDisc = document.getElementById('tbDiscover');
  if (discMenu && !discMenu.hidden) {
    const items = [...discMenu.querySelectorAll('.tb-menu-item:not([disabled])')];
    const idx = items.indexOf(el);
    if (e.key === 'Escape') {
      e.preventDefault();
      closeDiscoverMenu();
      if (tbDisc) tbDisc.focus();
      return;
    }
    if (e.key === 'Tab') {
      closeDiscoverMenu();
    } else if (items.length && (e.key === 'ArrowDown' || e.key === 'ArrowUp' || e.key === 'Home' || e.key === 'End')) {
      e.preventDefault();
      let next = 0;
      if (e.key === 'ArrowDown') next = idx >= 0 ? (idx + 1) % items.length : 0;
      else if (e.key === 'ArrowUp') next = idx >= 0 ? (idx - 1 + items.length) % items.length : items.length - 1;
      else if (e.key === 'End') next = items.length - 1;
      items[next].focus();
      return;
    }
  } else if (el === tbDisc && e.key === 'ArrowDown') {
    e.preventDefault();
    toggleDiscoverMenu();
    return;
  }
  if ((e.key === 'ContextMenu' || (e.shiftKey && e.key === 'F10')) && el) {
    const rowCtxEl = el.closest ? el.closest('.srow[data-id]') : null;
    if (rowCtxEl) {
      e.preventDefault();
      rowCtx({preventDefault(){}, stopPropagation(){}, target: rowCtxEl}, rowCtxEl.dataset.id);
      return;
    }
    const toolCtxEl = el.closest ? el.closest('.tool[data-tool]') : null;
    if (toolCtxEl && selectedId) {
      e.preventDefault();
      toolCtx({preventDefault(){}, stopPropagation(){}, target: toolCtxEl}, selectedId, toolCtxEl.dataset.tool);
      return;
    }
  }
  if (el && el.getAttribute && el.getAttribute('role') === 'button' && el.dataset && el.dataset.act && (e.key === 'Enter' || e.key === ' ')) {
    e.preventDefault();
    el.click();
    return;
  }
  if (el && el.getAttribute && el.getAttribute('role') === 'tab') {
    const tablist = el.closest('[role="tablist"]');
    if (tablist && (e.key === 'ArrowRight' || e.key === 'ArrowLeft' || e.key === 'ArrowDown' || e.key === 'ArrowUp' || e.key === 'Home' || e.key === 'End')) {
      const tabs = [...tablist.querySelectorAll('[role="tab"]:not([disabled])')];
      const idx = tabs.indexOf(el);
      if (idx >= 0 && tabs.length > 1) {
        e.preventDefault();
        let next = idx;
        if (e.key === 'ArrowRight' || e.key === 'ArrowDown') next = (idx + 1) % tabs.length;
        else if (e.key === 'ArrowLeft' || e.key === 'ArrowUp') next = (idx - 1 + tabs.length) % tabs.length;
        else if (e.key === 'Home') next = 0;
        else if (e.key === 'End') next = tabs.length - 1;
        const target = tabs[next];
        target.focus();
        target.click();
        return;
      }
    }
  }
  const row = el && el.closest ? el.closest('.srow[data-id]') : null;
  if (row) {
    if (e.altKey && (e.key === 'ArrowUp' || e.key === 'ArrowDown')) {
      e.preventDefault();
      const id = row.dataset.id;
      const localRows = [...document.querySelectorAll('#srvList .srow[data-id]')];
      const ids = localRows.map(r => r.dataset.id);
      const idx = ids.indexOf(id);
      const swapIdx = e.key === 'ArrowUp' ? idx - 1 : idx + 1;
      if (idx >= 0 && swapIdx >= 0 && swapIdx < ids.length) {
        const tmp = ids[idx]; ids[idx] = ids[swapIdx]; ids[swapIdx] = tmp;
        // Fusionner les serveurs masqués/filtrés pour ne jamais perdre leur ordre [M-16]
        const fullIds = [...ids];
        if (state && Array.isArray(state.servers)) {
          for (const s of state.servers) {
            if (!fullIds.includes(s.id)) fullIds.push(s.id);
          }
        }
        manualOrder = null;
        const sel = document.getElementById('sortSel');
        if (sel) sel.value = 'manuel';
        postReorder(fullIds).then(() => {
          const movedEl = document.querySelector(`#srvList .srow[data-id="${CSS.escape(id)}"]`);
          if (movedEl) movedEl.focus();
        });
      }
      return;
    }
    if (!e.altKey && (e.key === 'ArrowUp' || e.key === 'ArrowDown' || e.key === 'Home' || e.key === 'End')) {
      e.preventDefault();
      const allRows = [...document.querySelectorAll('#explorer .grpbody:not(.closed) .srow[data-id]')];
      if (!allRows.length) return;
      const idx = allRows.indexOf(row);
      let next = idx;
      if (e.key === 'ArrowDown') next = Math.min(allRows.length - 1, idx + 1);
      else if (e.key === 'ArrowUp') next = Math.max(0, idx - 1);
      else if (e.key === 'Home') next = 0;
      else if (e.key === 'End') next = allRows.length - 1;
      if (next >= 0 && next < allRows.length) allRows[next].focus();
      return;
    }
    if ((e.key === 'Enter' || e.key === ' ') && el === row) {
      e.preventDefault();
      handleServerClick(row.dataset.id, e);
      return;
    }
  }
  if (e.key === 'Escape') {
    if (document.querySelector('dialog[open]')) return;
    if (selectedServers.size > 0 || selectedTools.size > 0) {
      if (selectedServers.size > 0) clearSelectedServers();
      if (selectedTools.size > 0) clearSelectedTools();
      return;
    }
    const f = document.getElementById('srvFilter');
    if (f && (f.value || document.activeElement === f)) {
      f.value = '';
      renderServers();
    }
    return;
  }
  const typing = el && (el.tagName === 'INPUT' || el.tagName === 'TEXTAREA'
    || el.tagName === 'SELECT' || el.isContentEditable);
  if (!typing && (e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'a') {
    if (!document.querySelector('dialog[open]')) {
      const inExpl = el && el.closest && el.closest('#explorer');
      const inTools = el && el.closest && (el.closest('#toolsRowsBox') || el.closest('.tools-bar') || el.closest('#toolsBulkBar'));
      if (inExpl && visibleServerIds().length) {
        e.preventDefault();
        selectAllVisibleServers();
        return;
      }
      if (inTools && visibleToolNames().length) {
        e.preventDefault();
        selectAllVisibleTools();
        return;
      }
    }
  }
  const isCtrlK = (e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'k';
  if (isCtrlK || (!typing && e.key === '/')) {
    const openDlg = document.querySelector('dialog[open]');
    const storeDlg = document.getElementById('storeDlg');
    const palDlg = document.getElementById('cmdPal');
    if (openDlg && openDlg === palDlg) {
      // Ctrl+K dans la palette ouverte : la refermer (bascule).
      if (isCtrlK) { e.preventDefault(); closeCmdPalette(); }
      return;
    }
    if (openDlg && (!storeDlg || openDlg !== storeDlg)) return;
    if (storeDlg && storeDlg.open) {
      e.preventDefault();
      const ss = document.getElementById('storeSearch');
      if (ss) { ss.focus(); ss.select(); }
      return;
    }
    // Ctrl+K : palette de commandes (même depuis un champ) ; « / » : filtre de l'explorateur.
    if (isCtrlK) { e.preventDefault(); openCmdPalette(); return; }
    if (typing) return;
    e.preventDefault();
    const f = document.getElementById('srvFilter');
    if (f) { f.focus(); f.select(); }
  }
});
window.addEventListener('resize', ctxClose);

