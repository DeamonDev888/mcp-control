function swarmActiveCfgRunner() {
  const all = swarmAllAgents();
  const cfgAg = all.find(a => (a.name || '').toLowerCase() === (swarmCfgAgent || '').toLowerCase() && (!swarmCfgRunner || a.runner === swarmCfgRunner))
    || all.find(a => (a.name || '').toLowerCase() === (swarmCfgAgent || '').toLowerCase());
  return (swarmCfgData && swarmCfgData.runner) || swarmCfgRunner || (cfgAg && cfgAg.runner) || 'claude';
}

async function swarmConfirmMaskedSettingsRewrite(rawJson) {
  if (!swarmSettingsHasMaskedSecrets(rawJson)) return true;
  return await askConfirm({
    title: 'Secrets masqu\u00e9s d\u00e9tect\u00e9s dans settings.json',
    msg: 'Ce fichier contient des valeurs secr\u00e8tes masqu\u00e9es ("***"). R\u00e9\u00e9crire le fichier complet remplacera ces secrets sur disque par "***".',
    detail: 'Pr\u00e9f\u00e9rez Poser ENV ou des r\u00e9f\u00e9rences $VAR dans settings.json. Continuer quand m\u00eame ?',
    okLabel: '\u00c9craser quand m\u00eame',
  });
}

async function swarmConfirmDiscardCfg() {
  if (!swarmCfgDirty && !swarmPromptDirty && !swarmSkillDirty) return true;
  const which = swarmPromptDirty ? 'le prompt' : (swarmSkillDirty ? 'skill.md' : swarmCfgFile);
  return await askConfirm({
    title: 'Modifications non enregistr\u00e9es',
    msg: `Vous avez des modifications non enregistr\u00e9es dans ${which}.`,
    detail: 'Continuer abandonnera vos changements en cours dans l\'\u00e9diteur.',
    okLabel: 'Abandonner',
  });
}

async function swarmLoadConfig(instId, name, runner, stayInDetail) {
  swarmSelectedInst = instId || swarmSelectedInst;
  const prevRunner = swarmCfgAgent === name ? swarmCfgRunner : '';
  swarmCfgAgent = name;
  let effRunner = runner || prevRunner || '';
  if (!effRunner) {
    const matchAg = swarmAllAgents().find(a => a._instanceId === swarmSelectedInst && (a.name || '').toLowerCase() === (name || '').toLowerCase());
    if (matchAg && matchAg.runner) effRunner = matchAg.runner;
  }
  swarmCfgRunner = effRunner;
  if (!stayInDetail && activeView === 'swarm') swarmTab = 'console';
  const payload = {action: 'swarm_get_configs', instance_id: swarmSelectedInst, name};
  if (effRunner) payload.runner = effRunner;
  const j = await postAction(payload, {quiet: !!stayInDetail});
  if (j && j.ok) {
    swarmCfgData = Object.assign({runner: effRunner || undefined}, j.data || {});
    swarmCfgDirty = false;
    swarmPromptDirty = false;
    swarmSkillDirty = false;
    swarmRerenderActive(false);
  }
}

async function swarmCfgPick(el) {
  const v = el.value || '';
  if (!v) return;
  if (!(await swarmConfirmDiscardCfg())) {
    swarmRerenderActive(false);
    return;
  }
  const [instId, name, runner] = v.split('|');
  swarmLoadConfig(instId, name, runner, activeView !== 'swarm' || Boolean(swarmInspectedAgent));
}

async function swarmCfgFileSwitch(file) {
  const next = file || 'prompt.md';
  if (next === swarmCfgFile) return;
  if (!(await swarmConfirmDiscardCfg())) return;
  swarmCfgDirty = false;
  swarmCfgFile = next;
  swarmRerenderActive(false);
}

async function swarmCfgSave() {
  if (!swarmCfgAgent || !swarmSelectedInst) return;
  const runner = swarmActiveCfgRunner();
  if (!swarmIsCfgFileWritable(swarmCfgFile, runner, Boolean(swarmCfgData && swarmCfgData.read_only))) {
    toast(`Fichier ${swarmCfgFile} non modifiable directement pour ${runner}`, 'err', 2500);
    return;
  }
  const content = document.getElementById('swCfgEditor')?.value ?? '';
  if (swarmCfgFile === 'settings.json' && runner !== 'hermes') {
    if (!(await swarmConfirmMaskedSettingsRewrite(content))) return;
  }
  const j = await postAction({
    action: 'swarm_update_config',
    instance_id: swarmSelectedInst,
    name: swarmCfgAgent,
    runner,
    file: swarmCfgFile,
    content,
  });
  if (j && j.ok) {
    swarmCfgDirty = false;
    toast(`${swarmCfgFile} enregistr\u00e9 pour ${swarmCfgAgent}`, 'ok', 2500);
    await swarmLoadConfig(swarmSelectedInst, swarmCfgAgent, runner, activeView !== 'swarm' || Boolean(swarmInspectedAgent));
  }
}

async function swarmCfgSetModel() {
  if (!swarmCfgAgent || !swarmSelectedInst) return;
  const runner = swarmActiveCfgRunner();
  const model = (document.getElementById('swQuickModel')?.value || '').trim();
  if (!model) { toast('Nom du mod\u00e8le requis', 'err', 2200); return; }
  const j = await postAction({action: 'swarm_update_config', instance_id: swarmSelectedInst, name: swarmCfgAgent, runner, model});
  if (j && j.ok) {
    toast(`Mod\u00e8le mis \u00e0 jour : ${model}`, 'ok', 2200);
    await swarmLoadConfig(swarmSelectedInst, swarmCfgAgent, runner, activeView !== 'swarm' || Boolean(swarmInspectedAgent));
    await swarmRefresh(false);
  }
}

async function swarmCfgSetAgyProfile() {
  if (!swarmCfgAgent || !swarmSelectedInst) return;
  const runner = swarmActiveCfgRunner();
  const effort = (document.getElementById('swQuickAgyEffort')?.value || '').trim();
  const mode = (document.getElementById('swQuickAgyMode')?.value || '').trim();
  const account = (document.getElementById('swQuickAgyAccount')?.value || '').trim();
  const env = {AGY_EFFORT: effort, AGY_MODE: mode, AGY_ACCOUNT: account};
  const projEl = document.getElementById('swQuickAgyProject');
  if (projEl) env.AGY_PROJECT = projEl.value.trim();
  const agEl = document.getElementById('swQuickAgyAgent');
  if (agEl) env.AGY_AGENT = agEl.value.trim();
  const ptEl = document.getElementById('swQuickAgyPrintTimeout');
  if (ptEl) env.AGY_PRINT_TIMEOUT = ptEl.value.trim();
  const dirsEl = document.getElementById('swQuickAgyAddDirs');
  if (dirsEl) env.AGY_ADD_DIRS = dirsEl.value.trim();
  const skipEl = document.getElementById('swQuickAgySkipPerms');
  if (skipEl) env.AGY_SKIP_PERMISSIONS = skipEl.checked ? '1' : '0';
  const sbEl = document.getElementById('swQuickAgySandbox');
  if (sbEl) env.AGY_SANDBOX = sbEl.checked ? '1' : '';
  const dsEl = document.getElementById('swQuickAgyDisableSlash');
  if (dsEl) env.AGY_DISABLE_SLASH_COMMANDS = dsEl.checked ? '1' : '';
  const raEl = document.getElementById('swQuickAgyRemoteAgent');
  if (raEl) env.AGY_REMOTE_AGENT = raEl.checked ? '1' : '';
  const rcEl = document.getElementById('swQuickAgyRemoteControl');
  if (rcEl) env.AGY_REMOTE_CONTROL = rcEl.checked ? '1' : '';
  const j = await postAction({action: 'swarm_update_config', instance_id: swarmSelectedInst, name: swarmCfgAgent, runner, env});
  if (j && j.ok) {
    toast('Profil Antigravity mis \u00e0 jour', 'ok', 2400);
    await swarmLoadConfig(swarmSelectedInst, swarmCfgAgent, runner, activeView !== 'swarm' || Boolean(swarmInspectedAgent));
  }
}

async function swarmCfgSetOpencodeProfile() {
  if (!swarmCfgAgent || !swarmSelectedInst) return;
  const runner = swarmActiveCfgRunner();
  const variant = (document.getElementById('swQuickOcVariant')?.value || '').trim();
  const ocAgent = (document.getElementById('swQuickOcAgent')?.value || '').trim();
  const fallback = (document.getElementById('swQuickOcFallback')?.value || '').trim();
  const env = {
    OPENCODE_VARIANT: variant,
    OPENCODE_AGENT: ocAgent,
    OPENCODE_FALLBACK_MODELS: fallback,
  };
  const attachEl = document.getElementById('swQuickOcAttach');
  if (attachEl) env.OPENCODE_ATTACH = attachEl.value.trim();
  const aaEl = document.getElementById('swQuickOcAutoApprove');
  if (aaEl) env.OPENCODE_AUTO_APPROVE = aaEl.checked ? '1' : '0';
  const j = await postAction({action: 'swarm_update_config', instance_id: swarmSelectedInst, name: swarmCfgAgent, runner, env});
  if (j && j.ok) {
    toast('Profil OpenCode mis \u00e0 jour', 'ok', 2400);
    await swarmLoadConfig(swarmSelectedInst, swarmCfgAgent, runner, activeView !== 'swarm' || Boolean(swarmInspectedAgent));
  }
}

async function swarmAgyRefresh() {
  const j = await postAction({action: 'swarm_refresh_antigravity'});
  if (j && j.ok && j.antigravity) {
    if (swarmData) swarmData.antigravity = j.antigravity;
    renderSwarmView();
    if (j.antigravity.probing) {
      toast('Synchronisation des mod\u00e8les agy en cours\u2026', 'info', 2500);
      setTimeout(() => { swarmRefresh(false); }, 6000);
      setTimeout(() => { swarmRefresh(false); }, 18000);
    } else {
      toast(`${(j.antigravity.models || []).length} mod\u00e8le${plS((j.antigravity.models || []).length)} Antigravity charg\u00e9${plS((j.antigravity.models || []).length)}`, 'ok', 2200);
    }
  }
}

async function swarmCfgSetAcMode() {
  if (!swarmCfgAgent || !swarmSelectedInst) return;
  const runner = swarmActiveCfgRunner();
  const mode = (document.getElementById('swQuickAcMode')?.value || '').trim();
  if (!mode) { toast('Mode Zcode requis', 'err', 2200); return; }
  const j = await postAction({action: 'swarm_update_config', instance_id: swarmSelectedInst, name: swarmCfgAgent, runner, mode});
  if (j && j.ok) {
    toast(`Mode Zcode mis \u00e0 jour : ${mode}`, 'ok', 2400);
    await swarmLoadConfig(swarmSelectedInst, swarmCfgAgent, runner, activeView !== 'swarm' || Boolean(swarmInspectedAgent));
  }
}

async function swarmCfgSetEnv() {
  if (!swarmCfgAgent || !swarmSelectedInst) return;
  const runner = swarmActiveCfgRunner();
  const kEl = document.getElementById('swQuickEnvK');
  const vEl = document.getElementById('swQuickEnvV');
  const k = (kEl && kEl.value || '').trim();
  const v = (vEl && vEl.value) || '';
  if (!k) { toast('Cl\u00e9 ENV requise', 'err', 2200); return; }
  const j = await postAction({action: 'swarm_update_config', instance_id: swarmSelectedInst, name: swarmCfgAgent, runner, env: {[k]: v}});
  if (j && j.ok) {
    if (kEl) kEl.value = '';
    if (vEl) vEl.value = '';
    toast(`Variable ${k} enregistr\u00e9e`, 'ok', 2200);
    await swarmLoadConfig(swarmSelectedInst, swarmCfgAgent, runner, activeView !== 'swarm' || Boolean(swarmInspectedAgent));
  }
}

async function swarmCfgSetSched() {
  if (!swarmCfgAgent || !swarmSelectedInst) return;
  const runner = swarmActiveCfgRunner();
  const every = (document.getElementById('swQuickSchedEvery')?.value || '').trim();
  const win = (document.getElementById('swQuickSchedWin')?.value || '').trim();
  const prompt = (document.getElementById('swQuickSchedPrompt')?.value || '').trim();
  if (!every || !prompt) { toast('Cycle (ex. 5m) et prompt requis', 'err', 2400); return; }
  const rawSettings = (swarmCfgData && swarmCfgData.files && swarmCfgData.files['settings.json']) || '{}';
  if (!(await swarmConfirmMaskedSettingsRewrite(rawSettings))) return;
  let doc = {};
  try { doc = JSON.parse(rawSettings); } catch (_) {}
  if (!doc || typeof doc !== 'object') doc = {};
  doc.schedule = win ? {every, window: win, prompt} : {every, prompt};
  const j = await postAction({action: 'swarm_update_config', instance_id: swarmSelectedInst, name: swarmCfgAgent, runner, file: 'settings.json', content: JSON.stringify(doc, null, 2)});
  if (j && j.ok) {
    toast(`T\u00e2che planifi\u00e9e (${every}) enregistr\u00e9e`, 'ok', 2400);
    await swarmLoadConfig(swarmSelectedInst, swarmCfgAgent, runner, activeView !== 'swarm' || Boolean(swarmInspectedAgent));
  }
}

async function swarmCfgClearSched() {
  if (!swarmCfgAgent || !swarmSelectedInst) return;
  const runner = swarmActiveCfgRunner();
  const rawSettings = (swarmCfgData && swarmCfgData.files && swarmCfgData.files['settings.json']) || '{}';
  if (!(await swarmConfirmMaskedSettingsRewrite(rawSettings))) return;
  let doc = {};
  try { doc = JSON.parse(rawSettings); } catch (_) {}
  if (!doc || typeof doc !== 'object') return;
  delete doc.schedule;
  const j = await postAction({action: 'swarm_update_config', instance_id: swarmSelectedInst, name: swarmCfgAgent, runner, file: 'settings.json', content: JSON.stringify(doc, null, 2)});
  if (j && j.ok) {
    toast('T\u00e2che planifi\u00e9e retir\u00e9e', 'ok', 2200);
    await swarmLoadConfig(swarmSelectedInst, swarmCfgAgent, runner, activeView !== 'swarm' || Boolean(swarmInspectedAgent));
  }
}

function swarmYamlQuote(raw) {
  const s = String(raw ?? '');
  return /^[A-Za-z0-9_.:/@-]+$/.test(s) ? s : JSON.stringify(s);
}

async function swarmInspectAgent(instId, name, runner, opts) {
  if (!name) return;
  if (!(await swarmConfirmDiscardCfg())) return;
  if (!(opts && opts.fromHistory)) {
    swarmPushNav();
  }
  const effInst = instId || swarmFindInstanceForAgent(name) || swarmSelectedInst;
  if (swarmCfgAgent.toLowerCase() !== name.toLowerCase() || (runner && swarmCfgRunner && swarmCfgRunner !== runner)) {
    swarmCfgData = null;
  }
  swarmInspectedAgent = {instId: effInst, name, runner: runner || ''};
  swarmPromptDirty = false;
  swarmSkillDirty = false;
  swarmCfgDirty = false;
  swarmMcpCustomOpen = false;
  swarmSkillAddOpen = false;
  if (activeView !== 'swarm') {
    openSwarmView('agents');
  } else {
    swarmTab = 'agents';
    renderSwarmView(false);
  }
  if (effInst) {
    await swarmLoadConfig(effInst, name, runner || '', true);
  }
}

async function swarmInspectClose() {
  if (!(await swarmConfirmDiscardCfg())) return;
  swarmPushNav();
  swarmInspectedAgent = null;
  swarmPromptDirty = false;
  swarmSkillDirty = false;
  swarmMcpCustomOpen = false;
  swarmSkillAddOpen = false;
  renderSwarmView(false);
}

async function swarmAgentBack() {
  if (!(await swarmConfirmDiscardCfg())) return;
  const curKey = swarmNavStateKey(swarmCaptureNavState());
  let prev = null;
  while (swarmNavHistory.length) {
    const cand = swarmNavHistory.pop();
    if (swarmNavStateKey(cand) !== curKey) {
      prev = cand;
      break;
    }
  }
  swarmCfgDirty = false;
  swarmPromptDirty = false;
  swarmSkillDirty = false;
  swarmMcpCustomOpen = false;
  swarmSkillAddOpen = false;
  if (!prev) {
    if (activeView === 'swarm' && swarmInspectedAgent) {
      swarmInspectedAgent = null;
      renderSwarmView(false);
    } else if (activeView === 'swarm') {
      swarmSetTab(swarmTab === 'agents' ? 'hive' : 'agents', { fromHistory: true });
    } else {
      openSwarmView('agents');
    }
    return;
  }
  if (prev.kind === 'agent') {
    swarmAgentTab = prev.agentTab || 'general';
    await swarmInspectAgent(prev.instId, prev.name, prev.runner, { fromHistory: true });
    return;
  }
  if (prev.kind === 'resident' && typeof select === 'function') {
    swarmAgentTab = prev.agentTab || 'general';
    select(prev.id, { fromHistory: true, detailTab: prev.detailTab });
    return;
  }
  if (prev.kind === 'swarm-tab') {
    swarmInspectedAgent = null;
    if (activeView !== 'swarm') {
      openSwarmView(prev.tab || 'agents');
    } else {
      swarmSetTab(prev.tab || 'agents', { fromHistory: true });
    }
  }
}

async function swarmSetAgentTab(tab, opts) {
  const next = tab || 'general';
  if (next === swarmAgentTab) return;
  if (!(await swarmConfirmDiscardCfg())) return;
  if (!(opts && opts.fromHistory)) {
    swarmPushNav();
  }
  swarmCfgDirty = false;
  swarmPromptDirty = false;
  swarmSkillDirty = false;
  swarmAgentTab = next;
  swarmRerenderActive(false);
}

function swarmPresetModel(model) {
  const inp = document.getElementById('swQuickModel');
  if (inp && model) {
    inp.value = model;
    inp.focus();
  }
}

function swarmPresetTok(targetId, val) {
  const inp = targetId ? document.getElementById(targetId) : null;
  if (inp && val != null) {
    inp.value = String(val);
    inp.focus();
  }
}

function swarmPresetEnv(key) {
  const kEl = document.getElementById('swQuickEnvK');
  const vEl = document.getElementById('swQuickEnvV');
  if (kEl && key) {
    kEl.value = key;
    if (vEl) vEl.focus();
  }
}

async function swarmCfgSetProvider() {
  if (!swarmCfgAgent || !swarmSelectedInst) return;
  const runner = swarmActiveCfgRunner();
  if (runner !== 'hermes') return;
  const provider = (document.getElementById('swHermesProvider')?.value || '').trim();
  const baseUrl = (document.getElementById('swHermesBaseUrl')?.value || '').trim();
  const rawYaml = String((swarmCfgData && swarmCfgData.files && swarmCfgData.files['settings.json']) || '');
  const newYaml = swarmUpdateHermesYamlSection(rawYaml, 'model', {
    provider: provider || null,
    base_url: baseUrl || null,
  });
  const j = await postAction({
    action: 'swarm_update_config',
    instance_id: swarmSelectedInst,
    name: swarmCfgAgent,
    runner,
    file: 'settings.json',
    content: newYaml,
  });
  if (j && j.ok) {
    toast('Fournisseur Hermes mis \u00e0 jour', 'ok', 2200);
    await swarmLoadConfig(swarmSelectedInst, swarmCfgAgent, runner, true);
  }
}

async function swarmCfgSetTokens() {
  if (!swarmCfgAgent || !swarmSelectedInst) return;
  const runner = swarmActiveCfgRunner();
  const ctxRaw = (document.getElementById('swTokCtx')?.value || '').trim();
  const maxRaw = (document.getElementById('swTokMax')?.value || '').trim();
  const thinkRaw = (document.getElementById('swTokThink')?.value || '').trim();

  if (runner === 'hermes') {
    const rawYaml = String((swarmCfgData && swarmCfgData.files && swarmCfgData.files['settings.json']) || '');
    const newYaml = swarmUpdateHermesYamlSection(rawYaml, 'model', {
      context_length: ctxRaw ? Number(ctxRaw) : null,
      max_tokens: maxRaw ? Number(maxRaw) : null,
    });
    const j = await postAction({
      action: 'swarm_update_config',
      instance_id: swarmSelectedInst,
      name: swarmCfgAgent,
      runner,
      file: 'settings.json',
      content: newYaml,
    });
    if (j && j.ok) {
      toast('Budget tokens Hermes enregistr\u00e9', 'ok', 2200);
      await swarmLoadConfig(swarmSelectedInst, swarmCfgAgent, runner, true);
    }
    return;
  }

  if (runner === 'claude') {
    const env = {
      CLAUDE_CODE_MAX_OUTPUT_TOKENS: maxRaw || '',
      MAX_THINKING_TOKENS: thinkRaw || '',
    };
    const j = await postAction({action: 'swarm_update_config', instance_id: swarmSelectedInst, name: swarmCfgAgent, runner, env});
    if (j && j.ok) {
      toast('Budget tokens Claude enregistr\u00e9', 'ok', 2200);
      await swarmLoadConfig(swarmSelectedInst, swarmCfgAgent, runner, true);
    }
    return;
  }

  const rawSettings = (swarmCfgData && swarmCfgData.files && swarmCfgData.files['settings.json']) || '{}';
  if (!(await swarmConfirmMaskedSettingsRewrite(rawSettings))) return;
  let doc = {};
  try { doc = JSON.parse(rawSettings); } catch (_) {}
  if (!doc || typeof doc !== 'object') doc = {};
  if (ctxRaw) doc.contextLength = Number(ctxRaw); else delete doc.contextLength;
  if (maxRaw) doc.maxTokens = Number(maxRaw); else delete doc.maxTokens;
  const j = await postAction({
    action: 'swarm_update_config',
    instance_id: swarmSelectedInst,
    name: swarmCfgAgent,
    runner,
    file: 'settings.json',
    content: JSON.stringify(doc, null, 2),
  });
  if (j && j.ok) {
    toast('Budget tokens enregistr\u00e9', 'ok', 2200);
    await swarmLoadConfig(swarmSelectedInst, swarmCfgAgent, runner, true);
  }
}

async function swarmCfgSetCompress() {
  if (!swarmCfgAgent || !swarmSelectedInst) return;
  const runner = swarmActiveCfgRunner();
  const enabled = Boolean(document.getElementById('swCompEnabled')?.checked);

  if (runner === 'hermes') {
    const thresh = (document.getElementById('swCompThresh')?.value || '').trim();
    const ratio = (document.getElementById('swCompRatio')?.value || '').trim();
    const protect = (document.getElementById('swCompProtect')?.value || '').trim();
    const threshTok = (document.getElementById('swCompThreshTok')?.value || '').trim();
    const sumModel = (document.getElementById('swCompModel')?.value || '').trim();
    const rawYaml = String((swarmCfgData && swarmCfgData.files && swarmCfgData.files['settings.json']) || '');
    const newYaml = swarmUpdateHermesYamlSection(rawYaml, 'compression', {
      enabled,
      threshold: thresh ? Number(thresh) : 0.5,
      target_ratio: ratio ? Number(ratio) : 0.2,
      protect_last_n: protect ? Number(protect) : 20,
      threshold_tokens: threshTok ? Number(threshTok) : null,
      summary_model: sumModel || null,
    });
    const j = await postAction({
      action: 'swarm_update_config',
      instance_id: swarmSelectedInst,
      name: swarmCfgAgent,
      runner,
      file: 'settings.json',
      content: newYaml,
    });
    if (j && j.ok) {
      toast('Compression Hermes enregistr\u00e9e', 'ok', 2200);
      await swarmLoadConfig(swarmSelectedInst, swarmCfgAgent, runner, true);
    }
    return;
  }

  if (runner === 'claude') {
    const rawThresh = (document.getElementById('swCompThresh')?.value || '').trim();
    const frac = rawThresh && Number.isFinite(Number(rawThresh))
      ? Math.min(0.95, Math.max(0.05, Number(rawThresh)))
      : 0.5;
    const pct = String(Math.round(frac * 100));
    const env = {
      DISABLE_AUTO_COMPACT: enabled ? '' : '1',
      CLAUDE_AUTOCOMPACT_PCT_OVERRIDE: pct,
    };
    const j = await postAction({action: 'swarm_update_config', instance_id: swarmSelectedInst, name: swarmCfgAgent, runner, env});
    if (j && j.ok) {
      toast(`Auto-compaction Claude mise \u00e0 jour (${pct}%)`, 'ok', 2200);
      await swarmLoadConfig(swarmSelectedInst, swarmCfgAgent, runner, true);
    }
    return;
  }

  const thresh = (document.getElementById('swCompThresh')?.value || '').trim();
  const frac = thresh && Number.isFinite(Number(thresh))
    ? Math.min(0.95, Math.max(0.05, Number(thresh)))
    : 0.5;
  const rawSettings = (swarmCfgData && swarmCfgData.files && swarmCfgData.files['settings.json']) || '{}';
  if (!(await swarmConfirmMaskedSettingsRewrite(rawSettings))) return;
  let doc = {};
  try { doc = JSON.parse(rawSettings); } catch (_) {}
  if (!doc || typeof doc !== 'object') doc = {};
  doc.compression = {enabled, threshold: Number(frac.toFixed(2))};
  const j = await postAction({
    action: 'swarm_update_config',
    instance_id: swarmSelectedInst,
    name: swarmCfgAgent,
    runner,
    file: 'settings.json',
    content: JSON.stringify(doc, null, 2),
  });
  if (j && j.ok) {
    toast(`Compression enregistr\u00e9e (${Math.round(frac * 100)}%)`, 'ok', 2200);
    await swarmLoadConfig(swarmSelectedInst, swarmCfgAgent, runner, true);
  }
}

async function swarmCfgResetCompress() {
  if (!swarmCfgAgent || !swarmSelectedInst) return;
  const enabledEl = document.getElementById('swCompEnabled');
  if (enabledEl) enabledEl.checked = true;
  const threshEl = document.getElementById('swCompThresh');
  if (threshEl) threshEl.value = '0.50';
  const ratioEl = document.getElementById('swCompRatio');
  if (ratioEl) ratioEl.value = '0.20';
  const protectEl = document.getElementById('swCompProtect');
  if (protectEl) protectEl.value = '20';
  const tokEl = document.getElementById('swCompThreshTok');
  if (tokEl) tokEl.value = '';
  const modEl = document.getElementById('swCompModel');
  if (modEl) modEl.value = '';
  await swarmCfgSetCompress();
}

async function swarmSavePrompt() {
  if (!swarmCfgAgent || !swarmSelectedInst) return;
  const runner = swarmActiveCfgRunner();
  const content = document.getElementById('swPromptEditor')?.value ?? '';
  const j = await postAction({
    action: 'swarm_update_config',
    instance_id: swarmSelectedInst,
    name: swarmCfgAgent,
    runner,
    file: 'prompt.md',
    content,
  });
  if (j && j.ok) {
    swarmPromptDirty = false;
    toast(`Prompt enregistr\u00e9 pour ${swarmCfgAgent}`, 'ok', 2400);
    await swarmLoadConfig(swarmSelectedInst, swarmCfgAgent, runner, true);
    await swarmRefresh(false);
  }
}

function swarmCopyPrompt() {
  const txt = document.getElementById('swPromptEditor')?.value
    ?? ((swarmCfgData && swarmCfgData.files && (swarmCfgData.files['prompt.md'] || swarmCfgData.files['SOUL.md'])) || '');
  copyText(txt);
  toast('Prompt copi\u00e9', 'ok', 1600);
}

function swarmRevertPrompt() {
  swarmPromptDirty = false;
  swarmRerenderActive(false);
}

async function swarmSaveSkill() {
  if (!swarmCfgAgent || !swarmSelectedInst) return;
  const runner = swarmActiveCfgRunner();
  const content = document.getElementById('swSkillEditor')?.value ?? '';
  const j = await postAction({
    action: 'swarm_update_config',
    instance_id: swarmSelectedInst,
    name: swarmCfgAgent,
    runner,
    file: 'skill.md',
    content,
  });
  if (j && j.ok) {
    swarmSkillDirty = false;
    toast(`skill.md enregistr\u00e9 pour ${swarmCfgAgent}`, 'ok', 2400);
    await swarmLoadConfig(swarmSelectedInst, swarmCfgAgent, runner, true);
  }
}

function swarmSkillAddToggle() {
  swarmSkillAddOpen = !swarmSkillAddOpen;
  swarmRerenderActive(false);
  if (swarmSkillAddOpen) {
    const inp = document.getElementById('swSkillNewName');
    if (inp) inp.focus();
  }
}

async function swarmSkillAddSubmit() {
  if (!swarmCfgAgent || !swarmSelectedInst) return;
  const title = (document.getElementById('swSkillNewName')?.value || '').trim();
  const body = (document.getElementById('swSkillNewBody')?.value || '').trim();
  if (!title) { toast('Nom du skill requis', 'err', 2200); return; }
  const cur = (document.getElementById('swSkillEditor')?.value ?? ((swarmCfgData && swarmCfgData.files && swarmCfgData.files['skill.md']) || '')).trimEnd();
  const block = `## ${title}\n\n${body || '(instructions du skill)'}`;
  const next = cur ? `${cur}\n\n${block}\n` : `${block}\n`;
  const runner = swarmActiveCfgRunner();
  const j = await postAction({
    action: 'swarm_update_config',
    instance_id: swarmSelectedInst,
    name: swarmCfgAgent,
    runner,
    file: 'skill.md',
    content: next,
  });
  if (j && j.ok) {
    swarmSkillAddOpen = false;
    swarmSkillDirty = false;
    toast(`Skill \u00ab ${title} \u00bb ajout\u00e9`, 'ok', 2400);
    await swarmLoadConfig(swarmSelectedInst, swarmCfgAgent, runner, true);
  }
}

function swarmMcpSearchChange() {
  const inp = document.getElementById('swMcpSearch');
  const wasFocused = document.activeElement === inp;
  const selStart = wasFocused && inp ? inp.selectionStart : null;
  const selEnd = wasFocused && inp ? inp.selectionEnd : null;
  if (inp) swarmMcpSearch = inp.value;
  swarmRerenderActive(false);
  if (wasFocused) {
    const inpAfter = document.getElementById('swMcpSearch');
    if (inpAfter) {
      inpAfter.focus();
      if (selStart != null && selEnd != null && typeof inpAfter.setSelectionRange === 'function') {
        try { inpAfter.setSelectionRange(selStart, selEnd); } catch (_) {}
      }
    }
  }
}

function swarmMcpCustomToggle() {
  swarmMcpCustomOpen = !swarmMcpCustomOpen;
  swarmRerenderActive(false);
  if (swarmMcpCustomOpen) {
    const inp = document.getElementById('swMcpCustomName');
    if (inp) inp.focus();
  }
}

function swarmMcpCustomTypeChange(el) {
  swarmMcpCustomType = (el && el.value === 'stdio') ? 'stdio' : 'http';
  swarmRerenderActive(false);
}

async function swarmAgentMcpWriteEntry(op, key, jsonSpec, hermesSpec, toastMsg) {
  if (!swarmCfgAgent || !swarmSelectedInst || !key) return;
  const activeRunner = swarmActiveCfgRunner();
  if (activeRunner === 'antigravity') {
    toast('Antigravity g\u00e8re ses serveurs MCP globalement dans agy CLI', 'err', 3000);
    return;
  }

  let ok = false;
  if (activeRunner === 'hermes') {
    const rawYaml = String((swarmCfgData && swarmCfgData.files && swarmCfgData.files['settings.json']) || '');
    const newYaml = swarmUpdateHermesMcpSingle(rawYaml, op, key, hermesSpec);
    const rY = await postAction({
      action: 'swarm_update_config',
      instance_id: swarmSelectedInst,
      name: swarmCfgAgent,
      runner: activeRunner,
      file: 'settings.json',
      content: newYaml,
    });
    ok = Boolean(rY && rY.ok);
  } else {
    let doc = {mcpServers: {}};
    try {
      const parsed = JSON.parse((swarmCfgData && swarmCfgData.files && swarmCfgData.files['.mcp.json']) || '{}');
      if (parsed && typeof parsed === 'object') doc = parsed;
    } catch (_) {}
    if (!doc.mcpServers || typeof doc.mcpServers !== 'object') doc.mcpServers = {};
    if (op === 'remove') {
      for (const existingKey of Object.keys(doc.mcpServers)) {
        if (existingKey.toLowerCase() === key.toLowerCase()) delete doc.mcpServers[existingKey];
      }
    } else if (jsonSpec) {
      doc.mcpServers[key] = jsonSpec;
    }
    const rM = await postAction({
      action: 'swarm_update_config',
      instance_id: swarmSelectedInst,
      name: swarmCfgAgent,
      runner: activeRunner,
      file: '.mcp.json',
      content: JSON.stringify(doc, null, 2),
    });
    ok = Boolean(rM && rM.ok);

    const rawSettings = (swarmCfgData && swarmCfgData.files && swarmCfgData.files['settings.json']) || '';
    if (ok && rawSettings && !swarmSettingsHasMaskedSecrets(rawSettings)) {
      try {
        const sDoc = JSON.parse(rawSettings);
        if (sDoc && typeof sDoc === 'object') {
          const prev = Array.isArray(sDoc.enabledMcpjsonServers) ? sDoc.enabledMcpjsonServers : [];
          if (op === 'remove') {
            sDoc.enabledMcpjsonServers = prev.filter(n => String(n).toLowerCase() !== key.toLowerCase());
          } else if (!prev.some(n => String(n).toLowerCase() === key.toLowerCase())) {
            sDoc.enabledMcpjsonServers = prev.concat([key]);
          }
          await postAction({
            action: 'swarm_update_config',
            instance_id: swarmSelectedInst,
            name: swarmCfgAgent,
            runner: activeRunner,
            file: 'settings.json',
            content: JSON.stringify(sDoc, null, 2),
          }, {quiet: true});
        }
      } catch (_) {}
    }
  }

  if (ok) {
    toast(toastMsg || 'Configuration MCP mise \u00e0 jour', 'ok', 2400);
    await swarmLoadConfig(swarmSelectedInst, swarmCfgAgent, activeRunner, true);
    await swarmRefresh(false);
  }
}

async function swarmAgentMcpAddSwarmAgent(key, instId) {
  const ag = swarmAgentMcpCandidates().find(a => a.key === key && a.instId === (instId || ''));
  const spec = ag && ag.spec;
  if (!spec || spec.reason) {
    toast((spec && spec.reason) || 'URL MCP de l\u2019agent Swarm introuvable (d\u00e9marrez-le en r\u00e9sident)', 'err', 3500);
    return;
  }
  await swarmAgentMcpWriteEntry('upsert', ag.key, spec.jsonSpec, spec.hermesSpec, `Agent Swarm \u00ab ${ag.name} \u00bb ajout\u00e9 (A2A)`);
}

/* Réécrit une entrée faite pour cette machine-ci avec l'adresse valable chez l'agent. */
async function swarmAgentMcpAdapt(key) {
  const files = (swarmCfgData && swarmCfgData.files) || {};
  const item = swarmParseMcpEntries(files, swarmActiveCfgRunner()).find(x => x.key === key);
  const spec = item && item.mismatch && item.mismatch.spec;
  if (!spec) { toast('Aucune adresse \u00e9quivalente sur la machine de l\u2019agent', 'err', 3000); return; }
  await swarmAgentMcpWriteEntry('upsert', key, spec.jsonSpec, spec.hermesSpec, `\u00ab ${key} \u00bb adapt\u00e9 \u00e0 ${swarmMachineName(swarmAgentMachine())}`);
}

async function swarmAgentMcpAddFromMcc(sid) {
  if (!sid) return;
  const s = (typeof byId === 'function' ? byId(sid) : null)
    || swarmMcpCandidates().find(t => t.id === sid);
  const spec = swarmBuildMccMcpSpec(s);
  if (!spec || spec.reason) {
    toast((spec && spec.reason) || 'Serveur MCP Control introuvable ou sans endpoint exploitable', 'err', 3500);
    return;
  }
  await swarmAgentMcpWriteEntry(
    'upsert',
    spec.key,
    spec.jsonSpec,
    spec.hermesSpec,
    `Serveur MCP \u00ab ${s.label || spec.key} \u00bb ajout\u00e9 (${spec.modeTag})`
  );
}

async function swarmAgentMcpAddGateway() {
  const spec = swarmGatewaySpec();
  if (spec.reason) { toast(spec.reason, 'err', 3500); return; }
  await swarmAgentMcpWriteEntry(
    'upsert',
    'mcp-control',
    spec.jsonSpec,
    spec.hermesSpec,
    'Passerelle MCP Control ajout\u00e9e'
  );
}

async function swarmAgentMcpAddCustom() {
  const name = (document.getElementById('swMcpCustomName')?.value || '').trim();
  const kind = (document.getElementById('swMcpCustomType')?.value || swarmMcpCustomType || 'http').trim();
  if (!name || !/^[A-Za-z0-9_.-]+$/.test(name)) {
    toast('Identifiant MCP invalide (attendu [A-Za-z0-9_.-])', 'err', 2800);
    return;
  }
  if (kind === 'stdio') {
    const cmd = (document.getElementById('swMcpCustomCmd')?.value || '').trim();
    const argsRaw = (document.getElementById('swMcpCustomArgs')?.value || '').trim();
    const envRaw = (document.getElementById('swMcpCustomEnv')?.value || '').trim();
    if (!cmd) { toast('Commande STDIO requise', 'err', 2400); return; }
    const args = splitArgs(argsRaw);
    const env = {};
    for (const line of envRaw.split(/\r?\n/)) {
      const t = line.trim();
      if (!t || !t.includes('=')) continue;
      const idx = t.indexOf('=');
      const ek = t.slice(0, idx).trim();
      const ev = t.slice(idx + 1).trim();
      if (ek) env[ek] = ev;
    }
    const jsonSpec = Object.keys(env).length ? {command: cmd, args, env} : {command: cmd, args};
    const hermesSpec = Object.keys(env).length ? {command: cmd, args, env} : {command: cmd, args};
    swarmMcpCustomOpen = false;
    await swarmAgentMcpWriteEntry('upsert', name, jsonSpec, hermesSpec, `Serveur MCP \u00ab ${name} \u00bb (stdio) ajout\u00e9`);
  } else {
    const url = (document.getElementById('swMcpCustomUrl')?.value || '').trim();
    if (!/^https?:\/\/\S+$/i.test(url)) {
      toast('URL HTTP(S) valide requise', 'err', 2600);
      return;
    }
    swarmMcpCustomOpen = false;
    await swarmAgentMcpWriteEntry('upsert', name, {type: 'http', url}, {url}, `Serveur MCP \u00ab ${name} \u00bb (http) ajout\u00e9`);
  }
}

async function swarmAgentMcpRemove(key) {
  if (!key) return;
  await swarmAgentMcpWriteEntry('remove', key, null, null, `Serveur MCP \u00ab ${key} \u00bb retir\u00e9`);
}

/* Pourquoi le harnais refuserait ce nom d'agent ; '' si le nom convient. */
function swarmHarnessNameIssue(name, runner) {
  if (runner === 'hermes' && !/^[a-z0-9][a-z0-9_-]{0,63}$/.test(name)) return 'exige un nom en minuscules';
  if (runner === 'autoclaw' && !/^[A-Za-z0-9_-]{2,40}$/.test(name)) return 'exige un nom de 2 \u00e0 40 caract\u00e8res';
  return '';
}

function swarmHarnessFile(files, name) {
  const raw = files && files[name];
  return typeof raw === 'string' && raw !== 'MISSING' ? raw : '';
}

/* Entr\u00e9es MCP d'un profil : {servers, lost}. Une entr\u00e9e dont un secret est masqu\u00e9 n'est pas recopiable. */
function swarmHarnessMcp(files, runner) {
  const servers = {};
  const lost = [];
  if (runner === 'hermes') {
    for (const e of swarmParseHermesMcpServers(swarmHarnessFile(files, 'settings.json'))) {
      if (!e.enabled || JSON.stringify(e).includes('***') || (!e.url && !e.command)) { lost.push(e.key); continue; }
      const spec = e.command ? {command: e.command, args: e.args} : {type: 'http', url: e.url};
      if (Object.keys(e.env || {}).length) spec.env = e.env;
      servers[e.key] = spec;
    }
    return {servers, lost};
  }
  const raw = swarmHarnessFile(files, '.mcp.json');
  if (!raw) return {servers, lost};
  let doc = null;
  try { doc = JSON.parse(raw); } catch (_) { return {servers, lost: ['.mcp.json illisible']}; }
  for (const [key, spec] of Object.entries((doc && doc.mcpServers) || {})) {
    if (!spec || typeof spec !== 'object' || JSON.stringify(spec).includes('***')) lost.push(key);
    else servers[key] = spec;
  }
  return {servers, lost};
}

/* Recopie serveurs MCP et planification sur le nouveau profil ; rend ce qui n'a pas pu suivre. */
async function swarmHarnessCarry(base, from, oldFiles, to, newFiles) {
  const lost = [];
  const put = async (file, content) => {
    const r = await postAction(Object.assign({action: 'swarm_update_config', runner: to, file, content}, base), {quiet: true});
    return Boolean(r && r.ok);
  };
  const mcp = swarmHarnessMcp(oldFiles, from);
  const names = Object.keys(mcp.servers);
  const lostMcp = mcp.lost.slice();
  let schedule = null;
  if (from !== 'hermes') {
    try { schedule = JSON.parse(swarmHarnessFile(oldFiles, 'settings.json') || '{}').schedule || null; } catch (_) {}
  }
  const settings = swarmHarnessFile(newFiles, 'settings.json');
  const masked = settings.includes('***');

  if (to === 'hermes') {
    let yaml = settings;
    let carried = 0;
    for (const key of names) {
      const spec = mcp.servers[key];
      if (masked || !settings || (spec.headers && Object.keys(spec.headers).length)) { lostMcp.push(key); continue; }
      yaml = swarmUpdateHermesMcpSingle(yaml, 'upsert', key, spec);
      carried++;
    }
    if (carried && !(await put('settings.json', yaml))) lostMcp.push(...names.filter(k => !lostMcp.includes(k)));
    if (schedule) lost.push('la t\u00e2che planifi\u00e9e');
  } else if (to === 'antigravity' || to === 'autoclaw') {
    lostMcp.push(...names);
  } else if (names.length) {
    const doc = {mcpServers: Object.assign({}, mcp.servers)};
    if (!(await put('.mcp.json', JSON.stringify(doc, null, 2)))) lostMcp.push(...names);
  }

  if (to !== 'hermes') {
    // R\u00e9\u00e9crire un settings.json aux secrets masqu\u00e9s les remplacerait par \u00ab *** \u00bb.
    let doc = null;
    if (!masked) { try { doc = JSON.parse(settings); } catch (_) {} }
    const canSchedule = to !== 'autoclaw';
    const enable = to === 'claude' && names.length > 0;
    let ok = false;
    if (doc && typeof doc === 'object' && ((schedule && canSchedule) || enable)) {
      if (schedule && canSchedule) doc.schedule = schedule;
      if (enable) doc.enabledMcpjsonServers = names;
      ok = await put('settings.json', JSON.stringify(doc, null, 2));
    }
    if (schedule && !(ok && canSchedule)) lost.push('la t\u00e2che planifi\u00e9e');
  }
  if (lostMcp.length) lost.unshift(`serveurs MCP : ${lostMcp.join(', ')}`);
  return lost;
}

/* Change le harnais d'un agent : le nouveau profil est cr\u00e9\u00e9 et v\u00e9rifi\u00e9 AVANT que l'ancien soit supprim\u00e9. */
async function swarmAgentChangeHarness(instId, name, curRunner) {
  const inst = instId || swarmSelectedInst;
  if (!inst || !name || !curRunner) { toast('Instance ou agent manquant', 'err', 2400); return; }
  if (!(await swarmConfirmDiscardCfg())) return;
  swarmCfgDirty = false;
  swarmPromptDirty = false;
  swarmSkillDirty = false;
  const profiles = swarmAllAgents().filter(a => a._instanceId === inst && (a.name || '').toLowerCase() === name.toLowerCase());
  const agent = profiles.find(a => a.runner === curRunner) || {};
  if (agent.running) { toast(`\u00ab ${name} \u00bb travaille : attends la fin de son tour`, 'err', 3200); return; }
  const free = SWARM_NATIVE_RUNNERS.filter(r => r !== curRunner && !profiles.some(a => a.runner === r));
  if (!free.length) { toast(`\u00ab ${name} \u00bb a d\u00e9j\u00e0 un profil sur chaque harnais`, 'err', 3200); return; }

  const res = await askConfirm({
    title: `Changer le harnais de \u00ab ${name} \u00bb`,
    msg: `L'agent garde son nom et quitte ${SWARM_RUNNER_META[curRunner] || curRunner}. Prompt, skill, serveurs MCP et t\u00e2che planifi\u00e9e sont repris quand le nouveau harnais les accepte.`,
    detail: curRunner === 'hermes'
      ? 'Le profil Hermes sera supprim\u00e9 en entier : m\u00e9moire, sessions, skills et cl\u00e9s du profil compris. La conversation repart de z\u00e9ro.'
      : 'Le profil actuel sera supprim\u00e9. La conversation, les variables ENV et le compte de l\'agent ne sont pas repris.',
    inputs: [
      {id: 'runner', type: 'select', label: 'Nouveau harnais', value: free.find(r => !swarmHarnessNameIssue(name, r)) || free[0],
        options: free.map(r => {
          const issue = swarmHarnessNameIssue(name, r);
          return {value: r, label: (SWARM_RUNNER_META[r] || r) + (issue ? ` \u2014 ${issue}` : '')};
        })},
      {id: 'model', label: 'Mod\u00e8le (vide = d\u00e9faut du harnais)', value: ''},
    ],
    okLabel: 'Changer',
    danger: true,
  });
  if (!res || typeof res !== 'object') return;
  const to = res.runner;
  if (!free.includes(to)) return;
  const issue = swarmHarnessNameIssue(name, to);
  if (issue) { toast(`${SWARM_RUNNER_META[to] || to} ${issue}`, 'err', 3200); return; }

  const base = {instance_id: inst, name};
  const refresh = async runner => {
    await load();
    await swarmRefresh(false);
    await swarmInspectAgent(inst, name, runner);
  };
  const old = await postAction(Object.assign({action: 'swarm_get_configs', runner: curRunner}, base));
  if (!old || !old.ok) return;
  const oldFiles = (old.data && old.data.files) || {};
  const prompt = swarmHarnessFile(oldFiles, 'prompt.md') || swarmHarnessFile(oldFiles, 'SOUL.md');
  if (!prompt.trim()) { toast('Prompt de l\'agent illisible : harnais inchang\u00e9', 'err', 3200); return; }

  const create = Object.assign({action: 'swarm_create_agent', runner: to, prompt, resident: false}, base);
  const skill = swarmHarnessFile(oldFiles, 'skill.md');
  if (skill.trim()) create.skill = skill;
  if (res.model) create.model = res.model;
  const made = await postAction(create);
  if (!made || !made.ok) return;

  const fresh = await postAction(Object.assign({action: 'swarm_get_configs', runner: to}, base));
  const newFiles = (fresh && fresh.ok && fresh.data && fresh.data.files) || {};
  const copied = swarmHarnessFile(newFiles, 'prompt.md') || swarmHarnessFile(newFiles, 'SOUL.md');
  if (copied.trim() !== prompt.trim()) {
    toast(`Prompt non retrouv\u00e9 sur ${to} : l'ancien profil ${curRunner} est conserv\u00e9`, 'err', 5000);
    await refresh(curRunner);
    return;
  }
  const lost = await swarmHarnessCarry(base, curRunner, oldFiles, to, newFiles);
  if (made.data && made.data.skillError) lost.push('skill.md');
  if (lost.length) {
    const go = await askConfirm({
      title: 'Tout n\'a pas pu \u00eatre repris',
      msg: `Le profil ${to} est pr\u00eat, sans : ${lost.join(' ; ')}.`,
      detail: `Supprimer quand m\u00eame l'ancien profil ${curRunner} ? Sinon, les deux profils restent.`,
      okLabel: 'Supprimer l\'ancien',
      cancelLabel: 'Garder les deux',
      danger: true,
    });
    if (!go) { await refresh(to); return; }
  }

  const del = await postAction(Object.assign({action: 'swarm_delete_agent', runner: curRunner}, base));
  const delErrors = (del && del.data && del.data.errors) || [];
  if (!del || !del.ok || delErrors.length) {
    toast(`Profil ${to} cr\u00e9\u00e9, mais l'ancien profil ${curRunner} n'a pas \u00e9t\u00e9 enti\u00e8rement supprim\u00e9`, 'err', 6000);
    await refresh(to);
    return;
  }
  // La suppression efface la classe m\u00e9moris\u00e9e sous ce nom : la reposer sur le nouveau profil.
  if (agent.class) {
    await postAction({action: 'swarm_set_agent_class', agent: name, class: agent.class, instance_id: inst, runner: to}, {quiet: true});
  }
  let note = '';
  if (agent.resident) {
    if (to === 'autoclaw') {
      note = ' Il n\'est plus r\u00e9sident : Zcode travaille dans sa fen\u00eatre.';
    } else {
      const st = await postAction(Object.assign({action: 'swarm_agent_start', runner: to, follow: true}, base));
      const url = st && st.ok && st.data && st.data.url;
      if (!st || !st.ok) note = ' Son red\u00e9marrage en r\u00e9sident a \u00e9chou\u00e9.';
      else if (url && agent.resident.url && url !== agent.resident.url) note = ` Nouvelle adresse MCP : ${url}`;
    }
  }
  toast(`\u00ab ${name} \u00bb tourne maintenant sur ${SWARM_RUNNER_META[to] || to}.${note}`, 'ok', note ? 7000 : 3200);
  await refresh(to);
}

