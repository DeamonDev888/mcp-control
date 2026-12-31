/* ===== Santé moteur : bandeau « injoignable » + compteurs grisés =====
   Chaque échec du poll compte ; dès 2 échecs consécutifs le bandeau apparaît
   et les compteurs se grisent — des chiffres périmés ne passent plus pour à
   jour sans signal (audit 04 #3 : catch vide). Premier chargement jamais
   réussi : même bandeau, libellé « nouvel essai » (audit 04 #2). Le retour
   est automatique : le premier état reçu lève bandeau et grisage. */
let pollFails = 0;
const DEAD_BOOT_MSG = 'moteur injoignable, nouvel essai…';
const DEAD_MSG = 'moteur injoignable';
let _lastSelectedSrvSig = '';
let _lastAccessRevision = null;
let _stateEtag = null;
let _detailEtag = null;
let _detailEtagId = null;
let _sigServers = '';
let _sigPeers = '';
let _sigAnn = '';
let _sigLog = '';
let _sigOverview = '';
let _sigDetail = '';
let _sigAccess = '';
const setHidden = (el, h) => { if (el && el.hidden !== !!h) el.hidden = !!h; };
const setText = (el, txt) => { const s = String(txt ?? ''); if (el && el.textContent !== s) el.textContent = s; };

function setDead(on, msg) {
  const b = document.getElementById('deadBanner');
  if (b) {
    setHidden(b, !on);
    if (on) setText(b, msg);
  }
  if (document.body.classList.contains('dead') !== !!on) {
    document.body.classList.toggle('dead', on);
  }
  // boot jamais réussi : la zone principale est vide — y porter le message,
  // render() l'écrasera à la reprise.
  const c = document.getElementById('content');
  if (on && !state && c && !c.querySelector('.dash-head,.d-head,.engine-wait')) {
    c.innerHTML = '<h1 class="sr-only">MCP Control</h1><div class="engine-wait">' + esc(msg) + '</div>';
  }
}
let _detailReqSeq = 0;
async function load() {
  if (document.hidden) return; // fenêtre masquée (tray) : polling suspendu — CPU/mémoire au repos
  try {
    const stOpts = (state && _stateEtag) ? {headers: {'If-None-Match': _stateEtag}} : {};
    const r = await fetch('/api/state', stOpts);
    if (r.status === 304) {
      pollFails = 0;
      setDead(false);
      if (_updateRestarting && _updateRestartSawDown) {
        _updateRestarting = false;
        _updateRestartSawDown = false;
        _updatingNow = false;
        toast('Nouvelle version d\u00e9marr\u00e9e \u2014 rechargement\u2026', 'ok');
        setTimeout(() => location.reload(), 400);
        return;
      }
      armPolling();
    } else {
      // Un 401 (session expirée) n'est pas un état : ne jamais le rendre.
      if (!r.ok) throw new Error('HTTP ' + r.status);
      _stateEtag = r.headers.get('ETag') || null;
      state = await r.json();
      pollFails = 0;
      setDead(false);
      if (selectedId && !state.servers.find(s => s.id === selectedId)) {
        selectedId = null; detailCache = null; _lastSelectedSrvSig = ''; _detailEtag = null; _detailEtagId = null; _sigOverview = '';
      }
      render();
      announceSshEngines();
      if (!_storeVersionsFetched) {
        _storeVersionsFetched = true;
        const hasStoreSrv = (state.servers || []).some(s => s.id && s.id.startsWith('store-'));
        const verUrl = hasStoreSrv ? '/api/store-versions?installed=1' : '/api/store-versions';
        fetch(verUrl).then(rv => rv.ok ? rv.json() : null).then(v => {
          if (!v) return;
          storeVersions = Object.assign(storeVersions || {}, v);
          renderServers();
          if (activeView === 'swarm' && typeof renderSwarmView === 'function') renderSwarmView(true);
          if (selectedId && detailCache) renderDetail();
          const sd = document.getElementById('storeDlg');
          if (sd && sd.open) renderStoreItems();
        }).catch(() => {});
      }
      if (_updateRestarting && (_updateRestartSawDown || (state && state.update_status && state.update_status.phase === 'idle'))) {
        _updateRestarting = false;
        _updateRestartSawDown = false;
        _updatingNow = false;
        toast('Nouvelle version d\u00e9marr\u00e9e \u2014 rechargement\u2026', 'ok');
        setTimeout(() => location.reload(), 400);
        return;
      }
      const rev = state && state.access ? state.access.revision : null;
      if (rev !== _lastAccessRevision) {
        _lastAccessRevision = rev;
        const ad = document.getElementById('accessDlg');
        if (ad && ad.open) refreshAccess();
      }
    }
    if (selectedId && state) {
      const targetId = selectedId;
      const needFreshDetail = !detailCache || detailCache.id !== targetId || _detailEtagId !== targetId;
      if (needFreshDetail) {
        _detailEtag = null;
        _detailEtagId = targetId;
      }
      const srvSummary = state.servers.find(s => s.id === targetId);
      const srvSig = JSON.stringify(srvSummary || null);
      if (needFreshDetail || srvSig !== _lastSelectedSrvSig) {
        _lastSelectedSrvSig = srvSig;
        const reqSeq = ++_detailReqSeq;
        const dOpts = (!needFreshDetail && _detailEtag) ? {headers: {'If-None-Match': _detailEtag}} : {};
        const r2 = await fetch('/api/detail?id=' + encodeURIComponent(targetId), dOpts);
        if (reqSeq !== _detailReqSeq || selectedId !== targetId) return;
        if (r2.status === 304) return;
        if (r2.ok) {
          _detailEtag = r2.headers.get('ETag') || null;
          detailCache = await r2.json();
          if (reqSeq === _detailReqSeq && selectedId === targetId) renderDetail();
          if (needFreshDetail && detailCache && detailCache.swarm_kind === 'resident' && typeof swarmOnDetailTab === 'function') {
            swarmOnDetailTab(detailTab, detailCache);
          }
        }
      }
    }
  } catch(e) {
    if (sessionLost) {
      if (!_updateSessionClosed) setDead(true, SESSION_LOST_MSG);
      return;
    }
    if (_updateRestarting) {
      _updateRestartSawDown = true;
      setDead(false);
      renderUpdateProgress({
        active: true,
        phase: 'restarting',
        version: _updateTargetVer || null,
        bytes_downloaded: 0,
        bytes_total: null,
        percent: 100,
        message: 'Red\u00e9marrage vers la nouvelle version \u2014 reconnexion en cours\u2026',
        error: null,
      });
      scheduleNext(1000);
      return;
    }
    if (document.getElementById('loginDlg')?.open) return;
    pollFails++;
    if (state === null) setDead(true, DEAD_BOOT_MSG);
    else if (pollFails >= 2) setDead(true, DEAD_MSG);
    scheduleNext(POLL_RETRY_MS);
  }
}

function render() {
  if (!state) return;
  const s = state.stats;
  const nw = document.getElementById('netWarn');
  if (nw) {
    const off = state.lan_ok === false;
    setHidden(nw, !off);
    if (off && !nw.innerHTML) nw.innerHTML = ic('warn') + '<span>R&eacute;seau local injoignable</span>';
  }
  setText(document.getElementById('stUp'), s.up);
  setText(document.getElementById('stTotal'), s.total);
  setText(document.getElementById('stTools'), s.tools);
  armPolling();
  const au = document.getElementById('stAuto');
  if (au) {
    const autoKey = state.autostart ? '1' : '0';
    if (au.dataset.stateKey !== autoKey) {
      au.dataset.stateKey = autoKey;
      au.innerHTML = ic('power') + '<span>Auto-boot ' + (state.autostart ? 'ON' : 'OFF') + '</span>';
      au.setAttribute('aria-checked', state.autostart ? 'true' : 'false');
      au.classList.toggle('auto-on', !!state.autostart);
      au.classList.toggle('auto-off', !state.autostart);
    }
  }
  const upd = document.getElementById('stUpdate');
  const uSt = state.update_status || null;
  if (upd) {
    if (uSt && uSt.active) {
      setHidden(upd, false);
      const pct = (uSt.phase === 'downloading' && typeof uSt.percent === 'number')
        ? (' ' + uSt.percent + '%') : '';
      const phaseTxt = uSt.phase === 'restarting' ? 'Red\u00e9marrage\u2026'
        : uSt.phase === 'verifying_sha256' ? 'V\u00e9rif SHA-256\u2026'
        : uSt.phase === 'installing' ? 'Installation\u2026'
        : 'Mise \u00e0 jour' + pct + '\u2026';
      delete upd.dataset.ver;
      upd.innerHTML = ic('download') + '<span class="tb-lbl">' + esc(phaseTxt) + '</span>';
      upd.title = updatePhaseLabel(uSt) || 'Mise \u00e0 jour en cours';
    } else if (state.update_available && state.latest_version) {
      setHidden(upd, false);
      if (upd.dataset.ver !== String(state.latest_version)) {
        upd.dataset.ver = String(state.latest_version);
        upd.innerHTML = ic('download') + '<span class="tb-lbl">Mise &agrave; jour v' + esc(String(state.latest_version)) + '</span>';
        upd.title = 'Mettre à jour vers v' + state.latest_version + ' (installée : v' + MCC_VERSION
          + ') — clic : téléchargement et installation directe';
      }
    } else setHidden(upd, true);
  }
  renderUpdateProgress(uSt);
  renderServers();
  renderPeers();
  syncAnnouncements();
  renderLog();
  accessBadge();
  if (typeof updateSwarmBadge === 'function') updateSwarmBadge();
  if (typeof updateSwarmTopbarActive === 'function') updateSwarmTopbarActive();
  if (activeView === 'swarm' && typeof renderSwarmView === 'function') renderSwarmView(true);
  if (!selectedId && activeView !== 'swarm') renderOverview();
}

/* ===== Annonces LiteMCP détectées, non suivies (lot S4 pt 2) =====
   Lecture seule : jamais d'adoption silencieuse. L'opérateur clique « Suivre »
   pour ajouter explicitement le serveur HTTP à sa configuration. */
let unfollowedAnnouncements = [];
let lastAnnCount = -1;
async function syncAnnouncements() {
  const count = (state && Number.isFinite(state.announcements_count)) ? state.announcements_count : 0;
  if (count === 0) {
    lastAnnCount = 0;
    if (unfollowedAnnouncements.length) {
      unfollowedAnnouncements = [];
      renderAnnouncements();
      if (!selectedId && activeView !== 'swarm') renderOverview();
    } else {
      renderAnnouncements();
    }
    return;
  }
  if (count === lastAnnCount) {
    renderAnnouncements();
    return;
  }
  lastAnnCount = count;
  const j = await postAction({action: 'litemcp_announcements'}, {quiet: true});
  if (j && j.ok && Array.isArray(j.announcements)) {
    unfollowedAnnouncements = j.announcements.filter(a => a && a.followed === false);
  } else {
    unfollowedAnnouncements = [];
  }
  renderAnnouncements();
  if (!selectedId && activeView !== 'swarm') renderOverview();
}
function renderAnnouncements() {
  const sec = document.getElementById('annSec');
  const box = document.getElementById('annList');
  if (!sec || !box) return;
  const scoped = unfollowedAnnouncements.filter(a =>
    explorerTab === 'swarm' ? Boolean(a.swarm_kind) : !a.swarm_kind
  );
  const sig = JSON.stringify([explorerTab, scoped]);
  if (sig === _sigAnn) return;
  _sigAnn = sig;
  if (!scoped.length) {
    setHidden(sec, true);
    box.innerHTML = '';
    return;
  }
  setHidden(sec, false);
  box.innerHTML = scoped.map(a => {
    const portTxt = a.port ? `:${esc(a.port)}` : 'port inconnu';
    const verTxt = a.version ? ` &middot; v${esc(a.version)}` : '';
    const btn = a.port
      ? `<button class="primary" data-act="follow-ann" data-name="${esc(a.name)}" data-port="${esc(a.port)}" title="Ajouter explicitement ce serveur LiteMCP &agrave; la liste suivie">${ic('check')} Suivre</button>`
      : '';
    return `<div class="ann-row">
      <div class="l1"><span class="dot PORT-ONLY"></span><span class="nm">${esc(a.name)}</span><span class="tag litemcp">LiteMCP</span></div>
      <div class="l2">127.0.0.1${portTxt}${verTxt} &mdash; d&eacute;tect&eacute;, non suivi</div>
      ${btn}
    </div>`;
  }).join('');
}
async function followAnnouncement(name, port) {
  const p = +port;
  if (!p) { toast('Port d\u2019annonce manquant', 'err'); return; }
  const j = await postAction({action: 'add', transport: 'http', label: name || ('litemcp-' + p), port: p, path: '/mcp'});
  if (j && j.ok) {
    toast('Serveur \u00ab ' + (name || p) + ' \u00bb ajout\u00e9 \u00e0 la supervision', 'ok');
    lastAnnCount = -1;
    await act('refresh', j.id);
  }
}

