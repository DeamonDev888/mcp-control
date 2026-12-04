/* ===== Onglet Swarm Control (instances admin + agents MCP résidents) =====
   Dépend des helpers globaux de app.js : postAction, esc, escPre, ic, toast,
   askConfirm, load, state, selectedId, activeView, swarmLogoUrl.
   CSP stricte : aucun attribut style, aucune mutation directe de style, aucun on*, toutes les actions dans ACT. */

let swarmTab = 'hive'; // 'hive' | 'agents' | 'console' | 'runs'
let swarmData = null;
let swarmLoading = false;
let swarmLive = true;
let swarmA2aFilter = 'all'; // 'all' | 'a2a' | 'orch' | 'runs' | 'err'
let swarmA2aEvents = []; // [{ts, kind, from, to, via, meta, body, err}]
let swarmSelectedInst = '';
let swarmFilterRunner = 'all';
let swarmFilterState = 'all';
let swarmSearch = '';
let swarmCreateOpen = false;
let swarmCreating = false;
let swarmNewTemplate = '';
let swarmNewClass = 'coder';
let swarmNewRunner = '';
let swarmConsoleTarget = ''; // 'res:<server_id>' | 'inst:<instance_id>:<agent_name>' | 'arch:<instance_id>'
let swarmFeedsByTarget = {}; // { [target]: [{ts, role, title, meta, text, err, fromJournal}] }
let swarmHistLoaded = {}; // { [server_id]: { loaded: true, oldestTs: u64|null, hasMore: bool } }
let swarmResLogsOpen = {}; // { [server_id]: { open: bool, output: string, live: bool, bytes: number } }
let swarmResMemOpen = {}; // { [server_id]: { open: bool, scope: 'self'|'swarm', query: string, results: [], loading: bool, err: string } }
let swarmResBridgeOpen = {}; // { [server_id]: { open: bool, port: number, out: string, lastTurnId: string } }
let swarmResidentLive = {}; // { [server_id]: statusObj }
let _sigSwarm = '';
let _lastSwarmFeedSig = '';
let swarmCfgAgent = '';
let swarmCfgRunner = '';
let swarmCfgFile = 'prompt.md';
let swarmCfgData = null;
let swarmCfgDirty = false;
let swarmStreamOut = null; // {instId, runId, agentName, text, timestamp, isComplete, status}
let swarmPollTimer = null;
let swarmParallelDraft = [
  {runner: 'claude', agentName: '', model: '', prompt: ''},
  {runner: 'claude', agentName: '', model: '', prompt: ''},
];

// Runners de `run_agent` (swarm-control 0.4.0) : les 3 natifs ont un profil d'agent ;
// les 7 génériques intégrés et tout `<workspace>/runners/<nom>.json` n'en ont pas.
// Ces listes ne sont que des suggestions : swarm-control ne publie pas encore les
// runners qu'il connaît, c'est l'instance qui accepte ou refuse le nom saisi.
const SWARM_NATIVE_RUNNERS = ['claude', 'hermes', 'antigravity', 'arena'];
const SWARM_GENERIC_RUNNERS = ['opencode', 'kilo', 'gemini', 'qwen', 'cline', 'openclaw', 'grokbot'];
const SWARM_RUNNER_RE = /^[a-z0-9][a-z0-9_-]*$/;

function swarmRunnerDatalist() {
  const opts = SWARM_NATIVE_RUNNERS.map(r => `<option value="${esc(r)}">natif</option>`)
    .concat(SWARM_GENERIC_RUNNERS.map(r => `<option value="${esc(r)}">g&eacute;n&eacute;rique</option>`));
  return `<datalist id="swRunnerList">${opts.join('')}</datalist>`;
}

// Même règle que le moteur (`validate_runner_name`) : refuse vide, majuscule, `/`, `..`.
function swarmRunnerError(runner, where) {
  if (SWARM_RUNNER_RE.test(runner || '')) return '';
  return `${where ? where + ' : ' : ''}runner invalide « ${runner || ''} » (attendu [a-z0-9][a-z0-9_-]*, ex. claude, gemini, faux)`;
}

function swarmRunnerInput(attrs, value) {
  return `<input ${attrs} list="swRunnerList" value="${esc(value || '')}" placeholder="runner" autocomplete="off" spellcheck="false" title="Natif (claude, hermes, antigravity), g&eacute;n&eacute;rique int&eacute;gr&eacute; ou runners/&lt;nom&gt;.json du workspace">`;
}

const SWARM_CLASSES = [
  ['coder', 'Coder (d\u00e9veloppement)'],
  ['coordinator', 'Coordinator (orchestration)'],
  ['explorer', 'Explorer (recherche / audit)'],
  ['verifier', 'Verifier (tests / revue)'],
  ['monitor', 'Monitor (supervision)'],
  ['trading', 'Trading (march\u00e9s / TradingView)'],
  ['browser', 'Browser (navigation web)'],
  ['discord', 'Discord'],
  ['google', 'Google Workspace'],
  ['whatsapp', 'WhatsApp'],
  ['x', 'X / Twitter'],
  ['custom', 'Custom (personnalis\u00e9)'],
];

function swarmFeedFor(target) {
  const k = target || '_default';
  if (!swarmFeedsByTarget[k]) swarmFeedsByTarget[k] = [];
  return swarmFeedsByTarget[k];
}

function swarmRerenderActive(skipIfSame) {
  if (activeView === 'swarm') renderSwarmView(!!skipIfSame);
  if (selectedId && detailCache && (detailTab === 'swarm-chat' || detailTab === 'swarm-cfg')) {
    _sigDetail = '';
    renderDetail();
  }
}

function swarmIconSvg(cls, name, kind, agentCls) {
  const src = swarmLogoUrl(name || '', kind || 'hive', agentCls);
  return `<img class="${cls || 'ic-hornet'} swarm-img" src="${esc(src)}" alt="" aria-hidden="true">`;
}

const SWARM_RUNNER_META = {
  hermes: 'Hermes (Nous Research)',
  claude: 'Claude Code (Anthropic)',
  antigravity: 'Google Antigravity',
  arena: 'AgentArena (trading)',
  gemini: 'Gemini CLI',
  codex: 'OpenAI Codex',
};

const SWARM_RUNNER_ICONS = {
  hermes: {
    vb: '0 0 200 200',
    body: `<rect width="200" height="200" rx="36" fill="#1a1a1a"/><path d="M100 18 L55 52 L68 30 L38 52 L50 34 L20 56 L100 22 L180 56 L150 34 L162 52 L132 30 L145 52 L100 18Z" fill="#F5C542"/><path d="M100 26 L70 45 L78 34 L52 48 L100 28 L148 48 L122 34 L130 45 L100 26Z" fill="#FFF8E1" opacity="0.38"/><path d="M50 60 L50 120 Q50 152 78 152 L122 152 Q150 152 150 120 L150 60" fill="none" stroke="#E5A928" stroke-width="10" stroke-linecap="round"/><line x1="100" y1="52" x2="100" y2="154" stroke="#F5C542" stroke-width="8" stroke-linecap="round"/><circle cx="100" cy="44" r="9" fill="#F5C542"/><circle cx="100" cy="44" r="4" fill="#FFF8E1" opacity="0.65"/>`,
  },
  claude: {
    vb: '0 0 24 24',
    body: `<path fill="#D97757" d="m4.714 15.956l4.718-2.648l.079-.23l-.08-.128h-.23l-.79-.048l-2.695-.073l-2.337-.097l-2.265-.122l-.57-.121l-.535-.704l.055-.353l.48-.321l.685.06l1.518.104l2.277.157l1.651.098l2.447.255h.389l.054-.158l-.133-.097l-.103-.098l-2.356-1.596l-2.55-1.688l-1.336-.972l-.722-.491L2 6.223l-.158-1.008l.656-.722l.88.06l.224.061l.893.686l1.906 1.476l2.49 1.833l.364.304l.146-.104l.018-.072l-.164-.274l-1.354-2.446l-1.445-2.49l-.644-1.032l-.17-.619a3 3 0 0 1-.103-.729L6.287.133L6.7 0l.995.134l.42.364l.619 1.415L9.735 4.14l1.555 3.03l.455.898l.243.832l.09.255h.159V9.01l.127-1.706l.237-2.095l.23-2.695l.08-.76l.376-.91l.747-.492l.583.28l.48.685l-.067.444l-.286 1.851l-.558 2.903l-.365 1.942h.213l.243-.242l.983-1.306l1.652-2.064l.728-.82l.85-.904l.547-.431h1.032l.759 1.129l-.34 1.166l-1.063 1.347l-.88 1.142l-1.263 1.7l-.79 1.36l.074.11l.188-.02l2.853-.606l1.542-.28l1.84-.315l.832.388l.09.395l-.327.807l-1.967.486l-2.307.462l-3.436.813l-.043.03l.049.061l1.548.146l.662.036h1.62l3.018.225l.79.522l.473.638l-.08.485l-1.213.62l-1.64-.389l-3.825-.91l-1.31-.329h-.183v.11l1.093 1.068l2.003 1.81l2.508 2.33l.127.578l-.321.455l-.34-.049l-2.204-1.657l-.85-.747l-1.925-1.62h-.127v.17l.443.649l2.343 3.521l.122 1.08l-.17.353l-.607.213l-.668-.122l-1.372-1.924l-1.415-2.168l-1.141-1.943l-.14.08l-.674 7.254l-.316.37l-.728.28l-.607-.461l-.322-.747l.322-1.476l.388-1.924l.316-1.53l.285-1.9l.17-.632l-.012-.042l-.14.018l-1.432 1.967l-2.18 2.945l-1.724 1.845l-.413.164l-.716-.37l.066-.662l.401-.589l2.386-3.036l1.439-1.882l.929-1.086l-.006-.158h-.055L4.138 18.56l-1.13.146l-.485-.456l.06-.746l.231-.243l1.907-1.312Z"/>`,
  },
  antigravity: {
    vb: '0 0 24 24',
    body: `<path fill="#4285F4" d="M12.006 3.02q1.736-.02 2.682 1.303q.945 1.323 1.648 2.985q.612 1.46 1.212 3.288q.6 1.829 1.256 3.683q.65 1.779 1.387 3.342q.736 1.564 1.703 2.643q.123.148.118.323t-.13.284q-.142.129-.31.135t-.31-.117q-1.745-1.627-2.933-3.434q-1.189-1.807-2.296-3.02q-.85-.95-1.823-1.51q-.972-.56-2.204-.54q-1.233-.02-2.205.54t-1.822 1.51q-1.108 1.213-2.296 3.02T2.75 20.889q-.14.123-.31.117t-.311-.135q-.123-.11-.129-.284t.117-.323q.967-1.06 1.704-2.633t1.387-3.352q.655-1.854 1.255-3.683t1.212-3.288q.704-1.662 1.649-2.985t2.682-1.304"/>`,
  },
  arena: {
    vb: '0 0 24 24',
    body: `<rect x="2" y="2" width="20" height="20" rx="4" fill="#0F172A"/><path fill="none" stroke="#22C55E" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" d="M5 16l4-5 3 3 5-7"/><path fill="none" stroke="#22C55E" stroke-width="2" stroke-linecap="round" d="M14 7h3v3"/>`,
  },
  gemini: {
    vb: '0 0 24 24',
    body: `<path fill="#4285F4" d="M12 2c.6 5.2 4.8 9.4 10 10-5.2.6-9.4 4.8-10 10-.6-5.2-4.8-9.4-10-10 5.2-.6 9.4-4.8 10-10Z"/>`,
  },
  default: {
    vb: '0 0 24 24',
    body: `<rect x="3" y="4" width="18" height="16" rx="2.5" fill="none" stroke="currentColor" stroke-width="2"/><path fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" d="m7.5 9.5 3 2.5-3 2.5M12.5 14.5h4"/>`,
  },
};

function swarmRunnerIcon(runner, extraCls) {
  const slug = String(runner || '').trim().toLowerCase().replace(/[^a-z0-9_-]/g, '');
  const spec = SWARM_RUNNER_ICONS[slug] || SWARM_RUNNER_ICONS.default;
  const cls = 'sw-runner-ico' + (extraCls ? ' ' + extraCls : '');
  return `<svg class="${esc(cls)}" viewBox="${esc(spec.vb)}" aria-hidden="true">${spec.body}</svg>`;
}

function swarmRunnerBadge(runner) {
  const raw = String(runner || '').trim();
  const slug = raw.toLowerCase().replace(/[^a-z0-9_-]/g, '');
  const tip = SWARM_RUNNER_META[slug] || (raw ? 'Harnais : ' + raw : 'Harnais inconnu');
  return `<span class="tag sw-runner${slug ? ' sw-runner-' + esc(slug) : ''}" title="${esc(tip)}">${swarmRunnerIcon(slug)}<span>${esc(raw || '?')}</span></span>`;
}

function swarmStopPoll() {
  if (swarmPollTimer) { clearInterval(swarmPollTimer); swarmPollTimer = null; }
}

function swarmTypingInView() {
  const el = document.activeElement;
  if (!el) return false;
  if (el.classList && (el.classList.contains('sw-par-runner') || el.classList.contains('sw-par-prompt') || el.classList.contains('sw-par-agent') || el.classList.contains('sw-par-model'))) {
    return true;
  }
  if (!el.id) return false;
  if (el.id.startsWith('swMem') || el.id.startsWith('swQuick') || el.id.startsWith('swBr')) return true;
  return [
    'swA2aPrompt', 'swA2aFrom', 'swA2aVia', 'swAskPrompt', 'swAskFrom', 'swAskModel', 'swAskPath', 'swAskRunner',
    'swCfgEditor', 'swNewPrompt', 'swNewName', 'swNewModel', 'swNewClone', 'swAgentSearch',
    'swBgPrompt', 'swBgAgent', 'swBgRunner', 'swBgModel', 'swBgPath',
  ].includes(el.id);
}

function swarmEnsurePoll() {
  if (swarmPollTimer) return;
  swarmPollTimer = setInterval(() => {
    const inDetailSwarm = !!(selectedId && (detailTab === 'swarm-chat' || detailTab === 'swarm-cfg'));
    if (activeView !== 'swarm' && !inDetailSwarm) {
      swarmStopPoll();
      return;
    }
    const hasRunning = (swarmData && swarmData.jobs || []).some(j => j.status === 'running');
    if (hasRunning) swarmPollJobs();
    // Si un tiroir logs résident est ouvert, rafraîchir sa sortie live
    for (const sid of Object.keys(swarmResLogsOpen)) {
      if (swarmResLogsOpen[sid] && swarmResLogsOpen[sid].open) {
        swarmFetchResLogs(sid, true);
      }
    }
    if (activeView === 'swarm' && swarmLive && !swarmLoading && !swarmTypingInView()) {
      swarmRefresh(false);
    }
  }, 5000);
}

function openSwarmView(subTab, focusTarget) {
  closeDiscoverMenu();
  ctxClose(false);
  selectedId = null;
  detailCache = null;
  activeView = 'swarm';
  if (explorerTab !== 'swarm') selectedServers.clear();
  explorerTab = 'swarm';
  if (subTab) swarmTab = subTab === 'overview' ? 'hive' : subTab;
  if (focusTarget) swarmConsoleTarget = focusTarget;
  updateSwarmTopbarActive();
  _sigServers = '';
  _sigAnn = '';
  renderServers();
  if (typeof renderAnnouncements === 'function') renderAnnouncements();
  renderSwarmView();
  swarmRefresh(false).then(() => {
    if (swarmConsoleTarget.startsWith('res:')) {
      swarmEnsureResidentHistory(swarmConsoleTarget.slice(4));
    }
  });
  swarmEnsurePoll();
}

function updateSwarmTopbarActive() {
  const bMcp = document.getElementById('explTabMcp');
  const bSw = document.getElementById('explTabSwarm');
  const on = explorerTab === 'swarm' || activeView === 'swarm';
  if (bMcp) { bMcp.classList.toggle('sel', !on); bMcp.setAttribute('aria-selected', !on ? 'true' : 'false'); }
  if (bSw) { bSw.classList.toggle('sel', on); bSw.setAttribute('aria-selected', on ? 'true' : 'false'); }
}

function updateSwarmBadge() {
  const el = document.getElementById('tbSwarmN');
  if (!el || !state) return;
  const st = state.swarm_stats || {instances: 0, residents: 0, up: 0};
  const tot = st.residents || 0;
  if (tot > 0) {
    el.textContent = String(tot);
    el.hidden = false;
  } else {
    el.hidden = true;
  }
  const tabImg = document.querySelector('#explTabSwarm .ic-hornet');
  if (tabImg) {
    const want = swarmLogoUrl('logo', 'hive');
    if (tabImg.getAttribute('src') !== want) tabImg.setAttribute('src', want);
  }
}

async function swarmRefresh(showToast) {
  if (swarmLoading) return;
  swarmLoading = true;
  if (activeView === 'swarm' && !swarmData) renderSwarmView();
  try {
    const j = await postAction({action: 'swarm_overview'}, {quiet: !showToast});
    if (j && j.ok) {
      swarmData = j;
      if (state && Array.isArray(state.servers) && Array.isArray(j.residents)) {
        let clsChanged = false;
        for (const r of j.residents) {
          const srv = state.servers.find(s => s.id === r.id);
          const nextCls = r.swarm_class || (r.status && r.status.class) || null;
          if (srv && (srv.swarm_class || null) !== nextCls) {
            srv.swarm_class = nextCls;
            clsChanged = true;
          }
        }
        if (clsChanged) {
          _sigServers = '';
          renderServers();
        }
      }
      if (!swarmSelectedInst || !(j.instances || []).some(i => i.id === swarmSelectedInst)) {
        if (j.instances && j.instances.length) {
          const upInst = j.instances.find(i => i.state === 'UP') || j.instances[0];
          swarmSelectedInst = upInst.id;
        }
      }
      const validTargets = new Set();
      for (const r of (j.residents || [])) validTargets.add('res:' + r.id);
      for (const a of swarmAllAgents()) validTargets.add('inst:' + a._instanceId + ':' + a.name);
      for (const inst of (j.instances || [])) validTargets.add('arch:' + inst.id);
      if (!swarmConsoleTarget || (validTargets.size > 0 && !validTargets.has(swarmConsoleTarget))) {
        if (j.residents && j.residents.length) {
          const upRes = j.residents.find(r => r.state === 'UP') || j.residents[0];
          swarmConsoleTarget = 'res:' + upRes.id;
        } else {
          const allAg = swarmAllAgents();
          if (allAg.length) swarmConsoleTarget = 'inst:' + allAg[0]._instanceId + ':' + allAg[0].name;
          else if (j.instances && j.instances.length) swarmConsoleTarget = 'arch:' + j.instances[0].id;
          else swarmConsoleTarget = '';
        }
      }
      if (showToast) toast('Essaim Swarm actualis\u00e9', 'ok', 1800);
    }
  } finally {
    swarmLoading = false;
    swarmRerenderActive(!showToast);
  }
}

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
  const payload = {action: 'swarm_set_agent_class', class: cls};
  if (agent) payload.agent = agent;
  if (serverId) payload.server_id = serverId;
  const j = await postAction(payload);
  if (j && j.ok) {
    toast(`Classe mise \u00e0 jour : ${j.class || 'auto'}`, 'ok', 2000);
    await load();
    await swarmRefresh(false);
  }
}

async function swarmFollowResidentUrl(url, agentName) {
  if (!url) return;
  let port = 0;
  let path = '/mcp';
  try {
    const u = new URL(url);
    port = Number(u.port);
    path = u.pathname || '/mcp';
  } catch (_) {}
  if (!port) { toast('URL r\u00e9sident invalide', 'err', 2500); return; }
  const j = await postAction({
    action: 'add',
    label: 'swarm-' + (agentName || port),
    transport: 'http',
    port,
    path,
  });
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

function swarmSetTab(tab) {
  swarmTab = (!tab || tab === 'overview') ? 'hive' : tab;
  renderSwarmView();
  if (swarmTab === 'console' && swarmConsoleTarget.startsWith('res:')) {
    swarmEnsureResidentHistory(swarmConsoleTarget.slice(4));
  }
}

function swarmQuickCreate() {
  swarmTab = 'agents';
  swarmCreateOpen = true;
  renderSwarmView();
  const st = document.getElementById('swCreateStudio');
  if (st && st.scrollIntoView) st.scrollIntoView({block: 'nearest'});
  const inp = document.getElementById('swNewName');
  if (inp) inp.focus();
}

function swarmNewClassChange(el) {
  swarmNewClass = (el && el.value) || 'coder';
  const prevImg = document.querySelector('#swNewClsPrev img');
  if (prevImg) prevImg.setAttribute('src', swarmLogoUrl(swarmNewClass, 'resident', swarmNewClass));
}

function swarmAllAgents() {
  const out = [];
  if (!swarmData) return out;
  for (const inst of (swarmData.instances || [])) {
    for (const a of (inst.agents || [])) {
      out.push(Object.assign({}, a, {
        _instanceId: inst.id,
        _instanceLabel: inst.label,
        _instanceState: inst.state,
      }));
    }
  }
  return out;
}

function swarmFindResidentFor(agentName) {
  if (!swarmData || !agentName) return null;
  const low = String(agentName).toLowerCase();
  return (swarmData.residents || []).find(r =>
    (r.agent && r.agent.toLowerCase() === low) ||
    (r.label && r.label.toLowerCase() === 'swarm-' + low)
  ) || null;
}

function swarmCaptureInputs(root) {
  const snap = {};
  if (!root) return snap;
  root.querySelectorAll('input[id], textarea[id], select[id]').forEach(el => {
    if (el.type === 'checkbox') snap[el.id] = {checked: el.checked};
    else snap[el.id] = {value: el.value};
  });
  return snap;
}

function swarmRestoreInputs(root, snap) {
  if (!root || !snap) return;
  for (const id of Object.keys(snap)) {
    const el = document.getElementById(id);
    if (!el) continue;
    if (id === 'swCfgEditor' || id === 'swConsoleTarget' || id === 'swCfgAgentSel') continue;
    const s = snap[id];
    if (el.type === 'checkbox' && typeof s.checked === 'boolean') el.checked = s.checked;
    else if (typeof s.value === 'string' && !el.value && s.value) el.value = s.value;
  }
}

function renderSwarmBanners(insts, agents, anns) {
  const parts = [];
  for (const inst of insts) {
    if (inst.locked && !inst.paired) {
      parts.push(`<div class="sw-banner is-warn">
        <div class="sw-banner-l">${ic('lock')} <div><b>${esc(inst.label)}</b> est verrouill&eacute; par signature Ed25519 (RFC 9421) &mdash; appairez-le pour lister et piloter ses agents.</div></div>
        <div class="sw-banner-acts">
          <button type="button" class="primary" data-act="server-pair" data-id="${esc(inst.id)}">${ic('lock')} Appairer</button>
          <button type="button" data-act="select" data-id="${esc(inst.id)}">Fiche serveur</button>
        </div>
      </div>`);
    } else if (inst.state !== 'UP') {
      parts.push(`<div class="sw-banner is-warn">
        <div class="sw-banner-l"><span class="dot ${esc(inst.state)}"></span> <div>L'orchestrateur <b>${esc(inst.label)}</b> est actuellement <b>${esc(inst.state)}</b>.</div></div>
        <div class="sw-banner-acts">
          <button type="button" class="primary" data-act="row-act" data-op="start" data-id="${esc(inst.id)}">${ic('play')} D&eacute;marrer</button>
          <button type="button" data-act="select" data-id="${esc(inst.id)}">Fiche serveur</button>
        </div>
      </div>`);
    } else if (inst.error) {
      parts.push(`<div class="sw-banner is-err">
        <div class="sw-banner-l">${ic('warn')} <div><b>${esc(inst.label)}</b> &mdash; erreur lors de l'interrogation MCP : <code>${esc(inst.error)}</code>${inst.stale_agents ? ' (liste en cache affich&eacute;e)' : ''}</div></div>
        <div class="sw-banner-acts">
          <button type="button" data-act="swarm-refresh">${ic('refresh')} R&eacute;essayer</button>
          <button type="button" data-act="select" data-id="${esc(inst.id)}">Fiche serveur</button>
        </div>
      </div>`);
    }
  }

  for (const a of anns) {
    parts.push(`<div class="sw-banner">
      <div class="sw-banner-l"><span class="tag swarm-res">D&Eacute;TECT&Eacute;</span> <div>Agent r&eacute;sident <b>${esc(a.name)}</b> actif sur le port <code>:${esc(String(a.port || '?'))}</code>${a.version ? ` (v${esc(a.version)})` : ''} mais non suivi.</div></div>
      <div class="sw-banner-acts">
        <button type="button" class="primary" data-act="follow-ann" data-name="${esc(a.name)}" data-port="${esc(String(a.port || ''))}">Suivre dans MCP Control</button>
      </div>
    </div>`);
  }

  const upHealthy = insts.filter(i => i.state === 'UP' && !i.error && !(i.locked && !i.paired));
  if (!insts.length && swarmData) {
    const storeSrv = (state && state.servers || []).find(s => s.id === 'store-swarm-control');
    if (!storeSrv) {
      parts.push(`<div class="sw-banner is-warn">
        <div class="sw-banner-l">${ic('store')} <div>Aucun orchestrateur <b>Swarm Control</b> n'est install&eacute; ou d&eacute;tect&eacute; sur les ports <code>23080&ndash;23099</code>.</div></div>
        <div class="sw-banner-acts">
          <button type="button" class="primary" data-act="open-store-update" data-store-id="swarm-control">${ic('download')} Installer depuis la Boutique</button>
          <button type="button" data-act="scan">${ic('search')} Scanner les ports</button>
        </div>
      </div>`);
    }
  } else if (upHealthy.length > 0 && agents.length === 0 && swarmTab !== 'agents') {
    parts.push(`<div class="sw-banner is-ok">
      <div class="sw-banner-l">${swarmIconSvg('ic-hornet', 'coordinator', 'resident', 'coordinator')} <div><b>${esc(upHealthy[0].label)}</b> est actif et pr&ecirc;t, mais aucun agent persistant n'est encore configur&eacute;.</div></div>
      <div class="sw-banner-acts">
        <button type="button" class="primary" data-act="swarm-quick-create">+ Cr&eacute;er mon premier agent</button>
      </div>
    </div>`);
  }
  return parts.join('');
}

function swarmInvalidateRender() {
  _sigSwarm = '';
}

function swarmViewSignature(insts, ress, anns, agents, jobs) {
  const feedKey = swarmConsoleTarget || '_default';
  const feedsLen = Object.keys(swarmFeedsByTarget).sort().map(k => k + ':' + swarmFeedsByTarget[k].length).join(',');
  return JSON.stringify({
    swarmTab,
    swarmLive,
    swarmLoading: !swarmData && swarmLoading,
    swarmA2aFilter,
    swarmSelectedInst,
    swarmFilterRunner,
    swarmFilterState,
    swarmSearch,
    swarmCreateOpen,
    swarmCreating,
    swarmNewTemplate,
    swarmNewClass,
    swarmNewRunner,
    swarmConsoleTarget,
    feedKey,
    feedsLen,
    a2aLen: swarmA2aEvents.length,
    swarmCfgAgent,
    swarmCfgRunner,
    swarmCfgFile,
    swarmCfgDirty,
    cfgName: swarmCfgData && swarmCfgData.name,
    cfgRo: swarmCfgData && swarmCfgData.read_only,
    swarmResidentLive,
    swarmResLogsOpen,
    swarmResMemOpen,
    swarmResBridgeOpen,
    swarmStreamOut,
    anns: anns.map(a => `${a.name}:${a.port}`),
    insts: insts.map(i => ({
      id: i.id,
      st: i.state,
      ver: i.version,
      err: i.error,
      tpl: (i.templates || []).length,
      ag: (i.agents || []).map(a => [a.name, a.runner, a.running, a.resident, a.class, a.model, a.hasSession]),
      runs: (i.runs || []).map(r => [r.runId || r.id, r.status || r.state]),
    })),
    ress: ress.map(r => ({id: r.id, st: r.state, cls: r.swarm_class, err: r.error, s: r.status})),
    jobs: jobs.slice(0, 15).map(j => ({id: j.id, st: j.status, ms: j.elapsed_ms})),
  });
}

function renderSwarmView(skipIfSame) {
  const contentEl = document.getElementById('content');
  if (!contentEl || activeView !== 'swarm') return;

  const insts = (swarmData && swarmData.instances) || [];
  const ress = (swarmData && swarmData.residents) || [];
  const anns = ((swarmData && swarmData.announcements) || []).filter(a => !a.followed && a.swarm_kind === 'resident');
  const agents = swarmAllAgents();
  const jobs = (swarmData && swarmData.jobs) || [];

  const nextSig = swarmViewSignature(insts, ress, anns, agents, jobs);
  if (skipIfSame && nextSig === _sigSwarm && contentEl.querySelector('.sw-wrap')) {
    return;
  }
  _sigSwarm = nextSig;

  const savedInputs = swarmCaptureInputs(contentEl);
  if (contentEl.querySelector('.sw-par-runner')) swarmSyncParallelDraftFromDom();
  const prevScroll = {
    timeline: contentEl.querySelector('.sw-timeline')?.scrollTop ?? null,
    memHits: contentEl.querySelector('.sw-mem-hits')?.scrollTop ?? null,
    streamPre: contentEl.querySelector('.sw-stream-pre')?.scrollTop ?? null,
    cfgEd: document.getElementById('swCfgEditor')?.scrollTop ?? null,
    feed: document.getElementById('swConsoleFeed')?.scrollTop ?? null,
  };
  delete contentEl.dataset.srvId;

  const upInsts = insts.filter(i => i.state === 'UP');
  const resUp = ress.filter(r => r.state === 'UP').length;
  const runningJobs = jobs.filter(j => j.status === 'running').length;
  const activeRuns = insts.reduce((acc, i) => acc + ((i.runs || []).length), 0);
  const totalTurns = ress.reduce((acc, r) => acc + (((swarmResidentLive[r.id] || r.status || {}).turnsDone) || 0), 0);

  const storeInstalled = Boolean(insts.length || (state && (state.servers || []).some(s => s.id === 'store-swarm-control' || s.swarm_kind === 'instance')));
  const primaryInst = upInsts[0] || insts[0] || null;

  let primaryCta = '';
  if (!storeInstalled) {
    primaryCta = `<button type="button" class="primary" data-act="open-store-update" data-store-id="swarm-control">${ic('download')} Installer Swarm</button>`;
  } else if (primaryInst && primaryInst.state !== 'UP') {
    primaryCta = `<button type="button" class="primary" data-act="row-act" data-op="start" data-id="${esc(primaryInst.id)}">${ic('play')} D&eacute;marrer Swarm</button>`;
  } else {
    primaryCta = `<button type="button" class="primary" data-act="swarm-quick-create">+ Nouvel agent</button>`;
  }

  const runnerCounts = {};
  agents.forEach(a => { const r = a.runner || 'claude'; runnerCounts[r] = (runnerCounts[r] || 0) + 1; });
  const runnerSub = Object.keys(runnerCounts).length
    ? Object.entries(runnerCounts).map(([k, n]) => `${n} ${k}`).join(' \u00b7 ')
    : 'claude \u00b7 hermes \u00b7 antigravity';

  const instKpiCls = upInsts.length > 0 ? 'accent-ok' : (insts.length > 0 ? 'accent-warn' : '');
  const instKpiVal = insts.length > 0 ? `${upInsts.length}/${insts.length} UP` : 'Absent';
  const instKpiSub = primaryInst
    ? `${primaryInst.label}${primaryInst.version ? ' \u00b7 v' + primaryInst.version : ''}${primaryInst.url ? ' \u00b7 ' + primaryInst.url.replace(/^https?:\/\//, '') : ''}`
    : 'ports 23080\u201323099';

  let bodyHtml = '';
  if (!swarmData && swarmLoading) {
    bodyHtml = `<div class="loading-card" role="status"><span class="spin">${ic('refresh')}</span><span>Interrogation de l'essaim Swarm-control&hellip;</span></div>`;
  } else if (swarmTab === 'hive') {
    bodyHtml = renderSwarmHiveTab(insts, ress, agents, jobs);
  } else if (swarmTab === 'agents') {
    bodyHtml = renderSwarmAgentsTab(insts, agents);
  } else if (swarmTab === 'console') {
    bodyHtml = renderSwarmConsoleTab(insts, ress, agents, jobs);
  } else if (swarmTab === 'runs') {
    bodyHtml = renderSwarmRunsTab(insts, agents, jobs);
  }

  contentEl.innerHTML = `<div class="sw-wrap">
    <div class="sw-head">
      <div class="sw-head-l">
        <div class="sw-head-ico">${swarmIconSvg('ic-hornet')}</div>
        <div class="sw-head-txt">
          <h1 class="sw-head-title">Essaim Swarm <span class="tag swarm">LiteMCP</span><span class="tag sw-a2a">A2A</span>${primaryInst && primaryInst.version ? `<span class="d-meta-pill">v${esc(primaryInst.version)}</span>` : ''}</h1>
          <div class="sw-head-sub">Orchestration multi-agents, sessions MCP r&eacute;sidentes et communications A2A</div>
        </div>
      </div>
      <div class="sw-head-acts">
        <button type="button" data-act="swarm-live-toggle" title="Rafra&icirc;chissement automatique toutes les 5 s">${swarmLive ? '<span class="tag sw-live">LIVE</span>' : 'Live OFF'}</button>
        <button type="button" data-act="swarm-refresh" title="Rafra&icirc;chir maintenant">${ic('refresh')} Actualiser</button>
        <button type="button" data-act="scan" title="Scanner les ports locaux (23080&ndash;23099)">${ic('search')} Scanner</button>
        <button type="button" data-act="swarm-sync-logos" title="Synchroniser les logos SVG officiels depuis GitHub">Logos</button>
        <span class="sw-act-sep" aria-hidden="true"></span>
        ${primaryCta}
      </div>
    </div>

    ${renderSwarmBanners(insts, agents, anns)}

    <div class="sw-kpis">
      <div class="sw-kpi ${instKpiCls}">
        <div class="k-head"><span class="k-lbl">Orchestrateur</span><span class="dot ${upInsts.length > 0 ? 'UP' : 'DOWN'}"></span></div>
        <span class="k-val">${esc(instKpiVal)}</span>
        <span class="k-sub" title="${esc(instKpiSub)}">${esc(instKpiSub)}</span>
      </div>
      <div class="sw-kpi accent-cyan">
        <div class="k-head"><span class="k-lbl">R&eacute;sidents MCP</span><span class="dot ${resUp > 0 ? 'UP' : 'PAUSED'}"></span></div>
        <span class="k-val">${esc(String(resUp))}/${esc(String(ress.length))}</span>
        <span class="k-sub">${ress.length ? 'serveurs r\u00e9sidents suivis' : 'aucun r\u00e9sident d\u00e9marr\u00e9'}</span>
      </div>
      <div class="sw-kpi accent-orange">
        <div class="k-head"><span class="k-lbl">Configur&eacute;s</span><span class="dot ${agents.length > 0 ? 'UP' : 'PAUSED'}"></span></div>
        <span class="k-val">${esc(String(agents.length))}</span>
        <span class="k-sub">${esc(runnerSub)}</span>
      </div>
      <div class="sw-kpi">
        <div class="k-head"><span class="k-lbl">Activit&eacute; A2A</span><span class="dot ${(runningJobs + activeRuns) > 0 ? 'UP' : 'PAUSED'}"></span></div>
        <span class="k-val">${esc(String(runningJobs + activeRuns))} <span class="k-sub">en cours</span></span>
        <span class="k-sub">${anns.length ? esc(String(anns.length)) + ' annonce(s) non suivie(s)' : esc(String(totalTurns)) + ' tour(s) termin\u00e9(s)'}</span>
      </div>
    </div>

    <div class="sw-tabs" role="tablist" aria-label="Sections Swarm Control">
      <button type="button" class="sw-tab ${swarmTab==='hive'?'sel':''}" role="tab" aria-selected="${swarmTab==='hive'?'true':'false'}" data-act="swarm-tab" data-tab="hive">Vue d'ensemble <span class="sw-tab-badge">${esc(String(ress.length))}</span></button>
      <button type="button" class="sw-tab ${swarmTab==='agents'?'sel':''}" role="tab" aria-selected="${swarmTab==='agents'?'true':'false'}" data-act="swarm-tab" data-tab="agents">Agents <span class="sw-tab-badge">${esc(String(agents.length))}</span></button>
      <button type="button" class="sw-tab ${swarmTab==='console'?'sel':''}" role="tab" aria-selected="${swarmTab==='console'?'true':'false'}" data-act="swarm-tab" data-tab="console">Console &amp; Config</button>
      <button type="button" class="sw-tab ${swarmTab==='runs'?'sel':''}" role="tab" aria-selected="${swarmTab==='runs'?'true':'false'}" data-act="swarm-tab" data-tab="runs">Runs &amp; Parall&egrave;le${(runningJobs + activeRuns) ? ` <span class="sw-tab-badge">${esc(String(runningJobs + activeRuns))}</span>` : ''}</button>
    </div>

    ${bodyHtml}
  </div>`;

  swarmRestoreInputs(contentEl, savedInputs);
  const tlEl = contentEl.querySelector('.sw-timeline');
  if (tlEl && prevScroll.timeline != null) tlEl.scrollTop = prevScroll.timeline;
  const memEl = contentEl.querySelector('.sw-mem-hits');
  if (memEl && prevScroll.memHits != null) memEl.scrollTop = prevScroll.memHits;
  const stEl = contentEl.querySelector('.sw-stream-pre');
  if (stEl && prevScroll.streamPre != null) stEl.scrollTop = prevScroll.streamPre;
  const edEl = document.getElementById('swCfgEditor');
  if (edEl && prevScroll.cfgEd != null) edEl.scrollTop = prevScroll.cfgEd;
  const feedEl = document.getElementById('swConsoleFeed');
  if (feedEl) {
    const fSig = swarmConsoleTarget + ':' + swarmFeedFor(swarmConsoleTarget).length;
    if (fSig !== _lastSwarmFeedSig || prevScroll.feed == null) {
      feedEl.scrollTop = feedEl.scrollHeight;
      _lastSwarmFeedSig = fSig;
    } else {
      feedEl.scrollTop = prevScroll.feed;
    }
  }
}

function renderResBridgeDrawer(serverId, port) {
  const b = swarmResBridgeOpen[serverId];
  if (!b || !b.open || !port) return '';
  return `<div class="sw-bridge-box">
    <div class="sw-logs-head">
      <span>Pont HTTP <code>127.0.0.1:${esc(String(port))}</code></span>
      <div class="sw-toolbar">
        <button type="button" data-act="swarm-bridge-op" data-id="${esc(serverId)}" data-port="${esc(String(port))}" data-op="status">/status</button>
        <button type="button" data-act="swarm-bridge-op" data-id="${esc(serverId)}" data-port="${esc(String(port))}" data-op="health">/health</button>
        <button type="button" class="danger" data-act="swarm-bridge-op" data-id="${esc(serverId)}" data-port="${esc(String(port))}" data-op="reset">POST /reset</button>
        <button type="button" data-act="swarm-bridge-toggle" data-id="${esc(serverId)}" data-port="${esc(String(port))}">Fermer</button>
      </div>
    </div>
    <div class="sw-toolbar">
      <input id="swBrMsg_${esc(serverId)}" placeholder="Message HTTP POST /send&hellip;">
      <input id="swBrTok_${esc(serverId)}" type="password" placeholder="SWARM_TOKEN (opt.)">
      <label class="sw-check"><input type="checkbox" id="swBrAsync_${esc(serverId)}" checked> async (202)</label>
      <button type="button" class="primary" data-act="swarm-bridge-send" data-id="${esc(serverId)}" data-port="${esc(String(port))}">Envoyer /send</button>
      ${b.lastTurnId ? `<button type="button" data-act="swarm-bridge-turn" data-id="${esc(serverId)}" data-port="${esc(String(port))}" data-turn="${esc(b.lastTurnId)}">Lire /turn/${esc(b.lastTurnId)}</button>` : ''}
    </div>
    ${b.out ? `<pre class="sw-stream-pre">${escPre(b.out)}</pre>` : ''}
  </div>`;
}

function renderResLogsDrawer(serverId) {
  const lg = swarmResLogsOpen[serverId];
  if (!lg || !lg.open) return '';
  return `<div class="sw-logs-box">
    <div class="sw-logs-head">
      <span>Sortie du tour (${lg.live ? 'EN DIRECT' : 'dernier tour'} &middot; ${esc(String(lg.bytes || 0))} octets)</span>
      <div class="sw-toolbar">
        <button type="button" data-act="swarm-res-logs" data-id="${esc(serverId)}">Fermer</button>
      </div>
    </div>
    <pre class="sw-stream-pre">${escPre(lg.output || '(sortie vide)')}</pre>
  </div>`;
}

function renderResMemoryDrawer(serverId) {
  const mem = swarmResMemOpen[serverId];
  if (!mem || !mem.open) return '';
  const hits = mem.results || [];
  const hitsHtml = mem.loading
    ? '<div class="sw-empty">Recherche en cours&hellip;</div>'
    : (mem.err
        ? `<div class="sw-card-err">${esc(mem.err)}</div>`
        : (hits.length
            ? `<div class="sw-mem-hits">${hits.map(m => `<div class="sw-mem-hit">
                <div>
                  <div>${esc(m.text || '')}</div>
                  <div class="sw-mem-hit-meta">
                    ${m.agent ? `<span class="tag sw-runner">${esc(m.agent)}</span>` : ''}
                    ${(m.tags || []).map(t => `<span class="d-meta-pill">${esc(t)}</span>`).join('')}
                    ${m.score != null ? `<span>score ${esc(Number(m.score).toFixed(2))}</span>` : ''}
                  </div>
                </div>
                ${(m.id && mem.scope !== 'swarm') ? `<button type="button" class="danger" data-act="swarm-res-mem-forget" data-id="${esc(serverId)}" data-memid="${esc(m.id)}">Oublier</button>` : ''}
              </div>`).join('')}</div>`
            : `<div class="sw-empty">${mem.query ? 'Aucun souvenir trouv&eacute;.' : 'Saisissez une requ&ecirc;te pour interroger la m&eacute;moire JSONL de cet agent ou de l\'essaim.'}</div>`));
  return `<div class="sw-mem-box">
    <div class="sw-logs-head">
      <span>M&eacute;moire native (<code>memory_search</code> / <code>memory_store</code>)</span>
      <button type="button" data-act="swarm-res-mem-toggle" data-id="${esc(serverId)}">Fermer</button>
    </div>
    <div class="sw-toolbar">
      <input id="swMemQuery_${esc(serverId)}" placeholder="Mots-cl&eacute;s&hellip;" value="${esc(mem.query || '')}">
      <select id="swMemScope_${esc(serverId)}" aria-label="Port&eacute;e m&eacute;moire">
        <option value="self"${mem.scope === 'swarm' ? '' : ' selected'}>Agent (self)</option>
        <option value="swarm"${mem.scope === 'swarm' ? ' selected' : ''}>Essaim (swarm)</option>
      </select>
      <button type="button" class="primary" data-act="swarm-res-mem-search" data-id="${esc(serverId)}">Chercher</button>
    </div>
    ${hitsHtml}
    <div class="sw-toolbar">
      <input id="swMemText_${esc(serverId)}" placeholder="M&eacute;moriser un fait (aucun secret)&hellip;">
      <input id="swMemTags_${esc(serverId)}" placeholder="tags (opt. a,b)">
      <button type="button" class="primary" data-act="swarm-res-mem-store" data-id="${esc(serverId)}">M&eacute;moriser</button>
    </div>
  </div>`;
}

function renderSwarmHiveTab(insts, ress, agents, jobs) {
  const edges = [];
  const timeline = [];

  for (const r of ress) {
    const st = swarmResidentLive[r.id] || r.status || {};
    const agName = r.agent || r.label;
    if (st.current && st.current.from) {
      edges.push({from: st.current.from, to: agName, label: `actif (${st.current.elapsedMs || 0} ms)`, active: true});
      timeline.push({
        ts: Date.now(),
        kind: 'a2a',
        from: st.current.from,
        to: agName,
        via: [],
        meta: `EN COURS \u00b7 run ${st.current.runId || '?'} \u00b7 ${st.current.elapsedMs || 0} ms \u00b7 file ${st.queueLength || 0}`,
        body: `Appel A2A actif vers ${agName}`,
        err: false,
      });
    }
    if (st.lastTurn) {
      timeline.push({
        ts: st.lastTurn.at ? Date.parse(st.lastTurn.at) || Date.now() - 1000 : Date.now() - 1000,
        kind: 'a2a',
        from: st.instance || 'swarm',
        to: agName,
        via: [],
        meta: `dernier tour \u00b7 ${st.lastTurn.ok ? 'OK' : 'ERREUR'} \u00b7 ${st.lastTurn.durationMs || 0} ms`,
        body: st.lastTurn.error ? String(st.lastTurn.error) : `Tour termin\u00e9 (${st.turnsDone || 0} au total)`,
        err: !st.lastTurn.ok,
      });
    }
  }

  for (const a of agents) {
    if (Array.isArray(a.mcpServers)) {
      for (const srv of a.mcpServers) {
        const sname = typeof srv === 'string' ? srv : (srv && srv.name ? srv.name : '');
        if (sname) edges.push({from: a.name, to: sname, label: 'mcpServers', active: !!a.resident});
      }
    }
  }

  for (const inst of insts) {
    for (const r of (inst.runs || [])) {
      const rid = r.runId || r.id || '';
      const aname = r.agentName || r.name || 'agent';
      timeline.push({
        ts: Date.now() - 500,
        kind: 'runs',
        from: inst.label,
        to: aname,
        via: [],
        meta: `run ${r.status || 'running'} \u00b7 ${rid}`,
        body: `Ex\u00e9cution sur ${inst.label}`,
        err: r.status === 'error' || r.status === 'failed',
        instId: inst.id,
        runId: rid,
        agentName: aname,
      });
    }
  }

  for (const j of jobs) {
    const isPar = j.kind === 'run_parallel';
    const r = j.result || {};
    const via = Array.isArray(r.via) ? r.via : [];
    if (via.length > 1) {
      for (let i = 0; i < via.length - 1; i++) {
        edges.push({from: via[i], to: via[i + 1], label: 'via A2A', active: j.status === 'running'});
      }
    }
    timeline.push({
      ts: (j.started_ts || 0) * 1000,
      kind: isPar ? 'orch' : 'a2a',
      from: 'mcp-control',
      to: j.agent || j.server_id,
      via,
      meta: `${j.kind} \u00b7 ${j.status}${j.elapsed_ms != null ? ' \u00b7 ' + j.elapsed_ms + ' ms' : ''}`,
      body: j.error ? j.error : (typeof r.reply === 'string' ? r.reply.slice(0, 280) : (j.prompt_preview || '')),
      err: j.status === 'error',
    });
  }

  for (const ev of swarmA2aEvents) timeline.push(ev);
  timeline.sort((a, b) => (b.ts || 0) - (a.ts || 0));

  const filteredEvents = timeline.filter(ev => {
    if (swarmA2aFilter === 'all') return true;
    if (swarmA2aFilter === 'err') return !!ev.err;
    return ev.kind === swarmA2aFilter;
  });

  const instNodes = insts.map(inst => {
    const up = inst.state === 'UP';
    return `<div class="sw-node is-inst">
      <div class="sw-node-top">
        <div class="sw-node-l"><span class="dot ${esc(inst.state)}"></span>${swarmIconSvg('ic-hornet', inst.label, 'instance')}<span>${esc(inst.label)}</span></div>
        <span class="tag ${up ? 'sw-idle' : 'sw-off'}">${esc(inst.state)}</span>
      </div>
      <div class="sw-node-meta">
        <span class="tag swarm">ORCHESTRATEUR</span>
        ${inst.version ? `<span>v<b>${esc(inst.version)}</b></span>` : ''}
        ${inst.url ? `<span class="srow-pill">${esc(inst.url.replace(/^https?:\/\//, ''))}</span>` : ''}
        <span>agents : <b>${esc(String((inst.agents || []).length))}</b></span>
      </div>
      <div class="sw-toolbar">
        <button type="button" data-act="select" data-id="${esc(inst.id)}">Fiche MCP</button>
        ${up ? `<button type="button" data-act="swarm-quick-create">+ Cr&eacute;er agent</button>` : `<button type="button" class="primary" data-act="row-act" data-op="start" data-id="${esc(inst.id)}">${ic('play')} D&eacute;marrer</button>`}
      </div>
    </div>`;
  }).join('');

  const resNodes = ress.map(r => {
    const st = swarmResidentLive[r.id] || r.status || {};
    const busy = st.state === 'busy';
    const agName = r.agent || r.label;
    const agCls = st.class || r.swarm_class || '';
    const needsPair = r.locked && !r.paired;
    const stateLbl = (st.state || (r.state === 'UP' ? 'idle' : 'off')).toUpperCase();
    return `<div class="sw-node is-res ${busy ? 'is-busy' : ''}">
      <div class="sw-node-top">
        <div class="sw-node-l"><span class="dot ${esc(r.state)}"></span>${swarmIconSvg('ic-hornet', agName, 'resident', agCls)}<span>${esc(agName)}</span></div>
        <span class="tag ${busy ? 'sw-busy' : (r.state === 'UP' ? 'sw-idle' : 'sw-off')}">${esc(stateLbl)}</span>
      </div>
      <div class="sw-node-meta">
        ${agCls ? `<span class="tag swarm-res">${esc(agCls)}</span>` : '<span class="tag swarm-res">r&eacute;sident</span>'}
        ${st.runner ? swarmRunnerBadge(st.runner) : ''}
        ${st.rebuildNeeded === true ? '<span class="tag sw-busy" title="Le binaire compil&eacute; de cet agent n\'est pas &agrave; la version de l\'instance Swarm-control">REBUILD REQUIS</span>' : ''}
        <span>file : <b>${esc(String(st.queueLength || 0))}</b></span>
        <span>tours : <b>${esc(String(st.turnsDone || 0))}</b></span>
        ${st.session ? `<span class="d-meta-pill" title="Session ${esc(String(st.session))}">sess ${esc(String(st.session).slice(0, 8))}</span>` : ''}
      </div>
      ${busy && st.current ? `<div class="sw-edge is-active"><b>${esc(st.current.from || '?')}</b><span class="sw-arrow">&rarr;</span><b>${esc(agName)}</b><span>${esc(String(st.current.elapsedMs || 0))} ms</span></div>` : ''}
      ${r.error ? `<div class="sw-card-err">${esc(r.error)}</div>` : ''}
      ${renderResLogsDrawer(r.id)}
      ${renderResMemoryDrawer(r.id)}
      ${r.bridge_port ? renderResBridgeDrawer(r.id, r.bridge_port) : ''}
      <div class="sw-toolbar sw-node-acts">
        ${needsPair ? `<button type="button" class="primary" data-act="server-pair" data-id="${esc(r.id)}">${ic('lock')} Appairer</button>` : ''}
        <button type="button" class="primary" data-act="swarm-open-console" data-target="res:${esc(r.id)}">Dialoguer</button>
        ${r.state === 'UP' ? `<button type="button" class="${(swarmResLogsOpen[r.id] && swarmResLogsOpen[r.id].open) ? 'sel' : ''}" aria-pressed="${(swarmResLogsOpen[r.id] && swarmResLogsOpen[r.id].open) ? 'true' : 'false'}" data-act="swarm-res-logs" data-id="${esc(r.id)}">Logs</button>` : ''}
        ${(r.state === 'UP' && swarmResHasCap(r.id, 'has_memory', 'memory_search')) ? `<button type="button" class="${(swarmResMemOpen[r.id] && swarmResMemOpen[r.id].open) ? 'sel' : ''}" aria-pressed="${(swarmResMemOpen[r.id] && swarmResMemOpen[r.id].open) ? 'true' : 'false'}" data-act="swarm-res-mem-toggle" data-id="${esc(r.id)}">M&eacute;moire</button>` : ''}
        ${(r.state === 'UP' && swarmResHasCap(r.id, 'has_reload', 'reload')) ? `<button type="button" data-act="swarm-res-reload" data-id="${esc(r.id)}">Reload .env</button>` : ''}
        ${r.bridge_port ? `<button type="button" class="${(swarmResBridgeOpen[r.id] && swarmResBridgeOpen[r.id].open) ? 'sel' : ''}" aria-pressed="${(swarmResBridgeOpen[r.id] && swarmResBridgeOpen[r.id].open) ? 'true' : 'false'}" data-act="swarm-bridge-toggle" data-id="${esc(r.id)}" data-port="${esc(String(r.bridge_port))}">Bridge :${esc(String(r.bridge_port))}</button>` : ''}
        <button type="button" data-act="select" data-id="${esc(r.id)}">Fiche</button>
        ${r.state === 'UP' ? `<button type="button" class="danger sw-push-r" data-act="swarm-res-stop" data-id="${esc(r.id)}" data-clear="0">Stop</button>` : ''}
      </div>
    </div>`;
  }).join('');

  const inactiveAgents = agents.filter(a => !a.resident && !swarmFindResidentFor(a.name));
  const emptyResHint = !ress.length
    ? (inactiveAgents.length
        ? `<div class="sw-empty"><div><b>${esc(String(inactiveAgents.length))}</b> agent(s) configur&eacute;(s), aucun d&eacute;marr&eacute; en mode r&eacute;sident.</div><div class="sw-empty-acts"><button type="button" class="primary" data-act="swarm-tab" data-tab="agents">D&eacute;marrer un agent r&eacute;sident</button></div></div>`
        : `<div class="sw-empty"><div>Aucun agent r&eacute;sident actif pour le moment.</div>${insts.some(i => i.state === 'UP') ? `<div class="sw-empty-acts"><button type="button" class="primary" data-act="swarm-quick-create">+ Cr&eacute;er un agent r&eacute;sident</button></div>` : ''}</div>`)
    : '';

  const colEdges = edges.length
    ? edges.slice(0, 24).map(e => `<div class="sw-edge ${e.active ? 'is-active' : ''}">
        <b>${esc(e.from)}</b><span class="sw-arrow">&rarr;</span><b>${esc(e.to)}</b>
        <span class="d-meta-pill">${esc(e.label)}</span>
      </div>`).join('')
    : `<div class="sw-empty"><div>Aucun lien A2A actif ou serveur MCP c&acirc;bl&eacute; dans <code>.mcp.json</code>.</div>${agents.length ? `<div class="sw-empty-acts"><button type="button" data-act="swarm-tab" data-tab="console">C&acirc;bler des serveurs MCP</button></div>` : ''}</div>`;

  const resOpts = ress.filter(r => r.state === 'UP').map(r =>
    `<option value="${esc(r.id)}">${esc(r.agent || r.label)}</option>`
  ).join('');

  const timelineHtml = filteredEvents.length
    ? filteredEvents.slice(0, 40).map(ev => {
        const cls = ev.err ? 'ev-err' : (ev.kind === 'orch' ? 'ev-orch' : (ev.kind === 'runs' ? 'ev-run' : 'ev-a2a'));
        const viaHtml = (ev.via && ev.via.length)
          ? `<span class="d-meta-pill">via ${esc(ev.via.join(' \u2192 '))}</span>`
          : '';
        return `<div class="sw-ev ${cls}">
          <div class="sw-ev-top">
            <div class="sw-ev-route">
              <span class="tag ${ev.kind === 'orch' ? 'swarm' : (ev.kind === 'runs' ? 'swarm-res' : 'sw-a2a')}">${esc(ev.kind.toUpperCase())}</span>
              <span>${esc(ev.from)}</span><span class="sw-arrow">&rarr;</span><span>${esc(ev.to)}</span>
              ${viaHtml}
            </div>
            <div class="sw-toolbar">
              <span class="d-meta-pill">${esc(ev.meta || '')}</span>
              ${ev.runId && ev.instId ? `<button type="button" data-act="swarm-run-ctrl" data-inst="${esc(ev.instId)}" data-op="stream" data-runid="${esc(ev.runId)}" data-agent="${esc(ev.agentName || '')}">Stream</button><button type="button" class="danger" data-act="swarm-run-ctrl" data-inst="${esc(ev.instId)}" data-op="kill" data-runid="${esc(ev.runId)}" data-agent="${esc(ev.agentName || '')}">Kill</button>` : ''}
            </div>
          </div>
          ${ev.body ? `<pre class="sw-ev-body">${escPre(ev.body)}</pre>` : ''}
        </div>`;
      }).join('')
    : '<div class="sw-empty">Aucune interaction A2A ou ex&eacute;cution enregistr&eacute;e pour ce filtre.</div>';

  return `<div class="sw-topo">
      <div class="sw-topo-col">
        <div class="sw-topo-head"><span>Topologie de l'essaim</span><span>${esc(String(insts.length))} orch. &middot; ${esc(String(ress.length))} r&eacute;sid.</span></div>
        ${instNodes ? `<div class="sw-topo-sub">Orchestrateurs (${esc(String(insts.length))})</div>${instNodes}` : ''}
        ${(resNodes || emptyResHint) ? `<div class="sw-topo-sub">Agents r&eacute;sidents MCP (${esc(String(ress.length))})</div>${resNodes}${emptyResHint}` : ''}
      </div>
      <div class="sw-topo-col">
        <div class="sw-topo-head"><span>Liens A2A &amp; MCP</span><span>${esc(String(edges.length))}</span></div>
        ${colEdges}
      </div>
    </div>

    <div class="sw-form">
      <div class="sw-sec-head">
        <h2>Interaction A2A rapide (<code>ask</code>)</h2>
        ${!resOpts ? '<span class="d-meta-pill">D&eacute;marrez un agent r&eacute;sident UP pour activer l\'envoi direct</span>' : ''}
      </div>
      <div class="sw-a2a-bar">
        <input id="swA2aFrom" placeholder="Exp&eacute;diteur" value="mcp-control" aria-label="Exp&eacute;diteur A2A" ${resOpts ? '' : 'disabled'}>
        <select id="swA2aTo" aria-label="Agent destinataire A2A" ${resOpts ? '' : 'disabled'}>
          ${resOpts || '<option value="">Aucun r&eacute;sident UP</option>'}
        </select>
        <input id="swA2aVia" placeholder="via (opt. ex: a,b)" aria-label="Cha&icirc;ne via A2A" ${resOpts ? '' : 'disabled'}>
        <input id="swA2aPrompt" placeholder="Message A2A &agrave; envoyer &agrave; l'agent (Entr&eacute;e pour envoyer)&hellip;" aria-label="Message A2A" ${resOpts ? '' : 'disabled'}>
        <button type="button" class="primary" data-act="swarm-a2a-send" ${resOpts ? '' : 'disabled'}>Envoyer A2A</button>
      </div>
    </div>

    <div class="sw-sec-head">
      <h2>Chronologie des interactions (${esc(String(filteredEvents.length))})</h2>
      <div class="sw-toolbar">
        <button type="button" class="exp-pill ${swarmA2aFilter==='all'?'sel':''}" data-act="swarm-a2a-filter" data-mode="all">Tous</button>
        <button type="button" class="exp-pill ${swarmA2aFilter==='a2a'?'sel':''}" data-act="swarm-a2a-filter" data-mode="a2a">A2A</button>
        <button type="button" class="exp-pill ${swarmA2aFilter==='orch'?'sel':''}" data-act="swarm-a2a-filter" data-mode="orch">Parall&egrave;le</button>
        <button type="button" class="exp-pill ${swarmA2aFilter==='runs'?'sel':''}" data-act="swarm-a2a-filter" data-mode="runs">Runs</button>
        <button type="button" class="exp-pill ${swarmA2aFilter==='err'?'sel':''}" data-act="swarm-a2a-filter" data-mode="err">Erreurs</button>
        ${swarmA2aEvents.length ? '<button type="button" data-act="swarm-a2a-clear">Vider</button>' : ''}
      </div>
    </div>
    <div class="sw-timeline">${timelineHtml}</div>`;
}

function renderClassSelect(agentName, serverId, curCls) {
  const opts = [['auto', 'Logo auto']].concat(SWARM_CLASSES).map(([id, lbl]) => {
    const sel = (id === 'auto' && !curCls) || (id === curCls);
    return `<option value="${esc(id)}"${sel ? ' selected' : ''}>${esc(lbl.split(' ')[0])}</option>`;
  }).join('');
  return `<select class="sw-cls-sel" aria-label="Classe de ${esc(agentName || serverId)}" data-act="swarm-set-cls" data-agent="${esc(agentName || '')}" data-id="${esc(serverId || '')}" title="Changer la classe / le logo officiel de cet agent">${opts}</select>`;
}

function swarmDefaultNewRunner(agents) {
  if (swarmNewRunner) return swarmNewRunner;
  if (agents.length && !agents.some(a => a.runner === 'claude')) {
    return agents[0].runner || 'hermes';
  }
  return 'claude';
}

function renderSwarmCreateStudio(activeUpInst, upInsts, agents) {
  const defNewRunner = swarmDefaultNewRunner(agents);
  const templates = (activeUpInst && activeUpInst.templates) || [];
  const selTpl = swarmNewTemplate ? templates.find(t => t.name === swarmNewTemplate) : null;
  const clsOpts = SWARM_CLASSES.map(([id, lbl]) =>
    `<option value="${esc(id)}"${swarmNewClass === id ? ' selected' : ''}>${esc(lbl)}</option>`
  ).join('');

  const runnerCounts = {hermes: 0, antigravity: 0, claude: 0, arena: 0};
  agents.forEach(a => {
    const r = a.runner || 'claude';
    runnerCounts[r] = (runnerCounts[r] || 0) + 1;
  });

  const hermesProfiles = agents.filter(a => a.runner === 'hermes').map(a => a.name);
  const otherProfiles = agents.filter(a => a.runner !== 'hermes').map(a => a.name);
  const cloneCandidates = defNewRunner === 'hermes' ? hermesProfiles : otherProfiles;

  const modelPresets = defNewRunner === 'hermes'
    ? ['glm-5.3', 'deepseek-chat', 'deepseek-reasoner', 'claude-sonnet-4-5']
    : (defNewRunner === 'antigravity'
        ? ['gemini-2.5-pro', 'gemini-2.5-flash']
        : ['sonnet', 'opus', 'haiku']);
  const modelDatalist = `<datalist id="swModelPresets">${modelPresets.map(m => `<option value="${esc(m)}"></option>`).join('')}</datalist>`;
  const cloneDatalist = `<datalist id="swClonePresets">${cloneCandidates.map(n => `<option value="${esc(n)}"></option>`).join('')}</datalist>`;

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

  const tplHintHtml = selTpl ? `<div class="sw-tpl-hint">
    <span><b>${esc(selTpl.name)}</b> &mdash; ${esc(selTpl.description || '')}</span>
    ${(selTpl.requiredVars && selTpl.requiredVars.length) ? `<span class="d-meta-pill">Variables requises : ${esc(selTpl.requiredVars.join(', '))}</span>` : ''}
    ${(selTpl.expectedMcpServers && selTpl.expectedMcpServers.length) ? `<span class="d-meta-pill">MCP attendus : ${esc(selTpl.expectedMcpServers.join(', '))}</span>` : ''}
    ${(selTpl.defaults && selTpl.defaults.bridgePort) ? `<span class="d-meta-pill">Bridge :${esc(String(selTpl.defaults.bridgePort))}</span>` : ''}
  </div>` : '';

  const runnerDefs = [
    {
      id: 'hermes',
      title: 'Hermes',
      badge: runnerCounts.hermes ? `<span class="tag sw-idle">${esc(String(runnerCounts.hermes))} configur&eacute;${runnerCounts.hermes > 1 ? 's' : ''}</span>` : '<span class="d-meta-pill">profil YAML</span>',
      sub: 'Profil isol\u00e9 ~/.hermes (SOUL.md, config.yaml, clonage 1-clic)',
    },
    {
      id: 'antigravity',
      title: 'Antigravity',
      badge: runnerCounts.antigravity ? `<span class="tag sw-idle">${esc(String(runnerCounts.antigravity))} configur&eacute;${runnerCounts.antigravity > 1 ? 's' : ''}</span>` : '<span class="tag swarm-res">CLI pr&ecirc;t</span>',
      sub: 'Ex\u00e9cution locale directe via agy CLI (Gemini 2.5 Pro / Flash)',
    },
    {
      id: 'claude',
      title: 'Claude Code',
      badge: runnerCounts.claude ? `<span class="tag sw-idle">${esc(String(runnerCounts.claude))} configur&eacute;${runnerCounts.claude > 1 ? 's' : ''}</span>` : '<span class="d-meta-pill">cl&eacute; API</span>',
      sub: 'Claude CLI avec settings.json, .mcp.json et ANTHROPIC_AUTH_TOKEN',
    },
    {
      id: 'arena',
      title: 'AgentArena',
      badge: runnerCounts.arena ? `<span class="tag sw-idle">${esc(String(runnerCounts.arena))} configur&eacute;${runnerCounts.arena > 1 ? 's' : ''}</span>` : '<span class="d-meta-pill">trading</span>',
      sub: 'Agent de trading de l’arène : clé Ed25519 + arena.toml, toujours résident, tours opérés par le conductor',
    },
  ];
  const runnerCards = runnerDefs.map(r => {
    const isSel = defNewRunner === r.id;
    return `<button type="button" class="sw-runner-card ${isSel ? 'is-sel' : ''}" data-act="swarm-pick-runner" data-runner="${esc(r.id)}" aria-pressed="${isSel ? 'true' : 'false'}">
      <span class="sw-runner-top"><span class="sw-runner-nm">${swarmRunnerIcon(r.id, 'lg')}<span>${esc(r.title)}</span></span>${r.badge}</span>
      <span class="sw-runner-sub">${esc(r.sub)}</span>
    </button>`;
  }).join('');

  const cloneLabel = defNewRunner === 'hermes' ? 'Cloner un profil Hermes' : 'Copier env (copyEnvFrom)';
  const cloneHint = defNewRunner === 'hermes'
    ? (hermesProfiles.length ? `${hermesProfiles.length} profil(s)` : 'optionnel')
    : 'optionnel';
  const clonePlaceholder = defNewRunner === 'hermes'
    ? (hermesProfiles[0] ? `ex. ${hermesProfiles[0]} (copie cl\u00e9s & config)` : 'ex. explorateur (profil existant)')
    : 'Agent source ou chemin settings.json';

  return `<div class="sw-studio" id="swCreateStudio">
    ${modelDatalist}${cloneDatalist}
    <input type="hidden" id="swNewRunner" value="${esc(defNewRunner)}">
    <div class="sw-studio-head">
      <div class="sw-studio-id">
        <div id="swNewClsPrev" class="sw-studio-avatar">${swarmIconSvg('ic-hornet', swarmNewClass, 'resident', swarmNewClass)}</div>
        <div>
          <h2 class="sw-studio-title">Studio de cr&eacute;ation d'agent <span class="tag swarm">${esc(selTpl ? selTpl.name : 'sur mesure')}</span> ${swarmRunnerBadge(defNewRunner)}</h2>
          <div class="sw-studio-sub">Orchestrateur cible : ${esc(activeUpInst ? activeUpInst.label : 'aucune instance UP')} &middot; Configuration persist&eacute;e et pr&ecirc;te pour LiteMCP / A2A</div>
        </div>
      </div>
      ${agents.length > 0 ? `<button type="button" data-act="swarm-toggle-create">Fermer</button>` : ''}
    </div>

    <div class="sw-studio-body">
      <div class="sw-studio-sec">
        <div class="sw-step-lbl">
          <span class="sw-step-l"><span class="sw-step-num">01</span> Arch&eacute;type &amp; Mod&egrave;le m&eacute;tier</span>
          <span class="sw-lbl-hint">${esc(String(templates.length))} mod&egrave;le(s) Swarm-control</span>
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
        <div class="sw-tpl-hint"><span>Cr&eacute;ation limit&eacute;e aux runners natifs. Un runner g&eacute;n&eacute;rique (gemini, opencode&hellip; ou <code>runners/&lt;nom&gt;.json</code>) n'a ni profil, ni r&eacute;sidence, ni pairs : lancez-le depuis Console ou Runs.</span></div>
        <div class="sw-studio-grid">
          <div class="sw-field">
            <label for="swNewName"><span>Identifiant de l'agent</span><span class="sw-lbl-hint">${defNewRunner === 'hermes' ? '[a-z0-9_-]' : '[A-Za-z0-9_-]'}</span></label>
            <input id="swNewName" placeholder="${defNewRunner === 'hermes' ? 'ex. analyste_ia, ops_bot' : 'ex. reviewer, architecte, ops'}" autocomplete="off">
          </div>
          <div class="sw-field">
            <label for="swNewClass"><span>Classe &amp; Embl&egrave;me SVG</span><span class="sw-lbl-hint">ic&ocirc;ne anim&eacute;e</span></label>
            <select id="swNewClass" data-act="swarm-new-cls">${clsOpts}</select>
          </div>
          <div class="sw-field">
            <label for="swNewModel"><span>Mod&egrave;le IA</span><span class="sw-lbl-hint">optionnel</span></label>
            <input id="swNewModel" list="swModelPresets" placeholder="ex. ${esc(modelPresets.slice(0, 2).join(', '))}">
          </div>
          <div class="sw-field">
            <label for="swNewClone"><span>${esc(cloneLabel)}</span><span class="sw-lbl-hint">${esc(cloneHint)}</span></label>
            <input id="swNewClone" list="swClonePresets" placeholder="${esc(clonePlaceholder)}">
          </div>
        </div>
      </div>

      <div class="sw-studio-sec">
        <div class="sw-step-lbl">
          <span class="sw-step-l"><span class="sw-step-num">03</span> Persona syst&egrave;me &amp; D&eacute;ploiement</span>
          <span class="sw-lbl-hint">${defNewRunner === 'hermes' ? 'SOUL.md' : 'prompt.md'}</span>
        </div>
        <div class="sw-field">
          <label for="swNewPrompt"><span>Instructions syst&egrave;me</span><span class="sw-lbl-hint">${selTpl ? 'optionnel (mod\u00e8le ' + esc(selTpl.name) + ' actif)' : 'requis sans mod\u00e8le'}</span></label>
          <textarea id="swNewPrompt" placeholder="${selTpl ? 'Laissez vide pour utiliser la persona officielle du mod\u00e8le \u00ab ' + esc(selTpl.name) + ' \u00bb, ou ajoutez vos consignes sp\u00e9cifiques\u2026' : 'D\u00e9crivez la mission, les outils autoris\u00e9s et le format de r\u00e9ponse attendu de cet agent\u2026'}"></textarea>
        </div>
        <div class="sw-opt-grid">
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
        </div>
      </div>
    </div>

    <div class="sw-studio-foot">
      <div class="sw-studio-foot-meta">Cible : <b>${esc(activeUpInst ? activeUpInst.label : 'indisponible')}</b> &middot; Runner : <b>${esc(defNewRunner)}</b>${selTpl ? ` &middot; Mod&egrave;le : <b>${esc(selTpl.name)}</b>` : ''}</div>
      <div class="sw-studio-foot-acts">
        ${agents.length > 0 ? `<button type="button" data-act="swarm-toggle-create">Annuler</button>` : ''}
        <button type="button" class="primary" data-act="swarm-create-submit" ${(!upInsts.length || swarmCreating) ? 'disabled' : ''}>${swarmCreating ? 'Cr\u00e9ation en cours\u2026' : 'Cr\u00e9er l\'agent'}</button>
      </div>
    </div>
  </div>`;
}

function renderSwarmAgentsTab(insts, agents) {
  const upInsts = insts.filter(i => i.state === 'UP');
  const instOpts = insts.map(i =>
    `<option value="${esc(i.id)}"${swarmSelectedInst === i.id ? ' selected' : ''}>${esc(i.label)} (${esc(i.state)})</option>`
  ).join('');

  const filtered = agents.filter(a => {
    if (swarmSelectedInst && insts.length > 1 && a._instanceId !== swarmSelectedInst) return false;
    if (swarmFilterRunner !== 'all' && (a.runner || '') !== swarmFilterRunner) return false;
    if (swarmFilterState === 'resident' && !a.resident) return false;
    if (swarmFilterState === 'running' && !a.running) return false;
    if (swarmFilterState === 'session' && !a.hasSession) return false;
    if (swarmSearch) {
      const hay = ((a.name || '') + ' ' + (a.runner || '') + ' ' + (a.model || '') + ' ' + (a.class || '')).toLowerCase();
      if (!hay.includes(swarmSearch.toLowerCase())) return false;
    }
    return true;
  });

  const activeUpInst = upInsts.find(i => i.id === swarmSelectedInst) || upInsts[0] || null;
  const studioOpen = swarmCreateOpen || (upInsts.length > 0 && agents.length === 0);
  const createHtml = studioOpen ? renderSwarmCreateStudio(activeUpInst, upInsts, agents) : '';

  let cardsHtml = '';
  const hasActiveFilter = swarmFilterRunner !== 'all' || swarmFilterState !== 'all' || Boolean(swarmSearch.trim());
  const runnerFilterOpts = [...new Set(SWARM_NATIVE_RUNNERS.concat(agents.map(a => a.runner).filter(Boolean)))];
  if (!upInsts.length) {
    cardsHtml = `<div class="sw-empty">Aucune instance Swarm-control UP disponible pour lister ou cr&eacute;er des agents.</div>`;
  } else if (!agents.length) {
    cardsHtml = '';
  } else if (!filtered.length) {
    cardsHtml = `<div class="sw-empty"><div>Aucun agent ne correspond aux filtres courants.</div>${hasActiveFilter ? '<div class="sw-empty-acts"><button type="button" data-act="swarm-filter-reset">R&eacute;initialiser les filtres</button></div>' : ''}</div>`;
  } else {
    cardsHtml = '<div class="sw-grid">';
    for (const a of filtered) {
      const matchedRes = swarmFindResidentFor(a.name);
      const isRes = Boolean(a.resident || (matchedRes && matchedRes.state === 'UP'));
      const resUrl = (a.resident && a.resident.url) || (matchedRes && matchedRes.url) || '';
      const unfollowedUrl = (a.resident && a.resident.url && !matchedRes) ? a.resident.url : '';
      const consoleTgt = matchedRes
        ? 'res:' + matchedRes.id
        : 'inst:' + a._instanceId + ':' + a.name;
      const aCls = a.class || (matchedRes && (matchedRes.swarm_class || (matchedRes.status && matchedRes.status.class))) || '';
      const mcpCount = Array.isArray(a.mcpServers) ? a.mcpServers.length : 0;
      const promptKb = a.promptBytes != null ? (a.promptBytes >= 1024 ? (a.promptBytes / 1024).toFixed(1) + ' Ko' : a.promptBytes + ' o') : '';
      cardsHtml += `<div class="sw-card ${isRes ? 'is-resident' : ''}">
        <div class="sw-card-head">
          <div class="sw-card-title">${swarmIconSvg('ic-hornet', a.name, 'resident', aCls)}<span class="nm">${esc(a.name)}</span></div>
          <div class="sw-toolbar">
            ${renderClassSelect(a.name, matchedRes ? matchedRes.id : '', aCls)}
            ${isRes ? '<span class="tag swarm-res">R&Eacute;SIDENT ON</span>' : '<span class="d-meta-pill">inactif</span>'}
          </div>
        </div>
        <div class="sw-card-meta">
          ${swarmRunnerBadge(a.runner)}
          ${a.model ? `<span class="d-meta-pill">${esc(a.model)}</span>` : ''}
          ${promptKb ? `<span class="d-meta-pill" title="Taille du prompt">${esc(promptKb)}</span>` : ''}
          ${mcpCount ? `<span class="d-meta-pill" title="${esc(a.mcpServers.join(', '))}">${esc(String(mcpCount))} MCP</span>` : ''}
          ${a.hasSession ? `<span class="tag sw-idle" title="${esc(a.sessionId || 'session active')}">session</span>` : ''}
          ${a.running ? '<span class="tag sw-busy">running</span>' : ''}
          ${resUrl ? `<span class="srow-pill">${esc(resUrl.replace(/^https?:\/\//, ''))}</span>` : ''}
        </div>
        ${a.warning ? `<div class="sw-card-err">${esc(a.warning)}</div>` : ''}
        <div class="sw-card-acts">
          ${isRes
            ? `<button type="button" class="danger" data-act="swarm-agent-stop" data-inst="${esc(a._instanceId)}" data-name="${esc(a.name)}" data-runner="${esc(a.runner || '')}">Stopper</button>`
            : `<button type="button" class="primary" data-act="swarm-agent-start" data-inst="${esc(a._instanceId)}" data-name="${esc(a.name)}" data-runner="${esc(a.runner || '')}">D&eacute;marrer r&eacute;sident</button>`}
          ${unfollowedUrl ? `<button type="button" class="primary" data-act="swarm-follow-url" data-url="${esc(unfollowedUrl)}" data-name="${esc(a.name)}">Suivre</button>` : ''}
          <button type="button" data-act="swarm-open-console" data-target="${esc(consoleTgt)}" data-agent="${esc(a.name)}" data-inst="${esc(a._instanceId)}">Console</button>
          <button type="button" data-act="swarm-load-cfg" data-inst="${esc(a._instanceId)}" data-name="${esc(a.name)}" data-runner="${esc(a.runner || '')}">Config</button>
          <button type="button" class="danger" data-act="swarm-agent-delete" data-inst="${esc(a._instanceId)}" data-name="${esc(a.name)}" data-runner="${esc(a.runner || '')}">Supprimer</button>
        </div>
      </div>`;
    }
    cardsHtml += '</div>';
  }

  return `${createHtml}
    <div class="sw-filter-bar">
      <div class="sw-toolbar">
        ${insts.length > 1 ? `<select id="swInstSel" aria-label="Instance Swarm" data-act="swarm-inst-change">${instOpts}</select>` : ''}
        <select id="swRunFilter" aria-label="Filtrer par runner" data-act="swarm-filter-change">
          <option value="all"${swarmFilterRunner==='all'?' selected':''}>Tous runners</option>
          ${runnerFilterOpts.map(r => `<option value="${esc(r)}"${swarmFilterRunner===r?' selected':''}>${esc(r)}</option>`).join('')}
        </select>
        <select id="swStateFilter" aria-label="Filtrer par &eacute;tat" data-act="swarm-filter-change">
          <option value="all"${swarmFilterState==='all'?' selected':''}>Tous &eacute;tats</option>
          <option value="resident"${swarmFilterState==='resident'?' selected':''}>R&eacute;sidents actifs</option>
          <option value="running"${swarmFilterState==='running'?' selected':''}>En cours</option>
          <option value="session"${swarmFilterState==='session'?' selected':''}>Avec session</option>
        </select>
        <input id="swAgentSearch" placeholder="Rechercher un agent (nom, runner, mod&egrave;le)&hellip;" value="${esc(swarmSearch)}" data-act="swarm-filter-change">
        ${hasActiveFilter ? `<span class="d-meta-pill">${esc(String(filtered.length))}/${esc(String(agents.length))}</span><button type="button" data-act="swarm-filter-reset">R&eacute;initialiser</button>` : ''}
      </div>
      ${agents.length > 0 ? `<button type="button" class="primary" data-act="swarm-toggle-create">${swarmCreateOpen ? 'Fermer le studio' : '+ Nouvel agent'}</button>` : ''}
    </div>
    ${cardsHtml}`;
}

function swarmWiredMcpSet(filesMap, runner) {
  const wired = new Set();
  if (!filesMap) return wired;
  if (filesMap['.mcp.json'] != null) {
    try {
      const raw = filesMap['.mcp.json'];
      const parsed = typeof raw === 'string' ? JSON.parse(raw) : raw;
      const map = (parsed && (parsed.mcpServers || parsed.servers)) || {};
      Object.keys(map).forEach(k => wired.add(k.toLowerCase()));
    } catch (_) {}
  }
  if (runner === 'hermes' && typeof filesMap['settings.json'] === 'string') {
    const m = filesMap['settings.json'].match(/^mcp_servers:\s*$([\s\S]*)/m);
    if (m) {
      for (const line of m[1].split(/\r?\n/)) {
        if (line.trim() && !/^\s/.test(line)) break;
        const km = line.match(/^  ([A-Za-z0-9_.-]+):/);
        if (km) wired.add(km[1].toLowerCase());
      }
    }
  }
  return wired;
}

function swarmMcpCandidates() {
  const selfName = (swarmCfgAgent || '').toLowerCase();
  const list = (state && Array.isArray(state.servers))
    ? state.servers.filter(s => s.swarm_kind !== 'instance' && (s.swarm_agent || '').toLowerCase() !== selfName)
    : ((swarmData && swarmData.mcp_targets) || []).filter(t => t.swarm_kind !== 'instance');
  return list.slice(0, 32);
}

function swarmHermesYamlModel(yaml) {
  if (typeof yaml !== 'string' || !yaml) return '';
  let inModel = false;
  for (const line of yaml.split(/\r?\n/)) {
    if (!line.startsWith(' ') && !line.startsWith('\t')) {
      inModel = line.trimEnd() === 'model:';
      continue;
    }
    if (inModel) {
      const m = line.trim().match(/^default:\s*(.+)$/);
      if (m) return m[1].trim().replace(/^['"]|['"]$/g, '');
    }
  }
  return '';
}

function swarmIsCfgFileWritable(file, runner, isGlobalRo) {
  if (isGlobalRo || !file || file === '.env') return false;
  if (runner === 'antigravity') return file === 'prompt.md' || file === 'settings.json';
  return ['prompt.md', 'settings.json', '.mcp.json', 'skill.md'].includes(file);
}

function swarmSettingsHasMaskedSecrets(rawJson) {
  if (typeof rawJson !== 'string' || !rawJson) return false;
  try {
    const doc = JSON.parse(rawJson);
    if (!doc || typeof doc.env !== 'object' || !doc.env) return false;
    return Object.values(doc.env).some(v => v === '***');
  } catch (_) {
    return false;
  }
}

function swarmUpdateHermesMcpYaml(rawYaml, managedKeysSet, newBlocks) {
  const keptLines = [];
  const preservedBlocks = [];
  let inMcp = false;
  let curBlock = null;
  for (const line of String(rawYaml || '').split(/\r?\n/)) {
    const isTop = !line.startsWith(' ') && !line.startsWith('\t') && line.trim() !== '';
    if (isTop) {
      if (curBlock) { preservedBlocks.push(curBlock); curBlock = null; }
      inMcp = line.trimEnd() === 'mcp_servers:';
      if (!inMcp) keptLines.push(line);
      continue;
    }
    if (!inMcp) {
      keptLines.push(line);
      continue;
    }
    const indent = line.length - line.trimStart().length;
    const t = line.trim();
    if (indent === 2 && t.endsWith(':') && !t.startsWith('-')) {
      if (curBlock) preservedBlocks.push(curBlock);
      curBlock = {name: t.slice(0, -1), lines: []};
    } else if (curBlock && t) {
      curBlock.lines.push(line);
    }
  }
  if (curBlock) preservedBlocks.push(curBlock);

  const finalBlocks = preservedBlocks
    .filter(b => !managedKeysSet.has(b.name.toLowerCase()))
    .concat(newBlocks);
  const base = keptLines.join('\n').trimEnd();
  if (finalBlocks.length) {
    const rendered = finalBlocks.map(b => `  ${b.name}:\n` + b.lines.join('\n')).join('\n');
    return (base ? base + '\n\nmcp_servers:\n' : 'mcp_servers:\n') + rendered + '\n';
  }
  return base ? base + '\n' : '';
}

function renderSwarmQuickCfg(filesMap, activeRunner, isReadOnly, fallbackModel) {
  if (isReadOnly || !swarmCfgAgent) return '';
  let parsed = null;
  if (activeRunner !== 'hermes' && typeof filesMap['settings.json'] === 'string') {
    try { parsed = JSON.parse(filesMap['settings.json']); } catch (_) {}
  }
  const curModel = activeRunner === 'hermes'
    ? (swarmHermesYamlModel(filesMap['settings.json']) || fallbackModel || '')
    : ((parsed && parsed.env && parsed.env.ANTHROPIC_MODEL) || (parsed && parsed.model) || fallbackModel || '');
  const sched = parsed && typeof parsed.schedule === 'object' ? parsed.schedule : null;
  const schedRow = activeRunner !== 'hermes'
    ? `<div class="sw-quick-sched">
        <input id="swQuickSchedEvery" placeholder="Cycle (5m, 1h)" value="${esc((sched && sched.every) || '')}">
        <input id="swQuickSchedWin" placeholder="Fen&ecirc;tre 09:00-18:00" value="${esc((sched && sched.window) || '')}">
        <input id="swQuickSchedPrompt" placeholder="Prompt planifi&eacute; (from: schedule)&hellip;" value="${esc((sched && sched.prompt) || '')}">
        <button type="button" data-act="swarm-cfg-set-sched">Planifier</button>
        ${sched ? '<button type="button" class="danger" data-act="swarm-cfg-clr-sched">Retirer</button>' : '<span></span>'}
      </div>`
    : '';
  return `<div class="sw-quick-cfg">
    <div class="sw-logs-head"><span>Param&egrave;tres rapides (${esc(activeRunner)})</span></div>
    <div class="sw-quick-row">
      <input id="swQuickModel" placeholder="Mod&egrave;le IA (ex. sonnet, glm-5.3, gemini-2.5-pro)" value="${esc(curModel)}">
      <button type="button" data-act="swarm-cfg-set-model">Appliquer mod&egrave;le</button>
    </div>
    <div class="sw-quick-env">
      <input id="swQuickEnvK" placeholder="Cl&eacute; ENV (ex. DISCORD_BOT_TOKEN)">
      <input id="swQuickEnvV" type="password" placeholder="Valeur secr&egrave;te (jamais lue en clair)">
      <button type="button" data-act="swarm-cfg-set-env">Poser ENV</button>
    </div>
    ${schedRow}
  </div>`;
}

function renderSwarmMcpSection(filesMap, activeRunner, isReadOnly) {
  const candidates = swarmMcpCandidates();
  if (!candidates.length || activeRunner === 'antigravity') return '';
  const wiredSet = swarmWiredMcpSet(filesMap, activeRunner);
  const checks = candidates.map(t => {
    const n = typeof srvName === 'function' ? srvName(t) : String(t.label || t.id || '');
    const isChecked = wiredSet.has(String(t.id || '').toLowerCase())
      || wiredSet.has(String(n || '').toLowerCase())
      || wiredSet.has(String(t.label || '').toLowerCase());
    const modeTag = t.hybrid_path ? 'HYBRIDE' : 'HTTP';
    return `<label class="sw-mcp-chip"><input type="checkbox" class="sw-mcp-cb" value="${esc(t.label)}" data-sid="${esc(t.id)}"${isChecked ? ' checked' : ''}> <span>${esc(t.label)}</span> <span class="d-meta-pill">${modeTag}</span></label>`;
  }).join('');
  return `<div class="sw-field">
    <label>Serveurs MCP Control c&acirc;bl&eacute;s dans <code>mcpServers</code> (${esc(String(candidates.length))})</label>
    <div class="sw-mcp-list">${checks}</div>
    <div><button type="button" data-act="swarm-cfg-wire-mcp" ${(!swarmCfgAgent || isReadOnly) ? 'disabled' : ''}>Appliquer les serveurs coch&eacute;s</button></div>
  </div>`;
}

function swarmAvailableCfgFiles(filesMap, runner) {
  const keys = Object.keys(filesMap || {});
  if (!keys.length) {
    if (runner === 'antigravity') return ['prompt.md', 'settings.json'];
    if (runner === 'hermes') return ['prompt.md', 'settings.json', '.mcp.json', '.env'];
    return ['prompt.md', 'settings.json', '.mcp.json', 'skill.md'];
  }
  const order = ['prompt.md', 'settings.json', '.mcp.json', 'skill.md', '.env'];
  const sorted = order.filter(k => keys.includes(k));
  keys.forEach(k => { if (!sorted.includes(k)) sorted.push(k); });
  if (runner === 'claude' && !sorted.includes('skill.md')) sorted.push('skill.md');
  return sorted;
}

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
        ${st.rebuildNeeded === true ? '<span class="tag sw-busy" title="Le binaire compil&eacute; de cet agent n\'est pas &agrave; la version de l\'instance Swarm-control">REBUILD REQUIS</span>' : ''}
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
      ${runningAsk.length ? `<div class="sw-status-bar"><div class="sw-status-meta"><span class="spin">${ic('refresh')}</span><span>${esc(String(runningAsk.length))} requ&ecirc;te(s) en cours&hellip;</span></div></div>` : ''}
      <div class="sw-feed" id="swConsoleFeed">${feedHtml}</div>
      <div class="sw-field">
        <label for="swAskPrompt">Prompt <span class="d-meta-pill">Ctrl+Entr&eacute;e</span></label>
        <textarea id="swAskPrompt" placeholder="Votre message pour l'agent&hellip;" ${targetOpts.length ? '' : 'disabled'}></textarea>
      </div>
      <div class="sw-toolbar">
        ${isArchMode ? `${swarmRunnerDatalist()}${swarmRunnerInput('id="swAskRunner" aria-label="Runner arch&eacute;type"', 'claude')}<select id="swAskArch" aria-label="Arch&eacute;type">${archOpts}</select>` : `<input id="swAskFrom" placeholder="from (ex. mcp-control)" value="mcp-control" ${targetOpts.length ? '' : 'disabled'}>`}
        <input id="swAskModel" placeholder="mod&egrave;le (opt.)" ${targetOpts.length ? '' : 'disabled'}>
        ${(isInstMode || isArchMode) ? `<input id="swAskPath" placeholder="workdir path (opt.)" ${targetOpts.length ? '' : 'disabled'}><label class="sw-check"><input type="checkbox" id="swAskVerify"> Relire (verifier)</label>` : ''}
        <button type="button" class="primary" data-act="swarm-send-ask" data-target="${esc(swarmConsoleTarget)}" ${targetOpts.length ? '' : 'disabled'}>Envoyer</button>
        <button type="button" data-act="swarm-clear-feed" data-target="${esc(swarmConsoleTarget)}">Effacer vue</button>
      </div>
    </div>

    <div class="sw-console-box">
      <div class="sw-sec-head">
        <h2>Configuration${swarmCfgAgent ? ' : ' + esc(swarmCfgAgent) + ' ' + swarmRunnerBadge(activeRunner) : ''}${isGlobalRo ? ' <span class="d-meta-pill">lecture seule</span>' : ''}</h2>
        <div class="sw-toolbar">
          <select id="swCfgAgentSel" aria-label="Agent &agrave; configurer" data-act="swarm-cfg-pick">
            <option value="">Choisir un agent&hellip;</option>
            ${agents.map(a => `<option value="${esc(a._instanceId)}|${esc(a.name)}|${esc(a.runner || '')}"${swarmCfgAgent === a.name && (!swarmCfgRunner || swarmCfgRunner === a.runner) ? ' selected' : ''}>${esc(a.name)} (${esc(a.runner || '?')})</option>`).join('')}
          </select>
        </div>
      </div>
      <div class="sw-tabs">
        ${cfgFiles.map(f => `<button type="button" class="sw-tab ${swarmCfgFile===f?'sel':''}" data-act="swarm-cfg-file" data-file="${esc(f)}">${esc(f)}</button>`).join('')}
      </div>
      <div class="sw-field">
        <label for="swCfgEditor"><span>${esc(swarmCfgFile)}${activeRunner === 'hermes' && swarmCfgFile === 'prompt.md' ? ' (SOUL.md)' : (activeRunner === 'hermes' && swarmCfgFile === 'settings.json' ? ' (config.yaml)' : '')}</span><span class="sw-toolbar">${swarmCfgDirty ? '<span class="tag sw-busy" id="swCfgDirtyBadge">non enregistr&eacute;</span>' : ''}${(!swarmCfgAgent || isReadOnlyFile) ? '' : '<span class="d-meta-pill">Ctrl+S</span>'}</span></label>
        <textarea id="swCfgEditor" placeholder="S&eacute;lectionnez un agent ci-dessus pour lire et modifier sa configuration&hellip;" ${(!swarmCfgAgent || isReadOnlyFile) ? 'disabled' : ''}>${esc(curContent)}</textarea>
      </div>
      <div class="sw-toolbar">
        <button type="button" class="primary" data-act="swarm-cfg-save" ${(!swarmCfgAgent || isReadOnlyFile) ? 'disabled' : ''}>Enregistrer ${esc(swarmCfgFile)}</button>
      </div>
      ${renderSwarmQuickCfg(filesMap, activeRunner, isGlobalRo, cfgAgObj && cfgAgObj.model)}
      ${renderSwarmMcpSection(filesMap, activeRunner, isGlobalRo)}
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
    ${swarmRunnerInput(`class="sw-par-runner" data-idx="${idx}" aria-label="Runner t&acirc;che ${idx + 1}"`, row.runner)}
    <input class="sw-par-agent" data-idx="${idx}" list="swKnownAgentsList" placeholder="agent (opt.)" value="${esc(row.agentName || '')}">
    <input class="sw-par-model" data-idx="${idx}" placeholder="mod&egrave;le (opt.)" value="${esc(row.model || '')}">
    <input class="sw-par-prompt" data-idx="${idx}" placeholder="Prompt pour la t&acirc;che #${idx + 1}&hellip;" value="${esc(row.prompt || '')}">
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
    : '<div class="sw-empty">Aucun run actif report&eacute; par Swarm-control.</div>';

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
        <h2>Run unitaire en arri&egrave;re-plan (<code>run_agent {background: true}</code>)</h2>
        ${insts.length > 1 ? `<select id="swBgInst" aria-label="Instance run">${instOpts}</select>` : ''}
      </div>
      <div class="sw-par-row">
        ${swarmRunnerInput('id="swBgRunner" aria-label="Runner arri&egrave;re-plan"', 'claude')}
        <input id="swBgAgent" list="swKnownAgentsList" placeholder="agent (opt.)">
        <select id="swBgArch" aria-label="Arch&eacute;type arri&egrave;re-plan">
          <option value="">sans arch&eacute;type</option>
          ${SWARM_CLASSES.map(([id, lbl]) => `<option value="${esc(id)}">${esc(lbl.split(' ')[0])}</option>`).join('')}
        </select>
        <input id="swBgPrompt" placeholder="Instruction &agrave; ex&eacute;cuter en arri&egrave;re-plan (Entr&eacute;e pour lancer)&hellip;">
        <button type="button" class="primary" data-act="swarm-bg-run" ${upInsts.length ? '' : 'disabled'}>Lancer</button>
      </div>
      <div class="sw-toolbar sw-bg-opts">
        <input id="swBgModel" placeholder="mod&egrave;le (opt.)" aria-label="Mod&egrave;le arri&egrave;re-plan">
        <input id="swBgPath" placeholder="workdir path (opt.)" aria-label="R&eacute;pertoire de travail">
        <label class="sw-check"><input type="checkbox" id="swBgVerify"> Relire (verifier)</label>
      </div>
    </div>

    <div class="sw-form">
      <div class="sw-sec-head">
        <h2>Ex&eacute;cution parall&egrave;le (<code>${parToolLbl}</code>, jusqu'&agrave; 10 t&acirc;ches)</h2>
        ${insts.length > 1 ? `<select id="swParInst" aria-label="Instance cible">${instOpts}</select>` : ''}
      </div>
      ${parRows}
      <div class="sw-toolbar">
        <button type="button" data-act="swarm-par-add">+ Ajouter une t&acirc;che</button>
        <label class="sw-check"><input type="checkbox" id="swParWait" checked> Attendre tous les r&eacute;sultats (<code>waitAll</code>)</label>
        <button type="button" class="primary" data-act="swarm-par-run" ${upInsts.length ? '' : 'disabled'}>Lancer en parall&egrave;le</button>
      </div>
    </div>

    <div class="sw-sec-head"><h2>Runs actifs (<code>${ctrlToolLbl}</code>) <span class="sw-tab-badge">${esc(String(allRuns.length))}</span></h2></div>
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

    <div class="sw-sec-head"><h2>Historique des t&acirc;ches de la session <span class="sw-tab-badge">${esc(String(jobs.length))}</span></h2></div>
    ${jobsHtml}`;
}

/* ===== Vues intégrées dans la fiche Détail d'un agent résident Swarm ===== */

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
    if (instId && s.swarm_agent) {
      await swarmLoadConfig(instId, s.swarm_agent, '', true);
    } else if (s.state === 'UP') {
      // Repli autonome via l'outil MCP `config` du résident lui-même
      const j = await postAction({action: 'swarm_resident_config', server_id: s.id}, {quiet: true});
      if (j && j.ok && j.data) {
        swarmCfgAgent = j.data.name || s.swarm_agent || s.label;
        swarmCfgData = j.data;
      }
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
      ${st.rebuildNeeded === true ? '<span class="tag sw-busy" title="Le binaire compil&eacute; de cet agent n\'est pas &agrave; la version de l\'instance Swarm-control">REBUILD REQUIS</span>' : ''}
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
        <input id="swAskFrom" placeholder="from (ex. mcp-control)" value="mcp-control">
        <input id="swAskModel" placeholder="mod&egrave;le (optionnel)">
        <button type="button" class="primary" data-act="swarm-send-ask" data-target="${esc(target)}" ${s.state === 'UP' ? '' : 'disabled'}>Envoyer</button>
        <button type="button" data-act="swarm-clear-feed" data-target="${esc(target)}">Effacer vue</button>
      </div>
    </div>
  </div>`;
}

function renderSwarmDetailCfg(s) {
  const agents = swarmAllAgents();
  const scopedAgents = agents.filter(a => !s.swarm_agent || (a.name || '').toLowerCase() === s.swarm_agent.toLowerCase());
  const cfgAg = swarmCfgAgent
    ? (agents.find(a => (a.name || '').toLowerCase() === swarmCfgAgent.toLowerCase() && (!swarmCfgRunner || a.runner === swarmCfgRunner))
        || agents.find(a => (a.name || '').toLowerCase() === swarmCfgAgent.toLowerCase()))
    : null;
  const activeRunner = (swarmCfgData && swarmCfgData.runner) || swarmCfgRunner || (cfgAg && cfgAg.runner) || 'claude';
  const filesMap = (swarmCfgData && swarmCfgData.files) || {};
  const cfgFiles = swarmAvailableCfgFiles(filesMap, activeRunner);
  if (!cfgFiles.includes(swarmCfgFile)) swarmCfgFile = cfgFiles[0] || 'prompt.md';
  const isGlobalRo = Boolean(swarmCfgData && swarmCfgData.read_only);
  const isReadOnly = !swarmIsCfgFileWritable(swarmCfgFile, activeRunner, isGlobalRo);
  const curContent = filesMap[swarmCfgFile] != null
    ? (typeof filesMap[swarmCfgFile] === 'string' ? filesMap[swarmCfgFile] : JSON.stringify(filesMap[swarmCfgFile], null, 2))
    : '';

  const cfgCls = (cfgAg && cfgAg.class) || s.swarm_class || '';
  return `<div class="sw-detail-pane">
    <div class="sw-console-box">
      <div class="sw-sec-head">
        <h2>${swarmIconSvg('ic-hornet', swarmCfgAgent || s.swarm_agent || s.label, 'resident', cfgCls)} Configuration &mdash; ${esc(swarmCfgAgent || s.swarm_agent || s.label)}${isGlobalRo ? ' <span class="d-meta-pill">lecture seule (via r&eacute;sident)</span>' : ''}</h2>
        <div class="sw-toolbar">
          ${renderClassSelect(s.swarm_agent || swarmCfgAgent || '', s.id, cfgCls)}
          ${agents.length ? `<select id="swCfgAgentSel" aria-label="Agent &agrave; configurer" data-act="swarm-cfg-pick">
            <option value="">Choisir un agent&hellip;</option>
            ${(scopedAgents.length ? scopedAgents : agents).map(a => `<option value="${esc(a._instanceId)}|${esc(a.name)}|${esc(a.runner || '')}"${swarmCfgAgent === a.name && (!swarmCfgRunner || swarmCfgRunner === a.runner) ? ' selected' : ''}>${esc(a.name)} (${esc(a.runner || '?')})</option>`).join('')}
          </select>` : ''}
          <button type="button" data-act="swarm-refresh">${ic('refresh')} Actualiser</button>
        </div>
      </div>
      <div class="sw-tabs">
        ${cfgFiles.map(f => `<button type="button" class="sw-tab ${swarmCfgFile===f?'sel':''}" data-act="swarm-cfg-file" data-file="${esc(f)}">${esc(f)}</button>`).join('')}
      </div>
      <div class="sw-field">
        <label for="swCfgEditor"><span>${esc(swarmCfgFile)}${activeRunner === 'hermes' && swarmCfgFile === 'prompt.md' ? ' (SOUL.md)' : (activeRunner === 'hermes' && swarmCfgFile === 'settings.json' ? ' (config.yaml)' : '')}</span><span class="sw-toolbar">${swarmCfgDirty ? '<span class="tag sw-busy" id="swCfgDirtyBadge">non enregistr&eacute;</span>' : ''}${isReadOnly ? '' : '<span class="d-meta-pill">Ctrl+S</span>'}</span></label>
        <textarea id="swCfgEditor" placeholder="Contenu de ${esc(swarmCfgFile)}&hellip;" ${isReadOnly ? 'disabled' : ''}>${esc(curContent)}</textarea>
      </div>
      <div class="sw-toolbar">
        <button type="button" class="primary" data-act="swarm-cfg-save" ${(!swarmCfgAgent || isReadOnly) ? 'disabled' : ''}>Enregistrer ${esc(swarmCfgFile)}</button>
      </div>
      ${renderSwarmQuickCfg(filesMap, activeRunner, isGlobalRo, cfgAg && cfgAg.model)}
      ${renderSwarmMcpSection(filesMap, activeRunner, isGlobalRo)}
    </div>
  </div>`;
}

/* ===== Handlers d'actions Swarm (appelés via la table ACT de app.js) ===== */

function swarmOpenConsole(target, agentName, instId) {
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
  swarmSelectedInst = el.value || '';
  renderSwarmView();
}

function swarmFilterChange() {
  const r = document.getElementById('swRunFilter');
  const st = document.getElementById('swStateFilter');
  const q = document.getElementById('swAgentSearch');
  if (r) swarmFilterRunner = r.value;
  if (st) swarmFilterState = st.value;
  if (q) swarmSearch = q.value;
  renderSwarmView();
}

function swarmFilterReset() {
  swarmFilterRunner = 'all';
  swarmFilterState = 'all';
  swarmSearch = '';
  renderSwarmView(false);
}

function swarmToggleCreate() {
  swarmCreateOpen = !swarmCreateOpen;
  renderSwarmView();
  if (swarmCreateOpen) {
    const inp = document.getElementById('swNewName');
    if (inp) inp.focus();
  }
}

function swarmPickTemplate(tplName) {
  const prevRun = document.getElementById('swNewRunner')?.value || '';
  if (prevRun) swarmNewRunner = prevRun;
  swarmNewTemplate = tplName || '';
  const allTpls = ((swarmData && swarmData.instances) || []).flatMap(i => i.templates || []);
  const tpl = allTpls.find(t => t.name === swarmNewTemplate);
  if (tpl && tpl.class) swarmNewClass = tpl.class;
  renderSwarmView();
  if (tpl) {
    const clsEl = document.getElementById('swNewClass');
    const exeEl = document.getElementById('swNewExe');
    if (clsEl && tpl.class) clsEl.value = tpl.class;
    if (exeEl && tpl.defaults) exeEl.checked = Boolean(tpl.defaults.executable);
    const prevImg = document.querySelector('#swNewClsPrev img');
    if (prevImg && tpl.class) prevImg.setAttribute('src', swarmLogoUrl(tpl.class, 'resident', tpl.class));
  }
}

function swarmPickRunner(runner) {
  if (!runner) return;
  swarmNewRunner = runner;
  renderSwarmView();
}

async function swarmCreateSubmit() {
  if (swarmCreating) return;
  const insts = (swarmData && swarmData.instances) || [];
  const upInst = insts.find(i => i.id === swarmSelectedInst && i.state === 'UP') || insts.find(i => i.state === 'UP') || insts[0];
  const inst = upInst ? upInst.id : '';
  const name = (document.getElementById('swNewName')?.value || '').trim();
  const template = (swarmNewTemplate || '').trim();
  const agentCls = document.getElementById('swNewClass')?.value || swarmNewClass || 'coder';
  const runner = document.getElementById('swNewRunner')?.value || swarmDefaultNewRunner(swarmAllAgents());
  const model = (document.getElementById('swNewModel')?.value || '').trim();
  const cloneVal = (document.getElementById('swNewClone')?.value || '').trim();
  const prompt = (document.getElementById('swNewPrompt')?.value || '').trim();
  const resident = !!document.getElementById('swNewResident')?.checked;
  const executable = !!document.getElementById('swNewExe')?.checked;
  if (!inst) { toast('Aucune instance Swarm UP disponible', 'err', 3000); return; }
  if (!name || (!prompt && !template)) { toast('Identifiant et instructions (ou mod\u00e8le) requis', 'err', 3000); return; }
  if (runner === 'hermes' && !/^[a-z0-9][a-z0-9_-]{0,63}$/.test(name)) {
    toast('Hermes exige un identifiant en minuscules [a-z0-9_-] (ex. analyste_ia)', 'err', 3500);
    return;
  }
  if (!/^[A-Za-z0-9][A-Za-z0-9_-]{0,63}$/.test(name)) {
    toast('Identifiant invalide : lettres, chiffres, _ ou - uniquement', 'err', 3500);
    return;
  }
  const payload = {action: 'swarm_create_agent', instance_id: inst, name, runner, resident, executable, class: agentCls};
  if (template) payload.template = template;
  if (prompt) payload.prompt = prompt;
  if (model) payload.model = model;
  if (cloneVal) {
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
      const partialErr = d.executableError || d.residentError || d.templateError || d.classError;
      if (partialErr) toast(String(partialErr), 'err', 4500);
      swarmCreateOpen = false;
      swarmNewTemplate = '';
      swarmNewRunner = '';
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
    if (swarmCfgAgent === name) { swarmCfgAgent = ''; swarmCfgData = null; }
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
  if (!swarmCfgDirty) return true;
  return await askConfirm({
    title: 'Modifications non enregistr\u00e9es',
    msg: `Vous avez des modifications non enregistr\u00e9es dans ${swarmCfgFile}.`,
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
  swarmLoadConfig(instId, name, runner, activeView !== 'swarm');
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
    await swarmLoadConfig(swarmSelectedInst, swarmCfgAgent, runner, activeView !== 'swarm');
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
    await swarmLoadConfig(swarmSelectedInst, swarmCfgAgent, runner, activeView !== 'swarm');
    await swarmRefresh(false);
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
    await swarmLoadConfig(swarmSelectedInst, swarmCfgAgent, runner, activeView !== 'swarm');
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
    await swarmLoadConfig(swarmSelectedInst, swarmCfgAgent, runner, activeView !== 'swarm');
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
    await swarmLoadConfig(swarmSelectedInst, swarmCfgAgent, runner, activeView !== 'swarm');
  }
}

function swarmYamlQuote(raw) {
  const s = String(raw ?? '');
  return /^[A-Za-z0-9_.:/@-]+$/.test(s) ? s : JSON.stringify(s);
}

async function swarmCfgWireMcp() {
  if (!swarmCfgAgent || !swarmSelectedInst) return;
  const checkedEls = [...document.querySelectorAll('.sw-mcp-cb:checked')];
  const activeRunner = swarmActiveCfgRunner();
  const bCmd = (state && state.bridge_command) || 'mcp-control';
  const managedSet = new Set();
  for (const t of swarmMcpCandidates()) {
    if (t.id) managedSet.add(String(t.id).toLowerCase());
    if (t.label) managedSet.add(String(t.label).toLowerCase());
    if (typeof srvName === 'function') {
      const sn = srvName(t);
      if (sn) managedSet.add(String(sn).toLowerCase());
    }
  }

  const mcpObj = {};
  const hermesBlocks = [];

  for (const el of checkedEls) {
    const sid = el.dataset.sid || '';
    const s = (typeof byId === 'function' ? byId(sid) : null)
      || ((swarmData && swarmData.mcp_targets) || []).find(t => t.id === sid || t.label === el.value);
    if (!s) continue;
    const hUrl = (typeof hybridUrl === 'function' && hybridUrl(s)) || (s.hybrid_path ? window.location.origin + s.hybrid_path : '');
    const key = hUrl ? s.id : (typeof srvName === 'function' ? srvName(s) : String(s.id || el.value));
    if (hUrl) {
      mcpObj[key] = {command: bCmd, args: ['bridge', '--url', hUrl]};
      hermesBlocks.push({
        name: key,
        lines: [
          `    command: ${swarmYamlQuote(bCmd)}`,
          `    args:`,
          `    - bridge`,
          `    - --url`,
          `    - ${swarmYamlQuote(hUrl)}`,
        ],
      });
    } else {
      const url = s.url || (typeof srvUrl === 'function' ? srvUrl(s) : '');
      if (!url) continue;
      mcpObj[key] = {type: 'http', url};
      hermesBlocks.push({name: key, lines: [`    url: ${swarmYamlQuote(url)}`]});
    }
  }

  let okAll = false;
  let totalCount = 0;
  if (activeRunner === 'hermes') {
    const rawYaml = String((swarmCfgData && swarmCfgData.files && swarmCfgData.files['settings.json']) || '');
    const newYaml = swarmUpdateHermesMcpYaml(rawYaml, managedSet, hermesBlocks);
    const rY = await postAction({action: 'swarm_update_config', instance_id: swarmSelectedInst, name: swarmCfgAgent, runner: activeRunner, file: 'settings.json', content: newYaml});
    okAll = Boolean(rY && rY.ok);
    totalCount = hermesBlocks.length;
  } else {
    let existingServers = {};
    try {
      const parsedMcp = JSON.parse((swarmCfgData && swarmCfgData.files && swarmCfgData.files['.mcp.json']) || '{}');
      if (parsedMcp && typeof parsedMcp.mcpServers === 'object' && parsedMcp.mcpServers) {
        for (const [k, v] of Object.entries(parsedMcp.mcpServers)) {
          if (!managedSet.has(k.toLowerCase())) existingServers[k] = v;
        }
      }
    } catch (_) {}
    const mergedServers = Object.assign({}, existingServers, mcpObj);
    totalCount = Object.keys(mcpObj).length;
    const mcpContent = JSON.stringify({mcpServers: mergedServers}, null, 2);
    const rM = await postAction({action: 'swarm_update_config', instance_id: swarmSelectedInst, name: swarmCfgAgent, runner: activeRunner, file: '.mcp.json', content: mcpContent});
    okAll = Boolean(rM && rM.ok);

    const rawSettings = (swarmCfgData && swarmCfgData.files && swarmCfgData.files['settings.json']) || '';
    if (okAll && rawSettings && !swarmSettingsHasMaskedSecrets(rawSettings)) {
      try {
        const sDoc = JSON.parse(rawSettings);
        if (sDoc && typeof sDoc === 'object') {
          const prevEnabled = Array.isArray(sDoc.enabledMcpjsonServers)
            ? sDoc.enabledMcpjsonServers.filter(n => !managedSet.has(String(n).toLowerCase()))
            : [];
          const nextEnabled = [...new Set(prevEnabled.concat(Object.keys(mcpObj)))];
          sDoc.enabledMcpjsonServers = nextEnabled;
          await postAction({action: 'swarm_update_config', instance_id: swarmSelectedInst, name: swarmCfgAgent, runner: activeRunner, file: 'settings.json', content: JSON.stringify(sDoc, null, 2)});
        }
      } catch (_) {}
    }
  }

  if (okAll) {
    toast(`mcpServers appliqu\u00e9s (${totalCount} serveur${totalCount > 1 ? 's' : ''})`, 'ok', 2500);
    await swarmLoadConfig(swarmSelectedInst, swarmCfgAgent, activeRunner, activeView !== 'swarm');
    await swarmRefresh(false);
  }
}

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
    toast(`${tasks.length} agent(s) lanc\u00e9(s) en parall\u00e8le (${j.job_id})`, 'ok', 2800);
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
  if (t && t.id === 'swCfgEditor' && !swarmCfgDirty) {
    swarmCfgDirty = true;
    const lbl = document.querySelector('label[for="swCfgEditor"] .sw-toolbar');
    if (lbl && !document.getElementById('swCfgDirtyBadge')) {
      const b = document.createElement('span');
      b.className = 'tag sw-busy';
      b.id = 'swCfgDirtyBadge';
      b.textContent = 'non enregistr\u00e9';
      lbl.prepend(b);
    }
  }
});
