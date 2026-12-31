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

async function swarmAgentCloneHarness(instId, name, curRunner) {
  const effInst = instId || swarmSelectedInst;
  if (!effInst || !name) { toast('Instance ou agent manquant', 'err', 2400); return; }
  const targetRunner = SWARM_NATIVE_RUNNERS.find(r => r !== curRunner) || 'claude';
  const res = await askConfirm({
    title: `Dupliquer \u00ab ${name} \u00bb vers un autre harnais`,
    msg: `Cr\u00e9e une copie du prompt de cet agent sur un autre harnais natif.`,
    inputs: [
      {id: 'runner', label: 'Harnais cible (claude | hermes | antigravity | autoclaw)', value: targetRunner},
      {id: 'newName', label: 'Nom du nouvel agent', value: targetRunner === 'hermes' ? `${name.toLowerCase()}_${targetRunner}` : `${name}_${targetRunner}`},
    ],
    okLabel: 'Dupliquer',
  });
  if (!res || typeof res !== 'object') return;
  const rTarget = (res.runner || '').trim().toLowerCase();
  const newName = (res.newName || '').trim();
  if (!SWARM_NATIVE_RUNNERS.includes(rTarget)) {
    toast('Harnais cible invalide (claude, hermes, antigravity ou autoclaw)', 'err', 3000);
    return;
  }
  if (!newName) { toast('Nom du nouvel agent requis', 'err', 2400); return; }
  if (rTarget === 'hermes' && !/^[a-z0-9][a-z0-9_-]{0,63}$/.test(newName)) {
    toast('Hermes exige un identifiant en minuscules [a-z0-9_-]', 'err', 3200);
    return;
  }
  if (rTarget === 'autoclaw' && !/^[A-Za-z0-9_-]{2,40}$/.test(newName)) {
    toast('Zcode exige un identifiant de 2 \u00e0 40 caract\u00e8res [A-Za-z0-9_-]', 'err', 3200);
    return;
  }
  const filesMap = (swarmCfgData && swarmCfgData.files) || {};
  const prompt = String(filesMap['prompt.md'] || filesMap['SOUL.md'] || '').trim() || `Agent ${newName}`;
  const model = swarmExtractAgentModel(filesMap, curRunner || 'claude', null, null).model;
  const payload = {
    action: 'swarm_create_agent',
    instance_id: effInst,
    name: newName,
    runner: rTarget,
    prompt,
    resident: false,
  };
  if (model && rTarget === curRunner) payload.model = model;
  const j = await postAction(payload);
  if (j && j.ok) {
    toast(`Agent \u00ab ${newName} \u00bb cr\u00e9\u00e9 sur ${rTarget}`, 'ok', 2800);
    await swarmRefresh(false);
    await swarmInspectAgent(effInst, newName, rTarget);
  }
}

