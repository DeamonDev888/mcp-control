/* Helpers pour les onglets Identité & Sessions, Guide d'appairage et Verdicts
   (toutes les interpolations passent par esc() / ic()). */
function copyDataText(el) {
  const txt = el && el.dataset ? el.dataset.text : '';
  if (txt) copyText(txt);
}
let localPairRights = ['lecture', 'pilotage', 'execution'];
function localClientState() {
  const lc = state && state.local_client;
  if (lc && typeof lc === 'object') return lc;
  return {
    paired: false,
    keyid: null,
    label: null,
    rights: [],
    fingerprint_court: null,
    url: (window.location && window.location.origin) || 'http://127.0.0.1:5090',
  };
}
function gatewayBridgeUrl(uiUrl) {
  return uiUrl || localClientState().url || (window.location && window.location.origin) || 'http://127.0.0.1:5090';
}
function gatewayBridgeJson(uiUrl) {
  const url = gatewayBridgeUrl(uiUrl);
  const bCmd = (state && state.bridge_command) || 'mcp-control';
  return JSON.stringify({
    mcpServers: {
      'mcp-control': {
        command: bCmd,
        args: ['bridge', '--url', url],
      },
    },
  }, null, 2);
}
function gatewayBridgeHermes(uiUrl) {
  const url = gatewayBridgeUrl(uiUrl);
  const bCmd = (state && state.bridge_command) || 'mcp-control';
  const args = ['bridge', '--url', url].map(a => JSON.stringify(a)).join(', ');
  return 'mcp_servers:\n  mcp-control:\n    command: ' + JSON.stringify(bCmd) + '\n    args: [' + args + ']\n    enabled: true';
}
function gatewayBridgeClaude(uiUrl) {
  const url = gatewayBridgeUrl(uiUrl);
  const bCmd = (state && state.bridge_command) || 'mcp-control';
  return 'claude mcp add mcp-control -- ' + quoteShellArg(bCmd) + ' bridge --url ' + quoteShellArg(url);
}
function localPairRightChange(el) {
  const r = el && el.dataset ? el.dataset.right : '';
  if (!r) return;
  if (el.checked) {
    if (!localPairRights.includes(r)) localPairRights.push(r);
  } else {
    localPairRights = localPairRights.filter(x => x !== r);
  }
}
async function localClientPair(rights, label) {
  const chosen = Array.isArray(rights) && rights.length ? rights : ['lecture', 'pilotage', 'execution'];
  const j = await postAction({action: 'local_client_pair', rights: chosen, label: label || 'Poste local (UI)'}, {quiet: true});
  if (!j || !j.ok) {
    toast((j && j.error) || 'appairage local refus\u00e9', 'err', 4000);
    return j;
  }
  toast('Poste local appair\u00e9 (' + (j.keyid || 'mcc-local') + ') \u2014 pont mcp-control bridge pr\u00eat', 'ok', 3500);
  await load();
  const accDlg = document.getElementById('accessDlg');
  if (accDlg && accDlg.open) await refreshAccess(true);
  if (selectedId && detailCache) {
    _sigDetail = '';
    renderDetail();
  }
  const stDlg = document.getElementById('storeDlg');
  if (stDlg && stDlg.open) renderStoreItems();
  return j;
}
async function localClientPairQuick() {
  return localClientPair(['lecture', 'pilotage', 'execution'], 'Poste local (UI)');
}
async function localClientPairFromUi() {
  const rights = localPairRights.length ? [...localPairRights] : ['lecture'];
  return localClientPair(rights, 'Poste local (UI)');
}
function storeOpenConf(storeId) {
  const instMap = storeInstalledMap(storeTargetHost);
  const item = storeItems && storeItems.find(x => x.id === storeId);
  const installed = (item && instMap.get(storeSrvId(item))) || null;
  const host = storeTargetHost || 'local';
  // Les id `store-…` d'une machine SSH sont ceux de SON moteur : ici, le même id
  // désigne le serveur local. La fiche à ouvrir est celle suivie par machine et port.
  let srv;
  if (host === 'local') {
    srv = installed || byId('store-' + storeId);
  } else {
    const port = installed && installed.transport === 'http' && installed.transport_info && installed.transport_info.port;
    srv = port ? ((state && state.servers) || []).find(s =>
      s.transport === 'http' && normHostKey(hostOf(s)) === normHostKey(host) && s.transport_info.port === port) : null;
  }
  const dlg = document.getElementById('storeDlg');
  if (dlg && dlg.open) dlg.close();
  if (srv && srv.id) {
    select(srv.id, {detailTab: 'conf'});
  } else if (host !== 'local' && installed) {
    toast(installed.transport === 'http'
      ? `Serveur pas encore suivi ici : lancez \u00ab SSH & d\u00e9couvrir \u00bb sur ${host} dans Machines`
      : `Ce serveur tourne derri\u00e8re le moteur de ${host} (stdio) : sa configuration se copie depuis ce moteur`, 'warn', 6000);
  } else {
    toast('Serveur introuvable dans la liste locale', 'warn');
  }
}
function pairGuideHtml(uiUrl) {
  const url = gatewayBridgeUrl(uiUrl);
  const bCmd = (state && state.bridge_command) || 'mcp-control';
  const cmdPair = quoteShellArg(bCmd) + ' auth pair ' + url;
  const lc = localClientState();
  const blk = (lang, title, hl) =>
    `<div class="conf-block"><div class="conf-head"><span class="conf-lang">${esc(lang)}</span><span>${esc(title)}</span><button type="button" class="copy-btn" data-act="copy-conf">${ic('copy')}<span>Copier</span></button></div><pre>${hl}</pre></div>`;
  const checks = ['lecture', 'pilotage', 'execution'].map(r =>
    `<label class="acc-chk"><input type="checkbox" data-right="${esc(r)}" ${localPairRights.includes(r) ? 'checked' : ''} data-act="local-pair-right">${esc(r)}</label>`
  ).join('');
  const localCard = lc.paired
    ? `<div class="acc-card ok">
        <div class="acc-h">
          <span class="acc-tool">${ic('check')} Ce poste est appair&eacute; avec la passerelle</span>
          <span class="acc-tag ok">${esc(lc.keyid || '')}</span>
        </div>
        <div class="acc-who">Empreinte <span class="acc-fp">${esc(lc.fingerprint_court || '')}</span> &middot; droits : <b>${esc((lc.rights || []).join(', ') || 'lecture')}</b></div>
        <div class="acc-acts">${checks}<span class="acc-acts-sep" aria-hidden="true"></span>
          <button type="button" data-act="local-pair-ui">${ic('refresh')} R&eacute;-appairer (nouvelle cl&eacute;)</button>
        </div>
      </div>`
    : `<div class="acc-card warn">
        <div class="acc-h">
          <span class="acc-tool">${ic('lock')} Appairer ce poste en 1 clic (sans terminal)</span>
          <span class="acc-tag warn">Non appair&eacute;</span>
        </div>
        <div class="acc-who">G&eacute;n&egrave;re une cl&eacute; Ed25519 locale dans votre trousseau et l&rsquo;autorise sur la passerelle <code>/mcp</code> ainsi que sur les ponts hybrides <code>/mcp/s/&lt;id&gt;</code>.</div>
        <div class="acc-acts">${checks}<span class="acc-acts-sep" aria-hidden="true"></span>
          <button type="button" class="primary" data-act="local-pair-ui">${ic('lock')} Appairer ce poste maintenant</button>
        </div>
      </div>`;
  return `<div class="acc-sub">1. Appairage rapide de ce poste (UI)</div>
    ${localCard}
    <div class="acc-sub">2. Configurer votre assistant IA (Passerelle globale /mcp)</div>
    <div class="acc-card acc-guide-card">
      <div class="acc-who">Un seul bloc ci-dessous donne acc&egrave;s &agrave; <b>tous vos serveurs</b> via le pont sign&eacute; <code>mcp-control bridge</code> (RFC 9421) :</div>
      ${blk('JSON', 'Claude Desktop / Cursor / VS Code \u2014 mcpServers', hlJson(gatewayBridgeJson(url)))}
      ${blk('CLI', 'Claude Code \u2014 claude mcp add', hlCli(gatewayBridgeClaude(url)))}
      ${blk('YAML', 'Hermes \u2014 config.yaml', hlYaml(gatewayBridgeHermes(url)))}
      <details class="fold acc-lan-fold">
        <summary>Appairer une autre machine (LAN / Terminal CLI)</summary>
        <div class="acc-who">Ex&eacute;cutez cette commande sur la machine cliente puis validez le code &agrave; 6 chiffres ci-dessus :</div>
        ${blk('CLI', 'Terminal \u2014 Demande d\u2019appairage Ed25519', hlCli(cmdPair))}
      </details>
    </div>`;
}
function renderAccIdentity() {
  const box = document.getElementById('accIdentity');
  if (!box || !accessState) return;
  const id = accessState.server_identity || {};
  const tls = accessState.tls || {};
  const sess = accessState.sessions || {active: (state && state.sessions_active) || 1, max: 8};
  const storageBadge = id.storage === 'keyring'
    ? `<span class="acc-tag ok">${ic('check')} Trousseau syst&egrave;me (keyring)</span>`
    : (id.storage === 'file_fallback'
      ? `<span class="acc-tag warn">${ic('warn')} Repli fichier local (file_fallback)</span>`
      : `<span class="acc-tag bad">${ic('x')} Indisponible (${esc(id.storage || 'unavailable')})</span>`);
  const storageWarn = id.storage === 'file_fallback'
    ? `<div class="acc-who tone-warn">${ic('warn')} La cl&eacute; priv&eacute;e du serveur est stock&eacute;e en fichier local (trousseau syst&egrave;me indisponible ou d&eacute;sactiv&eacute;).</div>`
    : (id.storage && id.storage !== 'keyring'
      ? `<div class="acc-who tone-bad">${ic('warn')} Identit&eacute; cryptographique du serveur non disponible.</div>`
      : '');
  const tlsBadge = tls.bind_refused
    ? `<span class="acc-tag bad">${ic('x')} Bind LAN refus&eacute; (sans TLS)</span>`
    : (tls.active
      ? `<span class="acc-tag ok">${ic('lock')} TLS 1.3 actif</span>`
      : (tls.compiled
        ? `<span class="acc-tag">${ic('shield')} Loopback HTTP (TLS 1.3 compil&eacute;)</span>`
        : `<span class="acc-tag warn">Non compil&eacute; (loopback seul)</span>`));
  const verifyCmd = 'mcp-control auth verify-log';
  box.innerHTML = `
    <div class="acc-card">
      <div class="acc-h">
        <span class="acc-tool">Identit&eacute; du serveur (${esc(id.keyid || 'mcc-server')})</span>
        ${storageBadge}
      </div>
      ${storageWarn}
      <div class="acc-kv"><span class="acc-k">keyid</span><span class="acc-v">${esc(id.keyid || 'mcc-server')}</span></div>
      <div class="acc-kv"><span class="acc-k">empreinte courte</span><span class="acc-v">${esc(id.fingerprint_court || '—')}</span></div>
      <div class="acc-kv"><span class="acc-k">empreinte compl&egrave;te</span><span class="acc-v">${esc(id.fingerprint || '—')}</span></div>
      ${id.fingerprint ? `<div class="acc-acts"><button data-act="copy-text" data-text="${esc(id.fingerprint)}">${ic('copy')} Copier l'empreinte serveur</button></div>` : ''}
    </div>
    <div class="acc-card">
      <div class="acc-h">
        <span class="acc-tool">R&eacute;seau &amp; TLS 1.3</span>
        ${tlsBadge}
      </div>
      <div class="acc-kv"><span class="acc-k">URL d'acc&egrave;s</span><span class="acc-v">${esc(accessState.ui_url || '—')}</span></div>
      <div class="acc-kv"><span class="acc-k">certificat TLS</span><span class="acc-v">${esc(tls.fingerprint || 'aucun (loopback)')}</span></div>
      ${tls.notice ? `<div class="acc-who">${esc(tls.notice)}</div>` : ''}
      ${tls.fingerprint ? `<div class="acc-acts"><button data-act="copy-text" data-text="${esc(tls.fingerprint)}">${ic('copy')} Copier l'empreinte TLS</button></div>` : ''}
    </div>
    <div class="acc-card">
      <div class="acc-h">
        <span class="acc-tool">Sessions locales</span>
        <span class="acc-tag ok">${esc(sess.active ?? 1)} / ${esc(sess.max ?? 8)} sessions actives</span>
      </div>
      <div class="acc-who">Chaque onglet local authentifi&eacute; d&eacute;tient un cookie HttpOnly <code>mcc_session</code> coupl&eacute; &agrave; un secret en m&eacute;moire (<code>X-MCC-Session</code>).</div>
      <div class="acc-acts">
        <button class="danger" data-act="close-other-sessions">${ic('lock')} Fermer les autres sessions</button>
      </div>
    </div>
    <div class="acc-card">
      <div class="acc-h">
        <span class="acc-tool">Journal d'audit cha&icirc;n&eacute; (HMAC-SHA256)</span>
        <span class="acc-tag">${ic('shield')} auth-audit.log</span>
      </div>
      <div class="acc-who">Chaque d&eacute;cision d'authentification et d'autorisation sur <code>/mcp</code> est scell&eacute;e par un code HMAC-SHA256 cha&icirc;n&eacute; &agrave; l'entr&eacute;e pr&eacute;c&eacute;dente. V&eacute;rifiez l'int&eacute;grit&eacute; de la cha&icirc;ne avec :</div>
      <div class="conf-block"><div class="conf-head"><span class="conf-lang">CLI</span><span>V&eacute;rification d'int&eacute;grit&eacute; du journal</span><button type="button" class="copy-btn" data-act="copy-conf">${ic('copy')}<span>Copier</span></button></div><pre>${hlCli(verifyCmd)}</pre></div>
    </div>`;
}
async function closeOtherSessions() {
  const ok = await askConfirm({
    title: 'Fermer les autres sessions',
    msg: 'D\u00e9connecter toutes les autres sessions locales actives ? Cette fen\u00eatre restera connect\u00e9e.',
    okLabel: 'Fermer les autres',
    danger: true,
  });
  if (!ok) return;
  try {
    const r = await fetch('/api/session/close-others', {
      method: 'POST',
      headers: {'Content-Type': 'application/json'},
      body: '{}'
    });
    const j = await r.json().catch(() => null);
    if (r.ok && j && j.ok) {
      const n = j.closed || 0;
      toast(n === 0
        ? 'Aucune autre session active'
        : (n + ' autre' + (n > 1 ? 's' : '') + ' session' + (n > 1 ? 's' : '') + ' ferm\u00e9e' + (n > 1 ? 's' : '')), 'ok');
      await refreshAccess();
      await load();
    } else {
      accessMsg('\u2717 ' + ((j && j.error) || 'impossible de fermer les autres sessions'));
    }
  } catch (e) {
    accessMsg('\u2717 erreur r\u00e9seau lors de la fermeture des sessions');
  }
}
function verdictTone(v) {
  const s = String(v || '').toLowerCase();
  if (s.includes('allow') || s.includes('autoris') || s === 'ok' || s.includes('approv')) return 'ok';
  if (s.includes('expir')) return 'warn';
  return 'bad';
}
function verdictIcon(v) {
  const s = String(v || '').toLowerCase();
  if (s.includes('allow') || s.includes('autoris') || s === 'ok' || s.includes('approv')) return 'check';
  if (s.includes('expir')) return 'warn';
  if (s.includes('revo')) return 'lock';
  return 'x';
}
/* Ticker local 1000 ms pour les comptes à rebours de #accessDlg : met uniquement
   à jour .textContent des éléments [data-ttl-until] sans requête réseau ni innerHTML. */
let _accessZeroSig = '';
function tickAccessTtl() {
  const dlg = document.getElementById('accessDlg');
  if (!dlg || !dlg.open) return;
  const now = Date.now();
  let expiredNow = false;
  dlg.querySelectorAll('[data-ttl-until]').forEach(el => {
    const until = +el.dataset.ttlUntil || 0;
    const rem = Math.max(0, Math.ceil((until - now) / 1000));
    const txt = el.dataset.ttlMode === 'grant'
      ? (rem + ' s restantes')
      : ('expire dans ' + rem + ' s');
    setText(el, txt);
    if (rem === 0 && until > 0 && !el.dataset.ttlExpired) {
      el.dataset.ttlExpired = '1';
      expiredNow = true;
    }
  });
  if (expiredNow && _accessZeroSig !== _sigAccess) {
    _accessZeroSig = _sigAccess;
    refreshAccess();
  }
}

/* ===== Écran « Accès » (lot M3, docs/auth.md §5) ========================
   Cinq volets : confirmations en attente (ce qui va être lancé), appairage
   (demandes + guide), clients appairés (droits, inactivité > 180 j, rotation,
   révocation), identité & sessions, 100 dernières décisions. TOUT texte venu
   d'un client passe par esc() : un libellé hostile ne doit jamais devenir du
   HTML (test « libellé hostile » côté Rust). Les ordres partent par postAction
   (session locale) — jamais un fetch direct vers /api/action. */
let accessState = null;
let accessTab = 'confirmations';
let accessTimer = null;
let clientFilterMode = 'all';
let decisionFilterQuery = '';
const pairDroits = {}; // pair_id -> droits choisis localement (défaut : lecture)

function accessMsg(txt) {
  const el = document.getElementById('accessMsg');
  if (el) el.textContent = txt || '';
}
function accessBadge() {
  const a = (state && state.access) || {};
  const n = (a.pending || 0) + (a.pairs || 0);
  const b = document.getElementById('accessBanner');
  const btn = document.getElementById('accessBannerBtn');
  if (b) {
    setHidden(b, !n);
    if (n && btn) {
      const parts = [];
      if (a.pending) parts.push(a.pending + ' confirmation' + (a.pending > 1 ? 's' : '') + ' avant ex\u00e9cution');
      if (a.pairs) parts.push(a.pairs + ' demande' + (a.pairs > 1 ? 's' : '') + ' d\u2019appairage');
      const html = ic('shield') + '<span>' + parts.join(' et ') + ' en attente &mdash; cliquer pour d\u00e9cider</span>';
      if (btn.innerHTML !== html) btn.innerHTML = html;
    }
  }
  const badge = document.getElementById('tbAccessN');
  if (badge) { setHidden(badge, !n); setText(badge, n); }
  const cp = document.getElementById('accCountPending');
  if (cp) { setHidden(cp, !(a.pending || 0)); setText(cp, a.pending || 0); }
  const cpa = document.getElementById('accCountPairs');
  if (cpa) { setHidden(cpa, !(a.pairs || 0)); setText(cpa, a.pairs || 0); }
}
function openAccessDlg(pending) {
  const d = document.getElementById('accessDlg');
  if (!d) return;
  if (!d.open) { rememberFocus(); d.showModal(); }
  let tab = 'confirmations';
  if (!pending) { try { tab = localStorage.getItem('mcc.acctab') || tab; } catch (e) {} }
  setAccessTab(tab);
  accessMsg('');
  const nav = d.querySelector('.set-nav-btn.sel');
  if (nav) nav.focus();
  refreshAccess(true);
  if (accessTimer) clearInterval(accessTimer);
  accessTimer = setInterval(tickAccessTtl, 1000);
}
function closeAccessDlg() {
  if (accessTimer) { clearInterval(accessTimer); accessTimer = null; }
  const d = document.getElementById('accessDlg');
  if (d && d.open) d.close();
  restoreFocus();
}
function setAccessTab(name) {
  accessTab = name;
  document.querySelectorAll('#accessDlg .set-nav-btn').forEach(b => {
    const sel = b.dataset.atab === name;
    b.classList.toggle('sel', sel);
    b.setAttribute('aria-selected', sel ? 'true' : 'false');
    b.setAttribute('tabindex', sel ? '0' : '-1');
  });
  document.querySelectorAll('#accessDlg .set-pane').forEach(p => p.classList.toggle('sel', p.dataset.atab === name));
  try { localStorage.setItem('mcc.acctab', name); } catch (e) {}
}
async function refreshAccess(forceClear) {
  const j = await postAction({action: 'access_list'}, {quiet: true});
  if (!j.ok) { accessMsg('\u2717 ' + (j.error || 'lecture impossible')); return; }
  accessState = j;
  if (forceClear) {
    accessMsg('');
  } else {
    const el = document.getElementById('accessMsg');
    if (el && el.textContent && el.textContent.includes('lecture')) accessMsg('');
  }
  renderAccess();
}
function renderAccess() {
  if (!accessState) return;
  const sig = JSON.stringify([accessState, clientFilterMode, decisionFilterQuery, pairDroits, localPairRights, localClientState()]);
  if (sig === _sigAccess) return;
  _sigAccess = sig;
  renderAccPending();
  renderAccClients();
  renderAccPairs();
  renderAccIdentity();
  renderAccDecisions();
  accessBadge();
}
/* Effet exact d'un appel : tout est échappé, rien n'est interprété. */
function effectHtml(e) {
  if (!e || typeof e !== 'object') return '';
  const out = [];
  const add = (k, v) => {
    const t = v === undefined || v === null ? '' : String(v);
    if (t) out.push('<div class="acc-kv"><span class="acc-k">' + esc(k) + '</span><span class="acc-v">' + esc(t) + '</span></div>');
  };
  if (e.kind === 'lancement') {
    add('programme', e.program);
    if (Array.isArray(e.args) && e.args.length) add('arguments', e.args.join(' '));
    add('dossier de travail', e.workdir);
    if (Array.isArray(e.env) && e.env.length) add('variables', e.env.join(', ') + ' (valeurs masquées)');
  } else if (e.kind === 'outil') {
    add('serveur', e.target);
    add('outil', e.tool);
    if (e.arguments !== undefined) add('arguments', JSON.stringify(e.arguments));
  } else if (e.kind === 'ssh') {
    add('cible', e.target);
  } else if (e.kind === 'import') {
    (e.servers || []).forEach((s, i) => add('serveur ' + (i + 1),
      [s.label, s.program].filter(Boolean).join(' \u2014 ') +
      (Array.isArray(s.args) && s.args.length ? ' ' + s.args.join(' ') : '')));
  } else {
    add('cible', e.target || e.label);
  }
  if (e.note) add('note', e.note);
  return out.join('');
}
function renderAccPending() {
  const box = document.getElementById('accPending');
  const grantsBox = document.getElementById('accGrants');
  if (!box || !grantsBox) return;
  const nowMs = Date.now();
  const pend = accessState.pending || [];
  const ttl = accessState.request_ttl_secs || 120;
  let html = pend.length ? '' :
    '<div class="empty-sec">aucune confirmation en attente \u2014 un appel d\u2019outil ' +
    '<code>execution</code> appara\u00eetra ici et rien ne sera lanc\u00e9 sans votre accord</div>';
  html += pend.map(p => `<div class="acc-card warn">
    <div class="acc-h">
      <span class="acc-tool">${esc(p.tool)}</span>
      <span class="acc-ttl" data-ttl-until="${esc(nowMs + Number(p.expires_in || 0) * 1000)}" data-ttl-mode="pending" title="une demande non d\u00e9cid\u00e9e expire au bout de ${esc(ttl)} s">expire dans ${esc(p.expires_in)} s</span>
    </div>
    <div class="acc-who">${esc(p.label || p.keyid)} <span class="acc-fp" title="${esc(p.fingerprint)}">${esc(String(p.fingerprint || '').slice(0, 24))}</span> depuis <b>${esc(p.address)}</b></div>
    <div class="acc-what">${esc((p.effect || {}).resume || '')}</div>
    ${effectHtml(p.effect)}
    <div class="acc-acts">
      <button class="primary" data-act="confirm-approve" data-id="${esc(p.id)}" data-mode="once">Accepter une fois</button>
      <button class="primary" data-act="confirm-approve" data-id="${esc(p.id)}" data-mode="window">Accepter ${esc(Math.round((accessState.window_secs || 600) / 60))} minutes</button>
      <button class="danger" data-act="confirm-deny" data-id="${esc(p.id)}">Refuser</button>
    </div>
  </div>`).join('');
  box.innerHTML = html;

  const grants = accessState.grants || [];
  let gh = '<div class="acc-sub">Permis en cours</div>';
  gh += grants.length ? '' : '<div class="empty-sec">aucun permis actif</div>';
  gh += grants.map(g => `<div class="acc-card ok">
    <div class="acc-h">
      <span class="acc-tool">${esc(g.tool)}</span>
      <span class="acc-tag">${esc(g.mode === 'once' ? 'une fois' : 'fen\u00eatre')}</span>
      <span class="acc-ttl" data-ttl-until="${esc(nowMs + Number(g.expires_in || 0) * 1000)}" data-ttl-mode="grant">${esc(g.expires_in)} s restantes</span>
    </div>
    <div class="acc-who">${esc(g.label || g.keyid)}</div>
    <div class="acc-acts"><button class="danger" data-act="grant-revoke" data-id="${esc(g.id)}">R\u00e9voquer</button></div>
  </div>`).join('');
  grantsBox.innerHTML = gh;
}
function setClientFilter(mode) {
  clientFilterMode = mode || 'all';
  renderAccClients();
}
function renderAccClients() {
  const box = document.getElementById('accClients');
  if (!box) return;
  const focused = document.activeElement && box.contains(document.activeElement) ? document.activeElement : null;
  const fSpec = focused && focused.dataset ? {
    act: focused.dataset.act || '',
    mode: focused.dataset.mode || '',
    id: focused.dataset.id || '',
    right: focused.dataset.right || '',
  } : null;
  const allClients = accessState.clients || [];
  const clients = allClients.filter(c => {
    if (clientFilterMode === 'active') return c.status !== 'revoked';
    if (clientFilterMode === 'revoked') return c.status === 'revoked';
    return true;
  });
  let html = '<div class="acc-toolbar" role="group" aria-label="Filtrer les clients">' +
    '<button type="button" class="exp-pill' + (clientFilterMode === 'all' ? ' sel' : '') + '" aria-pressed="' + (clientFilterMode === 'all' ? 'true' : 'false') + '" data-act="client-filter" data-mode="all">Tous (' + esc(allClients.length) + ')</button>' +
    '<button type="button" class="exp-pill' + (clientFilterMode === 'active' ? ' sel' : '') + '" aria-pressed="' + (clientFilterMode === 'active' ? 'true' : 'false') + '" data-act="client-filter" data-mode="active">Actifs (' + esc(allClients.filter(c => c.status !== 'revoked').length) + ')</button>' +
    '<button type="button" class="exp-pill' + (clientFilterMode === 'revoked' ? ' sel' : '') + '" aria-pressed="' + (clientFilterMode === 'revoked' ? 'true' : 'false') + '" data-act="client-filter" data-mode="revoked">R\u00e9voqu\u00e9s (' + esc(allClients.filter(c => c.status === 'revoked').length) + ')</button>' +
    '</div>';
  html = '<div class="acc-intro">Clients IA autoris\u00e9s \u00e0 passer par la passerelle. Leurs droits valent pour <b>tous les serveurs</b> : <b>lecture</b> = voir, <b>pilotage</b> = sonder, arr\u00eater, r\u00e9organiser, <b>ex\u00e9cution</b> = d\u00e9marrer un serveur ou appeler ses outils (toujours avec votre confirmation).</div>' + html;
  html += clients.length ? '' : '<div class="empty-sec">aucun client appair\u00e9 dans cette vue</div>';
  html += clients.map(c => {
    const droits = c.rights || [];
    const boutons = ['lecture', 'pilotage', 'execution'].map(r => {
      const classeOn = droits.includes(r) ? ' on' : '';
      return `<button type="button" class="acc-right${classeOn}" role="switch" aria-checked="${esc(droits.includes(r) ? 'true' : 'false')}" data-act="client-right" data-id="${esc(c.keyid)}" data-right="${esc(r)}"
        title="${esc(droits.includes(r) ? 'Retirer' : 'Accorder')} le droit ${esc(r)}">${esc(r)}</button>`;
    }).join('');
    const revoque = c.status === 'revoked';
    const classeOff = revoque ? ' off' : '';
    const badgeRevoque = (revoque ? '<span class="acc-tag bad">' + esc('révoqué') + '</span>' : '<span class="acc-tag ok">' + esc('actif') + '</span>')
      + (c.stale_180d ? ' <span class="acc-tag warn" title="Aucune utilisation depuis plus de 180 jours">Inactif &gt; 180 j</span>' : '');
    const btnRevoque = revoque ? ''
      : '<span class="acc-acts-sep" aria-hidden="true"></span>'
        + '<button type="button" data-act="client-rotate" data-id="' + esc(c.keyid) + '">Rotation de cl\u00e9</button>'
        + '<button type="button" class="danger" data-act="client-revoke" data-id="' + esc(c.keyid) + '">R\u00e9voquer</button>';
    return `<div class="acc-card${classeOff}">
      <div class="acc-h">
        <span class="acc-tool">${esc(c.label || c.keyid)}</span>
        <span class="acc-tag">${esc(c.keyid)}</span>
        ${badgeRevoque}
      </div>
      <div class="acc-who"><span class="acc-fp" title="${esc(c.fingerprint)}">${esc(c.fingerprint_court || c.fingerprint)}</span>
        \u00b7 appair\u00e9 depuis ${esc(c.paired_from || '?')}
        \u00b7 cr\u00e9\u00e9 le ${esc(c.created_at || '?')}
        \u00b7 derni\u00e8re utilisation : ${esc(c.last_used_at || 'jamais')}</div>
      <div class="acc-acts">${boutons}${btnRevoque}
      </div>
    </div>`;
  }).join('');
  box.innerHTML = html;
  if (fSpec && fSpec.act) {
    const target = [...box.querySelectorAll('button[data-act]')].find(b =>
      b.dataset.act === fSpec.act
      && (b.dataset.mode || '') === fSpec.mode
      && (b.dataset.id || '') === fSpec.id
      && (b.dataset.right || '') === fSpec.right
    );
    if (target) target.focus();
  }
}

function renderAccPairs() {
  const box = document.getElementById('accPairs');
  if (!box) return;
  const nowMs = Date.now();
  const pairs = accessState.pairs || [];
  let html = pairs.length ? '' :
    '<div class="empty-sec">aucune demande d\u2019appairage en attente \u2014 un client qui lance <code>mcp-control auth pair</code> appara\u00eetra ici</div>';
  html += pairs.map(p => {
    if (!pairDroits[p.pair_id]) pairDroits[p.pair_id] = ['lecture'];
    const choisis = pairDroits[p.pair_id];
    const cases = ['lecture', 'pilotage', 'execution'].map(r =>
      `<label class="acc-chk"><input type="checkbox" data-pair="${esc(p.pair_id)}" data-right="${esc(r)}"
        ${esc(choisis.includes(r) ? 'checked' : '')} data-act="pair-right">${esc(r)}</label>`).join('');
    return `<div class="acc-card">
      <div class="acc-h">
        <span class="acc-code" title="le client affiche le m\u00eame code : s\u2019ils diff\u00e8rent, refusez">${esc(p.code)}</span>
        <span class="acc-ttl" data-ttl-until="${esc(nowMs + Number(p.expires_in || 0) * 1000)}" data-ttl-mode="pending">expire dans ${esc(p.expires_in)} s</span>
      </div>
      <div class="acc-who">${esc(p.label || p.keyid)} <span class="acc-fp" title="${esc(p.fingerprint)}">${esc(p.fingerprint_court || '')}</span>
        \u00b7 ${esc(p.keyid)} \u00b7 depuis ${esc(p.paired_from || '?')}</div>
      <div class="acc-acts">${cases}<span class="acc-acts-sep" aria-hidden="true"></span>
        <button type="button" class="primary" data-act="pair-approve" data-id="${esc(p.pair_id)}">Accepter</button>
        <button type="button" class="danger" data-act="pair-reject" data-id="${esc(p.pair_id)}">Refuser</button>
      </div>
    </div>`;
  }).join('');
  html += pairGuideHtml(accessState.ui_url);
  box.innerHTML = '<div class="acc-intro">L\u2019<b>appairage</b> pr\u00e9sente un nouveau client IA (Claude Code, Cursor\u2026) \u00e0 MCP Control. Une fois accept\u00e9, il atteint <b>tous vos serveurs</b> via la passerelle, avec les droits coch\u00e9s.</div>' + html;
}
function setDecisionFilter(el) {
  decisionFilterQuery = (el && el.value ? el.value : '').trim().toLowerCase();
  renderAccDecisionsList();
}
function renderAccDecisions() {
  const box = document.getElementById('accDecisions');
  if (!box) return;
  let listBox = document.getElementById('accDecisionsRows');
  if (!listBox) {
    box.innerHTML = '<div class="acc-toolbar">' +
      '<label for="accDecisionFilter" class="sr-only">Filtrer le journal d\u2019audit</label>' +
      '<input id="accDecisionFilter" placeholder="Filtrer par outil, client, verdict ou motif\u2026" data-act="decision-filter" value="' + esc(decisionFilterQuery) + '">' +
      '</div><div id="accDecisionsRows"></div>';
  }
  renderAccDecisionsList();
}
function renderAccDecisionsList() {
  const rowsBox = document.getElementById('accDecisionsRows');
  if (!rowsBox || !accessState) return;
  const all = accessState.decisions || [];
  const q = decisionFilterQuery;
  const d = q ? all.filter(x => {
    const hay = ((x.verdict || '') + ' ' + (x.tool || '') + ' ' + (x.keyid || '') + ' ' + (x.reason || '')).toLowerCase();
    return hay.includes(q);
  }) : all;
  const heure = ts => {
    try { return new Date(Number(ts) * 1000).toLocaleTimeString(); } catch (e) { return '?'; }
  };
  let html = d.length ? '' : '<div class="empty-sec">aucune d\u00e9cision enregistr\u00e9e pour ce filtre</div>';
  html += d.map(x => `<div class="acc-line">
    <span class="acc-when">${esc(heure(x.ts))}</span>
    <span class="acc-verdict"><span class="acc-tag ${esc(verdictTone(x.verdict))}">${ic(verdictIcon(x.verdict))} ${esc(x.verdict)}</span></span>
    <span class="acc-tool">${esc(x.tool)}</span>
    <span class="acc-who-sm">${esc(x.keyid)}</span>
    <span class="acc-reason">${esc(x.reason === '-' ? '' : (x.reason || ''))}</span>
  </div>`).join('');
  rowsBox.innerHTML = html;
}
async function confirmApprove(id, mode) {
  const j = await postAction({action: 'confirm_approve', request_id: id, mode}, {quiet: true});
  if (!j.ok) { accessMsg('\u2717 ' + (j.error || 'refus')); return; }
  toast(mode === 'once' ? 'confirm\u00e9 : une seule ex\u00e9cution' : 'confirm\u00e9 pour la dur\u00e9e du permis', 'ok');
  await refreshAccess(true);
  await load();
}
async function confirmDeny(id) {
  const j = await postAction({action: 'confirm_deny', request_id: id}, {quiet: true});
  if (!j.ok) { accessMsg('\u2717 ' + (j.error || 'refus')); return; }
  toast('demande refus\u00e9e : rien ne sera ex\u00e9cut\u00e9', 'ok');
  await refreshAccess(true);
  await load();
}
async function grantRevoke(id) {
  const j = await postAction({action: 'grant_revoke', request_id: id}, {quiet: true});
  if (!j.ok) { accessMsg('\u2717 ' + (j.error || 'refus')); return; }
  await refreshAccess(true);
}
async function clientToggleRight(keyid, right) {
  const c = (accessState.clients || []).find(x => x.keyid === keyid);
  if (!c) return;
  const actuels = c.rights || [];
  const droits = actuels.includes(right) ? actuels.filter(r => r !== right) : actuels.concat([right]);
  const j = await postAction({action: 'client_set_scopes', keyid, rights: droits}, {quiet: true});
  if (!j.ok) { accessMsg('\u2717 ' + (j.error || 'refus')); return; }
  await refreshAccess(true);
}
async function clientRotateModal(keyid) {
  const res = await askConfirm({
    title: 'Rotation de cl\u00e9 Ed25519',
    msg: 'Remplacer la cl\u00e9 publique du client ' + keyid + ' en conservant ses droits :',
    inputs: [
      {id: 'new_keyid', label: 'Nouveau keyid (mcc-<nom>-<16hex>)', placeholder: 'mcc-cli-0123456789abcdef'},
      {id: 'public_key', label: 'Nouvelle cl\u00e9 publique Ed25519 (64 hex)', placeholder: '64 caract\u00e8res hexad\u00e9cimaux minuscules'}
    ],
    okLabel: 'Effectuer la rotation',
  });
  if (!res || typeof res !== 'object') return;
  if (!res.new_keyid || !res.public_key) {
    accessMsg('\u2717 nouveau keyid et cl\u00e9 publique requis');
    return;
  }
  const j = await postAction({action: 'client_rotate', keyid, new_keyid: res.new_keyid, public_key: res.public_key}, {quiet: true});
  if (!j.ok) { accessMsg('\u2717 ' + (j.error || 'rotation refus\u00e9e')); return; }
  toast('rotation effectu\u00e9e : ' + (j.keyid || res.new_keyid), 'ok');
  await refreshAccess(true);
}
async function clientRevokeConfirm(keyid) {
  const ok = await askConfirm({
    title: 'R\u00e9voquer ce client',
    msg: 'R\u00e9voquer ' + keyid + ' ? Ses requ\u00eates seront refus\u00e9es d\u00e8s la suivante.',
    okLabel: 'R\u00e9voquer',
    danger: true,
  });
  if (!ok) return;
  const j = await postAction({action: 'client_revoke', keyid}, {quiet: true});
  if (!j.ok) { accessMsg('\u2717 ' + (j.error || 'refus')); return; }
  await refreshAccess(true);
}
function pairRightChange(el) {
  const id = el.dataset.pair;
  const droit = el.dataset.right;
  const liste = pairDroits[id] || [];
  if (el.checked) { if (!liste.includes(droit)) liste.push(droit); } else {
    const i = liste.indexOf(droit);
    if (i >= 0) liste.splice(i, 1);
  }
  pairDroits[id] = liste;
}
async function pairApprove(pairId) {
  const droits = pairDroits[pairId] || ['lecture'];
  const j = await postAction({action: 'pair_approve', pair_id: pairId, rights: droits}, {quiet: true});
  if (!j.ok) { accessMsg('\u2717 ' + (j.error || 'refus')); return; }
  delete pairDroits[pairId];
  toast('client appair\u00e9', 'ok');
  await refreshAccess(true);
  await load();
}
async function pairReject(pairId) {
  const j = await postAction({action: 'pair_reject', pair_id: pairId}, {quiet: true});
  if (!j.ok) { accessMsg('\u2717 ' + (j.error || 'refus')); return; }
  delete pairDroits[pairId];
  await refreshAccess(true);
}
/* Esc ou clic hors contenu ferme l'écran Accès (aucune saisie en cours : rien à jeter). */
(function () {
  const d = document.getElementById('accessDlg');
  if (!d) return;
  d.addEventListener('cancel', (e) => { e.preventDefault(); closeAccessDlg(); });
  d.addEventListener('click', (e) => { if (e.target === d) closeAccessDlg(); });
})();

