function swarmAutoclawActiveInstId() {
  const insts = (swarmData && swarmData.instances) || [];
  const up = insts.find(i => i.id === swarmSelectedInst && i.state === 'UP') || insts.find(i => i.state === 'UP');
  return up ? up.id : '';
}

function renderSwarmAutoclawTab(insts, agents) {
  const meta = swarmAutoclawMeta();
  const profiles = swarmAutoclawProfiles();
  const models = swarmAutoclawModels();
  const upInstId = swarmAutoclawActiveInstId();
  const linkedMap = new Map();
  for (const a of (agents || [])) {
    if (a.runner === 'autoclaw' && a.name) {
      linkedMap.set(a.name.toLowerCase(), a);
    }
  }

  const runningCount = profiles.filter(p => swarmAutoclawIsRunning(p)).length;
  const connectedCount = profiles.filter(p => Boolean(swarmAutoclawAccountLabel(p))).length;
  const linkedCount = profiles.filter(p => linkedMap.has(String(p.name || '').toLowerCase())).length;

  const q = (swarmAutoclawSearch || '').trim().toLowerCase();
  const filtered = profiles.filter(p => {
    const nm = String(p.name || '');
    const acc = swarmAutoclawAccountLabel(p);
    const isRun = swarmAutoclawIsRunning(p);
    const isLinked = linkedMap.has(nm.toLowerCase());
    if (swarmAutoclawFilter === 'running' && !isRun) return false;
    if (swarmAutoclawFilter === 'connected' && !acc) return false;
    if (swarmAutoclawFilter === 'unlinked' && isLinked) return false;
    if (q && !(nm.toLowerCase().includes(q) || acc.toLowerCase().includes(q) || String(p.provider || '').toLowerCase().includes(q))) {
      return false;
    }
    return true;
  });

  const doctorHtml = swarmAutoclawDoctor ? `<div class="sw-panel sw-ac-detail">
    <div class="sw-panel-head">
      <span>Diagnostic Zcode (doctor)</span>
      <button type="button" data-act="swarm-ac-doctor-close">Fermer</button>
    </div>
    <div class="sw-panel-body">
      <pre class="sw-stream-pre">${escPre(typeof swarmAutoclawDoctor === 'string' ? swarmAutoclawDoctor : JSON.stringify(swarmAutoclawDoctor, null, 2))}</pre>
    </div>
  </div>` : '';

  const inspectHtml = swarmAutoclawInspect ? `<div class="sw-panel sw-ac-detail">
    <div class="sw-panel-head">
      <span>Inspection du profil &laquo;&nbsp;${esc(swarmAutoclawInspect.name || '')}&nbsp;&raquo;</span>
      <button type="button" data-act="swarm-ac-inspect-close">Fermer</button>
    </div>
    <div class="sw-panel-body">
      <pre class="sw-stream-pre">${escPre(JSON.stringify(swarmAutoclawInspect.data, null, 2))}</pre>
    </div>
  </div>` : '';

  const rowsHtml = filtered.length
    ? `<div class="sw-ac-grid">${filtered.map(p => {
        const nm = String(p.name || '');
        const acc = swarmAutoclawAccountLabel(p);
        const isRun = swarmAutoclawIsRunning(p);
        const linkedAg = linkedMap.get(nm.toLowerCase()) || null;
        const busy = Boolean(swarmAutoclawBusy[nm]);
        const mCount = typeof p.models === 'number' ? p.models : (Array.isArray(p.models) ? p.models.length : 0);
        const prov = p.provider || (p.account && p.account.provider) || '';
        return `<div class="sw-ac-card ${isRun ? 'is-running' : ''}">
          <div class="sw-ac-card-head">
            <div class="sw-ac-card-id">
              ${swarmRunnerIcon('autoclaw', 'lg')}
              <span class="nm" title="${esc(p.path || nm)}">${esc(nm)}</span>
            </div>
            <span class="sw-status-pill ${isRun ? 'is-live' : 'is-idle'}"><span class="sw-status-dot" aria-hidden="true"></span>${isRun ? 'OUVERTE' : 'Ferm\u00e9e'}</span>
          </div>
          <div class="sw-card-meta">
            ${acc ? `<span class="tag sw-idle" title="${esc(acc)}">${esc(acc)}</span>` : '<span class="d-meta-pill">non connect\u00e9</span>'}
            ${prov ? `<span class="d-meta-pill">${esc(prov)}</span>` : ''}
            ${mCount ? `<span class="d-meta-pill">${esc(String(mCount))} mod&egrave;les</span>` : ''}
            ${linkedAg ? '<span class="tag swarm-res">agent li&eacute;</span>' : ''}
          </div>
          <div class="sw-card-acts">
            ${isRun
              ? `<button type="button" class="danger" data-act="swarm-ac-stop" data-profile="${esc(nm)}" ${(!upInstId || busy) ? 'disabled' : ''}>${ic('stop')} Fermer</button>`
              : `<button type="button" class="primary" data-act="swarm-ac-launch" data-profile="${esc(nm)}" ${(!upInstId || busy) ? 'disabled' : ''}>${ic('external')} Ouvrir</button>`}
            ${linkedAg
              ? `<button type="button" data-act="swarm-inspect-agent" data-inst="${esc(linkedAg._instanceId || upInstId)}" data-name="${esc(linkedAg.name)}" data-runner="autoclaw">${ic('gear')} G&eacute;rer</button>`
              : `<button type="button" data-act="swarm-ac-adopt" data-profile="${esc(nm)}" ${(!upInstId || busy) ? 'disabled' : ''}>+ Adopter</button>`}
            <button type="button" data-act="swarm-ac-inspect" data-profile="${esc(nm)}" ${(!upInstId || busy) ? 'disabled' : ''}>Inspecter</button>
            <button type="button" class="danger sw-btn-del" data-act="swarm-ac-purge" data-profile="${esc(nm)}" ${(!upInstId || busy || isRun || Boolean(linkedAg)) ? 'disabled' : ''} aria-label="Purger ${esc(nm)}" title="${isRun ? 'Fermez la fen\u00eatre avant de purger' : (linkedAg ? 'Supprimez d\'abord l\'agent li\u00e9' : 'Purger d\u00e9finitivement le profil')}">${ic('trash')}</button>
          </div>
        </div>`;
      }).join('')}</div>`
    : `<div class="sw-empty">${profiles.length ? 'Aucun profil Zcode ne correspond aux filtres courants.' : 'Aucun profil Zcode d\u00e9tect\u00e9 dans le dossier des profils.'}</div>`;

  return `<div class="sw-ac-wrap">
    <div class="sw-ac-banner">
      <div class="sw-ac-banner-l">
        <span title="${esc(meta.installHint || '')}" class="tag ${meta.installed === false ? 'sw-off' : 'sw-idle'}">${meta.installed === false ? 'Zcode absent' : ('Zcode' + (meta.version ? ' v' + esc(meta.version) : ' install\u00e9'))}</span>
        <span class="tag ${meta.engineInstalled === false ? 'sw-off' : 'swarm-res'}">${meta.engineInstalled === false ? 'zcode.cjs absent' : 'moteur zcode.cjs pr\u00eat'}</span>
        <span class="d-meta-pill">${esc(String(profiles.length))} profil${plS(profiles.length)}</span>
        <span class="d-meta-pill">${esc(String(connectedCount))} connect&eacute;${plS(connectedCount)}</span>
        <span class="d-meta-pill">${esc(String(runningCount))} fen&ecirc;tre${plS(runningCount)}</span>
        <span class="d-meta-pill">${esc(String(linkedCount))} agent${plS(linkedCount)} li&eacute;${plS(linkedCount)}</span>
        ${meta.profilesRoot ? `<span class="srow-pill" title="${esc(meta.profilesRoot)}">${esc(meta.profilesRoot)}</span>` : ''}
      </div>
      <div class="sw-toolbar">
        <button type="button" data-act="swarm-ac-refresh">${ic('refresh')} Actualiser</button>
        <button type="button" data-act="swarm-ac-doctor" ${!upInstId ? 'disabled' : ''}>${ic('activity')} Doctor</button>
      </div>
    </div>

    ${models.length ? `<div class="sw-preset-row"><span>Mod&egrave;les Z.AI (${esc(String(models.length))}) :</span>${models.slice(0, 10).map(m => `<span class="d-meta-pill" title="${esc(m.id)}">${esc(m.label || m.name || m.id)}${m.credit ? ' \u00b7 ' + esc(m.credit) : ''}</span>`).join('')}</div>` : ''}

    ${doctorHtml}
    ${inspectHtml}

    <div class="sw-filter-bar">
      <div class="sw-toolbar">
        <div class="sw-search-wrap">
          ${ic('search')}
          <input id="swAcSearch" placeholder="Rechercher un profil ou un compte\u2026" value="${esc(swarmAutoclawSearch)}" data-act="swarm-ac-search" aria-label="Rechercher un profil Zcode">
        </div>
        <button type="button" class="exp-pill ${swarmAutoclawFilter === 'all' ? 'sel' : ''}" data-act="swarm-ac-filter" data-mode="all">Tous (${esc(String(profiles.length))})</button>
        <button type="button" class="exp-pill ${swarmAutoclawFilter === 'running' ? 'sel' : ''}" data-act="swarm-ac-filter" data-mode="running">Ouvertes (${esc(String(runningCount))})</button>
        <button type="button" class="exp-pill ${swarmAutoclawFilter === 'connected' ? 'sel' : ''}" data-act="swarm-ac-filter" data-mode="connected">Connect&eacute;s (${esc(String(connectedCount))})</button>
        <button type="button" class="exp-pill ${swarmAutoclawFilter === 'unlinked' ? 'sel' : ''}" data-act="swarm-ac-filter" data-mode="unlinked">Sans agent (${esc(String(Math.max(0, profiles.length - linkedCount)))})</button>
      </div>
    </div>

    ${rowsHtml}
  </div>`;
}

function swarmAcSetFilter(mode) {
  swarmAutoclawFilter = mode || 'all';
  renderSwarmView(false);
}

function swarmAcSearchChange() {
  const el = document.getElementById('swAcSearch');
  const selStart = el && typeof el.selectionStart === 'number' ? el.selectionStart : null;
  const selEnd = el && typeof el.selectionEnd === 'number' ? el.selectionEnd : null;
  swarmAutoclawSearch = el ? el.value : '';
  renderSwarmView(false);
  const after = document.getElementById('swAcSearch');
  if (after) {
    after.focus();
    if (selStart != null && selEnd != null) {
      try { after.setSelectionRange(selStart, selEnd); } catch (_) {}
    }
  }
}

async function swarmAcRefresh() {
  const instId = swarmAutoclawActiveInstId();
  const payload = instId
    ? {action: 'swarm_autoclaw', instance_id: instId, op: 'list'}
    : {action: 'swarm_autoclaw', op: 'meta'};
  const j = await postAction(payload);
  if (j && j.ok && j.data) {
    swarmAutoclawLive = j.data;
    toast('Profils Zcode actualis\u00e9s', 'ok', 2000);
    renderSwarmView(false);
  }
}

async function swarmAcDoctor() {
  const instId = swarmAutoclawActiveInstId();
  if (!instId) { toast('Aucune instance Swarm UP disponible', 'err', 2600); return; }
  const j = await postAction({action: 'swarm_autoclaw', instance_id: instId, op: 'doctor'});
  if (j && j.ok) {
    swarmAutoclawDoctor = j.data || {ok: true};
    renderSwarmView(false);
  }
}

function swarmAcDoctorClose() {
  swarmAutoclawDoctor = null;
  renderSwarmView(false);
}

async function swarmAcInspect(profile) {
  const instId = swarmAutoclawActiveInstId();
  if (!instId || !profile) { toast('Instance Swarm ou profil manquant', 'err', 2500); return; }
  const j = await postAction({action: 'swarm_autoclaw', instance_id: instId, op: 'inspect', profile});
  if (j && j.ok) {
    swarmAutoclawInspect = {name: profile, data: j.data};
    renderSwarmView(false);
  }
}

function swarmAcInspectClose() {
  swarmAutoclawInspect = null;
  renderSwarmView(false);
}

async function swarmAcAction(op, profile) {
  const instId = swarmAutoclawActiveInstId();
  if (!instId || !profile) { toast('Instance Swarm UP ou profil manquant', 'err', 2600); return; }
  swarmAutoclawBusy[profile] = true;
  renderSwarmView(false);
  try {
    const payload = {action: 'swarm_autoclaw', instance_id: instId, op, profile};
    if (op === 'stop') payload.force = true;
    const j = await postAction(payload);
    if (j && j.ok) {
      const msg = op === 'launch'
        ? `Fen\u00eatre Zcode ouverte pour \u00ab ${profile} \u00bb`
        : (op === 'stop'
            ? `Fen\u00eatre Zcode ferm\u00e9e pour \u00ab ${profile} \u00bb`
            : `Profil \u00ab ${profile} \u00bb adopt\u00e9 comme agent autoclaw`);
      toast(msg, 'ok', 2600);
      swarmAutoclawLive = null;
      await swarmRefresh(false);
    }
  } finally {
    delete swarmAutoclawBusy[profile];
    renderSwarmView(false);
  }
}

async function swarmAcPurge(profile) {
  const instId = swarmAutoclawActiveInstId();
  if (!instId || !profile) { toast('Instance Swarm UP ou profil manquant', 'err', 2600); return; }
  const ok = await askConfirm({
    title: `Purger le profil Zcode \u00ab ${profile} \u00bb ?`,
    msg: 'Supprime d\u00e9finitivement le dossier du profil (compte et donn\u00e9es locales Zcode). Action irr\u00e9versible.',
    okLabel: 'Purger d\u00e9finitivement',
    danger: true,
  });
  if (!ok) return;
  swarmAutoclawBusy[profile] = true;
  renderSwarmView(false);
  try {
    const j = await postAction({action: 'swarm_autoclaw', instance_id: instId, op: 'purge', profile});
    if (j && j.ok) {
      toast(`Profil Zcode \u00ab ${profile} \u00bb purg\u00e9`, 'ok', 2600);
      swarmAutoclawLive = null;
      if (swarmAutoclawInspect && swarmAutoclawInspect.name === profile) swarmAutoclawInspect = null;
      await swarmRefresh(false);
    }
  } finally {
    delete swarmAutoclawBusy[profile];
    renderSwarmView(false);
  }
}

