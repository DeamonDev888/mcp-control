/* Convertit les entrées du journal `history` de Swarm-control en messages UI. */
function swarmEntriesToMessages(entries, fallbackAgent) {
  const msgs = [];
  for (const e of (entries || [])) {
    const ts = e.ts || Date.now();
    const fromWho = e.from || 'utilisateur';
    const viaTxt = (Array.isArray(e.via) && e.via.length) ? (' \u00b7 via ' + e.via.join(' \u2192 ')) : '';
    const dateStr = e.ts ? new Date(e.ts).toLocaleTimeString('fr-FR', {hour: '2-digit', minute: '2-digit', second: '2-digit'}) : '';
    if (e.prompt) {
      msgs.push({
        ts,
        role: 'user',
        title: fromWho,
        meta: dateStr + viaTxt,
        text: String(e.prompt),
        err: false,
        fromJournal: true,
      });
    }
    const metaParts = [];
    if (dateStr) metaParts.push(dateStr);
    if (e.durationMs != null) metaParts.push(e.durationMs + ' ms');
    if (e.queuedMs != null && e.queuedMs > 0) metaParts.push('file ' + e.queuedMs + ' ms');
    if (e.sessionId) metaParts.push('session ' + String(e.sessionId).slice(0, 12));
    const hasErr = Boolean(e.error);
    const replyTxt = hasErr ? String(e.error) : (e.reply != null ? String(e.reply) : '');
    if (replyTxt || hasErr) {
      msgs.push({
        ts: ts + 1,
        role: 'agent',
        title: e.agent || fallbackAgent || 'agent',
        meta: metaParts.join(' \u00b7 '),
        text: replyTxt,
        err: hasErr,
        fromJournal: true,
      });
    }
  }
  return msgs;
}

async function swarmEnsureResidentHistory(serverId) {
  if (!serverId) return;
  const st = swarmHistLoaded[serverId];
  if (st && st.loaded) return;
  const srv = (state && state.servers || []).find(s => s.id === serverId);
  if (srv && srv.state !== 'UP') return;
  swarmHistLoaded[serverId] = {loaded: true, oldestTs: null, hasMore: false};
  const j = await postAction({action: 'swarm_resident_history', server_id: serverId, limit: 30}, {quiet: true});
  if (!j || !j.ok || !j.data) return;
  const entries = j.data.entries || [];
  if (!entries.length) return;
  const oldest = entries[0] && entries[0].ts ? entries[0].ts : null;
  swarmHistLoaded[serverId] = {
    loaded: true,
    oldestTs: oldest,
    hasMore: entries.length >= 30 && oldest != null,
  };
  const key = 'res:' + serverId;
  const existing = swarmFeedFor(key).filter(m => !m.fromJournal);
  const journalMsgs = swarmEntriesToMessages(entries, j.data.agent);
  swarmFeedsByTarget[key] = journalMsgs.concat(existing);
  swarmRerenderActive();
}

async function swarmLoadMoreHistory(serverId) {
  const info = swarmHistLoaded[serverId];
  if (!serverId || !info || !info.oldestTs) return;
  const j = await postAction({
    action: 'swarm_resident_history',
    server_id: serverId,
    limit: 30,
    before: info.oldestTs,
  });
  if (!j || !j.ok || !j.data) return;
  const entries = j.data.entries || [];
  const oldest = entries.length && entries[0].ts ? entries[0].ts : null;
  swarmHistLoaded[serverId] = {
    loaded: true,
    oldestTs: oldest,
    hasMore: entries.length >= 30 && oldest != null,
  };
  if (!entries.length) {
    toast('Aucun tour plus ancien', 'ok', 1800);
    swarmRerenderActive();
    return;
  }
  const key = 'res:' + serverId;
  const olderMsgs = swarmEntriesToMessages(entries, j.data.agent);
  swarmFeedsByTarget[key] = olderMsgs.concat(swarmFeedFor(key));
  swarmRerenderActive();
}

async function swarmFetchResLogs(serverId, quiet) {
  if (!serverId) return;
  const j = await postAction({action: 'swarm_resident_logs', server_id: serverId, tail: 16384}, {quiet: !!quiet});
  if (j && j.ok && j.data) {
    const cur = swarmResLogsOpen[serverId] || {open: true};
    swarmResLogsOpen[serverId] = {
      open: cur.open,
      output: j.data.output || '',
      live: !!j.data.live,
      bytes: j.data.bytes || 0,
    };
    swarmRerenderActive();
  }
}

async function swarmToggleResLogs(serverId) {
  if (!serverId) return;
  const cur = swarmResLogsOpen[serverId];
  if (cur && cur.open) {
    cur.open = false;
    swarmRerenderActive();
    return;
  }
  swarmResLogsOpen[serverId] = {open: true, output: 'Chargement des logs\u2026', live: false, bytes: 0};
  swarmRerenderActive();
  await swarmFetchResLogs(serverId, false);
}

async function swarmResSessionReset(serverId) {
  if (!serverId) return;
  const ok = await askConfirm({
    title: 'R\u00e9initialiser la session de l\'agent ?',
    msg: 'L\'identifiant de session courant sera oubli\u00e9.',
    detail: 'Le prochain tour repartira sur une nouvelle session vierge (l\'historique JSONL sur disque est conserv\u00e9).',
    okLabel: 'Nouvelle session',
  });
  if (!ok) return;
  const j = await postAction({action: 'swarm_resident_session', server_id: serverId, op: 'reset'});
  if (j && j.ok) {
    toast('Session r\u00e9initialis\u00e9e \u2014 le prochain tour repartira \u00e0 neuf', 'ok', 2800);
    await swarmResStatus(serverId);
  }
}

async function swarmResSessionSet(serverId) {
  if (!serverId) return;
  const res = await askConfirm({
    title: 'Forcer / reprendre une session',
    msg: 'Indiquez l\'identifiant exact de la session \u00e0 associer \u00e0 cet agent r\u00e9sident :',
    inputs: [{id: 'sid', label: 'Identifiant de session', placeholder: 'ex. sess-... ou UUID Claude/Hermes'}],
    okLabel: 'Appliquer',
  });
  const sid = res && typeof res === 'object' ? (res.sid || '').trim() : '';
  if (!sid) return;
  const j = await postAction({action: 'swarm_resident_session', server_id: serverId, op: 'set', session_id: sid});
  if (j && j.ok) {
    toast(`Session active : ${sid}`, 'ok', 2600);
    await swarmResStatus(serverId);
  }
}

async function swarmChangeAgentClass(el) {
  if (!el) return;
  const cls = el.value || '';
  const agent = el.dataset.agent || '';
  const serverId = el.dataset.id || '';
  const instId = el.dataset.inst || '';
  const runner = el.dataset.runner || '';
  const payload = {action: 'swarm_set_agent_class', class: cls};
  if (agent) payload.agent = agent;
  if (serverId) payload.server_id = serverId;
  if (instId) payload.instance_id = instId;
  if (runner) payload.runner = runner;
  const j = await postAction(payload);
  if (j && j.ok) {
    toast(`Classe mise \u00e0 jour : ${j.class || 'auto'}`, 'ok', 2000);
    await load();
    await swarmRefresh(false);
  }
}

async function swarmFollowResidentUrl(url, agentName, instId) {
  if (!url) return;
  let port = 0;
  let path = '/mcp';
  let urlHost = '';
  try {
    const u = new URL(url);
    port = Number(u.port);
    path = u.pathname || '/mcp';
    urlHost = u.hostname || '';
  } catch (_) {}
  if (!port) { toast('URL r\u00e9sident invalide', 'err', 2500); return; }
  const payload = {
    action: 'add',
    label: 'swarm-' + (agentName || port),
    transport: 'http',
    port,
    path,
  };
  const instSrv = instId && typeof byId === 'function' ? byId(instId) : null;
  if (instSrv && instSrv.via_ssh && instSrv.transport_info && instSrv.transport_info.host) {
    payload.host = instSrv.transport_info.host;
    payload.via_ssh = true;
  } else if (urlHost && !isLoopbackHost(urlHost)) {
    payload.host = urlHost;
  }
  const j = await postAction(payload);
  if (j && j.ok) {
    toast(`R\u00e9sident swarm-${agentName || port} suivi dans MCP Control`, 'ok', 2500);
    await load();
    await swarmRefresh(false);
  }
}

function swarmResHasCap(serverId, cap, toolName) {
  const resEntry = ((swarmData && swarmData.residents) || []).find(r => r.id === serverId);
  if (resEntry && resEntry[cap] != null) return Boolean(resEntry[cap]);
  const srv = (state && state.servers || []).find(s => s.id === serverId);
  const tools = (srv && srv.tools_list) || (detailCache && detailCache.id === serverId && detailCache.tools_list) || null;
  if (Array.isArray(tools) && toolName) return tools.some(t => t && t.name === toolName);
  return false;
}

async function swarmResReload(serverId) {
  if (!serverId) return;
  const j = await postAction({action: 'swarm_resident_reload', server_id: serverId});
  if (j && j.ok) {
    const reloaded = Boolean(j.data && j.data.reloaded);
    toast(reloaded ? 'Variables .env recharg\u00e9es \u00e0 chaud' : 'Variables .env d\u00e9j\u00e0 \u00e0 jour', 'ok', 2400);
  }
}

function swarmToggleResMemory(serverId) {
  if (!serverId) return;
  const cur = swarmResMemOpen[serverId];
  if (cur && cur.open) {
    cur.open = false;
  } else {
    swarmResMemOpen[serverId] = Object.assign({open: true, scope: 'self', query: '', results: [], loading: false, err: ''}, cur || {}, {open: true});
  }
  swarmRerenderActive();
}

async function swarmSearchResMemory(serverId) {
  if (!serverId) return;
  const qEl = document.getElementById('swMemQuery_' + serverId);
  const scEl = document.getElementById('swMemScope_' + serverId);
  const query = (qEl && qEl.value || '').trim();
  const scope = (scEl && scEl.value) || 'self';
  if (!query) { toast('Saisissez des mots-cl\u00e9s de recherche', 'err', 2200); return; }
  swarmResMemOpen[serverId] = {open: true, scope, query, results: [], loading: true, err: ''};
  swarmRerenderActive();
  const j = await postAction({action: 'swarm_resident_memory_search', server_id: serverId, query, scope, limit: 25}, {quiet: true});
  if (j && j.ok && j.data) {
    swarmResMemOpen[serverId] = {
      open: true,
      scope: j.data.scope || scope,
      query,
      results: Array.isArray(j.data.results) ? j.data.results : [],
      loading: false,
      err: '',
    };
  } else {
    swarmResMemOpen[serverId] = {
      open: true,
      scope,
      query,
      results: [],
      loading: false,
      err: (j && j.error) || 'Erreur de recherche m\u00e9moire',
    };
  }
  swarmRerenderActive();
}

async function swarmStoreResMemory(serverId) {
  if (!serverId) return;
  const tEl = document.getElementById('swMemText_' + serverId);
  const tagEl = document.getElementById('swMemTags_' + serverId);
  const text = (tEl && tEl.value || '').trim();
  const tagsRaw = (tagEl && tagEl.value || '').trim();
  if (!text) { toast('Texte \u00e0 m\u00e9moriser requis', 'err', 2200); return; }
  const tags = tagsRaw ? tagsRaw.split(',').map(s => s.trim()).filter(Boolean).slice(0, 32) : [];
  const payload = {action: 'swarm_resident_memory_store', server_id: serverId, text};
  if (tags.length) payload.tags = tags;
  const j = await postAction(payload);
  if (j && j.ok) {
    if (tEl) tEl.value = '';
    if (tagEl) tagEl.value = '';
    toast('Souvenir enregistr\u00e9 (' + ((j.data && j.data.id) || 'ok') + ')', 'ok', 2200);
    const cur = swarmResMemOpen[serverId];
    if (cur && cur.query) {
      await swarmSearchResMemory(serverId);
    } else {
      swarmRerenderActive();
    }
  }
}

async function swarmForgetResMemory(serverId, memId) {
  if (!serverId || !memId) return;
  const j = await postAction({action: 'swarm_resident_memory_forget', server_id: serverId, id: memId});
  if (j && j.ok) {
    const cur = swarmResMemOpen[serverId];
    if (cur && Array.isArray(cur.results)) {
      cur.results = cur.results.filter(m => m.id !== memId);
    }
    toast((j.data && j.data.ok === false) ? 'Souvenir d\u00e9j\u00e0 absent' : 'Souvenir oubli\u00e9', 'ok', 2000);
    swarmRerenderActive();
  }
}

async function swarmPollJobs() {
  const j = await postAction({action: 'swarm_job_status'}, {quiet: true});
  if (!j || !j.ok || !swarmData) return;
  const prev = new Map((swarmData.jobs || []).map(x => [x.id, x]));
  swarmData.jobs = j.jobs || [];
  swarmReleverBientot();
  let completedAny = false;
  for (const job of swarmData.jobs) {
    const old = prev.get(job.id);
    if (old && old.status === 'running' && job.status !== 'running') {
      completedAny = true;
      const feedKey = job.kind === 'ask'
        ? ('res:' + job.server_id)
        : (job.kind === 'run_agent'
            ? (job.agent ? ('inst:' + job.server_id + ':' + job.agent) : ('arch:' + job.server_id))
            : swarmConsoleTarget);
      if (job.kind === 'ask' || job.kind === 'run_agent') {
        const feed = swarmFeedFor(feedKey);
        if (job.status === 'done' && job.result) {
          const r = job.result;
          const metaParts = [];
          if (r.durationMs != null) metaParts.push(r.durationMs + ' ms');
          if (r.queuedMs != null && r.queuedMs > 0) metaParts.push('file ' + r.queuedMs + ' ms');
          if (r.sessionId) metaParts.push('session ' + r.sessionId);
          if (r.via && r.via.length) metaParts.push('via ' + r.via.join(' \u2192 '));
          if (r.routedTo && r.routedTo.instance) metaParts.push('rout\u00e9 ' + r.routedTo.instance);
          let bodyTxt = typeof r.reply === 'string' ? r.reply : (typeof r.result === 'string' ? r.result : (typeof r.output === 'string' ? r.output : JSON.stringify(r, null, 2)));
          if (r.verified) bodyTxt += '\n\n[Verifier] ' + r.verified;
          if (r.verifiedError) bodyTxt += '\n\n[Verifier erreur] ' + r.verifiedError;
          feed.push({
            ts: Date.now(),
            role: 'agent',
            title: r.agent || job.agent || job.server_id,
            meta: metaParts.join(' \u00b7 '),
            text: bodyTxt,
            err: false,
          });
        } else {
          feed.push({
            ts: Date.now(),
            role: 'agent',
            title: job.agent || job.server_id,
            meta: 'erreur',
            text: job.error || 'erreur inconnue',
            err: true,
          });
        }
      } else if (job.kind === 'bridge_send') {
        const bPort = Number(String(job.server_id || '').replace(/^bridge:/, '')) || 0;
        for (const sid of Object.keys(swarmResBridgeOpen)) {
          if (swarmResBridgeOpen[sid] && swarmResBridgeOpen[sid].port === bPort) {
            swarmResBridgeOpen[sid].open = true;
            swarmResBridgeOpen[sid].out = job.status === 'done'
              ? JSON.stringify(job.result || {}, null, 2)
              : ('Erreur bridge : ' + (job.error || 'inconnue'));
          }
        }
        toast(job.status === 'done' ? `Bridge :${bPort} (/send) OK` : `Bridge :${bPort} : ${job.error || 'erreur'}`, job.status === 'done' ? 'ok' : 'err', 3000);
      } else if (job.status === 'done') {
        toast(`T\u00e2che Swarm ${job.id} termin\u00e9e`, 'ok', 2500);
      } else {
        toast(`T\u00e2che Swarm ${job.id} : ${job.error || 'erreur'}`, 'err', 4000);
      }
    }
  }
  if (completedAny) {
    swarmRerenderActive(false);
    swarmRefresh(false);
  } else {
    swarmRerenderActive(true);
  }
}

