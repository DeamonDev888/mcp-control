function swarmHarnessHosts(insts) {
  const byId = new Map();
  const listInsts = Array.isArray(insts) ? insts : ((swarmData && swarmData.instances) || []);
  const localAgents = listInsts
    .filter(i => !i.host && !i.via_ssh)
    .reduce((acc, i) => acc + ((i.agents || []).length), 0);
  byId.set('local', {
    id: 'local',
    label: 'Cette machine',
    sub: 'Local',
    isRemote: false,
    user: '',
    agentCount: localAgents,
  });

  const sshHosts = (state && state.settings && Array.isArray(state.settings.ssh_hosts))
    ? state.settings.ssh_hosts
    : [];
  for (const h of sshHosts) {
    const ip = String(h && h.ip || '').trim();
    if (!ip || isLoopbackHost(ip)) continue;
    byId.set(ip, {
      id: ip,
      label: (h.label && h.label.trim()) ? h.label.trim() : ip,
      sub: h.user ? `${h.user}@${ip}` : ip,
      isRemote: true,
      user: h.user || '',
      agentCount: 0,
    });
  }
  for (const inst of listInsts) {
    const ip = String(inst && inst.host || '').trim();
    if (!ip || isLoopbackHost(ip)) continue;
    const agCount = (inst.agents || []).length;
    if (byId.has(ip)) {
      byId.get(ip).agentCount += agCount;
    } else {
      byId.set(ip, {
        id: ip,
        label: inst.label || ip,
        sub: ip,
        isRemote: true,
        user: '',
        agentCount: agCount,
      });
    }
  }
  return [...byId.values()];
}

function swarmHarnessMetaFor(id, host) {
  const scope = host || 'local';
  if (scope !== 'local') {
    const rem = swarmRemoteHarnesses[scope];
    return (rem && rem[id]) || {};
  }
  if (id === 'autoclaw') return swarmAutoclawMeta();
  return (swarmData && swarmData[id]) || {};
}

function swarmHarnessBadgeHtml() {
  const ids = ['hermes', 'antigravity', 'claude', 'autoclaw', 'opencode', 'grokbot'];
  const updates = ids.filter(id => Boolean(swarmHarnessMetaFor(id, 'local').update_available)).length;
  if (updates > 0) {
    return `<span class="tag sw-busy" title="${esc(String(updates))} mise${plS(updates)} \u00e0 jour disponible${plS(updates)}">${esc(String(updates))} MAJ</span>`;
  }
  const installed = ids.filter(id => swarmHarnessMetaFor(id, 'local').installed !== false).length;
  return `<span class="sw-tab-badge">${esc(String(installed))}/${ids.length}</span>`;
}

function renderSwarmHarnessesTab(insts, agents) {
  const hosts = swarmHarnessHosts(insts);
  const scopeId = hosts.some(h => h.id === swarmHarnessHost) ? swarmHarnessHost : 'local';
  const scopeInfo = hosts.find(h => h.id === scopeId) || hosts[0];
  const isRemoteScope = scopeId !== 'local';
  const remEntry = isRemoteScope ? (swarmRemoteHarnesses[scopeId] || null) : null;

  const instById = new Map((insts || []).map(i => [i.id, i]));
  const allAgents = (agents || []).filter(a => {
    const inst = instById.get(a._instanceId);
    const h = inst && inst.host && !isLoopbackHost(inst.host) ? String(inst.host).trim() : 'local';
    return h === scopeId;
  });

  const hermesMeta = swarmHarnessMetaFor('hermes', scopeId);
  const agyMeta = swarmHarnessMetaFor('antigravity', scopeId);
  const claudeMeta = swarmHarnessMetaFor('claude', scopeId);
  const acMeta = swarmHarnessMetaFor('autoclaw', scopeId);
  const ocMeta = swarmHarnessMetaFor('opencode', scopeId);
  const gbMeta = swarmHarnessMetaFor('grokbot', scopeId);
  const acProfiles = isRemoteScope
    ? (Array.isArray(acMeta.profiles) ? acMeta.profiles : [])
    : swarmAutoclawProfiles();
  const hermesProfiles = Array.isArray(hermesMeta.profiles) ? hermesMeta.profiles : [];
  const agyModels = isRemoteScope
    ? (Array.isArray(agyMeta.models) ? agyMeta.models : [])
    : swarmAntigravityModels();
  const ocModels = Array.isArray(ocMeta.models) ? ocMeta.models : [];
  const ocFreeModels = ocModels.filter(m => m && m.free);

  // La barre globale « Machine » (en haut de l'onglet) remplace ce sélecteur dès qu'elle est affichée.
  const globalMachineBar = swarmMachine !== 'all' && swarmIsInstalled(insts) && hosts.length >= 2;
  const scopeBarHtml = `${globalMachineBar ? '' : `<div class="sw-scope-bar" role="tablist" aria-label="Choisir la machine (Local ou SSH)">
    <span class="sw-scope-lbl">Machine &amp; identifiants :</span>
    <div class="sw-toolbar">
      ${hosts.map(h => {
        const isSel = h.id === scopeId;
        const badge = h.isRemote
          ? '<span class="tag sw-a2a">SSH</span>'
          : '<span class="tag sw-idle">LOCAL</span>';
        return `<button type="button" class="sw-scope-btn ${isSel ? 'is-sel' : ''}" role="tab" aria-selected="${isSel ? 'true' : 'false'}" data-act="swarm-harness-host" data-host="${esc(h.id)}" title="${esc(h.isRemote ? 'Identifiants, profils et versions sur la machine SSH ' + h.sub : 'Identifiants, profils et versions sur cette machine locale')}">
          ${h.isRemote ? ic('globe') : ic('monitor')}
          ${badge}
          <span>${esc(h.label)}</span>
          ${h.agentCount ? `<span class="sw-tab-badge">${esc(String(h.agentCount))}</span>` : ''}
        </button>`;
      }).join('')}
    </div>
  </div>`}
  <div class="sw-scope-banner ${isRemoteScope ? 'is-ssh' : 'is-local'}">
    <div class="sw-banner-l">
      <span class="tag ${isRemoteScope ? 'sw-a2a' : 'sw-idle'}">${isRemoteScope ? 'SSH DISTANT' : 'MACHINE LOCALE'}</span>
      <span>${isRemoteScope
        ? `Versions CLI, profils et identifiants lus sur <b>${esc(scopeInfo.label)}</b> (<code>${esc(scopeInfo.sub)}</code>) via SSH &mdash; distincts de votre poste local (z&eacute;ro secret expos&eacute;).`
        : 'Versions CLI, profils et identifiants (<code>auth.json</code>, <code>.env</code>, OAuth) lus sur <b>cette machine locale</b> (z&eacute;ro secret expos&eacute;).'}</span>
    </div>
    ${isRemoteScope ? `<span class="d-meta-pill">${esc(String(allAgents.length))} agent${plS(allAgents.length)} sur cet h&ocirc;te</span>` : `<span class="d-meta-pill">${esc(String(allAgents.length))} agent${plS(allAgents.length)} loc${Number(allAgents.length) > 1 ? 'aux' : 'al'}</span>`}
  </div>`;

  if (isRemoteScope && remEntry && remEntry.loading) {
    return `<div class="sw-ac-wrap">
      <div class="sw-sec-head">
        <h2>Moteurs IA, comptes et versions</h2>
      </div>
      ${scopeBarHtml}
      <div class="loading-card" role="status"><span class="spin">${ic('refresh')}</span><span>Interrogation des harnais, profils et identifiants sur ${esc(scopeInfo.sub)} via SSH&hellip;</span></div>
    </div>`;
  }
  const remoteErrBanner = (isRemoteScope && remEntry && remEntry.error)
    ? `<div class="sw-banner is-err">
        <div class="sw-banner-l">${ic('warn')}<span><b>Impossible de sonder ${esc(scopeInfo.sub)} via SSH :</b> ${esc(remEntry.error)}</span></div>
        <div class="sw-banner-acts"><button type="button" data-act="swarm-harness-refresh" data-harness="all">${ic('refresh')} R&eacute;essayer</button></div>
      </div>`
    : '';

  const cards = [
    {
      id: 'hermes',
      title: 'Hermes',
      meta: hermesMeta,
      sub: `${hermesProfiles.length} profil${plS(hermesProfiles.length)}${hermesMeta.active_profile ? ' \u00b7 \u25c6 ' + hermesMeta.active_profile : ''} \u00b7 ${allAgents.filter(a => a.runner === 'hermes').length} agent${plS(allAgents.filter(a => a.runner === 'hermes').length)}`,
    },
    {
      id: 'antigravity',
      title: 'Antigravity',
      meta: agyMeta,
      sub: `${swarmAgyAuthLabel(agyMeta.auth_mode)} \u00b7 ${agyModels.length} mod\u00e8le${plS(agyModels.length)}`,
    },
    {
      id: 'claude',
      title: 'Claude Code',
      meta: claudeMeta,
      sub: claudeMeta.account_email
        ? `${claudeMeta.account_email}${claudeMeta.subscription ? ' (' + claudeMeta.subscription + ')' : ''}`
        : (claudeMeta.has_api_key || claudeMeta.has_auth_token ? 'Cl\u00e9 API / Jeton configur\u00e9' : 'Non configur\u00e9'),
    },
    {
      id: 'autoclaw',
      title: 'Zcode',
      meta: acMeta,
      sub: `${acProfiles.length} profil${plS(acProfiles.length)} \u00b7 ${acMeta.connected || 0} connect\u00e9${plS(acMeta.connected || 0)} \u00b7 ${acMeta.running || 0} fen\u00eatre${plS(acMeta.running || 0)}`,
    },
    {
      id: 'opencode',
      title: 'OpenCode',
      meta: ocMeta,
      sub: `${ocFreeModels.length} gratuit${plS(ocFreeModels.length)} / ${ocModels.length} mod\u00e8le${plS(ocModels.length)} \u00b7 ${allAgents.filter(a => a.runner === 'opencode').length} agent${plS(allAgents.filter(a => a.runner === 'opencode').length)}`,
    },
    {
      id: 'grokbot',
      title: 'Grokbot',
      meta: gbMeta,
      sub: `${gbMeta.has_api_key ? 'XAI_API_KEY OK' : 'XAI_API_KEY absent'} \u00b7 ${allAgents.filter(a => a.runner === 'grokbot').length} agent${plS(allAgents.filter(a => a.runner === 'grokbot').length)}`,
    },
  ];

  const activeId = cards.some(c => c.id === swarmHarnessTab) ? swarmHarnessTab : 'hermes';
  const activeCard = cards.find(c => c.id === activeId) || cards[0];
  const m = activeCard.meta || {};
  const busyAll = Boolean(swarmHarnessBusy.all);
  const busyCur = Boolean(swarmHarnessBusy[activeId] || busyAll);

  const cardsHtml = `<div class="sw-harness-grid" role="tablist" aria-label="S\u00e9lectionner un harnais">${cards.map(c => {
    const isSel = c.id === activeId;
    const cm = c.meta || {};
    const verTitle = [
      cm.version ? 'v' + cm.version : '',
      cm.channel || '',
      cm.commit ? cm.commit : '',
      cm.install_method ? '(' + cm.install_method + ')' : '',
    ].filter(Boolean).join(' \u00b7 ');
    const verBadge = cm.installed === false
      ? '<span class="tag sw-off">Absent</span>'
      : (cm.update_available
          ? `<span class="tag sw-busy" title="Nouvelle version ${esc(cm.latest_version || '')} disponible">MAJ ${esc(cm.latest_version || '')}</span>`
          : `<span class="tag sw-idle"${verTitle ? ` title="${esc(verTitle)}"` : ''}>${cm.version ? 'v' + esc(cm.version) : (cm.probing ? 'Sonde\u2026' : 'Install\u00e9')}</span>`);
    return `<button type="button" class="sw-runner-card ${isSel ? 'is-sel' : ''}" role="tab" aria-selected="${isSel ? 'true' : 'false'}" data-act="swarm-harness-tab" data-harness="${esc(c.id)}">
      <span class="sw-runner-top"><span class="sw-runner-nm">${swarmRunnerIcon(c.id, 'lg')}<span>${esc(c.title)}</span></span>${verBadge}</span>
      <span class="sw-runner-sub">${esc(c.sub)}</span>
    </button>`;
  }).join('')}</div>`;

  const updateBarHtml = `<div class="sw-harness-verbar">
    <div class="sw-ac-banner-l">
      ${swarmRunnerIcon(activeId, 'lg')}
      <b>${esc(activeCard.title)}</b>
      <span class="tag ${m.installed === false ? 'sw-off' : 'sw-idle'}">${m.installed === false ? 'Non install\u00e9' : (m.version ? 'v' + esc(m.version) : (m.probing ? 'Sonde\u2026' : 'Install\u00e9'))}</span>
      ${m.channel ? `<span class="d-meta-pill" title="Canal de mise \u00e0 jour">${esc(m.channel)}</span>` : ''}
      ${m.commit ? `<span class="srow-pill" title="Commit local">${esc(m.commit)}</span>` : ''}
      ${m.latest_version ? `<span class="tag ${m.update_available ? 'sw-busy' : 'swarm-res'}">${m.update_available ? 'MAJ disponible : v' + esc(m.latest_version) : '\u00c0 jour (v' + esc(m.latest_version) + ')'}</span>` : ''}
      ${m.binary ? `<span class="srow-pill" title="${esc(m.binary)}">${esc(m.binary)}</span>` : ''}
      ${m.update_note ? `<span class="sw-lbl-hint">${esc(m.update_note)}</span>` : ''}
    </div>
    <div class="sw-toolbar">
      <button type="button" data-act="swarm-harness-check-update" data-harness="${esc(activeId)}" ${busyCur ? 'disabled' : ''}>${ic('refresh')} V&eacute;rifier MAJ</button>
      <button type="button" class="${(m.installed === false || m.update_available) ? 'primary' : 'sw-btn-quiet'}" data-act="swarm-harness-update" data-harness="${esc(activeId)}" ${busyCur ? 'disabled' : ''} title="${m.installed === false ? (activeId === 'autoclaw' ? 'T\u00e9l\u00e9charger l\u2019installeur desktop Zcode' : 'T\u00e9l\u00e9charger et installer ' + esc(activeCard.title)) : (m.update_available ? 'Installer la derni\u00e8re version' : 'D\u00e9j\u00e0 \u00e0 jour : r\u00e9installe la version courante (confirmation demand\u00e9e)')}">${ic('download')} ${busyCur ? (m.installed === false ? 'Installation\u2026' : 'Mise \u00e0 jour\u2026') : (m.installed === false ? (activeId === 'autoclaw' ? 'T\u00e9l\u00e9charger' : 'Installer') : (m.update_available ? 'Mettre \u00e0 jour' : 'R\u00e9installer'))}</button>
      <button type="button" data-act="swarm-harness-refresh" data-harness="${esc(activeId)}" ${busyCur ? 'disabled' : ''}>Actualiser</button>
    </div>
  </div>`;

  const updateOutHtml = swarmHarnessUpdateOut && swarmHarnessUpdateOut.harness === activeId
    ? `<div class="sw-panel sw-ac-detail">
        <div class="sw-panel-head">
          <span>Journal de mise &agrave; jour &mdash; ${esc(activeCard.title)}</span>
          <button type="button" data-act="swarm-harness-out-close">Fermer</button>
        </div>
        <div class="sw-panel-body">
          <pre class="sw-stream-pre">${escPre(swarmHarnessUpdateOut.text || '')}</pre>
        </div>
      </div>`
    : '';

  let detailHtml = '';
  if (activeId === 'autoclaw') {
    const acLoginBusy = Boolean(swarmHarnessBusy.autoclaw || busyAll);
    const acAuthPanel = `<div class="sw-panel sw-mb10">
      <div class="sw-panel-head">
        <span>Connexion compte Zcode (OAuth)</span>
        <div class="sw-toolbar">
          <button type="button" class="primary" data-act="swarm-harness-login" data-harness="autoclaw" ${acLoginBusy ? 'disabled' : ''}>${ic('lock')} Connexion zcode (URL)</button>
          <button type="button" data-act="swarm-harness-logout" data-harness="autoclaw" ${acLoginBusy ? 'disabled' : ''}>D&eacute;connecter</button>
        </div>
      </div>
      <div class="sw-panel-body">
        <div class="sw-studio-grid">
          <div class="sw-field">
            <label for="swAcLoginAgent"><span>Agent cible (<code>--agent</code>)</span><span class="sw-lbl-hint">magasin isol&eacute;</span></label>
            <input id="swAcLoginAgent" type="text" autocomplete="off" value="autoclaw" placeholder="ex. trade10, autoclaw" />
          </div>
          <div class="sw-field">
            <label for="swAcLoginProvider"><span>Fournisseur (<code>--provider</code>)</span><span class="sw-lbl-hint">zcode login</span></label>
            <select id="swAcLoginProvider">
              <option value="zai">zai (Z.AI International)</option>
              <option value="bigmodel">bigmodel (Zhipu CN)</option>
            </select>
          </div>
        </div>
        ${renderSwarmHarnessLoginBox('autoclaw')}
      </div>
    </div>`;
    detailHtml = acAuthPanel + renderSwarmAutoclawTab(insts, allAgents);
  } else if (activeId === 'hermes') {
    const linkedHermes = new Map();
    allAgents.filter(a => a.runner === 'hermes').forEach(a => linkedHermes.set((a.name || '').toLowerCase(), a));
    const authProvs = Array.isArray(hermesMeta.auth_providers) ? hermesMeta.auth_providers : [];
    const sharedEnv = Array.isArray(hermesMeta.shared_env_keys) ? hermesMeta.shared_env_keys : [];
    const totalPool = authProvs.reduce((acc, pr) => acc + (Number(pr.pool_count) || 0), 0);
    const profCards = hermesProfiles.length
      ? `<div class="sw-ac-grid">${hermesProfiles.map(p => {
          const nm = String(p.name || 'default');
          const keys = Array.isArray(p.env_keys) ? p.env_keys : [];
          const linkedAg = linkedHermes.get(nm.toLowerCase()) || null;
          const mcpCount = Number(p.mcp_count) || 0;
          const skillsCount = Number(p.skills_count) || 0;
          return `<div class="sw-ac-card">
            <div class="sw-ac-card-head">
              <div class="sw-ac-card-id">
                ${swarmRunnerIcon('hermes', 'lg')}
                <span class="nm" title="${esc(p.path || nm)}">${p.is_active ? '\u25c6 ' : ''}${esc(nm)}${p.is_default ? ' (d\u00e9faut)' : ''}</span>
              </div>
              ${p.delete_incomplete
                ? '<span class="tag sw-busy" title="Suppression incompl\u00e8te : lancer hermes profile delete">suppression incompl\u00e8te</span>'
                : (p.provider ? `<span class="tag sw-idle">${esc(p.provider)}</span>` : '<span class="d-meta-pill">provider ?</span>')}
            </div>
            <div class="sw-card-meta">
              ${p.is_active ? '<span class="tag swarm">profil actif</span>' : ''}
              ${p.model ? `<span class="sw-model-pill" title="${esc(p.model)}">${esc(p.model)}</span>` : ''}
              ${p.base_url ? `<span class="srow-pill" title="${esc(p.base_url)}">${esc(p.base_url.replace(/^https?:\/\//, ''))}</span>` : ''}
              ${mcpCount > 0 ? `<span class="d-meta-pill">${esc(String(mcpCount))} MCP</span>` : ''}
              ${skillsCount > 0 ? `<span class="d-meta-pill">${esc(String(skillsCount))} skill${skillsCount > 1 ? 's' : ''}</span>` : ''}
              ${linkedAg ? '<span class="tag swarm-res">agent li&eacute;</span>' : ''}
            </div>
            <div class="sw-card-meta">
              ${keys.length
                ? keys.map(k => `<span class="d-meta-pill" title="Cl\u00e9 pr\u00e9sente dans .env (valeur masqu\u00e9e)">${esc(k)} \u00b7 ***</span>`).join('')
                : (p.has_credentials
                    ? '<span class="tag sw-idle" title="Authentifi\u00e9 via auth.json / pool partag\u00e9">Auth pool / partag&eacute;e OK</span>'
                    : '<span class="sw-lbl-hint">Aucune cl\u00e9 d\u00e9tect\u00e9e (.env / auth.json)</span>')}
            </div>
            <div class="sw-card-acts">
              ${linkedAg
                ? `<button type="button" class="primary" data-act="swarm-inspect-agent" data-inst="${esc(linkedAg._instanceId)}" data-name="${esc(linkedAg.name)}" data-runner="hermes">${ic('gear')} G&eacute;rer l'agent</button>`
                : `<button type="button" data-act="swarm-harness-create" data-runner="hermes" data-clone="${esc(p.is_default ? '' : nm)}">+ Cr&eacute;er agent depuis ce profil</button>`}
            </div>
          </div>`;
        }).join('')}</div>`
      : `<div class="sw-empty">Aucun profil Hermes d&eacute;tect&eacute; sous <code>${esc(hermesMeta.profilesRoot || 'HERMES_HOME')}</code>.</div>`;
    detailHtml = `<div class="sw-ac-wrap">
      <div class="sw-panel">
        <div class="sw-panel-head">
          <span>Authentification, Pool &amp; Profils Hermes</span>
          <div class="sw-toolbar">
            ${hermesMeta.active_profile ? `<span class="tag swarm" title="Profil actif dans active_profile">\u25c6 ${esc(hermesMeta.active_profile)}</span>` : ''}
            ${hermesMeta.active_provider ? `<span class="tag sw-idle" title="Provider actif dans auth.json">${esc(hermesMeta.active_provider)}</span>` : ''}
            <button type="button" class="primary" data-act="swarm-harness-create" data-runner="hermes">+ Nouvel agent Hermes</button>
          </div>
        </div>
        <div class="sw-panel-body">
          <div class="sw-preset-row">
            ${hermesMeta.profilesRoot ? `<span class="srow-pill" title="HERMES_HOME">${esc(hermesMeta.profilesRoot)}</span>` : ''}
            <span class="d-meta-pill">${esc(String(hermesProfiles.length))} profil${plS(hermesProfiles.length)} loc${Number(hermesProfiles.length) > 1 ? 'aux' : 'al'}</span>
            <span class="d-meta-pill">${esc(String(linkedHermes.size))} agent${plS(linkedHermes.size)} Swarm Hermes</span>
            ${authProvs.length ? `<span class="tag sw-idle">${esc(String(authProvs.length))} provider${plS(authProvs.length)} auth${totalPool > 0 ? ' \u00b7 ' + esc(String(totalPool)) + ' cl\u00e9(s) pool' : ''}</span>` : ''}
          </div>
          ${authProvs.length ? `<div class="sw-preset-row"><span>Providers auth.json :</span>${authProvs.map(pr => {
            const pc = Number(pr.pool_count) || 0;
            const ac = Number(pr.active_count) || 0;
            const types = Array.isArray(pr.auth_types) && pr.auth_types.length ? pr.auth_types.join('/') : '';
            const suffix = pc > 0 ? ` (${ac}/${pc})` : (types ? ` (${types})` : '');
            return `<span class="d-meta-pill" title="${esc(pr.name + suffix)}">${esc(pr.name)}${esc(suffix)}</span>`;
          }).join('')}</div>` : ''}
          ${sharedEnv.length ? `<details class="fold sw-fold" data-fold="sw-hermes-env"${swarmFoldOpen('sw-hermes-env', false) ? ' open' : ''}><summary>Cl&eacute;s .env partag&eacute;es <span class="sw-lbl-hint">${esc(String(sharedEnv.length))} cl&eacute;${plS(sharedEnv.length)}, valeurs masqu&eacute;es</span></summary><div class="sw-preset-row">${sharedEnv.map(k => `<span class="d-meta-pill">${esc(k)} \u00b7 ***</span>`).join('')}</div></details>` : ''}
        </div>
      </div>
      ${profCards}
    </div>`;
  } else if (activeId === 'antigravity') {
    const agyAgents = allAgents.filter(a => a.runner === 'antigravity');
    const skills = Array.isArray(agyMeta.global_skills) ? agyMeta.global_skills : [];
    const agyUsage = Array.isArray(agyMeta.usage) ? agyMeta.usage : [];
    const agyBusy = Boolean(swarmHarnessBusy.antigravity || busyAll);
    const agyLoggedIn = Boolean(agyMeta.logged_in);
    const agyLoginHintHtml = (swarmAgyLoginHint && swarmAgyLoginHint.host === (swarmHarnessHost || 'local'))
      ? `<div class="sw-banner">
          <div class="sw-banner-l">${ic('terminal')}<span>${esc(swarmAgyLoginHint.message || '')}${swarmAgyLoginHint.command ? ` <code>${esc(swarmAgyLoginHint.command)}</code>` : ''}</span></div>
          <div class="sw-banner-acts">
            ${swarmAgyLoginHint.command ? `<button type="button" data-act="swarm-agy-copy-cmd" data-cmd="${esc(swarmAgyLoginHint.command)}">Copier commande</button>` : ''}
            <button type="button" data-act="swarm-agy-hint-close">Fermer</button>
          </div>
        </div>`
      : '';
    const agyCards = agyAgents.length
      ? `<div class="sw-ac-grid">${agyAgents.map(a => `<div class="sw-ac-card">
          <div class="sw-ac-card-head">
            <div class="sw-ac-card-id">
              ${swarmRunnerIcon('antigravity', 'lg')}
              <span class="nm">${esc(a.name)}</span>
            </div>
            <span class="tag ${a.resident ? 'sw-idle' : 'swarm-res'}">${a.resident ? 'R\u00e9sident' : 'Agent'}</span>
          </div>
          <div class="sw-card-meta">
            ${a.model ? `<span class="sw-model-pill">${esc(a.model)}</span>` : '<span class="d-meta-pill">mod\u00e8le d\u00e9faut</span>'}
          </div>
          <div class="sw-card-acts">
            <button type="button" class="primary" data-act="swarm-inspect-agent" data-inst="${esc(a._instanceId)}" data-name="${esc(a.name)}" data-runner="antigravity">${ic('gear')} G&eacute;rer</button>
          </div>
        </div>`).join('')}</div>`
      : '<div class="sw-empty">Aucun agent Antigravity configur&eacute; pour le moment.</div>';
    detailHtml = `<div class="sw-ac-wrap">
      <div class="sw-panel">
        <div class="sw-panel-head">
          <span>Authentification, Compte &amp; Credentials Antigravity</span>
          <div class="sw-toolbar">
            <span class="tag ${agyMeta.auth_mode === 'unconfigured' ? 'sw-off' : 'sw-idle'}">${esc(swarmAgyAuthLabel(agyMeta.auth_mode))}</span>
            <button type="button" class="primary" data-act="swarm-harness-login" data-harness="antigravity" ${(agyBusy || agyMeta.installed === false) ? 'disabled' : ''}>${ic('lock')} ${agyLoggedIn ? 'Reconnecter (URL)' : 'Connexion Google (URL)'}</button>
            <button type="button" data-act="swarm-agy-login" ${(agyBusy || agyMeta.installed === false) ? 'disabled' : ''} title="Ouvrir un terminal interactif local">Terminal local</button>
            <button type="button" data-act="swarm-harness-logout" data-harness="antigravity" ${(agyBusy || !agyLoggedIn) ? 'disabled' : ''}>D&eacute;connecter</button>
            <button type="button" data-act="swarm-harness-refresh" data-harness="antigravity" ${agyBusy ? 'disabled' : ''}>${ic('refresh')} Actualiser</button>
            <button type="button" data-act="swarm-harness-create" data-runner="antigravity">+ Nouvel agent</button>
          </div>
        </div>
        <div class="sw-panel-body">
          ${renderSwarmHarnessLoginBox('antigravity')}
          ${agyLoginHintHtml}
          <div class="sw-preset-row">
            ${agyLoggedIn
              ? `<span class="tag sw-idle">Compte Google : ${esc(agyMeta.account_email || 'connect\u00e9')}</span>`
              : '<span class="tag sw-off">Compte Google OAuth : d&eacute;connect&eacute;</span>'}
            ${agyMeta.agy_account ? `<span class="tag swarm">AGY_ACCOUNT : ${esc(agyMeta.agy_account)}</span>` : ''}
            ${agyMeta.has_api_key ? '<span class="tag sw-idle">GEMINI_API_KEY \u00b7 ***</span>' : '<span class="d-meta-pill">GEMINI_API_KEY absente</span>'}
            ${agyMeta.has_adc ? '<span class="tag sw-idle">ADC Vertex AI OK</span>' : ''}
            <span class="d-meta-pill">${esc(String(agyModels.length))} mod&egrave;le${plS(agyModels.length)}${agyMeta.models_live ? ' (live)' : ''}</span>
            <span class="d-meta-pill">${esc(String(skills.length))} skill${plS(skills.length)} glob${Number(skills.length) > 1 ? 'aux' : 'al'}</span>
          </div>
          ${agyUsage.length ? `<div class="sw-preset-row"><span>Quotas (<code>agy usage</code>) :</span>${agyUsage.map(u => `<span class="d-meta-pill" title="${esc((u.group || '') + ' · ' + (u.metric || '') + (u.reset_at ? ' · reset ' + u.reset_at : ''))}">${esc(u.group || '')} &middot; ${esc(u.metric || '')} : <b>${esc(u.remaining || '')}</b></span>`).join('')}</div>` : ''}
          <div class="sw-studio-grid sw-mt10">
            <div class="sw-field">
              <label for="swAgyApiKey"><span>Cl&eacute; API Gemini (<code>GEMINI_API_KEY</code>)</span><span class="sw-lbl-hint">${agyMeta.has_api_key ? 'configur\u00e9e (***)' : 'optionnelle'}</span></label>
              <input id="swAgyApiKey" type="password" autocomplete="off" placeholder="${agyMeta.has_api_key ? 'Laisser vide pour conserver (***)' : 'AIza...'}" />
            </div>
            <div class="sw-field">
              <label for="swAgyAccount"><span>Profil / Compte (<code>AGY_ACCOUNT</code>)</span><span class="sw-lbl-hint">multi-comptes</span></label>
              <input id="swAgyAccount" type="text" autocomplete="off" value="${esc(agyMeta.agy_account || '')}" placeholder="ex. personal, work" />
            </div>
            <div class="sw-field">
              <label for="swAgyAdcPath"><span>Vertex AI / ADC (<code>GOOGLE_APPLICATION_CREDENTIALS</code>)</span><span class="sw-lbl-hint">optionnel</span></label>
              <input id="swAgyAdcPath" type="text" autocomplete="off" placeholder="/chemin/vers/service-account.json" />
            </div>
          </div>
          <div class="sw-toolbar sw-mt8">
            <button type="button" class="primary" data-act="swarm-agy-save-creds" ${agyBusy ? 'disabled' : ''}>Enregistrer credentials</button>
            ${agyMeta.has_api_key ? `<button type="button" data-act="swarm-agy-clear-key" ${agyBusy ? 'disabled' : ''}>Effacer GEMINI_API_KEY</button>` : ''}
          </div>
        </div>
      </div>
      <div class="sw-preset-row"><span>Mod&egrave;les disponibles :</span>${agyModels.slice(0, 12).map(mod => `<span class="d-meta-pill" title="${esc(mod.id)}">${esc(mod.label || mod.id)} \u00b7 ${esc(swarmAgyTierLabel(mod.tier))}</span>`).join('')}</div>
      ${skills.length ? `<div class="sw-preset-row"><span>Skills globaux :</span>${skills.slice(0, 12).map(sk => `<span class="d-meta-pill">${esc(sk)}</span>`).join('')}</div>` : ''}
      ${agyCards}
    </div>`;
  } else if (activeId === 'opencode') {
    const ocAgents = allAgents.filter(a => a.runner === 'opencode');
    const ocCards = ocAgents.length
      ? `<div class="sw-ac-grid">${ocAgents.map(a => `<div class="sw-ac-card">
          <div class="sw-ac-card-head">
            <div class="sw-ac-card-id">
              ${swarmRunnerIcon('opencode', 'lg')}
              <span class="nm">${esc(a.name)}</span>
            </div>
            <span class="tag ${a.resident ? 'sw-idle' : 'swarm-res'}">${a.resident ? 'R\u00e9sident' : 'Agent'}</span>
          </div>
          <div class="sw-card-meta">
            ${a.model ? `<span class="sw-model-pill">${esc(a.model)}</span>` : '<span class="d-meta-pill">mod\u00e8le d\u00e9faut</span>'}
          </div>
          <div class="sw-card-acts">
            <button type="button" class="primary" data-act="swarm-inspect-agent" data-inst="${esc(a._instanceId)}" data-name="${esc(a.name)}" data-runner="opencode">${ic('gear')} G&eacute;rer</button>
          </div>
        </div>`).join('')}</div>`
      : '<div class="sw-empty">Aucun agent OpenCode configur&eacute; pour le moment.</div>';
    detailHtml = `<div class="sw-ac-wrap">
      <div class="sw-agy-banner">
        <div class="sw-agy-banner-l">
          <span class="tag ${ocMeta.installed === false ? 'sw-off' : 'sw-idle'}">${ocMeta.installed === false ? 'CLI absent' : 'OpenCode CLI pr\u00eat'}</span>
          <span class="d-meta-pill">${esc(String(ocFreeModels.length))} mod\u00e8le${plS(ocFreeModels.length)} gratuit${plS(ocFreeModels.length)}</span>
          <span class="d-meta-pill">${esc(String(ocModels.length))} mod\u00e8le${plS(ocModels.length)} total</span>
        </div>
        <div class="sw-toolbar">
          <button type="button" data-act="swarm-harness-refresh" data-harness="opencode">${ic('refresh')} Actualiser mod&egrave;les</button>
          <button type="button" class="primary" data-act="swarm-harness-create" data-runner="opencode">+ Nouvel agent OpenCode</button>
        </div>
      </div>
      ${ocFreeModels.length ? `<div class="sw-preset-row"><span>Mod&egrave;les gratuits (${esc(String(ocFreeModels.length))}) :</span>${ocFreeModels.slice(0, 24).map(mod => `<span class="d-meta-pill" title="${esc(mod.id)}${mod.context ? ' · ctx ' + mod.context : ''}">${esc(mod.id)}</span>`).join('')}${ocFreeModels.length > 24 ? `<span class="d-meta-pill">+${esc(String(ocFreeModels.length - 24))} autres</span>` : ''}</div>` : ''}
      ${ocCards}
    </div>`;
  } else if (activeId === 'grokbot') {
    const gbAgents = allAgents.filter(a => a.runner === 'grokbot');
    const gbModels = Array.isArray(gbMeta.models) ? gbMeta.models : ['grok-4', 'grok-4-fast', 'grok-code-fast-1'];
    const gbCards = gbAgents.length
      ? `<div class="sw-ac-grid">${gbAgents.map(a => `<div class="sw-ac-card">
          <div class="sw-ac-card-head">
            <div class="sw-ac-card-id">
              ${swarmRunnerIcon('grokbot', 'lg')}
              <span class="nm">${esc(a.name)}</span>
            </div>
            <span class="tag ${a.resident ? 'sw-idle' : 'swarm-res'}">${a.resident ? 'R\u00e9sident' : 'Agent'}</span>
          </div>
          <div class="sw-card-meta">
            ${a.model ? `<span class="sw-model-pill">${esc(a.model)}</span>` : '<span class="d-meta-pill">mod\u00e8le d\u00e9faut</span>'}
          </div>
          <div class="sw-card-acts">
            <button type="button" class="primary" data-act="swarm-inspect-agent" data-inst="${esc(a._instanceId)}" data-name="${esc(a.name)}" data-runner="grokbot">${ic('gear')} G&eacute;rer</button>
          </div>
        </div>`).join('')}</div>`
      : '<div class="sw-empty">Aucun agent Grokbot configur&eacute; pour le moment.</div>';
    detailHtml = `<div class="sw-ac-wrap">
      <div class="sw-agy-banner">
        <div class="sw-agy-banner-l">
          <span class="tag ${gbMeta.installed === false ? 'sw-off' : 'sw-idle'}">${gbMeta.installed === false ? 'CLI absent' : 'Grokbot CLI pr\u00eat'}</span>
          <span class="tag ${gbMeta.has_api_key ? 'sw-idle' : 'sw-off'}">${gbMeta.has_api_key ? 'XAI_API_KEY d\u00e9tect\u00e9e' : 'XAI_API_KEY absente'}</span>
        </div>
        <div class="sw-toolbar">
          ${gbMeta.installed === false ? `<button type="button" class="primary" data-act="swarm-harness-update" data-harness="grokbot" ${busyCur ? 'disabled' : ''}>${ic('download')} ${busyCur ? 'Installation\u2026' : 'Installer Grokbot'}</button>` : ''}
          <button type="button" data-act="swarm-harness-refresh" data-harness="grokbot">${ic('refresh')} Actualiser</button>
          <button type="button" class="primary" data-act="swarm-harness-create" data-runner="grokbot">+ Nouvel agent Grokbot</button>
        </div>
      </div>
      <div class="sw-preset-row"><span>Mod&egrave;les xAI :</span>${gbModels.map(mod => `<span class="d-meta-pill">${esc(mod)}</span>`).join('')}</div>
      ${gbCards}
    </div>`;
  } else if (activeId === 'claude') {
    const claudeAgents = allAgents.filter(a => a.runner === 'claude');
    const envKeys = Array.isArray(claudeMeta.env_keys) ? claudeMeta.env_keys : [];
    const mcps = Array.isArray(claudeMeta.mcp_servers) ? claudeMeta.mcp_servers : [];
    const authLabel = claudeMeta.auth_mode === 'both'
      ? 'Compte Claude + Cl\u00e9/Jeton API'
      : (claudeMeta.auth_mode === 'account'
          ? 'Compte Claude (OAuth)'
          : (claudeMeta.auth_mode === 'token' ? 'Cl\u00e9 API / Jeton' : 'Non configur\u00e9'));
    const claudeCards = claudeAgents.length
      ? `<div class="sw-ac-grid">${claudeAgents.map(a => `<div class="sw-ac-card">
          <div class="sw-ac-card-head">
            <div class="sw-ac-card-id">
              ${swarmRunnerIcon('claude', 'lg')}
              <span class="nm">${esc(a.name)}</span>
            </div>
            <span class="tag ${a.resident ? 'sw-idle' : 'swarm-res'}">${a.resident ? 'R\u00e9sident' : 'Agent'}</span>
          </div>
          <div class="sw-card-meta">
            ${a.model ? `<span class="sw-model-pill">${esc(a.model)}</span>` : '<span class="d-meta-pill">mod\u00e8le d\u00e9faut</span>'}
            ${a.hasSession ? '<span class="tag sw-idle">session</span>' : ''}
          </div>
          <div class="sw-card-acts">
            <button type="button" class="primary" data-act="swarm-inspect-agent" data-inst="${esc(a._instanceId)}" data-name="${esc(a.name)}" data-runner="claude">${ic('gear')} G&eacute;rer</button>
          </div>
        </div>`).join('')}</div>`
      : '<div class="sw-empty">Aucun agent Claude Code configur&eacute; pour le moment.</div>';
    const claudeBusy = Boolean(swarmHarnessBusy.claude || busyAll);
    detailHtml = `<div class="sw-ac-wrap">
      <div class="sw-panel">
        <div class="sw-panel-head">
          <span>Authentification &amp; Credentials Claude Code</span>
          <div class="sw-toolbar">
            <span class="tag ${claudeMeta.auth_mode === 'unconfigured' ? 'sw-off' : 'sw-idle'}">${esc(authLabel)}</span>
            <button type="button" class="primary" data-act="swarm-harness-login" data-harness="claude" ${(claudeBusy || claudeMeta.installed === false) ? 'disabled' : ''}>${ic('lock')} ${claudeMeta.has_account ? 'Reconnecter Claude (URL)' : 'Connexion Claude (URL)'}</button>
            <button type="button" data-act="swarm-harness-logout" data-harness="claude" ${(claudeBusy || !claudeMeta.has_account) ? 'disabled' : ''}>D&eacute;connecter</button>
            <button type="button" data-act="swarm-harness-create" data-runner="claude">+ Nouvel agent Claude</button>
          </div>
        </div>
        <div class="sw-panel-body">
          ${renderSwarmHarnessLoginBox('claude')}
          <div class="sw-preset-row">
            ${claudeMeta.account_email ? `<span class="tag sw-idle">Compte : ${esc(claudeMeta.account_email)}</span>` : '<span class="d-meta-pill">Aucun compte OAuth d\u00e9tect\u00e9</span>'}
            ${claudeMeta.subscription ? `<span class="tag swarm">${esc(claudeMeta.subscription)}</span>` : ''}
            ${claudeMeta.has_api_key ? '<span class="tag sw-idle">ANTHROPIC_API_KEY \u00b7 ***</span>' : ''}
            ${claudeMeta.has_auth_token ? '<span class="tag sw-idle">ANTHROPIC_AUTH_TOKEN \u00b7 ***</span>' : ''}
            ${envKeys.filter(k => k !== 'ANTHROPIC_API_KEY' && k !== 'ANTHROPIC_AUTH_TOKEN').map(k => `<span class="d-meta-pill">${esc(k)} \u00b7 ***</span>`).join('')}
          </div>
          ${mcps.length ? `<div class="sw-preset-row"><span>MCP globaux (~/.claude.json) :</span>${mcps.slice(0, 12).map(n => `<span class="d-meta-pill">${esc(n)}</span>`).join('')}</div>` : ''}
        </div>
      </div>
      ${claudeCards}
    </div>`;
  }

  return `<div class="sw-ac-wrap">
    <div class="sw-sec-head">
      <h2>Moteurs IA, comptes et versions</h2>
      <div class="sw-toolbar">
        <button type="button" data-act="swarm-harness-check-update" data-harness="all" ${busyAll ? 'disabled' : ''}>${ic('refresh')} V&eacute;rifier toutes les MAJ${isRemoteScope ? ' (SSH)' : ''}</button>
        <button type="button" data-act="swarm-harness-refresh" data-harness="all" ${busyAll ? 'disabled' : ''}>Actualiser tout${isRemoteScope ? ' (SSH)' : ''}</button>
      </div>
    </div>
    ${scopeBarHtml}
    ${remoteErrBanner}
    ${cardsHtml}
    ${updateBarHtml}
    ${updateOutHtml}
    ${detailHtml}
  </div>`;
}

function swarmSetHarnessTab(harness) {
  if (!harness) return;
  swarmHarnessTab = harness;
  renderSwarmView(false);
}

function swarmSetHarnessHost(host) {
  const next = (host && host.trim()) ? host.trim() : 'local';
  swarmHarnessHost = next;
  if (swarmMachine !== 'all') swarmMachine = next;
  swarmHarnessUpdateOut = null;
  if (next !== 'local') {
    const cur = swarmRemoteHarnesses[next];
    if (!cur || (!cur.loading && !cur.hermes && !cur.claude && !cur.antigravity && !cur.autoclaw && !cur.opencode && !cur.grokbot)) {
      swarmFetchRemoteHarnesses(next, false);
      return;
    }
  }
  renderSwarmView(false);
}

async function swarmFetchRemoteHarnesses(host, showToast) {
  if (!host || host === 'local') return;
  swarmRemoteHarnesses[host] = Object.assign({}, swarmRemoteHarnesses[host] || {}, {loading: true, error: ''});
  renderSwarmView(false);
  try {
    const j = await postAction({action: 'swarm_harness_action', op: 'refresh', harness: 'all', host});
    if (j && j.ok) {
      swarmApplyHarnessPayload(j, host);
      if (showToast) toast(`Harnais SSH (${host}) actualis\u00e9s`, 'ok', 2200);
    } else {
      swarmRemoteHarnesses[host] = {
        loading: false,
        error: (j && j.error) ? String(j.error) : 'R\u00e9ponse SSH invalide',
      };
    }
  } catch (e) {
    swarmRemoteHarnesses[host] = {loading: false, error: String(e || 'Erreur SSH')};
  } finally {
    if (swarmRemoteHarnesses[host]) swarmRemoteHarnesses[host].loading = false;
    renderSwarmView(false);
  }
}

function swarmOpenHarness(harness) {
  if (harness) swarmHarnessTab = harness;
  swarmInspectedAgent = null;
  swarmTab = 'harnesses';
  renderSwarmView(false);
}

function swarmApplyHarnessPayload(j, host) {
  if (!j) return;
  const scope = host || (j.host && !isLoopbackHost(j.host) ? String(j.host) : 'local');
  if (scope !== 'local') {
    const cur = Object.assign({}, swarmRemoteHarnesses[scope] || {}, {loading: false, error: ''});
    for (const k of ['antigravity', 'autoclaw', 'hermes', 'claude', 'opencode', 'grokbot']) {
      if (j[k]) cur[k] = j[k];
    }
    swarmRemoteHarnesses[scope] = cur;
    return;
  }
  if (!swarmData) return;
  for (const k of ['antigravity', 'autoclaw', 'hermes', 'claude', 'opencode', 'grokbot']) {
    if (j[k]) swarmData[k] = j[k];
  }
}

async function swarmHarnessRefresh(harness) {
  const h = harness || 'all';
  const host = swarmHarnessHost || 'local';
  swarmHarnessBusy[h] = true;
  renderSwarmView(false);
  try {
    const payload = {action: 'swarm_harness_action', op: 'refresh', harness: h};
    if (host !== 'local') payload.host = host;
    const j = await postAction(payload);
    if (j && j.ok) {
      swarmApplyHarnessPayload(j, host);
      if (host === 'local' && (h === 'all' || h === 'autoclaw')) swarmAutoclawLive = null;
      const where = host !== 'local' ? ` (${host})` : '';
      toast(`Harnais ${h === 'all' ? 'actualis\u00e9s' : h + ' actualis\u00e9'}${where}`, 'ok', 2000);
    } else if (host !== 'local' && j && j.error) {
      swarmRemoteHarnesses[host] = Object.assign({}, swarmRemoteHarnesses[host] || {}, {loading: false, error: String(j.error)});
    }
  } finally {
    delete swarmHarnessBusy[h];
    renderSwarmView(false);
  }
}

async function swarmHarnessCheckUpdate(harness) {
  const h = harness || 'all';
  const host = swarmHarnessHost || 'local';
  swarmHarnessBusy[h] = true;
  renderSwarmView(false);
  try {
    const payload = {action: 'swarm_harness_action', op: 'check_update', harness: h};
    if (host !== 'local') payload.host = host;
    const j = await postAction(payload);
    if (j && j.ok) {
      swarmApplyHarnessPayload(j, host);
      const res = j.results || {};
      const avail = Object.values(res).filter(r => r && r.update_available).length;
      toast(avail > 0 ? `${avail} mise${plS(avail)} \u00e0 jour disponible${plS(avail)}` : 'Tous les harnais v\u00e9rifi\u00e9s sont \u00e0 jour', 'ok', 2800);
    }
  } finally {
    delete swarmHarnessBusy[h];
    renderSwarmView(false);
  }
}

async function swarmHarnessUpdate(harness) {
  if (!harness) return;
  const host = swarmHarnessHost || 'local';
  const meta = swarmHarnessMetaFor(harness, host) || {};
  const isInstall = meta.installed === false;
  if (isInstall && harness === 'autoclaw') {
    window.open('https://autoclaw.z.ai', '_blank', 'noopener,noreferrer');
    toast('Page de t\u00e9l\u00e9chargement Zcode ouverte (https://zcode.z.ai)', 'info', 4000);
    return;
  }
  if (isInstall && typeof askConfirm === 'function') {
    const ok = await askConfirm({
      title: 'Installer \u00ab ' + harness + ' \u00bb',
      msg: 'T\u00e9l\u00e9charger et installer le harnais ' + harness + (host !== 'local' ? ' sur ' + host : ' sur cette machine') + ' ?',
      detail: 'Ex\u00e9cute l\u2019installeur officiel du harnais puis actualise la sonde.',
      okLabel: 'Installer',
    });
    if (!ok) return;
  } else if (!isInstall && !meta.update_available && typeof askConfirm === 'function') {
    const ok = await askConfirm({
      title: 'R\u00e9installer \u00ab ' + harness + ' \u00bb',
      msg: harness + ' est d\u00e9j\u00e0 \u00e0 jour' + (host !== 'local' ? ' sur ' + host : '') + '. R\u00e9installer quand m\u00eame la version courante ?',
      detail: 'Utile seulement si l\u2019installation semble cass\u00e9e. Les agents qui utilisent ce moteur peuvent \u00eatre interrompus pendant l\u2019op\u00e9ration.',
      okLabel: 'R\u00e9installer',
    });
    if (!ok) return;
  }
  swarmHarnessBusy[harness] = true;
  renderSwarmView(false);
  try {
    const payload = {action: 'swarm_harness_action', op: isInstall ? 'install' : 'update', harness};
    if (host !== 'local') payload.host = host;
    const j = await postAction(payload);
    if (j && j.ok) {
      swarmApplyHarnessPayload(j, host);
      const out = (j.data && j.data.output) || (isInstall ? 'Installation termin\u00e9e' : 'Mise \u00e0 jour termin\u00e9e');
      swarmHarnessUpdateOut = {harness, text: out, ok: true};
      toast(j.data && j.data.updated ? `${harness} ${isInstall ? 'install\u00e9' : 'mis \u00e0 jour'}` : out, 'ok', 3200);
    } else if (j && j.error) {
      swarmHarnessUpdateOut = {harness, text: String(j.error), ok: false};
    }
  } finally {
    delete swarmHarnessBusy[harness];
    renderSwarmView(false);
  }
}

function swarmHarnessUpdateOutClose() {
  swarmHarnessUpdateOut = null;
  renderSwarmView(false);
}

async function swarmAgyLogin() {
  const host = swarmHarnessHost || 'local';
  const account = (document.getElementById('swAgyAccount')?.value || '').trim();
  swarmHarnessBusy.antigravity = true;
  renderSwarmView(false);
  try {
    const payload = {action: 'swarm_harness_action', op: 'agy_login', harness: 'antigravity'};
    if (host !== 'local') payload.host = host;
    if (account) payload.account = account;
    const j = await postAction(payload);
    if (j && j.ok) {
      if (j.manual_required) {
        swarmAgyLoginHint = {
          host,
          command: j.command || 'agy',
          message: j.message || 'Lancez `agy` dans un terminal SSH pour vous connecter.',
        };
        toast('Connexion SSH manuelle requise — commande affich\u00e9e', 'info', 3600);
      } else {
        swarmAgyLoginHint = null;
        toast(j.message || 'Terminal de connexion Antigravity ouvert', 'ok', 3400);
      }
    } else if (j && j.error) {
      toast(String(j.error), 'err', 4000);
    }
  } finally {
    delete swarmHarnessBusy.antigravity;
    renderSwarmView(false);
  }
}

async function swarmAgyLogout() {
  const host = swarmHarnessHost || 'local';
  swarmHarnessBusy.antigravity = true;
  renderSwarmView(false);
  try {
    const payload = {action: 'swarm_harness_action', op: 'agy_logout', harness: 'antigravity'};
    if (host !== 'local') payload.host = host;
    const j = await postAction(payload);
    if (j && j.ok) {
      swarmApplyHarnessPayload(j, host);
      toast(j.message || 'D\u00e9connexion Antigravity effectu\u00e9e', 'ok', 3200);
    } else if (j && j.error) {
      toast(String(j.error), 'err', 4000);
    }
  } finally {
    delete swarmHarnessBusy.antigravity;
    renderSwarmView(false);
  }
}

async function swarmAgySaveCreds() {
  const host = swarmHarnessHost || 'local';
  const apiKey = (document.getElementById('swAgyApiKey')?.value || '').trim();
  const account = (document.getElementById('swAgyAccount')?.value || '').trim();
  const adcPath = (document.getElementById('swAgyAdcPath')?.value || '').trim();
  const payload = {action: 'swarm_harness_action', op: 'agy_set_credentials', harness: 'antigravity'};
  if (host !== 'local') payload.host = host;
  if (apiKey) payload.api_key = apiKey;
  payload.account = account;
  if (adcPath) payload.adc_path = adcPath;
  swarmHarnessBusy.antigravity = true;
  renderSwarmView(false);
  try {
    const j = await postAction(payload);
    if (j && j.ok) {
      swarmApplyHarnessPayload(j, host);
      const keys = Array.isArray(j.updated_keys) ? j.updated_keys.join(', ') : 'credentials';
      toast(`Credentials Antigravity enregistr\u00e9s (${keys})`, 'ok', 2800);
    } else if (j && j.error) {
      toast(String(j.error), 'err', 4000);
    }
  } finally {
    delete swarmHarnessBusy.antigravity;
    renderSwarmView(false);
  }
}

async function swarmAgyClearKey() {
  const host = swarmHarnessHost || 'local';
  const payload = {
    action: 'swarm_harness_action',
    op: 'agy_set_credentials',
    harness: 'antigravity',
    clear_api_key: true,
  };
  if (host !== 'local') payload.host = host;
  swarmHarnessBusy.antigravity = true;
  renderSwarmView(false);
  try {
    const j = await postAction(payload);
    if (j && j.ok) {
      swarmApplyHarnessPayload(j, host);
      toast('GEMINI_API_KEY supprim\u00e9e', 'ok', 2600);
    } else if (j && j.error) {
      toast(String(j.error), 'err', 4000);
    }
  } finally {
    delete swarmHarnessBusy.antigravity;
    renderSwarmView(false);
  }
}

function swarmAgyLoginHintClose() {
  swarmAgyLoginHint = null;
  renderSwarmView(false);
}

function swarmLoginKey(harness) {
  return (swarmHarnessHost || 'local') + ':' + harness;
}

function renderSwarmHarnessLoginBox(harness) {
  const st = swarmHarnessLogin[swarmLoginKey(harness)];
  if (!st) return '';
  const isDone = st.status === 'completed';
  const isErr = st.status === 'failed';
  const badgeCls = isDone ? 'sw-idle' : (isErr ? 'sw-off' : 'sw-busy');
  const badgeTxt = isDone ? 'Connect\u00e9' : (isErr ? '\u00c9chec' : 'En attente OAuth\u2026');
  const urlRow = st.login_url
    ? `<div class="sw-preset-row sw-mt6">
        <span>URL de connexion :</span>
        <a href="${esc(st.login_url)}" target="_blank" rel="noopener noreferrer" class="sw-login-url">${esc(st.login_url)}</a>
        <button type="button" data-act="swarm-harness-copy-url" data-url="${esc(st.login_url)}">Copier URL</button>
      </div>`
    : `<div class="sw-preset-row sw-mt6">
        <span>Commande interactive (si aucune URL n'appara\u00eet) :</span>
        <code>${esc(st.command || harness)}</code>
        <button type="button" data-act="swarm-harness-copy-url" data-url="${esc(st.command || harness)}">Copier commande</button>
      </div>`;
  const codeRow = (!isDone && st.session_id)
    ? `<div class="sw-toolbar sw-login-bar">
        <input id="swLoginCode_${esc(harness)}" aria-label="Coller le code / URL de retour OAuth" type="text" autocomplete="off" placeholder="Coller le code / URL de retour OAuth (si demand\u00e9)" class="sw-login-code" />
        <button type="button" class="primary" data-act="swarm-harness-login-code" data-harness="${esc(harness)}">Valider code</button>
        <button type="button" data-act="swarm-harness-login-poll" data-harness="${esc(harness)}">${ic('refresh')} V&eacute;rifier statut</button>
        <button type="button" data-act="swarm-harness-login-cancel" data-harness="${esc(harness)}">Annuler</button>
      </div>`
    : `<div class="sw-toolbar sw-mt8">
        <button type="button" data-act="swarm-harness-login-cancel" data-harness="${esc(harness)}">Fermer</button>
      </div>`;
  const outBlock = st.output
    ? `<pre class="sw-stream-pre sw-login-out">${escPre(st.output.slice(0, 2000))}</pre>`
    : '';
  return `<div class="sw-panel sw-login-panel">
    <div class="sw-panel-head">
      <span>Session OAuth &mdash; ${esc(harness)}</span>
      <span class="tag ${badgeCls}">${esc(badgeTxt)}</span>
    </div>
    <div class="sw-panel-body">
      ${st.error ? `<div class="sw-banner is-err sw-mb6"><span>${esc(st.error)}</span></div>` : ''}
      ${urlRow}
      ${codeRow}
      ${outBlock}
    </div>
  </div>`;
}

async function swarmHarnessLoginStart(harness) {
  if (!harness) return;
  const host = swarmHarnessHost || 'local';
  const payload = {action: 'swarm_harness_action', op: 'harness_login_start', harness};
  if (host !== 'local') payload.host = host;
  if (harness === 'antigravity') {
    const acc = (document.getElementById('swAgyAccount')?.value || '').trim();
    if (acc) payload.account = acc;
  } else if (harness === 'autoclaw') {
    const ag = (document.getElementById('swAcLoginAgent')?.value || '').trim();
    const prov = (document.getElementById('swAcLoginProvider')?.value || 'zai').trim();
    if (ag) payload.agent = ag;
    if (prov) payload.provider = prov;
  }
  swarmHarnessBusy[harness] = true;
  renderSwarmView(false);
  try {
    const j = await postAction(payload);
    if (j && j.ok) {
      swarmHarnessLogin[swarmLoginKey(harness)] = j;
      if (j.login_url) {
        toast(`URL de connexion ${harness} pr\u00eate \u2014 ouvre le lien dans ton navigateur`, 'ok', 3600);
      } else {
        toast(`Session ${harness} lanc\u00e9e (v\u00e9rifie la sortie / commande)`, 'info', 3200);
      }
    } else if (j && j.error) {
      toast(String(j.error), 'err', 4200);
    }
  } finally {
    delete swarmHarnessBusy[harness];
    renderSwarmView(false);
  }
}

async function swarmHarnessLoginPoll(harness) {
  const key = swarmLoginKey(harness);
  const cur = swarmHarnessLogin[key];
  if (!cur || !cur.session_id) return;
  const host = swarmHarnessHost || 'local';
  const payload = {action: 'swarm_harness_action', op: 'harness_login_poll', harness, session_id: cur.session_id};
  if (host !== 'local') payload.host = host;
  swarmHarnessBusy[harness] = true;
  renderSwarmView(false);
  try {
    const j = await postAction(payload);
    if (j && j.ok) {
      swarmHarnessLogin[key] = j;
      swarmApplyHarnessPayload(j, host);
      if (j.status === 'completed') {
        toast(`Connexion ${harness} r\u00e9ussie !`, 'ok', 3200);
      }
    } else if (j && j.error) {
      toast(String(j.error), 'err', 4000);
    }
  } finally {
    delete swarmHarnessBusy[harness];
    renderSwarmView(false);
  }
}

async function swarmHarnessLoginCode(harness) {
  const key = swarmLoginKey(harness);
  const cur = swarmHarnessLogin[key];
  if (!cur || !cur.session_id) return;
  const code = (document.getElementById('swLoginCode_' + harness)?.value || '').trim();
  if (!code) {
    toast('Colle d\u2019abord le code OAuth', 'err', 2600);
    return;
  }
  const host = swarmHarnessHost || 'local';
  const payload = {action: 'swarm_harness_action', op: 'harness_login_code', harness, session_id: cur.session_id, code};
  if (host !== 'local') payload.host = host;
  swarmHarnessBusy[harness] = true;
  renderSwarmView(false);
  try {
    const j = await postAction(payload);
    if (j && j.ok) {
      swarmHarnessLogin[key] = j;
      swarmApplyHarnessPayload(j, host);
      toast(j.status === 'completed' ? `Connexion ${harness} valid\u00e9e !` : 'Code envoy\u00e9, v\u00e9rifie le statut', 'ok', 3200);
    } else if (j && j.error) {
      toast(String(j.error), 'err', 4000);
    }
  } finally {
    delete swarmHarnessBusy[harness];
    renderSwarmView(false);
  }
}

async function swarmHarnessLoginCancel(harness) {
  const key = swarmLoginKey(harness);
  const cur = swarmHarnessLogin[key];
  delete swarmHarnessLogin[key];
  renderSwarmView(false);
  if (cur && cur.session_id && cur.status === 'pending') {
    const host = swarmHarnessHost || 'local';
    const payload = {action: 'swarm_harness_action', op: 'harness_login_cancel', harness, session_id: cur.session_id};
    if (host !== 'local') payload.host = host;
    await postAction(payload);
  }
}

async function swarmHarnessLogout(harness) {
  if (!harness) return;
  const host = swarmHarnessHost || 'local';
  const payload = {action: 'swarm_harness_action', op: 'harness_logout', harness};
  if (host !== 'local') payload.host = host;
  if (harness === 'autoclaw') {
    const ag = (document.getElementById('swAcLoginAgent')?.value || '').trim();
    if (ag) payload.agent = ag;
  }
  swarmHarnessBusy[harness] = true;
  renderSwarmView(false);
  try {
    const j = await postAction(payload);
    if (j && j.ok) {
      swarmApplyHarnessPayload(j, host);
      delete swarmHarnessLogin[swarmLoginKey(harness)];
      toast(j.message || `D\u00e9connexion ${harness} effectu\u00e9e`, 'ok', 3000);
    } else if (j && j.error) {
      toast(String(j.error), 'err', 4000);
    }
  } finally {
    delete swarmHarnessBusy[harness];
    renderSwarmView(false);
  }
}

function swarmHarnessCreateFrom(runner, cloneName) {
  swarmNewRunner = runner || 'hermes';
  swarmNewRunnerManual = true;
  swarmCreateOpen = true;
  swarmInspectedAgent = null;
  swarmTab = 'agents';
  renderSwarmView(false);
  if (cloneName) {
    const el = document.getElementById('swNewClone');
    if (el) el.value = cloneName;
  }
}

