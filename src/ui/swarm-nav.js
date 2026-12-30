function swarmCaptureNavState() {
  if (activeView === 'swarm') {
    if (swarmTab === 'agents' && swarmInspectedAgent) {
      return {
        kind: 'agent',
        instId: swarmInspectedAgent.instId || '',
        name: swarmInspectedAgent.name || '',
        runner: swarmInspectedAgent.runner || '',
        agentTab: swarmAgentTab || 'general',
      };
    }
    return { kind: 'swarm-tab', tab: swarmTab || 'hive' };
  }
  if (typeof selectedId !== 'undefined' && selectedId && typeof byId === 'function') {
    const s = byId(selectedId);
    if (s && s.swarm_kind === 'resident') {
      return {
        kind: 'resident',
        id: s.id,
        label: s.swarm_agent || s.label || s.id,
        detailTab: typeof detailTab !== 'undefined' ? detailTab : 'swarm-cfg',
        agentTab: swarmAgentTab || 'general',
      };
    }
  }
  return null;
}

function swarmNavStateKey(st) {
  if (!st) return '';
  if (st.kind === 'agent') return `agent:${st.instId}:${st.name}:${st.agentTab}`;
  if (st.kind === 'resident') return `res:${st.id}:${st.detailTab}:${st.agentTab}`;
  return `tab:${st.tab}`;
}

function swarmPushNav(snap) {
  const cur = snap || swarmCaptureNavState();
  if (!cur) return;
  const key = swarmNavStateKey(cur);
  const last = swarmNavHistory.length ? swarmNavHistory[swarmNavHistory.length - 1] : null;
  if (last && swarmNavStateKey(last) === key) return;
  swarmNavHistory.push(cur);
  if (swarmNavHistory.length > 30) swarmNavHistory.shift();
}

function swarmBackHintLabel() {
  const curKey = swarmNavStateKey(swarmCaptureNavState());
  let target = null;
  for (let i = swarmNavHistory.length - 1; i >= 0; i--) {
    if (swarmNavStateKey(swarmNavHistory[i]) !== curKey) {
      target = swarmNavHistory[i];
      break;
    }
  }
  if (!target) {
    return (activeView === 'swarm' && swarmInspectedAgent)
      ? 'Revenir \u00e0 la liste des agents'
      : 'Revenir \u00e0 la gestion des agents';
  }
  const tabNames = { hive: "Vue d'ensemble", agents: 'Agents', harnesses: 'Moteurs IA', console: 'Console', runs: 'T\u00e2ches' };
  const agTabNames = { general: 'Moteur & Budget', prompt: 'Prompt', skills: 'Skills', mcp: 'Serveurs MCP', files: 'Fichiers bruts' };
  if (target.kind === 'swarm-tab') {
    return 'Revenir \u00e0 ' + (tabNames[target.tab] || target.tab);
  }
  if (target.kind === 'agent') {
    const sub = agTabNames[target.agentTab] || '';
    return 'Revenir \u00e0 ' + (target.name || 'agent') + (sub ? ' (' + sub + ')' : '');
  }
  if (target.kind === 'resident') {
    const sub = agTabNames[target.agentTab] || '';
    return 'Revenir \u00e0 ' + (target.label || target.id) + (sub ? ' (' + sub + ')' : '');
  }
  return 'Revenir \u00e0 l\u2019\u00e9tape pr\u00e9c\u00e9dente';
}

function swarmSetTab(tab, opts) {
  const next = (!tab || tab === 'overview') ? 'hive' : tab;
  if (!(opts && opts.fromHistory) && (next !== swarmTab || swarmInspectedAgent)) {
    swarmPushNav();
  }
  swarmTab = next;
  renderSwarmView();
  if (swarmTab === 'console' && swarmConsoleTarget.startsWith('res:')) {
    swarmEnsureResidentHistory(swarmConsoleTarget.slice(4));
  }
}

function swarmQuickCreate(instId) {
  swarmPushNav();
  swarmInspectedAgent = null;
  if (instId) swarmNewInst = instId;
  swarmTab = 'agents';
  swarmCreateOpen = true;
  renderSwarmView();
  const st = document.getElementById('swCreateStudio');
  if (st && st.scrollIntoView) st.scrollIntoView({block: 'nearest'});
  const inp = document.getElementById('swNewName');
  if (inp) inp.focus();
}

function swarmNewClassChange(el) {
  swarmNewClass = (el && el.value) || 'coder';
  const prevImg = document.querySelector('#swNewClsPrev img');
  if (prevImg) prevImg.setAttribute('src', swarmLogoUrl(swarmNewClass, 'resident', swarmNewClass));
}

function swarmAllAgents() {
  const out = [];
  if (!swarmData) return out;
  for (const inst of (swarmData.instances || [])) {
    for (const a of (inst.agents || [])) {
      out.push(Object.assign({}, a, {
        _instanceId: inst.id,
        _instanceLabel: inst.label,
        _instanceState: inst.state,
      }));
    }
  }
  return out;
}

function swarmInstHostScope(instId) {
  if (!instId || !swarmData || !Array.isArray(swarmData.instances)) return '';
  const inst = swarmData.instances.find(i => i.id === instId);
  if (!inst) return '';
  if (inst.host) return String(inst.host).toLowerCase();
  if (inst.url) {
    try { return new URL(inst.url).hostname.toLowerCase(); } catch (_) {}
  }
  return '';
}

function swarmFindResidentFor(agentName, instId) {
  if (!swarmData || !agentName) return null;
  const low = String(agentName).toLowerCase();
  const matches = (swarmData.residents || []).filter(r =>
    (r.agent && r.agent.toLowerCase() === low) ||
    (r.label && r.label.toLowerCase() === 'swarm-' + low)
  );
  if (!matches.length) return null;
  if (instId && matches.length > 1) {
    const scope = swarmInstHostScope(instId);
    if (scope) {
      const scoped = matches.find(r => {
        if (!r.url) return false;
        try {
          const h = new URL(r.url).hostname.toLowerCase();
          return h === scope || ((scope === '127.0.0.1' || scope === 'localhost') && (h === '127.0.0.1' || h === 'localhost'));
        } catch (_) { return false; }
      });
      if (scoped) return scoped;
    }
  }
  return matches[0];
}

function swarmCaptureInputs(root) {
  const snap = {};
  if (!root) return snap;
  root.querySelectorAll('input[id], textarea[id], select[id]').forEach(el => {
    if (el.type === 'checkbox') snap[el.id] = {checked: el.checked};
    else snap[el.id] = {value: el.value};
  });
  return snap;
}

function swarmRestoreInputs(root, snap, within) {
  if (!root || !snap) return;
  const skipIds = new Set([
    'swNewRunner', 'swNewInst', 'swNewClass', 'swCfgEditor', 'swConsoleTarget', 'swCfgAgentSel',
    'swInstSel', 'swRunFilter', 'swStateFilter',
  ]);
  for (const id of Object.keys(snap)) {
    if (skipIds.has(id)) continue;
    const el = document.getElementById(id);
    if (!el) continue;
    // Rendu partiel : un champ qui n'a pas été recréé garde sa valeur, son focus et son curseur.
    if (within && !within(el)) continue;
    const s = snap[id];
    if (el.type === 'checkbox' && typeof s.checked === 'boolean') {
      el.checked = s.checked;
    } else if (el.tagName === 'SELECT' && typeof s.value === 'string') {
      if ([...el.options].some(o => o.value === s.value)) el.value = s.value;
    } else if (typeof s.value === 'string') {
      el.value = s.value;
    }
  }
}

function renderSwarmBanners(insts, agents, anns) {
  const parts = [];
  for (const inst of insts) {
    if (inst.locked && !inst.paired) {
      parts.push(`<div class="sw-banner is-warn">
        <div class="sw-banner-l">${ic('lock')} <div><b>${esc(inst.label)}</b> est verrouill&eacute; par signature Ed25519 (RFC 9421) &mdash; appairez-le pour lister et piloter ses agents.</div></div>
        <div class="sw-banner-acts">
          <button type="button" class="primary" data-act="server-pair" data-id="${esc(inst.id)}">${ic('lock')} Appairer</button>
          <button type="button" data-act="select" data-id="${esc(inst.id)}">Fiche serveur</button>
        </div>
      </div>`);
    } else if (inst.state !== 'UP') {
      parts.push(`<div class="sw-banner is-warn">
        <div class="sw-banner-l"><span class="dot ${esc(inst.state)}"></span> <div>L'orchestrateur <b>${esc(inst.label)}</b> est actuellement <b>${esc(inst.state)}</b>.</div></div>
        <div class="sw-banner-acts">
          <button type="button" class="primary" data-act="row-act" data-op="start" data-id="${esc(inst.id)}">${ic('play')} D&eacute;marrer</button>
          <button type="button" data-act="select" data-id="${esc(inst.id)}">Fiche serveur</button>
        </div>
      </div>`);
    } else if (inst.error) {
      parts.push(`<div class="sw-banner is-err">
        <div class="sw-banner-l">${ic('warn')} <div><b>${esc(inst.label)}</b> &mdash; erreur lors de l'interrogation MCP : <code>${esc(inst.error)}</code>${inst.stale_agents ? ' (liste en cache affich&eacute;e)' : ''}</div></div>
        <div class="sw-banner-acts">
          <button type="button" data-act="swarm-refresh">${ic('refresh')} R&eacute;essayer</button>
          <button type="button" data-act="select" data-id="${esc(inst.id)}">Fiche serveur</button>
        </div>
      </div>`);
    }
  }

  for (const a of anns) {
    parts.push(`<div class="sw-banner">
      <div class="sw-banner-l"><span class="tag swarm-res">D&Eacute;TECT&Eacute;</span> <div>Agent r&eacute;sident <b>${esc(a.name)}</b> actif sur le port <code>:${esc(String(a.port || '?'))}</code>${a.version ? ` (v${esc(a.version)})` : ''} mais non suivi.</div></div>
      <div class="sw-banner-acts">
        <button type="button" class="primary" data-act="follow-ann" data-name="${esc(a.name)}" data-port="${esc(String(a.port || ''))}">Suivre dans MCP Control</button>
      </div>
    </div>`);
  }

  const upHealthy = insts.filter(i => i.state === 'UP' && !i.error && !(i.locked && !i.paired));
  if (upHealthy.length > 0 && agents.length === 0 && swarmTab !== 'agents') {
    parts.push(`<div class="sw-banner is-ok">
      <div class="sw-banner-l">${swarmIconSvg('ic-hornet', 'coordinator', 'resident', 'coordinator')} <div><b>${esc(upHealthy[0].label)}</b> est actif et pr&ecirc;t, mais aucun agent persistant n'est encore configur&eacute;.</div></div>
      <div class="sw-banner-acts">
        <button type="button" class="primary" data-act="swarm-quick-create">+ Cr&eacute;er mon premier agent</button>
      </div>
    </div>`);
  }
  return parts.join('');
}

function swarmIsInstalled(insts) {
  return Boolean(
    (Array.isArray(insts) && insts.length > 0) ||
    (state && Array.isArray(state.servers) && state.servers.some(s => s.id === 'store-swarm-control' || s.swarm_kind === 'instance'))
  );
}

function renderSwarmInstallPrompt() {
  const ver = (typeof storeVersions !== 'undefined' && storeVersions && storeVersions['swarm-control']) || '';
  return `<div class="sw-install-card" role="region" aria-label="Installer Swarm Control">
    <div class="sw-install-l">
      <div class="sw-install-ico">${swarmIconSvg('ic-hornet')}</div>
      <div class="sw-install-body">
        <div class="sw-install-title">
          <b>Swarm Control n'est pas install&eacute;</b>
          <span class="tag swarm">Natif &middot; LiteMCP</span>
          ${ver ? `<span class="d-meta-pill">v${esc(ver)}</span>` : ''}
        </div>
        <p class="sw-install-desc">Installez l'orchestrateur multi-agents natif pour cr&eacute;er et piloter vos agents persistants (${esc(swarmNativeRunnerList())}, runners g&eacute;n&eacute;riques) avec m&eacute;moire et protocole A2A. Le binaire officiel est t&eacute;l&eacute;charg&eacute; depuis GitHub Releases et v&eacute;rifi&eacute; par SHA-256.</p>
      </div>
    </div>
    <div class="sw-install-acts">
      <button type="button" class="primary" data-act="swarm-install"${swarmInstalling ? ' disabled' : ''}>${swarmInstalling ? '<span class="spin">' + ic('refresh') + '</span> Installation en cours&hellip;' : ic('download') + ' Installer Swarm Control'}</button>
      <button type="button" data-act="open-store-update" data-store-id="swarm-control">${ic('store')} Voir dans la Boutique</button>
      <button type="button" data-act="scan">${ic('search')} Scanner les ports</button>
    </div>
  </div>`;
}

async function swarmInstallOrchestrator(btn) {
  if (swarmInstalling) return;
  const sshHosts = (state && state.settings && Array.isArray(state.settings.ssh_hosts)) ? state.settings.ssh_hosts : [];
  let targetHost = 'local';
  if (sshHosts.length > 0 && typeof askConfirm === 'function' && typeof storeMachineOptions === 'function') {
    const res = await askConfirm({
      title: 'Installer \u00ab Swarm Control \u00bb',
      msg: 'Choisissez la machine sur laquelle installer Swarm Control :',
      inputs: [{id: 'host', label: 'Machine cible', type: 'select', value: 'local', options: storeMachineOptions()}],
      okLabel: 'Installer',
    });
    if (!res || typeof res !== 'object') return;
    if (res.host) targetHost = res.host;
  }
  swarmInstalling = true;
  const origHtml = btn ? btn.innerHTML : '';
  if (btn && !btn.closest('.sw-wrap')) {
    btn.disabled = true;
    btn.innerHTML = '<span class="spin">' + ic('refresh') + '</span> Installation\u2026';
  }
  renderSwarmView(false);
  try {
    const body = {action: 'install_store', id: 'swarm-control'};
    if (targetHost !== 'local') body.host = targetHost;
    const j = await postAction(body, {quiet: true});
    if (j && j.ok) {
      if (j.version && typeof storeVersions !== 'undefined') {
        if (!storeVersions) storeVersions = {};
        storeVersions['swarm-control'] = j.version;
      }
      const where = targetHost !== 'local' ? (' sur ' + targetHost) : '';
      toast('Swarm Control' + (j.version ? ' ' + fmtStoreVer(j.version) : '') + ' install\u00e9' + where + ' \u2014 d\u00e9marrage en cours\u2026', 'ok');
      _sigServers = '';
      _sigSwarm = '';
      await load();
      await swarmRefresh(false);
    } else {
      const err = (j && j.error) || 'installation impossible';
      toast(err, 'err', /antivirus/i.test(err) ? 12000 : 4500);
    }
  } finally {
    swarmInstalling = false;
    if (btn && document.body.contains(btn) && !btn.closest('.sw-wrap')) {
      btn.disabled = false;
      btn.innerHTML = origHtml;
    }
    renderSwarmView(false);
  }
}

function swarmInvalidateRender() {
  _sigSwarm = '';
}

function swarmEffectiveState(item) {
  if (!item) return 'DOWN';
  if (typeof byId === 'function' && item.id) {
    const live = byId(item.id);
    if (live && live.state) return live.state;
  }
  return item.state || 'DOWN';
}
function swarmExtraCompiledList() {
  if (typeof swarmCompiledSidebarMap !== 'function') return [];
  const byHost = swarmCompiledSidebarMap();
  const out = [];
  for (const h of Object.keys(byHost)) {
    // Filtre « Machine » global : n'inclure que la machine choisie.
    if (swarmMachine !== 'all' && h !== swarmMachine) continue;
    for (const a of byHost[h]) out.push(a);
  }
  return out;
}
function swarmResidentEndpoint(r) {
  const live = (typeof byId === 'function' && r && r.id) ? byId(r.id) : null;
  if (live && live.transport === 'http' && live.transport_info) {
    const h = live.transport_info.host;
    const p = live.transport_info.port;
    if (h && typeof isLoopbackHost === 'function' && !isLoopbackHost(h)) return `${h}:${p}`;
    if (p != null) return `:${p}`;
  }
  if (r && r.url) {
    try {
      const u = new URL(r.url);
      const p = u.port || (u.protocol === 'https:' ? '443' : '80');
      if (u.hostname && typeof isLoopbackHost === 'function' && !isLoopbackHost(u.hostname)) {
        return `${u.hostname}:${p}`;
      }
      return `:${p}`;
    } catch (_) {
      return String(r.url).replace(/^https?:\/\//i, '');
    }
  }
  return '';
}
function swarmViewSignature(insts, ress, anns, agents, jobs) {
  const feedKey = swarmConsoleTarget || '_default';
  const feedsLen = Object.keys(swarmFeedsByTarget).sort().map(k => k + ':' + swarmFeedsByTarget[k].length).join(',');
  return JSON.stringify({
    swarmTab,
    swarmNavLen: swarmNavHistory.length,
    swarmLive,
    swarmLoading: !swarmData && swarmLoading,
    swarmA2aFilter,
    swarmSelectedInst,
    swarmFilterAllInsts,
    swarmNewInst,
    swarmFilterRunner,
    swarmFilterState,
    swarmSearch,
    swarmCreateOpen,
    swarmCreating,
    swarmInstalling,
    swarmNewTemplate,
    swarmNewClass,
    swarmNewRunner,
    swarmHarnessTab,
    swarmHarnessHost,
    swarmMachine,
    remoteHarnessSig: Object.entries(swarmRemoteHarnesses).map(([h, v]) => [
      h,
      Boolean(v && v.loading),
      (v && v.error) || '',
      (v && v.hermes && v.hermes.version) || '',
      (v && v.claude && v.claude.version) || '',
    ]),
    swarmHarnessBusy,
    swarmHarnessUpdateOut,
    scLatest: swarmOrchLatestVersion(),
    scUpdating: [...swarmOrchUpdating].sort().join(','),
    instVers: insts.map(i => [i.id, i.version || '', i.state || '']),
    swarmGuideOpen,
    swarmAutoclawSearch,
    swarmAutoclawFilter,
    swarmAutoclawBusy,
    acDoc: Boolean(swarmAutoclawDoctor),
    acInsp: swarmAutoclawInspect ? swarmAutoclawInspect.name : '',
    acLive: swarmAutoclawLive ? (swarmAutoclawLive.profiles || []).length : 0,
    harnesses: ['antigravity', 'autoclaw', 'hermes', 'claude', 'opencode', 'grokbot'].map(k => {
      const m = swarmHarnessMetaFor(k);
      return [
        k,
        m.installed !== false,
        m.version || '',
        m.update_available || false,
        m.models_live || false,
        m.probing || false,
        Array.isArray(m.models) ? m.models.length : 0,
        Array.isArray(m.profiles) ? m.profiles.length : 0,
        Array.isArray(m.auth_providers) ? m.auth_providers.length : 0,
        m.auth_mode || '',
        m.channel || '',
        m.active_profile || '',
      ];
    }),
    swarmConsoleTarget,
    feedKey,
    feedsLen,
    a2aLen: swarmA2aEvents.length,
    swarmCfgAgent,
    swarmCfgRunner,
    swarmCfgFile,
    swarmCfgDirty,
    swarmInspectedAgent,
    swarmAgentTab,
    swarmMcpSearch,
    swarmMcpCustomOpen,
    swarmMcpCustomType,
    swarmSkillAddOpen,
    swarmPromptDirty,
    swarmSkillDirty,
    cfgName: swarmCfgData && swarmCfgData.name,
    cfgRo: swarmCfgData && swarmCfgData.read_only,
    cfgFilesKeys: swarmCfgData && swarmCfgData.files ? Object.keys(swarmCfgData.files).sort().join(',') : '',
    cfgFilesLen: swarmCfgData && swarmCfgData.files ? JSON.stringify(swarmCfgData.files).length : 0,
    swarmResidentLive,
    swarmResLogsOpen,
    swarmResMemOpen,
    swarmResBridgeOpen,
    swarmStreamOut,
    anns: anns.map(a => `${a.name}:${a.port}`),
    insts: insts.map(i => ({
      id: i.id,
      st: swarmEffectiveState(i),
      ver: i.version,
      err: i.error,
      tpl: (i.templates || []).length,
      ag: (i.agents || []).map(a => [a.name, a.runner, a.running, a.resident, a.class, a.model, a.hasSession]),
      runs: (i.runs || []).map(r => [r.runId || r.id, r.status || r.state]),
    })),
    ress: ress.map(r => ({id: r.id, st: swarmEffectiveState(r), cls: r.swarm_class, err: r.error, s: r.status})),
    extraCompiled: swarmExtraCompiledList().map(a => [a._hostKey || '', a.name || '', (a.resident && a.resident.url) || '']),
    jobs: jobs.slice(0, 15).map(j => ({id: j.id, st: j.status, ms: j.elapsed_ms})),
  });
}

/* Rendu par zones : seules les zones dont le HTML a changé sont remplacées.
   Un MutationObserver invalide une zone modifiée hors rendu (bouton passé en
   « chargement… », badge ajouté) pour qu'elle soit reconstruite au rendu suivant. */
let _swPartsCache = {};
let _swPartsObserver = null;
function swarmPartsObserve(wrap) {
  if (typeof MutationObserver !== 'function') return;
  if (!_swPartsObserver) {
    _swPartsObserver = new MutationObserver(records => {
      for (const rec of records) {
        const node = rec.target.nodeType === 1 ? rec.target : rec.target.parentElement;
        const part = node && node.closest ? node.closest('[data-sw-part]') : null;
        if (part) delete _swPartsCache[part.dataset.swPart];
      }
    });
  }
  _swPartsObserver.disconnect();
  _swPartsObserver.observe(wrap, {subtree: true, childList: true, attributes: true, characterData: true});
}
function swarmApplyParts(contentEl, parts) {
  const names = parts.map(p => p[0]).join(',');
  const wrap = contentEl.querySelector(':scope > .sw-wrap');
  if (_swPartsObserver) _swPartsObserver.takeRecords().forEach(rec => {
    const node = rec.target.nodeType === 1 ? rec.target : rec.target.parentElement;
    const part = node && node.closest ? node.closest('[data-sw-part]') : null;
    if (part) delete _swPartsCache[part.dataset.swPart];
  });
  if (!wrap || wrap.dataset.parts !== names) {
    if (_swPartsObserver) _swPartsObserver.disconnect();
    contentEl.innerHTML = `<div class="sw-wrap" data-parts="${esc(names)}">${parts.map(([n, h]) => `<div class="sw-part" data-sw-part="${esc(n)}">${h || ''}</div>`).join('')}</div>`;
    _swPartsCache = {};
    parts.forEach(([n, h]) => { _swPartsCache[n] = h || ''; });
    swarmPartsObserve(contentEl.querySelector(':scope > .sw-wrap'));
    return null;
  }
  if (_swPartsObserver) _swPartsObserver.disconnect();
  const changed = new Set();
  for (const [n, h] of parts) {
    const html = h || '';
    if (_swPartsCache[n] === html) continue;
    const el = wrap.querySelector(`:scope > [data-sw-part="${n}"]`);
    if (!el) continue;
    el.innerHTML = html;
    _swPartsCache[n] = html;
    changed.add(n);
  }
  swarmPartsObserve(wrap);
  return changed;
}

/* Machine d'une instance / d'un résident : 'local' ou l'IP SSH. */
function swarmInstMachine(inst) {
  const h = String((inst && inst.host) || '').trim();
  return (h && !isLoopbackHost(h)) ? h : 'local';
}
function swarmResMachine(r) {
  const live = (typeof byId === 'function' && r && r.id) ? byId(r.id) : null;
  if (live && typeof hostOf === 'function') return hostOf(live);
  return swarmInstMachine(r);
}

/* Barre « Machine » commune à tous les onglets (affichée dès qu'une machine SSH existe). */
function renderSwarmMachineBar(allInsts) {
  const hosts = swarmHarnessHosts(allInsts);
  if (hosts.length < 2) return '';
  const counts = {};
  allInsts.forEach(i => { const m = swarmInstMachine(i); counts[m] = (counts[m] || 0) + 1; });
  const btn = (id, icon, badge, label, tip) => {
    const sel = swarmMachine === id;
    return `<button type="button" class="sw-scope-btn ${sel ? 'is-sel' : ''}" role="radio" aria-checked="${sel ? 'true' : 'false'}" data-act="swarm-machine" data-machine="${esc(id)}" title="${esc(tip)}">${icon}${badge}<span>${esc(label)}</span>${counts[id] ? `<span class="sw-tab-badge" title="${esc(String(counts[id]))} orchestrateur${plS(counts[id])}">${esc(String(counts[id]))}</span>` : ''}</button>`;
  };
  return `<div class="sw-scope-bar sw-machine-bar" role="radiogroup" aria-label="Machine affich&eacute;e dans Swarm Control">
    <span class="sw-scope-lbl">Machine :</span>
    <div class="sw-toolbar">
      ${btn('all', ic('activity'), '', 'Toutes', 'Afficher les orchestrateurs et agents de toutes les machines')}
      ${hosts.map(h => btn(h.id, h.isRemote ? ic('globe') : ic('monitor'), h.isRemote ? '<span class="tag sw-a2a">SSH</span>' : '<span class="tag sw-idle">LOCAL</span>', h.label, h.isRemote ? 'Uniquement la machine SSH ' + h.sub + ' (orchestrateurs, agents, moteurs IA)' : 'Uniquement cette machine (orchestrateurs, agents, moteurs IA)')).join('')}
    </div>
  </div>`;
}

function swarmSetMachine(id) {
  const next = (id && String(id).trim()) || 'all';
  swarmMachine = next;
  const insts = (swarmData && swarmData.instances) || [];
  if (next === 'all') {
    swarmFilterAllInsts = true;
    renderSwarmView(false);
    return;
  }
  const onMachine = insts.filter(i => swarmInstMachine(i) === next);
  if (onMachine.length === 1) {
    swarmFilterAllInsts = false;
    swarmSelectedInst = onMachine[0].id;
  } else {
    swarmFilterAllInsts = true;
  }
  const up = onMachine.find(i => swarmEffectiveState(i) === 'UP') || onMachine[0];
  if (up) swarmNewInst = up.id;
  if (typeof renderServers === 'function') renderServers();
  // Les moteurs IA suivent la même machine (charge les infos SSH si besoin, puis rend).
  swarmSetHarnessHost(next);
}

