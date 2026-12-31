/* ===== Explorateur ===== */
/* Clé de groupement : 'local' (loopback de cette machine) ou host/IP de la
   machine distante (LAN/VPS). L'explorateur affiche les locaux à plat puis
   UN GROUPE REPLIABLE PAR MACHINE distante. */
/* Hôtes loopback EXPLICITES = CETTE machine : sans cela un serveur déclaré
   sur 127.0.0.1 / ::1 / localhost atterrissait sous « Machines distantes »
   et perdait son formulaire de commande de lancement (audit 04 #6). */
const isLoopbackHost = h => ['127.0.0.1', '::1', '[::1]', 'localhost'].includes(String(h || '').toLowerCase());
function hostOf(s) {
  if (s.transport !== 'http') return 'local';
  const h = s.transport_info.host;
  return (!h || isLoopbackHost(h)) ? 'local' : h;
}
/* Helper global : serveur par id (applySort a son propre byId local, ombre légale). */
function byId(id) {
  return state && state.servers ? state.servers.find(s => s.id === id) : null;
}
function groupKeys() {
  // hosts des serveurs distants (ordre d'affichage) + machines enregistrées
  // (ssh_hosts) même sans serveur importé — le groupe vide montre où ranger.
  if (!state) return [];
  const keys = [];
  (state.servers || []).forEach(s => { const k = hostOf(s); if (k !== 'local' && !keys.includes(k)) keys.push(k); });
  ((state.settings && state.settings.ssh_hosts) || []).forEach(h => { if (!keys.includes(h.ip)) keys.push(h.ip); });
  return keys;
}
function hybridUrl(s) {
  if (!s || !s.hybrid_path) return '';
  return window.location.origin + s.hybrid_path;
}
function logoContrastCls(inner) {
  const matches = String(inner || '').match(/#([0-9a-fA-F]{3}|[0-9a-fA-F]{6})\b/g);
  if (!matches || !matches.length) return '';
  let maxLum = 0, minLum = 1, maxChroma = 0;
  for (const hex of matches) {
    let h = hex.slice(1);
    if (h.length === 3) h = h[0] + h[0] + h[1] + h[1] + h[2] + h[2];
    const r = parseInt(h.slice(0, 2), 16) / 255;
    const g = parseInt(h.slice(2, 4), 16) / 255;
    const b = parseInt(h.slice(4, 6), 16) / 255;
    const lum = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    const chroma = Math.max(r, g, b) - Math.min(r, g, b);
    if (lum > maxLum) maxLum = lum;
    if (lum < minLum) minLum = lum;
    if (chroma > maxChroma) maxChroma = chroma;
  }
  if (maxChroma <= 0.15 && minLum >= 0.78) return ' logo-on-dark';
  if (maxChroma <= 0.15 && maxLum <= 0.26) return ' logo-on-light';
  return '';
}
function swarmBadge(s) {
  if (!s || !s.swarm_kind) return '';
  if (s.swarm_kind === 'resident') {
    const ag = s.swarm_agent ? ' : ' + s.swarm_agent : '';
    return `<span class="tag swarm-res" title="Agent MCP r&eacute;sident persistant Swarm-control${esc(ag)}">R&Eacute;SIDENT</span>`;
  }
  return '<span class="tag swarm" title="Instance d&#39;orchestration Swarm-control (LiteMCP)">SWARM</span>';
}
function resolveStoreId(s) {
  if (!s) return '';
  if (s.store_id) return String(s.store_id);
  if (s.id && s.id.startsWith('store-')) return s.id.slice(6);
  const h = hostOf(s);
  if (h !== 'local' && state && Array.isArray(state.peers)) {
    const peer = state.peers.find(p => p.ip === h);
    const pSrvs = (peer && Array.isArray(peer.servers)) ? peer.servers : [];
    const port = s.transport_info && s.transport_info.port;
    const match = pSrvs.find(ps =>
      ps.transport === 'http' && ps.transport_info && ps.transport_info.port === port
    ) || (s.server_name ? pSrvs.find(ps =>
      ps.server_name && ps.server_name.toLowerCase() === s.server_name.toLowerCase()
    ) : null);
    if (match && match.id && match.id.startsWith('store-')) return match.id.slice(6);
  }
  if (s.swarm_kind === 'instance') return 'swarm-control';
  const tvHint = ((s.server_name || '') + ' ' + (s.id || '') + ' ' + (s.label || '') + ' ' + ((s.start_cmd && s.start_cmd.program) || '')).toLowerCase();
  if (tvHint.includes('tradingview-mcp') || tvHint.includes('mcp-tradingview') || /^tradingview(?:-|\b)/.test((s.id || '').toLowerCase())) {
    return 'tradingview-mcp';
  }
  if (tvHint.includes('mcp-intruder') || tvHint.includes('mcp_intruder')) {
    return 'mcp-intruder';
  }
  if (tvHint.includes('hyperliquid-mcp') || tvHint.includes('litemcp-hyperliquid') || /^hyperliquid(?:-|\b)/.test((s.server_name || s.id || '').toLowerCase())) {
    return 'hyperliquid-mcp';
  }
  return '';
}
function isStoreVersionNewer(latest, current) {
  const parse = raw => {
    const trimmed = String(raw || '').trim().replace(/^v/i, '');
    if (!trimmed) return null;
    const noBuild = trimmed.split('+')[0];
    const dash = noBuild.indexOf('-');
    const core = dash >= 0 ? noBuild.slice(0, dash) : noBuild;
    const pre = dash >= 0 ? noBuild.slice(dash + 1) : '';
    if (!/^\d+(?:\.\d+)*$/.test(core)) return null;
    return {nums: core.split('.').map(n => Number(n)), pre};
  };
  const a = parse(latest);
  const b = parse(current);
  if (!a || !b) return false;
  const len = Math.max(a.nums.length, b.nums.length);
  for (let i = 0; i < len; i++) {
    const x = i < a.nums.length ? a.nums[i] : 0;
    const y = i < b.nums.length ? b.nums[i] : 0;
    if (x !== y) return x > y;
  }
  if (!a.pre && b.pre) return true;
  if (a.pre && !b.pre) return false;
  if (a.pre && b.pre) return a.pre > b.pre;
  return false;
}
function srvUpdateInfo(s) {
  const storeId = resolveStoreId(s);
  const host = hostOf(s);
  const remoteStoreVer = (storeId && storeVersions && storeVersions[storeId]) || '';
  const srvVer = (s && s.version) || '';
  const hasUpdate = Boolean(
    storeId && srvVer && remoteStoreVer
    && isStoreVersionNewer(remoteStoreVer, srvVer)
  );
  return {storeId, host, currentVer: srvVer, latestVer: remoteStoreVer, hasUpdate};
}
const STORE_IMG_LOGOS = {
  'gh-rea': '/store-logo/gh-rea.png',
};
function storeLogoImgUrl(id) {
  const base = STORE_IMG_LOGOS[id];
  return base ? `${base}?v=${encodeURIComponent(MCC_VERSION)}` : '';
}
function srvStoreLogo(s, lg) {
  if (!s) return '';
  if (s.swarm_kind) {
    const isRes = s.swarm_kind === 'resident';
    const tip = isRes
      ? ('Swarm-control — Agent MCP r\u00e9sident' + (s.swarm_agent ? ' (' + s.swarm_agent + ')' : ''))
      : 'Swarm-control — Instance d\u2019orchestration MCP';
    const src = swarmLogoUrl(s.swarm_agent || s.label, s.swarm_kind, s.swarm_class);
    return `<span class="srv-logo swarm-logo${isRes ? ' swarm-res' : ''}${lg ? ' lg' : ''}" title="${esc(tip)}"><img class="swarm-img" src="${esc(src)}" alt="" aria-hidden="true"></span>`;
  }
  const raw = resolveStoreId(s);
  if (!raw) return '';
  if (STORE_IMG_LOGOS[raw]) {
    return `<span class="srv-logo store-img-logo${lg ? ' lg' : ''}" title="Serveur install&eacute; depuis la Boutique MCP Control"><img class="store-img" src="${esc(storeLogoImgUrl(raw))}" alt="" aria-hidden="true"></span>`;
  }
  let inner = PKG_GLYPH;
  if (storeLogos) {
    const stripped = raw.replace(/^(at|gl|gh)-/, '');
    const noNum = raw.replace(/-\d+$/, '');
    const found = storeLogos[raw] || storeLogos[stripped] || storeLogos[noNum];
    if (found) {
      inner = found;
    } else {
      const sc = s.start_cmd || s.transport_info || {};
      const cmd = ((sc.program || '') + ' ' + (sc.args || []).join(' ')).toLowerCase();
      for (const [needle, lid] of PKG_LOGOS) {
        if (storeLogos[lid] && cmd.includes(needle)) { inner = storeLogos[lid]; break; }
      }
    }
  }
  return `<span class="srv-logo${lg ? ' lg' : ''}${logoContrastCls(inner)}" title="Serveur install&eacute; depuis la Boutique MCP Control"><svg viewBox="0 0 24 24" aria-hidden="true">${inner}</svg></span>`;
}
function loadStoreLogos() {
  if (storeLogos) return;
  fetch('/api/store-logos').then(r => r.ok ? r.json() : null).then(j => {
    if (!j) return;
    storeLogos = j;
    _sigServers = '';
    _sigDetail = '';
    if (state) {
      renderServers();
      if (selectedId && detailCache) renderDetail();
    }
  }).catch(() => {});
}

/* Orchestrateurs Swarm Control (locaux ou distants) et agents résidents. */
function isSwarmInstance(s) {
  return Boolean(s && (s.swarm_kind === 'instance' || s.id === 'store-swarm-control'));
}
function isSwarmServer(s) {
  return Boolean(s && (s.swarm_kind === 'resident' || isSwarmInstance(s)));
}
function swarmResidentRunner(s) {
  if (!s || s.swarm_kind !== 'resident') return '';
  if (s.swarm_runner) return String(s.swarm_runner);
  if (typeof swarmResidentLive !== 'undefined' && swarmResidentLive && swarmResidentLive[s.id] && swarmResidentLive[s.id].runner) {
    return String(swarmResidentLive[s.id].runner);
  }
  if (typeof swarmData !== 'undefined' && swarmData) {
    const res = (swarmData.residents || []).find(r => r.id === s.id);
    if (res && res.status && res.status.runner) return String(res.status.runner);
    const agName = String(s.swarm_agent || (s.label || '').replace(/^swarm-/i, '')).trim().toLowerCase();
    if (agName && typeof swarmAllAgents === 'function') {
      const ag = swarmAllAgents().find(a => (a.name || '').toLowerCase() === agName);
      if (ag && ag.runner) return String(ag.runner);
    }
  }
  return '';
}
/* État visuel effectif d'un serveur : distingue clairement VERROUILLÉ (401
   Bearer ou 401 Signature Ed25519) d'un vrai PORT-ONLY (port occupé sans MCP). */
function srvIsLocked(s) {
  if (!s || s.state === 'UP' || s.enabled === false) return false;
  if (s.locked && !s.paired) return true;
  return /verrouill\u00e9 \(401 Signature\)|prot\u00e9g\u00e9 par jeton Bearer \(401\)/i.test(s.last_error || '');
}
function srvLockKind(s) {
  if (!s) return '';
  const err = s.last_error || '';
  if (/bearer|authorization/i.test(err) && (s.locked || /401/.test(err))) return 'bearer';
  if (s.locked || /verrouill\u00e9 \(401 Signature\)/i.test(err)) return 'signature';
  return '';
}
function srvDisplayState(s) {
  if (!s) return 'DOWN';
  if (srvIsLocked(s)) return 'LOCKED';
  if (s.enabled && s.managed && s.state !== 'UP') return 'STARTING';
  return s.state || 'DOWN';
}
function srvStateLabel(s) {
  const ds = srvDisplayState(s);
  if (ds === 'LOCKED') return 'VERROUILL\u00c9';
  if (ds === 'STARTING') return 'AU D\u00c9MARRAGE';
  return ds;
}
function srvStateTitle(s) {
  const ds = srvDisplayState(s);
  if (ds === 'LOCKED') {
    return srvLockKind(s) === 'bearer'
      ? 'Serveur MCP actif, prot\u00e9g\u00e9 par jeton Bearer (HTTP 401) \u2014 configurez l\u2019en-t\u00eate Authorization'
      : 'Serveur LiteMCP actif, verrouill\u00e9 par signature Ed25519 (HTTP 401) \u2014 appairage requis';
  }
  if (ds === 'STARTING') return 'Process lanc\u00e9, MCP pas encore r\u00e9pondu';
  if (ds === 'PORT-ONLY') return 'Port ouvert mais aucune r\u00e9ponse MCP valide';
  return '';
}
function srvRow(s) {
  const endpoint = s.transport === 'http'
    ? (s.transport_info.host && !isLoopbackHost(s.transport_info.host)
        ? `${esc(s.transport_info.host)}:${esc(s.transport_info.port)}`
        : `:${esc(s.transport_info.port)}`)
    : esc(s.transport_info.program || 'stdio');
  const offCount = (s.tools_disabled || []).length;
  const offPill = offCount
    ? `<span class="cnt-off" title="${esc(offCount)} outil${plS(offCount)} d&eacute;sactiv&eacute;${plS(offCount)}">&minus;${esc(offCount)}</span>`
    : '';
  const latPill = (s.state === 'UP' && s.latency_ms != null)
    ? `<span class="srow-lat">${esc(String(s.latency_ms))}ms</span>`
    : '';
  const upd = srvUpdateInfo(s);
  const srvVer = upd.currentVer;
  const directSshUpd = Boolean(s.via_ssh && !s.remote_id);
  const verPill = upd.hasUpdate
    ? (directSshUpd
        ? `<button type="button" class="srow-ver srow-ver-upd srow-ver-btn" data-act="update-server" data-store-id="${esc(upd.storeId)}" data-host="${esc(upd.host)}" data-id="${esc(s.id)}" title="Mise \u00e0 jour disponible (${esc(fmtStoreVer(srvVer))} \u2192 ${esc(fmtStoreVer(upd.latestVer))}) sur ${esc(upd.host)} \u2014 mettre \u00e0 jour cette instance via SSH">${ic('download')} ${esc(fmtStoreVer(srvVer))} \u2192 ${esc(fmtStoreVer(upd.latestVer))}</button>`
        : `<button type="button" class="srow-ver srow-ver-upd srow-ver-btn" data-act="open-store-update" data-store-id="${esc(upd.storeId)}" data-host="${esc(upd.host)}" title="Mise \u00e0 jour disponible (${esc(fmtStoreVer(srvVer))} \u2192 ${esc(fmtStoreVer(upd.latestVer))})${upd.host !== 'local' ? ' sur ' + esc(upd.host) : ''} \u2014 ouvrir la boutique">${ic('download')} ${esc(fmtStoreVer(srvVer))} \u2192 ${esc(fmtStoreVer(upd.latestVer))}</button>`)
    : srvVer
      ? `<span class="srow-ver" title="Version du serveur MCP">${esc(fmtStoreVer(srvVer))}</span>`
      : '';
  const dispState = srvDisplayState(s);
  const stateLbl = srvStateLabel(s);
  const stateTip = srvStateTitle(s);
  const stPill = dispState !== 'UP'
    ? `<span class="st ${esc(dispState)}"${stateTip ? ` title="${esc(stateTip)}"` : ''}>${esc(stateLbl)}</span>`
    : '';
  const obsClosed = (s.id === 'store-obsidian' && s.state !== 'UP' && /^Obsidian n.est pas ouvert/.test(s.last_error || ''))
    ? `<span class="srow-pill tone-warn" title="${esc(s.last_error)}">${ic('warn')} App Obsidian fermée</span>`
    : '';
  const toolsTip = `${s.tools_count} outil${s.tools_count > 1 ? 's' : ''}`
    + (offCount ? ` (${offCount} coup\u00e9s)` : '');
  const isSwarmInst = isSwarmInstance(s);
  const inspectingAgent = activeView === 'swarm' && typeof swarmInspectedAgent !== 'undefined' && Boolean(swarmInspectedAgent);
  const isSel = selectedId === s.id
    || (isSwarmInst && activeView === 'swarm' && !inspectingAgent
        && typeof swarmSelectedInst !== 'undefined' && swarmSelectedInst === s.id);
  const isMulti = selectedServers.has(s.id);
  const chkBadge = isMulti ? `<span class="srow-chk" aria-hidden="true">${ic('check')}</span>` : '';
  const runnerLogo = (s.swarm_kind === 'resident' && typeof swarmRunnerLogoOnly === 'function')
    ? swarmRunnerLogoOnly(swarmResidentRunner(s))
    : '';
  const displayLabel = (s.swarm_kind === 'resident' && /^swarm-/i.test(s.label || ''))
    ? (s.swarm_agent || String(s.label || '').replace(/^swarm-/i, ''))
    : s.label;
  const rowTip = isSwarmInst
    ? 'Ouvrir la vue Essaim Swarm \u00b7 Clic droit : actions rapides & fiche MCP \u00b7 Ctrl+clic ou Shift+clic : multi-s\u00e9lection'
    : 'Cliquer pour ouvrir \u00b7 Ctrl+clic ou Shift+clic pour multi-s\u00e9lectionner';
  /* Ligne 1 : état + logo boutique éventuel + nom + compteur d'outils + switch ON/OFF.
     Ligne 2 : métadonnées (état si hors-ligne, port/programme, latence, badges)
     à gauche, actions rapides (favori, autoboot, play/stop) séparées à droite. */
  return `<div class="srow ${isSwarmInst?'srow-hive ':''}${isSel?'sel':''} ${isMulti?'multi-sel':''} ${s.enabled?'':'off'}" draggable="true"
    role="listitem" tabindex="0"${isSel ? ' aria-current="true"' : ''}${isMulti ? ' aria-selected="true"' : ''} aria-label="Serveur ${esc(displayLabel)} (${esc(stateLbl)})"
    title="${rowTip}"
    data-act="select" data-id="${esc(s.id)}">
    <div class="l1">
      ${chkBadge}<span class="dot ${esc(dispState)}"></span>${srvStoreLogo(s, false)}
      <span class="nm" title="${esc(displayLabel)}">${esc(displayLabel)}</span>
      <div class="l1-right">
        ${runnerLogo}<span class="cnt" title="${esc(toolsTip)}">${esc(s.tools_count)}</span>${offPill}${rowToggle(s)}
      </div>
    </div>
    <div class="l2">
      <div class="srow-meta">
        ${stPill}${obsClosed}<span class="srow-pill" title="${esc(endpoint)}">${endpoint}</span>${latPill}${verPill}${langChip(s)}${dockerBadge(s, false)}${swarmBadge(s)}${frameworkBadge(s)}${lockBadge(s)}${s.transport==='stdio'?'<span class="tag hybrid" title="Pont hybride natif : Streamable HTTP (/mcp/s/...) + auth Ed25519 LiteMCP">HTTP+AUTH</span>':''}
      </div>
      <div class="srow-acts">${rowFav(s)}${rowAuto(s)}${rowCtl(s)}</div>
    </div>
  </div>`;
}
/* Replis des groupes mémorisés (localStorage) : 'local' + une clé par machine. */
function groupClosed(key) {
  try { return localStorage.getItem('mcc.group.' + key) === '1'; } catch (e) { return false; }
}
function toggleGroup(key) {
  try { localStorage.setItem('mcc.group.' + key, groupClosed(key) ? '0' : '1'); } catch (e) {}
  renderServers();
}
function groupHeadHtml(key, label, up, total, machine, bodyId) {
  const closed = groupClosed(key);
  let tip = 'Serveurs MCP locaux &agrave; cette machine (loopback) &mdash; cliquer pour replier/d&eacute;plier';
  let act = '';
  let dotHtml = '';
  if (machine) {
    const hostCfg = ((state && state.settings && state.settings.ssh_hosts) || []).find(h => h.ip === label);
    const st = hostCfg && hostCfg.status ? hostCfg.status : null;
    const peer = ((state && state.peers) || []).find(p => normHostKey(p.ip) === normHostKey(label));
    const dotCls = (peer || (st && st.cli_running)) ? 'UP' : (st && st.last_error ? 'ERR' : 'IDLE');
    dotHtml = `<span class="dot gdot ${dotCls}" aria-hidden="true"></span>`;
    const tipParts = [`Machine distante ${esc(label)}`];
    if (st && st.os) tipParts.push(`${esc(st.os)}${st.arch ? '/' + esc(st.arch) : ''}`);
    if (st && st.cli_running) tipParts.push(`CLI ${st.cli_version ? 'v' + esc(st.cli_version) + ' ' : ''}:${esc(st.cli_port || 5090)}`);
    const verdict = sshEngineVerdict(hostCfg);
    if (verdict) tipParts.push(esc(verdict.txt));
    if (st && Number.isFinite(st.latency_ms)) tipParts.push(`${esc(st.latency_ms)} ms`);
    if (st && st.last_error) tipParts.push(`erreur : ${esc(st.last_error)}`);
    tipParts.push('cliquer pour replier/d\u00e9plier');
    tip = tipParts.join(' &mdash; ');
    if (hostCfg && st && st.cli_update_available) {
      const nextV = st.cli_latest_version ? 'v' + st.cli_latest_version : 'derni\u00e8re version';
      act += `<button type="button" class="gact srow-ver-upd" aria-label="Mettre \u00e0 jour le CLI mcp-control sur ${esc(label)}" title="Mise \u00e0 jour CLI disponible (${st.cli_version ? 'v' + esc(st.cli_version) + ' \u2192 ' : ''}${esc(nextV)})" data-act="ssh-update-cli" data-id="${esc(label)}" data-user="${esc(hostCfg.user)}">${ic('download')}</button>`;
    }
    if (hostCfg) {
      act += `<button type="button" class="gact" aria-label="G\u00e9rer la machine SSH ${esc(label)}" title="G\u00e9rer cette machine SSH" data-act="ssh-manage-host" data-id="${esc(label)}">${ic('gear')}</button>`;
      act += `<button type="button" class="gact" aria-label="D\u00e9couvrir les serveurs sur ${esc(label)}" title="Re-sonder / d\u00e9couvrir les serveurs SSH sur ${esc(label)}" data-act="ssh-discover" data-id="${esc(label)}" data-user="${esc(hostCfg.user)}">${ic('refresh')}</button>`;
    }
    act += `<button type="button" class="gact danger" aria-label="Oublier la machine ${esc(label)}" title="Oublier cette machine SSH" data-act="ssh-forget" data-id="${esc(label)}">${ic('trash')}</button>`;
  }
  const ctrlAttr = bodyId ? ` aria-controls="${esc(bodyId)}"` : '';
  return `<div class="grphead ${closed?'closed':''}" data-key="${esc(key)}"><button type="button" class="grp-toggle" data-act="group-toggle" data-key="${esc(key)}" aria-expanded="${closed ? 'false' : 'true'}"${ctrlAttr} title="${tip}"><span class="gchev" aria-hidden="true">&#9662;</span>${dotHtml}<span class="gname">${esc(label)}</span><span class="gcount">${esc(up)}/${esc(total)}</span></button>${act}</div>`;
}
/* Filtre courant de l'explorateur : texte (champ #srvFilter) + filtre de tuile
   d'accueil (overviewFilter). Renvoie true si le serveur doit être affiché. */
/* Serveurs masqués de l'affichage — VOLONTAIREMENT en mémoire seulement :
   ni config.json ni localStorage. Fermer l'app (ou recharger la page) les fait
   réapparaître, comme demandé. La supervision moteur continue de les sonder. */
const hiddenServers = new Set();
const selectedServers = new Set();
let lastExpAnchorId = null;
const selectedTools = new Set();
let lastToolAnchor = null;
let expStateFilter = 'all';

function visibleServerIds() {
  return [...document.querySelectorAll('#explorer .grpbody:not(.closed) .srow[data-id]')]
    .map(r => r.dataset.id)
    .filter(Boolean);
}
function pruneSelectedServers() {
  if (!selectedServers.size) return;
  const known = new Set(((state && state.servers) || []).map(s => s.id));
  for (const id of [...selectedServers]) {
    if (!known.has(id) || hiddenServers.has(id)) selectedServers.delete(id);
  }
}
function getSelectedServerObjects(ids) {
  const allSrvs = (state && state.servers) || [];
  const byIdMap = new Map(allSrvs.map(s => [s.id, s]));
  if (Array.isArray(ids)) {
    return ids.map(id => byIdMap.get(id)).filter(Boolean);
  }
  pruneSelectedServers();
  const vis = visibleServerIds();
  const ordered = vis.filter(x => selectedServers.has(x));
  const rest = [...selectedServers].filter(x => !ordered.includes(x));
  return [...ordered, ...rest].map(id => byIdMap.get(id)).filter(Boolean);
}
function selectAllVisibleServers() {
  const vis = visibleServerIds();
  if (!vis.length) return;
  vis.forEach(x => selectedServers.add(x));
  lastExpAnchorId = vis[vis.length - 1];
  renderServers();
}
function clearSelectedServers() {
  if (!selectedServers.size) return;
  selectedServers.clear();
  renderServers();
}
function renderExpBulkBar() {
  const bar = document.getElementById('expBulkBar');
  if (!bar) return;
  const srvs = getSelectedServerObjects();
  const n = srvs.length;
  if (!n) {
    setHidden(bar, true);
    bar.innerHTML = '';
    return;
  }
  const startable = srvs.filter(s => s.can_start && s.state !== 'UP');
  const stoppable = srvs.filter(s => (s.can_start || s.via_ssh) && s.state === 'UP');
  const enabledSrvs = srvs.filter(s => s.enabled);
  const pausedSrvs = srvs.filter(s => !s.enabled);
  const allFav = srvs.every(s => s.favorite === true);
  const autoCapable = srvs.filter(s => s.can_start);
  const allAuto = autoCapable.length > 0 && autoCapable.every(s => s.auto_restart === true);
  const hint = n === 1 ? ' <span class="bulk-hint">&middot; Ctrl+clic pour ajouter</span>' : '';
  bar.innerHTML = `
    <div class="bulk-bar-top">
      <span class="bulk-cnt">${ic('check')} <b>${esc(n)}</b> serveur${n > 1 ? 's' : ''}${hint}</span>
      <div class="bulk-top-acts">
        <button type="button" class="bulk-link" data-act="bulk-srv-all" title="S&eacute;lectionner tous les serveurs affich&eacute;s (Ctrl+A)">Tout</button>
        <button type="button" class="bulk-x" data-act="bulk-srv-clear" aria-label="Effacer la s&eacute;lection de serveurs" title="Effacer la s&eacute;lection (&Eacute;chap)">&times;</button>
      </div>
    </div>
    <div class="bulk-bar-acts">
      ${startable.length ? `<button type="button" class="bulk-btn primary" data-act="bulk-srv-op" data-op="start" title="D&eacute;marrer ${esc(startable.length)} serveur${plS(startable.length)}">${ic('play')}<span>D&eacute;marrer (${esc(startable.length)})</span></button>` : ''}
      ${stoppable.length ? `<button type="button" class="bulk-btn danger" data-act="bulk-srv-op" data-op="stop" title="Arr&ecirc;ter ${esc(stoppable.length)} serveur${plS(stoppable.length)}">${ic('stop')}<span>Arr&ecirc;ter (${esc(stoppable.length)})</span></button>` : ''}
      <button type="button" class="bulk-btn" data-act="bulk-srv-op" data-op="refresh" title="Sonder les ${esc(n)} serveurs">${ic('refresh')}<span>Sonder</span></button>
      ${enabledSrvs.length ? `<button type="button" class="bulk-btn" data-act="bulk-srv-op" data-op="pause" title="Mettre en pause (${esc(enabledSrvs.length)})">${ic('pause')}<span>Pause</span></button>` : ''}
      ${pausedSrvs.length ? `<button type="button" class="bulk-btn" data-act="bulk-srv-op" data-op="resume" title="Reprendre la supervision (${esc(pausedSrvs.length)})">${ic('play')}<span>Reprendre</span></button>` : ''}
      <button type="button" class="bulk-btn" data-act="bulk-srv-op" data-op="fav" title="${allFav ? 'Retirer des favoris' : '&Eacute;pingler en favoris'}">${ic('star')}<span>${allFav ? 'Retirer fav' : 'Favoris'}</span></button>
      ${autoCapable.length ? `<button type="button" class="bulk-btn" data-act="bulk-srv-op" data-op="auto" title="${allAuto ? 'D&eacute;sactiver l&rsquo;autoboot' : 'Activer l&rsquo;autoboot'}">${ic('zap')}<span>Autoboot ${allAuto ? 'OFF' : 'ON'}</span></button>` : ''}
      <button type="button" class="bulk-btn" data-act="bulk-srv-op" data-op="copy-mcp" title="Copier la config MCP combin&eacute;e (JSON)">${ic('copy')}<span>Config MCP</span></button>
      <button type="button" class="bulk-btn" data-act="bulk-srv-op" data-op="hide" title="Masquer la s&eacute;lection (session)">${ic('eyeOff')}<span>Masquer</span></button>
      <button type="button" class="bulk-btn danger" data-act="bulk-srv-op" data-op="remove" title="Supprimer les ${esc(n)} serveurs (avec confirmation)">${ic('trash')}<span>Supprimer</span></button>
      <button type="button" class="bulk-btn" data-act="bulk-srv-menu" aria-label="Plus d&rsquo;options de groupe" title="Plus d&rsquo;options de groupe (copier infos, JSON, URLs&hellip;)">&hellip;</button>
    </div>`;
  setHidden(bar, false);
}
/* Actions groupées : le moteur répond serveur par serveur, on ne déclare un
   succès que pour ce qu'il a confirmé. */
async function bulkPost(targets, action, extra) {
  const failed = [];
  for (const s of targets) {
    const j = await postAction({action, id: s.id, ...extra}, {quiet: true});
    if (!j.ok) {
      const why = j.needs_force ? 'port occupé par un autre processus' : (j.error || 'échec');
      failed.push((s.label || s.id) + ' (' + why + ')');
    }
  }
  return {total: targets.length, failed};
}
function bulkToast(res, successMsg, ms) {
  if (!res.failed.length) { toast(successMsg, 'ok', ms); return; }
  const more = res.failed.length > 3 ? ' …' : '';
  toast((res.total - res.failed.length) + '/' + res.total + ' réussi' + plS(res.total - res.failed.length) + ', ' + res.failed.length
    + ' échec' + plS(res.failed.length) + ' : ' + res.failed.slice(0, 3).join(', ') + more, 'err', 8000);
}
async function bulkSrvAction(op, idsOverride) {
  const srvs = getSelectedServerObjects(idsOverride);
  if (!srvs.length) return;
  const n = srvs.length;
  const touchSelected = srvs.some(s => s.id === selectedId);
  if (op === 'copy-info') { await copyMultiServersInfo(srvs.map(s => s.id), false); return; }
  if (op === 'copy-json') { await copyMultiServersInfo(srvs.map(s => s.id), true); return; }
  if (op === 'copy-mcp') { copyMultiServersMcpConfig(srvs); return; }
  if (op === 'copy-urls') {
    const lines = srvs.map(s => (s.label || s.id) + ' : ' + (ctxUrl(s) || srvCmd(s) || s.id));
    copyText(lines.join('\n'));
    toast(n + ' endpoints copi\u00e9s', 'ok', 2000);
    return;
  }
  if (op === 'copy-names') {
    copyText(srvs.map(s => s.label || s.id).join('\n'));
    toast(n + ' noms de serveurs copi\u00e9s', 'ok', 2000);
    return;
  }
  if (op === 'refresh') {
    const res = await bulkPost(srvs, 'refresh');
    if (touchSelected) { detailCache = null; _detailEtag = null; _lastSelectedSrvSig = ''; }
    await load();
    bulkToast(res, n + ' serveur' + (n > 1 ? 's' : '') + ' sond\u00e9' + (n > 1 ? 's' : ''), 2000);
    return;
  }
  if (op === 'start') {
    const targets = srvs.filter(s => s.can_start && s.state !== 'UP');
    if (!targets.length) return;
    const res = await bulkPost(targets, 'start');
    if (touchSelected) { detailCache = null; _detailEtag = null; _lastSelectedSrvSig = ''; }
    await load();
    // « start » accepté ne veut pas dire lancé : l'échec du lancement se lit
    // ensuite sur le serveur (last_error).
    for (const t of targets) {
      const s = byId(t.id);
      if (s && s.state !== 'UP' && s.last_error && !s.last_error.startsWith('d\u00e9marrage en cours')) {
        const name = s.label || s.id;
        if (!res.failed.some(f => f.startsWith(name + ' ('))) res.failed.push(name + ' (' + s.last_error + ')');
      }
    }
    bulkToast(res, targets.length + ' serveur' + (targets.length > 1 ? 's' : '') + ' d\u00e9marr\u00e9' + (targets.length > 1 ? 's' : ''), 2000);
    return;
  }
  if (op === 'stop') {
    const targets = srvs.filter(s => (s.can_start || s.via_ssh) && s.state === 'UP');
    if (!targets.length) return;
    const res = await bulkPost(targets, 'kill');
    if (touchSelected) { detailCache = null; _detailEtag = null; _lastSelectedSrvSig = ''; }
    await load();
    bulkToast(res, targets.length + ' serveur' + (targets.length > 1 ? 's' : '') + ' arr\u00eat\u00e9' + (targets.length > 1 ? 's' : ''), 2000);
    return;
  }
  if (op === 'pause') {
    const targets = srvs.filter(s => s.enabled);
    if (!targets.length) return;
    const res = await bulkPost(targets, 'toggle');
    if (touchSelected) { detailCache = null; _detailEtag = null; _lastSelectedSrvSig = ''; }
    await load();
    bulkToast(res, targets.length + ' serveur' + (targets.length > 1 ? 's' : '') + ' mis en pause', 2000);
    return;
  }
  if (op === 'resume') {
    const targets = srvs.filter(s => !s.enabled);
    if (!targets.length) return;
    const res = await bulkPost(targets, 'toggle');
    if (touchSelected) { detailCache = null; _detailEtag = null; _lastSelectedSrvSig = ''; }
    await load();
    bulkToast(res, targets.length + ' serveur' + (targets.length > 1 ? 's' : '') + ' repris', 2000);
    return;
  }
  if (op === 'fav') {
    const enable = !srvs.every(s => s.favorite === true);
    const targets = srvs.filter(s => Boolean(s.favorite) !== enable);
    const res = await bulkPost(targets, 'set_favorite', {enabled: enable});
    if (touchSelected) { detailCache = null; _detailEtag = null; _lastSelectedSrvSig = ''; }
    await load();
    bulkToast(res, enable ? (n + ' ajout\u00e9(s) aux favoris') : (n + ' retir\u00e9(s) des favoris'), 2000);
    return;
  }
  if (op === 'auto') {
    const cap = srvs.filter(s => s.can_start);
    if (!cap.length) return;
    const enable = !cap.every(s => s.auto_restart === true);
    const targets = cap.filter(s => Boolean(s.auto_restart) !== enable);
    const res = await bulkPost(targets, 'set_auto_restart', {enabled: enable});
    if (touchSelected) { detailCache = null; _detailEtag = null; _lastSelectedSrvSig = ''; }
    await load();
    bulkToast(res, 'Autoboot ' + (enable ? 'activ\u00e9' : 'd\u00e9sactiv\u00e9') + ' sur ' + cap.length + ' serveur' + plS(cap.length), 2000);
    return;
  }
  if (op === 'hide') {
    srvs.forEach(s => {
      hiddenServers.add(s.id);
      selectedServers.delete(s.id);
      if (selectedId === s.id) { selectedId = null; detailCache = null; _sigDetail = ''; _sigOverview = ''; }
    });
    render();
    toast(n + ' serveur' + (n > 1 ? 's' : '') + ' masqu\u00e9' + (n > 1 ? 's' : '') + ' (reviennent \u00e0 la r\u00e9ouverture)', 'ok', 2500);
    return;
  }
  if (op === 'remove') {
    const preview = srvs.slice(0, 6).map(s => s.label || s.id).join(', ') + (n > 6 ? ' \u2026' : '');
    const ok = await askConfirm({
      title: 'Supprimer ' + n + ' serveur' + (n > 1 ? 's' : ''),
      msg: 'Supprimer les ' + n + ' serveurs s\u00e9lectionn\u00e9s de la liste ?',
      detail: preview,
      okLabel: 'Supprimer (' + n + ')',
      danger: true,
    });
    if (!ok) return;
    for (const s of srvs) {
      const body = s.origin === 'seed' ? {action: 'remove', id: s.id, durable: true} : {action: 'remove', id: s.id};
      await postAction(body, {quiet: true});
      selectedServers.delete(s.id);
      if (selectedId === s.id) { selectedId = null; detailCache = null; _sigOverview = ''; _sigDetail = ''; _lastSelectedSrvSig = ''; }
    }
    await load();
    toast(n + ' serveur' + (n > 1 ? 's' : '') + ' supprim\u00e9' + (n > 1 ? 's' : ''), 'ok', 2200);
  }
}
function handleServerClick(id, ev) {
  if (!id) return;
  const ctrl = !!(ev && (ev.ctrlKey || ev.metaKey));
  const shift = !!(ev && ev.shiftKey);
  if (shift) {
    if (ev && ev.preventDefault) ev.preventDefault();
    try { const sel = window.getSelection && window.getSelection(); if (sel) sel.removeAllRanges(); } catch (e) {}
    const vis = visibleServerIds();
    const anchor = lastExpAnchorId || selectedId || id;
    const i1 = vis.indexOf(anchor);
    const i2 = vis.indexOf(id);
    if (!ctrl) selectedServers.clear();
    if (i1 >= 0 && i2 >= 0) {
      const a = Math.min(i1, i2), b = Math.max(i1, i2);
      for (let i = a; i <= b; i++) selectedServers.add(vis[i]);
    } else {
      selectedServers.add(id);
    }
    renderServers();
    return;
  }
  if (ctrl) {
    if (ev && ev.preventDefault) ev.preventDefault();
    try { const sel = window.getSelection && window.getSelection(); if (sel) sel.removeAllRanges(); } catch (e) {}
    if (selectedServers.size === 0 && selectedId && selectedId !== id) {
      if (visibleServerIds().includes(selectedId)) selectedServers.add(selectedId);
    }
    if (selectedServers.has(id)) selectedServers.delete(id);
    else selectedServers.add(id);
    lastExpAnchorId = id;
    renderServers();
    return;
  }
  selectedServers.clear();
  lastExpAnchorId = id;
  const s = byId(id);
  if (isSwarmInstance(s) && typeof openSwarmView === 'function') {
    openSwarmView('hive', undefined, s.id);
    return;
  }
  select(id);
}
function visibleToolNames() {
  return [...document.querySelectorAll('#toolsRowsBox .tool[data-tool]')]
    .map(r => r.dataset.tool)
    .filter(Boolean);
}
function pruneSelectedTools() {
  if (!selectedTools.size || !detailCache) return;
  const known = new Set((detailCache.tools_list || []).map(t => t.name));
  for (const nm of [...selectedTools]) {
    if (!known.has(nm)) selectedTools.delete(nm);
  }
}
function getSelectedToolObjects(namesOverride) {
  if (!detailCache) return [];
  const all = detailCache.tools_list || [];
  const byName = new Map(all.map(t => [t.name, t]));
  if (Array.isArray(namesOverride)) {
    return namesOverride.map(nm => byName.get(nm) || {name: nm, desc: ''});
  }
  pruneSelectedTools();
  const vis = visibleToolNames();
  const ordered = vis.filter(x => selectedTools.has(x));
  const rest = [...selectedTools].filter(x => !ordered.includes(x));
  return [...ordered, ...rest].map(nm => byName.get(nm)).filter(Boolean);
}
function selectAllVisibleTools() {
  const vis = visibleToolNames();
  if (!vis.length) return;
  vis.forEach(x => selectedTools.add(x));
  lastToolAnchor = vis[vis.length - 1];
  refreshToolsBox();
}
function clearSelectedTools() {
  if (!selectedTools.size) return;
  selectedTools.clear();
  refreshToolsBox();
}
function renderToolsBulkBar() {
  const bar = document.getElementById('toolsBulkBar');
  if (!bar) return;
  if (!detailCache) {
    setHidden(bar, true);
    bar.innerHTML = '';
    return;
  }
  const tools = getSelectedToolObjects();
  const n = tools.length;
  if (!n) {
    setHidden(bar, true);
    bar.innerHTML = '';
    return;
  }
  const offTools = tools.filter(t => t.disabled);
  const onTools = tools.filter(t => !t.disabled);
  const allExpanded = tools.every(t => expandedTools.has(detailCache.id + '::' + t.name));
  const hint = n === 1 ? ' <span class="bulk-hint">&middot; Ctrl+clic ou Shift+clic pour en ajouter</span>' : '';
  bar.innerHTML = `
    <div class="bulk-bar-top">
      <span class="bulk-cnt">${ic('check')} <b>${esc(n)}</b> outil${n > 1 ? 's' : ''} s&eacute;lectionn&eacute;${n > 1 ? 's' : ''}${hint}</span>
      <div class="bulk-top-acts">
        <button type="button" class="bulk-link" data-act="bulk-tool-all" title="S&eacute;lectionner tous les outils affich&eacute;s (Ctrl+A)">Tout</button>
        <button type="button" class="bulk-x" data-act="bulk-tool-clear" aria-label="Effacer la s&eacute;lection d&rsquo;outils" title="Effacer la s&eacute;lection (&Eacute;chap)">&times;</button>
      </div>
    </div>
    <div class="bulk-bar-acts">
      ${offTools.length ? `<button type="button" class="bulk-btn primary" data-act="bulk-tool-op" data-op="on">${ic('check')}<span>Activer (${esc(offTools.length)})</span></button>` : ''}
      ${onTools.length ? `<button type="button" class="bulk-btn danger" data-act="bulk-tool-op" data-op="off">${ic('x')}<span>D&eacute;sactiver (${esc(onTools.length)})</span></button>` : ''}
      <button type="button" class="bulk-btn" data-act="bulk-tool-op" data-op="${allExpanded ? 'collapse' : 'expand'}">${ic('search')}<span>${allExpanded ? 'Replier' : 'D&eacute;plier'}</span></button>
      <button type="button" class="bulk-btn" data-act="bulk-tool-op" data-op="copy-info">${ic('copy')}<span>Copier infos</span></button>
      <button type="button" class="bulk-btn" data-act="bulk-tool-op" data-op="copy-schema">${ic('copy')}<span>Sch&eacute;mas JSON</span></button>
      <button type="button" class="bulk-btn" data-act="bulk-tool-op" data-op="copy-names">${ic('tag')}<span>Noms</span></button>
      <button type="button" class="bulk-btn" data-act="bulk-tool-menu" aria-label="Plus d&rsquo;options de groupe" title="Plus d&rsquo;options de groupe">&hellip;</button>
    </div>`;
  setHidden(bar, false);
}
async function bulkToolAction(op, idOverride, namesOverride) {
  const id = idOverride || (detailCache && detailCache.id) || selectedId;
  if (!id) return;
  const s = (state && state.servers ? state.servers : []).find(x => x.id === id) || {};
  const d = (detailCache && detailCache.id === id) ? detailCache : {};
  const srvLabel = d.label || s.label || id;
  const tools = getSelectedToolObjects(namesOverride);
  if (!tools.length) return;
  const n = tools.length;
  if (op === 'copy-info') {
    const txt = tools.map(t => formatToolInfoText(srvLabel, t)).join('\n\n' + '-'.repeat(40) + '\n\n');
    copyText(txt);
    toast('Infos de ' + n + ' outil' + plS(n) + ' copi\u00e9es', 'ok', 2200);
    return;
  }
  if (op === 'copy-schema') {
    const arr = tools.map(t => ({
      name: t.name,
      description: t.desc || '',
      disabled: !!t.disabled,
      inputSchema: t.input_schema || {type: 'object', properties: {}},
    }));
    copyText(JSON.stringify(arr, null, 2));
    toast('Sch\u00e9mas JSON de ' + n + ' outil' + plS(n) + ' copi\u00e9s', 'ok', 2200);
    return;
  }
  if (op === 'copy-names') {
    copyText(tools.map(t => t.name).join('\n'));
    toast(n + ' noms d\u2019outils copi\u00e9s', 'ok', 2000);
    return;
  }
  if (op === 'copy-refs') {
    copyText(tools.map(t => srvLabel + '.' + t.name).join('\n'));
    toast(n + ' r\u00e9f\u00e9rences copi\u00e9es', 'ok', 2000);
    return;
  }
  if (op === 'expand') {
    tools.forEach(t => expandedTools.add(id + '::' + t.name));
    refreshToolsBox();
    return;
  }
  if (op === 'collapse') {
    tools.forEach(t => expandedTools.delete(id + '::' + t.name));
    refreshToolsBox();
    return;
  }
  if (op === 'on' || op === 'off') {
    const targets = op === 'on' ? tools.filter(t => t.disabled) : tools.filter(t => !t.disabled);
    if (!targets.length) return;
    for (const t of targets) await postAction({action: 'toggle_tool', id, tool: t.name}, {quiet: true});
    const r = await fetch('/api/detail?id=' + encodeURIComponent(id));
    if (r.ok) { detailCache = await r.json(); renderDetail(); }
    await load();
    toast(targets.length + ' outil' + plS(targets.length) + (op === 'on' ? ' r\u00e9activ\u00e9' : ' d\u00e9sactiv\u00e9') + plS(targets.length), 'ok', 2000);
  }
}
function handleToolClick(el, ev) {
  if (!detailCache || !el || !el.dataset.tool) return;
  const name = el.dataset.tool;
  const ctrl = !!(ev && (ev.ctrlKey || ev.metaKey));
  const shift = !!(ev && ev.shiftKey);
  if (shift) {
    if (ev && ev.preventDefault) ev.preventDefault();
    try { const sel = window.getSelection && window.getSelection(); if (sel) sel.removeAllRanges(); } catch (e) {}
    const vis = visibleToolNames();
    const anchor = lastToolAnchor || name;
    const i1 = vis.indexOf(anchor);
    const i2 = vis.indexOf(name);
    if (!ctrl) selectedTools.clear();
    if (i1 >= 0 && i2 >= 0) {
      const a = Math.min(i1, i2), b = Math.max(i1, i2);
      for (let i = a; i <= b; i++) selectedTools.add(vis[i]);
    } else {
      selectedTools.add(name);
    }
    refreshToolsBox();
    return;
  }
  if (ctrl) {
    if (ev && ev.preventDefault) ev.preventDefault();
    try { const sel = window.getSelection && window.getSelection(); if (sel) sel.removeAllRanges(); } catch (e) {}
    if (selectedTools.has(name)) selectedTools.delete(name);
    else selectedTools.add(name);
    lastToolAnchor = name;
    refreshToolsBox();
    return;
  }
  selectedTools.clear();
  lastToolAnchor = name;
  toggleToolExpand(el);
}

function setExpStateFilter(mode) {
  expStateFilter = mode || 'all';
  overviewFilter = expStateFilter === 'up' ? 'up' : null;
  document.querySelectorAll('#expStatePills .exp-pill').forEach(b => {
    const sel = b.dataset.mode === expStateFilter;
    b.classList.toggle('sel', sel);
    b.setAttribute('aria-pressed', sel ? 'true' : 'false');
  });
  renderServers();
  if (!selectedId && activeView !== 'swarm') renderOverview();
}

function setExplorerTab(tab) {
  const next = tab === 'swarm' ? 'swarm' : 'mcp';
  if (explorerTab !== next) selectedServers.clear();
  explorerTab = next;
  const bMcp = document.getElementById('explTabMcp');
  const bSw = document.getElementById('explTabSwarm');
  if (bMcp) { bMcp.classList.toggle('sel', next === 'mcp'); bMcp.setAttribute('aria-selected', next === 'mcp' ? 'true' : 'false'); }
  if (bSw) { bSw.classList.toggle('sel', next === 'swarm'); bSw.setAttribute('aria-selected', next === 'swarm' ? 'true' : 'false'); }
  _sigServers = '';
  _sigAnn = '';
  if (next === 'swarm') {
    openSwarmView();
  } else {
    if (activeView === 'swarm') {
      activeView = 'dashboard';
      if (typeof swarmStopPoll === 'function') swarmStopPoll();
      render();
    } else {
      renderServers();
      renderAnnouncements();
    }
  }
}
function expStateMatch(s, mode) {
  const locked = s.locked && !s.paired;
  if (mode === 'up') return s.state === 'UP';
  if (mode === 'down') return s.enabled && (s.state === 'DOWN' || s.state === 'PORT-ONLY') && !locked;
  if (mode === 'locked') return locked;
  if (mode === 'paused') return !s.enabled || s.state === 'DISABLED';
  return true;
}
/* Nombre de serveurs derrière chaque filtre ; un filtre qui ne montrerait rien est
   retiré, sauf s'il est actif (il faut pouvoir en sortir). */
function renderStatePills() {
  const swarm = explorerTab === 'swarm';
  const list = (state && state.servers || []).filter(s => !hiddenServers.has(s.id) && isSwarmServer(s) === swarm);
  document.querySelectorAll('#expStatePills .exp-pill').forEach(b => {
    const mode = b.dataset.mode;
    const n = mode === 'all' ? list.length : list.filter(s => expStateMatch(s, mode)).length;
    let c = b.querySelector('.pill-n');
    if (!c) { c = document.createElement('span'); c.className = 'pill-n'; b.append(' ', c); }
    setText(c, String(n));
    // « Pause » garde aussi les agents compilés non démarrés de l'onglet Swarm.
    setHidden(b, !n && mode !== 'all' && mode !== 'up' && mode !== expStateFilter && !(swarm && mode === 'paused'));
  });
}
function srvVisible(s, q) {
  if (hiddenServers.has(s.id)) return false;
  if (explorerTab === 'swarm' && !isSwarmServer(s)) return false;
  if (explorerTab !== 'swarm' && isSwarmServer(s)) return false;
  if (overviewFilter === 'up' && s.state !== 'UP') return false;
  if (!expStateMatch(s, expStateFilter)) return false;
  if (q) {
    const hay = (s.label + ' ' + s.id + ' ' + (s.framework || '') + ' '
      + (s.swarm_kind ? ('swarm swarm-control ' + s.swarm_kind + ' ' + (s.swarm_agent || '') + ' resident ') : '')
      + (s.in_container ? ('docker conteneur container ' + (s.container_name || '') + ' ') : '')
      + (s.transport === 'http' ? (s.transport_info.port ?? '') : '') + ' ' + (s.state || '')).toLowerCase();
    if (!hay.includes(q)) return false;
  }
  return true;
}
/* Agents compilés (ou avec port résident connu dans swarm-control) pas encore suivis
   dans `state.servers`, groupés par hôte ('local' ou IP distante).
   Règle : tout agent compilé OU avec son propre port bindé (OFF ou ON) apparaît dans
   la barre latérale de l'onglet Swarm. */
function swarmCompiledSidebarMap() {
  const byHost = {};
  if (typeof swarmData === 'undefined' || !swarmData || !Array.isArray(swarmData.instances)) {
    return byHost;
  }
  const tracked = new Set();
  for (const s of (state && state.servers) || []) {
    if (s.swarm_kind !== 'resident') continue;
    const h = hostOf(s);
    const rawAg = s.swarm_agent || s.label || '';
    const ag = String(rawAg).replace(/^swarm-/i, '').trim().toLowerCase();
    if (ag) tracked.add(h + '::' + ag);
  }
  const seen = new Set();
  for (const inst of swarmData.instances) {
    const instSrv = byId(inst.id);
    let h = instSrv ? hostOf(instSrv) : 'local';
    if (!instSrv) {
      let raw = inst.host || '';
      if (!raw && inst.url) {
        try { raw = new URL(inst.url).hostname; } catch (_) {}
      }
      if (raw && !isLoopbackHost(raw)) h = raw;
    }
    for (const a of (inst.agents || [])) {
      const hasCompiled = a.compiled === true || Boolean(a.executable);
      const hasBoundPort = Boolean(a.resident && a.resident.url);
      if (!hasCompiled && !hasBoundPort) continue;
      const nm = String(a.name || '').trim();
      if (!nm) continue;
      const key = h + '::' + nm.toLowerCase();
      if (tracked.has(key) || seen.has(key)) continue;
      seen.add(key);
      (byHost[h] = byHost[h] || []).push(Object.assign({}, a, {
        _instanceId: inst.id,
        _instanceLabel: inst.label || inst.id,
        _hostKey: h,
      }));
    }
  }
  return byHost;
}
function swarmCompiledVisible(a, q) {
  if (overviewFilter === 'up' || expStateFilter === 'up') return false;
  if (expStateFilter === 'locked' || expStateFilter === 'down') return false;
  if (q) {
    const hay = (String(a.name || '') + ' ' + String(a.runner || '') + ' ' + String(a.class || '')
      + ' swarm compile compil\u00e9 resident off ' + String((a.resident && a.resident.url) || '')).toLowerCase();
    if (!hay.includes(q)) return false;
  }
  return true;
}
function swarmCompiledEndpoint(a) {
  const raw = a && a.resident && a.resident.url ? String(a.resident.url).trim() : '';
  if (!raw) return { label: '', title: '' };
  try {
    const u = new URL(raw);
    const port = u.port || (u.protocol === 'https:' ? '443' : '80');
    const hostKey = a._hostKey && a._hostKey !== 'local' ? a._hostKey : '';
    const uHost = (u.hostname || '').toLowerCase();
    const isLocalBind = isLoopbackHost(uHost) || uHost === '0.0.0.0' || uHost === '::' || uHost === '[::]';
    if (hostKey && isLocalBind) {
      return { label: `${hostKey}:${port}`, title: `${hostKey}:${port}${u.pathname || ''}` };
    }
    if (!hostKey && isLocalBind) {
      return { label: `:${port}`, title: raw };
    }
    return { label: `${u.hostname}:${port}`, title: raw };
  } catch (_) {
    const stripped = raw.replace(/^https?:\/\//i, '');
    return { label: stripped, title: raw };
  }
}
function swarmCompiledRow(a) {
  const isSel = activeView === 'swarm' && typeof swarmInspectedAgent !== 'undefined' && swarmInspectedAgent
    && (swarmInspectedAgent.name || '').toLowerCase() === (a.name || '').toLowerCase()
    && (!swarmInspectedAgent.instId || swarmInspectedAgent.instId === a._instanceId);
  const logoSrc = swarmLogoUrl(a.name, 'resident', a.class || '');
  const logoHtml = `<span class="srv-logo swarm-logo swarm-res" title="Agent Swarm-control (${esc(a.name)})"><img class="swarm-img" src="${esc(logoSrc)}" alt="" aria-hidden="true"></span>`;
  const ep = swarmCompiledEndpoint(a);
  const runnerLogo = (a.runner && typeof swarmRunnerLogoOnly === 'function')
    ? swarmRunnerLogoOnly(a.runner)
    : '';
  const kindTag = (a.compiled === true || Boolean(a.executable))
    ? '<span class="tag swarm" title="Agent Swarm compil\u00e9 (ex\u00e9cutable autonome)">COMPIL\u00c9</span>'
    : '<span class="tag swarm" title="Agent Swarm avec port r\u00e9sident">R\u00c9SIDENT</span>';
  const portPill = ep.label ? `<span class="srow-pill" title="${esc(ep.title)}">${esc(ep.label)}</span>` : '';
  return `<div class="srow ${isSel ? 'sel' : ''} off"
    role="listitem" tabindex="0"${isSel ? ' aria-current="true"' : ''} aria-label="Agent Swarm ${esc(a.name)} (OFF)"
    title="Agent Swarm hors-ligne \u2014 cliquer pour ouvrir sa fiche"
    data-act="swarm-inspect-agent" data-inst="${esc(a._instanceId)}" data-name="${esc(a.name)}" data-runner="${esc(a.runner || '')}">
    <div class="l1">
      <span class="dot DISABLED"></span>${logoHtml}
      <span class="nm" title="${esc(a.name)}">${esc(a.name)}</span>
      <div class="l1-right">
        ${runnerLogo}
      </div>
    </div>
    <div class="l2">
      <div class="srow-meta">
        <span class="st DISABLED">OFF</span>${portPill}${kindTag}
      </div>
    </div>
  </div>`;
}
function renderServers() {
  const explEl = document.getElementById('explorer');
  const localBox = document.getElementById('srvList');
  const groupsBox = document.getElementById('remoteGroups');
  const label = document.getElementById('remoteLabel');
  const count = document.getElementById('localCount');
  const localHead = document.getElementById('localHead');
  const clr = document.getElementById('srvFilterClear');
  const qRaw = (document.getElementById('srvFilter')?.value || '').trim();
  const q = qRaw.toLowerCase();
  if (clr) setHidden(clr, !qRaw);
  pruneSelectedServers();
  const keys = groupKeys();
  const compiledByHost = explorerTab === 'swarm' ? swarmCompiledSidebarMap() : {};
  const sig = JSON.stringify([
    state.servers,
    state.swarm_stats,
    state.swarm_logos_rev,
    state.settings && state.settings.ssh_hosts,
    (state.peers || []).map(p => [p.ip, (p.servers || []).map(x => [x.id, x.version, x.transport_info && x.transport_info.port])]),
    storeVersions,
    selectedId,
    activeView,
    explorerTab,
    [...selectedServers],
    overviewFilter,
    expStateFilter,
    q,
    [...hiddenServers],
    keys.map(k => [k, groupClosed(k)]),
    groupClosed('local'),
    Object.keys(FRAMEWORKS).length,
    Object.keys(compiledByHost).sort().map(k => [k, compiledByHost[k].map(a => [a.name, a.runner || '', Boolean(a.compiled || a.executable), (a.resident && a.resident.url) || ''])]),
    (activeView === 'swarm' && typeof swarmInspectedAgent !== 'undefined' && swarmInspectedAgent)
      ? (swarmInspectedAgent.instId + ':' + swarmInspectedAgent.name) : '',
    (activeView === 'swarm' && typeof swarmSelectedInst !== 'undefined') ? swarmSelectedInst : ''
  ]);
  if (sig === _sigServers) return;
  _sigServers = sig;
  renderStatePills();
  const active = document.activeElement;
  let focusSpec = null;
  if (explEl && active && explEl.contains(active)) {
    const srow = active.closest ? active.closest('.srow[data-id]') : null;
    if (active.matches && active.matches('.srow[data-id]')) {
      focusSpec = {kind: 'srow', id: active.dataset.id};
    } else if (srow && active.dataset && active.dataset.act) {
      focusSpec = {kind: 'rowbtn', id: srow.dataset.id, act: active.dataset.act, op: active.dataset.op || ''};
    } else if (active.matches && active.matches('.grp-toggle[data-key]') && active.dataset.key !== 'local') {
      focusSpec = {kind: 'grp', key: active.dataset.key};
    }
  }
  const localNameEl = localHead ? localHead.querySelector('.gname') : null;
  if (localNameEl) localNameEl.textContent = explorerTab === 'swarm' ? 'Cette machine' : 'Serveurs locaux';
  // Invite d'installation propre à CETTE machine : seulement sans orchestrateur local.
  const swarmInstalled = Boolean((state.servers || []).some(s => isSwarmInstance(s) && hostOf(s) === 'local'));
  const swarmInstallRow = (explorerTab === 'swarm' && !swarmInstalled && !q)
    ? `<div class="expl-swarm-install" role="listitem"><button type="button" data-act="swarm-install" title="Swarm Control n'est pas install&eacute; sur cette machine">${ic('download')} Installer Swarm Control sur cette machine</button></div>`
    : '';
  if (!state.servers.length) {
    setHidden(localHead, false); setText(count, '0/0');
    localBox.innerHTML = (explorerTab === 'swarm'
      ? (swarmInstallRow || '<div class="empty-sec" role="listitem">aucun serveur Swarm</div>')
      : '<div class="empty-sec" role="listitem">aucun serveur \u2014 lance un scan</div>');
    setHidden(label, true); groupsBox.innerHTML = '';
    const hb = document.getElementById('hiddenBar');
    if (hb) setHidden(hb, true);
    renderExpBulkBar();
    return;
  }
  const shown = state.servers.filter(s => !hiddenServers.has(s.id));
  const localAll = shown.filter(s => hostOf(s) === 'local');
  const local = localAll.filter(s => srvVisible(s, q));
  const remotes = shown.filter(s => hostOf(s) !== 'local');
  const byKey = {};
  remotes.forEach(s => { const k = hostOf(s); (byKey[k] = byKey[k] || []).push(s); });
  const hb = document.getElementById('hiddenBar');
  if (hb) {
    const n = hiddenServers.size;
    setHidden(hb, !n);
    if (n) hb.innerHTML = ic('eyeOff') + ' ' + esc(n) + ' serveur' + (n > 1 ? 's' : '')
      + ' masqu\u00e9' + (n > 1 ? 's' : '') + ' (' + (n > 1 ? 'reviennent' : 'revient') + ' \u00e0 la r\u00e9ouverture) <b>afficher</b>';
  }
  const upOf = rows => rows.filter(s => s.state === 'UP').length;
  const favFirst = rows => rows.slice().sort((a, b) => ((b.favorite === true) - (a.favorite === true)));
  const orderRows = rows => explorerTab === 'swarm'
    ? rows.slice().sort((a, b) => (isSwarmInstance(b) - isSwarmInstance(a)) || ((b.favorite === true) - (a.favorite === true)))
    : favFirst(rows);
  const noneMatch = '<div class="empty-sec" role="listitem">aucun serveur ne correspond au filtre</div>';
  setHidden(localHead, false);
  const locClosed = groupClosed('local');
  localHead.classList.toggle('closed', locClosed);
  const localToggle = localHead.querySelector('.grp-toggle');
  if (localToggle) localToggle.setAttribute('aria-expanded', locClosed ? 'false' : 'true');
  localBox.classList.toggle('closed', locClosed);
  const localScope = explorerTab === 'swarm'
    ? localAll.filter(isSwarmServer)
    : localAll.filter(s => !isSwarmServer(s));
  const localCompiledAll = explorerTab === 'swarm' ? (compiledByHost.local || []) : [];
  const localCompiled = localCompiledAll.filter(a => swarmCompiledVisible(a, q));
  const localTotal = localScope.length + localCompiledAll.length;
  setText(count, upOf(localScope) + '/' + localTotal);
  const localRowsHtml = (local.length ? orderRows(local).map(srvRow).join('') : '')
    + (localCompiled.length ? localCompiled.map(swarmCompiledRow).join('') : '');
  localBox.innerHTML = swarmInstallRow + (localRowsHtml
    ? localRowsHtml
    : (localTotal ? (swarmInstallRow ? '' : noneMatch)
      : (explorerTab === 'swarm'
        ? (swarmInstallRow ? '' : '<div class="empty-sec" role="listitem">aucun serveur Swarm</div>')
        : '<div class="empty-sec" role="listitem">aucun serveur \u2014 lance un scan</div>')));
  const sshIpSet = new Set(((state.settings && state.settings.ssh_hosts) || []).map(h => h.ip));
  const allRemoteKeys = keys.slice();
  if (explorerTab === 'swarm') {
    Object.keys(compiledByHost).forEach(k => { if (k !== 'local' && !allRemoteKeys.includes(k)) allRemoteKeys.push(k); });
  }
  const visibleRemoteKeys = explorerTab === 'swarm'
    ? allRemoteKeys.filter(k => (byKey[k] || []).some(isSwarmServer) || (compiledByHost[k] || []).length > 0)
    : keys.filter(k => sshIpSet.has(k) || (byKey[k] || []).some(s => !isSwarmServer(s)));
  setHidden(label, !visibleRemoteKeys.length);
  groupsBox.innerHTML = visibleRemoteKeys.map((k, idx) => {
    const all = explorerTab === 'swarm'
      ? (byKey[k] || []).filter(isSwarmServer)
      : (byKey[k] || []).filter(s => !isSwarmServer(s));
    const rows = all.filter(s => srvVisible(s, q));
    const compAll = explorerTab === 'swarm' ? (compiledByHost[k] || []) : [];
    const compRows = compAll.filter(a => swarmCompiledVisible(a, q));
    const total = all.length + compAll.length;
    const bodyId = 'grpBody_' + idx;
    const bodyHtml = (rows.length ? orderRows(rows).map(srvRow).join('') : '')
      + (compRows.length ? compRows.map(swarmCompiledRow).join('') : '');
    const body = bodyHtml
      ? bodyHtml
      : (total ? noneMatch
        : '<div class="empty-sec empty-indent" role="listitem">aucun serveur import&eacute; de cette machine</div>');
    return groupHeadHtml(k, k, upOf(all), total, true, bodyId)
      + `<div id="${esc(bodyId)}" class="grpbody mbody ${groupClosed(k)?'closed':''}" role="list" aria-label="Serveurs sur ${esc(k)}">${body}</div>`;
  }).join('');
  if (focusSpec && explEl) {
    let target = null;
    if (focusSpec.kind === 'srow') {
      target = [...explEl.querySelectorAll('.srow[data-id]')].find(r => r.dataset.id === focusSpec.id) || null;
    } else if (focusSpec.kind === 'rowbtn') {
      const row = [...explEl.querySelectorAll('.srow[data-id]')].find(r => r.dataset.id === focusSpec.id);
      if (row) {
        const btns = [...row.querySelectorAll('button[data-act]')];
        target = (focusSpec.op && btns.find(b => b.dataset.act === focusSpec.act && b.dataset.op === focusSpec.op))
          || btns.find(b => b.dataset.act === focusSpec.act)
          || row;
      }
    } else if (focusSpec.kind === 'grp') {
      target = [...explEl.querySelectorAll('.grp-toggle[data-key]')].find(g => g.dataset.key === focusSpec.key) || null;
    }
    if (target && document.activeElement !== target) {
      try { target.focus({preventScroll: true}); } catch (e) {}
    }
  }
  renderExpBulkBar();
}

