/* Code d'accès API : demandé à l'utilisateur (dialogue de déverrouillage) puis
   gardé en localStorage — JAMAIS injecté par le serveur dans la page (audit
   2026-10-24 : quiconque joint le port lisait le code sur / et contournait
   toute l'auth). En bind loopback aucun code n'est requis : le dialogue
   n'apparaît jamais. Chaque requête /api/ présente le code (X-MCC-Access) ;
   un 401 rouvre le dialogue (code tourné ou faux). */
const accessCode = () => { try { return localStorage.getItem('mcc.access') || ''; } catch (e) { return ''; } };
const MCC_VERSION = '__MCC_VERSION__';
let activeView = 'dashboard';
let explorerTab = 'mcp'; // 'mcp' | 'swarm'
const SWARM_CLASS_SLUGS = new Set([
  'coordinator', 'coder', 'explorer', 'verifier', 'monitor', 'trading',
  'browser', 'discord', 'google', 'whatsapp', 'x', 'custom',
]);
function swarmLogoClassFor(name, kind, cls) {
  if (kind === 'hive') return 'logo';
  if (kind === 'instance') return 'coordinator';
  const c = String(cls || '').trim().toLowerCase();
  if (c && SWARM_CLASS_SLUGS.has(c)) return c;
  const n = String(name || '').toLowerCase();
  if (/coord|orch|lead|boss|hive|swarm-control/.test(n)) return 'coordinator';
  if (/cod|dev|eng|build|rust|front|back|full/.test(n)) return 'coder';
  if (/explor|research|scout|search|analy/.test(n)) return 'explorer';
  if (/trad|market|crypto|quant|chart|ohlc|binance/.test(n)) return 'trading';
  if (/verif|review|audit|test|qa|sec/.test(n)) return 'verifier';
  if (/monit|ops|watch|health|alert/.test(n)) return 'monitor';
  if (/brows|web|chrome|play/.test(n)) return 'browser';
  if (/discord/.test(n)) return 'discord';
  if (/google|gmail|drive|cal|gws/.test(n)) return 'google';
  if (/whatsapp|wa/.test(n)) return 'whatsapp';
  if (/(^|[-_])x($|[-_])|twitter/.test(n)) return 'x';
  return 'custom';
}
function swarmLogoUrl(name, kind, cls) {
  const slug = swarmLogoClassFor(name, kind, cls);
  const rev = (typeof state !== 'undefined' && state && state.swarm_logos_rev)
    ? (MCC_VERSION + '-' + state.swarm_logos_rev)
    : MCC_VERSION;
  return `/swarm-logo/${slug}.svg?v=${encodeURIComponent(rev)}`;
}

/* ===== Thème sombre/clair (⚙ Réglages) =====
   Préférence locale (mcc.theme) appliquée AVANT le premier rendu par le
   script inline anti-flash du <body> — ici on bascule et on marque l'actif. */
// Applique le thème SANS toucher à la préférence enregistrée.
// applyTheme est aussi appelé à l'ouverture des Réglages (pour aligner les
// boutons) : écrire ici écrasait le choix de l'utilisateur — le thème clair
// ne tenait jamais (il revenait à « sombre » à la réouverture des Réglages).
function applyTheme(t) {
  document.documentElement.dataset.theme = t === 'light' ? 'light' : 'dark';
  const light = document.documentElement.dataset.theme === 'light';
  const dk = document.getElementById('tDark');
  const lt = document.getElementById('tLight');
  if (dk) { dk.classList.toggle('sel', !light); dk.setAttribute('aria-pressed', !light ? 'true' : 'false'); }
  if (lt) { lt.classList.toggle('sel', light); lt.setAttribute('aria-pressed', light ? 'true' : 'false'); }
}
// Choix EXPLICITE de l'utilisateur : applique ET enregistre.
function applyThemeAndSave(t) {
  applyTheme(t);
  try {
    localStorage.setItem('mcc.theme', document.documentElement.dataset.theme);
    localStorage.setItem('mcc-theme', document.documentElement.dataset.theme);
  } catch (e) {}
}

const TEXT_COLORS = ['default', 'white', 'warm', 'amber', 'emerald', 'cyan', 'blue', 'violet', 'rose', 'lime'];
function normalizeTextBright(v) {
  const n = parseInt(v, 10);
  if (!Number.isFinite(n)) return 100;
  return Math.max(60, Math.min(140, Math.round(n / 5) * 5));
}
function applyTextStyle(color, bright) {
  const c = TEXT_COLORS.includes(color) ? color : 'default';
  const b = normalizeTextBright(bright);
  const ds = document.documentElement.dataset;
  if (c === 'default') delete ds.textColor; else ds.textColor = c;
  if (b === 100) delete ds.textBright; else ds.textBright = String(b);
  const rng = document.getElementById('sTextBright');
  if (rng && rng.value !== String(b)) rng.value = String(b);
  const val = document.getElementById('sTextBrightVal');
  if (val) val.textContent = b + ' %';
  const rst = document.getElementById('btnTextReset');
  if (rst) rst.disabled = (c === 'default' && b === 100);
  document.querySelectorAll('.txt-sw-btn').forEach(btn => {
    const sel = btn.dataset.color === c;
    btn.classList.toggle('sel', sel);
    btn.setAttribute('aria-pressed', sel ? 'true' : 'false');
  });
}
function applyTextColorAndSave(color) {
  const b = document.documentElement.dataset.textBright || '100';
  applyTextStyle(color, b);
  const saved = document.documentElement.dataset.textColor || 'default';
  try { localStorage.setItem('mcc.textColor', saved); } catch (e) {}
}
function applyTextBrightAndSave(val) {
  const c = document.documentElement.dataset.textColor || 'default';
  applyTextStyle(c, val);
  const saved = document.documentElement.dataset.textBright || '100';
  try { localStorage.setItem('mcc.textBright', saved); } catch (e) {}
}
function resetTextStyle() {
  applyTextStyle('default', 100);
  try {
    localStorage.removeItem('mcc.textColor');
    localStorage.removeItem('mcc.textBright');
  } catch (e) {}
}

/* ===== Modale de confirmation accessible (<dialog id="confirmDlg">) =====
   Remplace tous les alert(), confirm() et prompt() natifs : promesse async,
   pile de focus pour modales imbriquées, annulation propre sur Échap/backdrop. */
let _confirmResolve = null;
const _focusStack = [];
const isFocusableVisible = el => !!(el && el.isConnected && !el.hidden && !el.disabled
  && (!el.closest || !el.closest('[hidden]')) && typeof el.focus === 'function');
function rememberFocus() {
  const el = document.activeElement;
  if (el && el !== document.body && el !== document.documentElement) {
    _focusStack.push(el);
  }
}
function restoreFocus() {
  while (_focusStack.length) {
    const el = _focusStack.pop();
    if (isFocusableVisible(el)) {
      try { el.focus(); return; } catch (e) {}
    }
  }
}
let _confirmOnChange = null;
function askConfirm(opts) {
  const o = typeof opts === 'string' ? {msg: opts} : (opts || {});
  const dlg = document.getElementById('confirmDlg');
  if (!dlg) return Promise.resolve(false);
  if (_confirmResolve) {
    const old = _confirmResolve;
    _confirmResolve = null;
    old.resolve(false);
  }
  _confirmOnChange = typeof o.onChange === 'function' ? o.onChange : null;
  if (!dlg.open) rememberFocus();
  document.getElementById('confirmDlgTitle').textContent = o.title || 'Confirmation';
  document.getElementById('confirmDlgMsg').textContent = o.msg || '';
  const det = document.getElementById('confirmDlgDetail');
  if (o.detail) { det.textContent = o.detail; det.hidden = false; }
  else { det.textContent = ''; det.hidden = true; }
  const inpBox = document.getElementById('confirmDlgInputs');
  if (Array.isArray(o.inputs) && o.inputs.length) {
    inpBox.hidden = false;
    inpBox.innerHTML = o.inputs.map(f => {
      const hid = f.hidden ? ' hidden' : '';
      const hint = f.hint ? `<div class="confirm-field-hint">${esc(f.hint)}</div>` : '';
      if (f.type === 'select') {
        const optsHtml = (f.options || []).map(opt => {
          const val = typeof opt === 'object' ? opt.value : opt;
          const lbl = typeof opt === 'object' ? opt.label : opt;
          const sel = String(val) === String(f.value ?? '') ? ' selected' : '';
          return `<option value="${esc(val)}"${sel}>${esc(lbl)}</option>`;
        }).join('');
        return `<div class="confirm-field" data-field="${esc(f.id)}"${hid}><label for="cdlg_${esc(f.id)}">${esc(f.label)}</label><select id="cdlg_${esc(f.id)}">${optsHtml}</select>${hint}</div>`;
      }
      if (f.type === 'textarea') {
        return `<div class="confirm-field" data-field="${esc(f.id)}"${hid}><label for="cdlg_${esc(f.id)}">${esc(f.label)}</label><textarea id="cdlg_${esc(f.id)}" rows="${esc(f.rows || 5)}" placeholder="${esc(f.placeholder || '')}">${esc(f.value || '')}</textarea>${hint}</div>`;
      }
      return `<div class="confirm-field" data-field="${esc(f.id)}"${hid}><label for="cdlg_${esc(f.id)}">${esc(f.label)}</label><input id="cdlg_${esc(f.id)}" type="${esc(f.type || 'text')}" placeholder="${esc(f.placeholder || '')}" value="${esc(f.value || '')}">${f.removable ? `<label class="confirm-field-rm"><input type="checkbox" id="cdlg_${esc(f.id)}__rm" data-rm-for="cdlg_${esc(f.id)}" aria-label="${esc('Supprimer ' + f.label)}"> Supprimer cette variable</label>` : ''}${hint}</div>`;
    }).join('');
  } else {
    inpBox.hidden = true;
    inpBox.innerHTML = '';
  }
  const btnCancel = document.getElementById('confirmDlgCancel');
  const btnOk = document.getElementById('confirmDlgOk');
  btnCancel.textContent = o.cancelLabel || 'Annuler';
  btnOk.textContent = o.okLabel || 'Confirmer';
  btnOk.classList.toggle('danger', !!o.danger);
  btnOk.classList.toggle('primary', !o.danger);
  if (!dlg.open) dlg.showModal();
  if (Array.isArray(o.inputs) && o.inputs.length) {
    const first = document.getElementById('cdlg_' + o.inputs[0].id);
    if (first) first.focus();
  } else {
    btnCancel.focus();
  }
  return new Promise(resolve => { _confirmResolve = {resolve, inputs: o.inputs || null}; });
}
function finishConfirmDlg(accepted) {
  const dlg = document.getElementById('confirmDlg');
  const pending = _confirmResolve;
  _confirmResolve = null;
  _confirmOnChange = null;
  let val = accepted;
  if (accepted && pending && pending.inputs) {
    val = {};
    pending.inputs.forEach(f => {
      const el = document.getElementById('cdlg_' + f.id);
      val[f.id] = el ? el.value.trim() : '';
      if (f.removable) {
        const rm = document.getElementById('cdlg_' + f.id + '__rm');
        val[f.id + '__rm'] = !!(rm && rm.checked);
      }
    });
  }
  if (dlg && dlg.open) dlg.close();
  restoreFocus();
  if (pending) pending.resolve(val);
}
function confirmDlgOk() {
  finishConfirmDlg(true);
}
function confirmDlgCancel() {
  finishConfirmDlg(false);
}
const _mccFetch = window.fetch.bind(window);

/* Session locale (docs/auth.md §6, lot S1) : le jeton d'amorçage arrive dans le
   FRAGMENT de l'URL — jamais envoyé au serveur, jamais dans Referer, jamais
   dans mcc.log. On l'échange UNE fois contre le cookie `mcc_session` ET un
   secret de session gardé UNIQUEMENT en mémoire (jamais cookie, jamais
   localStorage/sessionStorage) : il repart dans `X-MCC-Session` à chaque appel
   /api/*. Le moteur exige les deux (cookie + secret). Puis on efface le
   fragment : l'URL redevient celle qu'on peut copier sans rien livrer. */
let sessionSecret = '';
let sessionLost = false;
let _updateSessionClosed = false;
const SESSION_LOST_MSG = 'session expirée — rouvre le lien de démarrage (MCP Control)';
async function exchangeSession() {
  let token = '';
  try {
    const m = /[#&]t=([^&\s]+)/.exec(window.location.hash || '');
    if (m) token = decodeURIComponent(m[1]);
  } catch (e) { token = ''; }
  if (!token) return false;
  let ok = false;
  try {
    const r = await _mccFetch('/api/session', {
      method: 'POST',
      headers: {'Content-Type': 'application/json'},
      body: JSON.stringify({token: token})
    });
    const j = await r.json().catch(() => null);
    if (r.ok && j && typeof j.secret === 'string' && j.secret) {
      sessionSecret = j.secret; // mémoire seulement : jamais cookie ni stockage
      ok = true;
    }
  } catch (e) { ok = false; }
  // fragment effacé DANS TOUS LES CAS : le jeton est à usage unique, le garder
  // dans la barre d'adresse ne ferait que l'afficher.
  try { history.replaceState(null, '', window.location.pathname + window.location.search); } catch (e) {}
  return ok;
}
/* Une seule tentative par chargement ; toutes les requêtes /api/* attendent
   son issue (le cookie doit exister avant la première lecture d'état). */
const sessionReady = exchangeSession();

/* MC-C01 : récupération transparente de session appelée par le wrapper Desktop
   (Tauri) au retour du tray, après mise en veille prolongée (> 12h/24h) ou F5.
   Ne fait rien si la session courante est déjà active. */
window.__mccRecoverSession = async function(token) {
  if (!token || (!sessionLost && sessionSecret)) return false;
  try {
    const r = await _mccFetch('/api/session', {
      method: 'POST',
      headers: {'Content-Type': 'application/json'},
      body: JSON.stringify({token: String(token)})
    });
    const j = await r.json().catch(() => null);
    if (r.ok && j && typeof j.secret === 'string' && j.secret) {
      sessionSecret = j.secret;
      sessionLost = false;
      _updateSessionClosed = false;
      setDead(false);
      await load();
      return true;
    }
  } catch (e) {}
  return false;
};

window.fetch = async (url, opts = {}) => {
  const isApi = typeof url === 'string' && url.startsWith('/api/');
  // Hors /api/* : requête transmise TELLE QUELLE. Indispensable pour l'IPC
  // Tauri (POST http://ipc.localhost/…) dont les en-têtes arrivent en objet
  // Headers — les recopier via Object.assign les perdait (Tauri-Invoke-Key
  // absent → 500, plus aucun drag / réduire / agrandir / fermer).
  if (!isApi) return _mccFetch(url, opts);
  await sessionReady;
  // Session perdue : plus AUCUNE requête /api/* ne part (U-9) — sans cela le
  // polleur rejouerait un 401 à chaque cycle. Réponse synthétique locale.
  if (sessionLost) {
    return new Response(JSON.stringify({ok: false, error: SESSION_LOST_MSG}),
      {status: 401, headers: {'Content-Type': 'application/json'}});
  }
  // new Headers() accepte objet simple, tableau ou Headers sans rien perdre.
  const h = new Headers(opts.headers || {});
  const code = accessCode();
  if (code) h.set('X-MCC-Access', code);
  if (sessionSecret) h.set('X-MCC-Session', sessionSecret);
  const r = await _mccFetch(url, Object.assign({}, opts, {headers: h}));
  if (r.status === 401) onUnauthorized();
  return r;
};
/* 401 de session (U-9) : on n'ouvre plus le dialogue de l'ancien code d'accès.
   Un code hérité réellement stocké (bind LAN, lecture seule) garde son dialogue ;
   sinon on annonce « session expirée » UNE fois et on cesse d'appeler /api/*. */
function onUnauthorized() {
  if (_updateRestarting) {
    _updateRestarting = false;
    _updateRestartSawDown = false;
    _updatingNow = false;
    sessionLost = true;
    _updateSessionClosed = true;
    setDead(false);
    renderUpdateProgress({
      active: false,
      phase: 'done',
      version: _updateTargetVer || null,
      bytes_downloaded: 0,
      bytes_total: null,
      percent: 100,
      message: 'Mise \u00e0 jour install\u00e9e \u2014 nouvelle version d\u00e9marr\u00e9e. Recharge ou ouvre la nouvelle fen\u00eatre.',
      error: null,
    });
    toast('Nouvelle version d\u00e9marr\u00e9e', 'ok', 6000);
    return;
  }
  if (accessCode()) { showLogin(); return; }
  if (sessionLost) return;
  sessionLost = true;
  toast(SESSION_LOST_MSG, 'err', 8000);
  setDead(true, SESSION_LOST_MSG);
}
function showLogin() {
  const d = document.getElementById('loginDlg');
  if (d && !d.open) {
    rememberFocus();
    d.showModal();
    const inp = document.getElementById('loginCode');
    if (inp) inp.focus();
  }
}
async function loginSubmit(ev) {
  if (ev && ev.preventDefault) ev.preventDefault();
  const codeEl = document.getElementById('loginCode');
  const code = codeEl ? codeEl.value.trim() : '';
  const msg = document.getElementById('loginMsg');
  try {
    // fetch brut (pas l'intercepteur) : pas de boucle 401 pendant la vérif
    const r = await _mccFetch('/api/state', {headers: code ? {'X-MCC-Access': code} : {}});
    if (r.ok) {
      try { localStorage.setItem('mcc.access', code); } catch (e) {}
      if (msg) msg.textContent = '';
      if (codeEl) codeEl.value = '';
      const d = document.getElementById('loginDlg');
      if (d && d.open) d.close();
      restoreFocus();
      updateLogoutBtn();
      load();
    } else if (msg) {
      msg.textContent = '\u2717 code refus\u00e9 — voir settings.api_access du config.json du serveur';
    }
  } catch (e) {
    if (msg) msg.textContent = '\u2717 erreur r\u00e9seau lors de la v\u00e9rification';
  }
  return false;
}

// « Oublier le code » : rien ne doit rester dans le navigateur après un poste
// partagé ou une rotation de code côté serveur.
function forgetCode() {
  try { localStorage.removeItem('mcc.access'); } catch (e) {}
  const msg = document.getElementById('loginMsg');
  if (msg) msg.textContent = '\u2713 code effac\u00e9 de ce navigateur';
  updateLogoutBtn();
}

// Le bouton de déconnexion n'apparaît que si un code est stocké.
function updateLogoutBtn() {
  const b = document.getElementById('tbLogout');
  if (b) b.hidden = !accessCode();
}
function logout() {
  forgetCode();
  const d = document.getElementById('loginDlg');
  if (d) {
    if (!d.open) { rememberFocus(); d.showModal(); }
    const inp = document.getElementById('loginCode');
    if (inp) inp.focus();
  }
  load();
}

const _sshPollIvs = new Set();
let _sshEditIp = null;
const _sshBusyIps = new Set();
let _sshConfigHosts = null;
function clearSshPolls() {
  for (const iv of _sshPollIvs) clearInterval(iv);
  _sshPollIvs.clear();
}
function trackSshPoll(ticksMax, ms) {
  let ticks = 0;
  const iv = setInterval(async () => {
    ticks++;
    await load();
    const d = document.getElementById('machineDlg');
    if (d && d.open) renderMachines();
    if (ticks >= ticksMax) {
      clearInterval(iv);
      _sshPollIvs.delete(iv);
    }
  }, ms);
  _sshPollIvs.add(iv);
  return iv;
}
(function () {
  const cd = document.getElementById('confirmDlg');
  if (cd) {
    cd.addEventListener('cancel', e => { e.preventDefault(); confirmDlgCancel(); });
    cd.addEventListener('click', e => { if (e.target === cd) confirmDlgCancel(); });
    cd.addEventListener('close', () => { if (_confirmResolve) finishConfirmDlg(false); });
    cd.addEventListener('change', e => { if (_confirmOnChange) _confirmOnChange(e, cd); });
    cd.addEventListener('keydown', e => {
      if (e.key === 'Enter' && e.target && e.target.tagName === 'INPUT' && e.target.closest('#confirmDlgInputs')) {
        e.preventDefault();
        confirmDlgOk();
      }
    });
  }
  const ld = document.getElementById('loginDlg');
  if (ld) {
    ld.addEventListener('cancel', e => {
      e.preventDefault();
      const inp = document.getElementById('loginCode');
      if (inp) inp.focus();
    });
  }
  const wireBasicDlg = id => {
    const d = document.getElementById(id);
    if (!d) return;
    d.addEventListener('cancel', e => { e.preventDefault(); d.close(); restoreFocus(); });
    d.addEventListener('click', e => { if (e.target === d) { d.close(); restoreFocus(); } });
    if (id === 'machineDlg') {
      d.addEventListener('close', () => {
        clearSshPolls();
        sshEditCancel(true);
      });
    }
  };
  wireBasicDlg('dlg');
  wireBasicDlg('storeDlg');
  wireBasicDlg('machineDlg');
})();

let state = null;
let selectedId = null;
let detailCache = null;
let detailTab = 'outils';
// Échappement HTML de TOUT texte venu d'un client. Les caractères de
// contrôle (C0 et DEL) sont retirés : un libellé hostile ne doit ni sortir de
// son contexte ni injecter de séquence de terminal (lot M3).
const esc = s => String(s ?? '').replace(/[&<>"']/g, c => ({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c])).replace(/[\u0000-\u001f\u007f]/g, '');
// Variante multi-lignes pour <pre> et <textarea> : préserve \n et \t tout en
// neutralisant tout caractère de contrôle résiduel et toute balise HTML.
const escPre = s => String(s ?? '').replace(/\r\n?/g, '\n').replace(/[&<>"']/g, c => ({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c])).replace(/[\u0000-\u0008\u000b-\u001f\u007f]/g, '');
let overviewFilter = null; // filtre de tuile d'accueil : 'up' = ne montrer que les UP

/* ===== Icônes =============================================================
   Un seul jeu SVG inline (trait 1.5, couleur courante, zéro emoji) : rendu
   identique quelle que soit la version d'Windows et alignement typographique
   propre dans une interface monochrome. Chaque icône est inlinée par ic() —
   pas de référence à un symbole (guillemet-double suivi de dièse interdit
   dans la raw string Rust qui embarque cette page), attributs en simples
   quotes comme le reste des SVG de la page. */
const ICONS = {
  search: "<circle cx='11' cy='11' r='7'/><path d='m21 21-4.3-4.3'/>",
  globe: "<circle cx='12' cy='12' r='8.5'/><path d='M3.5 12h17M12 3.5c2.4 2.4 3.8 5.3 3.8 8.5s-1.4 6.1-3.8 8.5c-2.4-2.4-3.8-5.3-3.8-8.5s1.4-6.1 3.8-8.5Z'/>",
  monitor: "<rect x='2.5' y='4' width='19' height='13' rx='2'/><path d='M8 21h8M12 17v4'/>",
  cart: "<circle cx='9' cy='20' r='1.4'/><circle cx='17' cy='20' r='1.4'/><path d='M2.5 3.5h2.2l2.5 11.5h10.3l2-8H6'/>",
  gear: "<circle cx='12' cy='12' r='3.1'/><path d='M12 2.8v2.6M12 18.6v2.6M2.8 12h2.6M18.6 12h2.6M5.5 5.5l1.9 1.9M16.6 16.6l1.9 1.9M18.5 5.5l-1.9 1.9M7.4 16.6l-1.9 1.9'/>",
  refresh: "<path d='M21 12a9 9 0 1 1-2.6-6.4L21 8'/><path d='M21 3v5h-5'/>",
  power: "<path d='M18.4 6.6a9 9 0 1 1-12.8 0'/><path d='M12 2.5V12'/>",
  lock: "<rect x='4.5' y='10.5' width='15' height='10' rx='2'/><path d='M8 10.5V7a4 4 0 0 1 8 0v3.5'/>",
  zap: "<path d='M13 2.5 4.5 13.5H11l-1 8 8.5-11H12l1-8Z'/>",
  star: "<path d='m12 3.6 2.5 5.1 5.7.8-4.1 4 1 5.6L12 16.4l-5.1 2.7 1-5.6-4.1-4 5.7-.8Z'/>",
  eye: "<path d='M2.5 12S6 5.5 12 5.5 21.5 12 21.5 12 18 18.5 12 18.5 2.5 12 2.5 12Z'/><circle cx='12' cy='12' r='3'/>",
  eyeOff: "<path d='M4 4l16 16'/><path d='M10.3 5.7a9.8 9.8 0 0 1 1.7-.2c6 0 9.5 6.5 9.5 6.5a17.6 17.6 0 0 1-3 3.8M6.7 6.7C4.1 8.4 2.5 12 2.5 12S6 18.5 12 18.5c1.3 0 2.5-.3 3.6-.8'/><path d='M9.9 9.9a3 3 0 0 0 4.2 4.2'/>",
  play: "<path d='M7 4.5 19 12 7 19.5Z'/>",
  stop: "<rect x='6' y='6' width='12' height='12' rx='1.5'/>",
  pause: "<path d='M9 5v14M15 5v14'/>",
  trash: "<path d='M3.5 6h17M8.5 6V4.5A1.5 1.5 0 0 1 10 3h4a1.5 1.5 0 0 1 1.5 1.5V6M19 6l-.8 13a2 2 0 0 1-2 1.9H7.8a2 2 0 0 1-2-1.9L5 6'/><path d='M10 10.5v6M14 10.5v6'/>",
  copy: "<rect x='9' y='9' width='12' height='12' rx='2'/><path d='M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1'/>",
  tag: "<path d='m3 11 8-8h9v9l-8.5 8.5a2 2 0 0 1-2.8 0L3 13.8a2 2 0 0 1 0-2.8Z'/><circle cx='16.5' cy='7.5' r='1.3'/>",
  link: "<path d='M10 13a5 5 0 0 0 7.5.5l3-3a5 5 0 0 0-7-7l-1.7 1.7'/><path d='M14 11a5 5 0 0 0-7.5-.5l-3 3a5 5 0 0 0 7 7l1.7-1.7'/>",
  terminal: "<path d='m4 17 6-5-6-5'/><path d='M12 19h8'/>",
  folder: "<path d='M3.5 7A1.5 1.5 0 0 1 5 5.5h4.2l1.8 2h9A1.5 1.5 0 0 1 21.5 9v8a1.5 1.5 0 0 1-1.5 1.5H5A1.5 1.5 0 0 1 3.5 17Z'/>",
  external: "<path d='M14 4h6v6M20 4l-9 9'/><path d='M19 14v5a1.5 1.5 0 0 1-1.5 1.5h-12A1.5 1.5 0 0 1 4 19V7.5A1.5 1.5 0 0 1 5.5 6H10'/>",
  activity: "<path d='M22 12h-4l-3 8L9 4l-3 8H2'/>",
  check: "<path d='m4.5 12.5 5 5L19.5 7'/>",
  x: "<path d='m6 6 12 12M18 6 6 18'/>",
  bell: "<path d='M6 9a6 6 0 0 1 12 0c0 5 2 6.5 2 6.5H4S6 14 6 9Z'/><path d='M10 19.5a2.2 2.2 0 0 0 4 0'/>",
  upload: "<path d='M12 15.5V4m0 0L7.5 8.5M12 4l4.5 4.5'/><path d='M4 16.5V19a1.5 1.5 0 0 0 1.5 1.5h13A1.5 1.5 0 0 0 20 19v-2.5'/>",
  download: "<path d='M12 4v11.5m0 0L7.5 11M12 15.5l4.5-4.5'/><path d='M4 16.5V19a1.5 1.5 0 0 0 1.5 1.5h13A1.5 1.5 0 0 0 20 19v-2.5'/>",
  warn: "<path d='M12 3.5 2.5 20h19L12 3.5Z'/><path d='M12 10v4.5M12 17.1v.1'/>",
  shield: "<path d='M12 3 4.5 6v5.5c0 4.4 3.1 8.3 7.5 9.5 4.4-1.2 7.5-5.1 7.5-9.5V6L12 3Z'/><path d='m8.8 11.8 2.2 2.2 4.2-4.4'/>",
  save: "<path d='M5 3.5h11L20.5 8v11a1.5 1.5 0 0 1-1.5 1.5H5A1.5 1.5 0 0 1 3.5 19V5A1.5 1.5 0 0 1 5 3.5Z'/><path d='M8 3.5V8h7V3.5M7.5 20.5v-6h9v6'/>",
};
const ic = n => `<svg class='ic' viewBox='0 0 24 24' aria-hidden='true'>${ICONS[n] || ''}</svg>`;

