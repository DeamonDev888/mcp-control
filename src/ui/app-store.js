/* ===== Boutique MCP (porté de Hermes mcp-import.ts / connectors-directory) ===== */
let storeItems = null;
let storeLogos = null;
let storeVersions = null;
let _storeVersionsFetched = false;
let storeCat = 'Tout';
function fmtStoreVer(v) {
  const s = String(v || '').trim();
  if (!s) return '';
  return /^v/i.test(s) ? s : 'v' + s;
}
let _storeUpdatingAll = false;
function refreshStoreUpdSummary() {
  const cntEl = document.getElementById('sStoreUpdCount');
  const msgEl = document.getElementById('storeUpdMsg');
  const progRow = document.getElementById('storeUpdProgRow');
  if (progRow && !_storeUpdatingAll) setHidden(progRow, true);
  if (!cntEl || !state) return;
  const srvs = (state.servers || []).filter(s => resolveStoreId(s));
  const outdated = srvs.filter(s => srvUpdateInfo(s).hasUpdate);
  if (outdated.length > 0) {
    cntEl.textContent = outdated.length + ' MAJ';
    if (msgEl && !_storeUpdatingAll) {
      msgEl.textContent = outdated.length + ' serveur' + (outdated.length > 1 ? 's' : '') + ' de la boutique ' + (outdated.length > 1 ? 'ont' : 'a') + ' une mise \u00e0 jour disponible.';
      msgEl.classList.remove('tone-ok');
      msgEl.classList.add('tone-warn');
    }
  } else {
    cntEl.textContent = srvs.length ? '\u00c0 jour' : '\u2014';
    if (msgEl && !_storeUpdatingAll) {
      msgEl.textContent = 'Actualise les versions en ligne (npm, PyPI, GitHub) et met \u00e0 jour tous les serveurs de la boutique install\u00e9s.';
      msgEl.classList.remove('tone-warn', 'tone-ok');
    }
  }
}
async function updateAllStoreServers(btn) {
  if (_storeUpdatingAll) return;
  _storeUpdatingAll = true;
  const b = btn || document.getElementById('btnStoreUpdAll');
  const origHtml = b ? b.innerHTML : '';
  const cntEl = document.getElementById('sStoreUpdCount');
  const msgEl = document.getElementById('storeUpdMsg');
  const progRow = document.getElementById('storeUpdProgRow');
  const progPhase = document.getElementById('storeUpdProgPhase');
  const progMeta = document.getElementById('storeUpdProgMeta');
  const progBar = document.getElementById('storeUpdProgBar');
  if (b) {
    b.disabled = true;
    b.innerHTML = '<span class="spin">' + ic('refresh') + '</span> Mise \u00e0 jour\u2026';
  }
  if (progRow) setHidden(progRow, false);
  if (progPhase) progPhase.textContent = 'V\u00e9rification des derni\u00e8res versions (npm, PyPI, GitHub)\u2026';
  if (progMeta) progMeta.textContent = '';
  if (progBar) { progBar.removeAttribute('value'); progBar.max = 100; }
  try {
    const r = await fetch('/api/store-versions?refresh=1');
    if (!r.ok) throw new Error('HTTP ' + r.status);
    const v = await r.json();
    if (v && typeof v === 'object') {
      storeVersions = Object.assign(storeVersions || {}, v);
    }
    const catCount = storeVersions ? Object.keys(storeVersions).length : 0;
    const targets = ((state && state.servers) || [])
      .map(s => ({ srv: s, u: srvUpdateInfo(s) }))
      .filter(x => x.u.storeId && x.u.hasUpdate);
    if (!targets.length) {
      if (cntEl) cntEl.textContent = '\u00c0 jour';
      if (msgEl) {
        msgEl.textContent = 'Catalogue actualis\u00e9 (' + catCount + ' serveurs) \u2014 tous les serveurs de la boutique install\u00e9s sont d\u00e9j\u00e0 \u00e0 jour.';
        msgEl.classList.remove('tone-warn');
        msgEl.classList.add('tone-ok');
      }
      if (progRow) setHidden(progRow, true);
      renderStoreItems();
      renderServers();
      if (activeView === 'swarm' && typeof renderSwarmView === 'function') renderSwarmView(true);
      toast('Boutique actualis\u00e9e \u2014 tout est d\u00e9j\u00e0 \u00e0 jour', 'ok', 3200);
      return;
    }
    if (cntEl) cntEl.textContent = targets.length + ' MAJ';
    if (progBar) { progBar.max = targets.length; progBar.value = 0; }
    let okCount = 0;
    const failed = [];
    for (let i = 0; i < targets.length; i++) {
      const { srv, u } = targets[i];
      const nm = srv.label || u.storeId;
      if (progPhase) {
        progPhase.textContent = 'Mise \u00e0 jour de ' + nm + ' (' + fmtStoreVer(u.currentVer) + ' \u2192 ' + fmtStoreVer(u.latestVer) + ')' + (u.host !== 'local' ? ' sur ' + u.host : '') + '\u2026';
      }
      if (progMeta) progMeta.textContent = (i + 1) + '/' + targets.length;
      const body = { action: 'update_store', id: u.storeId };
      if (u.host !== 'local') body.host = u.host;
      if (srv.id) body.server_id = srv.id;
      const j = await postAction(body, { quiet: true });
      if (j && j.ok) {
        okCount++;
        if (j.version) {
          if (!storeVersions) storeVersions = {};
          storeVersions[u.storeId] = j.version;
        }
      } else {
        failed.push(nm + (j && j.error ? ' (' + j.error + ')' : ''));
      }
      if (progBar) progBar.value = i + 1;
    }
    _sigServers = '';
    _sigDetail = '';
    _detailEtag = null;
    await load();
    renderStoreItems();
    renderServers();
    if (activeView === 'swarm' && typeof renderSwarmView === 'function') renderSwarmView(true);
    if (selectedId && detailCache) renderDetail();
    if (failed.length === 0) {
      if (cntEl) cntEl.textContent = '\u00c0 jour';
      if (msgEl) {
        msgEl.textContent = 'Boutique mise \u00e0 jour : ' + okCount + ' serveur' + (okCount > 1 ? 's' : '') + ' actualis\u00e9' + (okCount > 1 ? 's' : '') + ' (' + catCount + ' v\u00e9rifi\u00e9s).';
        msgEl.classList.remove('tone-warn');
        msgEl.classList.add('tone-ok');
      }
      toast('Boutique mise \u00e0 jour (' + okCount + ' serveur' + (okCount > 1 ? 's' : '') + ')', 'ok', 3500);
    } else {
      if (cntEl) cntEl.textContent = failed.length + ' \u00e9chec' + (failed.length > 1 ? 's' : '');
      if (msgEl) {
        msgEl.textContent = okCount + ' mis \u00e0 jour, ' + failed.length + ' \u00e9chec' + (failed.length > 1 ? 's' : '') + ' : ' + failed.slice(0, 3).join(', ') + (failed.length > 3 ? '\u2026' : '');
        msgEl.classList.remove('tone-ok');
        msgEl.classList.add('tone-warn');
      }
      toast(okCount + ' mis \u00e0 jour, ' + failed.length + ' \u00e9chec' + plS(failed.length), 'err', 4500);
    }
  } catch (e) {
    if (msgEl) {
      msgEl.textContent = 'Impossible de mettre \u00e0 jour la boutique : ' + (e && e.message ? e.message : 'erreur r\u00e9seau');
      msgEl.classList.remove('tone-ok');
      msgEl.classList.add('tone-warn');
    }
    toast('Mise \u00e0 jour de la boutique impossible', 'err', 3500);
  } finally {
    _storeUpdatingAll = false;
    if (b) {
      b.disabled = false;
      b.innerHTML = origHtml || (ic('download') + ' Mettre \u00e0 jour la boutique');
    }
    if (progRow) setHidden(progRow, true);
  }
}
let _harnessesUpdatingAll = false;
function refreshHarnessesUpdSummary() {
  const cntEl = document.getElementById('sHarnessesUpdCount');
  const msgEl = document.getElementById('harnessesUpdMsg');
  const progRow = document.getElementById('harnessesUpdProgRow');
  if (progRow && !_harnessesUpdatingAll) setHidden(progRow, true);
  if (!cntEl) return;
  const ids = ['hermes', 'antigravity', 'claude', 'autoclaw', 'opencode', 'grokbot'];
  const hosts = (typeof swarmHarnessHosts === 'function')
    ? swarmHarnessHosts()
    : [{ id: 'local', label: 'Cette machine', isRemote: false }];
  let avail = 0;
  let known = 0;
  if (typeof swarmHarnessMetaFor === 'function') {
    for (const h of hosts) {
      for (const id of ids) {
        const m = swarmHarnessMetaFor(id, h.id) || {};
        if (m.installed !== undefined) known++;
        if (m.installed !== false && m.update_available) avail++;
      }
    }
  }
  if (avail > 0) {
    cntEl.textContent = avail + ' MAJ';
    if (msgEl && !_harnessesUpdatingAll) {
      msgEl.textContent = avail + ' harnais Swarm Control ' + (avail > 1 ? 'ont' : 'a') + ' une mise \u00e0 jour disponible.';
      msgEl.classList.remove('tone-ok');
      msgEl.classList.add('tone-warn');
    }
  } else {
    cntEl.textContent = known > 0 ? '\u00c0 jour' : '\u2014';
    if (msgEl && !_harnessesUpdatingAll) {
      msgEl.textContent = 'V\u00e9rifie et met \u00e0 jour tous les moteurs IA install\u00e9s (Hermes, Claude, Antigravity, Zcode, OpenCode, Grokbot) en local et sur vos machines SSH.';
      msgEl.classList.remove('tone-warn', 'tone-ok');
    }
  }
}
async function updateAllSwarmHarnesses(btn) {
  if (_harnessesUpdatingAll) return;
  _harnessesUpdatingAll = true;
  const b = btn || document.getElementById('btnHarnessesUpdAll');
  const origHtml = b ? b.innerHTML : '';
  const cntEl = document.getElementById('sHarnessesUpdCount');
  const msgEl = document.getElementById('harnessesUpdMsg');
  const progRow = document.getElementById('harnessesUpdProgRow');
  const progPhase = document.getElementById('harnessesUpdProgPhase');
  const progMeta = document.getElementById('harnessesUpdProgMeta');
  const progBar = document.getElementById('harnessesUpdProgBar');
  if (b) {
    b.disabled = true;
    b.innerHTML = '<span class="spin">' + ic('refresh') + '</span> Mise \u00e0 jour\u2026';
  }
  if (progRow) setHidden(progRow, false);
  if (progBar) { progBar.removeAttribute('value'); progBar.max = 100; }
  const hosts = (typeof swarmHarnessHosts === 'function')
    ? swarmHarnessHosts()
    : [{ id: 'local', label: 'Cette machine', isRemote: false }];
  const targets = [];
  const checkErrors = [];
  try {
    for (let hi = 0; hi < hosts.length; hi++) {
      const h = hosts[hi];
      if (progPhase) {
        progPhase.textContent = 'V\u00e9rification des harnais sur ' + (h.label || h.id) + '\u2026';
      }
      if (progMeta) progMeta.textContent = hosts.length > 1 ? ((hi + 1) + '/' + hosts.length) : '';
      const payload = { action: 'swarm_harness_action', op: 'check_update', harness: 'all' };
      if (h.id !== 'local') payload.host = h.id;
      const j = await postAction(payload, { quiet: true });
      if (j && j.ok) {
        if (typeof swarmApplyHarnessPayload === 'function') swarmApplyHarnessPayload(j, h.id);
        const res = j.results || {};
        for (const [harness, info] of Object.entries(res)) {
          if (harness === 'autoclaw') continue;
          const meta = (j[harness] && typeof j[harness] === 'object') ? j[harness] : {};
          if (meta.installed === false) continue;
          if (info && info.update_available) {
            targets.push({
              host: h.id,
              hostLabel: h.label || h.id,
              harness,
              currentVer: info.current_version || meta.version || '',
              latestVer: info.latest_version || meta.latest_version || '',
            });
          }
        }
      } else {
        checkErrors.push((h.label || h.id) + (j && j.error ? ' (' + j.error + ')' : ''));
      }
    }
    if (!targets.length) {
      if (cntEl) cntEl.textContent = checkErrors.length ? (checkErrors.length + ' erreur') : '\u00c0 jour';
      if (msgEl) {
        msgEl.textContent = checkErrors.length
          ? 'Tous les harnais joignables sont \u00e0 jour (injoignables : ' + checkErrors.join(', ') + ').'
          : 'Tous les harnais Swarm Control install\u00e9s (' + hosts.length + ' machine' + (hosts.length > 1 ? 's' : '') + ') sont d\u00e9j\u00e0 \u00e0 jour.';
        msgEl.classList.remove(checkErrors.length ? 'tone-ok' : 'tone-warn');
        msgEl.classList.add(checkErrors.length ? 'tone-warn' : 'tone-ok');
      }
      if (activeView === 'swarm' && typeof renderSwarmView === 'function') renderSwarmView(false);
      toast(checkErrors.length ? 'Harnais v\u00e9rifi\u00e9s (h\u00f4tes injoignables)' : 'Tous les harnais sont d\u00e9j\u00e0 \u00e0 jour', checkErrors.length ? 'err' : 'ok', 3200);
      return;
    }
    if (cntEl) cntEl.textContent = targets.length + ' MAJ';
    if (progBar) { progBar.max = targets.length; progBar.value = 0; }
    let okCount = 0;
    const failed = [];
    for (let i = 0; i < targets.length; i++) {
      const t = targets[i];
      const verTxt = (t.currentVer && t.latestVer)
        ? (' (' + fmtStoreVer(t.currentVer) + ' \u2192 ' + fmtStoreVer(t.latestVer) + ')')
        : (t.latestVer ? (' (' + fmtStoreVer(t.latestVer) + ')') : '');
      if (progPhase) {
        progPhase.textContent = 'Mise \u00e0 jour de ' + t.harness + verTxt + (t.host !== 'local' ? ' sur ' + t.hostLabel : '') + '\u2026';
      }
      if (progMeta) progMeta.textContent = (i + 1) + '/' + targets.length;
      const payload = { action: 'swarm_harness_action', op: 'update', harness: t.harness };
      if (t.host !== 'local') payload.host = t.host;
      const j = await postAction(payload, { quiet: true });
      if (j && j.ok) {
        if (typeof swarmApplyHarnessPayload === 'function') swarmApplyHarnessPayload(j, t.host);
        okCount++;
      } else {
        failed.push(t.harness + (t.host !== 'local' ? '@' + t.hostLabel : '') + (j && j.error ? ' (' + j.error + ')' : ''));
      }
      if (progBar) progBar.value = i + 1;
    }
    if (activeView === 'swarm' && typeof renderSwarmView === 'function') renderSwarmView(false);
    if (failed.length === 0) {
      if (cntEl) cntEl.textContent = '\u00c0 jour';
      if (msgEl) {
        msgEl.textContent = 'Harnais mis \u00e0 jour : ' + okCount + ' moteur' + (okCount > 1 ? 's' : '') + ' IA actualis\u00e9' + (okCount > 1 ? 's' : '') + '.';
        msgEl.classList.remove('tone-warn');
        msgEl.classList.add('tone-ok');
      }
      toast('Harnais Swarm mis \u00e0 jour (' + okCount + ')', 'ok', 3500);
    } else {
      if (cntEl) cntEl.textContent = failed.length + ' \u00e9chec' + (failed.length > 1 ? 's' : '');
      if (msgEl) {
        msgEl.textContent = okCount + ' mis \u00e0 jour, ' + failed.length + ' \u00e9chec' + (failed.length > 1 ? 's' : '') + ' : ' + failed.slice(0, 3).join(', ') + (failed.length > 3 ? '\u2026' : '');
        msgEl.classList.remove('tone-ok');
        msgEl.classList.add('tone-warn');
      }
      toast(okCount + ' harnais mis \u00e0 jour, ' + failed.length + ' \u00e9chec' + plS(failed.length), 'err', 4500);
    }
  } catch (e) {
    if (msgEl) {
      msgEl.textContent = 'Impossible de mettre \u00e0 jour les harnais : ' + (e && e.message ? e.message : 'erreur');
      msgEl.classList.remove('tone-ok');
      msgEl.classList.add('tone-warn');
    }
    toast('Mise \u00e0 jour des harnais impossible', 'err', 3500);
  } finally {
    _harnessesUpdatingAll = false;
    if (b) {
      b.disabled = false;
      b.innerHTML = origHtml || (ic('download') + ' Mettre \u00e0 jour les harnais');
    }
    if (progRow) setHidden(progRow, true);
  }
}
async function checkStoreVersions(btn) {
  if (btn) {
    btn.disabled = true;
    btn.innerHTML = '<span class="spin">' + ic('refresh') + '</span> V\u00e9rification\u2026';
  }
  try {
    const r = await fetch('/api/store-versions?refresh=1');
    if (!r.ok) throw new Error('HTTP ' + r.status);
    const v = await r.json();
    if (v && typeof v === 'object') {
      storeVersions = Object.assign(storeVersions || {}, v);
      renderStoreItems();
      renderServers();
      if (activeView === 'swarm' && typeof renderSwarmView === 'function') renderSwarmView(true);
      if (selectedId && detailCache) renderDetail();
      const n = Object.keys(storeVersions).length;
      refreshStoreUpdSummary();
  refreshHarnessesUpdSummary();
      toast('Versions v\u00e9rifi\u00e9es (' + n + ' serveurs)', 'ok', 2800);
    }
  } catch (e) {
    toast('V\u00e9rification des versions impossible', 'err', 3200);
  } finally {
    if (btn) {
      btn.disabled = false;
      btn.textContent = 'V\u00e9rifier versions';
    }
  }
}
async function openStore() {
  const d = document.getElementById('storeDlg');
  if (!d) return;
  if (!d.open) { rememberFocus(); d.showModal(); }
  renderStoreMachineSelect();
  const inp = document.getElementById('storeSearch');
  if (inp) inp.focus();
  if (!storeItems) {
    const grid = document.getElementById('storeGrid');
    if (grid) grid.innerHTML = '<div class="empty-sec"><span class="spin">' + ic('refresh') + '</span> Chargement de la boutique\u2026</div>';
    try {
      const r = await fetch('/api/store');
      if (!r.ok) throw new Error('HTTP ' + r.status);
      storeItems = await r.json();
      document.getElementById('storeCount').textContent = '(' + storeItems.length + ' MCP)';
      // logos officiels (glyphes embarqués au binaire, servis en JSON)
      fetch('/api/store-logos').then(r2 => r2.ok ? r2.json() : null).then(j => {
        if (!j) return;
        storeLogos = j;
        renderStoreItems(); // re-rendu quand les logos arrivent
      }).catch(() => {});
    } catch (e) {
      if (grid) grid.innerHTML = '<div class="empty-sec">Impossible de charger la boutique MCP.<div class="empty-acts"><button type="button" data-act="store">R\u00e9essayer</button></div></div>';
      return;
    }
  }
  if (!storeVersions) {
    fetch('/api/store-versions').then(r3 => r3.ok ? r3.json() : null).then(v => {
      if (!v) return;
      storeVersions = v;
      renderStoreItems();
    }).catch(() => {});
  }
  renderStoreItems();
}
/* Logo d'une carte : glyphe officiel par id (STORE_LOGOS), sinon pour les items
   aitmpl une marque reconnue dans la commande d'installation, sinon un glyphe
   « paquet » neutre — TOUTE carte porte une icône (jamais de carte sans logo,
   avant comme après le chargement de /api/store-logos). NB : guillemet-double
   suivi de dièse interdit dans ce bloc — la séquence fermerait la raw string
   Rust qui embarque cette page. */
const PKG_GLYPH = "<path fill='none' stroke='#8a93a5' stroke-width='2' stroke-linejoin='round' d='m12 2 9 5v10l-9 5-9-5V7Zm0 10 9-5m-9 5-9-5m9 5v10'/>";
const PKG_LOGOS = [
  ['context7', 'context7'], ['mongodb', 'mongodb'], ['supabase', 'supabase'],
  ['playwright', 'playwright'], ['figma', 'figma'], ['firecrawl', 'firecrawl'],
  ['notionhq', 'notion'], ['stripe', 'stripe'], ['kubernetes', 'kubernetes'],
  ['duckduckgo', 'duckduckgo'], ['todoist', 'todoist'], ['sqlite', 'sqlite'],
  ['postgres', 'postgresql'], ['server-gdrive', 'googledrive'], ['slack', 'slack'],
  ['brave', 'brave'], ['n8n', 'n8n'], ['gitlab', 'gitlab'], ['sentry', 'sentry'],
  ['server-google-maps', 'googlemaps'], ['paddleocr', 'paddlepaddle'],
  ['chrome-devtools', 'googlechrome'], ['mcp-discord', 'discord'], ['discord-mcp', 'discord-mcp'],
  ['tradingview-mcp', 'tradingview-mcp'], ['mcp-tradingview', 'tradingview-mcp'],
  ['mcp-intruder', 'mcp-intruder'], ['mcp_intruder', 'mcp-intruder'],
  ['hyperliquid-mcp', 'hyperliquid-mcp'], ['litemcp-hyperliquid', 'hyperliquid-mcp'], ['hyperliquid', 'hyperliquid-mcp'],
];
function storeLogoSvg(inner) {
  return `<span class="slogo-well${logoContrastCls(inner)}"><svg class="slogo" viewBox="0 0 24 24" aria-hidden="true">${inner}</svg></span>`;
}
function storeLogo(i) {
  if (i && i.id === 'swarm-control') {
    return `<span class="slogo-well swarm-slogo-well"><img class="swarm-img" src="${esc(swarmLogoUrl('logo', 'hive'))}" alt="" aria-hidden="true"></span>`;
  }
  if (i && STORE_IMG_LOGOS[i.id]) {
    return `<span class="slogo-well store-img-well"><img class="store-img" src="${esc(storeLogoImgUrl(i.id))}" alt="" aria-hidden="true"></span>`;
  }
  if (!storeLogos) return storeLogoSvg(PKG_GLYPH);
  // glyphe officiel par id, préfixes de catalogues additionnels retirés (BT-C06)
  const inner = storeLogos[i.id] || storeLogos[i.id.replace(/^(at|gl|gh)-/, '')];
  if (inner) return storeLogoSvg(inner);
  // items de catalogues additionnels : marque reconnue dans la commande
  if (/^(at|gl|gh)-/.test(i.id)) {
    const cmd = (i.program + ' ' + (i.args || []).join(' ')).toLowerCase();
    for (const [needle, lid] of PKG_LOGOS) {
      if (storeLogos[lid] && cmd.includes(needle)) return storeLogoSvg(storeLogos[lid]);
    }
  }
  // glyphe « paquet » neutre pour tout ce qui n'a pas de marque reconnue
  return storeLogoSvg(PKG_GLYPH);
}
/* Id serveur d'un item boutique : install_store clé sur « store-<id> ». */
const storeSrvId = i => 'store-' + i.id;
let storeHideInst = false;
let storeTargetHost = 'local';
function storeMachineOptions() {
  const opts = [{value: 'local', label: 'Cette machine (locale)'}];
  const hosts = (state && state.settings && Array.isArray(state.settings.ssh_hosts)) ? state.settings.ssh_hosts : [];
  hosts.forEach(h => {
    const st = h.status || null;
    const tag = st && st.os ? (' [' + st.os + ']') : '';
    const verdict = sshEngineVerdict(h);
    const eng = verdict && !verdict.ok ? ' \u2014 moteur obsol\u00e8te' : '';
    opts.push({value: h.ip, label: 'SSH : ' + h.ip + ' (' + h.user + ')' + tag + eng});
  });
  return opts;
}
function renderStoreMachineSelect() {
  const sel = document.getElementById('storeMachine');
  if (!sel) return;
  const opts = storeMachineOptions();
  const valid = opts.some(o => o.value === storeTargetHost);
  if (!valid) storeTargetHost = 'local';
  const sig = opts.map(o => o.value + '=' + o.label).join('|');
  if (sel.dataset.sig !== sig) {
    sel.innerHTML = opts.map(o => `<option value="${esc(o.value)}">${esc(o.label)}</option>`).join('');
    sel.dataset.sig = sig;
  }
  sel.value = storeTargetHost;
}
function setStoreTargetHost() {
  const sel = document.getElementById('storeMachine');
  storeTargetHost = (sel && sel.value) || 'local';
  renderStoreItems();
}
function storeInstalledMap(targetHost) {
  const host = targetHost || storeTargetHost || 'local';
  if (host === 'local') {
    const list = (state && Array.isArray(state.servers) ? state.servers : []).filter(s => hostOf(s) === 'local');
    return new Map(list.map(s => [s.id, s]));
  }
  const peer = state && Array.isArray(state.peers) ? state.peers.find(p => p.ip === host) : null;
  const pSrvs = (peer && Array.isArray(peer.servers)) ? peer.servers : [];
  return new Map(pSrvs.map(s => [s.id, s]));
}
/* Machines (locale ou SSH) où l'item n'est pas encore installé. */
function storeInstallTargets(i) {
  return storeMachineOptions().filter(o => !storeInstalledMap(o.value).has(storeSrvId(i)));
}
function toggleHideInst() {
  storeHideInst = !storeHideInst;
  const b = document.getElementById('storeHideInst');
  if (b) {
    b.classList.toggle('sel', storeHideInst);
    b.setAttribute('aria-checked', storeHideInst ? 'true' : 'false');
  }
  renderStoreItems();
}
function storeEnvKeys(i) {
  if (i && Array.isArray(i.env_vars)) {
    return i.env_vars;
  }
  const desc = String((i && i.desc) || '');
  const matches = desc.match(/\b[A-Z][A-Z0-9_]{3,}\b/g) || [];
  const keys = [...new Set(matches.filter(k => k.includes('_')))];
  if (!keys.length && /tokens?\s+requis\s+en\s+env/i.test(desc)) {
    return ['API_TOKEN'];
  }
  return keys;
}
function toggleEnvEye(btn) {
  const row = btn && btn.closest ? btn.closest('.scard-env-row') : null;
  const inp = row ? row.querySelector('input.store-env-inp') : null;
  if (!inp) return;
  const show = inp.type === 'password';
  inp.type = show ? 'text' : 'password';
  btn.innerHTML = ic(show ? 'eyeOff' : 'eye');
  btn.setAttribute('aria-pressed', show ? 'true' : 'false');
}
function clearStoreSearch() {
  const inp = document.getElementById('storeSearch');
  if (inp) { inp.value = ''; inp.focus(); }
  renderStoreItems();
}
function resetStoreFilters() {
  storeCat = 'Tout';
  storeHideInst = false;
  const b = document.getElementById('storeHideInst');
  if (b) {
    b.classList.remove('sel');
    b.setAttribute('aria-checked', 'false');
  }
  const inp = document.getElementById('storeSearch');
  if (inp) inp.value = '';
  const sort = document.getElementById('storeSort');
  if (sort) sort.selectedIndex = 0;
  renderStoreItems();
  if (inp) inp.focus();
}
function renderStoreCats(baseList) {
  const box = document.getElementById('storeCats');
  if (!box || !storeItems) return;
  const counts = {};
  (baseList || storeItems).forEach(i => { counts[i.cat] = (counts[i.cat] || 0) + 1; });
  const cats = ['Tout', ...new Set(storeItems.map(i => i.cat))];
  box.innerHTML = cats.map(c => {
    const n = c === 'Tout' ? (baseList || storeItems).length : (counts[c] || 0);
    const sel = c === storeCat;
    return `<button type="button" class="scat${sel ? ' sel' : ''}" data-act="store-cat" data-cat="${esc(c)}" aria-pressed="${sel ? 'true' : 'false'}">${esc(c)} <span class="scat-n">(${esc(n)})</span></button>`;
  }).join('');
}
function renderStoreItems() {
  if (!storeItems) return;
  renderStoreMachineSelect();
  const searchEl = document.getElementById('storeSearch');
  const rawQ = (searchEl && searchEl.value) || '';
  const clr = document.getElementById('storeSearchClear');
  if (clr) clr.hidden = !rawQ;
  const q = rawQ.toLowerCase();
  const sort = document.getElementById('storeSort').value;
  const instMap = storeInstalledMap(storeTargetHost);
  const baseList = storeItems.filter(i => {
    if (storeHideInst && instMap.has(storeSrvId(i))) return false;
    if (!q) return true;
    return (
      i.name.toLowerCase().includes(q)
      || i.desc.toLowerCase().includes(q)
      || i.id.toLowerCase().includes(q)
      || (i.cat && i.cat.toLowerCase().includes(q))
      || (i.kind && i.kind.toLowerCase().includes(q))
      || (i.program && i.program.toLowerCase().includes(q))
      || (Array.isArray(i.args) && i.args.join(' ').toLowerCase().includes(q))
      || (Array.isArray(i.env_vars) && i.env_vars.join(' ').toLowerCase().includes(q))
    );
  });
  renderStoreCats(baseList);
  let list = storeCat === 'Tout' ? baseList : baseList.filter(i => i.cat === storeCat);
  if (sort === 'az') list = [...list].sort((a, b) => a.name.localeCompare(b.name, 'fr', {sensitivity: 'base'}));
  const res = document.getElementById('storeResults');
  const lc = localClientState();
  const countTxt = list.length === storeItems.length
    ? storeItems.length + ' serveurs'
    : list.length + ' affich\u00e9' + (list.length > 1 ? 's' : '') + ' sur ' + storeItems.length;
  res.innerHTML = '<span>' + esc(countTxt) + '</span>' + (storeTargetHost === 'local'
    ? (lc.paired
      ? '<span class="store-pair-pill ok">' + ic('check') + ' Poste appair&eacute; (' + esc(lc.keyid || '') + ') &mdash; pr&ecirc;t pour vos clients IA</span>'
      : '<span class="store-pair-pill warn">' + ic('warn') + ' Poste local non appair&eacute; <button type="button" class="primary store-pair-btn" data-act="local-pair-quick">' + ic('lock') + ' Appairer (1 clic)</button></span>')
    : '');
  const grid = document.getElementById('storeGrid');
  const drafts = new Map();
  if (grid) {
    grid.querySelectorAll('.scard[data-store-id]').forEach(card => {
      const sid = card.dataset.storeId;
      card.querySelectorAll('input.store-env-inp').forEach(inp => {
        if (inp.value || inp.type === 'text') {
          drafts.set(sid + '::' + (inp.dataset.env || ''), {value: inp.value, show: inp.type === 'text'});
        }
      });
    });
  }
  grid.innerHTML = list.map(i => {
    const instSrv = instMap.get(storeSrvId(i));
    const isInst = Boolean(instSrv);
    const remoteVer = (storeVersions && storeVersions[i.id]) || i.version || '';
    const instVer = (instSrv && instSrv.version) || '';
    const hasUpd = Boolean(isInst && instVer && remoteVer && isStoreVersionNewer(remoteVer, instVer));
    const shownVer = isInst ? (instVer || remoteVer) : (remoteVer || instVer);
    const verHtml = hasUpd
      ? `<span class="scard-ver scard-ver-upd" title="Install\u00e9e : ${esc(fmtStoreVer(instVer))} \u2014 Derni\u00e8re version : ${esc(fmtStoreVer(remoteVer))}">${esc(fmtStoreVer(instVer))} \u2192 ${esc(fmtStoreVer(remoteVer))}</span>`
      : shownVer
        ? `<span class="scard-ver" title="${isInst && instVer && remoteVer ? '\u00c0 jour (' + esc(fmtStoreVer(shownVer)) + ')' : 'Version du serveur MCP'}">${esc(fmtStoreVer(shownVer))}</span>`
        : '';
    const kindCls = i.kind === 'npm' ? 'npm' : i.kind === 'rust' ? 'rust' : i.kind === 'http' ? 'http' : 'py';
    const isHttpConn = Boolean(i.http_connector);
    const envKeys = !isInst && !isHttpConn ? storeEnvKeys(i) : [];
    const envHtml = isHttpConn && !isInst
      ? `<div class="scard-env-hint">${ic('lock')} Plugin Obsidian « Local REST API with MCP » (auto-d\u00e9tect\u00e9 ou install\u00e9 en 1 clic)</div>`
      : envKeys.length > 2
      ? `<div class="scard-env-hint" title="${esc(envKeys.join(', '))}">${ic('lock')} ${esc(envKeys.length)} variables demand\u00e9es \u00e0 l\u2019installation</div>`
      : envKeys.length
        ? `<div class="scard-env">${envKeys.map(k =>
            `<div class="scard-env-row">
              <input type="password" class="store-env-inp" data-env="${esc(k)}" placeholder="${esc(k)}" aria-label="Variable ${esc(k)}" autocomplete="off">
              <button type="button" class="eye-btn" data-act="toggle-env-eye" aria-pressed="false" aria-label="Afficher ou masquer ${esc(k)}" title="Afficher / masquer">${ic('eye')}</button>
            </div>`).join('')}</div>`
        : '';
    const elseHtml = isInst && storeInstallTargets(i).length
      ? `<button type="button" class="btn-cfg" data-act="install-store-elsewhere" data-id="${esc(i.id)}" title="Installer aussi ${esc(i.name)} sur une autre machine">${ic('download')} Autre machine</button>`
      : '';
    return `<div class="scard" data-store-id="${esc(i.id)}">
      <div class="scard-top">
        ${storeLogo(i)}
        <div class="scard-title">
          <b>${esc(i.name)}</b>
          <span class="scard-meta"><span class="scard-cat">${esc(i.cat)}</span>${verHtml}</span>
        </div>
        <span class="tag ${kindCls}">${esc(i.kind === 'http' ? 'https' : i.kind)}</span>
      </div>
      <div class="scard-desc">${esc(i.desc)}</div>
      ${envHtml}
      <div class="scard-foot">
        ${isInst
          ? ((isHttpConn || storeEnvKeys(i).length > 0)
              ? `<span class="scard-inst-badge" title="Ce serveur est d\u00e9j\u00e0 install\u00e9 sur cette machine">${ic('check')} Install\u00e9</span><button type="button" class="btn-cfg" data-act="store-open-conf" data-id="${esc(i.id)}" title="Ouvrir la configuration client MCP de ce serveur">${ic('copy')} Config MCP</button><button type="button" class="btn-cfg" data-act="configure-store" data-id="${esc(i.id)}" title="Configurer ou mettre \u00e0 jour les identifiants">${ic('gear')} Configurer</button>${hasUpd ? `<button type="button" class="btn-upd" data-act="update-store" data-id="${esc(i.id)}" title="Mettre \u00e0 jour ${esc(i.name)} (${esc(fmtStoreVer(instVer))} \u2192 ${esc(fmtStoreVer(remoteVer))})">${ic('download')} Mettre \u00e0 jour</button>` : ''}<button type="button" class="danger btn-uninst" data-act="uninstall-store" data-id="${esc(i.id)}" title="Supprimer ce serveur">${ic('trash')} Supprimer</button>`
              : hasUpd
              ? `<button type="button" class="btn-cfg" data-act="store-open-conf" data-id="${esc(i.id)}" title="Ouvrir la configuration client MCP de ce serveur">${ic('copy')} Config MCP</button><button type="button" class="btn-upd" data-act="update-store" data-id="${esc(i.id)}" title="Mettre \u00e0 jour ${esc(i.name)} (${esc(fmtStoreVer(instVer))} \u2192 ${esc(fmtStoreVer(remoteVer))})">${ic('download')} Mettre \u00e0 jour</button><button type="button" class="danger btn-uninst" data-act="uninstall-store" data-id="${esc(i.id)}" title="Supprimer ce serveur et tous ses fichiers locaux">${ic('trash')} Supprimer</button>`
              : `<span class="scard-inst-badge" title="Ce serveur est d\u00e9j\u00e0 dans ta liste">${ic('check')} Install\u00e9</span><button type="button" class="btn-cfg" data-act="store-open-conf" data-id="${esc(i.id)}" title="Ouvrir la configuration client MCP de ce serveur">${ic('copy')} Config MCP</button><button type="button" class="danger btn-uninst" data-act="uninstall-store" data-id="${esc(i.id)}" title="Supprimer ce serveur et tous ses fichiers locaux">${ic('trash')} Supprimer</button>`)
          : `<button type="button" class="primary" data-act="install-store" data-id="${esc(i.id)}">${ic('download')} ${isHttpConn ? 'Connecter' : 'Installer'}</button>`}
        ${elseHtml}
      </div>
    </div>`;
  }).join('') || '<div class="empty-sec">Aucun r\u00e9sultat.<div class="empty-acts"><button type="button" data-act="store-reset-filters">R\u00e9initialiser les filtres</button></div></div>';
  if (drafts.size) {
    grid.querySelectorAll('.scard[data-store-id]').forEach(card => {
      const sid = card.dataset.storeId;
      card.querySelectorAll('input.store-env-inp').forEach(inp => {
        const saved = drafts.get(sid + '::' + (inp.dataset.env || ''));
        if (!saved) return;
        inp.value = saved.value;
        if (saved.show) {
          inp.type = 'text';
          const eye = inp.parentElement && inp.parentElement.querySelector('.eye-btn');
          if (eye) { eye.innerHTML = ic('eyeOff'); eye.setAttribute('aria-pressed', 'true'); }
        }
      });
    });
  }
}
async function promptHttpConnectorConfig(opts) {
  const o = opts || {};
  const defUrl = o.defaultUrl || 'https://127.0.0.1:27124/mcp/';
  const res = await askConfirm({
    title: o.title || 'Connexion HTTP / HTTPS',
    msg: o.msg || 'Collez la configuration copi\u00e9e depuis le serveur (ou remplissez URL + cl\u00e9 API) :',
    detail: o.setupSteps || '',
    inputs: [
      {
        id: 'config',
        label: 'Bloc JSON mcpServers (recommand\u00e9 \u2014 collez tel quel)',
        type: 'textarea',
        rows: 5,
        placeholder: '{"mcpServers": {"obsidian": {"type": "http", "url": "https://127.0.0.1:27124/mcp/", "headers": {"Authorization": "Bearer ..."}}}}',
      },
      {
        id: 'url',
        label: 'Ou URL du serveur MCP',
        type: 'text',
        value: defUrl,
        placeholder: defUrl,
      },
      {
        id: 'api_key',
        label: 'Et cl\u00e9 API (ou Authorization: Bearer \u2026)',
        type: 'password',
        placeholder: o.keyPlaceholder || 'Collez votre cl\u00e9 API',
      },
    ],
    okLabel: o.okLabel || 'Connecter',
  });
  if (!res || typeof res !== 'object') return null;
  return {
    config: (res.config || '').trim(),
    url: (res.url || '').trim(),
    api_key: (res.api_key || '').trim(),
  };
}
function detectErrorEnvVars(errStr) {
  const matches = String(errStr || '').match(/\b[A-Z][A-Z0-9_]{3,}\b/g) || [];
  const ignore = new Set(['PORT_ONLY', 'LOCAL_REST', 'STDIO_LINE', 'JSON_RPC', 'MCP_CONTROL', 'HTTP_STATUS']);
  return [...new Set(matches.filter(k => k.includes('_') && !ignore.has(k)))];
}
function obsidianVaultLabel(v) {
  if (!v) return '';
  const openTag = v.open ? ' (ouvert)' : '';
  if (!v.plugin_installed) return v.name + openTag + ' \u2014 Plugin absent';
  const ver = v.plugin_version ? ('v' + v.plugin_version) : 'install\u00e9';
  if (!v.plugin_enabled) return v.name + openTag + ' \u2014 Plugin ' + ver + ' d\u00e9sactiv\u00e9';
  if (v.has_api_key) {
    const keyTxt = v.key_hint ? ('cl\u00e9 ' + v.key_hint) : 'cl\u00e9 d\u00e9tect\u00e9e';
    const portTxt = v.port_listening ? ('port ' + v.port + ' pr\u00eat') : ('port ' + v.port + ' ferm\u00e9');
    return v.name + openTag + ' \u2014 Plugin ' + ver + ' actif \u00b7 ' + keyTxt + ' \u00b7 ' + portTxt;
  }
  return v.name + openTag + ' \u2014 Plugin ' + ver + ' sans cl\u00e9 API';
}
async function promptObsidianAssistant(opts) {
  const o = opts || {};
  let currentHost = o.host || storeTargetHost || 'local';
  const sshHosts = (state && state.settings && Array.isArray(state.settings.ssh_hosts)) ? state.settings.ssh_hosts : [];
  const fetchObsStatus = async (h) => {
    const req = {action: 'obsidian_status'};
    if (h && h !== 'local') req.host = h;
    const r = await postAction(req, {quiet: true});
    return (r && r.ok && Array.isArray(r.vaults)) ? r : {ok: false, vaults: [], error: (r && r.error) || ''};
  };
  let status = await fetchObsStatus(currentHost);
  let vaults = status.vaults || [];
  const buildVaultOpts = (vs) => [
    ...vs.map(v => ({value: v.path, label: obsidianVaultLabel(v)})),
    {value: '__manual__', label: 'Autre dossier de coffre ou saisie manuelle\u2026'},
  ];
  const pickDefaultVault = (vs) => (vs.length ? vs[0].path : '__manual__');
  const pickDefaultMode = (v) => {
    if (v && v.has_api_key && v.plugin_enabled) return 'auto';
    if (v) return 'install_plugin';
    return 'manual';
  };
  const buildDetail = (vs, vPath, mode, err) => {
    if (err) return 'Note : ' + err + '\nVous pouvez quand m\u00eame coller votre bloc JSON mcpServers ou votre URL + cl\u00e9 ci-dessous.';
    const v = vs.find(x => x.path === vPath) || null;
    if (mode === 'auto' && v) {
      return 'Coffre « ' + v.name + ' » pr\u00eat : le plugin officiel « Local REST API with MCP » '
        + (v.plugin_version ? ('v' + v.plugin_version + ' ') : '')
        + 'sert directement le serveur MCP sur ' + (v.default_url || 'https://127.0.0.1:27124/mcp/')
        + '. Aucune cl\u00e9 \u00e0 copier-coller !';
    }
    if (mode === 'install_plugin') {
      return 'MCP Control t\u00e9l\u00e9charge la derni\u00e8re release officielle (coddingtonbear/obsidian-local-rest-api) dans .obsidian/plugins/, active le module dans community-plugins.json, configure la cl\u00e9 API dans data.json et relie automatiquement le serveur Boutique « Obsidian ».';
    }
    return o.setupSteps || 'Collez le bloc JSON mcpServers copi\u00e9 depuis Obsidian (Param\u00e8tres \u2192 Local REST API with MCP) ou renseignez URL + cl\u00e9 API.';
  };
  const defVaultPath = pickDefaultVault(vaults);
  const defVault = vaults.find(x => x.path === defVaultPath) || null;
  const defMode = pickDefaultMode(defVault);
  const defUrl = (defVault && defVault.default_url) || o.defaultUrl || 'https://127.0.0.1:27124/mcp/';
  const inputs = [];
  if (sshHosts.length > 0) {
    inputs.push({
      id: 'host',
      label: 'Machine cible',
      type: 'select',
      value: currentHost,
      options: o.hostOptions || storeMachineOptions(),
    });
  }
  inputs.push({
    id: 'vault_path',
    label: 'Coffre Obsidian d\u00e9tect\u00e9',
    type: 'select',
    value: defVaultPath,
    options: buildVaultOpts(vaults),
  });
  inputs.push({
    id: 'mode',
    label: 'Mode d\u2019installation / connexion',
    type: 'select',
    value: defMode,
    options: [
      {value: 'auto', label: 'Connecter automatiquement (cl\u00e9 API du coffre d\u00e9tect\u00e9e)'},
      {value: 'install_plugin', label: 'Installer / activer le plugin dans le coffre et connecter'},
      {value: 'manual', label: 'Saisie manuelle (bloc JSON mcpServers ou URL + cl\u00e9 API)'},
    ],
  });
  inputs.push({
    id: 'manual_vault',
    label: 'Dossier du coffre Obsidian (chemin complet)',
    type: 'text',
    placeholder: 'Ex. C:\\Users\\Nom\\Documents\\MonCoffre',
    hidden: !(defVaultPath === '__manual__' && defMode === 'install_plugin'),
  });
  inputs.push({
    id: 'config',
    label: 'Bloc JSON mcpServers (collez tel quel)',
    type: 'textarea',
    rows: 4,
    placeholder: '{"mcpServers": {"obsidian": {"type": "http", "url": "https://127.0.0.1:27124/mcp/", "headers": {"Authorization": "Bearer ..."}}}}',
    hidden: defMode !== 'manual',
  });
  inputs.push({
    id: 'url',
    label: 'Ou URL du serveur MCP',
    type: 'text',
    value: defUrl,
    placeholder: defUrl,
    hidden: defMode !== 'manual',
  });
  inputs.push({
    id: 'api_key',
    label: 'Cl\u00e9 API (optionnel en mode plugin/auto)',
    type: 'password',
    placeholder: o.keyPlaceholder || 'Collez votre cl\u00e9 API Obsidian',
    hidden: defMode !== 'manual',
  });
  const okLabelForMode = m => m === 'install_plugin' ? 'Installer le plugin & connecter' : (o.okLabel || 'Connecter');
  const syncDialogFields = (dlg) => {
    const vSel = dlg.querySelector('#cdlg_vault_path');
    const mSel = dlg.querySelector('#cdlg_mode');
    const det = dlg.querySelector('#confirmDlgDetail');
    const okBtn = dlg.querySelector('#confirmDlgOk');
    const vp = vSel ? vSel.value : '__manual__';
    const mode = mSel ? mSel.value : 'manual';
    const setVis = (fid, show) => {
      const w = dlg.querySelector('.confirm-field[data-field="' + fid + '"]');
      if (w) w.hidden = !show;
    };
    setVis('manual_vault', vp === '__manual__' && mode === 'install_plugin');
    setVis('config', mode === 'manual');
    setVis('url', mode === 'manual');
    setVis('api_key', mode === 'manual');
    if (det) {
      det.textContent = buildDetail(vaults, vp, mode, status.error);
      det.hidden = !det.textContent;
    }
    if (okBtn) okBtn.textContent = okLabelForMode(mode);
  };
  const res = await askConfirm({
    title: o.title || 'Obsidian MCP',
    msg: o.msg || 'Choisissez votre coffre Obsidian pour connecter ou installer automatiquement le plugin « Local REST API with MCP » :',
    detail: buildDetail(vaults, defVaultPath, defMode, status.error),
    inputs,
    okLabel: okLabelForMode(defMode),
    onChange: async (ev, dlg) => {
      const tid = ev.target && ev.target.id;
      if (tid === 'cdlg_host') {
        currentHost = ev.target.value || 'local';
        const det = dlg.querySelector('#confirmDlgDetail');
        if (det) { det.textContent = 'Inspection des coffres Obsidian sur ' + currentHost + '\u2026'; det.hidden = false; }
        status = await fetchObsStatus(currentHost);
        vaults = status.vaults || [];
        const vSel = dlg.querySelector('#cdlg_vault_path');
        const mSel = dlg.querySelector('#cdlg_mode');
        const nv = pickDefaultVault(vaults);
        if (vSel) {
          vSel.innerHTML = buildVaultOpts(vaults).map(opt => `<option value="${esc(opt.value)}">${esc(opt.label)}</option>`).join('');
          vSel.value = nv;
        }
        const found = vaults.find(x => x.path === nv) || null;
        if (mSel) mSel.value = pickDefaultMode(found);
        syncDialogFields(dlg);
      } else if (tid === 'cdlg_vault_path') {
        const vp = ev.target.value;
        const found = vaults.find(x => x.path === vp) || null;
        const mSel = dlg.querySelector('#cdlg_mode');
        if (mSel) mSel.value = pickDefaultMode(found);
        syncDialogFields(dlg);
      } else if (tid === 'cdlg_mode') {
        syncDialogFields(dlg);
      }
    },
  });
  if (!res || typeof res !== 'object') return null;
  const chosenHost = res.host || currentHost || 'local';
  const chosenVault = res.vault_path === '__manual__' ? (res.manual_vault || '').trim() : (res.vault_path || '').trim();
  return {
    host: chosenHost,
    mode: res.mode || 'manual',
    vault_path: chosenVault,
    config: (res.config || '').trim(),
    url: (res.url || '').trim(),
    api_key: (res.api_key || '').trim(),
  };
}
async function configureHttpServer(sid, targetHost) {
  const host = targetHost || 'local';
  const srv = host === 'local'
    ? (state && Array.isArray(state.servers) ? state.servers.find(s => s.id === sid) : null)
    : storeInstalledMap(host).get(sid) || null;
  const storeId = sid.startsWith('store-') ? sid.slice(6) : '';
  const item = storeId && storeItems ? storeItems.find(x => x.id === storeId) : null;
  const httpConn = (srv && srv.store_http_connector) || (item && item.http_connector) || null;
  if (storeId === 'obsidian' || sid === 'store-obsidian') {
    const cfg = await promptObsidianAssistant({
      title: 'Configurer \u2014 Obsidian MCP',
      msg: 'Reconnectez depuis votre coffre, installez/mettez \u00e0 jour le plugin ou saisissez vos identifiants manuellement :',
      setupSteps: (httpConn && httpConn.setup_steps) || '',
      defaultUrl: (srv && srv.transport === 'http') ? srvUrl(srv) : ((httpConn && httpConn.default_url) || 'https://127.0.0.1:27124/mcp/'),
      host,
      okLabel: 'Enregistrer',
    });
    if (!cfg) return;
    let body;
    if (cfg.mode === 'install_plugin') {
      body = {action: 'obsidian_install_plugin', auto_connect: true};
      if (cfg.vault_path) body.vault_path = cfg.vault_path;
      if (cfg.api_key) body.api_key = cfg.api_key;
    } else if (cfg.mode === 'auto') {
      body = {action: 'install_store', id: 'obsidian', reconfigure: true};
      if (cfg.vault_path) body.vault_path = cfg.vault_path;
    } else {
      body = {action: 'set_http_config', id: sid};
      if (cfg.config) body.config = cfg.config;
      if (cfg.url) body.url = cfg.url;
      if (cfg.api_key) body.api_key = cfg.api_key;
    }
    if (cfg.host && cfg.host !== 'local') body.host = cfg.host;
    const j = await postAction(body, {quiet: true});
    if (j.ok) {
      if (j.needs_obsidian_reload) {
        toast('Plugin Obsidian install\u00e9/activ\u00e9 ! Rechargez ou activez « Local REST API with MCP » dans Obsidian pour d\u00e9marrer le port MCP.', 'warn', 6000);
      } else {
        toast('Configuration Obsidian enregistr\u00e9e \u2014 sonde en cours\u2026', 'ok');
      }
      await load();
      if (cfg.host === 'local' && selectedId === sid) await select(sid);
      renderStoreItems();
    } else {
      toast(j.error || 'erreur', 'err', 4000);
    }
    return;
  }
  const hasHdrs = !!(srv && srv.transport_info && Array.isArray(srv.transport_info.headers) && srv.transport_info.headers.length);
  const cfg = await promptHttpConnectorConfig({
    title: 'Configurer \u2014 ' + ((srv && srv.label) || sid),
    msg: 'Collez un nouveau bloc JSON mcpServers, ou modifiez l\u2019URL et/ou la cl\u00e9 API :',
    setupSteps: (httpConn && httpConn.setup_steps) || '',
    defaultUrl: (srv && srv.transport === 'http') ? srvUrl(srv) : ((httpConn && httpConn.default_url) || 'https://127.0.0.1:27124/mcp/'),
    keyPlaceholder: hasHdrs ? 'Laisser vide pour conserver la cl\u00e9 actuelle' : 'Collez votre cl\u00e9 API',
    okLabel: 'Enregistrer',
  });
  if (!cfg) return;
  const body = {action: 'set_http_config', id: sid};
  if (host !== 'local') body.host = host;
  if (cfg.config) body.config = cfg.config;
  if (cfg.url) body.url = cfg.url;
  if (cfg.api_key) body.api_key = cfg.api_key;
  const j = await postAction(body, {quiet: true});
  if (j.ok) {
    toast('Configuration enregistr\u00e9e \u2014 sonde en cours\u2026', 'ok');
    await load();
    if (host === 'local' && selectedId === sid) await select(sid);
    renderStoreItems();
  } else {
    toast(j.error || 'erreur', 'err', 4000);
  }
}
async function configureEnvServer(sid, targetHost) {
  const host = targetHost || 'local';
  const srv = host === 'local'
    ? (state && Array.isArray(state.servers) ? state.servers.find(s => s.id === sid) : null)
    : storeInstalledMap(host).get(sid) || null;
  const storeId = sid.startsWith('store-') ? sid.slice(6) : '';
  const item = storeId && storeItems ? storeItems.find(x => x.id === storeId) : null;
  const existingEnv = new Set([
    ...((srv && srv.transport_info && Array.isArray(srv.transport_info.env)) ? srv.transport_info.env : []),
    ...((srv && srv.start_cmd && Array.isArray(srv.start_cmd.env)) ? srv.start_cmd.env : []),
  ]);
  const keys = [...new Set([
    ...((srv && Array.isArray(srv.store_env_vars)) ? srv.store_env_vars : []),
    ...(item ? storeEnvKeys(item) : []),
    ...(srv ? detectErrorEnvVars(srv.last_error) : []),
    ...existingEnv,
  ])];
  const inputs = keys.map(k => ({
    id: 'env_' + k,
    label: k,
    type: 'password',
    placeholder: existingEnv.has(k) ? 'D\u00e9j\u00e0 d\u00e9finie \u2014 laisser vide pour conserver' : ('Collez la valeur de ' + k),
    removable: existingEnv.has(k),
  }));
  inputs.push({
    id: 'extra_env',
    label: 'Autres variables (CL\u00c9=valeur, une par ligne \u2014 optionnel)',
    type: 'textarea',
    rows: 3,
    placeholder: 'MA_CLE=ma_valeur',
  });
  const res = await askConfirm({
    title: 'Variables d\u2019environnement \u2014 ' + ((srv && srv.label) || sid) + (host !== 'local' ? (' (' + host + ')') : ''),
    msg: 'Ajoutez, remplacez ou supprimez les variables d\u2019environnement de ce serveur. Les valeurs enregistr\u00e9es ne sont jamais affich\u00e9es ; un champ laiss\u00e9 vide conserve la sienne.',
    detail: (srv && srv.last_error) ? ('Dernier message : ' + srv.last_error) : ((item && item.desc) || ''),
    inputs,
    // Une variable cochée « Supprimer » ne peut plus recevoir de valeur.
    onChange: (e, dlg) => {
      const cible = e.target && e.target.dataset ? e.target.dataset.rmFor : '';
      const champ = cible ? document.getElementById(cible) : null;
      if (champ && dlg.contains(champ)) champ.disabled = e.target.checked;
    },
    okLabel: 'Enregistrer et red\u00e9marrer',
  });
  if (!res || typeof res !== 'object') return;
  const env = {};
  const unset = [];
  keys.forEach(k => {
    if (res['env_' + k + '__rm']) { unset.push(k); return; }
    const v = (res['env_' + k] || '').trim();
    if (v) env[k] = v;
  });
  const raw = (res.extra_env || '').trim();
  if (!Object.keys(env).length && !unset.length && !raw) { toast('Aucune variable modifi\u00e9e', 'warn', 3000); return; }
  const body = {action: 'set_env', id: sid, env};
  if (host !== 'local') body.host = host;
  if (raw) body.raw = raw;
  if (unset.length) body.unset = unset;
  const j = await postAction(body, {quiet: true});
  if (j.ok) {
    toast('Variables enregistr\u00e9es \u2014 red\u00e9marrage en cours\u2026', 'ok');
    await load();
    if (host === 'local' && selectedId === sid) await select(sid);
    renderStoreItems();
  } else {
    toast(j.error || 'erreur', 'err', 4000);
  }
}
async function configureServerCredentials(sid, targetHost) {
  const host = targetHost || 'local';
  const srv = host === 'local'
    ? (state && Array.isArray(state.servers) ? state.servers.find(s => s.id === sid) : null)
    : storeInstalledMap(host).get(sid) || null;
  const storeId = sid.startsWith('store-') ? sid.slice(6) : '';
  const item = storeId && storeItems ? storeItems.find(x => x.id === storeId) : null;
  const isHttp = Boolean((srv && srv.store_http_connector) || (item && item.http_connector) || (srv && srv.transport === 'http'));
  if (isHttp) return configureHttpServer(sid, host);
  return configureEnvServer(sid, host);
}
async function configureStore(id, btn) {
  const sid = 'store-' + id;
  if (btn) btn.disabled = true;
  try {
    await configureServerCredentials(sid, storeTargetHost);
  } finally {
    if (btn) btn.disabled = false;
  }
}
/* opts.elsewhere : item déjà installé sur la machine affichée, à poser sur une autre.
   La machine affichée ne change alors qu'après succès : les boutons de la carte
   (Supprimer, Configurer) agissent sur elle. */
async function installStore(id, btn, opts) {
  const elsewhere = Boolean(opts && opts.elsewhere);
  const item = storeItems && storeItems.find(x => x.id === id);
  let targetHost = storeTargetHost || 'local';
  const hostOptions = elsewhere && item ? storeInstallTargets(item) : storeMachineOptions();
  if (elsewhere) {
    if (!hostOptions.length) { toast('D\u00e9j\u00e0 install\u00e9 sur toutes vos machines', 'warn'); return; }
    targetHost = hostOptions[0].value;
  }
  const idleHtml = btn.innerHTML;
  const sshHosts = (state && state.settings && Array.isArray(state.settings.ssh_hosts)) ? state.settings.ssh_hosts : [];
  if (item && item.http_connector) {
    if (id === 'obsidian') {
      const cfg = await promptObsidianAssistant({
        title: 'Connexion \u2014 ' + item.name,
        msg: 'S\u00e9lectionnez votre coffre Obsidian (d\u00e9tection automatique ou installation 1 clic du plugin) :',
        setupSteps: item.http_connector.setup_steps || '',
        defaultUrl: item.http_connector.default_url || 'https://127.0.0.1:27124/mcp/',
        host: targetHost,
        hostOptions,
        okLabel: 'Connecter',
      });
      if (!cfg) return;
      targetHost = cfg.host || targetHost;
      if (!elsewhere && targetHost !== storeTargetHost) {
        storeTargetHost = targetHost;
        renderStoreMachineSelect();
      }
      btn.disabled = true;
      btn.innerHTML = '<span class="spin">' + ic('refresh') + '</span> ' + (cfg.mode === 'install_plugin' ? 'Installation\u2026' : 'Connexion\u2026');
      let body;
      if (cfg.mode === 'install_plugin') {
        body = {action: 'obsidian_install_plugin', auto_connect: true};
        if (cfg.vault_path) body.vault_path = cfg.vault_path;
        if (cfg.api_key) body.api_key = cfg.api_key;
      } else if (cfg.mode === 'auto') {
        body = {action: 'install_store', id, reconfigure: true};
        if (cfg.vault_path) body.vault_path = cfg.vault_path;
      } else {
        body = {action: 'install_store', id, reconfigure: true};
        if (cfg.config) body.config = cfg.config;
        if (cfg.url) body.url = cfg.url;
        if (cfg.api_key) body.api_key = cfg.api_key;
      }
      if (targetHost !== 'local') body.host = targetHost;
      const j = await postAction(body, {quiet: true});
      if (j.ok) {
        if (elsewhere) storeTargetHost = targetHost;
        const where = targetHost !== 'local' ? (' sur ' + targetHost) : '';
        if (j.needs_obsidian_reload) {
          toast('Plugin Obsidian install\u00e9' + where + ' ! Rechargez ou activez « Local REST API with MCP » dans Obsidian pour d\u00e9marrer le serveur MCP.', 'warn', 6500);
        } else {
          toast(item.name + ' connect\u00e9' + where + ' \u2014 v\u00e9rification des outils en cours\u2026', 'ok');
        }
        await load();
        renderStoreItems();
        if (targetHost === 'local' && j.id) await select(j.id);
      } else {
        btn.disabled = false;
        btn.innerHTML = ic('refresh') + ' R\u00e9essayer';
        toast(j.error || 'erreur', 'err', 4000);
      }
      return;
    }
    const cfg = await promptHttpConnectorConfig({
      title: 'Connexion \u2014 ' + item.name,
      msg: 'Collez la configuration copi\u00e9e depuis ' + item.name + ' (ou remplissez URL + cl\u00e9 API) :',
      setupSteps: item.http_connector.setup_steps || '',
      defaultUrl: item.http_connector.default_url || 'https://127.0.0.1:27124/mcp/',
      keyPlaceholder: 'Collez votre cl\u00e9 API ' + item.name,
      okLabel: 'Connecter',
    });
    if (!cfg) return;
    btn.disabled = true;
    btn.innerHTML = '<span class="spin">' + ic('refresh') + '</span> Connexion\u2026';
    const body = {action: 'install_store', id};
    if (targetHost !== 'local') body.host = targetHost;
    if (cfg.config) body.config = cfg.config;
    if (cfg.url) body.url = cfg.url;
    if (cfg.api_key) body.api_key = cfg.api_key;
    const j = await postAction(body, {quiet: true});
    if (j.ok) {
      if (elsewhere) storeTargetHost = targetHost;
      toast(item.name + ' connect\u00e9' + (targetHost !== 'local' ? (' sur ' + targetHost) : '') + ' \u2014 v\u00e9rification des outils en cours\u2026', 'ok');
      await load();
      renderStoreItems();
      if (targetHost === 'local' && j.id) await select(j.id);
    } else {
      btn.disabled = false;
      btn.innerHTML = ic('refresh') + ' R\u00e9essayer';
      toast(j.error || 'erreur', 'err', /antivirus/i.test(j.error || '') ? 12000 : 4000);
    }
    return;
  }
  const envKeys = item ? storeEnvKeys(item) : [];
  const card = btn && btn.closest ? btn.closest('.scard') : null;
  const envInps = card ? [...card.querySelectorAll('input.store-env-inp')] : [];
  const envMap = {};
  let hasEnv = false;
  envInps.forEach(inp => {
    const k = inp.dataset.env;
    const v = (inp.value || '').trim();
    if (k && v) { envMap[k] = v; hasEnv = true; }
  });
  // Une carte déjà installée n'a pas de champs de saisie : tout passe par le dialogue.
  if (envKeys.length > 2 || (elsewhere && envKeys.length)) {
    const inputs = [];
    if (sshHosts.length > 0) {
      inputs.push({id: 'host', label: 'Machine cible', type: 'select', value: targetHost, options: hostOptions});
    }
    envKeys.forEach(k => inputs.push({id: k, label: k, type: 'password', placeholder: k}));
    const res = await askConfirm({
      title: 'Configuration \u2014 ' + ((item && item.name) || id),
      msg: 'Renseignez les variables d\u2019environnement requises pour ce serveur (les champs laiss\u00e9s vides seront ignor\u00e9s) :',
      inputs,
      okLabel: 'Installer',
    });
    if (!res || typeof res !== 'object') return;
    if (res.host) targetHost = res.host;
    envKeys.forEach(k => {
      const v = (res[k] || '').trim();
      if (v) { envMap[k] = v; hasEnv = true; }
    });
  } else if (id !== 'postgres' && sshHosts.length > 0) {
    const res = await askConfirm({
      title: 'Installer \u00ab ' + ((item && item.name) || id) + ' \u00bb',
      msg: 'Choisissez la machine sur laquelle installer ce serveur MCP :',
      inputs: [{id: 'host', label: 'Machine cible', type: 'select', value: targetHost, options: hostOptions}],
      okLabel: 'Installer',
    });
    if (!res || typeof res !== 'object') return;
    if (res.host) targetHost = res.host;
  }
  if (!elsewhere && targetHost !== storeTargetHost) {
    storeTargetHost = targetHost;
    renderStoreMachineSelect();
  }
  btn.disabled = true;
  btn.innerHTML = '<span class="spin">' + ic('refresh') + '</span> Installation\u2026';
  const body = {action: 'install_store', id};
  if (targetHost !== 'local') body.host = targetHost;
  if (hasEnv) body.env = envMap;
  if (id === 'postgres') {
    const pgInputs = [];
    if (sshHosts.length > 0) {
      pgInputs.push({id: 'host', label: 'Machine cible', type: 'select', value: targetHost, options: hostOptions});
    }
    pgInputs.push({id: 'url', label: 'URL PostgreSQL', placeholder: 'postgresql://user:pass@localhost:5432/mydb'});
    const res = await askConfirm({
      title: 'URL PostgreSQL',
      msg: 'Indiquez l\u2019URL de connexion PostgreSQL (\u00e0 passer en argument, acc\u00e8s lecture seule) :',
      inputs: pgInputs,
      okLabel: 'Installer',
    });
    const url = res && typeof res === 'object' ? res.url : '';
    if (!url || !url.trim()) {
      btn.disabled = false; btn.innerHTML = idleHtml;
      return;
    }
    if (res && res.host) {
      targetHost = res.host;
      if (targetHost !== 'local') body.host = targetHost; else delete body.host;
    }
    // BT-C01 : le backend concatène déjà `it.args` (`-y`, `@modelcontextprotocol/server-postgres`).
    body.args = [url.trim()];
  }
  const j = await postAction(body, {quiet: true});
  if (j.ok) {
    if (elsewhere) storeTargetHost = targetHost;
    envInps.forEach(inp => { inp.value = ''; inp.type = 'password'; });
    if (j.version) {
      if (!storeVersions) storeVersions = {};
      if (!storeVersions[id] || isStoreVersionNewer(j.version, storeVersions[id])) {
        storeVersions[id] = j.version;
      }
    }
    const nm = (storeItems && storeItems.find(x => x.id === id) || {}).name || id;
    const where = targetHost !== 'local' ? (' sur ' + targetHost) : '';
    if (j.added === 0) toast(nm + ' \u00e9tait d\u00e9j\u00e0 install\u00e9' + where, 'warn');
    else toast(nm + (j.version ? ' ' + fmtStoreVer(j.version) : '') + ' install\u00e9' + where + ' avec succ\u00e8s', 'ok');
    await load();
    renderStoreItems();
    if (targetHost === 'local' && !localClientState().paired) {
      const wantPair = await askConfirm({
        title: nm + ' install\u00e9 \u2014 Appairer ce poste ?',
        msg: 'Ce serveur utilise le pont s\u00e9curis\u00e9 mcp-control bridge. Appairer ce poste local en 1 clic maintenant pour copier directement sa configuration client (Claude, Cursor, Hermes) ?',
        okLabel: 'Appairer & copier la config',
        cancelLabel: 'Plus tard',
      });
      if (wantPair) {
        const pr = await localClientPairQuick();
        if (pr && pr.ok) {
          const srv = byId(j.id || ('store-' + id));
          if (srv) {
            copyText(mcpJson(srv));
            toast('Poste appair\u00e9 et config MCP de ' + nm + ' copi\u00e9e !', 'ok', 4000);
          }
        }
      }
    }
  } else {
    btn.disabled = false;
    btn.innerHTML = ic('refresh') + ' R\u00e9essayer';
    toast(j.error || 'erreur', 'err', /antivirus/i.test(j.error || '') ? 12000 : 4000);
  }
}
async function openStoreToUpdate(storeId, targetHost) {
  if (!storeId) return;
  storeTargetHost = (targetHost && targetHost !== 'local') ? targetHost : 'local';
  storeCat = 'Tout';
  storeHideInst = false;
  const hideBtn = document.getElementById('storeHideInst');
  if (hideBtn) {
    hideBtn.classList.remove('sel');
    hideBtn.setAttribute('aria-checked', 'false');
  }
  const inp = document.getElementById('storeSearch');
  if (inp) inp.value = '';
  await openStore();
  renderStoreItems();
  const grid = document.getElementById('storeGrid');
  if (!grid) return;
  const cards = [...grid.querySelectorAll('.scard[data-store-id]')];
  const card = cards.find(c => c.dataset.storeId === storeId);
  if (!card) return;
  card.scrollIntoView({behavior: 'smooth', block: 'center'});
  card.classList.remove('scard-focus');
  void card.offsetWidth;
  card.classList.add('scard-focus');
  setTimeout(() => card.classList.remove('scard-focus'), 2600);
  const updBtn = card.querySelector('button[data-act="update-store"], button[data-act="install-store"]');
  if (updBtn) updBtn.focus();
}
async function updateServerDirect(storeId, targetHost, srvId, btn) {
  if (!storeId) return;
  const host = (targetHost && targetHost !== 'local') ? targetHost : 'local';
  const srv = srvId ? byId(srvId) : null;
  const nm = (srv && srv.label) || (storeItems && storeItems.find(x => x.id === storeId) || {}).name || storeId;
  const origHtml = btn ? btn.innerHTML : '';
  if (btn) {
    btn.disabled = true;
    btn.innerHTML = '<span class="spin">' + ic('refresh') + '</span> Mise \u00e0 jour\u2026';
  }
  const body = {action: 'update_store', id: storeId};
  if (host !== 'local') body.host = host;
  if (srvId) body.server_id = srvId;
  const j = await postAction(body, {quiet: true});
  if (j.ok) {
    if (j.version) {
      if (!storeVersions) storeVersions = {};
      storeVersions[storeId] = j.version;
    }
    toast(nm + (j.version ? ' ' + fmtStoreVer(j.version) : '') + ' mis \u00e0 jour' + (host !== 'local' ? (' sur ' + host) : ''), 'ok');
    _sigServers = '';
    _sigDetail = '';
    _detailEtag = null;
    await load();
    if (srvId && selectedId === srvId) await select(srvId);
    renderStoreItems();
  } else {
    if (btn) {
      btn.disabled = false;
      btn.innerHTML = origHtml || (ic('download') + ' Mettre \u00e0 jour');
    }
    toast(j.error || 'erreur lors de la mise \u00e0 jour', 'err', 4500);
  }
}
async function updateStore(id, btn) {
  const nm = (storeItems && storeItems.find(x => x.id === id) || {}).name || id;
  const host = storeTargetHost || 'local';
  if (btn) {
    btn.disabled = true;
    btn.innerHTML = '<span class="spin">' + ic('refresh') + '</span> Mise \u00e0 jour\u2026';
  }
  const body = {action: 'update_store', id};
  if (host !== 'local') body.host = host;
  const j = await postAction(body, {quiet: true});
  if (j.ok) {
    if (j.version) {
      if (!storeVersions) storeVersions = {};
      if (!storeVersions[id] || isStoreVersionNewer(j.version, storeVersions[id])) {
        storeVersions[id] = j.version;
      }
    }
    toast(nm + (j.version ? ' ' + fmtStoreVer(j.version) : '') + ' mis \u00e0 jour' + (host !== 'local' ? (' sur ' + host) : ''), 'ok');
    _sigServers = '';
    _sigDetail = '';
    _detailEtag = null;
    await load();
    const sid = 'store-' + id;
    if (host === 'local' && selectedId === sid) await select(sid);
    renderStoreItems();
  } else {
    if (btn) {
      btn.disabled = false;
      btn.innerHTML = ic('download') + ' Mettre \u00e0 jour';
    }
    toast(j.error || 'erreur', 'err', 4000);
  }
}
async function uninstallStore(id, btn) {
  const nm = (storeItems && storeItems.find(x => x.id === id) || {}).name || id;
  const sid = 'store-' + id;
  const host = storeTargetHost || 'local';
  const where = host !== 'local' ? (' sur ' + host) : '';
  const ok = await askConfirm({
    title: 'Supprimer \u00ab ' + nm + ' \u00bb' + where,
    msg: 'Supprimer d\u00e9finitivement \u00ab ' + nm + ' \u00bb' + where + ' et tous ses fichiers ?',
    detail: 'Le processus sera arr\u00eat\u00e9, le serveur sera retir\u00e9 de la configuration et du cache d\u2019\u00e9tat, et les fichiers t\u00e9l\u00e9charg\u00e9s du paquet (npx/uvx) seront supprim\u00e9s du disque.',
    okLabel: 'Supprimer',
    danger: true,
  });
  if (!ok) return;
  if (btn) {
    btn.disabled = true;
    btn.innerHTML = '<span class="spin">' + ic('refresh') + '</span> Suppression\u2026';
  }
  const body = {action: 'uninstall_store', id};
  if (host !== 'local') body.host = host;
  const j = await postAction(body, {quiet: true});
  if (j.ok) {
    if (host === 'local' && selectedId === sid) {
      selectedId = null; detailCache = null; _sigOverview = ''; _sigDetail = ''; _lastSelectedSrvSig = '';
    }
    if (Array.isArray(j.warnings) && j.warnings.length) {
      toast(nm + ' supprim\u00e9' + where + ' (avertissement nettoyage : ' + j.warnings[0] + ')', 'warn', 5000);
    } else {
      toast(nm + ' supprim\u00e9' + where + ' (configuration et fichiers nettoy\u00e9s)', 'ok');
    }
    await load();
    renderStoreItems();
  } else {
    if (btn) {
      btn.disabled = false;
      btn.innerHTML = ic('trash') + ' Supprimer';
    }
    toast(j.error || 'erreur', 'err', 4000);
  }
}

