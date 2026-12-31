/* ===== Réglages du client (dialog ⚙ à volets) ===== */
/* Dirty state : tout input/change dans le dialog le marque ; fermer (Esc,
   ×, Annuler) avec des saisies pendantes demande confirmation au lieu de les
   jeter en silence. Le thème, lui, s'applique et se sauve au clic. */
let settingsDirty = false;
/* Instantané des valeurs notifications à l'ouverture du dialog : un
   Enregistrer ne POSTe set_notify que si la section a réellement bougé. */
let notifyOriginal = '';
function setDirty(v) {
  settingsDirty = v;
  const b = document.getElementById('settingsDirty');
  if (b) b.hidden = !v;
}
async function closeSettings() {
  if (settingsDirty) {
    const ok = await askConfirm({
      title: 'Modifications non enregistr\u00e9es',
      msg: 'Modifications non enregistr\u00e9es \u2014 fermer quand m\u00eame ?',
      okLabel: 'Abandonner',
      danger: true,
    });
    if (!ok) return;
  }
  setDirty(false);
  document.getElementById('settingsDlg').close();
  restoreFocus();
}
function setPane(name) {
  document.querySelectorAll('#settingsDlg .set-nav-btn').forEach(b => {
    const sel = b.dataset.pane === name;
    b.classList.toggle('sel', sel);
    b.setAttribute('aria-selected', sel ? 'true' : 'false');
    b.setAttribute('tabindex', sel ? '0' : '-1');
  });
  document.querySelectorAll('#settingsDlg .set-pane').forEach(p => p.classList.toggle('sel', p.dataset.pane === name));
  try { localStorage.setItem('mcc.setpane', name); } catch (e) {}
}
/* Labels humains des clés renvoyées par set_settings : le message parle
   utilisateur (« plage de scan »), pas clés internes (« scan »). */
const SETTINGS_LABELS = {
  refresh: 'intervalle de sondage',
  scan: 'plage de scan',
  ui_bind: '\u00e9coute',
  network: 'r\u00e9seau',
  network_ports: 'ports UI des pairs',
  discovery_ports_only: 'liste blanche de d\u00e9couverte',
  discovery_ports_excluded: 'ports exclus de la d\u00e9couverte',
};
const FIELD_ERR_META = {
  refresh:   {pane: 'general',       inputs: ['sRefresh']},
  scan:      {pane: 'decouverte',    inputs: ['sScanFrom', 'sScanTo']},
  ports:     {pane: 'decouverte',    inputs: ['sNetPorts']},
  disc_only: {pane: 'decouverte',    inputs: ['sDiscOnly']},
  disc_excl: {pane: 'decouverte',    inputs: ['sDiscExcl']},
  webhook:   {pane: 'notifications', inputs: ['sWebhookUrl']},
  states:    {pane: 'notifications', inputs: ['sStDown', 'sStPortOnly']},
  min:       {pane: 'notifications', inputs: ['sNotifMin']},
};
function setFieldErr(id, msg) {
  const el = document.getElementById('err_' + id);
  if (el) {
    if (msg) { el.textContent = msg; el.hidden = false; }
    else { el.textContent = ''; el.hidden = true; }
  }
  const meta = FIELD_ERR_META[id];
  if (meta) {
    meta.inputs.forEach(inpId => {
      const inp = document.getElementById(inpId);
      if (!inp) return;
      if (msg) inp.setAttribute('aria-invalid', 'true');
      else inp.removeAttribute('aria-invalid');
    });
  }
}
function clearFieldErrs() {
  ['refresh', 'scan', 'ports', 'disc_only', 'disc_excl', 'webhook', 'states', 'min'].forEach(id => setFieldErr(id, ''));
}
function showMsg(rowId, msgId, text) {
  const row = document.getElementById(rowId);
  const el = document.getElementById(msgId);
  if (row) row.hidden = false;
  if (el) el.textContent = text;
}

function openSettingsDlg() {
  const s = state.settings || {};
  const n = s.notify || {};
  document.getElementById('sRefresh').value = s.refresh_secs || 15;
  document.getElementById('sScanFrom').value = s.scan_from || 3000;
  document.getElementById('sScanTo').value = s.scan_to || 3200;
  document.getElementById('sNetEnabled').checked = !!s.network_enabled;
  document.getElementById('sNetPorts').value = (s.network_ports || []).join(', ');
  const discOnlyEl = document.getElementById('sDiscOnly');
  if (discOnlyEl) discOnlyEl.value = (s.discovery_ports_only || []).join(', ');
  const discExclEl = document.getElementById('sDiscExcl');
  if (discExclEl) discExclEl.value = (s.discovery_ports_excluded || []).join(', ');
  const bindSel = document.getElementById('sUiBind');
  const bindVal = s.ui_bind || '127.0.0.1';
  if (bindSel && ![...bindSel.options].some(o => o.value === bindVal)) {
    const opt = document.createElement('option');
    opt.value = bindVal;
    opt.textContent = bindVal + ' (personnalis\u00e9)';
    bindSel.appendChild(opt);
  }
  if (bindSel) bindSel.value = bindVal;
  document.getElementById('sUiPort').value = s.ui_port || 5090;
  // Notifications (moteur : action set_notify, section notify de config.json).
  // Lot 5 : les en-têtes ne sortent plus de l'API (headers_set) — le champ vide
  // signifie « inchangés » : le moteur ne reçoit la clé `headers` que si
  // l'utilisateur en saisit de nouvelles ; https:// est refusé par le moteur
  // (aucune pile TLS).
  document.getElementById('sNotifDesktop').checked = !!n.desktop;
  const urlField = document.getElementById('sWebhookUrl');
  urlField.value = n.webhook_url || '';
  urlField.placeholder = 'http://hooks.exemple.com/services/\u2026 (https non pris en charge)';
  document.getElementById('sWebhookMethod').value = n.method === 'PUT' ? 'PUT' : 'POST';
  const hdrField = document.getElementById('sWebhookHeaders');
  hdrField.value = '';
  hdrField.placeholder = n.headers_set
    ? 'En-t\u00eates d\u00e9j\u00e0 configur\u00e9s (masqu\u00e9s) \u2014 laisser vide = inchang\u00e9s'
    : 'Authorization: Bearer \u2026 (une paire \u00ab Cl\u00e9: valeur \u00bb par ligne)';
  const states = n.states || ['DOWN', 'PORT-ONLY'];
  const hasState = v => states.some(x => String(x).toUpperCase() === v);
  document.getElementById('sStDown').checked = hasState('DOWN');
  document.getElementById('sStPortOnly').checked = hasState('PORT-ONLY');
  document.getElementById('sNotifMin').value = (n.min_interval_secs ?? 300);
  notifyOriginal = JSON.stringify(notifyFormValues());
  // sVersion/sLatest sont des <span> (affichage), pas des champs éditables
  document.getElementById('sVersion').textContent = 'v' + MCC_VERSION;
  document.getElementById('sLatest').textContent = state.latest_version ? 'v' + state.latest_version : '\u2014';
  const upd = document.getElementById('updMsg');
  upd.textContent = state.update_available ? 'v' + state.latest_version + ' disponible' : 'Aucune mise \u00e0 jour connue (auto-v\u00e9rification au boot puis chaque heure).';
  upd.classList.remove('tone-warn', 'tone-ok');
  if (state.update_available) upd.classList.add('tone-warn');
  _updateAvailableKnown = !!state.update_available;
  const updBtn = document.getElementById('btnUpdInstall');
  const updActive = !!(_updatingNow || (state.update_status && state.update_status.active));
  if (updBtn && !updActive) {
    updBtn.disabled = !_updateAvailableKnown;
    updBtn.title = _updateAvailableKnown
      ? 'T\u00e9l\u00e9charge, v\u00e9rifie (SHA-256), installe et relance automatiquement la nouvelle version'
      : 'Aucune mise \u00e0 jour disponible pour le moment (v\u00e9rifie d\u2019abord ci-contre)';
  }
  if (state.update_status && state.update_status.phase && state.update_status.phase !== 'idle') {
    renderUpdateProgress(state.update_status);
  } else {
    setHidden(document.getElementById('updProgRow'), true);
  }
  refreshStoreUpdSummary();
  refreshHarnessesUpdSummary();
  const row = document.getElementById('resetMsgRow');
  if (row) row.hidden = true;
  document.getElementById('resetMsg').textContent = '';
  ['notifyMsgRow', 'runtimeMsgRow'].forEach(id => { const el = document.getElementById(id); if (el) el.hidden = true; });
  ['notifyMsg', 'runtimeMsg'].forEach(id => { const el = document.getElementById(id); if (el) el.textContent = ''; });
  document.getElementById('settingsMsg').textContent = (s.tls && s.tls.notice) ? s.tls.notice : '';
  clearFieldErrs();
  setDirty(false);
  // dernier volet consulté (préférence locale)
  let pane = 'general';
  try {
    const p = localStorage.getItem('mcc.setpane');
    const escP = p && (typeof CSS !== 'undefined' && CSS.escape ? CSS.escape(p) : p.replace(/[^a-z0-9_-]/gi, ''));
    if (escP && document.querySelector('#settingsDlg .set-pane[data-pane="' + escP + '"]')) pane = p;
  } catch (e) {}
  setPane(pane);
  const foot = document.getElementById('settingsFootNote');
  if (foot) foot.textContent = 'Les r\u00e9glages sont enregistr\u00e9s dans config.json.';
  applyTheme(document.documentElement.dataset.theme === 'light' ? 'light' : 'dark');
  applyTextStyle(document.documentElement.dataset.textColor || 'default', document.documentElement.dataset.textBright || '100');
  const d = document.getElementById('settingsDlg');
  if (d && !d.open) { rememberFocus(); d.showModal(); }
  const nav = document.querySelector('#settingsDlg .set-nav-btn.sel');
  if (nav) nav.focus();
}
async function checkUpdateNow() {
  const msg = document.getElementById('updMsg');
  const btn = document.querySelector('#settingsDlg [data-act="check-update"]');
  const updBtn = document.getElementById('btnUpdInstall');
  if (btn) { btn.disabled = true; btn.setAttribute('aria-busy', 'true'); }
  msg.classList.remove('tone-warn', 'tone-ok');
  msg.textContent = 'V\u00e9rification de la release GitHub\u2026';
  try {
    const j = await postAction({action: 'check_update'}, {quiet: true});
    const shaRow = document.getElementById('sSha256Row');
    const shaAsset = document.getElementById('sSha256Asset');
    const shaVal = document.getElementById('sSha256Val');
    const shaCopy = document.getElementById('sSha256Copy');
    const shaNote = document.getElementById('sSha256Note');
    if (shaRow) {
      if (j.sha256 && typeof j.sha256 === 'object') {
        shaRow.hidden = false;
        if (shaAsset) shaAsset.textContent = j.sha256.asset || 'binaire';
        if (j.sha256.sha256) {
          if (shaVal) shaVal.textContent = j.sha256.sha256;
          if (shaCopy) shaCopy.hidden = false;
          if (shaNote) shaNote.textContent = 'Empreinte SHA-256 publi\u00e9e dans SHA256SUMS.txt de la release GitHub.';
        } else {
          if (shaVal) shaVal.textContent = j.sha256.note || 'non publi\u00e9e';
          if (shaCopy) shaCopy.hidden = true;
          if (shaNote) shaNote.textContent = j.sha256.note || 'Empreinte non disponible pour cet actif.';
        }
      } else {
        shaRow.hidden = true;
      }
    }
    if (j.ok && j.checked && j.update_available) {
      _updateAvailableKnown = true;
      document.getElementById('sLatest').textContent = 'v' + j.latest;
      msg.textContent = 'v' + j.latest + ' disponible (install\u00e9e : v' + j.current + ') \u2014 clique \u00ab Mettre \u00e0 jour & relancer \u00bb';
      msg.classList.add('tone-warn');
    } else if (j.ok && j.checked) {
      _updateAvailableKnown = false;
      document.getElementById('sLatest').textContent = j.latest ? 'v' + j.latest : '\u2014';
      msg.textContent = '\u2713 \u00e0 jour \u2014 v\u00e9rifi\u00e9 \u00e0 l\u2019instant : v' + j.current + ' est la derni\u00e8re release';
      msg.classList.add('tone-ok');
    } else {
      msg.textContent = j.latest
        ? '\u2717 v\u00e9rification impossible (r\u00e9seau ?) \u2014 derni\u00e8re info connue : v' + j.latest + ' disponible'
        : '\u2717 v\u00e9rification impossible (r\u00e9seau ?) \u2014 nouvel essai auto au boot puis chaque heure';
    }
    if (updBtn && !_updatingNow) {
      updBtn.disabled = !_updateAvailableKnown;
      updBtn.title = _updateAvailableKnown
        ? 'T\u00e9l\u00e9charge, v\u00e9rifie (SHA-256), installe et relance automatiquement la nouvelle version'
        : 'Aucune mise \u00e0 jour disponible pour le moment (v\u00e9rifie d\u2019abord ci-contre)';
    }
  } finally {
    if (btn) { btn.disabled = false; btn.removeAttribute('aria-busy'); }
  }
}
function copySha256() {
  const el = document.getElementById('sSha256Val');
  if (el && el.textContent && el.textContent !== '\u2013') copyText(el.textContent);
}
async function openReleasePage() {
  // window.open est neutralisé dans la webview Tauri (desktop) : le clic mort
  // « rien ne se passe ». On passe par le moteur, qui lance le navigateur par
  // défaut de la machine (action open_release_page, URL fixe sans argument).
  // Repli : si le moteur ne peut pas (headless sans navigateur), on tente
  // window.open — utile quand l'UI tourne dans un vrai navigateur.
  const j = await postAction({action: 'open_release_page'}, {quiet: true});
  if (j.ok) return;
  // moteur injoignable ou refus : repli window.open (navigateur classique)
  window.open('https://github.com/DeamonDev888/mcp-control/releases/latest', '_blank', 'noopener,noreferrer');
}
/* OS du navigateur — la machine où atterrit le téléchargement quand l'UI est
   servie par un moteur distant (VPS). Le moteur valide et retombe sur le sien. */
function browserOs() {
  const ua = navigator.userAgent || '';
  if (ua.includes('Windows')) return 'windows';
  if (ua.includes('Mac OS') || ua.includes('Macintosh')) return 'macos';
  if (ua.includes('Linux') && !ua.includes('Android')) return 'linux';
  return null;
}
let lastUpdateUrl = null;
let _updatingNow = false;
let _updateAvailableKnown = false;
let _updateRestarting = false;
let _updateRestartSawDown = false;
let _updateTargetVer = '';
let _updateDismissedAt = 0;
let _lastUpdateErrorAt = 0;
let _lastUpdateRestartToast = false;

function fmtBytes(n) {
  const b = Number(n);
  if (!Number.isFinite(b) || b < 0) return '0 o';
  if (b < 1024) return Math.round(b) + ' o';
  if (b < 1024 * 1024) return (b / 1024).toFixed(1) + ' Ko';
  return (b / (1024 * 1024)).toFixed(1) + ' Mo';
}

function updatePhaseLabel(u) {
  if (!u) return '';
  if (u.message) return String(u.message);
  const ver = u.version ? (' v' + u.version) : '';
  switch (u.phase) {
    case 'checking': return 'V\u00e9rification de la derni\u00e8re release GitHub\u2026';
    case 'verifying_manifest': return 'V\u00e9rification de SHA256SUMS.txt' + ver + '\u2026';
    case 'downloading': return 'T\u00e9l\u00e9chargement' + ver + '\u2026';
    case 'verifying_sha256': return 'V\u00e9rification de l\u2019empreinte SHA-256\u2026';
    case 'installing': return 'Installation' + ver + '\u2026';
    case 'restarting': return 'Red\u00e9marrage vers la nouvelle version\u2026';
    case 'done': return 'Mise \u00e0 jour install\u00e9e.';
    case 'error': return '\u00c9chec : ' + (u.error || 'erreur inconnue');
    default: return '';
  }
}

function updateProgressMeta(u) {
  if (!u) return '';
  if (u.phase === 'downloading') {
    const dl = fmtBytes(u.bytes_downloaded || 0);
    const tot = (typeof u.bytes_total === 'number' && u.bytes_total > 0)
      ? (' / ' + fmtBytes(u.bytes_total)) : '';
    const pct = (typeof u.percent === 'number') ? (' \u00b7 ' + u.percent + ' %') : '';
    return dl + tot + pct;
  }
  if (u.phase === 'verifying_sha256' || u.phase === 'installing' || u.phase === 'restarting' || u.phase === 'done') {
    return u.version ? ('v' + u.version) : '';
  }
  return '';
}

function setProgressBar(bar, u) {
  if (!bar || !u) return;
  const st = String(u.phase || 'idle');
  bar.classList.toggle('upd-ok', st === 'restarting' || st === 'done');
  bar.classList.toggle('upd-err', st === 'error');
  if (st === 'downloading' && typeof u.percent === 'number') {
    bar.max = 100;
    bar.value = Math.max(0, Math.min(100, u.percent));
  } else if (st === 'restarting' || st === 'done') {
    bar.max = 100;
    bar.value = 100;
  } else if (st === 'error') {
    bar.max = 100;
    bar.value = 0;
  } else {
    bar.removeAttribute('value');
  }
}

function dismissUpdateBanner() {
  const u = state && state.update_status;
  if (u && u.active) return;
  _updateDismissedAt = (u && u.updated_at) ? u.updated_at : Date.now();
  setHidden(document.getElementById('updateBanner'), true);
}

async function fetchManualUpdateUrl() {
  const manual = {action: 'download_update'};
  const os = browserOs();
  if (os) manual.os = os;
  const dl = await postAction(manual, {quiet: true});
  if (dl && dl.url && /^https:\/\//i.test(dl.url)) lastUpdateUrl = dl.url;
}

/* Voile « interface figée » pendant l'installation : l'ancienne version s'arrête puis
   l'installateur prend le relais (sa fenêtre de progression passive), sans clic possible
   entre-temps. Retiré sur erreur ; le rechargement de la nouvelle version l'efface. */
function renderUpdateFreeze(u) {
  let el = document.getElementById('updFreeze');
  if (!u) {
    if (el) { el.remove(); document.body.classList.remove('upd-frozen'); }
    return;
  }
  if (!el) {
    el = document.createElement('div');
    el.id = 'updFreeze';
    el.className = 'upd-freeze';
    el.setAttribute('role', 'alertdialog');
    el.setAttribute('aria-modal', 'true');
    el.setAttribute('aria-labelledby', 'updFreezeTitle');
    el.setAttribute('aria-describedby', 'updFreezeMsg');
    el.tabIndex = -1;
    el.innerHTML = '<div class="upd-freeze-card"><span class="upd-freeze-spin" aria-hidden="true"></span>'
      + '<div class="upd-freeze-title" id="updFreezeTitle"></div>'
      + '<div class="upd-freeze-msg" id="updFreezeMsg"></div></div>';
    document.body.appendChild(el);
    document.body.classList.add('upd-frozen');
    if (document.activeElement && document.activeElement.blur) document.activeElement.blur();
    try { el.focus({preventScroll: true}); } catch (e) {}
  }
  const ver = u.version || _updateTargetVer || '';
  setText(document.getElementById('updFreezeTitle'), 'Mise \u00e0 jour' + (ver ? ' vers v' + ver : '') + ' en cours');
  setText(document.getElementById('updFreezeMsg'), u.phase === 'restarting'
    ? 'L\u2019application va se fermer, s\u2019installer puis se relancer d\u2019elle-m\u00eame. Ne fermez rien.'
    : 'Installation de la nouvelle version\u2026 L\u2019application se relancera d\u2019elle-m\u00eame.');
}

function renderUpdateProgress(u) {
  const banner = document.getElementById('updateBanner');
  const bTxt = document.getElementById('updBannerTxt');
  const bMeta = document.getElementById('updBannerMeta');
  const bClose = document.getElementById('updBannerClose');
  const bProg = document.getElementById('updBannerProg');
  const row = document.getElementById('updProgRow');
  const sPhase = document.getElementById('updProgPhase');
  const sMeta = document.getElementById('updProgMeta');
  const sBar = document.getElementById('updProgBar');
  const msg = document.getElementById('updMsg');
  const btn = document.getElementById('btnUpdInstall');

  if (_updateRestarting && (!u || u.phase === 'idle')) {
    u = {
      active: true,
      phase: 'restarting',
      version: _updateTargetVer || null,
      bytes_downloaded: 0,
      bytes_total: null,
      percent: 100,
      message: 'Red\u00e9marrage vers la nouvelle version\u2026',
      error: null,
    };
  }

  if (!u || !u.phase || u.phase === 'idle') {
    _updatingNow = false;
    renderUpdateFreeze(null);
    setHidden(banner, true);
    setHidden(row, true);
    if (btn) btn.disabled = !_updateAvailableKnown;
    return;
  }

  const phase = String(u.phase);
  const active = !!u.active;
  const isOk = phase === 'restarting' || phase === 'done';
  const isErr = phase === 'error';
  renderUpdateFreeze((phase === 'installing' || phase === 'restarting') ? u : null);
  _updatingNow = active;
  if (u.version) _updateTargetVer = String(u.version);
  if (active) _updateDismissedAt = 0;

  if (phase === 'restarting') {
    _updateRestarting = true;
    if (!_lastUpdateRestartToast) {
      _lastUpdateRestartToast = true;
      toast('Mise \u00e0 jour v' + (u.version || _updateTargetVer || '') + ' v\u00e9rifi\u00e9e \u2014 red\u00e9marrage en cours\u2026', 'ok');
    }
  } else if (isErr) {
    _updatingNow = false;
    _updateRestarting = false;
    _updateRestartSawDown = false;
    _lastUpdateRestartToast = false;
    const errKey = u.updated_at || u.error || 'err';
    if (errKey !== _lastUpdateErrorAt) {
      _lastUpdateErrorAt = errKey;
      toast(u.error || '\u00e9chec de la mise \u00e0 jour', 'err');
      if (u.error && !String(u.error).includes('d\u00e9j\u00e0 \u00e0 jour') && !String(u.error).includes('SHA-256')) {
        fetchManualUpdateUrl();
      }
    }
  }

  const label = updatePhaseLabel(u);
  const meta = updateProgressMeta(u);
  const dismissed = !active && _updateDismissedAt && u.updated_at && _updateDismissedAt === u.updated_at;

  if (banner) {
    setHidden(banner, !!dismissed);
    banner.classList.toggle('upd-active', active);
    banner.classList.toggle('upd-ok', isOk);
    banner.classList.toggle('upd-err', isErr);
  }
  setText(bTxt, label);
  setText(bMeta, meta);
  setHidden(bClose, active);
  setProgressBar(bProg, u);

  setHidden(row, false);
  setText(sPhase, label);
  setText(sMeta, meta);
  setProgressBar(sBar, u);

  if (msg) {
    msg.classList.remove('tone-warn', 'tone-ok');
    if (isOk) msg.classList.add('tone-ok');
    else if (isErr) msg.classList.add('tone-warn');
    setText(msg, isErr ? ('\u2717 ' + (u.error || '\u00e9chec de la mise \u00e0 jour automatique')) : label);
  }
  if (btn) btn.disabled = !!(active || !_updateAvailableKnown);
}

/* Mettre à jour & relancer : téléchargement HTTPS + vérification SHA-256 +
   installation silencieuse (NSIS /S) ou remplacement binaire + redémarrage
   automatique de la nouvelle version avec suivi temps réel via /api/state. */
async function downloadUpdate() {
  if (_updatingNow || (state && state.update_status && state.update_status.active)) {
    openSettingsDlg();
    setPane('updates');
    return;
  }
  const ver = (state && state.latest_version) ? ('v' + state.latest_version) : 'la derni\u00e8re version';
  const ok = await askConfirm({
    title: 'Mettre \u00e0 jour et relancer',
    msg: 'T\u00e9l\u00e9charger ' + ver + ', v\u00e9rifier son empreinte SHA-256, installer automatiquement et relancer MCP Control ?',
    okLabel: 'Installer et relancer',
    cancelLabel: 'Annuler',
  });
  if (!ok) return;
  _updatingNow = true;
  _updateDismissedAt = 0;
  _updateRestartSawDown = false;
  _updateSessionClosed = false;
  _lastUpdateRestartToast = false;
  _updateTargetVer = (state && state.latest_version) ? String(state.latest_version) : '';
  renderUpdateProgress({
    active: true,
    phase: 'checking',
    version: _updateTargetVer || null,
    asset: null,
    bytes_downloaded: 0,
    bytes_total: null,
    percent: null,
    message: 'D\u00e9marrage de la mise \u00e0 jour ' + ver + '\u2026',
    error: null,
  });
  toast('Mise \u00e0 jour ' + ver + ' lanc\u00e9e\u2026', 'ok');
  const j = await postAction({action: 'install_update'}, {quiet: true});
  if (j.ok && (j.started || j.already_running)) {
    if (j.update_status) renderUpdateProgress(j.update_status);
    scheduleNext(POLL_UPDATE_MS);
    return;
  }
  _updatingNow = false;
  if (j.netDown) {
    setHidden(document.getElementById('updateBanner'), true);
    setHidden(document.getElementById('updProgRow'), true);
    if (lastUpdateUrl && /^https:\/\//i.test(lastUpdateUrl)) window.open(lastUpdateUrl, '_blank', 'noopener,noreferrer');
    else toast('moteur injoignable \u2014 r\u00e9essaie plus tard', 'err');
    return;
  }
  if (j.update_status) {
    renderUpdateProgress(j.update_status);
  } else {
    renderUpdateProgress({
      active: false,
      phase: 'error',
      version: _updateTargetVer || null,
      bytes_downloaded: 0,
      bytes_total: null,
      percent: 0,
      message: j.error || '\u00e9chec de la mise \u00e0 jour automatique',
      error: j.error || '\u00e9chec de la mise \u00e0 jour automatique',
      updated_at: Date.now(),
    });
  }
}
async function resetState(what) {
  const sel = document.getElementById('sResetWhat');
  const label = sel.options[sel.selectedIndex].text;
  const ok = await askConfirm({
    title: 'R\u00e9initialiser les donn\u00e9es',
    msg: 'R\u00e9initialiser \u00ab ' + label + ' \u00bb ? Action irr\u00e9versible.',
    okLabel: 'R\u00e9initialiser',
    danger: true,
  });
  if (!ok) return;
  const msg = document.getElementById('resetMsg');
  const row = document.getElementById('resetMsgRow');
  if (row) row.hidden = false;
  msg.textContent = 'R\u00e9initialisation\u2026';
  const j = await postAction({action: 'reset_state', what}, {quiet: true});
  if (!j.ok) msg.textContent = '✗ ' + (j.error || 'échec');
  else {
    const det = (j.reinjected ? ' · ' + j.reinjected + ' seed' + plS(j.reinjected) + ' réinjecté' + plS(j.reinjected) : '') + (j.removed ? ' · ' + j.removed + ' serveur' + plS(j.removed) + ' retiré' + plS(j.removed) : '');
    msg.textContent = '✓ Réinitialisé (' + (j.cleared || []).join(', ') + ')' + det;
    await load();
  }
}
/* Valeurs du formulaire notifications, telles quelles (sans le champ action) :
   sérialisées pour détecter si la section a réellement changé (évite un
   « configuration enregistrée » dans le journal à chaque Enregistrer). */
function notifyFormValues() {
  return {
    desktop: document.getElementById('sNotifDesktop').checked,
    webhook_url: document.getElementById('sWebhookUrl').value.trim(),
    method: document.getElementById('sWebhookMethod').value,
    // Lot 5 : champ vide = en-têtes inchangés — la clé n'est PAS envoyée et
    // le moteur conserve ceux déjà configurés (masqués côté API).
    headers: document.getElementById('sWebhookHeaders').value.trim() === ''
      ? undefined
      : document.getElementById('sWebhookHeaders').value,
    states: [
      ...(document.getElementById('sStDown').checked ? ['DOWN'] : []),
      ...(document.getElementById('sStPortOnly').checked ? ['PORT-ONLY'] : []),
    ],
    min_interval_secs: +document.getElementById('sNotifMin').value || 0,
  };
}
/* Lecture + validation de TOUS les champs du dialog : chaque erreur est
   affichée sous sa ligne (set-err), jamais une seule ligne globalisée.
   Renvoie null si invalide, sinon le corps d'action set_settings et, si la
   section Notifications a changé, le corps d'action set_notify. */
function collectSettingsForm() {
  let firstBad = '';
  const markErr = (id, msg) => {
    setFieldErr(id, msg);
    if (msg && !firstBad) firstBad = id;
  };
  const intOrNull = id => { const raw = document.getElementById(id).value.trim(); return raw === '' ? null : +raw; };
  // Intervalle de sondage : entier 5..3600
  const refresh = intOrNull('sRefresh');
  if (refresh === null || !Number.isInteger(refresh) || refresh < 5 || refresh > 3600) {
    markErr('refresh', 'entier entre 5 et 3600 secondes');
  } else markErr('refresh', '');
  // Plage de scan : entiers 1..65535, bornes échangées si inversées
  let sf = intOrNull('sScanFrom'), st = intOrNull('sScanTo');
  let swapped = false;
  if (sf === null || st === null || !Number.isInteger(sf) || !Number.isInteger(st)
      || sf < 1 || sf > 65535 || st < 1 || st > 65535) {
    markErr('scan', 'ports entiers entre 1 et 65535');
    sf = null; st = null;
  } else {
    if (sf > st) { const t = sf; sf = st; st = t; swapped = true; }
    markErr('scan', '');
  }
  // Ports UI des pairs : liste d'entiers 1..65535
  const rawPorts = document.getElementById('sNetPorts').value.trim();
  const tokens = rawPorts ? rawPorts.split(/[\s,]+/).filter(Boolean) : [];
  const bad = tokens.filter(t => !/^\d+$/.test(t) || +t < 1 || +t > 65535);
  if (bad.length) markErr('ports', 'ports invalides : ' + bad.slice(0, 3).join(', '));
  else markErr('ports', '');
  const netPorts = tokens.filter(t => /^\d+$/.test(t)).map(Number).filter(p => p >= 1 && p <= 65535);
  // Découverte locale : liste blanche (discovery_ports_only) et exclusions (discovery_ports_excluded)
  const parseDiscField = (inputId, errId) => {
    const el = document.getElementById(inputId);
    const raw = el ? el.value.trim() : '';
    const toks = raw ? raw.split(/[\s,]+/).filter(Boolean) : [];
    const badToks = toks.filter(t => !/^\d+$/.test(t) || +t < 1 || +t > 65535);
    if (badToks.length) { markErr(errId, 'ports invalides : ' + badToks.slice(0, 3).join(', ')); return []; }
    markErr(errId, '');
    return [...new Set(toks.map(Number).filter(p => p >= 1 && p <= 65535))];
  };
  const discOnly = parseDiscField('sDiscOnly', 'disc_only');
  const discExcl = parseDiscField('sDiscExcl', 'disc_excl');
  // Webhook : vide autorisé (canal off), sinon URL http:// uniquement —
  // https:// est refusé par le moteur à l'enregistrement (aucune pile TLS :
  // l'envoi partait en HTTP brut sur le port 443, audit 05 #4).
  const url = document.getElementById('sWebhookUrl').value.trim();
  if (url && !/^http:\/\//i.test(url)) markErr('webhook', 'URL http:// attendue (https non pris en charge : aucune pile TLS)');
  else markErr('webhook', '');
  // États notifiés : au moins un (sinon aucun incident ne déclencherait rien)
  const notify = notifyFormValues();
  notify.webhook_url = url;
  if (!notify.states.length) markErr('states', 'coche au moins un \u00e9tat (DOWN ou PORT-ONLY)');
  else markErr('states', '');
  // Délai anti-spam : borné 0..86400 (le moteur clampe déjà, on affiche juste)
  notify.min_interval_secs = Math.min(86400, Math.max(0, notify.min_interval_secs));
  if (firstBad) {
    const meta = FIELD_ERR_META[firstBad];
    if (meta) {
      setPane(meta.pane);
      const inp = document.getElementById(meta.inputs[0]);
      if (inp) inp.focus();
    }
    const msg = document.getElementById('settingsMsg');
    if (msg) msg.textContent = '\u2717 V\u00e9rifie les champs en erreur.';
    return null;
  }
  return {
    swapped,
    settings: {
      action: 'set_settings',
      refresh_secs: refresh,
      scan_from: sf,
      scan_to: st,
      ui_bind: document.getElementById('sUiBind').value,
      network_enabled: document.getElementById('sNetEnabled').checked,
      network_ports: netPorts,
      discovery_ports_only: discOnly,
      discovery_ports_excluded: discExcl,
    },
    notifyChanged: JSON.stringify(notify) !== notifyOriginal,
    notify,
  };
}
async function saveSettings() {
  const form = collectSettingsForm();
  if (!form) return false;
  const msg = document.getElementById('settingsMsg');
  const parts = [];
  const j = await postAction(form.settings, {quiet: true});
  if (!j.ok) { msg.textContent = '\u2717 ' + (j.error || '\u00e9chec'); return false; }
  parts.push((j.changed || []).length
    ? '\u2713 enregistr\u00e9 : ' + j.changed.map(k => SETTINGS_LABELS[k] || k).join(', ')
    : 'r\u00e9glages inchang\u00e9s');
  if ((j.changed || []).includes('ui_bind')) parts.push('l\u2019\u00e9coute s\u2019applique au prochain d\u00e9marrage');
  if (form.swapped) parts.push('plage de scan r\u00e9ordonn\u00e9e (du plus petit au plus grand port)');
  let allOk = true;
  if (form.notifyChanged) {
    const j2 = await postAction(Object.assign({action: 'set_notify'}, form.notify), {quiet: true});
    if (j2.ok) {
      parts.push('notifications enregistr\u00e9es');
      if (form.notify.headers !== undefined) {
        const hdrField = document.getElementById('sWebhookHeaders');
        if (hdrField) {
          hdrField.value = '';
          hdrField.placeholder = 'En-t\u00eates d\u00e9j\u00e0 configur\u00e9s (masqu\u00e9s) \u2014 laisser vide = inchang\u00e9s';
        }
      }
      notifyOriginal = JSON.stringify(notifyFormValues());
    } else {
      allOk = false;
      parts.push('\u2717 notifications : ' + (j2.error || '\u00e9chec'));
    }
  }
  msg.textContent = parts.join(' \u00b7 ');
  if (allOk) setDirty(false);
  await load();
  armPolling();
  return allOk;
}
/* Test des notifications : enregistre d'abord les saisies pendantes (le
   moteur teste la config PERSISTÉE), puis émet sur chaque canal activé. */
async function testNotify() {
  if (settingsDirty) { const saved = await saveSettings(); if (!saved) return; }
  showMsg('notifyMsgRow', 'notifyMsg', 'Test en cours\u2026');
  const j = await postAction({action: 'test_notify'}, {quiet: true});
  if (!j.ok) { showMsg('notifyMsgRow', 'notifyMsg', '\u2717 ' + (j.error || '\u00e9chec')); return; }
  const parts = [];
  if (j.desktop) parts.push(j.desktop.ok ? 'desktop \u2713 (toast affich\u00e9)' : 'desktop \u2717 \u2014 ' + (j.desktop.error || '?'));
  if (j.webhook) parts.push(j.webhook.ok ? 'webhook \u2713' : 'webhook \u2717 \u2014 ' + (j.webhook.error || '?'));
  showMsg('notifyMsgRow', 'notifyMsg', parts.join(' \u00b7 ') || 'aucun canal actif');
}
/* Historique runtime : crashs, relances, backoff — reset_runtime du moteur. */
async function resetRuntime() {
  const ok = await askConfirm({
    title: 'Effacer l\u2019historique runtime',
    msg: 'Effacer l\u2019historique runtime (crashs, relances, backoff) ?',
    okLabel: 'Effacer',
    danger: true,
  });
  if (!ok) return;
  const j = await postAction({action: 'reset_runtime'}, {quiet: true});
  showMsg('runtimeMsgRow', 'runtimeMsg',
    j.ok ? '\u2713 historique effac\u00e9 (' + (j.cleared || 0) + ' serveur' + plS(j.cleared) + ')' : '\u2717 ' + (j.error || '\u00e9chec'));
  await load();
}
/* Câblage du dialog (une fois au boot) : dirty state sur toute saisie, et
   Esc = event cancel. */
(function () {
  const d = document.getElementById('settingsDlg');
  if (!d) return;
  const onEdit = e => {
    if (e.target && (e.target.id === 'sResetWhat' || e.target.id === 'sTextBright')) return;
    setDirty(true);
  };
  d.addEventListener('input', onEdit);
  d.addEventListener('change', onEdit);
  d.addEventListener('click', (e) => {
    if (e.target === d) closeSettings();
  });
  d.addEventListener('cancel', (e) => {
    e.preventDefault();
    closeSettings();
  });
})();
function sshFillForm(h) {
  const mIp = document.getElementById('mIp');
  const mUser = document.getElementById('mUser');
  const mPort = document.getElementById('mPort');
  const mKey = document.getElementById('mKey');
  const mAuto = document.getElementById('mAutoCli');
  if (mIp) mIp.value = h.ip || '';
  if (mUser) mUser.value = h.user || '';
  if (mPort) mPort.value = (h.port && h.port !== 22) ? String(h.port) : '';
  if (mKey) mKey.value = h.identity_file || '';
  if (mAuto) mAuto.checked = h.auto_install_cli !== false;
}
function sshEdit(ip) {
  const hosts = (state && state.settings && state.settings.ssh_hosts) || [];
  const h = hosts.find(x => x.ip === ip);
  if (!h) return;
  _sshEditIp = h.ip;
  sshFillForm(h);
  const b = document.getElementById('machineEditBanner');
  const t = document.getElementById('machineEditTxt');
  const sb = document.getElementById('mSaveBtn');
  if (t) t.textContent = `Modification de ${h.user}@${h.ip}`;
  if (b) b.hidden = false;
  if (sb) sb.textContent = 'Mettre \u00e0 jour';
  const mUser = document.getElementById('mUser');
  if (mUser) mUser.focus();
}
function sshEditCancel(clearFields) {
  _sshEditIp = null;
  const b = document.getElementById('machineEditBanner');
  const sb = document.getElementById('mSaveBtn');
  if (b) b.hidden = true;
  if (sb) sb.innerHTML = `${ic('save')} Enregistrer`;
  if (clearFields) {
    sshFillForm({ip: '', user: '', port: null, identity_file: '', auto_install_cli: true});
  }
}
/* Verdict de version du moteur MCP Control d'une machine SSH ; null si inconnue. */
function sshEngineVerdict(h) {
  const st = h && h.status;
  if (!st || typeof st.engine_up_to_date !== 'boolean' || !st.cli_version) return null;
  const ref = st.engine_reference_version || '';
  return st.engine_up_to_date
    ? {ok: true, txt: `moteur v${st.cli_version} \u00e0 jour`}
    : {ok: false, txt: `moteur v${st.cli_version} obsol\u00e8te \u2014 v${ref} disponible`};
}
/* Premier contact SSH réussi avec une machine : annonce la version de son moteur.
   Les machines déjà connues au chargement de la page ne sont pas annoncées. */
let _sshEngineSeen = null;
function announceSshEngines() {
  const hosts = (state && state.settings && state.settings.ssh_hosts) || [];
  const premier = !_sshEngineSeen;
  if (premier) _sshEngineSeen = new Set();
  hosts.forEach(h => {
    const v = sshEngineVerdict(h);
    if (!v || _sshEngineSeen.has(h.ip)) return;
    _sshEngineSeen.add(h.ip);
    if (!premier) toast(h.ip + ' : ' + v.txt, v.ok ? 'ok' : 'warn', v.ok ? 3500 : 7000);
  });
}
function renderMachines() {
  if (!state) return;
  const hosts = state.settings.ssh_hosts || [];
  const peers = state.peers || [];
  const discAllBtn = document.getElementById('mDiscoverAllBtn');
  if (discAllBtn) discAllBtn.disabled = !hosts.length;
  const box = document.getElementById('machineList');
  let html = hosts.length ? '' :
    '<div class="empty-sec">aucune machine enregistr&eacute;e \u2014 entre une IP et un utilisateur SSH ci-dessus</div>';
  html += hosts.map(h => {
    const hKey = normHostKey(h.ip);
    const peer = peers.find(p => normHostKey(p.ip) === hKey);
    const st = h.status || null;
    const busy = _sshBusyIps.has(h.ip);
    const dis = busy ? ' disabled' : '';
    const dotCls = (peer || (st && st.cli_running)) ? 'UP' : (st && st.last_error ? 'ERR' : 'IDLE');
    const hostDisp = (h.port && h.port !== 22) ? `${h.ip}:${h.port}` : h.ip;
    const osBadge = st && st.os
      ? `<span class="tag">${esc(st.os)}${st.arch ? '/' + esc(st.arch) : ''}</span>` : '';
    const cliBadge = !st ? ''
      : st.cli_running ? `<span class="tag tag-ok ssh-cli-tag">CLI ${st.cli_version ? 'v' + esc(st.cli_version) + ' ' : ''}:${esc(String(st.cli_port || 5090))}</span>`
      : st.cli_installed ? `<span class="tag ssh-cli-tag">CLI ${st.cli_version ? 'v' + esc(st.cli_version) : 'pr\u00eat'} (arr\u00eat\u00e9)</span>`
      : '<span class="tag tag-err">CLI absent</span>';
    const verdict = sshEngineVerdict(h);
    const engBadge = verdict
      ? `<span class="tag ${verdict.ok ? 'tag-ok' : 'tag-warn'}" title="${esc(verdict.txt)}">${verdict.ok ? '\u00e0 jour' : 'obsol\u00e8te'}</span>`
      : (st && st.cli_running) ? '<span class="tag" title="Le moteur distant n\u2019a pas annonc\u00e9 sa version">version inconnue</span>' : '';
    const sysdBadge = (st && st.systemd_active === true) ? '<span class="tag tag-ok">systemd</span>' : '';
    const mcpDupBadge = (st && (st.mcp_proc_count || 0) > 1)
      ? `<span class="tag tag-warn" title="${esc(st.mcp_proc_count)} processus mcp-control en cours">${esc(st.mcp_proc_count)}\u00d7 mcp-control</span>` : '';
    const swarmDupBadge = (st && (st.swarm_proc_count || 0) > 1)
      ? `<span class="tag tag-warn" title="${esc(st.swarm_proc_count)} processus swarm-control en cours">${esc(st.swarm_proc_count)}\u00d7 swarm-control</span>` : '';
    const peerBadge = peer ? `<span class="tag sse">pair &middot; ${peer.via_ssh ? 'SSH' : 'LAN'}</span>` : '';
    const latBadge = (st && Number.isFinite(st.latency_ms)) ? `<span class="m-lat">${esc(st.latency_ms)} ms</span>` : '';
    const parts = [];
    if (peer) {
      parts.push(`moteur MCP Control d\u00e9tect\u00e9 &mdash; ${esc((peer.stats||{}).up ?? '?')} UP / ${esc((peer.stats||{}).total ?? '?')} serveurs`);
    } else {
      parts.push('machine enregistr\u00e9e');
    }
    if (h.identity_file) parts.push(`cl\u00e9 : ${esc(h.identity_file)}`);
    if (h.auto_install_cli === false) parts.push('auto-install CLI d\u00e9sactiv\u00e9e');
    if (st && st.last_check_ts) parts.push(`v\u00e9rifi\u00e9 \u00e0 ${esc(new Date(st.last_check_ts * 1000).toLocaleTimeString('fr-FR'))}`);
    const errBox = (st && st.last_error) ? `<div class="ssh-err">${esc(st.last_error)}</div>` : '';
    const dedupBtn = (st && (st.mcp_proc_count || 0) > 1)
      ? `<button type="button" data-act="ssh-cli-op" data-op="dedup" data-id="${esc(h.ip)}" data-user="${esc(h.user)}"${dis}>D\u00e9dupliquer (${esc(st.mcp_proc_count)})</button>`
      : '';
    const bootBtn = (!st || !st.cli_running)
      ? `<button type="button" data-act="ssh-bootstrap" data-id="${esc(h.ip)}" data-user="${esc(h.user)}"${dis}>Installer / d\u00e9marrer CLI</button>`
      : `<button type="button" data-act="ssh-cli-op" data-op="restart" data-id="${esc(h.ip)}" data-user="${esc(h.user)}"${dis}>Red\u00e9marrer CLI</button><button type="button" data-act="ssh-cli-op" data-op="stop" data-id="${esc(h.ip)}" data-user="${esc(h.user)}"${dis}>Arr\u00eater CLI</button>`;
    const updCliBtn = (st && st.cli_update_available)
      ? `<button type="button" class="primary" data-act="ssh-update-cli" data-id="${esc(h.ip)}" data-user="${esc(h.user)}" title="Mettre \u00e0 jour le CLI mcp-control sur ${esc(h.ip)}"${dis}>${ic('download')} Mettre &agrave; jour CLI${st.cli_latest_version ? ' (v' + esc(st.cli_latest_version) + ')' : ''}</button>`
      : '';
    return `<div class="machine-row">
      <div class="l1"><span class="dot ${dotCls}"></span><span class="nm">${esc(hostDisp)}</span><span class="tag http">${esc(h.user)}</span>${osBadge}${cliBadge}${engBadge}${sysdBadge}${mcpDupBadge}${swarmDupBadge}${peerBadge}${latBadge}</div>
      <div class="l2">${parts.join(' &middot; ')}</div>${errBox}
      <div class="macts">
        <button type="button" data-act="ssh-test" data-id="${esc(h.ip)}" data-user="${esc(h.user)}"${dis}>${ic('activity')} Tester</button>
        <button type="button" class="primary" data-act="ssh-discover" data-id="${esc(h.ip)}" data-user="${esc(h.user)}"${dis}>${ic('link')} SSH &amp; d\u00e9couvrir</button>
        ${dedupBtn}
        ${updCliBtn}
        ${bootBtn}
        ${peer ? `<button type="button" data-act="import-peer" data-id="${esc(h.ip)}"${dis}>Importer ses serveurs</button>` : ''}
        <button type="button" data-act="ssh-edit" data-id="${esc(h.ip)}"${dis}>Modifier</button>
        <button type="button" class="danger" data-act="ssh-forget" data-id="${esc(h.ip)}"${dis}>Oublier</button>
      </div>
    </div>`;
  }).join('');
  const hostSet = new Set(hosts.map(h => normHostKey(h.ip)));
  const autres = peers.filter(p => !hostSet.has(normHostKey(p.ip)));
  html += autres.map(p => `<div class="machine-row">
      <div class="l1"><span class="dot UP"></span><span class="nm">${esc(p.ip)}</span><span class="tag sse">pair &middot; ${p.via_ssh ? 'SSH' : 'LAN'}</span></div>
      <div class="l2">UI :${esc(p.ui_port)} &mdash; ${esc((p.stats||{}).up ?? '?')} UP / ${esc((p.stats||{}).total ?? '?')} serveurs</div>
      <div class="macts"><button type="button" data-act="import-peer" data-id="${esc(p.ip)}">Importer ses serveurs</button></div>
    </div>`).join('');
  box.innerHTML = html;
}
function sshForm() {
  const ip = (document.getElementById('mIp').value || '').trim();
  const user = (document.getElementById('mUser').value || '').trim();
  const portRaw = +(document.getElementById('mPort')?.value || 0);
  const port = Number.isInteger(portRaw) && portRaw >= 1 && portRaw <= 65535 && portRaw !== 22 ? portRaw : null;
  const identity_file = (document.getElementById('mKey')?.value || '').trim();
  const auto_install_cli = Boolean(document.getElementById('mAutoCli')?.checked ?? true);
  return {ip, user, port, identity_file, auto_install_cli};
}
async function sshTest(ip, user) {
  const fromForm = !ip;
  const f = sshForm();
  ip = ip || f.ip; user = user || f.user;
  if (!ip || !user) { toast('IP et utilisateur SSH requis', 'err', 3500); return; }
  const msg = document.getElementById('machineMsg');
  _sshBusyIps.add(ip);
  renderMachines();
  if (msg) msg.textContent = `Test SSH de ${user}@${ip} en cours\u2026`;
  try {
    const payload = {action: 'ssh_test', ip, user};
    if (fromForm || (f.ip && f.ip === ip)) {
      payload.port = f.port;
      payload.identity_file = f.identity_file;
    }
    const j = await postAction(payload, {quiet: true});
    if (j.ok) {
      const osArch = [j.os, j.arch].filter(Boolean).join('/');
      const cli = j.cli_running ? `CLI :${j.cli_port || 5090}` : (j.cli_installed ? 'CLI arr\u00eat\u00e9' : 'CLI absent');
      const lat = Number.isFinite(j.latency_ms) ? ` (${j.latency_ms} ms)` : '';
      const dups = (j.mcp_proc_count || 0) > 1 ? ` \u2014 ${j.mcp_proc_count}\u00d7 processus mcp-control` : '';
      if (msg) msg.textContent = `\u2713 ${ip}${osArch ? ' [' + osArch + ']' : ''} \u2014 ${cli}${lat}${dups}`;
    } else if (msg) {
      msg.textContent = `\u2717 ${ip} : ${j.error || '\u00e9chec du test SSH'}`;
    }
    await load();
    const verdict = j.ok ? sshEngineVerdict(((state && state.settings.ssh_hosts) || []).find(h => h.ip === ip)) : null;
    if (msg && verdict) msg.textContent += ' \u2014 ' + verdict.txt;
    renderMachines();
  } finally {
    _sshBusyIps.delete(ip);
    renderMachines();
  }
}
async function sshCliControl(ip, user, op) {
  if (!ip || !op) return;
  if (op === 'stop') {
    const ok = await askConfirm({
      title: 'Arr\u00eater le CLI distant',
      msg: `Arr\u00eater le d\u00e9mon mcp-control sur ${ip} ?`,
      okLabel: 'Arr\u00eater',
      danger: true,
    });
    if (!ok) return;
  }
  const msg = document.getElementById('machineMsg');
  _sshBusyIps.add(ip);
  renderMachines();
  if (msg) msg.textContent = `Action CLI (${op}) sur ${ip}\u2026`;
  try {
    const j = await postAction({action: 'ssh_cli_control', ip, user, op}, {quiet: true});
    if (j.ok) {
      if (op === 'dedup') {
        if (msg) msg.textContent = `\u2713 ${ip} : ${j.killed || 0} doublon${plS(j.killed || 0)} arr\u00eat\u00e9${plS(j.killed || 0)}`;
      } else if (op === 'stop') {
        if (msg) msg.textContent = `\u2713 ${ip} : CLI arr\u00eat\u00e9`;
      } else {
        if (msg) msg.textContent = `\u2713 ${ip} : CLI ${op === 'restart' ? 'red\u00e9marr\u00e9' : 'd\u00e9marr\u00e9'} (${j.cli_port ? ':' + j.cli_port : 'OK'})`;
      }
    } else if (msg) {
      msg.textContent = `\u2717 ${j.error || '\u00e9chec ' + op}`;
    }
    await load();
    renderMachines();
  } finally {
    _sshBusyIps.delete(ip);
    renderMachines();
  }
}
async function sshImportConfig() {
  const picker = document.getElementById('sshConfigPicker');
  const msg = document.getElementById('machineMsg');
  const j = await postAction({action: 'ssh_config_hosts'}, {quiet: true});
  if (!j.ok) {
    if (msg) msg.textContent = '\u2717 ' + (j.error || 'lecture ~/.ssh/config impossible');
    return;
  }
  _sshConfigHosts = Array.isArray(j.hosts) ? j.hosts : [];
  if (!picker) return;
  picker.hidden = false;
  if (!_sshConfigHosts.length) {
    picker.innerHTML = '<div class="ssh-picker-head"><span>H\u00f4tes ~/.ssh/config (0)</span></div><div class="empty-sec">Aucun h\u00f4te concret trouv\u00e9 dans ~/.ssh/config.</div>';
    return;
  }
  picker.innerHTML = `<div class="ssh-picker-head"><span>H\u00f4tes ~/.ssh/config (${_sshConfigHosts.length})</span></div>` +
    _sshConfigHosts.map((h, i) => {
      const sub = [h.user ? `${h.user}@${h.host}` : (h.host !== h.alias ? h.host : ''), h.port ? `:${h.port}` : '', h.identity_file || ''].filter(Boolean).join(' \u00b7 ');
      return `<div class="ssh-picker-row"><div class="ssh-picker-meta"><span>${esc(h.alias)}</span>${sub ? `<span class="ssh-picker-sub">${esc(sub)}</span>` : ''}</div><div class="ssh-picker-acts"><button type="button" data-act="ssh-pick-config" data-i="${i}">Pr\u00e9remplir</button><button type="button" class="primary" data-act="ssh-add-config" data-i="${i}">Ajouter</button></div></div>`;
    }).join('');
}
function sshPickConfig(idx) {
  if (!Array.isArray(_sshConfigHosts) || !_sshConfigHosts[idx]) return;
  const h = _sshConfigHosts[idx];
  sshEditCancel();
  sshFillForm({ip: h.host, user: h.user || '', port: h.port || null, identity_file: h.identity_file || '', auto_install_cli: true});
  const mUser = document.getElementById('mUser');
  if (!h.user && mUser) mUser.focus();
  const msg = document.getElementById('machineMsg');
  if (msg) msg.textContent = `Formulaire pr\u00e9rempli depuis ~/.ssh/config (${h.alias})`;
}
async function sshAddConfig(idx) {
  if (!Array.isArray(_sshConfigHosts) || !_sshConfigHosts[idx]) return;
  const h = _sshConfigHosts[idx];
  const user = (h.user || '').trim();
  if (!user) {
    sshPickConfig(idx);
    toast('Utilisateur manquant dans ~/.ssh/config \u2014 compl\u00e8te le champ utilisateur', 'warn', 3500);
    return;
  }
  const j = await postAction({
    action: 'ssh_save',
    ip: h.host,
    user,
    port: (h.port && h.port !== 22) ? h.port : null,
    identity_file: h.identity_file || '',
    auto_install_cli: true,
  }, {quiet: true});
  const msg = document.getElementById('machineMsg');
  if (msg) msg.textContent = j.ok ? `\u2713 ${h.host} ajout\u00e9 depuis ~/.ssh/config` : `\u2717 ${j.error || 'erreur'}`;
  await load();
  renderMachines();
}
async function sshDiscoverAll() {
  const hosts = (state && state.settings && state.settings.ssh_hosts) || [];
  if (!hosts.length) { toast('Aucune machine enregistr\u00e9e', 'warn', 3000); return; }
  clearSshPolls();
  const msg = document.getElementById('machineMsg');
  if (msg) msg.textContent = `D\u00e9couverte SSH lanc\u00e9e sur ${hosts.length} machine${plS(hosts.length)}\u2026`;
  const j = await postAction({action: 'ssh_discover'}, {quiet: true});
  if (j.ok && j.started) {
    trackSshPoll(12, 3500);
  } else if (!j.ok && msg) {
    msg.textContent = '\u2717 ' + (j.error || '\u00e9chec');
  }
}
async function sshDiscover(ip, user) {
  const fromForm = !ip;
  const f = sshForm();
  ip = ip || f.ip; user = user || f.user;
  if (!ip || !user) { toast('IP et utilisateur SSH requis', 'err', 3500); return; }
  clearSshPolls();
  const dlgOpen = !!(document.getElementById('machineDlg') && document.getElementById('machineDlg').open);
  const msg = document.getElementById('machineMsg');
  _sshBusyIps.add(ip);
  const btns = [...document.querySelectorAll('#machineDlg [data-act="ssh-discover"]')];
  btns.forEach(b => { b.disabled = true; });
  if (msg) msg.textContent = 'Connexion SSH + inspection OS/CLI + sonde des ports\u2026 (jusqu\u2019\u00e0 ~30 s, vois le journal)';
  if (!dlgOpen) toast('D\u00e9couverte SSH lanc\u00e9e sur ' + ip + '\u2026', 'ok', 2800);
  try {
    const payload = {action: 'ssh_discover', ip, user};
    if (fromForm || (f.ip && f.ip === ip)) {
      payload.port = f.port;
      payload.identity_file = f.identity_file;
      payload.auto_install_cli = f.auto_install_cli;
    }
    const j = await postAction(payload, {quiet: true});
    if (j.ok && j.started) {
      if (msg) msg.textContent = 'D\u00e9couverte lanc\u00e9e sur ' + ip + ' \u2014 le journal et la liste se remplissent pendant la sonde.';
      trackSshPoll(10, 4000);
    } else if (!j.ok) {
      if (msg) msg.textContent = '\u2717 ' + (j.error || '\u00e9chec');
      if (!dlgOpen) toast(j.error || '\u00e9chec de la d\u00e9couverte SSH', 'err', 4000);
    }
  } finally {
    _sshBusyIps.delete(ip);
    btns.forEach(b => { b.disabled = false; });
    renderMachines();
  }
}
async function sshBootstrap(ip, user, forceUpdate) {
  const f = sshForm();
  ip = ip || f.ip; user = user || f.user;
  if (!ip || !user) { toast('IP et utilisateur SSH requis', 'err', 3500); return; }
  const dlgOpen = !!(document.getElementById('machineDlg') && document.getElementById('machineDlg').open);
  const msg = document.getElementById('machineMsg');
  _sshBusyIps.add(ip);
  const btns = [...document.querySelectorAll('#machineDlg [data-act="ssh-bootstrap"], #machineDlg [data-act="ssh-update-cli"]')];
  btns.forEach(b => { b.disabled = true; });
  const actionLabel = forceUpdate ? 'Mise \u00e0 jour du CLI mcp-control sur ' : 'V\u00e9rification / installation et d\u00e9marrage du CLI mcp-control sur ';
  if (msg) msg.textContent = actionLabel + ip + '\u2026';
  if (!dlgOpen) toast(actionLabel + ip + '\u2026', 'ok', 2800);
  try {
    const payload = {action: 'ssh_bootstrap', ip, user};
    if (forceUpdate) payload.update = true;
    if (f.ip && f.ip === ip) {
      payload.port = f.port;
      payload.identity_file = f.identity_file;
    }
    const j = await postAction(payload, {quiet: true});
    if (j.ok && j.started) {
      const startedTxt = forceUpdate
        ? '\u2713 Mise \u00e0 jour CLI lanc\u00e9e sur ' + ip + ' \u2014 suivi en direct dans le journal\u2026'
        : '\u2713 D\u00e9ploiement CLI lanc\u00e9 sur ' + ip + ' \u2014 suivi en direct dans le journal\u2026';
      if (msg) msg.textContent = startedTxt;
      trackSshPoll(10, 3000);
    } else if (j.ok) {
      const osArch = [j.os, j.arch].filter(Boolean).join('/');
      const cliTxt = j.cli_running ? ('CLI actif :' + (j.cli_port || 5090)) : (j.cli_installed ? 'CLI install\u00e9' : 'CLI absent');
      if (msg) msg.textContent = '\u2713 ' + ip + (osArch ? ' (' + osArch + ')' : '') + ' \u2014 ' + cliTxt + (j.error ? ' (' + j.error + ')' : '');
    } else {
      if (msg) msg.textContent = '\u2717 ' + (j.error || 'bootstrap CLI \u00e9chou\u00e9');
      if (!dlgOpen) toast(j.error || 'bootstrap CLI \u00e9chou\u00e9', 'err', 4000);
    }
    await load();
  } finally {
    _sshBusyIps.delete(ip);
    btns.forEach(b => { b.disabled = false; });
    renderMachines();
  }
}
async function sshSave() {
  const f = sshForm();
  if (!f.ip || !f.user) { toast('IP et utilisateur SSH requis', 'err', 3500); return; }
  const payload = {
    action: 'ssh_save',
    ip: f.ip,
    user: f.user,
    port: f.port,
    identity_file: f.identity_file,
    auto_install_cli: f.auto_install_cli,
  };
  const j = await postAction(payload, {quiet: true});
  document.getElementById('machineMsg').textContent = j.ok
    ? (_sshEditIp ? '\u2713 machine mise \u00e0 jour' : '\u2713 machine enregistr\u00e9e')
    : '\u2717 ' + (j.error || 'erreur');
  if (j.ok) sshEditCancel(true);
  await load(); renderMachines();
}
async function sshForget(ip) {
  const srvCount = ((state && state.servers) || []).filter(
    s => s.via_ssh && s.transport === 'http' && s.transport_info && normHostKey(s.transport_info.host) === normHostKey(ip)
  ).length;
  const inputs = srvCount > 0 ? [{
    id: 'remove_servers',
    type: 'select',
    label: 'Serveurs import\u00e9s de cette machine',
    value: '0',
    options: [
      {value: '0', label: 'Conserver les serveurs import\u00e9s'},
      {value: '1', label: `Supprimer aussi les ${srvCount} serveur${plS(srvCount)} SSH`},
    ],
  }] : null;
  const ans = await askConfirm({
    title: 'Oublier cette machine',
    msg: 'Oublier la machine ' + ip + ' ? Ses r\u00e9glages SSH enregistr\u00e9s seront retir\u00e9s.',
    okLabel: 'Oublier',
    danger: true,
    inputs,
  });
  if (!ans) return;
  const remove_servers = typeof ans === 'object' && ans.remove_servers === '1';
  await postAction({action: 'ssh_forget', ip, remove_servers});
  if (_sshEditIp === ip) sshEditCancel();
  await load(); renderMachines();
}

async function toggleTool(id, name) {
  await postAction({action: 'toggle_tool', id, tool: name});
  const r = await fetch('/api/detail?id=' + encodeURIComponent(id));
  if (r.ok) { detailCache = await r.json(); renderDetail(); }
  await load();
}

function resetAddForm() {
  ['fLabel', 'fPort', 'fHttpHost', 'fHttpHeaders', 'fHttpProgram', 'fHttpWorkdir', 'fHttpArgs', 'fProgram', 'fWorkdir', 'fArgs', 'fImport'].forEach(id => {
    const el = document.getElementById(id);
    if (el) el.value = '';
  });
  const sshEl = document.getElementById('fViaSsh');
  if (sshEl) sshEl.checked = false;
  const tlsEl = document.getElementById('fTls');
  if (tlsEl) tlsEl.checked = false;
  const pathEl = document.getElementById('fPath');
  if (pathEl) pathEl.value = '/mcp';
  const trEl = document.getElementById('fTransport');
  if (trEl) trEl.value = 'http';
  transportChanged();
  const msg = document.getElementById('importMsg');
  if (msg) msg.textContent = '';
}
function syncSshHostDatalist() {
  const dl = document.getElementById('sshHostList');
  if (!dl) return;
  const hosts = (state && state.settings && state.settings.ssh_hosts) || [];
  dl.innerHTML = hosts.map(h => {
    const lbl = `${h.user ? h.user + '@' : ''}${h.ip}${(h.port && h.port !== 22) ? ':' + h.port : ''}`;
    return `<option value="${esc(h.ip)}">${esc(lbl)}</option>`;
  }).join('');
}
function onHttpHostInput(el) {
  if (!el) return;
  const val = (el.value || '').trim();
  const sshEl = document.getElementById('fViaSsh');
  if (!sshEl) return;
  const hosts = (state && state.settings && state.settings.ssh_hosts) || [];
  if (hosts.some(h => normHostKey(h.ip) === normHostKey(val))) {
    sshEl.checked = true;
  }
}
function toggleAdd() {
  const d = document.getElementById('dlg');
  if (!d) return;
  syncSshHostDatalist();
  if (!d.open) { rememberFocus(); d.showModal(); }
  const msg = document.getElementById('importMsg');
  if (msg) msg.textContent = '';
  const lbl = document.getElementById('fLabel');
  if (lbl) lbl.focus();
}
function transportChanged() {
  const stdio = document.getElementById('fTransport').value === 'stdio';
  document.getElementById('httpFields').hidden = stdio;
  document.getElementById('stdioFields').hidden = !stdio;
}

/* Import d'un bloc mcpServers / URL / commande (audit 04 #4) : le moteur
   parse tout (import_mcp) ; l'UI affiche le nombre ajouté et, si la réponse
   les porte, les entrées écartées avec leur motif (champ `skipped`). */
async function importMcp() {
  const ta = document.getElementById('fImport');
  const msg = document.getElementById('importMsg');
  const btn = document.querySelector('#dlg [data-act="import-mcp"]');
  const text = (ta.value || '').trim();
  if (!text) { msg.textContent = '\u2717 colle un bloc mcpServers, une URL http:// ou https://, ou une commande (npx, claude mcp add\u2026)'; return; }
  msg.textContent = 'Import en cours\u2026';
  if (btn) btn.disabled = true;
  try {
    const j = await postAction({action: 'import_mcp', text}, {quiet: true});
    if (!j.ok) { msg.textContent = '\u2717 ' + (j.error || '\u00e9chec'); return; }
    const parts = ['\u2713 ' + (j.added || 0) + ' serveur' + ((j.added || 0) > 1 ? 's' : '') + ' ajout\u00e9' + ((j.added || 0) > 1 ? 's' : '')];
    const skipped = Array.isArray(j.skipped) ? j.skipped : [];
    if (skipped.length) {
      parts.push('\u00e9cart\u00e9s : ' + skipped.map(it => typeof it === 'string' ? it
        : ((it.name || it.id || 'entr\u00e9e') + ((it.reason || it.error || it.motif) ? ' \u2014 ' + (it.reason || it.error || it.motif) : ''))).join(' ; '));
    }
    if (j.note) parts.push(j.note);
    await load();
    // succès complet : on referme (le toast rappelle le total) ; entrées
    // écartées ou rien d'ajouté : le dialog reste ouvert pour lire les motifs.
    if ((j.added || 0) > 0 && !skipped.length) {
      ta.value = '';
      msg.textContent = '';
      document.getElementById('dlg').close();
      restoreFocus();
      toast(parts.join(' \u2014 '), 'ok');
    } else {
      msg.textContent = parts.join(' \u2014 ');
    }
  } finally {
    if (btn) btn.disabled = false;
  }
}

async function addServer(ev) {
  if (ev && ev.preventDefault) ev.preventDefault();
  const t = document.getElementById('fTransport').value;
  const label = (document.getElementById('fLabel').value || '').trim();
  if (!label) {
    toast('Nom affich\u00e9 requis', 'err', 3500);
    document.getElementById('fLabel').focus();
    return false;
  }
  const body = {action: 'add', transport: t, label};
  if (t === 'http') {
    const port = +document.getElementById('fPort').value;
    if (!Number.isInteger(port) || port < 1 || port > 65535) {
      toast('Port HTTP invalide (1\u201365535)', 'err', 3500);
      document.getElementById('fPort').focus();
      return false;
    }
    body.port = port;
    body.path = (document.getElementById('fPath').value || '').trim() || '/mcp';
    const httpHost = (document.getElementById('fHttpHost')?.value || '').trim();
    if (httpHost) body.host = httpHost;
    if (document.getElementById('fViaSsh')?.checked) body.via_ssh = true;
    if (document.getElementById('fTls')?.checked) body.tls = true;
    const httpHdrs = (document.getElementById('fHttpHeaders')?.value || '').trim();
    if (httpHdrs) body.headers = httpHdrs;
    const prog = document.getElementById('fHttpProgram').value.trim();
    if (prog) {
      body.program = prog;
      const wd = document.getElementById('fHttpWorkdir').value.trim();
      if (wd) body.workdir = wd;
      body.args = splitArgs(document.getElementById('fHttpArgs').value);
    }
  } else {
    const prog = (document.getElementById('fProgram').value || '').trim();
    if (!prog) {
      toast('Programme requis en mode STDIO', 'err', 3500);
      document.getElementById('fProgram').focus();
      return false;
    }
    body.program = prog;
    body.workdir = document.getElementById('fWorkdir').value.trim() || null;
    body.args = splitArgs(document.getElementById('fArgs').value);
  }
  const subBtn = document.querySelector('#dlg button[type="submit"]');
  if (subBtn) subBtn.disabled = true;
  try {
    const j = await postAction(body, {quiet: true});
    if (!j.ok) toast(j.error || 'erreur', 'err', 4000);
    else {
      resetAddForm();
      document.getElementById('dlg').close();
      restoreFocus();
      if (j.id) {
        await act('refresh', j.id);
        await select(j.id, {detailTab: 'conf'});
        toast('Serveur ajout\u00e9 \u2014 la config client est pr\u00eate dans l\u2019onglet Conf MCP', 'ok', 3500);
      } else {
        await load();
      }
    }
  } finally {
    if (subBtn) subBtn.disabled = false;
  }
  return false;
}

