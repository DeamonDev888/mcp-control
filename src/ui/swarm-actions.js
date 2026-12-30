function swarmOpenConsole(target, agentName, instId) {
  swarmPushNav();
  if (instId) swarmSelectedInst = instId;
  if (target) swarmConsoleTarget = target;
  if (activeView !== 'swarm') {
    openSwarmView('console', target || undefined);
  } else {
    swarmTab = 'console';
    renderSwarmView();
    if (swarmConsoleTarget.startsWith('res:')) {
      swarmEnsureResidentHistory(swarmConsoleTarget.slice(4));
    }
  }
  if (agentName && instId) {
    swarmLoadConfig(instId, agentName, '');
  }
}

function swarmInstChange(el) {
  const val = (el && el.value) || '';
  if (val === '__all__' || !val) {
    swarmFilterAllInsts = true;
  } else {
    swarmFilterAllInsts = false;
    swarmSelectedInst = val;
  }
  renderSwarmView();
}

function swarmNewInstChange(el) {
  const val = (el && el.value) || '';
  if (val) swarmNewInst = val;
  renderSwarmView(false);
}

function swarmFilterChange() {
  const r = document.getElementById('swRunFilter');
  const st = document.getElementById('swStateFilter');
  const q = document.getElementById('swAgentSearch');
  const wasSearch = document.activeElement === q;
  const selStart = wasSearch && q ? q.selectionStart : null;
  const selEnd = wasSearch && q ? q.selectionEnd : null;
  if (r) swarmFilterRunner = r.value;
  if (st) swarmFilterState = st.value;
  if (q) swarmSearch = q.value;
  renderSwarmView();
  if (wasSearch) {
    const qAfter = document.getElementById('swAgentSearch');
    if (qAfter) {
      qAfter.focus();
      if (selStart != null && selEnd != null && typeof qAfter.setSelectionRange === 'function') {
        try { qAfter.setSelectionRange(selStart, selEnd); } catch (_) {}
      }
    }
  }
}

function swarmFilterReset() {
  swarmFilterRunner = 'all';
  swarmFilterState = 'all';
  swarmSearch = '';
  renderSwarmView(false);
}

function swarmToggleCreate() {
  swarmCreateOpen = !swarmCreateOpen;
  if (!swarmCreateOpen) swarmNewRunnerManual = false;
  renderSwarmView();
  if (swarmCreateOpen) {
    const inp = document.getElementById('swNewName');
    if (inp) inp.focus();
  }
}

function swarmPickTemplate(tplName) {
  const prevRun = document.getElementById('swNewRunner')?.value || '';
  if (prevRun && !swarmNewRunnerManual) swarmNewRunner = prevRun;
  swarmNewTemplate = tplName || '';
  const insts = (swarmData && swarmData.instances) || [];
  const targetInst = insts.find(i => i.id === swarmNewInst)
    || insts.find(i => i.id === swarmSelectedInst)
    || insts.find(i => i.state === 'UP');
  const instTpls = (targetInst && targetInst.templates) || [];
  const allTpls = insts.flatMap(i => i.templates || []);
  const tpl = instTpls.find(t => t.name === swarmNewTemplate) || allTpls.find(t => t.name === swarmNewTemplate);
  if (tpl && tpl.class) swarmNewClass = tpl.class;
  if (tpl && tpl.defaults && tpl.defaults.runner && !swarmNewRunnerManual) {
    swarmNewRunner = tpl.defaults.runner;
  }
  renderSwarmView();
  const exeEl = document.getElementById('swNewExe');
  if (tpl) {
    const clsEl = document.getElementById('swNewClass');
    if (clsEl && tpl.class) clsEl.value = tpl.class;
    if (exeEl) exeEl.checked = Boolean(tpl.defaults && tpl.defaults.executable);
    const prevImg = document.querySelector('#swNewClsPrev img');
    if (prevImg && tpl.class) prevImg.setAttribute('src', swarmLogoUrl(tpl.class, 'resident', tpl.class));
  } else if (exeEl) {
    exeEl.checked = false;
  }
}

function swarmPickRunner(runner) {
  if (!runner) return;
  swarmNewRunner = runner;
  swarmNewRunnerManual = true;
  const mEl = document.getElementById('swNewModel');
  const cEl = document.getElementById('swNewClone');
  if (mEl) mEl.value = '';
  if (cEl) cEl.value = '';
  renderSwarmView();
}

async function swarmCreateSubmit() {
  if (swarmCreating) return;
  const insts = (swarmData && swarmData.instances) || [];
  const pickedInstId = (document.getElementById('swNewInst')?.value || swarmNewInst || '').trim();
  const upInst = (pickedInstId && insts.find(i => i.id === pickedInstId && i.state === 'UP'))
    || insts.find(i => i.id === swarmSelectedInst && i.state === 'UP')
    || insts.find(i => i.state === 'UP');
  const inst = upInst ? upInst.id : '';
  const name = (document.getElementById('swNewName')?.value || '').trim();
  const template = (swarmNewTemplate || '').trim();
  const agentCls = document.getElementById('swNewClass')?.value || swarmNewClass || 'coder';
  const runner = document.getElementById('swNewRunner')?.value || swarmDefaultNewRunner(swarmAllAgents());
  const model = (document.getElementById('swNewModel')?.value || '').trim();
  const cloneVal = (document.getElementById('swNewClone')?.value || '').trim();
  const providerVal = (document.getElementById('swNewProvider')?.value || '').trim();
  const claudeAuthMode = (document.getElementById('swNewClaudeAuthMode')?.value || '').trim();
  const prompt = (document.getElementById('swNewPrompt')?.value || '').trim();
  const skill = (document.getElementById('swNewSkill')?.value || '').trim();
  const agyEffort = (document.getElementById('swNewAgyEffort')?.value || '').trim();
  const agyMode = (document.getElementById('swNewAgyMode')?.value || '').trim();
  const agyAccount = (document.getElementById('swNewAgyAccount')?.value || '').trim();
  const agyProject = (document.getElementById('swNewAgyProject')?.value || '').trim();
  const agyAgent = (document.getElementById('swNewAgyAgent')?.value || '').trim();
  const agyPrintTimeout = (document.getElementById('swNewAgyPrintTimeout')?.value || '').trim();
  const agyAddDirs = (document.getElementById('swNewAgyAddDirs')?.value || '').trim();
  const agySkipPermsEl = document.getElementById('swNewAgySkipPerms');
  const agySkipPermissions = agySkipPermsEl ? !!agySkipPermsEl.checked : true;
  const agySandbox = !!document.getElementById('swNewAgySandbox')?.checked;
  const agyDisableSlash = !!document.getElementById('swNewAgyDisableSlash')?.checked;
  const agyRemoteAgent = !!document.getElementById('swNewAgyRemoteAgent')?.checked;
  const agyRemoteControl = !!document.getElementById('swNewAgyRemoteControl')?.checked;
  const ocVariant = (document.getElementById('swNewOcVariant')?.value || '').trim();
  const ocAgent = (document.getElementById('swNewOcAgent')?.value || '').trim();
  const ocFallbackModels = (document.getElementById('swNewOcFallback')?.value || '').trim();
  const ocAttach = (document.getElementById('swNewOcAttach')?.value || '').trim();
  const ocAutoApproveEl = document.getElementById('swNewOcAutoApprove');
  const ocAutoApprove = ocAutoApproveEl ? !!ocAutoApproveEl.checked : true;
  const acMode = (document.getElementById('swNewAcMode')?.value || '').trim();
  const isAutoclaw = runner === 'autoclaw';
  const resident = isAutoclaw ? false : !!document.getElementById('swNewResident')?.checked;
  const executable = isAutoclaw ? false : !!document.getElementById('swNewExe')?.checked;
  const unit = isAutoclaw ? false : !!document.getElementById('swNewUnit')?.checked;
  if (!inst) { toast('Aucune instance Swarm UP disponible', 'err', 3000); return; }
  if (!name || (!prompt && !template)) { toast('Identifiant et instructions (ou mod\u00e8le) requis', 'err', 3000); return; }
  if (runner === 'hermes' && !/^[a-z0-9][a-z0-9_-]{0,63}$/.test(name)) {
    toast('Hermes exige un identifiant en minuscules [a-z0-9_-] (ex. analyste_ia)', 'err', 3500);
    return;
  }
  if (isAutoclaw && !/^[A-Za-z0-9_-]{2,40}$/.test(name)) {
    toast('Zcode exige un identifiant de 2 \u00e0 40 caract\u00e8res [A-Za-z0-9_-]', 'err', 3500);
    return;
  }
  if (!/^[A-Za-z0-9][A-Za-z0-9_-]{0,63}$/.test(name)) {
    toast('Identifiant invalide : lettres, chiffres, _ ou - uniquement', 'err', 3500);
    return;
  }
  const payload = {action: 'swarm_create_agent', instance_id: inst, name, runner, resident, executable, class: agentCls};
  if (unit) payload.unit = true;
  if (template) payload.template = template;
  if (prompt) payload.prompt = prompt;
  if (skill && (runner === 'antigravity' || runner === 'claude' || runner === 'opencode')) payload.skill = skill;
  if (model) payload.model = model;
  if (runner === 'hermes' && providerVal) payload.provider = providerVal;
  if (runner === 'claude' && claudeAuthMode) payload.authMode = claudeAuthMode;
  if (runner === 'antigravity') {
    if (agyEffort) payload.agyEffort = agyEffort;
    if (agyMode) payload.agyMode = agyMode;
    if (agyAccount) payload.agyAccount = agyAccount;
    if (agyProject) payload.agyProject = agyProject;
    if (agyAgent) payload.agyAgent = agyAgent;
    if (agyPrintTimeout) payload.agyPrintTimeout = agyPrintTimeout;
    if (agyAddDirs) payload.agyAddDirs = agyAddDirs;
    if (!agySkipPermissions) payload.agySkipPermissions = false;
    if (agySandbox) payload.agySandbox = true;
    if (agyDisableSlash) payload.agyDisableSlash = true;
    if (agyRemoteAgent) payload.agyRemoteAgent = true;
    if (agyRemoteControl) payload.agyRemoteControl = true;
  }
  if (runner === 'opencode') {
    if (ocVariant) payload.ocVariant = ocVariant;
    if (ocAgent) payload.ocAgent = ocAgent;
    if (ocFallbackModels) payload.ocFallbackModels = ocFallbackModels;
    if (ocAttach) payload.ocAttach = ocAttach;
    if (!ocAutoApprove) payload.ocAutoApprove = false;
  }
  if (isAutoclaw && acMode) {
    payload.autoclawMode = acMode;
  }
  if (cloneVal && !isAutoclaw) {
    if (runner === 'hermes') payload.cloneFrom = cloneVal;
    else payload.copyEnvFrom = cloneVal;
  }
  swarmCreating = true;
  renderSwarmView();
  try {
    const j = await postAction(payload);
    if (j && j.ok) {
      const d = j.data || {};
      const buildHint = (d.build && d.build.status === 'building') ? ' (compilation lanc\u00e9e)' : '';
      toast(`Agent \u00ab ${name} \u00bb cr\u00e9\u00e9${j.followed_id ? ' et suivi en r\u00e9sident' : ''}${buildHint}`, 'ok', 3000);
      const partialErrs = [
        d.executableError, d.residentError, d.templateError,
        d.classError, d.scheduleError, d.skillError, d.profileError,
      ].filter(Boolean).map(String);
      if (partialErrs.length) toast(partialErrs.join(' \u00b7 '), 'err', 5500);
      if (Array.isArray(d.warnings) && d.warnings.length) {
        toast(d.warnings.map(String).join(' \u00b7 '), 'warn', 6000);
      }
      swarmCreateOpen = false;
      swarmNewTemplate = '';
      swarmNewRunner = '';
      swarmNewRunnerManual = false;
      swarmNewClass = 'coder';
      await load();
      await swarmRefresh(false);
    }
  } finally {
    swarmCreating = false;
    renderSwarmView();
  }
}

async function swarmAgentStart(instId, name, runner) {
  const payload = {action: 'swarm_agent_start', instance_id: instId, name, follow: true};
  if (runner) payload.runner = runner;
  const j = await postAction(payload);
  if (j && j.ok) {
    toast(`Agent r\u00e9sident \u00ab ${name} \u00bb d\u00e9marr\u00e9`, 'ok', 2500);
    await load();
    await swarmRefresh(false);
  }
}

async function swarmAgentStop(instId, name, runner) {
  const payload = {action: 'swarm_agent_stop', instance_id: instId, name};
  if (runner) payload.runner = runner;
  const j = await postAction(payload);
  if (j && j.ok) {
    toast(`Agent r\u00e9sident \u00ab ${name} \u00bb arr\u00eat\u00e9`, 'ok', 2500);
    await load();
    await swarmRefresh(false);
  }
}

async function swarmAgentDelete(instId, name, runner) {
  const ok = await askConfirm({
    title: `Supprimer l'agent \u00ab ${name} \u00bb ?`,
    msg: `Voulez-vous supprimer d\u00e9finitivement l'agent \u00ab ${name} \u00bb ?`,
    detail: 'Son dossier de configuration dans Swarm-control et son entr\u00e9e r\u00e9sidente locale seront supprim\u00e9s.',
    okLabel: 'Supprimer',
  });
  if (!ok) return;
  const payload = {action: 'swarm_delete_agent', instance_id: instId, name};
  if (runner) payload.runner = runner;
  const j = await postAction(payload);
  if (j && j.ok) {
    if (swarmCfgAgent === name) { swarmCfgAgent = ''; swarmCfgData = null; swarmPromptDirty = false; swarmSkillDirty = false; }
    if (swarmInspectedAgent && (swarmInspectedAgent.name || '').toLowerCase() === (name || '').toLowerCase()) {
      swarmInspectedAgent = null;
    }
    toast(`Agent \u00ab ${name} \u00bb supprim\u00e9`, 'ok', 2500);
    await load();
    await swarmRefresh(false);
  }
}

async function swarmResStatus(serverId) {
  const j = await postAction({action: 'swarm_resident_status', server_id: serverId});
  if (j && j.ok) {
    const st = j.data || {};
    swarmResidentLive[serverId] = st;
    toast(`Statut : ${st.state || 'ok'} (file ${st.queueLength || 0}, tours ${st.turnsDone || 0})`, 'ok', 3000);
    await swarmRefresh(false);
  }
}

async function swarmResStop(serverId, clearQueue) {
  const j = await postAction({action: 'swarm_resident_stop', server_id: serverId, clearQueue: !!clearQueue});
  if (j && j.ok) {
    toast(clearQueue ? 'Tour arr\u00eat\u00e9 et file vid\u00e9e' : 'Tour courant arr\u00eat\u00e9', 'ok', 2500);
    await swarmRefresh(false);
  }
}

function swarmToggleResBridge(serverId, port) {
  if (!serverId) return;
  const p = Number(port) || 0;
  const cur = swarmResBridgeOpen[serverId];
  if (cur && cur.open) {
    cur.open = false;
  } else {
    swarmResBridgeOpen[serverId] = Object.assign({open: true, port: p, out: '', lastTurnId: ''}, cur || {}, {open: true, port: p});
  }
  swarmRerenderActive(false);
}

async function swarmBridgeOp(serverId, port, op) {
  const j = await postAction({action: 'swarm_bridge_action', port: Number(port), op});
  if (j && j.ok) {
    if (serverId) {
      swarmResBridgeOpen[serverId] = Object.assign(swarmResBridgeOpen[serverId] || {open: true, port: Number(port), lastTurnId: ''}, {
        open: true,
        port: Number(port),
        out: JSON.stringify(j.data || {}, null, 2),
      });
    }
    toast(`Bridge :${port} (${op}) OK`, 'ok', 2200);
    swarmRerenderActive(false);
  }
}

async function swarmBridgeSend(serverId, port) {
  if (!serverId || !port) return;
  const msgEl = document.getElementById('swBrMsg_' + serverId);
  const tokEl = document.getElementById('swBrTok_' + serverId);
  const asyncEl = document.getElementById('swBrAsync_' + serverId);
  const message = (msgEl && msgEl.value || '').trim();
  const token = (tokEl && tokEl.value || '').trim();
  const isAsync = !!(asyncEl && asyncEl.checked);
  if (!message) { toast('Message bridge requis', 'err', 2200); return; }
  const payload = {action: 'swarm_bridge_action', port: Number(port), op: 'send', message, async: isAsync};
  if (token) payload.token = token;
  if (msgEl) msgEl.value = '';
  const j = await postAction(payload);
  if (j && j.ok) {
    if (j.job_id) {
      toast(`Envoi bridge lanc\u00e9 (${j.job_id})`, 'ok', 2400);
      swarmEnsurePoll();
      await swarmPollJobs();
    } else {
      const turnId = (j.data && (j.data.turnId || j.data.turn_id)) || '';
      swarmResBridgeOpen[serverId] = Object.assign(swarmResBridgeOpen[serverId] || {}, {
        open: true,
        port: Number(port),
        lastTurnId: turnId || (swarmResBridgeOpen[serverId] && swarmResBridgeOpen[serverId].lastTurnId) || '',
        out: JSON.stringify(j.data || {}, null, 2),
      });
      toast(turnId ? `Tour ${turnId} mis en file (202)` : `Bridge :${port} (/send) OK`, 'ok', 2400);
      swarmRerenderActive(false);
    }
  }
}

async function swarmBridgeTurn(serverId, port, turnId) {
  if (!serverId || !port || !turnId) return;
  const tok = (document.getElementById('swBrTok_' + serverId)?.value || '').trim();
  const payload = {action: 'swarm_bridge_action', port: Number(port), op: 'turn', turn_id: turnId};
  if (tok) payload.token = tok;
  const j = await postAction(payload);
  if (j && j.ok) {
    swarmResBridgeOpen[serverId] = Object.assign(swarmResBridgeOpen[serverId] || {}, {
      open: true,
      port: Number(port),
      lastTurnId: turnId,
      out: JSON.stringify(j.data || {}, null, 2),
    });
    swarmRerenderActive(false);
  }
}

function swarmEffectiveChatTarget(explicitTarget) {
  if (explicitTarget) return explicitTarget;
  if (activeView !== 'swarm' && selectedId && detailTab === 'swarm-chat') return 'res:' + selectedId;
  return swarmConsoleTarget;
}

function swarmCopyMsg(idx, explicitTarget) {
  const feed = swarmFeedFor(swarmEffectiveChatTarget(explicitTarget));
  const m = feed[Number(idx)];
  if (!m) return;
  copyText(m.text || '');
}

function swarmClearA2a() {
  swarmA2aEvents = [];
  swarmRerenderActive(false);
}

function swarmConsoleTargetChange(el) {
  swarmConsoleTarget = el.value || '';
  swarmRerenderActive(false);
  if (swarmConsoleTarget.startsWith('res:')) {
    const rid = swarmConsoleTarget.slice(4);
    swarmEnsureResidentHistory(rid);
    if (!swarmCfgDirty) {
      const resObj = ((swarmData && swarmData.residents) || []).find(r => r.id === rid);
      const agName = resObj && resObj.agent;
      if (agName && agName !== swarmCfgAgent) {
        const instId = swarmFindInstanceForAgent(agName);
        if (instId) swarmLoadConfig(instId, agName, '', true);
      }
    }
  } else if (swarmConsoleTarget.startsWith('inst:') && !swarmCfgDirty) {
    const parts = swarmConsoleTarget.split(':');
    const instId = parts[1];
    const agName = parts.slice(2).join(':');
    if (instId && agName && agName !== swarmCfgAgent) {
      swarmLoadConfig(instId, agName, '', true);
    }
  }
}

async function swarmSendAsk(explicitTarget) {
  const promptEl = document.getElementById('swAskPrompt');
  const prompt = (promptEl?.value || '').trim();
  const from = (document.getElementById('swAskFrom')?.value || '').trim() || 'mcp-control';
  const model = (document.getElementById('swAskModel')?.value || '').trim();
  const workPath = (document.getElementById('swAskPath')?.value || '').trim();
  const verify = !!document.getElementById('swAskVerify')?.checked;
  const target = swarmEffectiveChatTarget(explicitTarget);
  if (!prompt) { toast('Prompt vide', 'err', 2200); return; }
  if (!target) { toast('Aucune cible s\u00e9lectionn\u00e9e', 'err', 2500); return; }

  let archRunner = '';
  if (target.startsWith('arch:')) {
    archRunner = (document.getElementById('swAskRunner')?.value || '').trim();
    const runnerErr = swarmRunnerError(archRunner);
    if (runnerErr) { toast(runnerErr, 'err', 3500); return; }
  }

  swarmFeedFor(target).push({ts: Date.now(), role: 'user', title: from, meta: target, text: prompt, err: false});
  if (promptEl) promptEl.value = '';
  swarmRerenderActive(false);

  if (target.startsWith('res:')) {
    const sid = target.slice(4);
    const payload = {action: 'swarm_resident_ask', server_id: sid, prompt, from};
    if (model) payload.model = model;
    const j = await postAction(payload);
    if (j && j.ok) {
      swarmEnsurePoll();
      await swarmPollJobs();
    }
  } else if (target.startsWith('inst:')) {
    const parts = target.split(':');
    const instId = parts[1];
    const agentName = parts.slice(2).join(':');
    const ag = swarmAllAgents().find(a => a._instanceId === instId && a.name === agentName);
    const payload = {
      action: 'swarm_run_agent',
      instance_id: instId,
      runner: (ag && ag.runner) || 'claude',
      agentName,
      prompt,
      background: false,
    };
    if (verify) payload.verify = true;
    if (model) payload.model = model;
    if (workPath) payload.path = workPath;
    const j = await postAction(payload);
    if (j && j.ok) {
      swarmEnsurePoll();
      await swarmPollJobs();
    }
  } else if (target.startsWith('arch:')) {
    const instId = target.slice(5);
    const archetype = document.getElementById('swAskArch')?.value || 'explorer';
    const payload = {
      action: 'swarm_run_agent',
      instance_id: instId,
      runner: archRunner,
      archetype,
      prompt,
      background: false,
    };
    if (verify) payload.verify = true;
    if (model) payload.model = model;
    if (workPath) payload.path = workPath;
    const j = await postAction(payload);
    if (j && j.ok) {
      swarmEnsurePoll();
      await swarmPollJobs();
    }
  }
}

function swarmClearFeed(explicitTarget) {
  const target = swarmEffectiveChatTarget(explicitTarget);
  swarmFeedsByTarget[target || '_default'] = [];
  swarmRerenderActive(false);
}

