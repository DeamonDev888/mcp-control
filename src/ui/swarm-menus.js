function renderSwarmQuickGuide(insts, ress, agents) {
  const harnessOk = ['hermes', 'claude', 'antigravity', 'autoclaw', 'opencode', 'grokbot'].some(k => swarmHarnessMetaFor(k).installed !== false);
  const step1Done = harnessOk;
  const step2Done = agents.length > 0;
  const step3Done = ress.some(r => r.state === 'UP');
  return `<div class="sw-guide">
    <div class="sw-guide-head">
      <div class="sw-guide-title">${ic('star')} <b>D&eacute;marrer avec Swarm Control en 3 &eacute;tapes</b></div>
      <button type="button" data-act="swarm-guide-toggle" title="Masquer ce guide">Masquer</button>
    </div>
    <div class="sw-guide-grid">
      <div class="sw-guide-step ${step1Done ? 'is-done' : ''}">
        <div class="sw-guide-num">${step1Done ? ic('check') : '1'}</div>
        <div class="sw-guide-body">
          <b>1. V&eacute;rifier un moteur IA (Harnais)</b>
          <p>Hermes, Claude Code, Antigravity ou Zcode : v&eacute;rifiez la version et vos comptes connect&eacute;s.</p>
          <button type="button" data-act="swarm-tab" data-tab="harnesses">Ouvrir Harnais &amp; Comptes</button>
        </div>
      </div>
      <div class="sw-guide-step ${step2Done ? 'is-done' : ''}">
        <div class="sw-guide-num">${step2Done ? ic('check') : '2'}</div>
        <div class="sw-guide-body">
          <b>2. Cr&eacute;er votre premier agent</b>
          <p>Choisissez un mod&egrave;le pr&ecirc;t &agrave; l'emploi (Codeur, Explorateur, Discord&hellip;) et personnalisez son r&ocirc;le.</p>
          <button type="button" class="primary" data-act="swarm-quick-create">+ Cr&eacute;er un agent</button>
        </div>
      </div>
      <div class="sw-guide-step ${step3Done ? 'is-done' : ''}">
        <div class="sw-guide-num">${step3Done ? ic('check') : '3'}</div>
        <div class="sw-guide-body">
          <b>3. D&eacute;marrer, discuter ou lancer en parall&egrave;le</b>
          <p>D&eacute;marrez un agent en r&eacute;sident (actif en continu avec m&eacute;moire) ou lancez plusieurs t&acirc;ches &agrave; la fois.</p>
          <div class="sw-toolbar">
            <button type="button" data-act="swarm-tab" data-tab="console">Console</button>
            <button type="button" data-act="swarm-tab" data-tab="runs">Parall&egrave;le</button>
          </div>
        </div>
      </div>
    </div>
  </div>`;
}

function swarmToggleGuide() {
  const insts = (swarmData && swarmData.instances) || [];
  const agents = swarmAllAgents();
  const currentlyOpen = swarmGuideOpen === null
    ? (insts.length === 0 || agents.length === 0)
    : Boolean(swarmGuideOpen);
  swarmGuideOpen = !currentlyOpen;
  renderSwarmView(false);
}

function swarmKpiJump(target) {
  if (target === 'agents') {
    swarmFilterState = 'all';
    swarmSetTab('agents');
  } else if (target === 'residents') {
    const ress = (swarmData && swarmData.residents) || [];
    if (ress.length > 0) {
      swarmSetTab('hive');
    } else {
      swarmFilterState = 'all';
      swarmSetTab('agents');
    }
  } else if (target === 'runs') {
    swarmSetTab('runs');
  } else {
    swarmSetTab('hive');
  }
}

function swarmOpenInstTab(instId, tab) {
  if (instId) {
    swarmSelectedInst = instId;
    swarmFilterAllInsts = false;
    swarmNewInst = instId;
  }
  swarmInspectedAgent = null;
  swarmSetTab(tab || 'agents');
}

function swarmHiveCtx(ev) {
  if (ev) {
    ev.preventDefault();
    ev.stopPropagation();
  }
  const st = (state && state.swarm_stats) || {instances: 0, residents: 0, up: 0};
  const nCtrl = st.instances || 0;
  const nRes = st.residents || 0;
  const srvs = (state && Array.isArray(state.servers)) ? state.servers : [];
  const ctrls = srvs.filter(s => s.swarm_kind === 'instance');
  const openTab = (tab) => {
    if (activeView !== 'swarm') {
      openSwarmView(tab);
    } else {
      swarmSetTab(tab);
    }
  };
  const items = [];
  const add = (lbl, fn, dis) => items.push({lbl, fn, dis: !!dis});

  items.push({
    lbl: ic('activity') + ' Essaim Swarm \u00b7 ' + nCtrl + ' contr\u00f4leur' + (nCtrl > 1 ? 's' : '') + ' \u00b7 ' + nRes + ' r\u00e9sid.',
    fn: () => {},
    dis: true,
    hdr: true,
  });
  add('\u2014', null, false);
  add(ic('activity') + ' Vue d\u2019ensemble (Topologie & A2A)', () => openTab('hive'));
  add(ic('monitor') + ' Agents (configur\u00e9s & cr\u00e9ation)', () => openTab('agents'));
  add(ic('play') + ' + Cr\u00e9er un nouvel agent', () => {
    if (activeView !== 'swarm') openSwarmView('agents');
    swarmQuickCreate('');
  }, nCtrl === 0);
  add(ic('lock') + ' Harnais & Comptes (Local / SSH)', () => openTab('harnesses'));
  add(ic('terminal') + ' Console & Config', () => openTab('console'));
  add(ic('zap') + ' Runs & Parall\u00e8le', () => openTab('runs'));

  if (ctrls.length) {
    add('\u2014', null, false);
    items.push({
      lbl: ic('gear') + ' Contr\u00f4leurs Swarm-control (' + ctrls.length + ')',
      fn: () => {},
      dis: true,
      hdr: true,
    });
    for (const c of ctrls.slice(0, 8)) {
      const hostTag = (c.transport_info && c.transport_info.host && !isLoopbackHost(c.transport_info.host))
        ? ' \u00b7 ' + c.transport_info.host
        : ' \u00b7 local';
      const up = c.state === 'UP';
      add(
        ic('gear') + ' ' + esc(c.label) + ' (' + (up ? 'UP' : esc(c.state)) + esc(hostTag) + ')',
        () => select(c.id)
      );
    }
  }
  add('\u2014', null, false);
  add(ic('refresh') + ' Actualiser l\u2019essaim', () => swarmRefresh(false));
  add(ic('search') + ' Scanner les ports locaux (23080\u201323099)', () => act('scan'));
  add(ic('star') + ' Afficher / Masquer le Guide 3 \u00e9tapes', () => {
    if (activeView !== 'swarm') openSwarmView('hive');
    swarmToggleGuide();
  });
  showMenu(ev, items);
}

function swarmMcpConfigJson(srv, fallbackName, fallbackUrl) {
  if (srv && typeof mcpJson === 'function') {
    return mcpJson(srv);
  }
  const url = String(fallbackUrl || '').trim();
  if (!url) return '';
  const key = String(fallbackName || 'agent')
    .toLowerCase()
    .replace(/[^a-z0-9_-]+/g, '-')
    .replace(/^-+|-+$/g, '') || 'agent';
  return JSON.stringify({mcpServers: {[key]: {type: 'http', url}}}, null, 2);
}

function swarmInstCtx(ev, instId) {
  if (ev) {
    ev.preventDefault();
    ev.stopPropagation();
  }
  const insts = (swarmData && swarmData.instances) || [];
  const inst = insts.find(i => i.id === instId);
  if (!inst) return;
  const srv = (state && state.servers ? state.servers : []).find(x => x.id === instId) || null;
  const up = inst.state === 'UP';
  const agCount = (inst.agents || []).length;
  const runCount = (inst.runs || []).length;
  const items = [];
  const add = (lbl, fn, dis) => items.push({lbl, fn, dis: !!dis});

  items.push({
    lbl: ic('activity') + ' Orchestrateur ' + esc(inst.label) + (inst.version ? ' \u00b7 v' + esc(inst.version) : '') + (up ? ' (EN LIGNE)' : ' (' + esc(inst.state) + ')'),
    fn: () => {},
    dis: true,
    hdr: true,
  });
  add('\u2014', null, false);

  // Onglets fonctionnels relatifs à cet orchestrateur
  add(ic('monitor') + ' Voir les agents (' + agCount + ')', () => swarmOpenInstTab(inst.id, 'agents'));
  add(ic('play') + ' + Cr\u00e9er un nouvel agent ici', () => swarmQuickCreate(inst.id), !up);
  add(ic('zap') + ' Runs & T\u00e2ches parall\u00e8les' + (runCount ? ' (' + runCount + ' en cours)' : ''), () => swarmOpenInstTab(inst.id, 'runs'));
  add(ic('terminal') + ' Console & Config des agents', () => swarmOpenInstTab(inst.id, 'console'));
  add(ic('lock') + ' Harnais & Comptes (Hermes, Claude\u2026)', () => swarmSetTab('harnesses'));
  add('\u2014', null, false);

  // Configuration de l'orchestrateur lui-même
  add(ic('gear') + ' Ouvrir la fiche MCP compl\u00e8te', () => select(inst.id));
  if (srv && srv.origin !== 'seed' && (srv.transport === 'http' || srv.transport === 'stdio')) {
    add(ic('lock') + ' Configurer les acc\u00e8s / identifiants\u2026', () => configureServerCredentials(inst.id));
  }
  if (srv && srv.origin !== 'seed' && srv.transport === 'http' && srv.can_start) {
    add(ic('terminal') + ' Variables d\u2019environnement\u2026', () => configureEnvServer(inst.id, 'local'));
  }
  add('\u2014', null, false);

  // Contrôle & utilitaires
  if (srv && srv.can_start) {
    add(up ? ic('stop') + ' Arr\u00eater l\u2019orchestrateur' : ic('play') + ' D\u00e9marrer l\u2019orchestrateur',
        () => act(up ? 'kill' : 'start', inst.id));
  }
  add(ic('refresh') + ' Actualiser / Sonder maintenant', () => { act('refresh', inst.id); swarmRefresh(false); });
  const instMcpCfg = swarmMcpConfigJson(srv, inst.label || inst.id, inst.url);
  if (instMcpCfg) {
    add(ic('terminal') + ' Copier la config MCP (JSON)', () => copyText(instMcpCfg));
  }
  if (inst.url) {
    add(ic('link') + ' Copier l\u2019URL MCP', () => copyText(inst.url));
  }
  if (srv) {
    const p = srvPaths(srv);
    if (p.abs || p.workdir) {
      add(ic('external') + ' Ouvrir le dossier dans l\u2019explorateur', () => openInExplorer(p.abs || p.workdir));
    }
  }
  showMenu(ev, items);
}

function swarmResCtx(ev, serverId) {
  if (ev) {
    ev.preventDefault();
    ev.stopPropagation();
  }
  const ress = (swarmData && swarmData.residents) || [];
  const r = ress.find(x => x.id === serverId);
  if (!r) return;
  const st = swarmResidentLive[r.id] || r.status || {};
  const agName = r.agent || r.label;
  const up = r.state === 'UP';
  const matchedAg = swarmAllAgents().find(a => (a.name || '').toLowerCase() === String(agName || '').toLowerCase()) || null;
  const items = [];
  const add = (lbl, fn, dis) => items.push({lbl, fn, dis: !!dis});

  items.push({
    lbl: ic('monitor') + ' Agent r\u00e9sident ' + esc(agName) + (st.runner ? ' (' + esc(st.runner) + ')' : ''),
    fn: () => {},
    dis: true,
    hdr: true,
  });
  add('\u2014', null, false);
  add(ic('terminal') + ' Dialoguer dans la Console', () => swarmOpenConsole('res:' + r.id, agName, matchedAg ? matchedAg._instanceId : ''));
  if (matchedAg) {
    add(ic('gear') + ' G\u00e9rer l\u2019agent (Prompt, Mod\u00e8le, MCP, Skills)', () => swarmInspectAgent(matchedAg._instanceId, matchedAg.name, matchedAg.runner || ''));
  }
  if (up) {
    add(ic('activity') + ' Afficher / Masquer les logs du tour', () => swarmToggleResLogs(r.id));
    if (swarmResHasCap(r.id, 'has_memory', 'memory_search')) {
      add(ic('search') + ' Ouvrir la m\u00e9moire de l\u2019agent', () => swarmToggleResMemory(r.id));
    }
    if (swarmResHasCap(r.id, 'has_reload', 'reload')) {
      add(ic('refresh') + ' Recharger .env', () => swarmResReload(r.id));
    }
  }
  const srv = (state && state.servers ? state.servers : []).find(x => x.id === r.id) || null;
  const resMcpCfg = swarmMcpConfigJson(srv, agName, r.url);
  add('\u2014', null, false);
  add(ic('gear') + ' Ouvrir la fiche MCP', () => select(r.id));
  if (resMcpCfg) add(ic('terminal') + ' Copier la config MCP (JSON)', () => copyText(resMcpCfg));
  if (r.url) add(ic('link') + ' Copier l\u2019URL MCP', () => copyText(r.url));
  if (up) {
    add(ic('stop') + ' Stopper cet agent r\u00e9sident', () => swarmResStop(r.id, false));
  }
  showMenu(ev, items);
}

function swarmAgentCtx(ev, instId, agentName, runner) {
  if (ev) {
    ev.preventDefault();
    ev.stopPropagation();
  }
  const ag = swarmAllAgents().find(a =>
    a._instanceId === instId && (a.name || '').toLowerCase() === String(agentName || '').toLowerCase()
  );
  if (!ag) return;
  const matchedRes = swarmFindResidentFor(ag.name, ag._instanceId);
  const isRes = Boolean(ag.resident || (matchedRes && matchedRes.state === 'UP'));
  const consoleTgt = matchedRes ? 'res:' + matchedRes.id : 'inst:' + ag._instanceId + ':' + ag.name;
  const items = [];
  const add = (lbl, fn, dis) => items.push({lbl, fn, dis: !!dis});

  items.push({
    lbl: ic('monitor') + ' Agent ' + esc(ag.name) + (ag.runner ? ' (' + esc(ag.runner) + ')' : ''),
    fn: () => {},
    dis: true,
    hdr: true,
  });
  add('\u2014', null, false);
  add(ic('gear') + ' G\u00e9rer (Prompt, Mod\u00e8le, MCP, Skills)', () => swarmInspectAgent(ag._instanceId, ag.name, ag.runner || ''));
  add(ic('terminal') + ' Dialoguer dans la Console', () => swarmOpenConsole(consoleTgt, ag.name, ag._instanceId));
  if (ag.runner !== 'autoclaw') {
    if (isRes) {
      add(ic('stop') + ' Stopper le r\u00e9sident', () => swarmAgentStop(ag._instanceId, ag.name, ag.runner || ''));
    } else {
      add(ic('play') + ' D\u00e9marrer en r\u00e9sident', () => swarmAgentStart(ag._instanceId, ag.name, ag.runner || ''));
    }
  }
  if (SWARM_NATIVE_RUNNERS.includes(ag.runner)) {
    add(ic('lock') + ' Ouvrir le harnais ' + esc(ag.runner), () => swarmOpenHarness(ag.runner));
  }
  const resSrv = matchedRes
    ? ((state && state.servers ? state.servers : []).find(x => x.id === matchedRes.id) || null)
    : null;
  const resUrl = (ag.resident && ag.resident.url) || (matchedRes && matchedRes.url) || '';
  const agMcpCfg = swarmMcpConfigJson(resSrv, ag.name, resUrl);
  add('\u2014', null, false);
  if (agMcpCfg) {
    add(ic('terminal') + ' Copier la config MCP (JSON)', () => copyText(agMcpCfg));
  } else {
    add(ic('terminal') + ' Copier la config MCP (JSON) (r\u00e9sident OFF)', () => {}, true);
  }
  if (resUrl) {
    add(ic('link') + ' Copier l\u2019URL MCP', () => copyText(resUrl));
  }
  add('\u2014', null, false);
  add(ic('trash') + ' Supprimer l\u2019agent', () => swarmAgentDelete(ag._instanceId, ag.name, ag.runner || ''));
  showMenu(ev, items);
}

document.addEventListener('contextmenu', (ev) => {
  const t = ev.target && ev.target.closest ? ev.target : null;
  if (!t || activeView !== 'swarm') return;
  const instNode = t.closest('.sw-node.is-inst[data-inst]');
  if (instNode) {
    swarmInstCtx(ev, instNode.dataset.inst);
    return;
  }
  const resNode = t.closest('.sw-node.is-res[data-resid]');
  if (resNode) {
    swarmResCtx(ev, resNode.dataset.resid);
    return;
  }
  const agCard = t.closest('.sw-card[data-name][data-inst]');
  if (agCard) {
    swarmAgentCtx(ev, agCard.dataset.inst, agCard.dataset.name, agCard.dataset.runner || '');
  }
});

document.addEventListener('dblclick', (ev) => {
  const t = ev.target && ev.target.closest ? ev.target : null;
  if (!t || activeView !== 'swarm') return;
  if (t.closest('button, a, input, select, textarea, summary, [data-act], .sw-res-drawer, .sw-logs-box, pre, code')) return;
  const instNode = t.closest('.sw-node.is-inst[data-inst]');
  if (instNode && typeof select === 'function') {
    ev.preventDefault();
    if (window.getSelection) window.getSelection().removeAllRanges();
    select(instNode.dataset.inst);
    return;
  }
  const resNode = t.closest('.sw-node.is-res[data-resid]');
  if (resNode && typeof select === 'function') {
    ev.preventDefault();
    if (window.getSelection) window.getSelection().removeAllRanges();
    select(resNode.dataset.resid);
    return;
  }
  const compNode = t.closest('.sw-node.is-res[data-name][data-inst]');
  if (compNode) {
    ev.preventDefault();
    if (window.getSelection) window.getSelection().removeAllRanges();
    swarmInspectAgent(compNode.dataset.inst, compNode.dataset.name, compNode.dataset.runner || '');
  }
});

document.addEventListener('keydown', (ev) => {
  const t = ev.target;
  if (!t || !t.id) return;
  if (t.id === 'swA2aPrompt' && ev.key === 'Enter' && !ev.shiftKey) {
    ev.preventDefault();
    swarmSendA2a();
  } else if (t.id === 'swBgPrompt' && ev.key === 'Enter' && !ev.shiftKey) {
    ev.preventDefault();
    swarmBgRun();
  } else if (t.id === 'swAskPrompt' && ev.key === 'Enter' && (ev.ctrlKey || ev.metaKey)) {
    ev.preventDefault();
    swarmSendAsk();
  } else if (t.id === 'swCfgEditor' && (ev.key === 's' || ev.key === 'S') && (ev.ctrlKey || ev.metaKey)) {
    ev.preventDefault();
    swarmCfgSave();
  } else if (t.id === 'swPromptEditor' && (ev.key === 's' || ev.key === 'S') && (ev.ctrlKey || ev.metaKey)) {
    ev.preventDefault();
    swarmSavePrompt();
  } else if (t.id === 'swSkillEditor' && (ev.key === 's' || ev.key === 'S') && (ev.ctrlKey || ev.metaKey)) {
    ev.preventDefault();
    swarmSaveSkill();
  } else if (t.id.startsWith('swMemQuery_') && ev.key === 'Enter') {
    ev.preventDefault();
    swarmSearchResMemory(t.id.slice('swMemQuery_'.length));
  } else if (t.id.startsWith('swMemText_') && ev.key === 'Enter') {
    ev.preventDefault();
    swarmStoreResMemory(t.id.slice('swMemText_'.length));
  } else if (t.id.startsWith('swBrMsg_') && ev.key === 'Enter') {
    ev.preventDefault();
    const sid = t.id.slice('swBrMsg_'.length);
    const b = swarmResBridgeOpen[sid];
    if (b && b.port) swarmBridgeSend(sid, b.port);
  }
});

document.addEventListener('input', (ev) => {
  const t = ev.target;
  if (!t) return;
  if (t.id === 'swCfgEditor' && !swarmCfgDirty) {
    swarmCfgDirty = true;
    const lbl = document.querySelector('label[for="swCfgEditor"] .sw-toolbar');
    if (lbl && !document.getElementById('swCfgDirtyBadge')) {
      const b = document.createElement('span');
      b.className = 'tag sw-busy';
      b.id = 'swCfgDirtyBadge';
      b.textContent = 'non enregistr\u00e9';
      lbl.prepend(b);
    }
  } else if (t.id === 'swPromptEditor' && !swarmPromptDirty) {
    swarmPromptDirty = true;
    const meta = document.querySelector('.sw-agent-ws .sw-editor-meta');
    if (meta && !document.getElementById('swPromptDirtyBadge')) {
      const b = document.createElement('span');
      b.className = 'tag sw-busy';
      b.id = 'swPromptDirtyBadge';
      b.textContent = 'non enregistr\u00e9';
      meta.appendChild(b);
    }
  } else if (t.id === 'swSkillEditor' && !swarmSkillDirty) {
    swarmSkillDirty = true;
    const meta = document.querySelector('.sw-agent-ws .sw-editor-meta');
    if (meta && !document.getElementById('swSkillDirtyBadge')) {
      const b = document.createElement('span');
      b.className = 'tag sw-busy';
      b.id = 'swSkillDirtyBadge';
      b.textContent = 'non enregistr\u00e9';
      meta.appendChild(b);
    }
  }
});

/* Menu « ⋯ » de l'en-tête : fermeture au clic extérieur et sur Échap (comportement de menu attendu). */
document.addEventListener('click', ev => {
  document.querySelectorAll('details.sw-more[open]').forEach(d => {
    if (!d.contains(ev.target)) d.open = false;
  });
});
document.addEventListener('keydown', ev => {
  if (ev.key !== 'Escape') return;
  const open = document.querySelector('details.sw-more[open]');
  if (!open) return;
  open.open = false;
  const sum = open.querySelector('summary');
  if (sum) sum.focus();
});
