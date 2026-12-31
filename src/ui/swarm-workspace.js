function renderSwarmQuickCfg(filesMap, activeRunner, isReadOnly, fallbackModel) {
  if (isReadOnly || !swarmCfgAgent) return '';
  let parsed = null;
  if (activeRunner !== 'hermes' && typeof filesMap['settings.json'] === 'string') {
    try { parsed = JSON.parse(filesMap['settings.json']); } catch (_) {}
  }
  const curModel = activeRunner === 'hermes'
    ? (swarmHermesYamlModel(filesMap['settings.json']) || fallbackModel || '')
    : ((parsed && parsed.env && parsed.env.ANTHROPIC_MODEL) || (parsed && parsed.model) || fallbackModel || '');
  const sched = parsed && typeof parsed.schedule === 'object' ? parsed.schedule : null;
  const curEffort = (parsed && (parsed.effort || (parsed.env && parsed.env.AGY_EFFORT))) || '';
  const curMode = (parsed && (parsed.mode || (parsed.env && parsed.env.AGY_MODE))) || '';
  const curAccount = (parsed && (parsed.account || (parsed.env && parsed.env.AGY_ACCOUNT))) || '';
  const curAcMode = (parsed && parsed.mode) || 'yolo';
  const acProf = activeRunner === 'autoclaw' ? swarmAutoclawProfileFor(swarmCfgAgent) : null;
  const acRun = swarmAutoclawIsRunning(acProf);
  const quickModels = activeRunner === 'antigravity'
    ? swarmAntigravityModels().map(m => m.id)
    : (activeRunner === 'autoclaw'
        ? swarmAutoclawModels().map(m => m.id)
        : (activeRunner === 'opencode'
            ? swarmOpencodeModels().slice().sort((a, b) => Number(Boolean(b.free)) - Number(Boolean(a.free))).map(m => m.id)
            : (activeRunner === 'hermes'
                ? swarmHermesModels()
                : ['sonnet', 'opus', 'haiku'])));
  const quickModelDatalist = `<datalist id="swQuickModelPresets">${quickModels.map(m => `<option value="${esc(m)}"></option>`).join('')}</datalist>`;
  const agyQuickRow = activeRunner === 'antigravity'
    ? `<div class="sw-quick-agy">
        <select id="swQuickAgyEffort" aria-label="Effort Antigravity">
          <option value=""${!curEffort ? ' selected' : ''}>Effort : d&eacute;faut</option>
          ${['low', 'medium', 'high', 'xhigh', 'max'].map(lv => `<option value="${lv}"${curEffort === lv ? ' selected' : ''}>effort : ${lv}</option>`).join('')}
        </select>
        <select id="swQuickAgyMode" aria-label="Mode Antigravity">
          <option value=""${!curMode ? ' selected' : ''}>Mode : d&eacute;faut</option>
          ${SWARM_AGY_MODES.map(([id, lbl]) => `<option value="${esc(id)}"${curMode === id ? ' selected' : ''}>mode : ${esc(lbl)}</option>`).join('')}
        </select>
        <input id="swQuickAgyAccount" aria-label="Compte AGY_ACCOUNT" placeholder="Compte AGY_ACCOUNT (opt.)" value="${esc(curAccount)}">
        <button type="button" data-act="swarm-cfg-set-agy-profile">Appliquer profil agy</button>
      </div>`
    : '';
  const curOcVariant = (parsed && (parsed.variant || (parsed.env && parsed.env.OPENCODE_VARIANT))) || '';
  const curOcAgent = (parsed && (parsed.opencodeAgent || (parsed.env && parsed.env.OPENCODE_AGENT))) || '';
  const curOcFallback = Array.isArray(parsed && parsed.fallbackModels)
    ? parsed.fallbackModels.join(', ')
    : ((parsed && parsed.env && parsed.env.OPENCODE_FALLBACK_MODELS) || '');
  const ocQuickRow = activeRunner === 'opencode'
    ? `<div class="sw-quick-agy">
        <select id="swQuickOcVariant" aria-label="Variante OpenCode">
          <option value=""${!curOcVariant ? ' selected' : ''}>Variante : d&eacute;faut</option>
          ${['minimal', 'low', 'medium', 'high', 'max', 'xhigh'].map(lv => `<option value="${lv}"${curOcVariant === lv ? ' selected' : ''}>variant : ${lv}</option>`).join('')}
        </select>
        <input id="swQuickOcAgent" aria-label="Agent OpenCode" placeholder="Agent OpenCode (build/plan)" value="${esc(curOcAgent)}">
        <input id="swQuickOcFallback" aria-label="Fallback models" placeholder="Fallback models (virgules)" value="${esc(curOcFallback)}">
        <button type="button" data-act="swarm-cfg-set-opencode-profile">Appliquer profil OpenCode</button>
      </div>`
    : '';
  const acQuickRow = activeRunner === 'autoclaw'
    ? `<div class="sw-quick-ac">
        <select id="swQuickAcMode" aria-label="Mode de permission Zcode">
          ${SWARM_AUTOCLAW_MODES.map(([id, lbl]) => `<option value="${esc(id)}"${curAcMode === id ? ' selected' : ''}>mode : ${esc(lbl)}</option>`).join('')}
        </select>
        <button type="button" data-act="swarm-cfg-set-ac-mode">Appliquer mode</button>
        ${acRun
          ? `<button type="button" class="danger" data-act="swarm-ac-stop" data-profile="${esc(swarmCfgAgent)}">${ic('stop')} Fermer fen&ecirc;tre</button>`
          : `<button type="button" data-act="swarm-ac-launch" data-profile="${esc(swarmCfgAgent)}">${ic('external')} Ouvrir fen&ecirc;tre</button>`}
      </div>`
    : '';
  const schedRow = activeRunner !== 'hermes'
    ? `<div class="sw-quick-sched">
        <input id="swQuickSchedEvery" aria-label="Cycle" placeholder="Cycle (5m, 1h)" value="${esc((sched && sched.every) || '')}">
        <input id="swQuickSchedWin" aria-label="Fen&ecirc;tre 09:00-18:00" placeholder="Fen&ecirc;tre 09:00-18:00" value="${esc((sched && sched.window) || '')}">
        <input id="swQuickSchedPrompt" aria-label="Prompt planifi&eacute;" placeholder="Prompt planifi&eacute; (from: schedule)&hellip;" value="${esc((sched && sched.prompt) || '')}">
        <button type="button" data-act="swarm-cfg-set-sched">Planifier</button>
        ${sched ? '<button type="button" class="danger" data-act="swarm-cfg-clr-sched">Retirer</button>' : '<span></span>'}
      </div>`
    : '';
  return `<div class="sw-quick-cfg">
    ${quickModelDatalist}
    <div class="sw-logs-head"><span>Param&egrave;tres rapides (${esc(activeRunner)})</span></div>
    <div class="sw-quick-row">
      <input id="swQuickModel" aria-label="Mod&egrave;le IA" list="swQuickModelPresets" placeholder="Mod&egrave;le IA (ex. ${esc(quickModels.slice(0, 2).join(', '))})" value="${esc(curModel)}">
      <button type="button" data-act="swarm-cfg-set-model">Appliquer mod&egrave;le</button>
    </div>
    ${agyQuickRow}
    ${ocQuickRow}
    ${acQuickRow}
    <div class="sw-quick-env">
      <input id="swQuickEnvK" aria-label="Cl&eacute; ENV" placeholder="Cl&eacute; ENV (ex. DISCORD_BOT_TOKEN)">
      <input id="swQuickEnvV" aria-label="Valeur secr&egrave;te" type="password" placeholder="Valeur secr&egrave;te (jamais lue en clair)">
      <button type="button" data-act="swarm-cfg-set-env">Poser ENV</button>
    </div>
    ${schedRow}
  </div>`;
}

function renderSwarmMcpSection(filesMap, activeRunner, isReadOnly) {
  if (!swarmCfgAgent) return '';
  if (activeRunner === 'antigravity') {
    return `<div class="sw-mcp-mgr">
      <div class="sw-empty">Le harnais <b>Antigravity (agy)</b> g&egrave;re les serveurs MCP au niveau global du CLI plutôt que par agent dans <code>.mcp.json</code>.</div>
    </div>`;
  }
  if (activeRunner === 'autoclaw') {
    return `<div class="sw-mcp-mgr">
      <div class="sw-empty">Le harnais <b>Zcode</b> repose sur les fichiers <code>prompt.md</code> et <code>settings.json</code> de <code>.autoclaw/</code> ; les outils MCP s'ex&eacute;cutent via le profil Zcode et l'instance Swarm-control.</div>
    </div>`;
  }

  const configured = swarmParseMcpEntries(filesMap, activeRunner);
  const swarmAgents = swarmAgentMcpCandidates();
  const candidates = swarmMcpCandidates();
  const q = (swarmMcpSearch || '').trim().toLowerCase();
  const filteredCands = q
    ? candidates.filter(c => (String(c.label || '') + ' ' + String(c.id || '') + ' ' + String(c.server_name || '')).toLowerCase().includes(q))
    : candidates;

  const gwSpec = swarmGatewaySpec();
  const gwText = gwSpec.reason || (gwSpec.endpoint + ' \u2014 expose tous les serveurs de ce moteur MCP Control');
  const gwActive = configured.some(c => c.source === 'gateway');
  const machine = swarmAgentMachine();
  const isRemote = machine !== 'local';
  const machineTag = m => m === 'local'
    ? '<span class="tag sw-idle" title="Tourne sur ce poste">LOCAL</span>'
    : `<span class="tag sse" title="Tourne sur la machine distante ${esc(m)}">DISTANT ${esc(m)}</span>`;
  const viewHtml = `<div class="sw-mcp-view" role="note">${machineTag(machine)} <span>${isRemote
    ? `Cet agent tourne sur <b>${esc(machine)}</b> : <code>127.0.0.1</code> d&eacute;signe cette machine-l&agrave;, et les adresses ci-dessous sont &eacute;crites pour elle.${gwSpec.reason ? '' : ` Les entr&eacute;es HYBRIDE passent par son moteur : appairez-y le client avec <code>mcp-control auth pair ${esc(gwSpec.endpoint.replace(/\/mcp$/, ''))}</code>.`}`
    : 'Cet agent tourne sur ce poste : les serveurs distants passent par le pont MCP Control local.'}</span></div>`;

  const configuredHtml = configured.length
    ? `<div class="sw-mcp-rows">${configured.map(item => {
        const srcBadge = item.source === 'gateway'
          ? '<span class="tag swarm">Passerelle MCC</span>'
          : (item.source === 'swarm'
              ? '<span class="tag sw-a2a">Swarm A2A</span>'
              : (item.mccServer
                  ? `<span class="tag swarm-res"><span class="dot ${esc(item.mccServer.state || 'DOWN')}"></span> MCP Control</span>`
                  : '<span class="d-meta-pill">Personnalis&eacute;</span>'));
        const ep = item.endpoint || '(non sp&eacute;cifi&eacute;)';
        const mm = item.mismatch;
        return `<div class="sw-mcp-row">
          <div class="sw-mcp-row-l">
            <div class="sw-mcp-row-info">
              <b>${esc(item.key)}</b>
              <span class="d-meta-pill">${esc(item.modeTag)}</span>
              ${srcBadge}
              ${item.enabled === false ? '<span class="tag sw-off">d&eacute;sactiv&eacute;</span>' : ''}
              ${mm ? '<span class="tag tag-warn">adresse d&rsquo;une autre machine</span>' : ''}
            </div>
            <div class="sw-mcp-row-ep" title="${esc(ep)}">${esc(ep)}</div>
            ${mm ? `<div class="sw-mcp-row-ep">${mm.spec ? '&rarr; ' + esc(mm.spec.endpoint) : esc(mm.reason)}</div>` : ''}
          </div>
          <div class="sw-toolbar">
            ${mm && mm.spec ? `<button type="button" class="primary" data-act="swarm-mcp-adapt" data-key="${esc(item.key)}" ${isReadOnly ? 'disabled' : ''} title="R\u00e9\u00e9crire cette entr\u00e9e pour ${esc(machine)}">Adapter</button>` : ''}
            <button type="button" class="danger" data-act="swarm-mcp-remove" data-key="${esc(item.key)}" ${isReadOnly ? 'disabled' : ''} title="Retirer ${esc(item.key)} de cet agent">${ic('trash')} Supprimer</button>
          </div>
        </div>`;
      }).join('')}</div>`
    : '<div class="sw-empty">Aucun serveur MCP configur&eacute; sur cet agent. Ajoutez-en depuis MCP Control ou manuellement ci-dessous.</div>';

  const multiInst = ((swarmData && swarmData.instances) || []).length > 1;
  const swarmAgentRowsHtml = swarmAgents.map(ag => {
    const names = [ag.key.toLowerCase(), ag.name.toLowerCase(), 'swarm-' + ag.name.toLowerCase()];
    const existing = configured.find(c => ag.url && c.target === ag.url)
      // Même nom, mais adresse d'un homonyme (autre instance ou machine) : pas celui-ci.
      || configured.find(c => names.includes(c.key.toLowerCase())
        && !swarmAgents.some(o => o !== ag && o.url && o.url === c.target));
    const isAdded = Boolean(existing);
    const removeKey = existing ? existing.key : ag.key;
    const toolsN = ag.toolsCount != null ? `${ag.toolsCount} outils` : '';
    const ep = ag.url || ag.reason || 'R\u00e9sident OFF \u2014 d\u00e9marrer en r\u00e9sident pour obtenir son URL MCP';
    return `<div class="sw-mcp-row ${isAdded ? 'is-added' : ''}">
      <div class="sw-mcp-row-l">
        <div class="sw-mcp-row-info">
          <span class="dot ${ag.isUp ? 'UP' : 'DOWN'}"></span>
          <b>${esc(ag.name)}</b>
          <span class="tag sw-a2a">A2A</span>
          ${machineTag(ag.machine)}
          ${ag.runner ? `<span class="d-meta-pill">${esc(ag.runner)}</span>` : ''}
          ${multiInst && ag.instLabel ? `<span class="d-meta-pill">${esc(ag.instLabel)}</span>` : ''}
          ${toolsN ? `<span class="d-meta-pill">${esc(toolsN)}</span>` : ''}
          ${isAdded ? '<span class="tag sw-idle">Actif</span>' : ''}
        </div>
        <div class="sw-mcp-row-ep" title="${esc(ep)}">${esc(ep)}</div>
      </div>
      <div class="sw-toolbar">
        ${isAdded
          ? `<button type="button" class="danger" data-act="swarm-mcp-remove" data-key="${esc(removeKey)}" ${isReadOnly ? 'disabled' : ''}>Retirer</button>`
          : (ag.url
              ? `<button type="button" class="primary" data-act="swarm-mcp-add-agent" data-key="${esc(ag.key)}" data-inst="${esc(ag.instId)}" ${isReadOnly ? 'disabled' : ''}>+ Ajouter</button>`
              : ag.reason ? `<button type="button" disabled title="${esc(ag.reason)}">Inaccessible</button>`
              : (ag.instId && ag.runner !== 'autoclaw'
                  ? `<button type="button" data-act="swarm-agent-start" data-inst="${esc(ag.instId)}" data-name="${esc(ag.name)}" data-runner="${esc(ag.runner || '')}" title="D\u00e9marrer cet agent en r\u00e9sident pour l\u2019ajouter comme serveur MCP">${ic('play')} D\u00e9marrer</button>`
                  : '<button type="button" disabled>R&eacute;sident OFF</button>'))}
      </div>
    </div>`;
  }).join('');

  const mccRowsHtml = filteredCands.map(t => {
    const spec = swarmBuildMccMcpSpec(t);
    if (!spec) return '';
    const existing = configured.find(c => c.mccServer && c.mccServer.id === t.id)
      || configured.find(c => !c.mccServer && !spec.reason && c.key.toLowerCase() === spec.key.toLowerCase());
    const isAdded = Boolean(existing);
    const removeKey = existing ? existing.key : spec.key;
    const toolsN = t.tools_count != null ? `${t.tools_count} outils` : '';
    const kindBadge = t.swarm_kind === 'resident'
      ? '<span class="tag sw-a2a">A2A</span>'
      : `<span class="d-meta-pill">${esc(spec.modeTag)}</span>`;
    return `<div class="sw-mcp-row ${isAdded ? 'is-added' : ''}">
      <div class="sw-mcp-row-l">
        <div class="sw-mcp-row-info">
          <span class="dot ${esc(t.state || 'DOWN')}"></span>
          <b>${esc(t.label || t.id)}</b>
          ${kindBadge}
          ${machineTag(swarmTargetMachine(t))}
          ${toolsN ? `<span class="d-meta-pill">${esc(toolsN)}</span>` : ''}
          ${isAdded ? '<span class="tag sw-idle">Actif</span>' : ''}
        </div>
        <div class="sw-mcp-row-ep" title="${esc(spec.reason || spec.endpoint)}">${esc(spec.reason || spec.endpoint)}</div>
      </div>
      <div class="sw-toolbar">
        ${isAdded
          ? `<button type="button" class="danger" data-act="swarm-mcp-remove" data-key="${esc(removeKey)}" ${isReadOnly ? 'disabled' : ''}>Retirer</button>`
          : spec.reason ? `<button type="button" disabled title="${esc(spec.reason)}">Inaccessible</button>`
          : `<button type="button" class="primary" data-act="swarm-mcp-add-mcc" data-sid="${esc(t.id)}" ${isReadOnly ? 'disabled' : ''}>+ Ajouter</button>`}
      </div>
    </div>`;
  }).join('');

  const customFormHtml = swarmMcpCustomOpen ? `<div class="sw-mcp-custom-form">
    <div class="sw-studio-grid">
      <div class="sw-field">
        <label for="swMcpCustomName"><span>Identifiant du serveur</span><span class="sw-lbl-hint">cl&eacute; JSON/YAML</span></label>
        <input id="swMcpCustomName" placeholder="ex. github, postgres, mon-mcp" autocomplete="off">
      </div>
      <div class="sw-field">
        <label for="swMcpCustomType"><span>Transport</span></label>
        <select id="swMcpCustomType" data-act="swarm-mcp-custom-type">
          <option value="http"${swarmMcpCustomType === 'http' ? ' selected' : ''}>HTTP / Streamable</option>
          <option value="stdio"${swarmMcpCustomType === 'stdio' ? ' selected' : ''}>STDIO (commande locale)</option>
        </select>
      </div>
    </div>
    ${swarmMcpCustomType === 'stdio'
      ? `<div class="sw-studio-grid">
          <div class="sw-field">
            <label for="swMcpCustomCmd"><span>Commande</span></label>
            <input id="swMcpCustomCmd" placeholder="ex. npx, uvx, node, python">
          </div>
          <div class="sw-field">
            <label for="swMcpCustomArgs"><span>Arguments</span><span class="sw-lbl-hint">s&eacute;par&eacute;s par espaces</span></label>
            <input id="swMcpCustomArgs" placeholder="ex. -y @modelcontextprotocol/server-memory">
          </div>
        </div>
        <div class="sw-field">
          <label for="swMcpCustomEnv"><span>Variables d'environnement</span><span class="sw-lbl-hint">optionnel, une par ligne KEY=VAL</span></label>
          <textarea id="swMcpCustomEnv" placeholder="API_KEY=$MY_KEY"></textarea>
        </div>`
      : `<div class="sw-field">
          <label for="swMcpCustomUrl"><span>URL MCP HTTP(S)</span>${isRemote ? `<span class="sw-lbl-hint">vue depuis ${esc(machine)}</span>` : ''}</label>
          <input id="swMcpCustomUrl" placeholder="ex. http://127.0.0.1:3100/mcp">
        </div>`}
    <div class="sw-toolbar">
      <button type="button" class="primary" data-act="swarm-mcp-add-custom" ${isReadOnly ? 'disabled' : ''}>${ic('check')} Ajouter le serveur MCP</button>
      <button type="button" data-act="swarm-mcp-custom-toggle">Annuler</button>
    </div>
  </div>` : '';

  return `<div class="sw-mcp-mgr">
    ${viewHtml}
    <div class="sw-mcp-section">
      <div class="sw-sec-head">
        <h2>Serveurs MCP configur&eacute;s <span class="sw-tab-badge">${esc(String(configured.length))}</span></h2>
        <span class="d-meta-pill">${activeRunner === 'hermes' ? 'config.yaml (mcp_servers)' : '.mcp.json (mcpServers)'}</span>
      </div>
      ${configuredHtml}
    </div>

    ${swarmAgents.length ? `<div class="sw-mcp-section">
      <div class="sw-sec-head">
        <h2>Agents MCP Swarm Control (A2A) <span class="sw-tab-badge">${esc(String(swarmAgents.length))}</span></h2>
        <span class="d-meta-pill">URL directe de l&rsquo;agent r&eacute;sident</span>
      </div>
      <div class="sw-mcp-rows">
        ${swarmAgentRowsHtml}
      </div>
    </div>` : ''}

    <div class="sw-mcp-section">
      <div class="sw-sec-head">
        <h2>Ajouter depuis MCP Control <span class="sw-tab-badge">${esc(String(candidates.length))}</span></h2>
        <div class="sw-mcp-search-bar">
          <input id="swMcpSearch" placeholder="Filtrer un serveur MCP Control&hellip;" value="${esc(swarmMcpSearch)}" data-act="swarm-mcp-search" aria-label="Filtrer les serveurs MCP Control">
        </div>
      </div>
      <div class="sw-mcp-rows">
        <div class="sw-mcp-row ${gwActive ? 'is-added' : ''}">
          <div class="sw-mcp-row-l">
            <div class="sw-mcp-row-info">
              <span class="dot UP"></span>
              <b>Passerelle MCP Control</b>
              <span class="tag swarm">GATEWAY</span>
              ${machineTag(machine)}
              <span class="d-meta-pill">HYBRIDE</span>
              ${gwActive ? '<span class="tag sw-idle">Actif</span>' : ''}
            </div>
            <div class="sw-mcp-row-ep" title="${esc(gwText)}">${esc(gwText)}</div>
          </div>
          <div class="sw-toolbar">
            ${gwActive
              ? `<button type="button" class="danger" data-act="swarm-mcp-remove" data-key="mcp-control" ${isReadOnly ? 'disabled' : ''}>Retirer</button>`
              : `<button type="button" class="primary" data-act="swarm-mcp-add-gw" ${isReadOnly || gwSpec.reason ? 'disabled' : ''}>+ Ajouter Passerelle</button>`}
          </div>
        </div>
        ${mccRowsHtml || '<div class="sw-empty">Aucun serveur MCP Control ne correspond &agrave; ce filtre.</div>'}
      </div>
    </div>

    <div class="sw-mcp-section">
      <div class="sw-sec-head">
        <h2>Serveur MCP personnalis&eacute;</h2>
        <button type="button" data-act="swarm-mcp-custom-toggle" ${isReadOnly ? 'disabled' : ''}>${swarmMcpCustomOpen ? 'Fermer' : '+ Ajouter un MCP personnalisé'}</button>
      </div>
      ${customFormHtml}
    </div>
  </div>`;
}

function renderSwarmAgentWorkspace(opts) {
  const o = opts || {};
  const agents = swarmAllAgents();
  const ress = (swarmData && swarmData.residents) || [];
  const insts = (swarmData && swarmData.instances) || [];
  const resServer = o.resServer || swarmFindResidentFor(o.agentName || swarmCfgAgent) || null;
  const resEntry = resServer ? (ress.find(r => r.id === resServer.id) || resServer) : null;
  const agName = o.agentName || swarmCfgAgent || (resServer && (resServer.swarm_agent || resServer.label)) || '';
  const cfgAg = agName
    ? (agents.find(a => (a.name || '').toLowerCase() === agName.toLowerCase() && (!swarmCfgRunner || a.runner === swarmCfgRunner))
        || agents.find(a => (a.name || '').toLowerCase() === agName.toLowerCase()))
    : null;
  const activeRunner = (swarmCfgData && swarmCfgData.runner) || o.runner || swarmCfgRunner || (cfgAg && cfgAg.runner) || 'claude';
  const filesMap = (swarmCfgData && swarmCfgData.files) || {};
  const isGlobalRo = Boolean(swarmCfgData && swarmCfgData.read_only);
  const st = (resServer && swarmResidentLive[resServer.id]) || (resEntry && resEntry.status) || {};
  const model = swarmExtractAgentModel(filesMap, activeRunner, cfgAg, st);
  const instId = o.instId || (cfgAg && cfgAg._instanceId) || swarmSelectedInst || '';
  const instObj = insts.find(i => i.id === instId) || null;

  const isResUp = Boolean((cfgAg && cfgAg.resident) || (resServer && resServer.state === 'UP'));
  const isBusy = Boolean((cfgAg && cfgAg.running) || st.state === 'busy');
  const agCls = (cfgAg && cfgAg.class) || st.class || (resServer && resServer.swarm_class) || '';
  const resUrl = (cfgAg && cfgAg.resident && cfgAg.resident.url) || (resServer && resServer.url) || '';
  const sameNameRunners = agents.filter(a => (a.name || '').toLowerCase() === agName.toLowerCase());

  const statusPill = isResUp
    ? `<span class="sw-status-pill ${isBusy ? 'is-busy' : 'is-live'}"><span class="sw-status-dot" aria-hidden="true"></span>${isBusy ? 'EN COURS' : 'R\u00c9SIDENT ON'}</span>`
    : (isBusy
        ? '<span class="sw-status-pill is-busy"><span class="sw-status-dot" aria-hidden="true"></span>EN COURS</span>'
        : '<span class="sw-status-pill is-idle"><span class="sw-status-dot" aria-hidden="true"></span>INACTIF</span>');

  const resServerId = (resServer && resServer.id) || '';
  const resEntryVersion = (resEntry && resEntry.version) || (resServer && resServer.version) || '';
  const consoleTgt = resServerId ? ('res:' + resServerId) : (instId ? ('inst:' + instId + ':' + agName) : '');
  const offlineInst = insts.find(i => i.state !== 'UP');

  const compSummary = model.compress.enabled === false
    ? 'OFF'
    : `ON (${Math.round(Number(model.compress.threshold || 0.5) * 100)}%)`;
  const compSub = activeRunner === 'hermes'
    ? `cible ${Math.round(Number(model.compress.targetRatio || 0.2) * 100)}% · prot\u00e8ge ${model.compress.protectLastN || '20'} msg`
    : (activeRunner === 'claude'
        ? (model.compress.enabled ? `CLAUDE_AUTOCOMPACT=${Math.round(Number(model.compress.threshold || 0.5) * 100)}%` : 'DISABLE_AUTO_COMPACT=1')
        : 'compression du contexte');

  const totalStaticTok = model.promptTokens + model.skillTokens;
  const tokBudgetVal = model.contextLength
    ? `${swarmFmtTokens(model.contextLength)} ctx`
    : (model.maxOutput ? `${swarmFmtTokens(model.maxOutput)} out` : `~${swarmFmtTokens(totalStaticTok)} tok`);
  const liveTokVal = model.liveTokens && (model.liveTokens.total || model.liveTokens.input)
    ? `live ${swarmFmtTokens(model.liveTokens.total || model.liveTokens.input)}`
    : `~${swarmFmtTokens(model.promptTokens)} prompt · ~${swarmFmtTokens(model.skillTokens)} skill`;

  const acProf = activeRunner === 'autoclaw' ? swarmAutoclawProfileFor(agName) : null;
  const acAcc = swarmAutoclawAccountLabel(acProf);
  const acRun = swarmAutoclawIsRunning(acProf);
  const quickModels = activeRunner === 'antigravity'
    ? swarmAntigravityModels().map(m => m.id)
    : (activeRunner === 'autoclaw'
        ? swarmAutoclawModels().map(m => m.id)
        : (activeRunner === 'opencode'
            ? swarmOpencodeModels().slice().sort((a, b) => Number(Boolean(b.free)) - Number(Boolean(a.free))).map(m => m.id)
            : (activeRunner === 'hermes'
                ? swarmHermesModels()
                : ['sonnet', 'opus', 'haiku'])));

  const runnerDesc = activeRunner === 'hermes'
    ? 'Profil ~/.hermes (SOUL.md, config.yaml, .env)'
    : (activeRunner === 'antigravity'
        ? 'Harnais agy CLI (prompt.md, settings.json, skill.md)'
        : (activeRunner === 'autoclaw'
            ? 'Harnais Zcode Z.AI (prompt.md, settings.json, moteur headless zcode + fen\u00eatre profil)'
            : (activeRunner === 'opencode'
                ? 'Harnais OpenCode CLI (prompt.md, settings.json, .mcp.json, skill.md, fallback anti-429)'
                : 'Harnais Claude Code (prompt.md, settings.json, .mcp.json, skill.md)')));

  // --- Onglet Moteur & Budget (Harnais, Modèle, Tokens, Compression, ENV) ---
  const modelPresetsHtml = quickModels.slice(0, (activeRunner === 'antigravity' || activeRunner === 'opencode') ? 8 : 6).map(m =>
    `<button type="button" class="sw-preset-chip ${model.model === m ? 'is-sel' : ''}" data-act="swarm-preset-model" data-model="${esc(m)}">${esc(m)}</button>`
  ).join('');

  const hermesProviderHtml = activeRunner === 'hermes' ? `<div class="sw-studio-grid">
      <div class="sw-field">
        <label for="swHermesProvider"><span>Fournisseur (provider)</span></label>
        <input id="swHermesProvider" placeholder="ex. openrouter, zai, anthropic, openai" value="${esc(model.provider)}">
      </div>
      <div class="sw-field">
        <label for="swHermesBaseUrl"><span>Endpoint (base_url)</span><span class="sw-lbl-hint">optionnel</span></label>
        <input id="swHermesBaseUrl" placeholder="ex. https://api.z.ai/api/paas/v4" value="${esc(model.baseUrl)}">
      </div>
    </div>
    <div><button type="button" data-act="swarm-cfg-set-provider" ${isGlobalRo ? 'disabled' : ''}>Enregistrer fournisseur</button></div>` : '';

  const ocDetailRow = activeRunner === 'opencode'
    ? `<div class="sw-quick-agy-wrap">
        <div class="sw-quick-agy">
          <select id="swQuickOcVariant" aria-label="Variante OpenCode">
            <option value=""${!model.ocVariant ? ' selected' : ''}>Variante : d&eacute;faut</option>
            ${['minimal', 'low', 'medium', 'high', 'max', 'xhigh'].map(lv => `<option value="${lv}"${model.ocVariant === lv ? ' selected' : ''}>variant : ${lv}</option>`).join('')}
          </select>
          <input id="swQuickOcAgent" aria-label="Agent OpenCode" placeholder="Agent OpenCode (--agent, ex. build)" value="${esc(model.ocAgent)}">
          <input id="swQuickOcAttach" aria-label="Serveur --attach" placeholder="Serveur --attach (opt.)" value="${esc(model.ocAttach)}">
          <button type="button" data-act="swarm-cfg-set-opencode-profile" ${isGlobalRo ? 'disabled' : ''}>Appliquer profil OpenCode</button>
        </div>
        <div class="sw-quick-agy-adv">
          <input id="swQuickOcFallback" aria-label="Mod&egrave;les fallback anti-429" placeholder="Mod&egrave;les fallback anti-429 (ex. opencode/kimi-k2.5-free, opencode/x-preview-f-free)" value="${esc(model.ocFallbackModels)}">
        </div>
        <div class="sw-agy-flags">
          <label class="sw-check"><input type="checkbox" id="swQuickOcAutoApprove"${model.ocAutoApprove !== false ? ' checked' : ''}><span>Auto-approuver les outils en mode headless (<code>permission: allow</code>)</span></label>
        </div>
      </div>`
    : '';
  const agyQuickRow = activeRunner === 'antigravity'
    ? `<div class="sw-quick-agy-wrap">
        <div class="sw-quick-agy">
          <select id="swQuickAgyEffort" aria-label="Effort Antigravity">
            <option value=""${!model.agyEffort ? ' selected' : ''}>Effort : d&eacute;faut</option>
            ${['low', 'medium', 'high', 'xhigh', 'max'].map(lv => `<option value="${lv}"${model.agyEffort === lv ? ' selected' : ''}>effort : ${lv}</option>`).join('')}
          </select>
          <select id="swQuickAgyMode" aria-label="Mode Antigravity">
            <option value=""${!model.agyMode ? ' selected' : ''}>Mode : d&eacute;faut</option>
            ${SWARM_AGY_MODES.map(([id, lbl]) => `<option value="${esc(id)}"${model.agyMode === id ? ' selected' : ''}>mode : ${esc(lbl)}</option>`).join('')}
          </select>
          <input id="swQuickAgyAccount" aria-label="Compte AGY_ACCOUNT" placeholder="Compte AGY_ACCOUNT (opt.)" value="${esc(model.agyAccount)}">
          <button type="button" data-act="swarm-cfg-set-agy-profile" ${isGlobalRo ? 'disabled' : ''}>Appliquer profil agy</button>
        </div>
        <div class="sw-quick-agy-adv">
          <input id="swQuickAgyProject" aria-label="Projet" placeholder="Projet (--project)" value="${esc(model.agyProject)}">
          <input id="swQuickAgyAgent" aria-label="Agent natif" placeholder="Agent natif (--agent)" value="${esc(model.agyAgent)}">
          <input id="swQuickAgyPrintTimeout" aria-label="Timeout tour" placeholder="Timeout tour (--print-timeout)" value="${esc(model.agyPrintTimeout)}">
          <input id="swQuickAgyAddDirs" aria-label="Dossiers" placeholder="Dossiers (--add-dir, virgules)" value="${esc(model.agyAddDirs)}">
        </div>
        <div class="sw-agy-flags">
          <label class="sw-agy-chk" for="swQuickAgySkipPerms"><input type="checkbox" id="swQuickAgySkipPerms"${model.agySkipPermissions ? ' checked' : ''}><span>Auto-approuver (<code>--dangerously-skip-permissions</code>)</span></label>
          <label class="sw-agy-chk" for="swQuickAgySandbox"><input type="checkbox" id="swQuickAgySandbox"${model.agySandbox ? ' checked' : ''}><span>Sandbox (<code>--sandbox</code>)</span></label>
          <label class="sw-agy-chk" for="swQuickAgyDisableSlash"><input type="checkbox" id="swQuickAgyDisableSlash"${model.agyDisableSlash ? ' checked' : ''}><span>Sans slash/skills (<code>--disable-slash-commands</code>)</span></label>
          <label class="sw-agy-chk" for="swQuickAgyRemoteAgent"><input type="checkbox" id="swQuickAgyRemoteAgent"${model.agyRemoteAgent ? ' checked' : ''}><span>Agent distant (<code>--remote-agent</code>)</span></label>
          <label class="sw-agy-chk" for="swQuickAgyRemoteControl"><input type="checkbox" id="swQuickAgyRemoteControl"${model.agyRemoteControl ? ' checked' : ''}><span>Remote control (<code>--remote-control</code>)</span></label>
        </div>
      </div>`
    : '';
  const acCurMode = model.acMode || 'yolo';
  const acQuickRow = activeRunner === 'autoclaw'
    ? `<div class="sw-quick-ac">
        <select id="swQuickAcMode" aria-label="Mode de permission Zcode">
          ${SWARM_AUTOCLAW_MODES.map(([id, lbl]) => `<option value="${esc(id)}"${acCurMode === id ? ' selected' : ''}>mode : ${esc(lbl)}</option>`).join('')}
        </select>
        <button type="button" data-act="swarm-cfg-set-ac-mode" ${isGlobalRo ? 'disabled' : ''}>Appliquer mode</button>
        ${acRun
          ? `<button type="button" class="danger" data-act="swarm-ac-stop" data-profile="${esc(agName)}">${ic('stop')} Fermer fen&ecirc;tre</button>`
          : `<button type="button" data-act="swarm-ac-launch" data-profile="${esc(agName)}">${ic('external')} Ouvrir fen&ecirc;tre</button>`}
      </div>`
    : '';

  const tokensCardBody = activeRunner === 'hermes'
    ? `<div class="sw-studio-grid">
        <div class="sw-field">
          <label for="swTokCtx"><span>Fen&ecirc;tre de contexte (<code>context_length</code>)</span></label>
          <input id="swTokCtx" type="number" min="4096" step="1024" placeholder="ex. 131072" value="${esc(model.contextLength)}">
        </div>
        <div class="sw-field">
          <label for="swTokMax"><span>Tokens max par r&eacute;ponse (<code>max_tokens</code>)</span></label>
          <input id="swTokMax" type="number" min="256" step="256" placeholder="ex. 8192" value="${esc(model.maxOutput)}">
        </div>
      </div>
      <div class="sw-preset-row">
        ${[65536, 131072, 200000, 262144].map(n => `<button type="button" class="sw-preset-chip" data-act="swarm-preset-tok" data-target="swTokCtx" data-val="${n}">${Math.round(n / 1024)}K ctx</button>`).join('')}
        ${[4096, 8192, 16384].map(n => `<button type="button" class="sw-preset-chip" data-act="swarm-preset-tok" data-target="swTokMax" data-val="${n}">${Math.round(n / 1024)}K out</button>`).join('')}
      </div>`
    : (activeRunner === 'claude'
        ? `<div class="sw-studio-grid">
            <div class="sw-field">
              <label for="swTokMax"><span>Max output tokens (<code>CLAUDE_CODE_MAX_OUTPUT_TOKENS</code>)</span></label>
              <input id="swTokMax" type="number" min="256" step="256" placeholder="ex. 16384" value="${esc(model.maxOutput)}">
            </div>
            <div class="sw-field">
              <label for="swTokThink"><span>Budget r&eacute;flexion (<code>MAX_THINKING_TOKENS</code>)</span></label>
              <input id="swTokThink" type="number" min="0" step="1024" placeholder="ex. 10240" value="${esc(model.thinkingBudget)}">
            </div>
          </div>
          <div class="sw-preset-row">
            ${[4096, 8192, 16384, 32768].map(n => `<button type="button" class="sw-preset-chip" data-act="swarm-preset-tok" data-target="swTokMax" data-val="${n}">${Math.round(n / 1024)}K out</button>`).join('')}
            ${[0, 8192, 16384, 32768].map(n => `<button type="button" class="sw-preset-chip" data-act="swarm-preset-tok" data-target="swTokThink" data-val="${n}">${n === 0 ? '0 think' : Math.round(n / 1024) + 'K think'}</button>`).join('')}
          </div>`
        : `<div class="sw-studio-grid">
            <div class="sw-field">
              <label for="swTokCtx"><span>Fen&ecirc;tre de contexte (<code>contextLength</code>)</span></label>
              <input id="swTokCtx" type="number" min="4096" step="1024" placeholder="ex. 128000" value="${esc(model.contextLength)}">
            </div>
            <div class="sw-field">
              <label for="swTokMax"><span>Tokens max sortie (<code>maxTokens</code>)</span></label>
              <input id="swTokMax" type="number" min="256" step="256" placeholder="ex. 8192" value="${esc(model.maxOutput)}">
            </div>
          </div>`);

  const compPresetsHtml = `<div class="sw-preset-row">
    ${['0.15', '0.30', '0.50', '0.70', '0.85'].map(v => `<button type="button" class="sw-preset-chip ${Number(model.compress.threshold || 0.5).toFixed(2) === v ? 'is-sel' : ''}" data-act="swarm-preset-tok" data-target="swCompThresh" data-val="${v}">${v === '0.50' ? '0.50 (d&eacute;faut)' : v}</button>`).join('')}
  </div>`;

  const compressCardBody = activeRunner === 'hermes'
    ? `<label class="sw-check"><input type="checkbox" id="swCompEnabled"${model.compress.enabled !== false ? ' checked' : ''}> Activer la compression automatique du contexte (<code>compression.enabled</code>)</label>
      <div class="sw-studio-grid">
        <div class="sw-field">
          <label for="swCompThresh"><span>Seuil d&eacute;clencheur (fraction)</span><span class="sw-lbl-hint">0.05 &ndash; 0.95 (d&eacute;faut 0.50)</span></label>
          <input id="swCompThresh" type="number" step="0.05" min="0.05" max="0.95" value="${esc(model.compress.threshold || '0.50')}">
        </div>
        <div class="sw-field">
          <label for="swCompRatio"><span>Ratio cible (<code>target_ratio</code>)</span></label>
          <input id="swCompRatio" type="number" step="0.05" min="0.05" max="0.8" value="${esc(model.compress.targetRatio)}">
        </div>
        <div class="sw-field">
          <label for="swCompProtect"><span>Messages r&eacute;cents prot&eacute;g&eacute;s</span></label>
          <input id="swCompProtect" type="number" min="1" max="200" value="${esc(model.compress.protectLastN)}">
        </div>
        <div class="sw-field">
          <label for="swCompThreshTok"><span>Plafond absolu tokens</span><span class="sw-lbl-hint">optionnel</span></label>
          <input id="swCompThreshTok" type="number" min="1024" step="1024" placeholder="auto" value="${esc(model.compress.thresholdTokens)}">
        </div>
      </div>
      ${compPresetsHtml}
      <div class="sw-field">
        <label for="swCompModel"><span>Mod&egrave;le auxiliaire de r&eacute;sum&eacute;</span><span class="sw-lbl-hint">optionnel</span></label>
        <input id="swCompModel" placeholder="mod&egrave;le par d&eacute;faut" value="${esc(model.compress.summaryModel)}">
      </div>`
    : (activeRunner === 'claude'
        ? `<label class="sw-check"><input type="checkbox" id="swCompEnabled"${model.compress.enabled !== false ? ' checked' : ''}> Activer l'auto-compaction Claude (<code>DISABLE_AUTO_COMPACT</code>)</label>
          <div class="sw-field">
            <label for="swCompThresh"><span>Seuil d&eacute;clencheur (<code>CLAUDE_AUTOCOMPACT_PCT_OVERRIDE</code>)</span><span class="sw-lbl-hint">0.05 &ndash; 0.95 (d&eacute;faut 0.50 = 50 %)</span></label>
            <input id="swCompThresh" type="number" step="0.05" min="0.05" max="0.95" placeholder="0.50" value="${esc(model.compress.threshold || '0.50')}">
          </div>
          ${compPresetsHtml}`
        : `<label class="sw-check"><input type="checkbox" id="swCompEnabled"${model.compress.enabled !== false ? ' checked' : ''}> Activer la compression du contexte</label>
          <div class="sw-field">
            <label for="swCompThresh"><span>Seuil d&eacute;clencheur (fraction)</span><span class="sw-lbl-hint">0.05 &ndash; 0.95 (d&eacute;faut 0.50)</span></label>
            <input id="swCompThresh" type="number" step="0.05" min="0.05" max="0.95" placeholder="0.50" value="${esc(model.compress.threshold || '0.50')}">
          </div>
          ${compPresetsHtml}`);

  const schedRow = activeRunner !== 'hermes'
    ? `<div class="sw-quick-sched">
        <input id="swQuickSchedEvery" aria-label="Cycle" placeholder="Cycle (5m, 1h)" value="${esc((model.schedule && model.schedule.every) || '')}">
        <input id="swQuickSchedWin" aria-label="Fen&ecirc;tre 09:00-18:00" placeholder="Fen&ecirc;tre 09:00-18:00" value="${esc((model.schedule && model.schedule.window) || '')}">
        <input id="swQuickSchedPrompt" aria-label="Prompt planifi&eacute;" placeholder="Prompt planifi&eacute; (from: schedule)&hellip;" value="${esc((model.schedule && model.schedule.prompt) || '')}">
        <button type="button" data-act="swarm-cfg-set-sched" ${isGlobalRo ? 'disabled' : ''}>Planifier</button>
        ${model.schedule ? `<button type="button" class="danger" data-act="swarm-cfg-clr-sched" ${isGlobalRo ? 'disabled' : ''}>Retirer</button>` : '<span></span>'}
      </div>`
    : '';

  const envKeysHtml = model.envKeys.length
    ? `<div class="sw-env-keys">${model.envKeys.map(e => `<span class="d-meta-pill" title="Variable configur&eacute;e${e.masked ? ' (valeur masqu\u00e9e)' : ''}">${esc(e.key)}${e.masked ? ' · ***' : ''}</span>`).join('')}</div>`
    : '<div class="sw-lbl-hint">Aucune variable ENV d&eacute;clar&eacute;e sur ce profil.</div>';

  const generalPane = `<div class="sw-agent-grid">
    <div class="sw-panel">
      <div class="sw-panel-head"><span>Harnais &amp; Ex&eacute;cution</span>${swarmRunnerBadge(activeRunner)}</div>
      <div class="sw-panel-body">
        <div class="sw-lbl-hint">${esc(runnerDesc)}</div>
        ${sameNameRunners.length > 1 ? `<div class="sw-preset-row"><span>Profils disponibles :</span>${sameNameRunners.map(a => `<button type="button" class="sw-preset-chip ${a.runner === activeRunner ? 'is-sel' : ''}" data-act="swarm-inspect-agent" data-inst="${esc(a._instanceId)}" data-name="${esc(a.name)}" data-runner="${esc(a.runner || '')}">${esc(a.runner || '?')}</button>`).join('')}</div>` : ''}
        <div class="sw-toolbar">
          <button type="button" data-act="swarm-clone-harness" data-inst="${esc(instId)}" data-name="${esc(agName)}" data-runner="${esc(activeRunner)}" ${(!instId || isGlobalRo) ? 'disabled' : ''}>Dupliquer vers un autre harnais&hellip;</button>
          ${['hermes', 'antigravity', 'claude', 'autoclaw', 'opencode', 'grokbot'].includes(activeRunner) ? `<button type="button" data-act="swarm-open-harness" data-harness="${esc(activeRunner)}">${ic('lock')} Comptes &amp; MAJ (${esc(activeRunner)})</button>` : ''}
        </div>
      </div>
    </div>

    <div class="sw-panel">
      <div class="sw-panel-head"><span>Mod&egrave;le IA</span><span class="d-meta-pill">${esc(model.model || 'd\u00e9faut')}</span></div>
      <div class="sw-panel-body">
        <datalist id="swQuickModelPresets">${quickModels.map(m => `<option value="${esc(m)}"></option>`).join('')}</datalist>
        <div class="sw-quick-row">
          <input id="swQuickModel" aria-label="Mod&egrave;le IA" list="swQuickModelPresets" placeholder="Mod&egrave;le IA (ex. ${esc(quickModels.slice(0, 2).join(', '))})" value="${esc(model.model)}">
          <button type="button" class="primary" data-act="swarm-cfg-set-model" ${isGlobalRo ? 'disabled' : ''}>Appliquer mod&egrave;le</button>
        </div>
        <div class="sw-preset-row">${modelPresetsHtml}</div>
        ${hermesProviderHtml}
        ${agyQuickRow}
        ${ocDetailRow}
        ${acQuickRow}
      </div>
    </div>

    <div class="sw-panel">
      <div class="sw-panel-head"><span>Tokens &amp; Fen&ecirc;tre de contexte</span><span class="d-meta-pill">~${esc(swarmFmtTokens(totalStaticTok))} tok statiques</span></div>
      <div class="sw-panel-body">
        <div class="sw-preset-row">
          <span class="d-meta-pill">Prompt : ~${esc(swarmFmtTokens(model.promptTokens))} tok (${esc(swarmFmtBytes(model.promptBytes))})</span>
          <span class="d-meta-pill">Skills : ~${esc(swarmFmtTokens(model.skillTokens))} tok (${esc(swarmFmtBytes(model.skillBytes))})</span>
          ${model.liveTokens ? `<span class="tag sw-live">Live : ${esc(swarmFmtTokens(model.liveTokens.total || model.liveTokens.input || 0))} tok</span>` : ''}
        </div>
        ${tokensCardBody}
        <div class="sw-toolbar">
          <button type="button" class="primary" data-act="swarm-cfg-set-tokens" ${isGlobalRo ? 'disabled' : ''}>Appliquer tokens</button>
        </div>
      </div>
    </div>

    <div class="sw-panel">
      <div class="sw-panel-head"><span>Compression du contexte</span><span class="d-meta-pill">${esc(compSummary)}</span></div>
      <div class="sw-panel-body">
        ${compressCardBody}
        <div class="sw-toolbar">
          <button type="button" class="primary" data-act="swarm-cfg-set-compress" ${isGlobalRo ? 'disabled' : ''}>Appliquer compression</button>
          <button type="button" data-act="swarm-cfg-reset-compress" ${isGlobalRo ? 'disabled' : ''}>R&eacute;initialiser (0.50)</button>
          ${resServerId ? `<button type="button" class="danger" data-act="swarm-res-sess-reset" data-id="${esc(resServerId)}" ${isGlobalRo ? 'disabled' : ''}>Reset session</button>` : ''}
        </div>
      </div>
    </div>
  </div>

  <div class="sw-quick-cfg">
    <div class="sw-logs-head"><span>Cl&eacute;s ENV, Secrets &amp; Planification</span><span class="d-meta-pill">${esc(String(model.envKeys.length))} cl&eacute;${plS(model.envKeys.length)}</span></div>
    ${envKeysHtml}
    <div class="sw-preset-row">
      ${['ANTHROPIC_AUTH_TOKEN', 'OPENAI_API_KEY', 'OPENROUTER_API_KEY', 'DISCORD_BOT_TOKEN'].map(k => `<button type="button" class="sw-preset-chip" data-act="swarm-preset-env" data-key="${esc(k)}">${esc(k)}</button>`).join('')}
    </div>
    <div class="sw-quick-env">
      <input id="swQuickEnvK" aria-label="Cl&eacute; ENV" placeholder="Cl&eacute; ENV (ex. DISCORD_BOT_TOKEN)">
      <input id="swQuickEnvV" aria-label="Valeur secr&egrave;te" type="password" placeholder="Valeur secr&egrave;te (jamais lue en clair)">
      <button type="button" data-act="swarm-cfg-set-env" ${isGlobalRo ? 'disabled' : ''}>Poser ENV</button>
    </div>
    ${schedRow}
  </div>`;

  // --- Onglet Prompt ---
  const promptFileName = activeRunner === 'hermes' ? 'SOUL.md (prompt.md)' : 'prompt.md';
  const promptLines = model.promptText ? model.promptText.split(/\r?\n/).length : 0;
  const promptPane = `<div class="sw-panel">
    <div class="sw-panel-head">
      <span>Prompt syst&egrave;me &mdash; <code>${esc(promptFileName)}</code></span>
      <div class="sw-editor-meta">
        <span class="d-meta-pill">${esc(String(promptLines))} lignes</span>
        <span class="d-meta-pill">${esc(swarmFmtBytes(model.promptBytes))}</span>
        <span class="d-meta-pill">~${esc(swarmFmtTokens(model.promptTokens))} tokens</span>
        ${swarmPromptDirty ? '<span class="tag sw-busy" id="swPromptDirtyBadge">non enregistr&eacute;</span>' : ''}
        ${isGlobalRo ? '' : '<span class="d-meta-pill">Ctrl+S</span>'}
      </div>
    </div>
    <div class="sw-panel-body">
      <div class="sw-field">
        <textarea id="swPromptEditor" aria-label="Consigne de l'agent (prompt.md)" class="sw-editor-lg" placeholder="D&eacute;finissez le persona, les r&egrave;gles, les outils autoris&eacute;s et le format de sortie de l'agent&hellip;" ${isGlobalRo ? 'disabled' : ''}>${esc(model.promptText)}</textarea>
      </div>
      <div class="sw-toolbar">
        <button type="button" class="primary" data-act="swarm-save-prompt" ${isGlobalRo ? 'disabled' : ''}>${ic('check')} Enregistrer le prompt</button>
        <button type="button" data-act="swarm-copy-prompt">${ic('copy')} Copier</button>
        <button type="button" data-act="swarm-revert-prompt" ${swarmPromptDirty ? '' : 'disabled'}>R&eacute;tablir</button>
      </div>
    </div>
  </div>`;

  // --- Onglet Skills ---
  const skillChipsHtml = model.skills.length
    ? `<div class="sw-skill-chips">${model.skills.map(sk => `<span class="sw-skill-chip">${esc(sk)}</span>`).join('')}</div>`
    : '<div class="sw-lbl-hint">Aucune section <code># Skill</code> d&eacute;tect&eacute;e dans <code>skill.md</code>.</div>';
  const hermesSkillEntries = Object.entries(model.hermesSkills || {});
  const hermesSkillInfo = activeRunner === 'hermes' && hermesSkillEntries.length
    ? `<div class="sw-preset-row"><span>Section YAML <code>skills:</code> :</span>${hermesSkillEntries.map(([k, v]) => `<span class="d-meta-pill">${esc(k)}: ${esc(v)}</span>`).join('')}</div>`
    : '';
  const skillAddBox = swarmSkillAddOpen ? `<div class="sw-skill-add-box">
    <div class="sw-field">
      <label for="swSkillNewName"><span>Nom du skill</span></label>
      <input id="swSkillNewName" placeholder="ex. Analyse technique BTC, Audit s&eacute;curit&eacute;">
    </div>
    <div class="sw-field">
      <label for="swSkillNewBody"><span>Proc&eacute;dure / instructions du skill</span></label>
      <textarea id="swSkillNewBody" placeholder="1. &Eacute;tapes &agrave; suivre&#10;2. Outils MCP &agrave; privil&eacute;gier&#10;3. Format de sortie attendu"></textarea>
    </div>
    <div class="sw-toolbar">
      <button type="button" class="primary" data-act="swarm-skill-add-submit" ${isGlobalRo ? 'disabled' : ''}>${ic('check')} Ajouter &agrave; skill.md</button>
      <button type="button" data-act="swarm-skill-add-toggle">Annuler</button>
    </div>
  </div>` : '';
  const skillPane = `<div class="sw-panel">
    <div class="sw-panel-head">
      <span>Skills &amp; Capacit&eacute;s &mdash; <code>skill.md</code></span>
      <div class="sw-editor-meta">
        <span class="d-meta-pill">${esc(String(model.skills.length))} skill${plS(model.skills.length)}</span>
        <span class="d-meta-pill">~${esc(swarmFmtTokens(model.skillTokens))} tokens</span>
        ${swarmSkillDirty ? '<span class="tag sw-busy" id="swSkillDirtyBadge">non enregistr&eacute;</span>' : ''}
        <button type="button" data-act="swarm-skill-add-toggle" ${isGlobalRo ? 'disabled' : ''}>${swarmSkillAddOpen ? 'Fermer' : '+ Ajouter un skill'}</button>
      </div>
    </div>
    <div class="sw-panel-body">
      ${skillChipsHtml}
      ${hermesSkillInfo}
      ${skillAddBox}
      <div class="sw-field">
        <textarea id="swSkillEditor" aria-label="Contenu Markdown de skill.md" class="sw-editor-lg" placeholder="Contenu Markdown (et frontmatter YAML optionnel) de skill.md&hellip;" ${isGlobalRo ? 'disabled' : ''}>${esc(model.skillText)}</textarea>
      </div>
      <div class="sw-toolbar">
        <button type="button" class="primary" data-act="swarm-save-skill" ${isGlobalRo ? 'disabled' : ''}>${ic('check')} Enregistrer skill.md</button>
      </div>
    </div>
  </div>`;

  // --- Onglet MCP ---
  const mcpPane = renderSwarmMcpSection(filesMap, activeRunner, isGlobalRo);

  // --- Onglet Fichiers bruts ---
  const cfgFiles = swarmAvailableCfgFiles(filesMap, activeRunner);
  if (!cfgFiles.includes(swarmCfgFile)) swarmCfgFile = cfgFiles[0] || 'prompt.md';
  const isReadOnlyFile = !swarmIsCfgFileWritable(swarmCfgFile, activeRunner, isGlobalRo);
  const curContent = filesMap[swarmCfgFile] != null
    ? (typeof filesMap[swarmCfgFile] === 'string' ? filesMap[swarmCfgFile] : JSON.stringify(filesMap[swarmCfgFile], null, 2))
    : '';
  const filesPane = `<div class="sw-panel">
    <div class="sw-panel-head">
      <span>Fichiers bruts de configuration</span>
      ${isGlobalRo ? '<span class="d-meta-pill">lecture seule (via r&eacute;sident)</span>' : ''}
    </div>
    <div class="sw-panel-body">
      ${renderSwarmFilePicker(cfgFiles)}
      <div class="sw-field">
        <label for="swCfgEditor"><span>${esc(swarmCfgFile)}${activeRunner === 'hermes' && swarmCfgFile === 'prompt.md' ? ' (SOUL.md)' : (activeRunner === 'hermes' && swarmCfgFile === 'settings.json' ? ' (config.yaml)' : '')}</span><span class="sw-toolbar">${swarmCfgDirty ? '<span class="tag sw-busy" id="swCfgDirtyBadge">non enregistr&eacute;</span>' : ''}${isReadOnlyFile ? '' : '<span class="d-meta-pill">Ctrl+S</span>'}</span></label>
        <textarea id="swCfgEditor" class="sw-editor-lg" placeholder="Contenu de ${esc(swarmCfgFile)}&hellip;" ${isReadOnlyFile ? 'disabled' : ''}>${esc(curContent)}</textarea>
      </div>
      <div class="sw-toolbar">
        <button type="button" class="primary" data-act="swarm-cfg-save" ${(!swarmCfgAgent || isReadOnlyFile) ? 'disabled' : ''}>${ic('check')} Enregistrer ${esc(swarmCfgFile)}</button>
      </div>
    </div>
  </div>`;

  let activeBody = generalPane;
  if (swarmAgentTab === 'prompt') activeBody = promptPane;
  else if (swarmAgentTab === 'skills') activeBody = skillPane;
  else if (swarmAgentTab === 'mcp') activeBody = mcpPane;
  else if (swarmAgentTab === 'files') activeBody = filesPane;

  const loadingBanner = (!swarmCfgData && agName)
    ? `<div class="loading-card" role="status"><span class="spin">${ic('refresh')}</span><span>Chargement de la configuration de <b>${esc(agName)}</b>&hellip;</span></div>`
    : '';

  const roBanner = isGlobalRo
    ? `<div class="sw-banner is-warn">
        <div class="sw-banner-l">${ic('lock')} <div>Configuration charg&eacute;e en <b>lecture seule</b> depuis le serveur r&eacute;sident (aucune instance orchestrateur <code>swarm-control</code> UP d&eacute;tect&eacute;e pour appliquer les modifications).</div></div>
        ${offlineInst ? `<div class="sw-banner-acts"><button type="button" class="primary" data-act="row-act" data-op="start" data-id="${esc(offlineInst.id)}">${ic('play')} D&eacute;marrer ${esc(offlineInst.label)}</button></div>` : ''}
      </div>`
    : '';

  return `<div class="sw-agent-ws">
    ${o.inAgentsTab ? `<nav class="crumb sw-agent-crumb" aria-label="Fil d'Ariane"><button type="button" class="crumb-link" data-act="swarm-inspect-close" title="Retourner directement &agrave; la liste des agents">Agents</button><span class="crumb-sep" aria-hidden="true">/</span><b>${esc(agName || 'Agent')}</b><button type="button" class="sw-back-btn crumb-back" data-act="swarm-agent-back" title="${esc(swarmBackHintLabel())}">&larr; Pr&eacute;c&eacute;dent</button></nav>` : ''}
    <div class="sw-agent-hero">
      <div class="sw-agent-hero-top">
        <div class="sw-agent-hero-id">
          <div class="sw-agent-avatar">${swarmIconSvg('ic-hornet', agName, 'resident', agCls)}${(isResUp || isBusy) ? `<span class="sw-avatar-dot${isBusy ? ' is-busy' : ''}" aria-hidden="true"></span>` : ''}</div>
          <div class="sw-card-id">
            <div class="sw-toolbar">
              <h2 class="sw-studio-title">${esc(agName || 'Agent')}</h2>
              ${statusPill}
              ${swarmRunnerBadge(activeRunner)}
              ${swarmBuildBadges(agName, instId, st, resEntryVersion)}
            </div>
            <div class="sw-toolbar">
              ${renderClassSelect(agName, resServerId, agCls, instId, activeRunner)}
              ${instObj ? `<span class="d-meta-pill">${esc(swarmInstScopeLabel(instObj))}</span>` : ''}
              ${resUrl ? `<span class="srow-pill">${esc(resUrl.replace(/^https?:\/\//, ''))}</span>` : ''}
              ${st.session ? `<span class="d-meta-pill" title="Session ${esc(String(st.session))}">sess ${esc(String(st.session).slice(0, 10))}</span>` : ''}
              ${st.turnsDone != null ? `<span class="d-meta-pill">${esc(String(st.turnsDone))} tour${plS(st.turnsDone)}</span>` : ''}
            </div>
          </div>
        </div>
        <div class="sw-agent-hero-acts">
          ${instId && agName && activeRunner !== 'autoclaw' ? (isResUp
            ? `<button type="button" class="danger" data-act="swarm-agent-stop" data-inst="${esc(instId)}" data-name="${esc(agName)}" data-runner="${esc(activeRunner)}">${ic('stop')} Stopper</button>`
            : `<button type="button" class="primary" data-act="swarm-agent-start" data-inst="${esc(instId)}" data-name="${esc(agName)}" data-runner="${esc(activeRunner)}">${ic('play')} D&eacute;marrer</button>`) : ''}
          ${activeRunner === 'autoclaw' && agName ? (acRun
            ? `<button type="button" class="danger" data-act="swarm-ac-stop" data-profile="${esc(agName)}">${ic('stop')} Fermer fen&ecirc;tre</button>`
            : `<button type="button" class="primary" data-act="swarm-ac-launch" data-profile="${esc(agName)}">${ic('external')} Fen&ecirc;tre Zcode</button>`) : ''}
          ${consoleTgt ? `<button type="button" data-act="swarm-open-console" data-target="${esc(consoleTgt)}" data-agent="${esc(agName)}" data-inst="${esc(instId)}">${ic('terminal')} Dialoguer</button>` : ''}
          ${resServerId && isResUp && swarmResHasCap(resServerId, 'has_reload', 'reload') ? `<button type="button" data-act="swarm-res-reload" data-id="${esc(resServerId)}">Reload .env</button>` : ''}
          ${resServerId && isResUp ? `<button type="button" data-act="swarm-res-sess-reset" data-id="${esc(resServerId)}">Nouvelle session</button>` : ''}
          <button type="button" data-act="swarm-refresh">${ic('refresh')} Actualiser</button>
          ${instId && agName ? `<button type="button" class="danger sw-btn-del" data-act="swarm-agent-delete" data-inst="${esc(instId)}" data-name="${esc(agName)}" data-runner="${esc(activeRunner)}" aria-label="Supprimer ${esc(agName)}" title="Supprimer l'agent">${ic('trash')}</button>` : ''}
        </div>
      </div>

      <div class="sw-agent-kpis">
        <div class="sw-akpi">
          <span class="sw-akpi-lbl">Harnais</span>
          <span class="sw-akpi-val">${esc(activeRunner)}</span>
          <span class="sw-akpi-sub">${activeRunner === 'autoclaw' ? esc(acAcc || (acRun ? 'fen\u00eatre ouverte' : 'profil Zcode')) : esc(model.provider || (activeRunner === 'hermes' ? 'config.yaml' : 'settings.json'))}</span>
        </div>
        <div class="sw-akpi">
          <span class="sw-akpi-lbl">Mod&egrave;le IA</span>
          <span class="sw-akpi-val" title="${esc(model.model || 'd\u00e9faut')}">${esc(model.model || 'd\u00e9faut')}</span>
          <span class="sw-akpi-sub">${activeRunner === 'antigravity' && model.agyEffort ? 'effort : ' + esc(model.agyEffort) : (activeRunner === 'opencode' && model.ocVariant ? 'variant : ' + esc(model.ocVariant) : (activeRunner === 'autoclaw' ? 'mode : ' + esc(acCurMode) : (model.baseUrl ? esc(model.baseUrl) : 'mod\u00e8le actif')))}</span>
        </div>
        <div class="sw-akpi">
          <span class="sw-akpi-lbl">Tokens</span>
          <span class="sw-akpi-val">${esc(tokBudgetVal)}</span>
          <span class="sw-akpi-sub">${esc(liveTokVal)}</span>
        </div>
        <div class="sw-akpi">
          <span class="sw-akpi-lbl">Compression</span>
          <span class="sw-akpi-val">${esc(compSummary)}</span>
          <span class="sw-akpi-sub">${esc(compSub)}</span>
        </div>
        <div class="sw-akpi">
          <span class="sw-akpi-lbl">Prompt &amp; Skills</span>
          <span class="sw-akpi-val">${esc(swarmFmtBytes(model.promptBytes))}</span>
          <span class="sw-akpi-sub">${esc(String(model.skills.length))} skill${plS(model.skills.length)} · ~${esc(swarmFmtTokens(totalStaticTok))} tok</span>
        </div>
        <div class="sw-akpi">
          <span class="sw-akpi-lbl">Serveurs MCP</span>
          <span class="sw-akpi-val">${esc(String(model.mcpList.length))}</span>
          <span class="sw-akpi-sub">${model.mcpList.length ? esc(model.mcpList.slice(0, 2).map(m => m.key).join(', ') + (model.mcpList.length > 2 ? '…' : '')) : 'aucun c\u00e2bl\u00e9'}</span>
        </div>
      </div>
    </div>

    ${roBanner}
    ${loadingBanner}

    <div class="sw-tabs sw-subtabs" role="tablist" aria-label="Sections de gestion de l'agent">
      <button type="button" class="sw-tab ${swarmAgentTab==='general'?'sel':''}" role="tab" aria-selected="${swarmAgentTab==='general'?'true':'false'}" data-act="swarm-agent-tab" data-tab="general">${ic('gear')}<span>Moteur &amp; Budget</span></button>
      <button type="button" class="sw-tab ${swarmAgentTab==='prompt'?'sel':''}" role="tab" aria-selected="${swarmAgentTab==='prompt'?'true':'false'}" data-act="swarm-agent-tab" data-tab="prompt">${ic('terminal')}<span>Prompt</span><span class="sw-tab-badge">~${esc(swarmFmtTokens(model.promptTokens))}</span></button>
      <button type="button" class="sw-tab ${swarmAgentTab==='skills'?'sel':''}" role="tab" aria-selected="${swarmAgentTab==='skills'?'true':'false'}" data-act="swarm-agent-tab" data-tab="skills">${ic('zap')}<span>Skills</span><span class="sw-tab-badge">${esc(String(model.skills.length))}</span></button>
      <button type="button" class="sw-tab ${swarmAgentTab==='mcp'?'sel':''}" role="tab" aria-selected="${swarmAgentTab==='mcp'?'true':'false'}" data-act="swarm-agent-tab" data-tab="mcp">${ic('tag')}<span>Serveurs MCP</span><span class="sw-tab-badge">${esc(String(model.mcpList.length))}</span></button>
      <button type="button" class="sw-tab ${swarmAgentTab==='files'?'sel':''}" role="tab" aria-selected="${swarmAgentTab==='files'?'true':'false'}" data-act="swarm-agent-tab" data-tab="files">${ic('copy')}<span>Fichiers bruts</span></button>
    </div>

    ${activeBody}
  </div>`;
}

/* Choix du fichier brut à éditer : rangée de pastilles (et non un 3e niveau d'onglets). */
function renderSwarmFilePicker(cfgFiles) {
  return `<div class="sw-file-picker" role="radiogroup" aria-label="Fichier &agrave; &eacute;diter">
    <span class="sw-file-picker-lbl">Fichier :</span>
    ${cfgFiles.map(f => {
      const sel = swarmCfgFile === f;
      return `<button type="button" class="sw-file-chip ${sel ? 'is-sel' : ''}" role="radio" aria-checked="${sel ? 'true' : 'false'}" data-act="swarm-cfg-file" data-file="${esc(f)}">${esc(f)}</button>`;
    }).join('')}
  </div>`;
}

function swarmFoldOpen(name, dflt) {
  try {
    const v = localStorage.getItem('mcc.fold.' + name);
    if (v !== null) return v === 'true';
  } catch (e) {}
  return Boolean(dflt);
}

function swarmAvailableCfgFiles(filesMap, runner) {
  const keys = Object.keys(filesMap || {});
  if (!keys.length) {
    if (runner === 'antigravity') return ['prompt.md', 'settings.json', 'skill.md'];
    if (runner === 'opencode' || runner === 'grokbot') return ['prompt.md', 'settings.json', 'skill.md', '.mcp.json'];
    if (runner === 'autoclaw') return ['prompt.md', 'settings.json'];
    if (runner === 'hermes') return ['prompt.md', 'settings.json', '.mcp.json', '.env'];
    return ['prompt.md', 'settings.json', '.mcp.json', 'skill.md'];
  }
  const order = ['prompt.md', 'settings.json', '.mcp.json', 'skill.md', '.env'];
  const sorted = order.filter(k => keys.includes(k));
  keys.forEach(k => { if (!sorted.includes(k)) sorted.push(k); });
  if ((runner === 'claude' || runner === 'antigravity' || runner === 'opencode') && !sorted.includes('skill.md')) sorted.push('skill.md');
  return sorted;
}

