// Chip du langage MCP (inféré : commande stdio ou en-têtes HTTP) — monogramme coloré façon logo
const LANG_META = {
  node:   { t: 'JS',  c: '#dcc94f', n: 'Node.js / TypeScript' },
  python: { t: 'PY',  c: '#3fb950', n: 'Python' },
  rust:   { t: 'RS',  c: '#f97316', n: 'Rust' },
  go:     { t: 'GO',  c: '#00add8', n: 'Go' },
  java:   { t: 'JV',  c: '#e76f00', n: 'Java' },
  dotnet: { t: 'C#',  c: '#512bd4', n: '.NET' },
  ruby:   { t: 'RB',  c: '#cc342d', n: 'Ruby' },
  php:    { t: 'PHP', c: '#777bb4', n: 'PHP' },
};
// Glyphe Rust : « R » dans un engrenage (lecture de l'icône .rs des éditeurs).
// NB : attributs en simples quotes — guillemet-double suivi de dièse interdit
// dans ce bloc (cette séquence fermerait la raw string Rust d'INDEX_HTML).
const RUST_LOGO = "<svg class='rustlogo' viewBox='0 0 24 24' aria-hidden='true'><g stroke='#f97316' stroke-width='1.4' stroke-linecap='round' fill='none'><circle cx='12' cy='12' r='7.9'/><path d='M19.9 12h2M17.6 17.6l1.4 1.4M12 19.9v2M6.4 17.6 5 19M4.1 12h-2M6.4 6.4 5 5M12 4.1v-2M17.6 6.4 19 5'/></g><text x='12' y='16.2' text-anchor='middle' font-size='12' font-weight='800' font-family='inherit' fill='#f97316'>R</text></svg>";
/* Logos langages embarqués (marques officielles en SVG minimal) :
   JS = carré jaune officiel ECMAScript ; Python = les deux serpents (la forme
   bleue est répétée pivotée de 180°, comme le vrai logo) ; Go = tuile cyan
   officielle ; .NET = carré violet officiel ; Java = la tasse fumante ;
   Ruby = le gem facetté ; PHP = l'ellipse violette. NB : attributs en simples
   quotes — guillemet-double suivi de dièse interdit dans ce bloc (fermerait la
   raw string Rust d'INDEX_HTML). */
const PY_PATH = "M11.8 2.1c-2.6 0-4.7 1.1-4.7 3.2v2.6h4.9v.9H5.1c-2.1 0-3.8 1.6-3.8 4.4 0 2.9 1.5 4.5 3.6 4.5h2v-2.8c0-1.9 1.6-3.5 3.5-3.5h4.4c1.6 0 2.9-1.3 2.9-2.9V5.3c0-2.1-2.1-3.2-4.7-3.2h-1.2z";
const LANG_LOGOS = {
  rust: RUST_LOGO,
  node: "<svg class='langlogo' viewBox='0 0 24 24' aria-hidden='true'><rect x='1.5' y='1.5' width='21' height='21' rx='3.5' fill='#dcc94f'/><text x='12' y='16.6' text-anchor='middle' font-size='10.5' font-weight='800' font-family='inherit' fill='#221e08'>JS</text></svg>",
  python: "<svg class='langlogo' viewBox='0 0 24 24' aria-hidden='true'><g><path fill='#3776ab' d='" + PY_PATH + "'/><circle cx='9.7' cy='5' r='.95' fill='#fff'/><g transform='rotate(180 12 12)'><path fill='#ffd43b' d='" + PY_PATH + "'/><circle cx='9.7' cy='5' r='.95' fill='#fff'/></g></g></svg>",
  go: "<svg class='langlogo' viewBox='0 0 24 24' aria-hidden='true'><rect x='1.5' y='1.5' width='21' height='21' rx='3.5' fill='#00add8'/><text x='12' y='16.2' text-anchor='middle' font-size='10' font-weight='800' font-family='inherit' fill='#fff'>GO</text></svg>",
  java: "<svg class='langlogo' viewBox='0 0 24 24' aria-hidden='true'><path fill='#f89820' d='M12.4 2.4c-.6 1.4.1 2.4 1.2 3.1 1.1.8 1.7 1.8 1.3 3 1.2-.7 1.6-2.1.8-3.3-.6-1-2-1.7-3.3-2.8z'/><path fill='#f89820' d='M9.4 7c-.5 1.1.1 2 1.1 2.5.9.6 1.4 1.4 1 2.4 1.1-.6 1.5-1.8.8-2.8-.6-.9-1.8-1.4-2.9-2.1z'/><path fill='#5382a1' d='M7.2 12.1h9.3v4.7c0 2.3-1.9 4.2-4.2 4.2h-.9c-2.3 0-4.2-1.9-4.2-4.2z'/><path fill='none' stroke='#5382a1' stroke-width='1.3' stroke-linecap='round' d='M16.9 13.4h1.2c1.1 0 2 .9 2 2s-.9 2-2 2h-1.3'/></svg>",
  dotnet: "<svg class='langlogo' viewBox='0 0 24 24' aria-hidden='true'><rect x='1.5' y='1.5' width='21' height='21' rx='3.5' fill='#512bd4'/><text x='12' y='15.4' text-anchor='middle' font-size='6.4' font-weight='700' font-family='inherit' fill='#fff'>.NET</text></svg>",
  ruby: "<svg class='langlogo' viewBox='0 0 24 24' aria-hidden='true'><path fill='#cc342d' d='M7.2 4.5h9.6l3.7 4.6L12 20.5 3.5 9.1z'/><path fill='#e9655c' d='M7.2 4.5h9.6L12 9.5z'/><path fill='#a72b24' d='M3.5 9.1h17L12 20.5z' opacity='.4'/><path fill='none' stroke='#fff' stroke-opacity='.4' stroke-width='.7' d='M7.2 4.5 12 9.5l4.8-5M12 9.5v11M3.5 9.1h17'/></svg>",
  php: "<svg class='langlogo' viewBox='0 0 24 24' aria-hidden='true'><ellipse cx='12' cy='12' rx='10.6' ry='6.2' fill='#777bb4'/><text x='12' y='14.2' text-anchor='middle' font-size='6.2' font-weight='700' font-style='italic' font-family='inherit' fill='#fff'>php</text></svg>",
};
function langChip(s) {
  const logo = LANG_LOGOS[s.lang];
  if (!logo) return '<span class="langchip unk" aria-label="Langage non d\u00e9tect\u00e9" title="Langage non d\u00e9tect\u00e9 (ni commande ni en-t\u00eates ni process)">?</span>';
  const m = LANG_META[s.lang];
  const name = m ? m.n : s.lang;
  return `<span class="rustwrap" title="Langage inféré : ${esc(name)}">${logo}</span>`;
}

// Petit logo Docker (baleine officielle) lorsque le serveur MCP tourne dans un conteneur.
const DOCKER_LOGO = "<svg class='dockerlogo' viewBox='0 0 24 24' aria-hidden='true'><path fill='#2496ED' d='M13.983 11.078h2.119a.186.186 0 00.186-.185V9.006a.186.186 0 00-.186-.186h-2.119a.185.185 0 00-.185.185v1.888c0 .102.083.185.185.185m-2.954-5.43h2.118a.186.186 0 00.186-.186V3.574a.186.186 0 00-.186-.185h-2.118a.185.185 0 00-.185.185v1.888c0 .102.082.185.185.186m0 2.716h2.118a.187.187 0 00.186-.186V6.29a.186.186 0 00-.186-.185h-2.118a.185.185 0 00-.185.185v1.887c0 .102.082.185.185.186m-2.93 0h2.12a.186.186 0 00.184-.186V6.29a.185.185 0 00-.185-.185H8.1a.185.185 0 00-.185.185v1.887c0 .102.083.185.185.186m-2.964 0h2.119a.186.186 0 00.185-.186V6.29a.185.185 0 00-.185-.185H5.136a.186.186 0 00-.186.185v1.887c0 .102.084.185.186.186m5.893 2.715h2.118a.186.186 0 00.186-.185V9.006a.186.186 0 00-.186-.186h-2.118a.185.185 0 00-.185.185v1.888c0 .102.082.185.185.185m-2.93 0h2.12a.185.185 0 00.184-.185V9.006a.185.185 0 00-.184-.186h-2.12a.185.185 0 00-.184.185v1.888c0 .102.083.185.185.185m-2.964 0h2.119a.185.185 0 00.185-.185V9.006a.185.185 0 00-.185-.186H5.136a.186.186 0 00-.186.186v1.887c0 .102.084.185.186.185m-2.92 0h2.12a.185.185 0 00.184-.185V9.006a.185.185 0 00-.184-.186h-2.12a.186.186 0 00-.185.186v1.887c0 .102.084.185.185.185M23.763 9.89c-.065-.051-.672-.51-1.954-.51-.338.001-.676.03-1.01.087-.248-1.7-1.653-2.53-1.716-2.566l-.344-.199-.226.327c-.284.438-.49.922-.612 1.43-.23.97-.09 1.882.403 2.661-.595.332-1.55.413-1.744.42H.751a.751.751 0 00-.75.748 11.376 11.376 0 00.692 4.062c.545 1.428 1.355 2.48 2.41 3.124 1.18.723 3.1 1.137 5.275 1.137.983.003 1.963-.086 2.93-.266a12.248 12.248 0 003.823-1.389c.98-.567 1.86-1.288 2.61-2.136 1.252-1.418 1.998-2.997 2.553-4.4h.221c1.372 0 2.215-.549 2.68-1.009.309-.293.55-.65.707-1.046l.098-.288Z'/></svg>";
function dockerBadge(s, verbose) {
  if (!s || !s.in_container) return '';
  const tip = s.container_name
    ? 'Conteneur Docker (' + s.container_name + ')'
    : 'Ex\u00e9cut\u00e9 dans un conteneur Docker';
  if (!verbose) {
    return `<span class="dockerwrap" role="img" aria-label="${esc(tip)}" title="${esc(tip)}">${DOCKER_LOGO}</span>`;
  }
  const lbl = s.container_name ? 'Docker \u00b7 ' + s.container_name : 'Docker';
  return `<span class="tag docker" title="${esc(tip)}">${DOCKER_LOGO}<span>${esc(lbl)}</span></span>`;
}

// Badge du type de MCP : STDIO / HTTP / WS — trois modes, point.
// HTTP couvre le streamable JSON et les réponses encodées SSE (FastMCP).
function typeBadge(s) {
  // Trois modes affichés, point : STDIO / HTTP / WS. Le streamable JSON et les
  // réponses encodées SSE (FastMCP) sont tous les deux « HTTP » — pas de badge
  // séparé. Le framework (LiteMCP/FastMCP) a son propre badge.
  if (s.transport === 'stdio') return '<span class="tag stdio" title="Transport stdio (process local)">STDIO</span>';
  const h = s.transport_info && s.transport_info.host;
  const lan = (h && !isLoopbackHost(h)) ? '\u00b7LAN' : '';
  const via = s.via_ssh ? '\u00b7SSH' : '';
  const viaTip = s.via_ssh ? ' — sondé via SSH depuis la machine (interne)' : '';
  const suffix = (lan ? ' — serveur distant (LAN)' : '') + viaTip;
  const tls = !!(s.transport_info && s.transport_info.tls);
  if (s.ws) return `<span class="tag ws" title="WebSocket — le serveur accepte une upgrade WS (101)${suffix}">WS${lan}${via}</span>`;
  return `<span class="tag ${tls ? 'https' : 'http'}" title="${tls ? 'HTTPS (TLS) streamable' : 'HTTP streamable'}${suffix}">${tls ? 'HTTPS' : 'HTTP'}${lan}${via}</span>`;
}

// Badge du framework détecté par fingerprint :
// - litemcp : initialize répondu 2026-07-28 SANS négocier + sonde /health « ok » ;
// - fastmcp : réponses initialize encodées SSE + endpoint /sse legacy co-servi
//   (signature httpStream de mcp-proxy/FastMCP). La spec MCP utilisée par le
//   serveur (s.protocol) est exposée dans le tooltip et le détail.
// Table des frameworks MCP (id → {label, lang}) chargée depuis /api/frameworks :
// une seule source de vérité côté Rust, pas de liste dupliquée en JS.
let FRAMEWORKS = {};
async function loadFrameworks() {
  try {
    const r = await fetch('/api/frameworks');
    if (!r.ok) return;
    const j = await r.json();
    (j.frameworks || []).forEach(f => { FRAMEWORKS[f.id] = f; });
    if (state) { render(); if (selectedId && detailCache) renderDetail(); }
  } catch (e) { /* hors ligne : les badges afficheront l'id brut */ }
}
function frameworkBadge(s) {
  if (!s.framework) return '';
  const f = FRAMEWORKS[s.framework] || {label: s.framework, lang: s.lang || '?'};
  const h = s.transport_info && s.transport_info.host;
  const lan = (h && !isLoopbackHost(h)) ? ' — serveur distant (LAN)' : '';
  const tip = `Framework ${esc(f.label)} · ${esc(f.lang)}${lan}`;
  // LiteMCP est le seul badge qui garde un halo (classe .litemcp, animation glow).
  if (s.framework === 'litemcp') {
    return `<span class="tag litemcp" title="${tip}">${esc(f.label)}</span>`;
  }
  // Les autres badges prennent la couleur du LANGAGE du framework, comme les
  // puces de code : la classe .fw-<lang> porte couleur, bordure et fond (fin des
  // styles en ligne — CSP style-src 'self').
  const lk = LANG_META[f.lang] ? f.lang : (LANG_META[s.lang] ? s.lang : '');
  if (!lk) return `<span class="tag fw" title="${tip}">${esc(f.label)}</span>`;
  return `<span class="tag fw fw-${lk}" title="${tip}">${esc(f.label)}</span>`;
}

// Détecte si les variables d'environnement d'identité MCP Control sont injectées (UI-C01).
// `json.rs` sérialise `env` en tableau de noms (`["LITEMCP_TRUSTED_KEYS", ...]`).
function hasAuthEnv(s) {
  const envs = [
    s && s.start_cmd && s.start_cmd.env,
    s && s.transport_info && s.transport_info.env,
  ];
  return envs.some(e => {
    if (!e || typeof e !== 'object') return false;
    if (Array.isArray(e)) {
      return e.includes('LITEMCP_TRUSTED_KEYS') || e.includes('MCC_AUTH_PUBKEY');
    }
    return 'LITEMCP_TRUSTED_KEYS' in e || 'MCC_AUTH_PUBKEY' in e;
  });
}

// Badge cadenas + badge AUTH : serveur verrouillé / appairé RFC 9421 ou env d'auth injecté.
function lockBadge(s, verbose) {
  if (!s) return '';
  let out = '';
  if (s.locked || s.paired) {
    const paired = !!s.paired;
    const isBearer = !paired && srvLockKind(s) === 'bearer';
    const tip = paired
      ? 'Ce serveur est verrouill\u00e9 : il n\u2019ob\u00e9it qu\u2019\u00e0 MCP Control (signature RFC 9421, cl\u00e9 ' + (s.auth_keyid || 'mcc-server') + '). R\u00e9glage propre \u00e0 CE serveur : clic droit pour le modifier.'
      : isBearer
        ? 'Ce serveur exige un jeton Bearer (HTTP 401) \u2014 configurez l\u2019en-t\u00eate Authorization dans les r\u00e9glages du serveur'
        : 'Ce serveur exige une signature Ed25519 (HTTP 401) \u2014 ouvrez sa fiche ou clic droit pour l\u2019appairer avec MCP Control';
    const lbl = verbose ? (paired ? ' Appair&eacute;' : (isBearer ? ' Bearer 401' : ' Signature 401')) : '';
    out += `<span class="tag lock ${paired ? 'paired' : 'unpaired'}" title="${esc(tip)}">${ic('lock')}${lbl}</span>`;
  }
  if (hasAuthEnv(s)) {
    out += `<span class="tag auth-env" title="Variables d&#39;identit&eacute; Ed25519 MCP Control (LITEMCP_TRUSTED_KEYS / MCC_AUTH_PUBKEY) inject&eacute;es au lancement">AUTH</span>`;
  }
  return out;
}

function rowFav(s) {
  const on = !!s.favorite;
  return `<button type="button" class="rowbtn fav ${on?'on':'off'}" aria-label="${on ? 'Retirer des favoris' : 'Ajouter aux favoris'} ${esc(s.label)}" title="${on
    ? 'Retirer des favoris (l\u2019\u00e9pingle maintient la ligne en haut de sa section)'
    : '\u00c9pingler en favori : la ligne passe en haut de sa section, quel que soit le tri'}"
    data-act="set-fav" data-id="${esc(s.id)}" data-on="${on ? '0' : '1'}">${ic('star')}</button>`;
}

function rowToggle(s) {
  return `<button type="button" class="sw ${s.enabled?'on':'off'}" role="switch" aria-checked="${s.enabled?'true':'false'}" aria-label="${s.enabled?'D\u00e9sactiver':'Activer'} ${esc(s.label)}" title="${s.enabled?'D\u00e9sactiver ce serveur (arr\u00eate son process)':'Activer ce serveur (le d\u00e9marre si commande connue)'}" data-act="row-act" data-op="toggle" data-id="${esc(s.id)}">${s.enabled?'ON':'OFF'}</button>`;
}

function rowCtl(s) {
  if (!s.can_start && !(s.via_ssh && s.state === 'UP')) return '';
  const up = s.state === 'UP';
  return `<button type="button" class="rowbtn" aria-label="${up?'Arr\u00eater':'D\u00e9marrer'} ${esc(s.label)}" title="${up?'Arr\u00eater':'D\u00e9marrer'} ce serveur" data-act="row-act" data-op="${up?'kill':'start'}" data-id="${esc(s.id)}">${up?ic('stop'):ic('play')}</button>`;
}

// Autoboot PAR SERVEUR : relance automatique de CE serveur au démarrage
// de MCP Control et après un crash. Bouton ⚡ visible dans la ligne et le détail.
function rowAuto(s) {
  if (!s.can_start) return '';
  const on = s.auto_restart;
  return `<button type="button" class="rowbtn auto ${on?'on':'off'}" aria-label="Autoboot ${on?'activ\u00e9':'d\u00e9sactiv\u00e9'} pour ${esc(s.label)}" title="${on
    ? 'Autoboot ACTIV\u00c9 : ce serveur est relanc\u00e9 au d\u00e9marrage et apr\u00e8s un crash \u2014 cliquer pour d\u00e9sactiver'
    : 'Autoboot D\u00c9SACTIV\u00c9 : ce serveur ne sera pas relanc\u00e9 automatiquement \u2014 cliquer pour activer'}"
    data-act="set-auto" data-id="${esc(s.id)}" data-on="${on ? '0' : '1'}">${ic('zap')}</button>`;
}

/* État des replis du détail (mémorisé entre les cycles et les sessions) */
function saveFold(el) {
  try { localStorage.setItem('mcc.fold.' + el.dataset.fold, el.open); } catch (e) {}
}

async function toggleAutostart() {
  const next = !state.autostart;
  const r = await postAction({action: 'set_autostart', enabled: next}, {quiet: true});
  if (r && r.needs_confirm) {
    const ok = await askConfirm({
      title: 'Remplacer le d\u00e9marrage automatique',
      msg: (r.error || 'Une autre installation est d\u00e9j\u00e0 enregistr\u00e9e au d\u00e9marrage.')
        + (r.recorded ? '\n\nChemin actuel : ' + r.recorded : ''),
      okLabel: 'Remplacer',
      danger: true,
    });
    if (ok) {
      await postAction({action: 'set_autostart', enabled: next, confirm: true});
    }
  } else if (r && !r.ok && r.error) {
    toast(r.error, 'err', 4000);
  }
  await load();
}

/* ===== Drag & drop : réordonner les serveurs (préférence / priorité) ===== */
let dragId = null;
function rowDragStart(ev, el, id) {
  dragId = id;
  ev.dataTransfer.effectAllowed = 'move';
  try { ev.dataTransfer.setData('text/plain', id); } catch (e) {}
  el.classList.add('dragging');
}
function rowDragOver(ev, el) {
  if (!dragId) return;
  const dragged = byId(dragId);
  // un serveur distant ne se déplace pas dans la zone plate locale
  if (!dragged || hostOf(dragged) !== 'local') return;
  ev.preventDefault();
  ev.dataTransfer.dropEffect = 'move';
  const row = el;
  if (row.dataset.id === dragId) return;
  const rect = row.getBoundingClientRect();
  const above = ev.clientY < rect.top + rect.height / 2;
  row.classList.toggle('drop-above', above);
  row.classList.toggle('drop-below', !above);
  row._dropAbove = above;
}
function rowDragLeave(ev, el) {
  el.classList.remove('drop-above', 'drop-below');
}
function rowDrop(ev, el) {
  ev.preventDefault();
  const row = el;
  row.classList.remove('drop-above', 'drop-below');
  const moved = dragId;
  dragId = null;
  if (!moved || row.dataset.id === moved) return;
  const dragged = byId(moved);
  // un serveur distant ne se déplace pas dans la zone plate locale
  if (!dragged || hostOf(dragged) !== 'local') return;
  // le glisser-déposer reprend la main : le menu de tri revient sur « manuel »
  manualOrder = null;
  const sel = document.getElementById('sortSel');
  if (sel) sel.value = 'manuel';
  // nouvel ordre = ids visibles, en conservant les serveurs masqués par filtre
  const visIds = [...document.querySelectorAll('#srvList .srow')]
    .map(r => r.dataset.id).filter(x => x && x !== moved);
  const at = visIds.indexOf(row.dataset.id);
  if (at < 0) return;
  visIds.splice(row._dropAbove ? at : at + 1, 0, moved);
  const visSet = new Set(visIds);
  const allIds = (state && state.servers ? state.servers : []).map(s => s.id);
  let vi = 0;
  const merged = allIds.map(id => visSet.has(id) ? visIds[vi++] : id);
  postReorder(merged);
}
/* Drop d'une ligne de serveur sur l'EN-TÊTE d'un groupe machine : re-host du
   serveur (sa clé de groupe = le host du groupe). Cas d'usage : une machine a
   changé d'IP, ou une importation a posé le mauvais host — on déplace la ligne
   vers la bonne machine sans réimporter. */
function groupDragOver(ev, el) {
  if (!dragId) return;
  ev.preventDefault();
  ev.dataTransfer.dropEffect = 'move';
  el.classList.add('drag-over-group');
}
function groupDragLeave(ev, el) {
  el.classList.remove('drag-over-group');
}
async function groupDrop(ev, el, key) {
  ev.preventDefault();
  el.classList.remove('drag-over-group');
  const moved = dragId;
  dragId = null;
  if (!moved) return;
  const s = byId(moved);
  if (!s || s.transport !== 'http') { toast('Seuls les serveurs HTTP peuvent \u00eatre h\u00e9berg\u00e9s par une machine distante.', 'err', 4000); return; }
  const ok = await askConfirm({
    title: 'D\u00e9placer vers une machine distante',
    msg: 'H\u00e9berger \u00ab ' + (s.label || moved) + ' \u00bb sur ' + key + ' ?',
    detail: 'Le host du transport HTTP deviendra ' + key + '.',
    okLabel: 'D\u00e9placer',
  });
  if (!ok) return;
  const j = await postAction({action: 'set_host', id: moved, host: key}, {quiet: true});
  if (!j.ok) toast('set_host : ' + (j.error || '\u00e9chec'), 'err', 4000);
  await load();
}

/* ===== Menu de reclassement (⇅) =====
   Réutilise l'action API « reorder » : l'ordre appliqué est persisté
   (settings.server_order) et gouverne l'affichage ET la priorité de sondage.
   « manuel » rend l'ordre posé au glisser-déposer AVANT le tri (mémorisé côté
   client au moment où un tri est appliqué — un drag le réactualise). */
let manualOrder = null;
const SORT_STATE_RANK = {UP: 0, STARTING: 1, 'PORT-ONLY': 1, PROBING: 1, DOWN: 2, DISABLED: 3};
const frCmp = (a, b) => String(a).localeCompare(String(b), 'fr', {sensitivity: 'base'});
function sortByPort(s) {
  return s.transport === 'http' ? (s.transport_info.port || 65536) : 65536;
}
function applySort(mode) {
  if (!state || !state.servers.length) return;
  const byId = Object.fromEntries(state.servers.map(s => [s.id, s]));
  if (mode === 'manuel') {
    if (manualOrder && manualOrder.length) postReorder(manualOrder.filter(id => byId[id]));
    return;
  }
  if (manualOrder === null) manualOrder = state.servers.map(s => s.id);
  // Tri à plat sur l'ordre persisté — chaque groupe (locaux, puis machines)
  // affiche ses serveurs dans cet ordre commun, jamais un tri global mélangé.
  let ids = state.servers.map(s => s.id);
  if (mode === 'az') {
    ids.sort((a, b) => frCmp(byId[a].label, byId[b].label));
  } else if (mode === 'etat') {
    ids.sort((a, b) => ((SORT_STATE_RANK[byId[a].state] ?? 9) - (SORT_STATE_RANK[byId[b].state] ?? 9))
      || frCmp(byId[a].label, byId[b].label));
  } else if (mode === 'port') {
    ids.sort((a, b) => (sortByPort(byId[a]) - sortByPort(byId[b])) || frCmp(byId[a].label, byId[b].label));
  } else if (mode === 'latence') {
    // non sondés (null) en fin, puis du plus rapide au plus lent
    ids.sort((a, b) => ((byId[a].latency_ms ?? 1e12) - (byId[b].latency_ms ?? 1e12)));
  } else if (mode === 'tools') {
    ids.sort((a, b) => ((byId[b].tools_count || 0) - (byId[a].tools_count || 0))
      || frCmp(byId[a].label, byId[b].label));
  } else if (mode === 'framework') {
    // Regroupe par framework MCP (label humain), les serveurs sans framework
    // identifiable en fin de liste. À l'intérieur d'un framework : A→Z.
    const fwKey = s => {
      const f = FRAMEWORKS[s.framework];
      return f ? f.label : (s.framework || '\uffff');
    };
    ids.sort((a, b) => frCmp(fwKey(byId[a]), fwKey(byId[b]))
      || frCmp(byId[a].label, byId[b].label));
  } else if (mode === 'transport') {
    // stdio → HTTP → WS (WS est un HTTP avec upgrade), puis A→Z.
    const tRank = s => (s.transport === 'stdio' ? 0 : (s.ws ? 2 : 1));
    ids.sort((a, b) => (tRank(byId[a]) - tRank(byId[b]))
      || frCmp(byId[a].label, byId[b].label));
  }
  postReorder(ids);
}
async function postReorder(ids) {
  await postAction({action: 'reorder', ids});
  await load();
}
function rowDragEnd(ev, el) {
  el.classList.remove('dragging');
  document.querySelectorAll('.srow').forEach(r => r.classList.remove('drop-above', 'drop-below'));
  dragId = null;
}

const normHostKey = h => String(h || '').trim().toLowerCase().replace(/^\[|\]$/g, '');

function renderPeers() {
  const box = document.getElementById('peerList');
  const sshSet = new Set(((state && state.settings && state.settings.ssh_hosts) || []).map(h => normHostKey(h.ip)));
  const rawPeers = (state && state.peers) || [];
  const seenHosts = new Set();
  const visiblePeers = [];
  for (const p of rawPeers) {
    const k = normHostKey(p.ip);
    if (!k || seenHosts.has(k)) continue;
    if (p.via_ssh && sshSet.has(k)) continue;
    seenHosts.add(k);
    visiblePeers.push(p);
  }
  const sig = JSON.stringify(visiblePeers);
  if (sig === _sigPeers) return;
  _sigPeers = sig;
  if (!visiblePeers.length) { box.innerHTML = '<div class="empty-sec">aucun pair d&eacute;tect&eacute;</div>'; return; }
  box.innerHTML = visiblePeers.map(p => {
    const st = p.stats || {};
    return `<div class="peer-row">
      <div class="l1"><span class="dot UP"></span><span class="nm">${esc(p.ip)}</span></div>
      <div class="l2">UI :${esc(p.ui_port)} &mdash; ${esc(st.up ?? '?')} UP / ${esc(st.total ?? '?')} serveurs</div>
      <button data-act="import-peer" data-id="${esc(p.ip)}">Importer ses serveurs</button>
    </div>`;
  }).join('');
}

let logFilterLevel = 'all';
let logClearWatermark = null;
let logClearTs = 0;
let _logInitialized = false;
function logSigOf(l) {
  return `${Number.isFinite(l.ts) ? l.ts : 0}|${l.level || ''}|${l.msg || ''}`;
}
function getVisibleLogs(ignoreLevel) {
  const chrono = [...((state && state.log) || [])].reverse();
  let afterClear = chrono;
  if (logClearWatermark && logClearWatermark.length) {
    const anchor = logClearWatermark[logClearWatermark.length - 1];
    let matchIdx = -1;
    for (let i = chrono.length - 1; i >= 0; i--) {
      if (logSigOf(chrono[i]) !== anchor) continue;
      let ok = true;
      for (let k = 1; k < logClearWatermark.length && i - k >= 0; k++) {
        if (logSigOf(chrono[i - k]) !== logClearWatermark[logClearWatermark.length - 1 - k]) {
          ok = false; break;
        }
      }
      if (ok) { matchIdx = i; break; }
    }
    if (matchIdx >= 0) {
      afterClear = chrono.slice(matchIdx + 1);
    } else if (chrono.length && (chrono[chrono.length - 1].ts || 0) <= logClearTs) {
      afterClear = [];
    }
  }
  if (ignoreLevel || logFilterLevel === 'all') return afterClear;
  return afterClear.filter(l => l.level === logFilterLevel);
}
function renderLog() {
  const lb = document.getElementById('logbody');
  if (!lb) return;
  const sig = JSON.stringify([state.log || [], logFilterLevel, logClearWatermark]);
  if (sig === _sigLog) return;
  _sigLog = sig;
  const allVis = getVisibleLogs(true);
  const filtered = logFilterLevel === 'all' ? allVis : allVis.filter(l => l.level === logFilterLevel);
  const countBadge = document.getElementById('logCountBadge');
  const errBadge = document.getElementById('logErrBadge');
  const errCount = allVis.filter(l => l.level === 'error').length;
  const warnCount = allVis.filter(l => l.level === 'warn').length;
  if (countBadge) {
    setHidden(countBadge, !allVis.length);
    setText(countBadge, allVis.length);
    countBadge.title = `${allVis.length} entr\u00e9e${plS(allVis.length)}${warnCount ? ' dont ' + warnCount + ' alerte' + plS(warnCount) : ''}`;
  }
  if (errBadge) {
    setHidden(errBadge, !errCount);
    setText(errBadge, errCount);
    errBadge.title = `${errCount} erreur${plS(errCount)}`;
  }
  const wasAtBottom = !_logInitialized || (lb.scrollHeight - lb.scrollTop - lb.clientHeight) <= 16;
  _logInitialized = true;
  lb.innerHTML = filtered.length
    ? filtered.map(l => {
        const ts = Number.isFinite(l.ts) ? l.ts : 0;
        const d = new Date(ts * 1000).toLocaleTimeString('fr-FR');
        return `<div class="logline ${esc(l.level)}"><span class="t">${esc(d)}</span>  ${esc(l.msg)}</div>`;
      }).join('')
    : `<div class="empty-note">Aucune entr&eacute;e${logFilterLevel !== 'all' ? ' pour ce niveau' : ''}.</div>`;
  if (wasAtBottom) lb.scrollTop = lb.scrollHeight;
}
function setLogFilter(level) {
  logFilterLevel = level || 'all';
  document.querySelectorAll('#logFilters .log-fbtn').forEach(b => {
    const sel = b.dataset.level === logFilterLevel;
    b.classList.toggle('sel', sel);
    b.setAttribute('aria-pressed', sel ? 'true' : 'false');
  });
  renderLog();
}
function copyVisibleLog() {
  const rows = getVisibleLogs(false);
  if (!rows.length) { toast('Aucune ligne visible \u00e0 copier', 'warn'); return; }
  const lines = rows.map(l => {
    const ts = Number.isFinite(l.ts) ? l.ts : 0;
    const d = new Date(ts * 1000).toLocaleTimeString('fr-FR');
    return `[${d}] [${String(l.level || 'info').toUpperCase()}] ${l.msg || ''}`;
  });
  copyText(lines.join('\n'));
}
function clearVisibleLog() {
  const chrono = [...((state && state.log) || [])].reverse();
  if (!chrono.length) return;
  logClearWatermark = chrono.slice(-8).map(logSigOf);
  logClearTs = Number(chrono[chrono.length - 1].ts) || 0;
  _sigLog = '';
  renderLog();
}
function toggleLogExpand() {
  const lp = document.getElementById('logpanel');
  const expBtn = document.getElementById('logExpandBtn');
  const togBtn = document.getElementById('logToggleBtn');
  if (!lp) return;
  if (lp.classList.contains('min')) {
    lp.classList.remove('min');
    if (togBtn) togBtn.setAttribute('aria-expanded', 'true');
    try { localStorage.setItem('mcc.logmin', 'false'); } catch (e) {}
  }
  const exp = lp.classList.toggle('expanded');
  if (expBtn) {
    expBtn.classList.toggle('sel', exp);
    expBtn.setAttribute('aria-pressed', exp ? 'true' : 'false');
  }
  try { localStorage.setItem('mcc.logexpanded', String(exp)); } catch (e) {}
}

