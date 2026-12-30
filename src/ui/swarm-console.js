function renderSwarmConsoleTab(insts, ress, agents, jobs) {
  const targetOpts = [];
  for (const r of ress) {
    targetOpts.push(`<option value="res:${esc(r.id)}"${swarmConsoleTarget === 'res:' + r.id ? ' selected' : ''}>[R\u00e9sident] ${esc(r.agent || r.label)} (${esc(r.state)})</option>`);
  }
  for (const a of agents) {
    const val = 'inst:' + a._instanceId + ':' + a.name;
    targetOpts.push(`<option value="${esc(val)}"${swarmConsoleTarget === val ? ' selected' : ''}>[Run] ${esc(a.name)} (${esc(a.runner || '?')})</option>`);
  }
  for (const inst of insts) {
    const val = 'arch:' + inst.id;
    targetOpts.push(`<option value="${esc(val)}"${swarmConsoleTarget === val ? ' selected' : ''}>[Arch\u00e9type \u00e9ph\u00e9m\u00e8re] ${esc(inst.label)} (${esc(inst.state)})</option>`);
  }

  let selectedRes = null;
  if (swarmConsoleTarget.startsWith('res:')) {
    const rid = swarmConsoleTarget.slice(4);
    selectedRes = ress.find(r => r.id === rid) || null;
  }

  let statusBar = '';
  let histMoreBtn = '';
  let logsDrawer = '';
  let memDrawer = '';
  let bridgeDrawer = '';
  if (selectedRes) {
    const st = swarmResidentLive[selectedRes.id] || selectedRes.status || {};
    const stName = st.state || (selectedRes.state === 'UP' ? 'idle' : 'offline');
    const hInfo = swarmHistLoaded[selectedRes.id];
    if (hInfo && hInfo.hasMore) {
      histMoreBtn = `<div class="sw-empty-acts"><button type="button" data-act="swarm-res-hist-more" data-id="${esc(selectedRes.id)}">Charger les tours plus anciens</button></div>`;
    }
    const logsOn = Boolean(swarmResLogsOpen[selectedRes.id] && swarmResLogsOpen[selectedRes.id].open);
    const memOn = Boolean(swarmResMemOpen[selectedRes.id] && swarmResMemOpen[selectedRes.id].open);
    const brOn = Boolean(swarmResBridgeOpen[selectedRes.id] && swarmResBridgeOpen[selectedRes.id].open);
    statusBar = `<div class="sw-status-bar">
      <div class="sw-status-meta">
        <span class="tag ${stName === 'busy' ? 'sw-busy' : (selectedRes.state === 'UP' ? 'sw-idle' : 'sw-off')}">${esc(stName.toUpperCase())}</span>
        ${st.runner ? swarmRunnerBadge(st.runner) : ''}
        ${swarmBuildBadges(selectedRes.agent || selectedRes.label, '', st, selectedRes.version, selectedRes.url)}
        <span>file : <b>${esc(String(st.queueLength || 0))}</b></span>
        <span>tours : <b>${esc(String(st.turnsDone || 0))}</b></span>
        ${st.session ? `<span class="d-meta-pill" title="Session ${esc(String(st.session))}">session ${esc(String(st.session).slice(0, 12))}</span>` : '<span class="d-meta-pill">sans session</span>'}
        ${st.current && st.current.from ? `<span>en cours (${esc(st.current.from)}) ${esc(String(st.current.elapsedMs || 0))} ms</span>` : ''}
      </div>
      <div class="sw-status-acts">
        <button type="button" data-act="swarm-res-status" data-id="${esc(selectedRes.id)}">Statut</button>
        <button type="button" class="${logsOn ? 'sel' : ''}" aria-pressed="${logsOn ? 'true' : 'false'}" data-act="swarm-res-logs" data-id="${esc(selectedRes.id)}">Logs</button>
        ${swarmResHasCap(selectedRes.id, 'has_memory', 'memory_search') ? `<button type="button" class="${memOn ? 'sel' : ''}" aria-pressed="${memOn ? 'true' : 'false'}" data-act="swarm-res-mem-toggle" data-id="${esc(selectedRes.id)}">M&eacute;moire</button>` : ''}
        ${selectedRes.bridge_port ? `<button type="button" class="${brOn ? 'sel' : ''}" aria-pressed="${brOn ? 'true' : 'false'}" data-act="swarm-bridge-toggle" data-id="${esc(selectedRes.id)}" data-port="${esc(String(selectedRes.bridge_port))}">Bridge :${esc(String(selectedRes.bridge_port))}</button>` : ''}
        ${swarmResHasCap(selectedRes.id, 'has_reload', 'reload') ? `<button type="button" data-act="swarm-res-reload" data-id="${esc(selectedRes.id)}" title="Relire &agrave; chaud .env et EXTERNAL_ENV_PATH">Reload .env</button>` : ''}
        <button type="button" data-act="swarm-res-sess-reset" data-id="${esc(selectedRes.id)}" title="Oublier la session courante">Nouvelle session</button>
        <button type="button" data-act="swarm-res-sess-set" data-id="${esc(selectedRes.id)}" title="Forcer un ID de session">Session&hellip;</button>
        <span class="sw-status-danger">
          <button type="button" class="danger" data-act="swarm-res-stop" data-id="${esc(selectedRes.id)}" data-clear="0">Stop</button>
          <button type="button" class="danger" data-act="swarm-res-stop" data-id="${esc(selectedRes.id)}" data-clear="1">Vider file</button>
        </span>
      </div>
    </div>`;
    logsDrawer = renderResLogsDrawer(selectedRes.id);
    memDrawer = renderResMemoryDrawer(selectedRes.id);
    bridgeDrawer = selectedRes.bridge_port ? renderResBridgeDrawer(selectedRes.id, selectedRes.bridge_port) : '';
  }

  const runningAsk = jobs.filter(j => (j.kind === 'ask' || j.kind === 'run_agent') && j.status === 'running');
  const feed = swarmFeedFor(swarmConsoleTarget);
  const feedHtml = feed.length
    ? histMoreBtn + feed.map((m, idx) => `<div class="sw-msg ${m.role === 'user' ? 'is-user' : ''} ${m.err ? 'is-err' : ''}">
        <div class="sw-msg-head"><b>${esc(m.title)}</b><div class="sw-toolbar"><span>${esc(m.meta || '')}</span><button type="button" class="sw-msg-copy" data-act="swarm-copy-msg" data-idx="${idx}" data-target="${esc(swarmConsoleTarget)}" title="Copier">${ic('copy')}</button></div></div>
        <pre>${escPre(m.text)}</pre>
      </div>`).join('')
    : '<div class="sw-empty">Envoyez un prompt &agrave; un agent r&eacute;sident (<code>ask</code>), un agent persistant ou un arch&eacute;type &eacute;ph&eacute;m&egrave;re (<code>run_agent</code>).</div>';

  const cfgAgObj = swarmCfgAgent
    ? (agents.find(a => (a.name || '').toLowerCase() === swarmCfgAgent.toLowerCase() && (!swarmCfgRunner || a.runner === swarmCfgRunner))
        || agents.find(a => (a.name || '').toLowerCase() === swarmCfgAgent.toLowerCase()))
    : null;
  const activeRunner = (swarmCfgData && swarmCfgData.runner) || swarmCfgRunner || (cfgAgObj && cfgAgObj.runner) || 'claude';
  const filesMap = (swarmCfgData && swarmCfgData.files) || {};
  const cfgFiles = swarmAvailableCfgFiles(filesMap, activeRunner);
  if (!cfgFiles.includes(swarmCfgFile)) swarmCfgFile = cfgFiles[0] || 'prompt.md';
  const isGlobalRo = Boolean(swarmCfgData && swarmCfgData.read_only);
  const isReadOnlyFile = !swarmIsCfgFileWritable(swarmCfgFile, activeRunner, isGlobalRo);
  const curContent = filesMap[swarmCfgFile] != null
    ? (typeof filesMap[swarmCfgFile] === 'string' ? filesMap[swarmCfgFile] : JSON.stringify(filesMap[swarmCfgFile], null, 2))
    : '';

  const isInstMode = swarmConsoleTarget.startsWith('inst:');
  const isArchMode = swarmConsoleTarget.startsWith('arch:');
  const archOpts = SWARM_CLASSES.map(([id, lbl]) => `<option value="${esc(id)}">${esc(lbl.split(' ')[0])}</option>`).join('');

  return `<div class="sw-split">
    <div class="sw-console-box">
      <div class="sw-sec-head">
        <h2>Console interactive</h2>
        <select id="swConsoleTarget" aria-label="Cible console" data-act="swarm-console-target">
          ${targetOpts.length ? targetOpts.join('') : '<option value="">Aucun agent disponible</option>'}
        </select>
      </div>
      ${statusBar}
      ${logsDrawer}
      ${memDrawer}
      ${bridgeDrawer}
      ${runningAsk.length ? `<div class="sw-status-bar"><div class="sw-status-meta"><span class="spin">${ic('refresh')}</span><span>${esc(String(runningAsk.length))} requ&ecirc;te${plS(runningAsk.length)} en cours&hellip;</span></div></div>` : ''}
      <div class="sw-feed" id="swConsoleFeed">${feedHtml}</div>
      <div class="sw-field">
        <label for="swAskPrompt">Prompt <span class="d-meta-pill">Ctrl+Entr&eacute;e</span></label>
        <textarea id="swAskPrompt" placeholder="Votre message pour l'agent&hellip;" ${targetOpts.length ? '' : 'disabled'}></textarea>
      </div>
      <div class="sw-toolbar">
        ${isArchMode ? `${swarmRunnerDatalist()}${swarmRunnerInput('id="swAskRunner" aria-label="Runner arch&eacute;type"', 'claude')}<select id="swAskArch" aria-label="Arch&eacute;type">${archOpts}</select>` : `<input id="swAskFrom" aria-label="Exp&eacute;diteur" placeholder="from (ex. mcp-control)" value="mcp-control" ${targetOpts.length ? '' : 'disabled'}>`}
        <input id="swAskModel" aria-label="Mod&egrave;le" placeholder="mod&egrave;le (opt.)" ${targetOpts.length ? '' : 'disabled'}>
        ${(isInstMode || isArchMode) ? `<input id="swAskPath" aria-label="Dossier de travail" placeholder="Dossier de travail (optionnel)" ${targetOpts.length ? '' : 'disabled'}><label class="sw-check"><input type="checkbox" id="swAskVerify"> Faire relire le r&eacute;sultat</label>` : ''}
        <button type="button" class="primary" data-act="swarm-send-ask" data-target="${esc(swarmConsoleTarget)}" ${targetOpts.length ? '' : 'disabled'}>${ic('play')} Envoyer</button>
        <button type="button" data-act="swarm-clear-feed" data-target="${esc(swarmConsoleTarget)}">Effacer vue</button>
      </div>
    </div>

    <div class="sw-console-box">
      <div class="sw-sec-head">
        <h2>Configuration${swarmCfgAgent ? ' : ' + esc(swarmCfgAgent) + ' ' + swarmRunnerBadge(activeRunner) : ''}${isGlobalRo ? ' <span class="d-meta-pill">lecture seule</span>' : ''}</h2>
        <div class="sw-toolbar">
          ${swarmCfgAgent && swarmSelectedInst ? `<button type="button" data-act="swarm-inspect-agent" data-inst="${esc(swarmSelectedInst)}" data-name="${esc(swarmCfgAgent)}" data-runner="${esc(activeRunner)}">Vue compl&egrave;te</button>` : ''}
          <select id="swCfgAgentSel" aria-label="Agent &agrave; configurer" data-act="swarm-cfg-pick">
            <option value="">Choisir un agent&hellip;</option>
            ${agents.map(a => `<option value="${esc(a._instanceId)}|${esc(a.name)}|${esc(a.runner || '')}"${swarmCfgAgent === a.name && (!swarmCfgRunner || swarmCfgRunner === a.runner) ? ' selected' : ''}>${esc(a.name)} (${esc(a.runner || '?')})</option>`).join('')}
          </select>
        </div>
      </div>
      ${renderSwarmFilePicker(cfgFiles)}
      <div class="sw-field">
        <label for="swCfgEditor"><span>${esc(swarmCfgFile)}${activeRunner === 'hermes' && swarmCfgFile === 'prompt.md' ? ' (SOUL.md)' : (activeRunner === 'hermes' && swarmCfgFile === 'settings.json' ? ' (config.yaml)' : '')}</span><span class="sw-toolbar">${swarmCfgDirty ? '<span class="tag sw-busy" id="swCfgDirtyBadge">non enregistr&eacute;</span>' : ''}${(!swarmCfgAgent || isReadOnlyFile) ? '' : '<span class="d-meta-pill">Ctrl+S</span>'}</span></label>
        <textarea id="swCfgEditor" placeholder="S&eacute;lectionnez un agent ci-dessus pour lire et modifier sa configuration&hellip;" ${(!swarmCfgAgent || isReadOnlyFile) ? 'disabled' : ''}>${esc(curContent)}</textarea>
      </div>
      <div class="sw-toolbar">
        <button type="button" class="primary" data-act="swarm-cfg-save" ${(!swarmCfgAgent || isReadOnlyFile) ? 'disabled' : ''}>${ic('check')} Enregistrer ${esc(swarmCfgFile)}</button>
      </div>
      ${swarmCfgAgent ? `<details class="fold sw-fold" data-fold="sw-console-adv"${swarmFoldOpen('sw-console-adv', false) ? ' open' : ''}>
        <summary>R&eacute;glages rapides &amp; serveurs MCP <span class="sw-lbl-hint">mod&egrave;le, budget, outils MCP de ${esc(swarmCfgAgent)}</span></summary>
        ${renderSwarmQuickCfg(filesMap, activeRunner, isGlobalRo, cfgAgObj && cfgAgObj.model)}
        ${renderSwarmMcpSection(filesMap, activeRunner, isGlobalRo)}
      </details>` : ''}
    </div>
  </div>`;
}

// Libellés 0.2.x seulement si le moteur a retenu cette famille d'outils (même
// détection que le résolveur Rust) ; repli sur la version annoncée sinon.
function swarmIsLegacyInstance(inst) {
  if (inst && inst.tools_family) return inst.tools_family === '0.2.x';
  const v = inst && inst.version ? String(inst.version).trim() : '';
  return /^0\.[012](\.|$)/.test(v);
}

function renderSwarmRunsTab(insts, agents, jobs) {
  const upInsts = insts.filter(i => i.state === 'UP');
  const activeInst = insts.find(i => i.id === swarmSelectedInst) || upInsts[0] || insts[0] || null;
  const legacyTools = swarmIsLegacyInstance(activeInst);
  const parToolLbl = legacyTools ? 'run_agents_parallel' : 'run_agent {tasks}';
  const ctrlToolLbl = legacyTools ? 'agent_control' : 'run_control';
  const instOpts = insts.map(i =>
    `<option value="${esc(i.id)}"${swarmSelectedInst === i.id ? ' selected' : ''}>${esc(i.label)} (${esc(i.state)})</option>`
  ).join('');

  const agentListHtml = `<datalist id="swKnownAgentsList">${agents.map(a => `<option value="${esc(a.name)}"></option>`).join('')}</datalist>`;

  const parRows = swarmParallelDraft.map((row, idx) => `<div class="sw-par-row">
    <span class="sw-par-idx">#${idx + 1}</span>
    ${swarmRunnerInput(`class="sw-par-runner" data-idx="${idx}" aria-label="Runner t&acirc;che ${idx + 1}"`, row.runner)}
    <input class="sw-par-agent" aria-label="Agent t&acirc;che ${idx + 1}" data-idx="${idx}" list="swKnownAgentsList" placeholder="agent (opt.)" value="${esc(row.agentName || '')}">
    <input class="sw-par-model" aria-label="Mod&egrave;le t&acirc;che ${idx + 1}" data-idx="${idx}" placeholder="mod&egrave;le (opt.)" value="${esc(row.model || '')}">
    <input class="sw-par-prompt" aria-label="Prompt t&acirc;che ${idx + 1}" data-idx="${idx}" placeholder="Prompt pour la t&acirc;che #${idx + 1}&hellip;" value="${esc(row.prompt || '')}">
    <button type="button" class="danger" data-act="swarm-par-del" data-idx="${idx}" aria-label="Retirer la t&acirc;che ${idx + 1}" ${swarmParallelDraft.length <= 1 ? 'disabled' : ''}>&times;</button>
  </div>`).join('');

  const allRuns = [];
  for (const inst of insts) {
    for (const r of (inst.runs || [])) {
      allRuns.push(Object.assign({}, r, {_instanceId: inst.id, _instanceLabel: inst.label}));
    }
  }

  const runsHtml = allRuns.length
    ? allRuns.map(r => {
        const rid = r.runId || r.id || '';
        const aname = r.agentName || r.name || '';
        const st = r.status || r.state || '?';
        const isBuild = r.runner === 'build' || String(rid).startsWith('build-');
        return `<div class="sw-ann-row">
          <div><span class="tag ${st==='running'?'sw-busy':'sw-idle'}">${esc(st)}</span> ${isBuild ? '<span class="tag swarm">COMPILATION</span> ' : ''}<b>${esc(aname || rid)}</b> ${rid ? `<span class="srow-pill">${esc(rid)}</span>` : ''} <span class="d-meta-pill">${esc(r._instanceLabel)}</span></div>
          <div class="sw-toolbar">
            <button type="button" data-act="swarm-run-ctrl" data-inst="${esc(r._instanceId)}" data-op="status" data-runid="${esc(rid)}" data-agent="${esc(aname)}">Statut</button>
            <button type="button" data-act="swarm-run-ctrl" data-inst="${esc(r._instanceId)}" data-op="stream" data-runid="${esc(rid)}" data-agent="${esc(aname)}">Stream</button>
            <button type="button" data-act="swarm-run-ctrl" data-inst="${esc(r._instanceId)}" data-op="wait" data-runid="${esc(rid)}" data-agent="${esc(aname)}">Attendre</button>
            <button type="button" class="danger" data-act="swarm-run-ctrl" data-inst="${esc(r._instanceId)}" data-op="kill" data-runid="${esc(rid)}" data-agent="${esc(aname)}">Kill</button>
          </div>
        </div>`;
      }).join('')
    : '<div class="sw-empty">Aucune ex&eacute;cution en cours.</div>';

  const jobsHtml = jobs.length
    ? jobs.slice(0, 15).map(j => {
        const resTxt = j.error
          ? j.error
          : (j.result ? (typeof j.result === 'string' ? j.result : JSON.stringify(j.result, null, 2)) : '');
        return `<div class="sw-ann-row">
          <details class="sw-job-det">
            <summary>
              <div><span class="tag ${j.status==='running'?'sw-busy':(j.status==='done'?'sw-idle':'sw-off')}">${esc(j.status)}</span> <b>${esc(j.kind)}</b> ${j.agent ? `<span class="d-meta-pill">${esc(j.agent)}</span>` : ''} <span class="srow-pill">${esc(j.id)}</span> ${esc(j.prompt_preview || '')}</div>
              <span class="d-meta-pill">${j.elapsed_ms != null ? esc(String(j.elapsed_ms)) + ' ms' : 'en cours'}</span>
            </summary>
            ${resTxt ? `<pre>${escPre(resTxt)}</pre>` : ''}
          </details>
        </div>`;
      }).join('')
    : '<div class="sw-empty">Aucune t&acirc;che lanc&eacute;e pendant cette session.</div>';

  return `${agentListHtml}${swarmRunnerDatalist()}<div class="sw-form">
      <div class="sw-sec-head">
        <h2 title="Outil MCP : run_agent {background: true}">T&acirc;che en arri&egrave;re-plan</h2>
        ${insts.length > 1 ? `<select id="swBgInst" aria-label="Instance run">${instOpts}</select>` : ''}
      </div>
      <div class="sw-bg-row">
        ${swarmRunnerInput('id="swBgRunner" aria-label="Runner arri&egrave;re-plan"', 'claude')}
        <input id="swBgAgent" aria-label="Agent arri&egrave;re-plan" list="swKnownAgentsList" placeholder="agent (opt.)">
        <select id="swBgArch" aria-label="Arch&eacute;type arri&egrave;re-plan">
          <option value="">sans arch&eacute;type</option>
          ${SWARM_CLASSES.map(([id, lbl]) => `<option value="${esc(id)}">${esc(lbl.split(' ')[0])}</option>`).join('')}
        </select>
        <input id="swBgPrompt" aria-label="Instruction arri&egrave;re-plan" placeholder="Instruction &agrave; ex&eacute;cuter en arri&egrave;re-plan (Entr&eacute;e pour lancer)&hellip;">
        <button type="button" class="primary" data-act="swarm-bg-run" ${upInsts.length ? '' : 'disabled'}>${ic('play')} Lancer</button>
      </div>
      <div class="sw-toolbar sw-bg-opts">
        <input id="swBgModel" placeholder="mod&egrave;le (opt.)" aria-label="Mod&egrave;le arri&egrave;re-plan">
        <input id="swBgPath" placeholder="Dossier de travail (optionnel)" aria-label="R&eacute;pertoire de travail">
        <label class="sw-check"><input type="checkbox" id="swBgVerify"> Faire relire le r&eacute;sultat</label>
      </div>
    </div>

    <div class="sw-form">
      <div class="sw-sec-head">
        <h2 title="Outil MCP : ${esc(parToolLbl)}">T&acirc;ches en parall&egrave;le <span class="sw-lbl-hint">jusqu'&agrave; 10</span></h2>
        ${insts.length > 1 ? `<select id="swParInst" aria-label="Instance cible">${instOpts}</select>` : ''}
      </div>
      ${parRows}
      <div class="sw-toolbar">
        <button type="button" data-act="swarm-par-add">+ Ajouter une t&acirc;che</button>
        <label class="sw-check"><input type="checkbox" id="swParWait" checked> Attendre tous les r&eacute;sultats</label>
        <button type="button" class="primary" data-act="swarm-par-run" ${upInsts.length ? '' : 'disabled'}>${ic('zap')} Lancer en parall&egrave;le</button>
      </div>
    </div>

    <div class="sw-sec-head"><h2 title="Outil MCP : ${esc(ctrlToolLbl)}">Ex&eacute;cutions en cours <span class="sw-tab-badge">${esc(String(allRuns.length))}</span></h2></div>
    ${runsHtml}
    ${swarmStreamOut ? `<div class="sw-form">
      <div class="sw-sec-head">
        <h2>Stream : ${esc(swarmStreamOut.agentName || swarmStreamOut.runId)}${swarmStreamOut.status ? ` <span class="d-meta-pill">${esc(swarmStreamOut.status)}</span>` : ''}</h2>
        <div class="sw-toolbar">
          ${(!swarmStreamOut.isComplete && swarmStreamOut.instId) ? `<button type="button" class="primary" data-act="swarm-stream-more">Suite stream</button>` : ''}
          <button type="button" data-act="swarm-stream-close">Fermer</button>
        </div>
      </div>
      <pre class="sw-stream-pre">${escPre(swarmStreamOut.text)}</pre>
    </div>` : ''}

    <div class="sw-sec-head"><h2>Historique de la session <span class="sw-tab-badge">${esc(String(jobs.length))}</span></h2></div>
    ${jobsHtml}`;
}

/* ===== Vues intégrées dans la fiche Détail d'un agent résident Swarm ===== */

/* ===== Binaire compilé d'un agent : version, date de compilation, rebuild ===== */
const swarmRebuilding = {};

/* Extrait l'hôte d'une URL ou adresse (« http://192.168.40.9:23090/mcp » -> « 192.168.40.9 »). */
function swarmHostOf(raw) {
  const s = String(raw || '').trim();
  if (!s) return '';
  try {
    const u = new URL(s.includes('://') ? s : 'http://' + s);
    return (u.hostname || '').toLowerCase();
  } catch {
    return '';
  }
}

/* Entrée list_agents (et son instance) d'un agent, l'instance donnée ou le même hôte en priorité. */
function swarmAgentEntry(agentName, instId, resUrl) {
  const insts = (swarmData && swarmData.instances) || [];
  const low = String(agentName || '').toLowerCase();
  if (!low) return {inst: null, agent: null};
  const resHost = swarmHostOf(resUrl);
  const score = (i) => {
    if (instId && i.id === instId) return 0;
    if (resHost) {
      const ih = swarmHostOf(i.url || i.host);
      if (ih && ih === resHost) return 1;
    }
    return 2;
  };
  const ordered = [...insts].sort((a, b) => score(a) - score(b));
  for (const inst of ordered) {
    const agent = (inst.agents || []).find(a => String(a.name || '').toLowerCase() === low);
    if (agent) return {inst, agent};
  }
  return {inst: insts.find(i => i.id === instId) || null, agent: null};
}

/* « swarm-agent-x 0.6.3 » -> « 0.6.3 » (sinon la ligne telle quelle). */
function swarmVersionOf(line) {
  const s = String(line || '').trim();
  const m = s.match(/\d+\.\d+\.\d+[0-9A-Za-z.+-]*/);
  return m ? m[0] : s;
}

function swarmFmtBuildDate(secs) {
  const d = new Date(Number(secs) * 1000);
  if (isNaN(d.getTime())) return '';
  return d.toLocaleString('fr-FR', {day: '2-digit', month: '2-digit', year: 'numeric', hour: '2-digit', minute: '2-digit'});
}

/* Pastilles version + date de compilation, tag REBUILD REQUIS / REDÉMARRAGE REQUIS et bouton Rebuild.
   `st` : document status du résident (rebuildNeeded : null = jamais compilé). */
function swarmBuildBadges(agentName, instId, st, fallbackVersion, resUrl) {
  st = st || {};
  const {inst, agent} = swarmAgentEntry(agentName, instId, resUrl);
  const compiled = Boolean(agent && agent.executable) || typeof st.rebuildNeeded === 'boolean';
  if (!compiled) return '';
  const diskRawVer = (agent && agent.binary_version) || '';
  const rawVer = diskRawVer || fallbackVersion || '';
  const ver = rawVer ? swarmVersionOf(rawVer) : '';
  const runningVer = fallbackVersion ? swarmVersionOf(fallbackVersion) : '';
  const instVer = inst && inst.version ? swarmVersionOf(inst.version) : '';
  const builtAt = agent && agent.binary_built_at;
  const when = builtAt ? swarmFmtBuildDate(builtAt) : '';
  const diskStale = Boolean(ver && instVer && ver !== instVer);
  const diskUpToDate = Boolean(diskRawVer && instVer && swarmVersionOf(diskRawVer) === instVer);
  const restartNeeded = diskUpToDate && Boolean(runningVer && runningVer !== instVer);
  const needsRebuild = !restartNeeded && (st.rebuildNeeded === true || (agent && agent.rebuildNeeded === true) || diskStale);
  let html = '';
  if (ver) {
    const tip = `Version du binaire compilé : ${rawVer}${instVer ? ` — instance Swarm-control v${instVer}` : ''}`;
    html += `<span class="d-meta-pill sw-build-pill${diskStale ? ' is-stale' : ''}" title="${esc(tip)}">v${esc(ver)}</span>`;
  }
  if (when) {
    const tip = `Binaire compilé le ${when}${agent && agent.executable ? ` — ${agent.executable}` : ''}`;
    html += `<span class="d-meta-pill sw-build-pill" title="${esc(tip)}">compilé le ${esc(when)}</span>`;
  }
  if (restartNeeded) {
    const why = `Le binaire sur disque est déjà en v${instVer}, mais le résident tourne encore en v${runningVer} — redémarrez le résident`;
    html += `<span class="tag sw-busy" title="${esc(why)}">REDÉMARRAGE REQUIS</span>`;
    if (inst) {
      const key = inst.id + ':' + String(agentName || '').toLowerCase();
      if (swarmRebuilding[key]) delete swarmRebuilding[key];
    }
  } else if (needsRebuild) {
    const why = ver && instVer && ver !== instVer
      ? `Le binaire compilé de cet agent est en v${ver}, alors que l'instance Swarm-control est en v${instVer}`
      : `Le binaire compilé de cet agent n'est pas à la version de l'instance Swarm-control${instVer ? ` (v${instVer})` : ''}`;
    html += `<span class="tag sw-busy" title="${esc(why)}">REBUILD REQUIS</span>`;
    const key = (inst ? inst.id : '') + ':' + String(agentName || '').toLowerCase();
    const rec = swarmRebuilding[key];
    if (rec && builtAt && rec.prevBuiltAt && Number(builtAt) > Number(rec.prevBuiltAt)) {
      delete swarmRebuilding[key];
    }
    const pending = swarmRebuilding[key] && (Date.now() - swarmRebuilding[key].startedAt) < 10 * 60 * 1000;
    if (inst && inst.state === 'UP') {
      html += pending
        ? `<button type="button" class="sw-rebuild-btn" disabled title="Compilation en cours sur la machine de l'instance (journal : ${esc(swarmRebuilding[key].logPath || ('logs/build-' + agentName + '.log'))})">${ic('refresh')} Rebuild en cours&hellip;</button>`
        : `<button type="button" class="sw-rebuild-btn primary" data-act="swarm-rebuild" data-inst="${esc(inst.id)}" data-name="${esc(agentName)}" title="Recompiler le binaire de l'agent à la version de ${esc(inst.label || 'swarm-control')} (swarm-control build ${esc(agentName)})">${ic('refresh')} Rebuild</button>`;
    }
  } else if (inst) {
    const key = inst.id + ':' + String(agentName || '').toLowerCase();
    if (swarmRebuilding[key]) delete swarmRebuilding[key];
  }
  return html;
}

async function swarmRebuildAgent(instId, name) {
  if (!instId || !name) return;
  const ok = await askConfirm({
    title: 'Rebuild de ' + name,
    msg: 'Recompiler le binaire de l’agent « ' + name + ' » à la version de l’instance Swarm-control ?',
    detail: 'La compilation (swarm-control build ' + name + ' → cargo build --release) tourne en arrière-plan sur la machine de l’instance et peut prendre plusieurs minutes. Redémarrez ensuite le résident pour charger le nouveau binaire.',
    okLabel: 'Rebuild',
  });
  if (!ok) return;
  const {agent} = swarmAgentEntry(name, instId);
  const key = instId + ':' + String(name).toLowerCase();
  swarmRebuilding[key] = {
    startedAt: Date.now(),
    prevBuiltAt: (agent && agent.binary_built_at) || 0,
    logPath: 'logs/build-' + name + '.log',
  };
  swarmRerenderActive();
  const j = await postAction({action: 'swarm_rebuild_agent', instance_id: instId, name});
  if (j && j.ok) {
    const logPath = j.log_path || ('logs/build-' + name + '.log');
    if (swarmRebuilding[key]) swarmRebuilding[key].logPath = logPath;
    toast(`Rebuild de ${name} lancé${j.host ? ' sur ' + j.host : ''} — journal : ${logPath}`, 'ok', 6000);
  } else {
    delete swarmRebuilding[key];
    swarmRerenderActive();
  }
}

function swarmFindInstanceForAgent(agentName) {
  const insts = (swarmData && swarmData.instances) || [];
  if (agentName) {
    const low = String(agentName).toLowerCase();
    const match = insts.find(i => i.state === 'UP' && (i.agents || []).some(a => (a.name || '').toLowerCase() === low));
    if (match) return match.id;
  }
  const up = insts.find(i => i.state === 'UP');
  return up ? up.id : '';
}

async function swarmOnDetailTab(tab, s) {
  if (!s || s.swarm_kind !== 'resident') return;
  if (tab !== 'swarm-chat' && tab !== 'swarm-cfg') return;
  if (!swarmData) await swarmRefresh(false);
  if (tab === 'swarm-chat') {
    swarmConsoleTarget = 'res:' + s.id;
    if (s.state === 'UP') {
      const [, j] = await Promise.all([
        swarmEnsureResidentHistory(s.id),
        postAction({action: 'swarm_resident_status', server_id: s.id}, {quiet: true}),
      ]);
      if (j && j.ok && j.data) swarmResidentLive[s.id] = j.data;
    }
    swarmEnsurePoll();
    swarmRerenderActive();
  } else if (tab === 'swarm-cfg') {
    const instId = s.swarm_agent ? swarmFindInstanceForAgent(s.swarm_agent) : '';
    if (s.swarm_agent && swarmCfgAgent.toLowerCase() !== s.swarm_agent.toLowerCase()) {
      swarmCfgData = null;
      swarmPromptDirty = false;
      swarmSkillDirty = false;
    }
    if (instId && s.swarm_agent) {
      if (s.state === 'UP') {
        const [, jSt] = await Promise.all([
          swarmLoadConfig(instId, s.swarm_agent, '', true),
          postAction({action: 'swarm_resident_status', server_id: s.id}, {quiet: true}),
        ]);
        if (jSt && jSt.ok && jSt.data) swarmResidentLive[s.id] = jSt.data;
      } else {
        await swarmLoadConfig(instId, s.swarm_agent, '', true);
      }
    } else if (s.state === 'UP') {
      // Repli autonome via l'outil MCP `config` du résident lui-même
      const [j, jSt] = await Promise.all([
        postAction({action: 'swarm_resident_config', server_id: s.id}, {quiet: true}),
        postAction({action: 'swarm_resident_status', server_id: s.id}, {quiet: true}),
      ]);
      if (j && j.ok && j.data) {
        swarmCfgAgent = j.data.name || s.swarm_agent || s.label;
        swarmCfgRunner = j.data.runner || '';
        swarmCfgData = j.data;
        swarmPromptDirty = false;
        swarmSkillDirty = false;
      }
      if (jSt && jSt.ok && jSt.data) swarmResidentLive[s.id] = jSt.data;
    }
    swarmRerenderActive();
  }
}

function renderSwarmDetailChat(s) {
  const ress = (swarmData && swarmData.residents) || [];
  const jobs = (swarmData && swarmData.jobs) || [];
  const resEntry = ress.find(r => r.id === s.id);
  const st = swarmResidentLive[s.id] || (resEntry && resEntry.status) || {};
  const target = 'res:' + s.id;
  swarmConsoleTarget = target;

  const hInfo = swarmHistLoaded[s.id];
  const histMoreBtn = (hInfo && hInfo.hasMore)
    ? `<div class="sw-empty-acts"><button type="button" data-act="swarm-res-hist-more" data-id="${esc(s.id)}">Charger les tours plus anciens</button></div>`
    : '';
  const feed = swarmFeedFor(target);
  const runningJobs = jobs.filter(j => j.status === 'running' && j.server_id === s.id);
  const feedHtml = feed.length
    ? histMoreBtn + feed.map((m, idx) => `<div class="sw-msg ${m.role === 'user' ? 'is-user' : ''} ${m.err ? 'is-err' : ''}">
        <div class="sw-msg-head"><b>${esc(m.title)}</b><div class="sw-toolbar"><span>${esc(m.meta || '')}</span><button type="button" class="sw-msg-copy" data-act="swarm-copy-msg" data-idx="${idx}" data-target="${esc(target)}" title="Copier">${ic('copy')}</button></div></div>
        <pre>${escPre(m.text)}</pre>
      </div>`).join('')
    : `<div class="sw-empty">Aucune conversation enregistr&eacute;e pour <b>${esc(s.swarm_agent || s.label)}</b>.<br>Envoyez un message ci-dessous pour dialoguer directement avec l'agent.</div>`;

  const stName = st.state || (s.state === 'UP' ? 'idle' : 'offline');
  const logsOn = Boolean(swarmResLogsOpen[s.id] && swarmResLogsOpen[s.id].open);
  const memOn = Boolean(swarmResMemOpen[s.id] && swarmResMemOpen[s.id].open);
  const brOn = Boolean(swarmResBridgeOpen[s.id] && swarmResBridgeOpen[s.id].open);
  const barHtml = `<div class="sw-status-bar">
    <div class="sw-status-meta">
      <span class="tag ${stName === 'busy' ? 'sw-busy' : (s.state === 'UP' ? 'sw-idle' : 'sw-off')}">${esc(stName.toUpperCase())}</span>
      ${st.runner ? swarmRunnerBadge(st.runner) : ''}
      ${swarmBuildBadges(s.swarm_agent || (resEntry && resEntry.agent) || s.label, '', st, resEntry && resEntry.version, s.url || (resEntry && resEntry.url))}
      <span>file : <b>${esc(String(st.queueLength || 0))}</b></span>
      <span>tours : <b>${esc(String(st.turnsDone || 0))}</b></span>
      ${st.session ? `<span class="d-meta-pill" title="Session ${esc(String(st.session))}">session ${esc(String(st.session).slice(0, 12))}</span>` : '<span class="d-meta-pill">sans session</span>'}
      ${st.current && st.current.from ? `<span>en cours (${esc(st.current.from)}) ${esc(String(st.current.elapsedMs || 0))} ms</span>` : ''}
    </div>
    <div class="sw-status-acts">
      <button type="button" data-act="swarm-res-status" data-id="${esc(s.id)}">Statut</button>
      ${s.state === 'UP' ? `<button type="button" class="${logsOn ? 'sel' : ''}" aria-pressed="${logsOn ? 'true' : 'false'}" data-act="swarm-res-logs" data-id="${esc(s.id)}">Logs</button>${swarmResHasCap(s.id, 'has_memory', 'memory_search') ? `<button type="button" class="${memOn ? 'sel' : ''}" aria-pressed="${memOn ? 'true' : 'false'}" data-act="swarm-res-mem-toggle" data-id="${esc(s.id)}">M&eacute;moire</button>` : ''}${s.swarm_bridge_port ? `<button type="button" class="${brOn ? 'sel' : ''}" aria-pressed="${brOn ? 'true' : 'false'}" data-act="swarm-bridge-toggle" data-id="${esc(s.id)}" data-port="${esc(String(s.swarm_bridge_port))}">Bridge :${esc(String(s.swarm_bridge_port))}</button>` : ''}${swarmResHasCap(s.id, 'has_reload', 'reload') ? `<button type="button" data-act="swarm-res-reload" data-id="${esc(s.id)}" title="Relire &agrave; chaud .env et EXTERNAL_ENV_PATH">Reload .env</button>` : ''}<button type="button" data-act="swarm-res-sess-reset" data-id="${esc(s.id)}">Nouvelle session</button><button type="button" data-act="swarm-res-sess-set" data-id="${esc(s.id)}">Session&hellip;</button><span class="sw-status-danger"><button type="button" class="danger" data-act="swarm-res-stop" data-id="${esc(s.id)}" data-clear="0">Stop</button><button type="button" class="danger" data-act="swarm-res-stop" data-id="${esc(s.id)}" data-clear="1">Vider file</button></span>` : (s.swarm_bridge_port ? `<button type="button" class="${brOn ? 'sel' : ''}" aria-pressed="${brOn ? 'true' : 'false'}" data-act="swarm-bridge-toggle" data-id="${esc(s.id)}" data-port="${esc(String(s.swarm_bridge_port))}">Bridge :${esc(String(s.swarm_bridge_port))}</button>` : '')}
    </div>
  </div>`;

  const chatCls = st.class || s.swarm_class || (resEntry && resEntry.swarm_class) || '';
  return `<div class="sw-detail-pane">
    <div class="sw-console-box">
      <div class="sw-sec-head">
        <h2>${swarmIconSvg('ic-hornet', s.swarm_agent || s.label, 'resident', chatCls)} Conversation &mdash; ${esc(s.swarm_agent || s.label)}</h2>
        <div class="sw-toolbar">
          ${renderClassSelect(s.swarm_agent || '', s.id, chatCls)}
          <button type="button" data-act="swarm-open-console" data-target="${esc(target)}">Ouvrir dans Essaim Swarm</button>
        </div>
      </div>
      ${barHtml}
      ${renderResLogsDrawer(s.id)}
      ${renderResMemoryDrawer(s.id)}
      ${s.swarm_bridge_port ? renderResBridgeDrawer(s.id, s.swarm_bridge_port) : ''}
      ${runningJobs.length ? `<div class="sw-status-bar"><div class="sw-status-meta"><span class="spin">${ic('refresh')}</span><span>R&eacute;ponse de l'agent en cours&hellip;</span></div></div>` : ''}
      <div class="sw-feed" id="swConsoleFeed">${feedHtml}</div>
      <div class="sw-field">
        <label for="swAskPrompt">Message pour ${esc(s.swarm_agent || s.label)} <span class="d-meta-pill">Ctrl+Entr&eacute;e</span></label>
        <textarea id="swAskPrompt" placeholder="Tapez votre message&hellip;"></textarea>
      </div>
      <div class="sw-toolbar">
        <input id="swAskFrom" aria-label="Exp&eacute;diteur" placeholder="from (ex. mcp-control)" value="mcp-control">
        <input id="swAskModel" aria-label="Mod&egrave;le" placeholder="mod&egrave;le (optionnel)">
        <button type="button" class="primary" data-act="swarm-send-ask" data-target="${esc(target)}" ${s.state === 'UP' ? '' : 'disabled'}>Envoyer</button>
        <button type="button" data-act="swarm-clear-feed" data-target="${esc(target)}">Effacer vue</button>
      </div>
    </div>
  </div>`;
}

function renderSwarmDetailCfg(s) {
  const agName = s.swarm_agent || swarmCfgAgent || s.label;
  const instId = s.swarm_agent ? swarmFindInstanceForAgent(s.swarm_agent) : swarmSelectedInst;
  return `<div class="sw-detail-pane">
    ${renderSwarmAgentWorkspace({
      inAgentsTab: false,
      resServer: s,
      instId,
      agentName: agName,
      runner: swarmCfgRunner || undefined,
    })}
  </div>`;
}

/* ===== Handlers d'actions Swarm (appelés via la table ACT de app.js) ===== */

