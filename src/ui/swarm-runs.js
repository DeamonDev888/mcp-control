function swarmSyncParallelDraftFromDom() {
  const runners = document.querySelectorAll('.sw-par-runner');
  const agents = document.querySelectorAll('.sw-par-agent');
  const models = document.querySelectorAll('.sw-par-model');
  const prompts = document.querySelectorAll('.sw-par-prompt');
  if (!runners.length) return;
  swarmParallelDraft = [...runners].map((r, i) => ({
    runner: r.value.trim(),
    agentName: agents[i] ? agents[i].value.trim() : '',
    model: models[i] ? models[i].value.trim() : '',
    prompt: prompts[i] ? prompts[i].value : '',
  }));
}

function swarmParAdd() {
  swarmSyncParallelDraftFromDom();
  if (swarmParallelDraft.length >= 10) { toast('Maximum 10 t\u00e2ches en parall\u00e8le', 'err', 2500); return; }
  swarmParallelDraft.push({runner: 'claude', agentName: '', model: '', prompt: ''});
  renderSwarmView(false);
}

function swarmParDel(idx) {
  swarmSyncParallelDraftFromDom();
  if (swarmParallelDraft.length <= 1) return;
  swarmParallelDraft.splice(Number(idx), 1);
  renderSwarmView(false);
}

async function swarmParRun() {
  swarmSyncParallelDraftFromDom();
  const insts = (swarmData && swarmData.instances) || [];
  const inst = document.getElementById('swParInst')?.value || swarmSelectedInst || (insts.find(i => i.state === 'UP') || insts[0] || {}).id || '';
  if (!inst) { toast('Aucune instance Swarm disponible', 'err', 3000); return; }
  const tasks = swarmParallelDraft
    .filter(t => t.prompt && t.prompt.trim())
    .map((t, idx) => {
      const o = {runner: t.runner, prompt: t.prompt.trim(), taskId: 't-' + (idx + 1)};
      if (t.agentName) o.agentName = t.agentName;
      if (t.model) o.model = t.model;
      return o;
    });
  if (!tasks.length) { toast('Saisissez au moins un prompt', 'err', 2500); return; }
  const badRunner = tasks.map(t => swarmRunnerError(t.runner, 'Tâche ' + t.taskId)).find(Boolean);
  if (badRunner) { toast(badRunner, 'err', 3500); return; }
  const waitAll = !!document.getElementById('swParWait')?.checked;
  const j = await postAction({action: 'swarm_run_parallel', instance_id: inst, agents: tasks, waitAll});
  if (j && j.ok) {
    toast(`${tasks.length} agent${plS(tasks.length)} lanc\u00e9${plS(tasks.length)} en parall\u00e8le (${j.job_id})`, 'ok', 2800);
    swarmEnsurePoll();
    await swarmPollJobs();
  }
}

async function swarmBgRun() {
  const insts = (swarmData && swarmData.instances) || [];
  const inst = document.getElementById('swBgInst')?.value || swarmSelectedInst || (insts.find(i => i.state === 'UP') || insts[0] || {}).id || '';
  const runner = (document.getElementById('swBgRunner')?.value || '').trim();
  const agentName = (document.getElementById('swBgAgent')?.value || '').trim();
  const archetype = document.getElementById('swBgArch')?.value || '';
  const model = (document.getElementById('swBgModel')?.value || '').trim();
  const workPath = (document.getElementById('swBgPath')?.value || '').trim();
  const verify = !!document.getElementById('swBgVerify')?.checked;
  const pEl = document.getElementById('swBgPrompt');
  const prompt = (pEl && pEl.value || '').trim();
  if (!inst) { toast('Aucune instance Swarm disponible', 'err', 3000); return; }
  const runnerErr = swarmRunnerError(runner);
  if (runnerErr) { toast(runnerErr, 'err', 3500); return; }
  if (!prompt) { toast('Prompt requis', 'err', 2200); return; }
  const payload = {action: 'swarm_run_agent', instance_id: inst, runner, prompt, background: true};
  if (agentName) payload.agentName = agentName;
  else if (archetype) payload.archetype = archetype;
  if (model) payload.model = model;
  if (workPath) payload.path = workPath;
  if (verify) payload.verify = true;
  const j = await postAction(payload);
  if (j && j.ok) {
    if (pEl) pEl.value = '';
    const rid = (j.data && j.data.runId) || '';
    toast(`Run lanc\u00e9 en arri\u00e8re-plan${rid ? ' (' + rid + ')' : ''}`, 'ok', 2600);
    await swarmRefresh(false);
  }
}

async function swarmRunCtrl(instId, op, runId, agentName, sinceTimestamp) {
  const payload = {action: 'swarm_agent_control', instance_id: instId, op};
  if (runId) payload.runId = runId;
  if (agentName) payload.agentName = agentName;
  if (sinceTimestamp != null) payload.sinceTimestamp = sinceTimestamp;
  if (op === 'wait') payload.timeoutMs = 15000;
  const j = await postAction(payload);
  if (j && j.ok) {
    if (op === 'stream') {
      const d = j.data || {};
      const chunk = typeof d.output === 'string' ? d.output : (typeof d === 'string' ? d : JSON.stringify(d, null, 2));
      const prevText = (sinceTimestamp != null && swarmStreamOut && swarmStreamOut.runId === runId) ? swarmStreamOut.text : '';
      swarmStreamOut = {
        instId,
        runId,
        agentName,
        status: d.status || '',
        isComplete: Boolean(d.isComplete),
        timestamp: d.timestamp || Date.now(),
        text: (prevText ? (prevText + chunk) : chunk) || '(sortie vide)',
      };
      if (activeView === 'swarm' && swarmTab !== 'runs') swarmTab = 'runs';
      renderSwarmView(false);
    } else if (op === 'status' || op === 'wait') {
      const d = j.data || {};
      swarmStreamOut = {
        instId,
        runId,
        agentName,
        status: d.status || op,
        isComplete: d.status !== 'running',
        timestamp: Date.now(),
        text: JSON.stringify(d, null, 2),
      };
      if (activeView === 'swarm' && swarmTab !== 'runs') swarmTab = 'runs';
      renderSwarmView(false);
      if (op === 'wait') await swarmRefresh(false);
    } else if (op === 'kill') {
      toast('Run interrompu', 'ok', 2200);
      await swarmRefresh(false);
    }
  }
}

function swarmStreamMore() {
  if (!swarmStreamOut || !swarmStreamOut.instId) return;
  swarmRunCtrl(swarmStreamOut.instId, 'stream', swarmStreamOut.runId, swarmStreamOut.agentName, swarmStreamOut.timestamp || 0);
}

function swarmStreamClose() {
  swarmStreamOut = null;
  renderSwarmView(false);
}

function swarmToggleLive() {
  swarmLive = !swarmLive;
  renderSwarmView(false);
}

async function swarmSyncLogos() {
  toast('Synchronisation des logos Swarm\u2026', 'ok', 1800);
  const j = await postAction({action: 'swarm_sync_logos'});
  if (j && j.ok) {
    const msg = j.updated > 0
      ? `Logos mis \u00e0 jour : ${j.updated} (${j.unchanged} inchang\u00e9s)`
      : `Logos d\u00e9j\u00e0 \u00e0 jour (${j.unchanged} v\u00e9rifi\u00e9s)`;
    toast(msg, 'ok', 2800);
    await load();
    swarmRerenderActive(false);
  }
}

function swarmSetA2aFilter(mode) {
  swarmA2aFilter = mode || 'all';
  renderSwarmView(false);
}

async function swarmSendA2a() {
  const from = (document.getElementById('swA2aFrom')?.value || '').trim() || 'mcp-control';
  const toId = document.getElementById('swA2aTo')?.value || '';
  const viaRaw = (document.getElementById('swA2aVia')?.value || '').trim();
  const promptEl = document.getElementById('swA2aPrompt');
  const prompt = (promptEl?.value || '').trim();
  if (!toId) { toast('Aucun agent r\u00e9sident UP s\u00e9lectionn\u00e9', 'err', 2500); return; }
  if (!prompt) { toast('Message A2A vide', 'err', 2200); return; }
  const via = viaRaw ? viaRaw.split(',').map(s => s.trim()).filter(Boolean) : [];
  const resObj = ((swarmData && swarmData.residents) || []).find(r => r.id === toId);
  const toName = (resObj && (resObj.agent || resObj.label)) || toId;

  swarmA2aEvents.unshift({
    ts: Date.now(),
    kind: 'a2a',
    from,
    to: toName,
    via,
    meta: 'envoy\u00e9',
    body: prompt,
    err: false,
  });
  if (swarmA2aEvents.length > 60) swarmA2aEvents.length = 60;
  if (promptEl) promptEl.value = '';
  renderSwarmView(false);

  const payload = {action: 'swarm_resident_ask', server_id: toId, prompt, from};
  if (via.length) payload.via = via;
  const j = await postAction(payload);
  if (j && j.ok) {
    toast(`Message A2A envoy\u00e9 vers ${toName}`, 'ok', 2200);
    swarmEnsurePoll();
    await swarmPollJobs();
  }
}

