function swarmAntigravityModels() {
  const agy = swarmData && swarmData.antigravity;
  if (agy && Array.isArray(agy.models) && agy.models.length) return agy.models;
  return SWARM_AGY_FALLBACK_MODELS;
}

function swarmOpencodeModels() {
  const oc = swarmData && swarmData.opencode;
  if (oc && Array.isArray(oc.models) && oc.models.length) return oc.models;
  return [];
}

function swarmAgyTierLabel(tier) {
  if (tier === 'eco') return '\u00e9co cr\u00e9dits';
  if (tier === 'high') return 'raisonnement \u00e9lev\u00e9';
  if (tier === 'orchestrator') return 'orchestrateur';
  return '\u00e9quilibr\u00e9';
}

function swarmAgyAuthLabel(mode) {
  if (mode === 'both') return 'Compte Google + Cl\u00e9 API / ADC';
  if (mode === 'google_account') return 'Compte Google (OAuth agy)';
  if (mode === 'api_key') return 'Cl\u00e9 API (GEMINI_API_KEY)';
  if (mode === 'adc') return 'Vertex AI / ADC';
  return 'Non authentifi\u00e9';
}

const SWARM_HERMES_MODELS = [
  'MiniMax-M4',
  'MiniMax-M3.1-Flash',
  'MiniMax-M3',
  'deepseek-flash',
  'deepseek-v4-flash',
  'deepseek-v4-pro',
  'glm-5.4',
  'glm-5.4-flash',
];

const SWARM_HERMES_PROVIDERS = [
  'zai',
  'deepseek',
  'minimax-cn',
  'minimax',
  'openai-api',
  'openai-codex',
  'openrouter',
  'anthropic',
  'kimi-coding',
  'opencode-zen',
  'qwen-oauth',
  'nous',
  'gemini',
  'xai',
];

const SWARM_CLAUDE_AUTH_MODES = [
  ['auto', 'auto (API sinon OAuth)'],
  ['account', 'account (compte Claude OAuth)'],
  ['token', 'token (cl\u00e9 / jeton API)'],
];

function swarmHermesModels() {
  const seen = new Set();
  const out = [];
  const add = (id) => {
    const m = String(id || '').trim();
    if (!m) return;
    if (!seen.has(m)) {
      seen.add(m);
      out.push(m);
    }
  };
  if (Array.isArray(SWARM_HERMES_MODELS)) SWARM_HERMES_MODELS.forEach(add);
  const hm = swarmHarnessMetaFor('hermes');
  if (hm && Array.isArray(hm.profiles)) {
    hm.profiles.forEach(p => add(p && p.model));
  }
  return out;
}

const SWARM_AUTOCLAW_MODES = [
  ['yolo', 'yolo (autonome)'],
  ['build', 'build (\u00e9dition + commandes)'],
  ['edit', 'edit (\u00e9dition fichiers)'],
  ['plan', 'plan (lecture seule)'],
  ['guarded', 'guarded (strict)'],
];

const SWARM_AUTOCLAW_FALLBACK_MODELS = [
  {id: 'zai_auto', label: 'Auto', credit: 'Low'},
  {id: 'zai_auto-fast', label: 'Auto-Fast', credit: 'Medium'},
  {id: 'zaicoding_glm-5.3', label: 'GLM-5.3', credit: 'High'},
  {id: 'zai_glm-5.3-flash', label: 'GLM-5.3-Flash', credit: 'Low'},
  {id: 'zai_glm-5.3-flashx-legal', label: 'GLM-5.3-FlashX-Legal', credit: 'Medium'},
  {id: 'zai_glm-x-preview', label: 'GLM-X-Preview', credit: 'High'},
  {id: 'zai_glm-5.4', label: 'GLM-5.4', credit: 'High'},
];

function swarmAutoclawMeta() {
  const base = (swarmData && swarmData.autoclaw) || {};
  if (!swarmAutoclawLive) return base;
  return Object.assign({}, base, swarmAutoclawLive);
}

function swarmAutoclawProfiles() {
  const meta = swarmAutoclawMeta();
  return Array.isArray(meta.profiles) ? meta.profiles : [];
}

function swarmAutoclawModels() {
  const meta = swarmAutoclawMeta();
  if (Array.isArray(meta.models) && meta.models.length) return meta.models;
  return SWARM_AUTOCLAW_FALLBACK_MODELS;
}

function swarmAutoclawProfileFor(name) {
  if (!name) return null;
  const low = String(name).toLowerCase();
  return swarmAutoclawProfiles().find(p => String(p.name || '').toLowerCase() === low) || null;
}

function swarmAutoclawAccountLabel(p) {
  if (!p) return '';
  if (typeof p.account === 'string') return p.account;
  if (p.account && typeof p.account === 'object') {
    return p.account.email || p.account.displayName || p.account.key || '';
  }
  return '';
}

function swarmAutoclawIsRunning(p) {
  if (!p) return false;
  if (typeof p.running === 'boolean') return p.running;
  if (p.instance && p.instance.running) return true;
  if (Array.isArray(p.pids) && p.pids.length > 0) return true;
  return false;
}

function swarmDefaultNewRunner(agents) {
  if (swarmNewRunner) return swarmNewRunner;
  if (agents.length && !agents.some(a => a.runner === 'claude')) {
    return agents[0].runner || 'hermes';
  }
  return 'claude';
}

function swarmInstScopeLabel(inst) {
  if (!inst) return 'aucune instance UP';
  if (inst.via_ssh) return `${inst.label} (SSH ${inst.host || 'distant'})`;
  return `${inst.label} (local)`;
}

function renderSwarmCreateStudio(activeUpInst, upInsts, agents, totalAgentsCount) {
  const canClose = (totalAgentsCount != null ? totalAgentsCount > 0 : agents.length > 0) || swarmCreateOpen;
  const defNewRunner = swarmDefaultNewRunner(agents);
  const templates = (activeUpInst && activeUpInst.templates) || [];
  const selTpl = swarmNewTemplate ? templates.find(t => t.name === swarmNewTemplate) : null;
  const clsOpts = SWARM_CLASSES.map(([id, lbl]) =>
    `<option value="${esc(id)}"${swarmNewClass === id ? ' selected' : ''}>${esc(lbl)}</option>`
  ).join('');

  const runnerCounts = {hermes: 0, antigravity: 0, autoclaw: 0, claude: 0, opencode: 0, grokbot: 0};
  agents.forEach(a => {
    const r = a.runner || 'claude';
    runnerCounts[r] = (runnerCounts[r] || 0) + 1;
  });

  const isRemoteSsh = Boolean(activeUpInst && activeUpInst.via_ssh);
  const hermesMeta = swarmHarnessMetaFor('hermes');
  const claudeMeta = swarmHarnessMetaFor('claude');
  const agyMeta = (swarmData && swarmData.antigravity) || {};
  const acMeta = swarmAutoclawMeta();
  const ocMeta = swarmHarnessMetaFor('opencode');
  const gbMeta = swarmHarnessMetaFor('grokbot');
  const acProfiles = isRemoteSsh ? [] : swarmAutoclawProfiles();

  const hermesAgentNames = agents.filter(a => a.runner === 'hermes').map(a => a.name);
  const localHermesProfNames = (!isRemoteSsh && Array.isArray(hermesMeta.profiles))
    ? hermesMeta.profiles.filter(p => p && !p.is_default && p.name).map(p => p.name)
    : [];
  const hermesProfiles = [...new Set(hermesAgentNames.concat(localHermesProfNames))];
  const agyProfiles = agents.filter(a => a.runner === 'antigravity').map(a => a.name);
  const claudeProfiles = agents.filter(a => a.runner === 'claude').map(a => `agents/${a.name}/.claude/settings.json`);
  const cloneCandidates = defNewRunner === 'hermes'
    ? hermesProfiles
    : (defNewRunner === 'antigravity'
        ? agyProfiles.concat(claudeProfiles)
        : (defNewRunner === 'claude' ? claudeProfiles : []));

  const agyModels = swarmAntigravityModels();
  const acModels = swarmAutoclawModels();
  const ocModels = swarmOpencodeModels();
  const modelPresets = defNewRunner === 'hermes'
    ? swarmHermesModels().map(id => ({id, label: ''}))
    : (defNewRunner === 'antigravity'
        ? agyModels.map(m => ({
            id: m.id,
            label: `${m.label || m.id} \u00b7 ${swarmAgyTierLabel(m.tier)}`,
          }))
        : (defNewRunner === 'autoclaw'
            ? acModels.map(m => ({
                id: m.id,
                label: `${m.label || m.name || m.id}${m.credit ? ' \u00b7 ' + m.credit : ''}`,
              }))
            : (defNewRunner === 'opencode'
                ? ocModels.map(m => ({
                    id: m.id,
                    label: `${m.name || m.id}${m.free ? ' \u00b7 GRATUIT' : ''}`,
                  }))
                : ['sonnet', 'opus', 'haiku'].map(id => ({id, label: ''})))));
  const modelDatalist = `<datalist id="swModelPresets">${modelPresets.map(m => `<option value="${esc(m.id)}">${m.label ? esc(m.label) : ''}</option>`).join('')}</datalist>`;
  const cloneDatalist = `<datalist id="swClonePresets">${cloneCandidates.map(n => `<option value="${esc(n)}"></option>`).join('')}</datalist>`;
  const hermesProviderDatalist = defNewRunner === 'hermes'
    ? `<datalist id="swHermesProviders">${SWARM_HERMES_PROVIDERS.map(p => `<option value="${esc(p)}"></option>`).join('')}</datalist>`
    : '';
  const acProfileDatalist = defNewRunner === 'autoclaw'
    ? `<datalist id="swAcProfilePresets">${acProfiles.map(p => `<option value="${esc(p.name)}">${esc(swarmAutoclawAccountLabel(p) || 'profil Zcode')}</option>`).join('')}</datalist>`
    : '';

  const tplCards = [`<button type="button" class="sw-tpl-card ${!swarmNewTemplate ? 'is-sel' : ''}" data-act="swarm-pick-tpl" data-tpl="" aria-pressed="${!swarmNewTemplate ? 'true' : 'false'}">
      <span class="sw-tpl-ico">${swarmIconSvg('ic-hornet', swarmNewClass || 'custom', 'resident', swarmNewClass || 'custom')}</span>
      <span class="sw-tpl-txt">
        <span class="sw-tpl-nm">Sur mesure</span>
        <span class="sw-tpl-desc">Prompt syst&egrave;me libre et configuration personnalis&eacute;e</span>
      </span>
    </button>`].concat(templates.map(t => {
      const isSel = swarmNewTemplate === t.name;
      const tCls = t.class || t.name;
      return `<button type="button" class="sw-tpl-card ${isSel ? 'is-sel' : ''}" data-act="swarm-pick-tpl" data-tpl="${esc(t.name)}" aria-pressed="${isSel ? 'true' : 'false'}">
        <span class="sw-tpl-ico">${swarmIconSvg('ic-hornet', tCls, 'resident', t.class || '')}</span>
        <span class="sw-tpl-txt">
          <span class="sw-tpl-nm">${esc(t.name)}${t.source === 'workspace' ? ' <span class="d-meta-pill">ws</span>' : ''}</span>
          <span class="sw-tpl-desc">${esc(t.description || 'Mod\u00e8le officiel Swarm-control')}</span>
        </span>
      </button>`;
    })).join('');

  const tplDialect = selTpl ? (selTpl.class === 'whatsapp' ? 'whatsapp' : selTpl.class === 'custom' ? 'raw' : 'discord') : 'discord';
  const tplSched = selTpl && selTpl.defaults && selTpl.defaults.schedule
    ? `${selTpl.defaults.schedule.every || ''}${selTpl.defaults.schedule.window ? ' (' + selTpl.defaults.schedule.window + ')' : ''}`
    : '';
  const tplHintHtml = selTpl ? `<div class="sw-tpl-hint">
    <span><b>${esc(selTpl.name)}</b> &mdash; ${esc(selTpl.description || '')}</span>
    ${(selTpl.defaults && selTpl.defaults.executable) ? `<span class="d-meta-pill">Binaire compil&eacute;</span>` : ''}
    ${(selTpl.requiredVars && selTpl.requiredVars.length) ? `<span class="d-meta-pill">Variables requises : ${esc(selTpl.requiredVars.join(', '))}</span>` : ''}
    ${(selTpl.expectedMcpServers && selTpl.expectedMcpServers.length) ? `<span class="d-meta-pill">MCP attendus : ${esc(selTpl.expectedMcpServers.join(', '))}</span>` : ''}
    ${(selTpl.defaults && selTpl.defaults.bridgePort) ? `<span class="d-meta-pill">Bridge :${esc(String(selTpl.defaults.bridgePort))} (${esc(tplDialect)})</span>` : ''}
    ${tplSched ? `<span class="d-meta-pill">Planifi&eacute; : ${esc(tplSched)}</span>` : ''}
  </div>` : '';

  const runnerVerBadge = (meta, absentLabel) => {
    if (!meta || Object.keys(meta).length === 0) return '';
    if (meta.installed === false) return `<span class="tag sw-off">${esc(absentLabel || 'absent')}</span>`;
    if (meta.update_available) {
      return `<span class="tag sw-busy" title="Mise \u00e0 jour v${esc(meta.latest_version || '')} disponible">${meta.version ? 'v' + esc(meta.version) + ' ' : ''}&uarr;</span>`;
    }
    return meta.version ? `<span class="d-meta-pill">v${esc(meta.version)}</span>` : '';
  };

  const runnerDefs = [
    {
      id: 'hermes',
      title: 'Hermes',
      badge: `${runnerVerBadge(hermesMeta, 'CLI absent')}${runnerCounts.hermes ? `<span class="tag sw-idle">${esc(String(runnerCounts.hermes))} configur&eacute;${runnerCounts.hermes > 1 ? 's' : ''}</span>` : (!hermesMeta.version && hermesMeta.installed !== false ? '<span class="d-meta-pill">profil YAML</span>' : '')}`,
      sub: 'Profil isol\u00e9 Hermes (SOUL.md, config.yaml, auth pool, clonage 1-clic)',
    },
    {
      id: 'antigravity',
      title: 'Antigravity',
      badge: `${runnerVerBadge(agyMeta, 'CLI absent')}${runnerCounts.antigravity ? `<span class="tag sw-idle">${esc(String(runnerCounts.antigravity))} configur&eacute;${runnerCounts.antigravity > 1 ? 's' : ''}</span>` : (!agyMeta.version && agyMeta.installed !== false ? '<span class="tag swarm-res">CLI pr\u00eat</span>' : '')}`,
      sub: 'Ex\u00e9cution locale via agy CLI (compte Google / cr\u00e9dits IA, profil isol\u00e9, SKILL.md)',
    },
    {
      id: 'autoclaw',
      title: 'Zcode',
      badge: `${runnerVerBadge(acMeta, 'App absente')}${runnerCounts.autoclaw ? `<span class="tag sw-idle">${esc(String(runnerCounts.autoclaw))} configur&eacute;${runnerCounts.autoclaw > 1 ? 's' : ''}</span>` : (acProfiles.length ? `<span class="tag swarm-res">${esc(String(acProfiles.length))} profils</span>` : '')}`,
      sub: 'Harnais multi-profils Z.AI (1 profil = 1 compte, tours headless zcode, fen\u00eatre d\u00e9di\u00e9e)',
    },
    {
      id: 'claude',
      title: 'Claude Code',
      badge: `${runnerVerBadge(claudeMeta, 'CLI absent')}${runnerCounts.claude ? `<span class="tag sw-idle">${esc(String(runnerCounts.claude))} configur&eacute;${runnerCounts.claude > 1 ? 's' : ''}</span>` : (!claudeMeta.version && claudeMeta.installed !== false ? '<span class="d-meta-pill">cl&eacute; API</span>' : '')}`,
      sub: 'Claude CLI avec settings.json, .mcp.json et ANTHROPIC_AUTH_TOKEN',
    },
    {
      id: 'opencode',
      title: 'OpenCode',
      badge: `${runnerVerBadge(ocMeta, 'CLI absent')}${runnerCounts.opencode ? `<span class="tag sw-idle">${esc(String(runnerCounts.opencode))} configur&eacute;${runnerCounts.opencode > 1 ? 's' : ''}</span>` : (ocMeta.free_count ? `<span class="tag swarm-res">${esc(String(ocMeta.free_count))} gratuits</span>` : '')}`,
      sub: 'OpenCode CLI (.opencode/, MCP via OPENCODE_CONFIG_CONTENT, mod\u00e8les gratuits & fallback)',
    },
    {
      id: 'grokbot',
      title: 'Grokbot',
      badge: `${runnerVerBadge(gbMeta, 'CLI absent')}${runnerCounts.grokbot ? `<span class="tag sw-idle">${esc(String(runnerCounts.grokbot))} configur&eacute;${runnerCounts.grokbot > 1 ? 's' : ''}</span>` : (gbMeta.has_api_key ? '<span class="tag swarm-res">XAI_API_KEY</span>' : '')}`,
      sub: 'Grokbot CLI xAI (.grokbot/, --output-format json, --resume, MCP & fallback)',
    },
  ];
  const runnerCards = runnerDefs.map(r => {
    const isSel = defNewRunner === r.id;
    return `<button type="button" class="sw-runner-card ${isSel ? 'is-sel' : ''}" data-act="swarm-pick-runner" data-runner="${esc(r.id)}" aria-pressed="${isSel ? 'true' : 'false'}">
      <span class="sw-runner-top"><span class="sw-runner-nm">${swarmRunnerIcon(r.id, 'lg')}<span>${esc(r.title)}</span></span><span class="sw-runner-badges">${r.badge}</span></span>
      <span class="sw-runner-sub">${esc(r.sub)}</span>
    </button>`;
  }).join('');

  const cloneLabel = defNewRunner === 'hermes' ? 'Cloner un profil Hermes' : 'Copier env (copyEnvFrom)';
  const cloneHint = defNewRunner === 'hermes'
    ? (hermesProfiles.length ? `${hermesProfiles.length} profil${plS(hermesProfiles.length)}` : 'optionnel')
    : 'optionnel';
  const clonePlaceholder = defNewRunner === 'hermes'
    ? (hermesProfiles[0] ? `ex. ${hermesProfiles[0]}` : 'ex. explorateur (profil existant)')
    : (defNewRunner === 'claude'
        ? (claudeProfiles[0] ? `ex. ${claudeProfiles[0]}` : 'settings.json source')
        : 'Agent source ou settings.json');

  const agyBannerHtml = defNewRunner === 'antigravity' ? `<div class="sw-agy-banner">
    <div class="sw-agy-banner-l">
      <span class="tag ${agyMeta.auth_mode === 'unconfigured' ? 'sw-off' : 'sw-idle'}">${esc(swarmAgyAuthLabel(agyMeta.auth_mode))}</span>
      ${agyMeta.version ? `<span class="d-meta-pill">agy v${esc(agyMeta.version)}</span>` : ''}
      <span class="d-meta-pill">${esc(String(agyModels.length))} mod&egrave;le${plS(agyModels.length)}${agyMeta.models_live ? ' (live)' : (agyMeta.probing ? ' (sync\u2026)' : '')}</span>
      ${(agyMeta.global_skills && agyMeta.global_skills.length) ? `<span class="d-meta-pill" title="${esc(agyMeta.global_skills.join(', '))}">${esc(String(agyMeta.global_skills.length))} skill${plS(agyMeta.global_skills.length)} glob${Number(agyMeta.global_skills.length) > 1 ? 'aux' : 'al'}</span>` : ''}
      <button type="button" data-act="swarm-agy-refresh">Actualiser mod&egrave;les</button>
    </div>
    <span class="sw-lbl-hint">Mod&egrave;les &amp; cr&eacute;dits : <code>gemini-4-neon-medium</code> (&eacute;quilibr&eacute;), <code>-low</code> / <code>carbon</code> (&eacute;co), <code>orchestrator</code> / <code>claude-5.5</code></span>
  </div>` : '';

  const ocExtraFieldsHtml = defNewRunner === 'opencode' ? `<div class="sw-field">
      <div class="sw-studio-grid">
        <div class="sw-field">
          <label for="swNewOcVariant"><span>Variante raisonnement</span><span class="sw-lbl-hint">--variant</span></label>
          <select id="swNewOcVariant">
            <option value="">D&eacute;faut du mod&egrave;le</option>
            ${['minimal', 'low', 'medium', 'high', 'max', 'xhigh'].map(v => `<option value="${v}">${v}</option>`).join('')}
          </select>
        </div>
        <div class="sw-field">
          <label for="swNewOcAgent"><span>Agent OpenCode</span><span class="sw-lbl-hint">--agent (opt.)</span></label>
          <input id="swNewOcAgent" placeholder="ex. build, plan">
        </div>
        <div class="sw-field">
          <label for="swNewOcFallback"><span>Mod&egrave;les fallback (anti-429)</span><span class="sw-lbl-hint">virgules</span></label>
          <input id="swNewOcFallback" placeholder="ex. opencode/kimi-k2.5-free, opencode/x-preview-f-free">
        </div>
        <div class="sw-field">
          <label for="swNewOcAttach"><span>Serveur OpenCode (--attach)</span><span class="sw-lbl-hint">optionnel</span></label>
          <input id="swNewOcAttach" placeholder="ex. http://127.0.0.1:4096">
        </div>
      </div>
      <div class="sw-agy-flags">
        <label class="sw-check"><input type="checkbox" id="swNewOcAutoApprove" checked><span>Auto-approuver les outils en mode headless (<code>permission: allow</code>)</span></label>
      </div>
    </div>` : '';

  const agyExtraFieldsHtml = defNewRunner === 'antigravity' ? `<div class="sw-field">
            <label for="swNewAgyEffort"><span>Effort (cr&eacute;dits)</span><span class="sw-lbl-hint">--effort</span></label>
            <select id="swNewAgyEffort">
              <option value="">D&eacute;faut du mod&egrave;le</option>
              ${SWARM_AGY_EFFORTS.map(([id, lbl]) => `<option value="${esc(id)}">${esc(lbl)}</option>`).join('')}
            </select>
          </div>
          <div class="sw-field">
            <label for="swNewAgyMode"><span>Mode d'ex&eacute;cution</span><span class="sw-lbl-hint">--mode</span></label>
            <select id="swNewAgyMode">
              <option value="">D&eacute;faut CLI</option>
              ${SWARM_AGY_MODES.map(([id, lbl]) => `<option value="${esc(id)}">${esc(lbl)}</option>`).join('')}
            </select>
          </div>
          <div class="sw-field">
            <label for="swNewAgyAccount"><span>Profil (<code>AGY_ACCOUNT</code>)</span><span class="sw-lbl-hint">optionnel</span></label>
            <input id="swNewAgyAccount" placeholder="compte d\u00e9faut ou profil" autocomplete="off">
          </div>
          <div class="sw-field">
            <label for="swNewAgyProject"><span>Projet Antigravity</span><span class="sw-lbl-hint">--project</span></label>
            <input id="swNewAgyProject" placeholder="ID ou nom de projet (opt.)" autocomplete="off">
          </div>
          <div class="sw-field">
            <label for="swNewAgyAgent"><span>Agent natif agy</span><span class="sw-lbl-hint">--agent</span></label>
            <input id="swNewAgyAgent" placeholder="d\u00e9finition agy agents (opt.)" autocomplete="off">
          </div>
          <div class="sw-field">
            <label for="swNewAgyPrintTimeout"><span>D&eacute;lai par tour</span><span class="sw-lbl-hint">--print-timeout</span></label>
            <input id="swNewAgyPrintTimeout" placeholder="ex. 5m, 120s (0 = illimit\u00e9)" autocomplete="off">
          </div>
          <div class="sw-field">
            <label for="swNewAgyAddDirs"><span>Dossiers suppl&eacute;mentaires</span><span class="sw-lbl-hint">--add-dir (virgules)</span></label>
            <input id="swNewAgyAddDirs" placeholder="ex. ../docs, ../shared (opt.)" autocomplete="off">
          </div>
          <div class="sw-field sw-agy-flags-wrap">
            <div class="sw-field-lbl"><span>Drapeaux CLI Antigravity</span><span class="sw-lbl-hint">agy 1.5+</span></div>
            <div class="sw-agy-flags">
              <label class="sw-agy-chk" for="swNewAgySkipPerms"><input type="checkbox" id="swNewAgySkipPerms" checked><span>Auto-approuver outils (<code>--dangerously-skip-permissions</code>)</span></label>
              <label class="sw-agy-chk" for="swNewAgySandbox"><input type="checkbox" id="swNewAgySandbox"><span>Sandbox terminal (<code>--sandbox</code>)</span></label>
              <label class="sw-agy-chk" for="swNewAgyDisableSlash"><input type="checkbox" id="swNewAgyDisableSlash"><span>D&eacute;sactiver slash/skills (<code>--disable-slash-commands</code>)</span></label>
              <label class="sw-agy-chk" for="swNewAgyRemoteAgent"><input type="checkbox" id="swNewAgyRemoteAgent"><span>Agent distant (<code>--remote-agent</code>)</span></label>
              <label class="sw-agy-chk" for="swNewAgyRemoteControl"><input type="checkbox" id="swNewAgyRemoteControl"><span>Remote control (<code>--remote-control</code>)</span></label>
            </div>
          </div>` : '';

  const acBannerHtml = defNewRunner === 'autoclaw' ? `<div class="sw-ac-banner">
    <div class="sw-ac-banner-l">
      <span title="${esc(acMeta.installHint || '')}" class="tag ${acMeta.installed === false ? 'sw-off' : 'sw-idle'}">${acMeta.installed === false ? 'Zcode absent' : ('Zcode' + (acMeta.version ? ' v' + esc(acMeta.version) : ' d\u00e9tect\u00e9'))}</span>
      <span class="tag ${acMeta.engineInstalled === false ? 'sw-off' : 'swarm-res'}">${acMeta.engineInstalled === false ? 'zcode absent' : 'zcode headless pr\u00eat'}</span>
      <span class="d-meta-pill">${esc(String(acProfiles.length))} profil${plS(acProfiles.length)}</span>
      <span class="d-meta-pill">${esc(String(acMeta.connected || 0))} connect&eacute;${plS(acMeta.connected || 0)}</span>
      <span class="d-meta-pill">${esc(String(acMeta.running || 0))} fen&ecirc;tre${plS(acMeta.running || 0)}</span>
      <span class="d-meta-pill">${esc(String(acModels.length))} mod&egrave;le${plS(acModels.length)}</span>
      <button type="button" data-act="swarm-open-harness" data-harness="autoclaw">G&eacute;rer profils &amp; comptes</button>
    </div>
    <span class="sw-lbl-hint">Saisissez le nom d'un profil existant pour l'adopter, ou un nouveau nom pour cr&eacute;er son dossier</span>
  </div>` : '';

  const acExtraFieldsHtml = defNewRunner === 'autoclaw' ? `<div class="sw-field">
            <label for="swNewAcMode"><span>Permission (<code>--mode</code>)</span><span class="sw-lbl-hint">zcode</span></label>
            <select id="swNewAcMode">
              ${SWARM_AUTOCLAW_MODES.map(([id, lbl]) => `<option value="${esc(id)}"${id === 'yolo' ? ' selected' : ''}>${esc(lbl)}</option>`).join('')}
            </select>
          </div>` : '';

  const claudeExtraFieldsHtml = defNewRunner === 'claude' ? `<div class="sw-field">
            <label for="swNewClaudeAuthMode"><span>Auth Claude (<code>authMode</code>)</span><span class="sw-lbl-hint">auto / OAuth / token</span></label>
            <select id="swNewClaudeAuthMode">
              ${SWARM_CLAUDE_AUTH_MODES.map(([id, lbl]) => `<option value="${esc(id)}">${esc(lbl)}</option>`).join('')}
            </select>
          </div>` : '';

  const hermesExtraFieldsHtml = defNewRunner === 'hermes' ? `<div class="sw-field">
            <label for="swNewProvider"><span>Provider Hermes (<code>provider</code>)</span><span class="sw-lbl-hint">optionnel</span></label>
            <input id="swNewProvider" list="swHermesProviders" placeholder="auto (ex. openrouter, zai)" autocomplete="off">
          </div>` : '';

  const skillFieldHtml = (defNewRunner === 'antigravity' || defNewRunner === 'claude' || defNewRunner === 'opencode') ? `<div class="sw-field">
          <label for="swNewSkill"><span>Skill d&eacute;di&eacute; (<code>skill.md</code>${defNewRunner === 'antigravity' ? ' &rarr; SKILL.md natif' : ''})</span><span class="sw-lbl-hint">optionnel &middot; Markdown + frontmatter YAML</span></label>
          <textarea id="swNewSkill" placeholder="Consignes r\u00e9utilisables ou frontmatter YAML + proc\u00e9dures (ex. ---&#10;name: mon-skill&#10;description: ...&#10;---)&#10;Laissez vide si aucun skill d\u00e9di\u00e9 n'est requis\u2026"></textarea>
        </div>` : '';

  const deployOptionsHtml = defNewRunner === 'autoclaw'
    ? `<div class="sw-tpl-hint"><span>Un agent <b>Zcode</b> vit dans sa fen\u00eatre Zcode et s'ex\u00e9cute en tours headless via <code>run_agent</code> : les modes r\u00e9sident MCP, binaire autonome et unit systemd ne s'appliquent pas.</span></div>`
    : `<div class="sw-opt-grid">
          <label class="sw-opt-card" for="swNewResident">
            <input type="checkbox" id="swNewResident" checked>
            <span class="sw-opt-txt">
              <span class="sw-opt-t">D&eacute;marrer imm&eacute;diatement en agent r&eacute;sident MCP</span>
              <span class="sw-opt-d">Lance un serveur LiteMCP d&eacute;di&eacute; sur port local et l'épingle dans l'Explorateur</span>
            </span>
          </label>
          <label class="sw-opt-card" for="swNewExe">
            <input type="checkbox" id="swNewExe">
            <span class="sw-opt-txt">
              <span class="sw-opt-t">Compiler un binaire autonome (<code>bin/&lt;nom&gt;</code>)</span>
              <span class="sw-opt-d">G&eacute;n&egrave;re aussi un ex&eacute;cutable autonome pr&ecirc;t pour un lancement externe</span>
            </span>
          </label>
          ${isRemoteSsh ? `<label class="sw-opt-card" for="swNewUnit">
            <input type="checkbox" id="swNewUnit">
            <span class="sw-opt-txt">
              <span class="sw-opt-t">G&eacute;n&eacute;rer une unit systemd (<code>unit: true</code>)</span>
              <span class="sw-opt-d">&Eacute;crit un fichier service <code>--headless</code> dans <code>bridge/units/</code> sur l'h&ocirc;te Linux</span>
            </span>
          </label>` : ''}
        </div>`;

  const sshBannerHtml = isRemoteSsh
    ? `<div class="sw-tpl-hint"><span><b>Cible SSH distante (${esc(activeUpInst.host || activeUpInst.label)}) :</b> les indicateurs de version/profils de harnais affich&eacute;s ci-dessus refl&egrave;tent votre poste local ; la cr\u00e9ation s'ex\u00e9cutera sur l'orchestrateur Linux distant.</span></div>`
    : '';

  const firstTwoModels = modelPresets.slice(0, 2).map(m => m.id).join(', ');
  const modelPlaceholder = modelPresets.length
    ? ('ex. ' + (firstTwoModels.length <= 26 ? firstTwoModels : modelPresets[0].id))
    : 'ex. nom-du-modele';

  return `<div class="sw-studio" id="swCreateStudio" role="region" aria-label="Studio de cr\u00e9ation d'agent">
    ${modelDatalist}${cloneDatalist}${hermesProviderDatalist}${acProfileDatalist}
    <input type="hidden" id="swNewRunner" value="${esc(defNewRunner)}">
    <div class="sw-studio-head">
      <div class="sw-studio-id">
        <div id="swNewClsPrev" class="sw-studio-avatar">${swarmIconSvg('ic-hornet', swarmNewClass, 'resident', swarmNewClass)}</div>
        <div>
          <h2 class="sw-studio-title">Studio de cr&eacute;ation d'agent <span class="tag swarm">${esc(selTpl ? selTpl.name : 'sur mesure')}</span> ${swarmRunnerBadge(defNewRunner)}</h2>
          <div class="sw-studio-sub">Orchestrateur cible : ${esc(swarmInstScopeLabel(activeUpInst))} &middot; Configuration persist&eacute;e et pr&ecirc;te pour LiteMCP / A2A</div>
        </div>
      </div>
      ${canClose ? `<button type="button" data-act="swarm-toggle-create">Fermer</button>` : ''}
    </div>

    <div class="sw-studio-body">
      <div class="sw-studio-sec">
        <div class="sw-step-lbl">
          <span class="sw-step-l"><span class="sw-step-num">01</span> Arch&eacute;type &amp; Mod&egrave;le m&eacute;tier</span>
          <span class="sw-lbl-hint">${esc(String(templates.length))} mod&egrave;le${plS(templates.length)} Swarm-control</span>
        </div>
        <div class="sw-tpl-grid" role="group" aria-label="Choisir un mod&egrave;le d'agent">${tplCards}</div>
        ${tplHintHtml}
      </div>

      <div class="sw-studio-sec">
        <div class="sw-step-lbl">
          <span class="sw-step-l"><span class="sw-step-num">02</span> Moteur d'ex&eacute;cution &amp; Identit&eacute;</span>
          <span class="sw-lbl-hint">Alignement et pr&eacute;r&eacute;glages adapt&eacute;s au runner</span>
        </div>
        <div class="sw-runner-grid" role="group" aria-label="Choisir le runner">${runnerCards}</div>
        ${isRemoteSsh ? sshBannerHtml : `${agyBannerHtml}${acBannerHtml}`}
        <div class="sw-tpl-hint"><span>Cr&eacute;ation limit&eacute;e aux runners natifs. Un runner g&eacute;n&eacute;rique (gemini, opencode&hellip; ou <code>runners/&lt;nom&gt;.json</code>) n'a ni profil, ni r&eacute;sidence, ni pairs : lancez-le depuis Console ou Runs.</span></div>
        <div class="sw-studio-grid">
          ${upInsts.length > 1 ? `<div class="sw-field">
            <label for="swNewInst"><span>Instance Swarm cible</span><span class="sw-lbl-hint">local / SSH</span></label>
            <select id="swNewInst" data-act="swarm-new-inst">
              ${upInsts.map(i => `<option value="${esc(i.id)}"${activeUpInst && activeUpInst.id === i.id ? ' selected' : ''}>${esc(swarmInstScopeLabel(i))} (${esc(i.state)})</option>`).join('')}
            </select>
          </div>` : ''}
          <div class="sw-field">
            <label for="swNewName"><span>${defNewRunner === 'autoclaw' ? 'Profil / Agent Zcode' : 'Identifiant de l\'agent'}</span><span class="sw-lbl-hint">${defNewRunner === 'hermes' ? '[a-z0-9_-]' : (defNewRunner === 'autoclaw' ? '2-40 car.' : '[A-Za-z0-9_-]')}</span></label>
            <input id="swNewName"${defNewRunner === 'autoclaw' ? ' list="swAcProfilePresets"' : ''} placeholder="${defNewRunner === 'hermes' ? 'ex. analyste_ia, ops_bot' : (defNewRunner === 'autoclaw' ? (acProfiles[0] ? 'ex. ' + esc(acProfiles[0].name) + ' (existant ou neuf)' : 'ex. compte1, ops_zai') : 'ex. reviewer, architecte, ops')}" autocomplete="off">
          </div>
          <div class="sw-field">
            <label for="swNewClass"><span>Classe &amp; Embl&egrave;me SVG</span><span class="sw-lbl-hint">ic&ocirc;ne anim&eacute;e</span></label>
            <select id="swNewClass" data-act="swarm-new-cls">${clsOpts}</select>
          </div>
          <div class="sw-field">
            <label for="swNewModel"><span>Mod&egrave;le IA</span><span class="sw-lbl-hint">optionnel</span></label>
            <input id="swNewModel" list="swModelPresets" placeholder="${esc(modelPlaceholder)}">
          </div>
          ${defNewRunner !== 'autoclaw' ? `<div class="sw-field">
            <label for="swNewClone"><span>${esc(cloneLabel)}</span><span class="sw-lbl-hint">${esc(cloneHint)}</span></label>
            <input id="swNewClone" list="swClonePresets" placeholder="${esc(clonePlaceholder)}">
          </div>` : ''}
          ${hermesExtraFieldsHtml}
          ${claudeExtraFieldsHtml}
          ${agyExtraFieldsHtml}
          ${ocExtraFieldsHtml}
          ${acExtraFieldsHtml}
        </div>
      </div>

      <div class="sw-studio-sec">
        <div class="sw-step-lbl">
          <span class="sw-step-l"><span class="sw-step-num">03</span> Persona syst&egrave;me &amp; D&eacute;ploiement</span>
          <span class="sw-lbl-hint">${defNewRunner === 'hermes' ? 'SOUL.md' : 'prompt.md + skill.md'}</span>
        </div>
        <div class="sw-field">
          <label for="swNewPrompt"><span>Instructions syst&egrave;me</span><span class="sw-lbl-hint">${selTpl ? 'optionnel (mod\u00e8le ' + esc(selTpl.name) + ' actif)' : 'requis sans mod\u00e8le'}</span></label>
          <textarea id="swNewPrompt" placeholder="${selTpl ? 'Laissez vide pour utiliser la persona officielle du mod\u00e8le \u00ab ' + esc(selTpl.name) + ' \u00bb, ou ajoutez vos consignes sp\u00e9cifiques\u2026' : 'D\u00e9crivez la mission, les outils autoris\u00e9s et le format de r\u00e9ponse attendu de cet agent\u2026'}"></textarea>
        </div>
        ${skillFieldHtml}
        ${deployOptionsHtml}
      </div>
    </div>

    <div class="sw-studio-foot">
      <div class="sw-studio-foot-meta">Cible : <b>${esc(swarmInstScopeLabel(activeUpInst))}</b> &middot; Runner : <b>${esc(defNewRunner)}</b>${selTpl ? ` &middot; Mod&egrave;le : <b>${esc(selTpl.name)}</b>` : ''}</div>
      <div class="sw-studio-foot-acts">
        ${canClose ? `<button type="button" data-act="swarm-toggle-create">Annuler</button>` : ''}
        <button type="button" class="primary" data-act="swarm-create-submit" ${(!upInsts.length || swarmCreating) ? 'disabled' : ''}>${swarmCreating ? 'Cr\u00e9ation en cours\u2026' : 'Cr\u00e9er l\'agent'}</button>
      </div>
    </div>
  </div>`;
}

