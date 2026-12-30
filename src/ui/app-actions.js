/* ===== Envoi d'action — UN SEUL chemin (lot C #1) =====
   postAction(body, opts) : POST /api/action, lit j.ok, affiche j.error en
   toast d'erreur et RENVOIE la réponse (les appelants réagissent à j.added,
   j.found, j.started…). Tout envoi d'action de la page passe par ici —
   contrat testé (plus aucun fetch d'action ailleurs). Les appelants qui
   affichent déjà le refus dans leur propre zone (messages de dialog, volet
   réglages, replis de mise à jour) passent {quiet: true} pour éviter un
   double signal. */
function netDown() {
  // Panne réseau constatée (erreur de transport, pas un refus) : bandeau
  // immédiat au lieu d'attendre le prochain cycle de sondage (lot C #3), et
  // poll passé en réessai rapide. Renvoie une réponse synthétique ok:false
  // pour que les appelants réagissent (repli downloadUpdate…).
  if (!document.getElementById('loginDlg')?.open) {
    pollFails = Math.max(pollFails, 1); // le prochain échec de poll compte comme 2ᵉ
    setDead(true, state === null ? DEAD_BOOT_MSG : DEAD_MSG);
    scheduleNext(POLL_RETRY_MS);
  }
  return {ok: false, error: 'moteur injoignable', netDown: true};
}
async function postAction(body, opts) {
  let r;
  try {
    r = await fetch('/api/action', {method: 'POST',
      headers: {'Content-Type': 'application/json'},
      body: JSON.stringify(body)});
  } catch (e) {
    return netDown(); // erreur réseau : bandeau immédiat (lot C #3)
  }
  let j = null;
  try { j = await r.json(); } catch (e) { /* corps non JSON : couvert plus bas */ }
  if (!j) {
    // pas de corps JSON (ex. 401 pendant le dialog du code d'accès) : le
    // dialog couvre déjà l'écran — pas de double signal.
    if (document.getElementById('loginDlg')?.open) return {ok: false, error: "code d'accès requis"};
    j = {ok: false, error: 'réponse illisible du moteur (HTTP ' + r.status + ')'};
  }
  if (!j.ok && !(opts && opts.quiet)) toast(j.error || 'échec', 'err'); // refus moteur : silence interdit (audit 04 #7)
  return j;
}
async function act(action, id) {
  const j = await postAction({action, id});
  if (!j.ok && j.needs_force && Array.isArray(j.occupants)) {
    const desc = j.occupants.map(o => (o.process || 'processus') + ' (PID ' + o.pid + ')').join(', ');
    const force = await askConfirm({
      title: 'Processus tiers sur le port',
      msg: 'Ce port est tenu par un processus qui n\u2019a pas \u00e9t\u00e9 lanc\u00e9 par MCP Control. Voulez-vous l\u2019arr\u00eater quand m\u00eame ?',
      detail: 'Port occup\u00e9 par : ' + desc,
      okLabel: 'Arr\u00eater quand m\u00eame',
      danger: true,
    });
    if (force) {
      const jf = await postAction({action: 'stop_server_force', id});
      if (jf && jf.ok) toast('Processus tiers arr\u00eat\u00e9', 'ok');
    }
  }
  await load();
}
function copyMcpIdentity(s) {
  const si = (state && state.server_identity) || null;
  const lines = [];
  if (s && s.paired && s.auth_public_key) {
    const kid = s.auth_keyid || 'mcc-server';
    lines.push('# Cl\u00e9 client appair\u00e9e pour ' + (s.label || s.id));
    lines.push('LITEMCP_TRUSTED_KEYS=' + kid + '=' + s.auth_public_key);
    lines.push('MCC_AUTH_KEYID=' + kid);
    lines.push('MCC_AUTH_PUBKEY=' + s.auth_public_key);
    if (s.auth_fingerprint) lines.push('# Empreinte : ' + s.auth_fingerprint);
  } else if (si && si.public_key) {
    const kid = si.keyid || 'mcc-server';
    lines.push('# Identit\u00e9 Ed25519 MCP Control');
    lines.push('LITEMCP_TRUSTED_KEYS=' + kid + '=' + si.public_key);
    lines.push('MCC_AUTH_KEYID=' + kid);
    lines.push('MCC_AUTH_PUBKEY=' + si.public_key);
    if (si.fingerprint) lines.push('# Empreinte : ' + si.fingerprint);
  }
  if (!lines.length) {
    toast('Identit\u00e9 Ed25519 indisponible', 'err');
    return;
  }
  copyText(lines.join('\n'));
}

async function serverPair(id) {
  const j = await postAction({action: 'server_pair', id});
  if (j && j.ok) {
    const kid = j.keyid || 'mcc-server';
    if (j.public_key) {
      copyText('LITEMCP_TRUSTED_KEYS=' + kid + '=' + j.public_key);
      toast('Serveur verrouill\u00e9 (' + kid + ') \u2014 cl\u00e9 LITEMCP_TRUSTED_KEYS copi\u00e9e', 'ok');
    } else {
      toast('Serveur verrouill\u00e9 (' + kid + ')', 'ok');
    }
    await postAction({action: 'refresh', id}, {quiet: true});
  }
  await load();
  if (selectedId === id) {
    const r2 = await fetch('/api/detail?id=' + encodeURIComponent(id));
    if (r2.ok) { detailCache = await r2.json(); renderDetail(); }
  }
}

async function serverUnpair(id) {
  const ok = await askConfirm({
    title: 'D\u00e9verrouiller ce serveur',
    msg: 'Retirer la cl\u00e9 Ed25519 de CE serveur uniquement ? MCP Control ne signera plus ses requ\u00eates vers lui (RFC 9421). Les autres serveurs et les clients autoris\u00e9s dans l\u2019\u00e9cran Acc\u00e8s ne changent pas.',
    okLabel: 'D\u00e9verrouiller',
    danger: true,
  });
  if (!ok) return;
  const j = await postAction({action: 'server_unpair', id});
  if (j && j.ok) {
    toast('Serveur d\u00e9verrouill\u00e9 (auth retir\u00e9e pour ce serveur seulement)', 'ok');
    await postAction({action: 'refresh', id}, {quiet: true});
  }
  await load();
  if (selectedId === id) {
    const r2 = await fetch('/api/detail?id=' + encodeURIComponent(id));
    if (r2.ok) { detailCache = await r2.json(); renderDetail(); }
  }
}

async function serverRepair(id) {
  const ok = await askConfirm({
    title: 'Changer la cl\u00e9 de ce serveur',
    msg: 'G\u00e9n\u00e9rer une nouvelle cl\u00e9 Ed25519 pour CE serveur uniquement ? L\u2019ancienne sera remplac\u00e9e. Les autres serveurs ne sont pas touch\u00e9s.',
    okLabel: 'R\u00e9-appairer',
  });
  if (!ok) return;
  const ju = await postAction({action: 'server_unpair', id});
  if (!ju || !ju.ok) return;
  await serverPair(id);
}

async function toggleServerAuthEnv(id, enabled) {
  const j = await postAction({action: 'server_auth_env', id, enabled: !!enabled});
  if (j && j.ok) {
    toast(
      enabled
        ? 'Variables d\u2019auth MCP Control inject\u00e9es (red\u00e9marrez le serveur pour appliquer)'
        : 'Variables d\u2019auth MCP Control retir\u00e9es',
      'ok'
    );
  }
  await load();
  if (selectedId === id) {
    const r2 = await fetch('/api/detail?id=' + encodeURIComponent(id));
    if (r2.ok) { detailCache = await r2.json(); renderDetail(); }
  }
}

// Autoboot par serveur (⚡) : relance auto au démarrage de MCP Control
// et après un crash. Persisté dans config.json par le moteur.
async function setAuto(id, enabled) {
  await postAction({action: 'set_auto_restart', id, enabled}); // refus toasté par le helper (audit 04 #7)
  if (selectedId === id) { detailCache = null; _detailEtag = null; _lastSelectedSrvSig = ''; }
  await load();
}

// Favori (⭐) : épingle la ligne en haut de sa section (persisté). L'épingle
// s'applique À L'AFFICHAGE — l'ordre posé au glisser-déposer reste en base.
async function setFavorite(id, enabled) {
  await postAction({action: 'set_favorite', id, enabled}); // refus toasté par le helper (audit 04 #7)
  if (selectedId === id) { detailCache = null; _detailEtag = null; _lastSelectedSrvSig = ''; }
  await load();
}

// Masquer de l'affichage (session seulement : la supervision moteur continue,
// mais la ligne ne s'affiche plus ni dans la liste ni dans les compteurs).
// Rien n'est persisté : la réouverture de l'app les fait revenir.
function hideServer(id) {
  hiddenServers.add(id);
  const n = hiddenServers.size;
  if (selectedId === id) { selectedId = null; detailCache = null; _sigDetail = ''; _sigOverview = ''; }
  render();
  toast(n + ' serveur' + (n > 1 ? 's' : '')
    + ' masqu\u00e9' + (n > 1 ? 's' : '')
    + ' \u2014 ' + (n > 1 ? 'ils reviennent' : 'il revient') + ' \u00e0 la r\u00e9ouverture de l\u2019app');
}
function showHiddenServers() {
  hiddenServers.clear();
  renderServers();
}

/* Scan en un clic : la plage vient des réglages (settings), aucune saisie demandée.
   Retour visuel (audit 04 #10) : bouton occupé (désactivé) pendant le scan,
   puis toast — nombre trouvé (champ `found` de la réponse, consommé s'il
   existe ; le lot 3 l'ajoutera), sinon message neutre. */
let scanBusy = false;
async function doScan() {
  if (scanBusy) return;
  scanBusy = true;
  const btns = [...document.querySelectorAll('button[data-act="scan"]')];
  btns.forEach(b => { b.disabled = true; });
  try {
    const j = await postAction({action: 'scan'}, {quiet: true}); // refus toasté plus bas avec son préfixe
    if (!j.ok) toast('scan : ' + (j.error || 'échec'), 'err');
    else if (Number.isFinite(j.found)) {
      toast(j.found + ' serveur' + (j.found > 1 ? 's' : '') + ' MCP trouvé' + (j.found > 1 ? 's' : ''),
        j.found > 0 ? 'ok' : undefined);
    } else toast('scan terminé — le journal détaille le résultat');
  } finally {
    scanBusy = false;
    btns.forEach(b => { b.disabled = false; });
  }
  await load();
}

async function doScanNet() {
  const btn = document.querySelector('[data-act="scan-net"]');
  if (btn) btn.disabled = true;
  try {
    const j = await postAction({action: 'scan_network'});
    if (j && j.ok) {
      toast(
        j.started
          ? 'Scan r\u00e9seau lanc\u00e9 en arri\u00e8re-plan \u2014 suivi dans le journal'
          : 'Scan r\u00e9seau termin\u00e9',
        'ok'
      );
    }
    await load();
  } finally {
    if (btn) btn.disabled = false;
  }
}

async function refreshAll() {
  // UI-C02 : 1 seule action `refresh_all` côté moteur au lieu d'une rafale N+1
  // qui dépassait `MAX_CONNS_PER_IP = 16` dès 16 serveurs actifs.
  const btn = document.querySelector('[data-act="refresh-all"]');
  if (btn) { btn.disabled = true; btn.setAttribute('aria-busy', 'true'); }
  try {
    const j = await postAction({action: 'refresh_all'}, {quiet: true});
    if (!j || !j.ok) toast('rafra\u00eechissement global : ' + ((j && j.error) || '\u00e9chec'), 'err');
    await load();
  } finally {
    if (btn) { btn.disabled = false; btn.removeAttribute('aria-busy'); }
  }
}

async function doPeers() {
  await postAction({action: 'discover_peers'});
  await load();
}

async function importPeer(ip) {
  await postAction({action: 'import_peer', ip});
  await load();
  if (activeView === 'swarm' && typeof swarmRefresh === 'function') {
    await swarmRefresh(false);
  }
}

/* ===== Machines distantes (SSH) ===== */
function openMachineDlg(editIp) {
  const d = document.getElementById('machineDlg');
  if (!d) return;
  if (!d.open) { rememberFocus(); d.showModal(); }
  const picker = document.getElementById('sshConfigPicker');
  if (picker) { picker.hidden = true; picker.innerHTML = ''; }
  const msg = document.getElementById('machineMsg');
  if (msg) msg.textContent = '';
  renderMachines();
  if (editIp && typeof editIp === 'string') {
    sshEdit(editIp);
  } else {
    sshEditCancel();
    const inp = document.getElementById('mIp');
    if (inp) inp.focus();
  }
}

