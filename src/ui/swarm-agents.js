function renderSwarmAgentsTab(insts, agents) {
  if (swarmInspectedAgent) {
    const matchAg = agents.find(a =>
      (a.name || '').toLowerCase() === (swarmInspectedAgent.name || '').toLowerCase()
      && (!swarmInspectedAgent.runner || a.runner === swarmInspectedAgent.runner)
    ) || agents.find(a => (a.name || '').toLowerCase() === (swarmInspectedAgent.name || '').toLowerCase());
    return renderSwarmAgentWorkspace({
      inAgentsTab: true,
      instId: (matchAg && matchAg._instanceId) || swarmInspectedAgent.instId,
      agentName: (matchAg && matchAg.name) || swarmInspectedAgent.name,
      runner: (matchAg && matchAg.runner) || swarmInspectedAgent.runner,
    });
  }

  const upInsts = insts.filter(i => i.state === 'UP');
  const instOpts = `<option value="__all__"${swarmFilterAllInsts ? ' selected' : ''}>Toutes instances (${esc(String(agents.length))})</option>`
    + insts.map(i =>
      `<option value="${esc(i.id)}"${!swarmFilterAllInsts && swarmSelectedInst === i.id ? ' selected' : ''}>${esc(swarmInstScopeLabel(i))} (${esc(i.state)} &middot; ${esc(String((i.agents || []).length))})</option>`
    ).join('');

  const instAgents = (!swarmFilterAllInsts && swarmSelectedInst && insts.length > 1)
    ? agents.filter(a => a._instanceId === swarmSelectedInst)
    : agents;

  const filtered = instAgents.filter(a => {
    if (swarmFilterRunner !== 'all' && (a.runner || '') !== swarmFilterRunner) return false;
    if (swarmFilterState === 'resident' && !a.resident) return false;
    if (swarmFilterState === 'running' && !a.running) return false;
    if (swarmFilterState === 'session' && !a.hasSession) return false;
    if (swarmSearch) {
      const hay = ((a.name || '') + ' ' + (a.runner || '') + ' ' + (a.model || '') + ' ' + (a.class || '')).toLowerCase();
      if (!hay.includes(swarmSearch.toLowerCase())) return false;
    }
    return true;
  });

  const activeUpInst = upInsts.find(i => i.id === swarmNewInst)
    || upInsts.find(i => i.id === swarmSelectedInst)
    || upInsts[0]
    || null;
  if (activeUpInst && swarmNewInst !== activeUpInst.id) swarmNewInst = activeUpInst.id;
  const studioAgents = activeUpInst
    ? agents.filter(a => a._instanceId === activeUpInst.id)
    : instAgents;
  const studioOpen = swarmCreateOpen || (upInsts.length > 0 && agents.length === 0);
  const createHtml = studioOpen ? renderSwarmCreateStudio(activeUpInst, upInsts, studioAgents, agents.length) : '';

  let cardsHtml = '';
  const hasActiveFilter = swarmFilterRunner !== 'all' || swarmFilterState !== 'all' || Boolean(swarmSearch.trim());
  const runnerFilterOpts = [...new Set(SWARM_NATIVE_RUNNERS.concat(agents.map(a => a.runner).filter(Boolean)))];
  if (!upInsts.length) {
    cardsHtml = `<div class="sw-empty">Aucun orchestrateur Swarm actif : d&eacute;marrez ou installez Swarm Control pour voir et cr&eacute;er vos agents.</div>`;
  } else if (!agents.length) {
    cardsHtml = '';
  } else if (!filtered.length) {
    cardsHtml = `<div class="sw-empty"><div>Aucun agent ne correspond aux filtres courants.</div>${hasActiveFilter ? '<div class="sw-empty-acts"><button type="button" data-act="swarm-filter-reset">R&eacute;initialiser les filtres</button></div>' : ''}</div>`;
  } else {
    cardsHtml = '<div class="sw-grid">';
    for (const a of filtered) {
      const matchedRes = swarmFindResidentFor(a.name, a._instanceId);
      const isRes = Boolean(a.resident || (matchedRes && matchedRes.state === 'UP'));
      const resUrl = (a.resident && a.resident.url) || (matchedRes && matchedRes.url) || '';
      const unfollowedUrl = (a.resident && a.resident.url && !matchedRes) ? a.resident.url : '';
      const consoleTgt = matchedRes
        ? 'res:' + matchedRes.id
        : 'inst:' + a._instanceId + ':' + a.name;
      const aCls = a.class || (matchedRes && (matchedRes.swarm_class || (matchedRes.status && matchedRes.status.class))) || '';
      const mcpCount = Array.isArray(a.mcpServers) ? a.mcpServers.length : 0;
      const promptKb = a.promptBytes != null ? (a.promptBytes >= 1024 ? (a.promptBytes / 1024).toFixed(1) + ' Ko' : a.promptBytes + ' o') : '';
      const promptTok = a.promptBytes ? Math.ceil(a.promptBytes / 4) : 0;
      const statusBadge = isRes
        ? '<span class="sw-status-pill is-live"><span class="sw-status-dot" aria-hidden="true"></span>R&Eacute;SIDENT ON</span>'
        : (a.running
            ? '<span class="sw-status-pill is-busy"><span class="sw-status-dot" aria-hidden="true"></span>EN COURS</span>'
            : '<span class="sw-status-pill is-idle"><span class="sw-status-dot" aria-hidden="true"></span>Inactif</span>');
      const avatarDot = (isRes || a.running)
        ? `<span class="sw-avatar-dot${a.running ? ' is-busy' : ''}" aria-hidden="true"></span>`
        : '';
      const acProf = a.runner === 'autoclaw' ? swarmAutoclawProfileFor(a.name) : null;
      const acAcc = swarmAutoclawAccountLabel(acProf);
      const acRun = swarmAutoclawIsRunning(acProf);
      cardsHtml += `<div class="sw-card is-clickable ${isRes ? 'is-resident' : ''}" data-act="swarm-inspect-agent" data-inst="${esc(a._instanceId)}" data-name="${esc(a.name)}" data-runner="${esc(a.runner || '')}" title="Cliquer pour ouvrir la fiche compl&egrave;te (prompt, skills, harnais, tokens, compression, mod&egrave;le, MCP)">
        <div class="sw-card-head">
          <div class="sw-card-title">
            <div class="sw-agent-avatar">${swarmIconSvg('ic-hornet', a.name, 'resident', aCls)}${avatarDot}</div>
            <div class="sw-card-id">
              <span class="nm" title="${esc(a.name)}">${esc(a.name)}</span>
              ${renderClassSelect(a.name, matchedRes ? matchedRes.id : '', aCls, a._instanceId, a.runner || '')}
            </div>
          </div>
          ${statusBadge}
        </div>
        <div class="sw-card-meta">
          ${swarmRunnerBadge(a.runner)}
          ${a.model ? `<span class="sw-model-pill" title="${esc(a.model)}">${esc(a.model)}</span>` : ''}
          ${acAcc ? `<span class="d-meta-pill" title="Compte Zcode : ${esc(acAcc)}">${esc(acAcc)}</span>` : ''}
          ${acRun ? '<span class="tag sw-idle" title="Fen&ecirc;tre Zcode ouverte">fen&ecirc;tre ON</span>' : ''}
          ${promptKb ? `<span class="d-meta-pill" title="Taille du prompt (~${esc(swarmFmtTokens(promptTok))} tokens)">${esc(promptKb)}${promptTok ? ' · ~' + esc(swarmFmtTokens(promptTok)) + ' tok' : ''}</span>` : ''}
          ${mcpCount ? `<span class="d-meta-pill" title="${esc(a.mcpServers.join(', '))}">${esc(String(mcpCount))} MCP</span>` : ''}
          ${a.hasSession ? `<span class="tag sw-idle" title="${esc(a.sessionId || 'session active')}">session</span>` : ''}
          ${a.running && isRes ? '<span class="tag sw-busy">running</span>' : ''}
          ${swarmBuildBadges(a.name, a._instanceId, matchedRes ? (swarmResidentLive[matchedRes.id] || matchedRes.status || {}) : {}, matchedRes && matchedRes.version)}
          ${resUrl ? `<span class="srow-pill">${esc(resUrl.replace(/^https?:\/\//, ''))}</span>` : ''}
        </div>
        ${a.warning ? `<div class="sw-card-err">${esc(a.warning)}</div>` : ''}
        <div class="sw-card-acts">
          ${a.runner === 'autoclaw'
            ? (acRun
                ? `<button type="button" class="danger" data-act="swarm-ac-stop" data-profile="${esc(a.name)}">${ic('stop')} Fermer fen&ecirc;tre</button>`
                : `<button type="button" class="primary" data-act="swarm-ac-launch" data-profile="${esc(a.name)}">${ic('external')} Fen&ecirc;tre Zcode</button>`)
            : (isRes
                ? `<button type="button" class="danger" data-act="swarm-agent-stop" data-inst="${esc(a._instanceId)}" data-name="${esc(a.name)}" data-runner="${esc(a.runner || '')}">${ic('stop')} Stopper</button>`
                : `<button type="button" class="primary" data-act="swarm-agent-start" data-inst="${esc(a._instanceId)}" data-name="${esc(a.name)}" data-runner="${esc(a.runner || '')}">${ic('play')} D&eacute;marrer</button>`)}
          ${unfollowedUrl ? `<button type="button" class="primary" data-act="swarm-follow-url" data-url="${esc(unfollowedUrl)}" data-name="${esc(a.name)}" data-inst="${esc(a._instanceId)}">Suivre</button>` : ''}
          <button type="button" data-act="swarm-open-console" data-target="${esc(consoleTgt)}" data-agent="${esc(a.name)}" data-inst="${esc(a._instanceId)}">${ic('terminal')} Console</button>
          <button type="button" data-act="swarm-inspect-agent" data-inst="${esc(a._instanceId)}" data-name="${esc(a.name)}" data-runner="${esc(a.runner || '')}">${ic('gear')} G&eacute;rer</button>
          <button type="button" class="danger sw-btn-del" data-act="swarm-agent-delete" data-inst="${esc(a._instanceId)}" data-name="${esc(a.name)}" data-runner="${esc(a.runner || '')}" aria-label="Supprimer ${esc(a.name)}" title="Supprimer l'agent">${ic('trash')}</button>
        </div>
      </div>`;
    }
    cardsHtml += '</div>';
  }

  const countText = hasActiveFilter
    ? `${filtered.length} / ${instAgents.length}`
    : (instAgents.length !== agents.length
        ? `${filtered.length} / ${agents.length} agents`
        : `${filtered.length} agent${filtered.length > 1 ? 's' : ''}`);

  return `${createHtml}
    <div class="sw-filter-bar">
      <div class="sw-toolbar">
        <div class="sw-search-wrap">
          ${ic('search')}
          <input id="swAgentSearch" placeholder="Rechercher un agent (nom, runner, mod&egrave;le)&hellip;" value="${esc(swarmSearch)}" data-act="swarm-filter-change" aria-label="Rechercher un agent">
        </div>
        ${insts.length > 1 ? `<select id="swInstSel" aria-label="Instance Swarm" data-act="swarm-inst-change">${instOpts}</select>` : ''}
        <select id="swRunFilter" aria-label="Filtrer par runner" data-act="swarm-filter-change">
          <option value="all"${swarmFilterRunner==='all'?' selected':''}>Tous runners</option>
          ${runnerFilterOpts.map(r => `<option value="${esc(r)}"${swarmFilterRunner===r?' selected':''}>${esc(r)}</option>`).join('')}
        </select>
        <select id="swStateFilter" aria-label="Filtrer par &eacute;tat" data-act="swarm-filter-change">
          <option value="all"${swarmFilterState==='all'?' selected':''}>Tous &eacute;tats</option>
          <option value="resident"${swarmFilterState==='resident'?' selected':''}>R&eacute;sidents actifs</option>
          <option value="running"${swarmFilterState==='running'?' selected':''}>En cours</option>
          <option value="session"${swarmFilterState==='session'?' selected':''}>Avec session</option>
        </select>
      </div>
      <div class="sw-filter-meta">
        <span class="sw-count-pill">${esc(countText)}</span>
        ${hasActiveFilter ? `<button type="button" data-act="swarm-filter-reset">R&eacute;initialiser</button>` : ''}
        ${swarmCreateOpen ? `<button type="button" data-act="swarm-toggle-create">Fermer le studio</button>` : ''}
      </div>
    </div>
    ${cardsHtml}`;
}

