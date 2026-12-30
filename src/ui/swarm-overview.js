function renderSwarmView(skipIfSame) {
  const contentEl = document.getElementById('content');
  if (!contentEl || activeView !== 'swarm') return;

  const allInsts = (swarmData && swarmData.instances) || [];
  const allRess = (swarmData && swarmData.residents) || [];
  const anns = ((swarmData && swarmData.announcements) || []).filter(a => !a.followed && a.swarm_kind === 'resident');
  const allAgents = swarmAllAgents();
  const jobs = (swarmData && swarmData.jobs) || [];
  // Filtre « Machine » : la machine choisie peut avoir disparu (hôte SSH retiré) → retour à « Toutes ».
  if (swarmMachine !== 'all' && !swarmHarnessHosts(allInsts).some(h => h.id === swarmMachine)) swarmMachine = 'all';
  const byMachine = swarmMachine !== 'all';
  const insts = byMachine ? allInsts.filter(i => swarmInstMachine(i) === swarmMachine) : allInsts;
  const instIds = new Set(insts.map(i => i.id));
  const ress = byMachine ? allRess.filter(r => swarmResMachine(r) === swarmMachine) : allRess;
  const agents = byMachine ? allAgents.filter(a => !a._instanceId || instIds.has(a._instanceId)) : allAgents;

  const nextSig = swarmViewSignature(insts, ress, anns, agents, jobs);
  if (skipIfSame && nextSig === _sigSwarm && contentEl.querySelector('.sw-wrap')) {
    return;
  }
  _sigSwarm = nextSig;

  const savedInputs = swarmCaptureInputs(contentEl);
  const moreWasOpen = Boolean(contentEl.querySelector('details.sw-more[open]'));
  if (contentEl.querySelector('.sw-par-runner')) swarmSyncParallelDraftFromDom();
  const prevScroll = {
    timeline: contentEl.querySelector('.sw-timeline')?.scrollTop ?? null,
    memHits: contentEl.querySelector('.sw-mem-hits')?.scrollTop ?? null,
    streamPre: contentEl.querySelector('.sw-stream-pre')?.scrollTop ?? null,
    cfgEd: document.getElementById('swCfgEditor')?.scrollTop ?? null,
    feed: document.getElementById('swConsoleFeed')?.scrollTop ?? null,
  };
  delete contentEl.dataset.srvId;

  const upInsts = insts.filter(i => swarmEffectiveState(i) === 'UP');
  const resUp = ress.filter(r => swarmEffectiveState(r) === 'UP').length;
  const extraCompiled = swarmExtraCompiledList();
  const totalRes = ress.length + extraCompiled.length;
  const runningJobs = jobs.filter(j => j.status === 'running').length;
  const activeRuns = insts.reduce((acc, i) => acc + ((i.runs || []).length), 0);
  const totalTurns = ress.reduce((acc, r) => acc + (((swarmResidentLive[r.id] || r.status || {}).turnsDone) || 0), 0);

  const storeInstalled = swarmIsInstalled(allInsts);
  const primaryInst = upInsts.find(i => !i.via_ssh) || upInsts[0] || insts.find(i => !i.via_ssh) || insts[0] || null;

  let primaryCta = '';
  if (!storeInstalled) {
    primaryCta = ''; // un seul bouton d'installation : celui du bandeau
  } else if (primaryInst && primaryInst.state !== 'UP') {
    primaryCta = `<button type="button" class="primary" data-act="row-act" data-op="start" data-id="${esc(primaryInst.id)}">${ic('play')} D&eacute;marrer Swarm</button>`;
  } else {
    primaryCta = `<button type="button" class="primary" data-act="swarm-quick-create">+ Nouvel agent</button>`;
  }

  const runnerCounts = {};
  agents.forEach(a => { const r = a.runner || 'claude'; runnerCounts[r] = (runnerCounts[r] || 0) + 1; });
  const runnerSub = Object.keys(runnerCounts).length
    ? Object.entries(runnerCounts).map(([k, n]) => `${n} ${k}`).join(' \u00b7 ')
    : 'claude \u00b7 hermes \u00b7 antigravity \u00b7 autoclaw \u00b7 opencode \u00b7 grokbot';

  const instKpiCls = upInsts.length > 0 ? 'accent-ok' : (insts.length > 0 ? 'accent-warn' : '');
  const instKpiVal = insts.length > 0 ? `${upInsts.length}/${insts.length} UP` : 'Absent';
  const instAddr = primaryInst && primaryInst.url
    ? primaryInst.url.replace(/^https?:\/\/(?:127\.0\.0\.1|localhost)/i, '').replace(/^https?:\/\//, '')
    : '';
  const instKpiSub = primaryInst
    ? `${primaryInst.label}${primaryInst.version ? ' \u00b7 v' + primaryInst.version : ''}${instAddr ? ' \u00b7 ' + instAddr : ''}`
    : 'ports 23080\u201323099';
  const instKpiTip = primaryInst && primaryInst.url
    ? `${primaryInst.label} \u00b7 ${primaryInst.url}`
    : instKpiSub;

  let bodyHtml = '';
  if (!swarmData && swarmLoading) {
    bodyHtml = `<div class="loading-card" role="status"><span class="spin">${ic('refresh')}</span><span>Interrogation de l'essaim Swarm-control&hellip;</span></div>`;
  } else if (swarmTab === 'hive') {
    bodyHtml = renderSwarmHiveTab(insts, ress, agents, jobs);
  } else if (swarmTab === 'agents') {
    bodyHtml = renderSwarmAgentsTab(insts, agents);
  } else if (swarmTab === 'harnesses') {
    bodyHtml = renderSwarmHarnessesTab(allInsts, agents);
  } else if (swarmTab === 'console') {
    bodyHtml = renderSwarmConsoleTab(insts, ress, agents, jobs);
  } else if (swarmTab === 'runs') {
    bodyHtml = renderSwarmRunsTab(insts, agents, jobs);
  }

  const swarmBooting = !swarmData && swarmLoading; // 1re interrogation en cours : ne rien affirmer
  const showGuide = swarmBooting ? false : swarmGuideOpen === null
    ? (storeInstalled && agents.length === 0)
    : Boolean(swarmGuideOpen);

  const swParts = [
    ['head', `    <div class="sw-head">
      <div class="sw-head-l">
        <div class="sw-head-ico">${swarmIconSvg('ic-hornet')}</div>
        <div class="sw-head-txt">
          <h1 class="sw-head-title">Essaim Swarm <span class="tag swarm">Natif &middot; LiteMCP</span>${primaryInst && primaryInst.version ? `<span class="d-meta-pill">v${esc(primaryInst.version)}</span>` : ''}</h1>
          <div class="sw-head-sub">Orchestration d&rsquo;agents IA persistants</div>
        </div>
      </div>
      <div class="sw-head-acts">
        ${(swarmNavHistory.length > 0 && !(swarmTab === 'agents' && swarmInspectedAgent)) ? `<button type="button" class="sw-back-btn" data-act="swarm-agent-back" title="${esc(swarmBackHintLabel())}">&larr; Pr&eacute;c&eacute;dent</button>` : ''}
        <button type="button" class="sw-live-btn ${swarmLive ? 'is-on' : ''}" data-act="swarm-live-toggle" aria-pressed="${swarmLive ? 'true' : 'false'}" title="Rafra&icirc;chissement automatique (5 s si une t&acirc;che tourne, sinon 20 s)"><span class="sw-live-dot" aria-hidden="true"></span><span>${swarmLive ? 'LIVE' : 'Live OFF'}</span></button>
        <button type="button" class="${showGuide ? 'sel' : ''}" data-act="swarm-guide-toggle" aria-pressed="${showGuide ? 'true' : 'false'}" title="Afficher ou masquer le guide de d&eacute;marrage en 3 &eacute;tapes">${ic('star')} Guide</button>
        <button type="button" data-act="swarm-refresh" title="Rafra&icirc;chir maintenant">${ic('refresh')} Actualiser</button>
        <details class="sw-more">
          <summary title="Autres actions" aria-label="Autres actions">&hellip;</summary>
          <div class="sw-more-menu" role="menu">
            <button type="button" role="menuitem" data-act="scan" title="Scanner les ports locaux (23080&ndash;23099)">${ic('search')} Scanner les ports</button>
            <button type="button" role="menuitem" data-act="swarm-sync-logos" title="Synchroniser les logos SVG officiels depuis GitHub">${ic('tag')} Synchroniser les logos</button>
            <button type="button" role="menuitem" data-act="store-check-versions" title="Interroger GitHub Releases pour les derni&egrave;res versions publi&eacute;es">${ic('refresh')} V&eacute;rifier les versions</button>
          </div>
        </details>
        <span class="sw-act-sep" aria-hidden="true"></span>
        ${primaryCta}
      </div>
    </div>`],
    ['machine', (storeInstalled && !swarmBooting) ? renderSwarmMachineBar(allInsts) : ''],
    ['install', (!storeInstalled && !swarmBooting) ? renderSwarmInstallPrompt() : ''],
    ['guide', showGuide ? renderSwarmQuickGuide(insts, ress, agents) : ''],
    ['banners', renderSwarmBanners(insts, agents, anns)],
    ['kpis', (!storeInstalled || swarmBooting || swarmTab !== 'hive') ? '' : `<div class="sw-kpis">
      <button type="button" class="sw-kpi is-link ${instKpiCls}" data-act="swarm-kpi-jump" data-target="hive" title="Voir les orchestrateurs Swarm-control (clic droit sur une carte pour configurer)">
        <div class="k-head"><span class="k-lbl">Orchestrateurs</span><span class="dot ${upInsts.length > 0 ? 'UP' : 'DOWN'}"></span></div>
        <span class="k-val">${esc(instKpiVal)}</span>
        <span class="k-sub" title="${esc(instKpiTip)}">${esc(instKpiSub)}</span>
      </button>
      <button type="button" class="sw-kpi is-link accent-cyan" data-act="swarm-kpi-jump" data-target="residents" title="Agents d&eacute;marr&eacute;s en continu avec session et m&eacute;moire &mdash; cliquer pour les voir">
        <div class="k-head"><span class="k-lbl" title="Agents r&eacute;sidents : d&eacute;marr&eacute;s en continu avec session et m&eacute;moire">Agents actifs</span><span class="dot ${resUp > 0 ? 'UP' : 'PAUSED'}"></span></div>
        <span class="k-val">${esc(String(resUp))}/${esc(String(totalRes))}</span>
        <span class="k-sub">${resUp > 0 ? 'en ligne' : (totalRes ? 'aucun en ligne' : 'aucun d&eacute;marr&eacute;')}</span>
      </button>
      <button type="button" class="sw-kpi is-link accent-orange" data-act="swarm-kpi-jump" data-target="agents" title="Voir tous vos agents configur&eacute;s ou en cr&eacute;er un nouveau">
        <div class="k-head"><span class="k-lbl">Agents</span><span class="dot ${agents.length > 0 ? 'UP' : 'PAUSED'}"></span></div>
        <span class="k-val">${esc(String(agents.length))}</span>
        <span class="k-sub">${esc(runnerSub)}</span>
      </button>
      <button type="button" class="sw-kpi is-link accent-purple" data-act="swarm-kpi-jump" data-target="runs" title="Suivre les t&acirc;ches en cours ou lancer plusieurs agents en parall&egrave;le">
        <div class="k-head"><span class="k-lbl">T&acirc;ches</span><span class="dot ${(runningJobs + activeRuns) > 0 ? 'UP' : 'PAUSED'}"></span></div>
        <span class="k-val">${esc(String(runningJobs + activeRuns))} <span class="k-unit">en cours</span></span>
        <span class="k-sub">${anns.length ? esc(String(anns.length)) + ' annonce' + plS(anns.length) + ' &agrave; suivre' : esc(String(totalTurns)) + ' &eacute;change' + plS(totalTurns)}</span>
      </button>
    </div>`],
    ['tabs', `    <div class="sw-tabs" role="tablist" aria-label="Sections Swarm Control">
      <button type="button" class="sw-tab ${swarmTab==='hive'?'sel':''}" role="tab" aria-selected="${swarmTab==='hive'?'true':'false'}" data-act="swarm-tab" data-tab="hive" title="Orchestrateurs, agents actifs et activit&eacute; en direct">${ic('activity')}<span>Vue d'ensemble</span><span class="sw-tab-badge">${esc(String(totalRes))}</span></button>
      <button type="button" class="sw-tab ${swarmTab==='agents'?'sel':''}" role="tab" aria-selected="${swarmTab==='agents'?'true':'false'}" data-act="swarm-tab" data-tab="agents" title="Cr&eacute;er, configurer, d&eacute;marrer ou supprimer vos agents">${ic('monitor')}<span>Agents</span><span class="sw-tab-badge">${esc(String(agents.length))}</span></button>
      <button type="button" class="sw-tab ${swarmTab==='harnesses'?'sel':''}" role="tab" aria-selected="${swarmTab==='harnesses'?'true':'false'}" data-act="swarm-tab" data-tab="harnesses" title="Moteurs IA (local ou SSH) : versions, comptes et profils (${esc(swarmNativeRunnerList())})">${ic('lock')}<span>Moteurs IA</span>${swarmHarnessBadgeHtml()}</button>
      <button type="button" class="sw-tab ${swarmTab==='console'?'sel':''}" role="tab" aria-selected="${swarmTab==='console'?'true':'false'}" data-act="swarm-tab" data-tab="console" title="Discuter avec un agent et &eacute;diter ses fichiers ou outils MCP">${ic('terminal')}<span>Console</span></button>
      <button type="button" class="sw-tab ${swarmTab==='runs'?'sel':''}" role="tab" aria-selected="${swarmTab==='runs'?'true':'false'}" data-act="swarm-tab" data-tab="runs" title="Lancer une ou plusieurs t&acirc;ches en parall&egrave;le et suivre la sortie en direct">${ic('zap')}<span>T&acirc;ches</span>${(runningJobs + activeRuns) ? `<span class="sw-tab-badge">${esc(String(runningJobs + activeRuns))}</span>` : ''}</button>
    </div>`],
    // Aide permanente retirée (le rôle de chaque onglet est dans son info-bulle) : seul le
    // préalable bloquant reste affiché.
    ['help', (!upInsts.length && ['agents', 'console', 'runs'].includes(swarmTab)) ? `<div class="sw-tab-help" role="note"><b>&Agrave; faire d'abord :</b> ${storeInstalled ? 'd&eacute;marrez l&rsquo;orchestrateur Swarm (bouton en haut)' : 'installez Swarm Control (bouton ci-dessus)'} &mdash; cet onglet restera vide sinon.</div>` : ''],
    ['body', bodyHtml],
  ];
  const replaced = swarmApplyParts(contentEl, swParts);
  // Zone remplacée ? (null = tout a été reconstruit)
  const wasReplaced = name => replaced === null || replaced.has(name);
  const inReplaced = el => {
    if (replaced === null) return true;
    const part = el.closest('[data-sw-part]');
    return Boolean(part && replaced.has(part.dataset.swPart));
  };
  if (replaced !== null && replaced.size === 0) return;

  swarmRestoreInputs(contentEl, savedInputs, inReplaced);
  if (moreWasOpen && wasReplaced('head')) {
    const moreEl = contentEl.querySelector('details.sw-more');
    if (moreEl) moreEl.open = true;
  }
  const tlEl = contentEl.querySelector('.sw-timeline');
  if (tlEl && prevScroll.timeline != null) tlEl.scrollTop = prevScroll.timeline;
  const memEl = contentEl.querySelector('.sw-mem-hits');
  if (memEl && prevScroll.memHits != null) memEl.scrollTop = prevScroll.memHits;
  const stEl = contentEl.querySelector('.sw-stream-pre');
  if (stEl && prevScroll.streamPre != null) stEl.scrollTop = prevScroll.streamPre;
  const edEl = document.getElementById('swCfgEditor');
  if (edEl && prevScroll.cfgEd != null) edEl.scrollTop = prevScroll.cfgEd;
  const feedEl = document.getElementById('swConsoleFeed');
  if (feedEl) {
    const fSig = swarmConsoleTarget + ':' + swarmFeedFor(swarmConsoleTarget).length;
    if (fSig !== _lastSwarmFeedSig || prevScroll.feed == null) {
      feedEl.scrollTop = feedEl.scrollHeight;
      _lastSwarmFeedSig = fSig;
    } else {
      feedEl.scrollTop = prevScroll.feed;
    }
  }
}

function renderResBridgeDrawer(serverId, port) {
  const b = swarmResBridgeOpen[serverId];
  if (!b || !b.open || !port) return '';
  return `<div class="sw-bridge-box">
    <div class="sw-logs-head">
      <span>Pont HTTP <code>127.0.0.1:${esc(String(port))}</code></span>
      <div class="sw-toolbar">
        <button type="button" data-act="swarm-bridge-op" data-id="${esc(serverId)}" data-port="${esc(String(port))}" data-op="status">/status</button>
        <button type="button" data-act="swarm-bridge-op" data-id="${esc(serverId)}" data-port="${esc(String(port))}" data-op="health">/health</button>
        <button type="button" class="danger" data-act="swarm-bridge-op" data-id="${esc(serverId)}" data-port="${esc(String(port))}" data-op="reset">POST /reset</button>
        <button type="button" data-act="swarm-bridge-toggle" data-id="${esc(serverId)}" data-port="${esc(String(port))}">Fermer</button>
      </div>
    </div>
    <div class="sw-toolbar">
      <input id="swBrMsg_${esc(serverId)}" aria-label="Message HTTP POST /send" placeholder="Message HTTP POST /send&hellip;">
      <input id="swBrTok_${esc(serverId)}" aria-label="Token SWARM" type="password" placeholder="Token SWARM (opt.)">
      <label class="sw-check"><input type="checkbox" id="swBrAsync_${esc(serverId)}" checked> async (202)</label>
      <button type="button" class="primary" data-act="swarm-bridge-send" data-id="${esc(serverId)}" data-port="${esc(String(port))}">Envoyer /send</button>
      ${b.lastTurnId ? `<button type="button" data-act="swarm-bridge-turn" data-id="${esc(serverId)}" data-port="${esc(String(port))}" data-turn="${esc(b.lastTurnId)}">Lire /turn/${esc(b.lastTurnId)}</button>` : ''}
    </div>
    ${b.out ? `<pre class="sw-stream-pre">${escPre(b.out)}</pre>` : ''}
  </div>`;
}

function renderResLogsDrawer(serverId) {
  const lg = swarmResLogsOpen[serverId];
  if (!lg || !lg.open) return '';
  return `<div class="sw-logs-box">
    <div class="sw-logs-head">
      <span>Sortie du tour (${lg.live ? 'EN DIRECT' : 'dernier tour'} &middot; ${esc(String(lg.bytes || 0))} octets)</span>
      <div class="sw-toolbar">
        <button type="button" data-act="swarm-res-logs" data-id="${esc(serverId)}">Fermer</button>
      </div>
    </div>
    <pre class="sw-stream-pre">${escPre(lg.output || '(sortie vide)')}</pre>
  </div>`;
}

function renderResMemoryDrawer(serverId) {
  const mem = swarmResMemOpen[serverId];
  if (!mem || !mem.open) return '';
  const hits = mem.results || [];
  const hitsHtml = mem.loading
    ? '<div class="sw-empty">Recherche en cours&hellip;</div>'
    : (mem.err
        ? `<div class="sw-card-err">${esc(mem.err)}</div>`
        : (hits.length
            ? `<div class="sw-mem-hits">${hits.map(m => `<div class="sw-mem-hit">
                <div>
                  <div>${esc(m.text || '')}</div>
                  <div class="sw-mem-hit-meta">
                    ${m.agent ? `<span class="tag sw-runner">${esc(m.agent)}</span>` : ''}
                    ${(m.tags || []).map(t => `<span class="d-meta-pill">${esc(t)}</span>`).join('')}
                    ${m.score != null ? `<span>score ${esc(Number(m.score).toFixed(2))}</span>` : ''}
                  </div>
                </div>
                ${(m.id && mem.scope !== 'swarm') ? `<button type="button" class="danger" data-act="swarm-res-mem-forget" data-id="${esc(serverId)}" data-memid="${esc(m.id)}">Oublier</button>` : ''}
              </div>`).join('')}</div>`
            : `<div class="sw-empty">${mem.query ? 'Aucun souvenir trouv&eacute;.' : 'Saisissez une requ&ecirc;te pour interroger la m&eacute;moire JSONL de cet agent ou de l\'essaim.'}</div>`));
  return `<div class="sw-mem-box">
    <div class="sw-logs-head">
      <span>M&eacute;moire native (<code>memory_search</code> / <code>memory_store</code>)</span>
      <button type="button" data-act="swarm-res-mem-toggle" data-id="${esc(serverId)}">Fermer</button>
    </div>
    <div class="sw-toolbar">
      <input id="swMemQuery_${esc(serverId)}" aria-label="Mots-cl&eacute;s" placeholder="Mots-cl&eacute;s&hellip;" value="${esc(mem.query || '')}">
      <select id="swMemScope_${esc(serverId)}" aria-label="Port&eacute;e m&eacute;moire">
        <option value="self"${mem.scope === 'swarm' ? '' : ' selected'}>Agent (self)</option>
        <option value="swarm"${mem.scope === 'swarm' ? ' selected' : ''}>Essaim (swarm)</option>
      </select>
      <button type="button" class="primary" data-act="swarm-res-mem-search" data-id="${esc(serverId)}">Chercher</button>
    </div>
    ${hitsHtml}
    <div class="sw-toolbar">
      <input id="swMemText_${esc(serverId)}" aria-label="M&eacute;moriser un fait" placeholder="M&eacute;moriser un fait (aucun secret)&hellip;">
      <input id="swMemTags_${esc(serverId)}" aria-label="&Eacute;tiquettes" placeholder="tags (opt. a,b)">
      <button type="button" class="primary" data-act="swarm-res-mem-store" data-id="${esc(serverId)}">M&eacute;moriser</button>
    </div>
  </div>`;
}

function swarmOrchLatestVersion() {
  return (typeof storeVersions !== 'undefined' && storeVersions && storeVersions['swarm-control']) || '';
}

/* Version installée vs dernière release publiée, par machine (local / SSH). */
function swarmOrchUpdateInfo(inst) {
  const srv = (typeof byId === 'function' && inst && inst.id) ? byId(inst.id) : null;
  const cur = String((inst && inst.version) || (srv && srv.version) || '').trim();
  const latest = String(swarmOrchLatestVersion()).trim();
  const isRemote = Boolean(inst && inst.via_ssh);
  const host = isRemote ? String(inst.host || '').trim() : 'local';
  const hasUpdate = Boolean(cur && latest && isStoreVersionNewer(latest, cur));
  const ahead = Boolean(cur && latest && isStoreVersionNewer(cur, latest));
  // En local, l'action update_store ne connaît que l'entrée Boutique store-swarm-control.
  const canUpdate = isRemote ? Boolean(host) : (inst && inst.id === 'store-swarm-control');
  return {cur, latest, isRemote, host, hasUpdate, ahead, canUpdate};
}

function renderSwarmOrchVersion(inst) {
  const u = swarmOrchUpdateInfo(inst);
  const machine = u.isRemote
    ? `<span class="tag sw-a2a" title="Orchestrateur distant via SSH">SSH ${esc(u.host || 'distant')}</span>`
    : '<span class="tag sw-idle" title="Orchestrateur sur cette machine">LOCAL</span>';
  let status = '';
  if (!u.cur) {
    status = '<span class="sw-orch-ver-note">version inconnue</span>';
  } else if (u.hasUpdate) {
    status = `<span class="tag sw-busy" title="Derni&egrave;re release publi&eacute;e : ${esc(fmtStoreVer(u.latest))}">MAJ ${esc(fmtStoreVer(u.latest))}</span>`;
  } else if (u.ahead) {
    status = `<span class="tag swarm-res" title="Plus r&eacute;cente que la derni&egrave;re release publi&eacute;e (${esc(fmtStoreVer(u.latest))}) : compil&eacute;e depuis les sources">hors release</span>`;
  } else if (u.latest) {
    status = '<span class="tag swarm-res">&agrave; jour</span>';
  }
  return `<div class="sw-orch-ver">${machine}<span>v<b>${esc(u.cur ? u.cur.replace(/^v/i, '') : '?')}</b></span>${status}</div>`;
}

function renderSwarmOrchUpdateBtn(inst) {
  const u = swarmOrchUpdateInfo(inst);
  if (!u.hasUpdate) return '';
  const busy = swarmOrchUpdating.has(inst.id);
  const where = u.isRemote ? ` sur ${u.host}` : ' sur cette machine';
  if (!u.canUpdate) {
    return `<button type="button" data-act="open-store-update" data-store-id="swarm-control" data-host="${esc(u.host)}" title="Cet orchestrateur n'est pas g&eacute;r&eacute; par la Boutique : ouvrir la Boutique pour le mettre &agrave; jour">${ic('download')} MAJ via Boutique</button>`;
  }
  return `<button type="button" class="primary" data-act="swarm-orch-update" data-inst="${esc(inst.id)}" ${busy ? 'disabled' : ''} title="T&eacute;l&eacute;charger ${esc(fmtStoreVer(u.latest))} (SHA-256 v&eacute;rifi&eacute;) et red&eacute;marrer l'orchestrateur${esc(where)}">${busy ? '<span class="spin">' + ic('refresh') + '</span> Mise &agrave; jour&hellip;' : ic('download') + ' Mettre &agrave; jour ' + esc(fmtStoreVer(u.latest))}</button>`;
}

async function swarmOrchUpdate(btn) {
  const instId = btn && btn.dataset.inst;
  const insts = (swarmData && swarmData.instances) || [];
  const inst = insts.find(i => i.id === instId);
  if (!inst || swarmOrchUpdating.has(instId)) return;
  const u = swarmOrchUpdateInfo(inst);
  if (!u.canUpdate) return;
  swarmOrchUpdating.add(instId);
  renderSwarmView(false);
  try {
    await updateServerDirect('swarm-control', u.host, inst.id, null);
  } finally {
    swarmOrchUpdating.delete(instId);
    _sigSwarm = '';
    await swarmRefresh(false);
    renderSwarmView(false);
  }
}

function renderSwarmHiveTab(insts, ress, agents, jobs) {
  const edges = [];
  const timeline = [];

  for (const r of ress) {
    const st = swarmResidentLive[r.id] || r.status || {};
    const agName = r.agent || r.label;
    if (st.current && st.current.from) {
      edges.push({from: st.current.from, to: agName, label: `actif (${st.current.elapsedMs || 0} ms)`, active: true});
      timeline.push({
        ts: Date.now(),
        kind: 'a2a',
        from: st.current.from,
        to: agName,
        via: [],
        meta: `EN COURS \u00b7 run ${st.current.runId || '?'} \u00b7 ${st.current.elapsedMs || 0} ms \u00b7 file ${st.queueLength || 0}`,
        body: `Appel A2A actif vers ${agName}`,
        err: false,
      });
    }
    if (st.lastTurn) {
      timeline.push({
        ts: st.lastTurn.at ? Date.parse(st.lastTurn.at) || Date.now() - 1000 : Date.now() - 1000,
        kind: 'a2a',
        from: st.instance || 'swarm',
        to: agName,
        via: [],
        meta: `dernier tour \u00b7 ${st.lastTurn.ok ? 'OK' : 'ERREUR'} \u00b7 ${st.lastTurn.durationMs || 0} ms`,
        body: st.lastTurn.error ? String(st.lastTurn.error) : `Tour termin\u00e9 (${st.turnsDone || 0} au total)`,
        err: !st.lastTurn.ok,
      });
    }
  }

  for (const inst of insts) {
    for (const r of (inst.runs || [])) {
      const rid = r.runId || r.id || '';
      const aname = r.agentName || r.name || 'agent';
      timeline.push({
        ts: Date.now() - 500,
        kind: 'runs',
        from: inst.label,
        to: aname,
        via: [],
        meta: `run ${r.status || 'running'} \u00b7 ${rid}`,
        body: `Ex\u00e9cution sur ${inst.label}`,
        err: r.status === 'error' || r.status === 'failed',
        instId: inst.id,
        runId: rid,
        agentName: aname,
      });
    }
  }

  for (const j of jobs) {
    const isPar = j.kind === 'run_parallel';
    const r = j.result || {};
    const via = Array.isArray(r.via) ? r.via : [];
    if (via.length > 1) {
      for (let i = 0; i < via.length - 1; i++) {
        edges.push({from: via[i], to: via[i + 1], label: 'via A2A', active: j.status === 'running'});
      }
    }
    timeline.push({
      ts: (j.started_ts || 0) * 1000,
      kind: isPar ? 'orch' : 'a2a',
      from: 'mcp-control',
      to: j.agent || j.server_id,
      via,
      meta: `${j.kind} \u00b7 ${j.status}${j.elapsed_ms != null ? ' \u00b7 ' + j.elapsed_ms + ' ms' : ''}`,
      body: j.error ? j.error : (typeof r.reply === 'string' ? r.reply.slice(0, 280) : (j.prompt_preview || '')),
      err: j.status === 'error',
    });
  }

  for (const ev of swarmA2aEvents) timeline.push(ev);
  timeline.sort((a, b) => (b.ts || 0) - (a.ts || 0));

  const filteredEvents = timeline.filter(ev => {
    if (swarmA2aFilter === 'all') return true;
    if (swarmA2aFilter === 'err') return !!ev.err;
    return ev.kind === swarmA2aFilter;
  });

  const instNodes = insts.map(inst => {
    const effState = swarmEffectiveState(inst);
    const up = effState === 'UP';
    const agCount = (inst.agents || []).length;
    const runCount = (inst.runs || []).length;
    const stateCls = up ? 'sw-idle' : (effState === 'DISABLED' ? 'sw-disabled' : 'sw-off');
    const stateTxt = up ? 'EN LIGNE' : (effState === 'DISABLED' ? 'D\u00c9SACTIV\u00c9' : esc(effState));
    return `<div class="sw-node is-inst" data-inst="${esc(inst.id)}" title="Double-clic pour configurer &middot; Clic droit pour les actions rapides">
      <div class="sw-node-top">
        <div class="sw-node-l"><span class="dot ${esc(effState)}"></span>${swarmIconSvg('ic-hornet', inst.label, 'instance')}<span>${esc(inst.label)}</span></div>
        <div class="sw-toolbar">
          <span class="tag ${stateCls}">${stateTxt}</span>
          <button type="button" class="sw-menu-btn" data-act="swarm-inst-menu" data-inst="${esc(inst.id)}" aria-label="Actions pour ${esc(inst.label)}" title="Configurer ou ouvrir un onglet de cet orchestrateur">&hellip;</button>
        </div>
      </div>
      <div class="sw-node-meta">
        ${renderSwarmOrchVersion(inst)}
        ${inst.url ? `<span class="srow-pill">${esc(inst.url.replace(/^https?:\/\//, ''))}</span>` : ''}
        <span>agents : <b>${esc(String(agCount))}</b></span>
        ${runCount ? `<span class="tag sw-busy">${esc(String(runCount))} run${runCount > 1 ? 's' : ''}</span>` : ''}
      </div>
      <div class="sw-toolbar sw-node-acts">
        ${up
          ? `<button type="button" data-act="swarm-open-inst-tab" data-inst="${esc(inst.id)}" data-tab="agents" title="Voir les agents g&eacute;r&eacute;s par cet orchestrateur">${ic('monitor')} Agents (${esc(String(agCount))})</button>
             <button type="button" class="primary" data-act="swarm-quick-create" data-inst="${esc(inst.id)}" title="Cr&eacute;er un nouvel agent sur cet orchestrateur">+ Cr&eacute;er agent</button>`
          : `<button type="button" class="primary" data-act="row-act" data-op="start" data-id="${esc(inst.id)}">${ic('play')} D&eacute;marrer</button>`}
        <button type="button" data-act="select" data-id="${esc(inst.id)}" title="Ouvrir la fiche MCP et la configuration du serveur">${ic('gear')} Configurer</button>
        ${renderSwarmOrchUpdateBtn(inst)}
      </div>
    </div>`;
  }).join('');
  const scLatest = swarmOrchLatestVersion();
  const orchUpdates = insts.filter(i => swarmOrchUpdateInfo(i).hasUpdate).length;
  const orchHead = `<div class="sw-topo-sub sw-orch-head"><span>Orchestrateurs (${esc(String(insts.length))})</span><span class="sw-orch-rel">${scLatest ? `Derni&egrave;re release publi&eacute;e : <b>${esc(fmtStoreVer(scLatest))}</b>${orchUpdates ? ` &middot; <span class="tag sw-busy">${esc(String(orchUpdates))} MAJ</span>` : ''}` : 'Derni&egrave;re release : inconnue'}<button type="button" class="sw-orch-check" data-act="store-check-versions" title="Interroger GitHub Releases pour la derni&egrave;re version publi&eacute;e">${ic('refresh')} V&eacute;rifier</button></span></div>`;

  const resNodes = ress.map(r => {
    const st = swarmResidentLive[r.id] || r.status || {};
    const effState = swarmEffectiveState(r);
    const isUp = effState === 'UP';
    const busy = isUp && st.state === 'busy';
    const agName = r.agent || r.label;
    const agCls = st.class || r.swarm_class || '';
    const needsPair = r.locked && !r.paired;
    const stateLbl = busy
      ? 'OCCUP\u00c9'
      : (isUp
          ? 'ACTIF'
          : (effState === 'DISABLED'
              ? 'D\u00c9SACTIV\u00c9'
              : ((effState === 'STARTING' || effState === 'PROBING') ? 'D\u00c9MARRAGE' : 'HORS LIGNE')));
    const stateCls = busy
      ? 'sw-busy'
      : (isUp
          ? 'sw-idle'
          : (effState === 'DISABLED'
              ? 'sw-disabled'
              : ((effState === 'STARTING' || effState === 'PROBING') ? 'sw-busy' : 'sw-off')));
    const ep = swarmResidentEndpoint(r);
    return `<div class="sw-node is-res ${busy ? 'is-busy' : ''}" data-resid="${esc(r.id)}" title="Double-clic pour ouvrir la fiche &middot; Clic droit pour les actions rapides">
      <div class="sw-node-top">
        <div class="sw-node-l"><span class="dot ${esc(effState)}"></span>${swarmIconSvg('ic-hornet', agName, 'resident', agCls)}<span>${esc(agName)}</span></div>
        <div class="sw-toolbar">
          <span class="tag ${stateCls}">${esc(stateLbl)}</span>
          <button type="button" class="sw-menu-btn" data-act="swarm-res-menu" data-resid="${esc(r.id)}" aria-label="Actions pour ${esc(agName)}" title="Actions rapides de cet agent">&hellip;</button>
        </div>
      </div>
      <div class="sw-node-meta">
        ${agCls ? `<span class="tag swarm-res">${esc(agCls)}</span>` : '<span class="tag swarm-res">r&eacute;sident</span>'}
        ${ep ? `<span class="srow-pill" title="${esc(r.url || ep)}">${esc(ep)}</span>` : ''}
        ${st.runner ? swarmRunnerBadge(st.runner) : ''}
        ${swarmBuildBadges(agName, '', st, r.version, r.url)}
        <span>file : <b>${esc(String(st.queueLength || 0))}</b></span>
        <span>tours : <b>${esc(String(st.turnsDone || 0))}</b></span>
        ${st.session ? `<span class="d-meta-pill" title="Session ${esc(String(st.session))}">sess ${esc(String(st.session).slice(0, 8))}</span>` : ''}
      </div>
      ${busy && st.current ? `<div class="sw-edge is-active"><b>${esc(st.current.from || '?')}</b><span class="sw-arrow">&rarr;</span><b>${esc(agName)}</b><span>${esc(String(st.current.elapsedMs || 0))} ms</span></div>` : ''}
      ${r.error ? `<div class="sw-card-err">${esc(r.error)}</div>` : ''}
      ${renderResLogsDrawer(r.id)}
      ${renderResMemoryDrawer(r.id)}
      ${r.bridge_port ? renderResBridgeDrawer(r.id, r.bridge_port) : ''}
      <div class="sw-toolbar sw-node-acts">
        ${needsPair ? `<button type="button" class="primary" data-act="server-pair" data-id="${esc(r.id)}">${ic('lock')} Appairer</button>` : ''}
        ${isUp
          ? `<button type="button" class="primary" data-act="swarm-open-console" data-target="res:${esc(r.id)}">${ic('terminal')} Dialoguer</button>`
          : `<button type="button" class="primary" data-act="row-act" data-op="start" data-id="${esc(r.id)}">${ic('play')} D&eacute;marrer</button>`}
        ${isUp ? `<button type="button" class="${(swarmResLogsOpen[r.id] && swarmResLogsOpen[r.id].open) ? 'sel' : ''}" aria-pressed="${(swarmResLogsOpen[r.id] && swarmResLogsOpen[r.id].open) ? 'true' : 'false'}" data-act="swarm-res-logs" data-id="${esc(r.id)}">Logs</button>` : ''}
        ${(isUp && swarmResHasCap(r.id, 'has_memory', 'memory_search')) ? `<button type="button" class="${(swarmResMemOpen[r.id] && swarmResMemOpen[r.id].open) ? 'sel' : ''}" aria-pressed="${(swarmResMemOpen[r.id] && swarmResMemOpen[r.id].open) ? 'true' : 'false'}" data-act="swarm-res-mem-toggle" data-id="${esc(r.id)}">M&eacute;moire</button>` : ''}
        ${(isUp && swarmResHasCap(r.id, 'has_reload', 'reload')) ? `<button type="button" data-act="swarm-res-reload" data-id="${esc(r.id)}">Reload .env</button>` : ''}
        ${r.bridge_port ? `<button type="button" class="${(swarmResBridgeOpen[r.id] && swarmResBridgeOpen[r.id].open) ? 'sel' : ''}" aria-pressed="${(swarmResBridgeOpen[r.id] && swarmResBridgeOpen[r.id].open) ? 'true' : 'false'}" data-act="swarm-bridge-toggle" data-id="${esc(r.id)}" data-port="${esc(String(r.bridge_port))}">Bridge :${esc(String(r.bridge_port))}</button>` : ''}
        <button type="button" data-act="select" data-id="${esc(r.id)}">Fiche</button>
        ${isUp ? `<button type="button" class="danger sw-push-r" data-act="swarm-res-stop" data-id="${esc(r.id)}" data-clear="0">${ic('stop')} Stop</button>` : ''}
      </div>
    </div>`;
  }).join('');

  const extraCompiled = swarmExtraCompiledList();
  const compiledNodes = extraCompiled.map(a => {
    const ep = (typeof swarmCompiledEndpoint === 'function') ? swarmCompiledEndpoint(a) : { label: '', title: '' };
    const kindTag = (a.compiled === true || Boolean(a.executable))
      ? '<span class="tag swarm" title="Agent Swarm compil\u00e9 (ex\u00e9cutable autonome)">COMPIL\u00c9</span>'
      : '<span class="tag swarm-res">r&eacute;sident</span>';
    return `<div class="sw-node is-res" data-inst="${esc(a._instanceId)}" data-name="${esc(a.name)}" data-runner="${esc(a.runner || '')}" title="Double-clic pour ouvrir la fiche de cet agent">
      <div class="sw-node-top">
        <div class="sw-node-l"><span class="dot DISABLED"></span>${swarmIconSvg('ic-hornet', a.name, 'resident', a.class || '')}<span>${esc(a.name)}</span></div>
        <div class="sw-toolbar">
          <span class="tag sw-disabled">OFF</span>
        </div>
      </div>
      <div class="sw-node-meta">
        ${kindTag}
        ${ep.label ? `<span class="srow-pill" title="${esc(ep.title)}">${esc(ep.label)}</span>` : ''}
        ${a.runner ? swarmRunnerBadge(a.runner) : ''}
      </div>
      <div class="sw-toolbar sw-node-acts">
        <button type="button" data-act="swarm-inspect-agent" data-inst="${esc(a._instanceId)}" data-name="${esc(a.name)}" data-runner="${esc(a.runner || '')}">Fiche</button>
      </div>
    </div>`;
  }).join('');
  const totalResCount = ress.length + extraCompiled.length;
  const allResNodes = resNodes + compiledNodes;

  const inactiveAgents = agents.filter(a => !a.resident && !swarmFindResidentFor(a.name));
  const emptyResHint = !totalResCount
    ? (inactiveAgents.length
        ? `<div class="sw-empty"><div><b>${esc(String(inactiveAgents.length))}</b> agent${plS(inactiveAgents.length)} configur&eacute;${plS(inactiveAgents.length)}, aucun d&eacute;marr&eacute; en mode r&eacute;sident.</div><div class="sw-empty-acts"><button type="button" class="primary" data-act="swarm-tab" data-tab="agents">D&eacute;marrer un agent r&eacute;sident</button></div></div>`
        : `<div class="sw-empty"><div>Aucun agent r&eacute;sident actif pour le moment.</div>${insts.some(i => swarmEffectiveState(i) === 'UP') ? `<div class="sw-empty-acts"><button type="button" class="primary" data-act="swarm-quick-create">+ Cr&eacute;er un agent r&eacute;sident</button></div>` : ''}</div>`)
    : '';

  const colEdges = edges.length
    ? edges.slice(0, 24).map(e => `<div class="sw-edge ${e.active ? 'is-active' : ''}">
        <b>${esc(e.from)}</b><span class="sw-arrow">&rarr;</span><b>${esc(e.to)}</b>
        <span class="d-meta-pill">${esc(e.label)}</span>
      </div>`).join('')
    : `<div class="sw-empty"><div>Aucun &eacute;change entre agents pour le moment. C'est normal au repos&nbsp;: les fl&egrave;ches <b>A &rarr; B</b> apparaissent ici d&egrave;s qu'un agent en sollicite un autre.</div></div>`;

  const resOpts = ress.filter(r => swarmEffectiveState(r) === 'UP').map(r =>
    `<option value="${esc(r.id)}">${esc(r.agent || r.label)}</option>`
  ).join('');

  const timelineHtml = filteredEvents.length
    ? filteredEvents.slice(0, 40).map(ev => {
        const cls = ev.err ? 'ev-err' : (ev.kind === 'orch' ? 'ev-orch' : (ev.kind === 'runs' ? 'ev-run' : 'ev-a2a'));
        const viaHtml = (ev.via && ev.via.length)
          ? `<span class="d-meta-pill">via ${esc(ev.via.join(' \u2192 '))}</span>`
          : '';
        return `<div class="sw-ev ${cls}">
          <div class="sw-ev-top">
            <div class="sw-ev-route">
              <span class="tag ${ev.kind === 'orch' ? 'swarm' : (ev.kind === 'runs' ? 'swarm-res' : 'sw-a2a')}">${esc(ev.kind.toUpperCase())}</span>
              <span>${esc(ev.from)}</span><span class="sw-arrow">&rarr;</span><span>${esc(ev.to)}</span>
              ${viaHtml}
            </div>
            <div class="sw-toolbar">
              <span class="d-meta-pill">${esc(ev.meta || '')}</span>
              ${ev.runId && ev.instId ? `<button type="button" data-act="swarm-run-ctrl" data-inst="${esc(ev.instId)}" data-op="stream" data-runid="${esc(ev.runId)}" data-agent="${esc(ev.agentName || '')}">Stream</button><button type="button" class="danger" data-act="swarm-run-ctrl" data-inst="${esc(ev.instId)}" data-op="kill" data-runid="${esc(ev.runId)}" data-agent="${esc(ev.agentName || '')}">Kill</button>` : ''}
            </div>
          </div>
          ${ev.body ? `<pre class="sw-ev-body">${escPre(ev.body)}</pre>` : ''}
        </div>`;
      }).join('')
    : '<div class="sw-empty">Aucune interaction A2A ou ex&eacute;cution enregistr&eacute;e pour ce filtre.</div>';

  return `<div class="sw-topo">
      <div class="sw-topo-col">
        <div class="sw-topo-head"><span>Topologie de l'essaim</span><span class="sw-ctx-hint">Double-clic : fiche / configurer &middot; Clic droit : menu</span></div>
        ${instNodes ? `${orchHead}${instNodes}` : ''}
        ${(allResNodes || emptyResHint) ? `<div class="sw-topo-sub" title="Agents d&eacute;marr&eacute;s en continu qui gardent leur session et leur m&eacute;moire">Agents actifs &middot; r&eacute;sidents (${esc(String(totalResCount))})</div>${allResNodes}${emptyResHint}` : ''}
      </div>
      <div class="sw-topo-col">
        <div class="sw-topo-head" title="Qui parle &agrave; qui en ce moment (appels A2A et cha&icirc;nes via)"><span>&Eacute;changes en direct entre agents</span><span>${esc(String(edges.length))}</span></div>
        ${colEdges}
      </div>
    </div>

    <div class="sw-form">
      <div class="sw-sec-head">
        <h2>Message rapide &agrave; un agent actif</h2>
        ${!resOpts ? '<span class="d-meta-pill">D&eacute;marrez un agent dans l\'onglet Agents pour lui parler ici</span>' : '<span class="sw-lbl-hint">Envoie une demande directe (<code>ask</code>) et affiche la r&eacute;ponse ci-dessous</span>'}
      </div>
      <div class="sw-a2a-bar sw-a2a-simple">
        <select id="swA2aTo" aria-label="Agent destinataire" ${resOpts ? '' : 'disabled'}>
          ${resOpts || '<option value="">Aucun agent actif</option>'}
        </select>
        <input id="swA2aPrompt" placeholder="Posez une question ou donnez une t&acirc;che &agrave; l'agent (Entr&eacute;e pour envoyer)&hellip;" aria-label="Message &agrave; l'agent" ${resOpts ? '' : 'disabled'}>
        <button type="button" class="primary" data-act="swarm-a2a-send" ${resOpts ? '' : 'disabled'}>${ic('zap')} Envoyer</button>
      </div>
      <details class="sw-a2a-adv">
        <summary>Options A2A avanc&eacute;es (exp&eacute;diteur &amp; cha&icirc;ne <code>via</code>)</summary>
        <div class="sw-toolbar">
          <input id="swA2aFrom" placeholder="Exp&eacute;diteur" value="mcp-control" aria-label="Exp&eacute;diteur A2A" ${resOpts ? '' : 'disabled'}>
          <input id="swA2aVia" placeholder="via (opt. ex: agentA,agentB)" aria-label="Cha&icirc;ne via A2A" ${resOpts ? '' : 'disabled'}>
        </div>
      </details>
    </div>

    <div class="sw-sec-head">
      <h2>Chronologie des interactions (${esc(String(filteredEvents.length))})</h2>
      <div class="sw-toolbar">
        <button type="button" class="exp-pill ${swarmA2aFilter==='all'?'sel':''}" data-act="swarm-a2a-filter" data-mode="all">Tous</button>
        <button type="button" class="exp-pill ${swarmA2aFilter==='a2a'?'sel':''}" data-act="swarm-a2a-filter" data-mode="a2a">A2A</button>
        <button type="button" class="exp-pill ${swarmA2aFilter==='orch'?'sel':''}" data-act="swarm-a2a-filter" data-mode="orch">Parall&egrave;le</button>
        <button type="button" class="exp-pill ${swarmA2aFilter==='runs'?'sel':''}" data-act="swarm-a2a-filter" data-mode="runs">Runs</button>
        <button type="button" class="exp-pill ${swarmA2aFilter==='err'?'sel':''}" data-act="swarm-a2a-filter" data-mode="err">Erreurs</button>
        ${swarmA2aEvents.length ? '<button type="button" data-act="swarm-a2a-clear">Vider</button>' : ''}
      </div>
    </div>
    <div class="sw-timeline">${timelineHtml}</div>`;
}

function renderClassSelect(agentName, serverId, curCls, instId, runner) {
  const opts = [['auto', 'Auto']].concat(SWARM_CLASSES).map(([id, lbl]) => {
    const sel = (id === 'auto' && !curCls) || (id === curCls);
    return `<option value="${esc(id)}"${sel ? ' selected' : ''}>${esc(lbl.split(' ')[0])}</option>`;
  }).join('');
  return `<select class="sw-cls-sel" aria-label="Classe de ${esc(agentName || serverId)}" data-act="swarm-set-cls" data-agent="${esc(agentName || '')}" data-id="${esc(serverId || '')}" data-inst="${esc(instId || '')}" data-runner="${esc(runner || '')}" title="Changer la classe / le logo officiel de cet agent">${opts}</select>`;
}

const SWARM_AGY_EFFORTS = [
  ['low', 'low (rapide / \u00e9co cr\u00e9dits)'],
  ['medium', 'medium (\u00e9quilibr\u00e9)'],
  ['high', 'high (approfondi)'],
  ['xhigh', 'xhigh (tr\u00e8s approfondi)'],
  ['max', 'max (maximum)'],
];

const SWARM_AGY_MODES = [
  ['auto', 'auto (autonome)'],
  ['accept-edits', 'accept-edits (\u00e9ditions auto)'],
  ['plan', 'plan (lecture seule)'],
];

const SWARM_AGY_FALLBACK_MODELS = [
  {id: 'gemini-4-neon-medium', label: 'Gemini 4 Neon (Medium)', tier: 'balanced'},
  {id: 'gemini-4-neon-high', label: 'Gemini 4 Neon (High)', tier: 'high'},
  {id: 'gemini-4-neon-xhigh', label: 'Gemini 4 Neon (XHigh)', tier: 'high'},
  {id: 'gemini-4-neon-low', label: 'Gemini 4 Neon (Low)', tier: 'eco'},
  {id: 'gemini-4-carbon-low', label: 'Gemini 4 Carbon (Low)', tier: 'eco'},
  {id: 'gemini-4-carbon-medium', label: 'Gemini 4 Carbon (Medium)', tier: 'eco'},
  {id: 'gemini-4-carbon-high', label: 'Gemini 4 Carbon (High)', tier: 'eco'},
  {id: 'gemini-4-hydrogen-low', label: 'Gemini 4 Hydrogen (Low)', tier: 'eco'},
  {id: 'gemini-4-hydrogen-medium', label: 'Gemini 4 Hydrogen (Medium)', tier: 'balanced'},
  {id: 'gemini-4-hydrogen-high', label: 'Gemini 4 Hydrogen (High)', tier: 'high'},
  {id: 'gemini-4-hydrogen-xhigh', label: 'Gemini 4 Hydrogen (XHigh)', tier: 'high'},
  {id: 'gemini-pro-orchestrator-neon', label: 'Orchestrator (Neon)', tier: 'orchestrator'},
  {id: 'gemini-pro-orchestrator', label: 'Orchestrator (Carbon)', tier: 'orchestrator'},
  {id: 'gemini-pro-orchestrator-argon', label: 'Orchestrator (Argon)', tier: 'orchestrator'},
  {id: 'claude-sonnet-5-5-low', label: 'Claude Sonnet 5.5 (Low)', tier: 'eco'},
  {id: 'claude-sonnet-5-5-medium', label: 'Claude Sonnet 5.5 (Medium)', tier: 'balanced'},
  {id: 'claude-sonnet-5-5-high', label: 'Claude Sonnet 5.5 (High)', tier: 'high'},
  {id: 'claude-opus-5-5-low', label: 'Claude Opus 5.5 (Low)', tier: 'eco'},
  {id: 'claude-opus-5-5-medium', label: 'Claude Opus 5.5 (Medium)', tier: 'high'},
  {id: 'claude-opus-5-5-high', label: 'Claude Opus 5.5 (High)', tier: 'high'},
];

