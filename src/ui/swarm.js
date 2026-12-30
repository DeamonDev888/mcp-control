/* ===== Onglet Swarm Control (instances admin + agents MCP résidents) =====
   Dépend des helpers globaux de app.js : postAction, esc, escPre, ic, toast,
   askConfirm, load, state, selectedId, activeView, swarmLogoUrl.
   CSP stricte : aucun attribut style, aucune mutation directe de style, aucun on*, toutes les actions dans ACT. */

let swarmTab = 'hive'; // 'hive' | 'agents' | 'harnesses' | 'console' | 'runs'
let swarmData = null;
let swarmLoading = false;
let swarmLive = true;
let swarmA2aFilter = 'all'; // 'all' | 'a2a' | 'orch' | 'runs' | 'err'
let swarmA2aEvents = []; // [{ts, kind, from, to, via, meta, body, err}]
let swarmSelectedInst = '';
let swarmFilterAllInsts = false;
let swarmNewInst = '';
let swarmMachine = 'all'; // filtre global de l'onglet : 'all' | 'local' | '<ip SSH>'
let swarmFilterRunner = 'all';
let swarmFilterState = 'all';
let swarmSearch = '';
let swarmCreateOpen = false;
let swarmCreating = false;
let swarmInstalling = false;
let swarmNewTemplate = '';
let swarmNewClass = 'coder';
let swarmNewRunner = '';
let swarmNewRunnerManual = false;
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
let swarmInspectedAgent = null; // { instId, name, runner }
let swarmAgentTab = 'general'; // 'general' | 'prompt' | 'skills' | 'mcp' | 'files'
let swarmNavHistory = []; // pile de navigation pour le bouton « Précédent » dans la gestion des agents
let swarmMcpSearch = '';
let swarmMcpCustomOpen = false;
let swarmMcpCustomType = 'http'; // 'http' | 'stdio'
let swarmSkillAddOpen = false;
let swarmPromptDirty = false;
let swarmSkillDirty = false;
let swarmAutoclawLive = null;
let swarmAutoclawDoctor = null;
let swarmAutoclawInspect = null;
let swarmAutoclawSearch = '';
let swarmAutoclawFilter = 'all'; // 'all' | 'running' | 'connected' | 'unlinked'
let swarmAutoclawBusy = {};
let swarmHarnessTab = 'hermes'; // 'hermes' | 'antigravity' | 'claude' | 'autoclaw' | 'opencode'
let swarmHarnessHost = 'local'; // 'local' | '<ip SSH>'
let swarmRemoteHarnesses = {}; // { [host]: { loading, error, hermes, claude, antigravity, autoclaw } }
let swarmHarnessBusy = {};
let swarmHarnessUpdateOut = null; // {harness, text, ok}
let swarmOrchUpdating = new Set(); // ids d'orchestrateurs en cours de mise à jour
let swarmAgyLoginHint = null; // {host, command, message}
let swarmHarnessLogin = {}; // { "<host>:<harness>": { session_id, harness, status, login_url, output, command, error } }
let swarmGuideOpen = null; // null = auto (ouvert si 0 agent), true/false = choix utilisateur
let swarmStreamOut = null; // {instId, runId, agentName, text, timestamp, isComplete, status}
let swarmPollTimer = null;
let swarmParallelDraft = [
  {runner: 'claude', agentName: '', model: '', prompt: ''},
  {runner: 'claude', agentName: '', model: '', prompt: ''},
];

// Runners de `run_agent` (swarm-control 0.4.0+) : les 4 natifs ont un profil d'agent ;
// les 7 génériques intégrés et tout `<workspace>/runners/<nom>.json` n'en ont pas.
// Ces listes ne sont que des suggestions : swarm-control ne publie pas encore les
// runners qu'il connaît, c'est l'instance qui accepte ou refuse le nom saisi.
const SWARM_NATIVE_RUNNERS = ['claude', 'hermes', 'antigravity', 'autoclaw', 'opencode', 'grokbot'];
const SWARM_GENERIC_RUNNERS = ['kilo', 'gemini', 'qwen', 'cline', 'openclaw'];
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
  return `<input ${attrs} list="swRunnerList" value="${esc(value || '')}" placeholder="runner" autocomplete="off" spellcheck="false" title="Natif (claude, hermes, antigravity, autoclaw, opencode), g&eacute;n&eacute;rique int&eacute;gr&eacute; ou runners/&lt;nom&gt;.json du workspace">`;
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
  autoclaw: 'Zcode (Z.AI)',
  opencode: 'OpenCode CLI',
  grokbot: 'Grokbot (xAI)',
  gemini: 'Gemini CLI',
  codex: 'OpenAI Codex',
};

/* Liste lisible des moteurs natifs (source unique : SWARM_NATIVE_RUNNERS). */
function swarmNativeRunnerList() {
  const short = {claude: 'Claude Code', antigravity: 'Antigravity', autoclaw: 'Zcode', opencode: 'OpenCode', grokbot: 'Grokbot', hermes: 'Hermes'};
  return SWARM_NATIVE_RUNNERS.map(r => short[r] || (SWARM_RUNNER_META[r] || r).replace(/\s*\(.*\)$/, '')).join(', ');
}

const SWARM_RUNNER_ICONS = {
  claude: {
    vb: '0 0 24 24',
    body: `<path fill="#D97757" d="m4.714 15.956l4.718-2.648l.079-.23l-.08-.128h-.23l-.79-.048l-2.695-.073l-2.337-.097l-2.265-.122l-.57-.121l-.535-.704l.055-.353l.48-.321l.685.06l1.518.104l2.277.157l1.651.098l2.447.255h.389l.054-.158l-.133-.097l-.103-.098l-2.356-1.596l-2.55-1.688l-1.336-.972l-.722-.491L2 6.223l-.158-1.008l.656-.722l.88.06l.224.061l.893.686l1.906 1.476l2.49 1.833l.364.304l.146-.104l.018-.072l-.164-.274l-1.354-2.446l-1.445-2.49l-.644-1.032l-.17-.619a3 3 0 0 1-.103-.729L6.287.133L6.7 0l.995.134l.42.364l.619 1.415L9.735 4.14l1.555 3.03l.455.898l.243.832l.09.255h.159V9.01l.127-1.706l.237-2.095l.23-2.695l.08-.76l.376-.91l.747-.492l.583.28l.48.685l-.067.444l-.286 1.851l-.558 2.903l-.365 1.942h.213l.243-.242l.983-1.306l1.652-2.064l.728-.82l.85-.904l.547-.431h1.032l.759 1.129l-.34 1.166l-1.063 1.347l-.88 1.142l-1.263 1.7l-.79 1.36l.074.11l.188-.02l2.853-.606l1.542-.28l1.84-.315l.832.388l.09.395l-.327.807l-1.967.486l-2.307.462l-3.436.813l-.043.03l.049.061l1.548.146l.662.036h1.62l3.018.225l.79.522l.473.638l-.08.485l-1.213.62l-1.64-.389l-3.825-.91l-1.31-.329h-.183v.11l1.093 1.068l2.003 1.81l2.508 2.33l.127.578l-.321.455l-.34-.049l-2.204-1.657l-.85-.747l-1.925-1.62h-.127v.17l.443.649l2.343 3.521l.122 1.08l-.17.353l-.607.213l-.668-.122l-1.372-1.924l-1.415-2.168l-1.141-1.943l-.14.08l-.674 7.254l-.316.37l-.728.28l-.607-.461l-.322-.747l.322-1.476l.388-1.924l.316-1.53l.285-1.9l.17-.632l-.012-.042l-.14.018l-1.432 1.967l-2.18 2.945l-1.724 1.845l-.413.164l-.716-.37l.066-.662l.401-.589l2.386-3.036l1.439-1.882l.929-1.086l-.006-.158h-.055L4.138 18.56l-1.13.146l-.485-.456l.06-.746l.231-.243l1.907-1.312Z"/>`,
  },
  antigravity: {
    vb: '0 0 24 24',
    body: `<path fill="#4285F4" d="M12.006 3.02q1.736-.02 2.682 1.303q.945 1.323 1.648 2.985q.612 1.46 1.212 3.288q.6 1.829 1.256 3.683q.65 1.779 1.387 3.342q.736 1.564 1.703 2.643q.123.148.118.323t-.13.284q-.142.129-.31.135t-.31-.117q-1.745-1.627-2.933-3.434q-1.189-1.807-2.296-3.02q-.85-.95-1.823-1.51q-.972-.56-2.204-.54q-1.233-.02-2.205.54t-1.822 1.51q-1.108 1.213-2.296 3.02T2.75 20.889q-.14.123-.31.117t-.311-.135q-.123-.11-.129-.284t.117-.323q.967-1.06 1.704-2.633t1.387-3.352q.655-1.854 1.255-3.683t1.212-3.288q.704-1.662 1.649-2.985t2.682-1.304"/>`,
  },
  autoclaw: {
    vb: '0 0 24 24',
    body: `<rect x="2" y="2" width="20" height="20" rx="5" fill="#0D2626"/><path fill="none" stroke="#2DD4BF" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" d="M7 7h10l-10 10h10"/><circle cx="17" cy="7" r="1.5" fill="#5EEAD4"/>`,
  },
  opencode: {
    vb: '0 0 512 512',
    body: `<rect width="512" height="512" rx="96" fill="#131010"/><path d="M320 224V352H192V224H320Z" fill="#5A5858"/><path fill-rule="evenodd" clip-rule="evenodd" d="M384 416H128V96H384V416ZM320 160H192V352H320V160Z" fill="#FFFFFF"/>`,
  },
  grokbot: {
    vb: '0 0 24 24',
    body: `<rect width="24" height="24" rx="5" fill="#0B0B0D"/><path fill="#FFFFFF" transform="translate(2.4 2.4) scale(0.8)" d="M9.27 15.29l7.98-5.89c.39-.29.95-.12 1.07.35.98 3.92.25 8.28-2.73 11.27-2.99 2.99-7.17 3.7-11.22 2.71L8.63 21.75c3.06 2.09 6.84 1.24 8.78-1.58 1.54-2.26 1.79-5.05.78-7.43l-8.92 2.55zm-4.96 2.86L2.04 20.4c-.49.49-.35 1.32.28 1.59 1.66.71 3.47 1.06 5.29 1.01l-3.3-4.85zm16.95-15.4c.49-.49.35-1.32-.28-1.59-3.98-1.7-8.77-.92-12.01 2.32-3.24 3.24-4.02 8.03-2.32 12.01.21.49.84.64 1.23.28l13.38-13.02zm-12.5 9.1c-1.18-2.46-.71-5.48 1.3-7.49 1.88-1.88 4.65-2.42 7.05-1.45L8.76 11.85z"/>`,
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
  const cls = 'sw-runner-ico' + (extraCls ? ' ' + extraCls : '');
  if (slug === 'hermes') {
    return `<img class="${esc(cls)} is-hermes" src="/runner-logo/hermes.png" alt="" aria-hidden="true">`;
  }
  if (slug === 'autoclaw') {
    return `<img class="${esc(cls)} is-autoclaw" src="/runner-logo/autoclaw.png" alt="" aria-hidden="true">`;
  }
  const spec = SWARM_RUNNER_ICONS[slug] || SWARM_RUNNER_ICONS.default;
  return `<svg class="${esc(cls)}" viewBox="${esc(spec.vb)}" aria-hidden="true">${spec.body}</svg>`;
}

function swarmRunnerLogoOnly(runner) {
  const raw = String(runner || '').trim();
  if (!raw) return '';
  const slug = raw.toLowerCase().replace(/[^a-z0-9_-]/g, '');
  const tip = SWARM_RUNNER_META[slug] || ('Harnais : ' + raw);
  return `<span class="srow-runner-ico" title="${esc(tip)}">${swarmRunnerIcon(slug)}</span>`;
}

function swarmRunnerBadge(runner) {
  const raw = String(runner || '').trim();
  const slug = raw.toLowerCase().replace(/[^a-z0-9_-]/g, '');
  const tip = SWARM_RUNNER_META[slug] || (raw ? 'Harnais : ' + raw : 'Harnais inconnu');
  const disp = slug === 'autoclaw' ? 'zcode' : (raw || '?');
  return `<span class="tag sw-runner${slug ? ' sw-runner-' + esc(slug) : ''}" title="${esc(tip)}">${swarmRunnerIcon(slug)}<span>${esc(disp)}</span></span>`;
}

function swarmStopPoll() {
  if (swarmPollTimer) { clearInterval(swarmPollTimer); swarmPollTimer = null; }
  clearTimeout(swarmJobTimer);
  swarmJobKey = '';
}

/* Juste après un envoi, la réponse peut arriver en une fraction de seconde : relevés
   rapprochés (0,3 s, puis de plus en plus espacés), avant de laisser le minuteur de 5 s. */
let swarmJobTimer = null, swarmJobKey = '', swarmJobPas = 0;
function swarmReleverBientot() {
  clearTimeout(swarmJobTimer);
  const key = ((swarmData && swarmData.jobs) || []).filter(j => j.status === 'running').map(j => j.id).join();
  swarmJobPas = key === swarmJobKey ? swarmJobPas * 1.6 : 300;
  swarmJobKey = key;
  if (!key || !swarmPollTimer || swarmJobPas >= 5000) return;
  swarmJobTimer = setTimeout(() => { if (!document.hidden) swarmPollJobs(); }, swarmJobPas);
}

function swarmTypingInView() {
  const el = document.activeElement;
  if (!el) return false;
  if (el.classList && (el.classList.contains('sw-par-runner') || el.classList.contains('sw-par-prompt') || el.classList.contains('sw-par-agent') || el.classList.contains('sw-par-model'))) {
    return true;
  }
  if (!el.id) return false;
  if (el.id.startsWith('swMem') || el.id.startsWith('swQuick') || el.id.startsWith('swBr')
    || el.id.startsWith('swTok') || el.id.startsWith('swComp') || el.id.startsWith('swHermes')
    || el.id.startsWith('swMcp') || el.id.startsWith('swSkill') || el.id.startsWith('swPrompt')
    || el.id.startsWith('swAc') || el.id.startsWith('swNew')) {
    return true;
  }
  return [
    'swA2aPrompt', 'swA2aFrom', 'swA2aVia', 'swAskPrompt', 'swAskFrom', 'swAskModel', 'swAskPath', 'swAskRunner',
    'swCfgEditor', 'swAgentSearch',
    'swBgPrompt', 'swBgAgent', 'swBgRunner', 'swBgModel', 'swBgPath',
  ].includes(el.id);
}

function swarmEnsurePoll() {
  if (swarmPollTimer) return;
  let idleTicks = 0;
  swarmPollTimer = setInterval(() => {
    // Fenêtre masquée : aucun appel (chaque tour interroge toutes les instances).
    if (document.hidden) return;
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
    const studioOpenNow = swarmCreateOpen || Boolean(document.getElementById('swCreateStudio'));
    if (activeView === 'swarm' && swarmLive && !swarmLoading && !swarmTypingInView()
      && !studioOpenNow && !swarmCfgDirty && !swarmPromptDirty && !swarmSkillDirty) {
      // Vue d'ensemble : toutes les 5 s si un job tourne, sinon toutes les 20 s.
      if (hasRunning || ++idleTicks >= 4) {
        idleTicks = 0;
        swarmRefresh(false);
      }
    }
  }, 5000);
}
document.addEventListener('visibilitychange', () => {
  if (!document.hidden && swarmPollTimer && activeView === 'swarm' && swarmLive
    && !swarmTypingInView() && !swarmCreateOpen
    && !swarmCfgDirty && !swarmPromptDirty && !swarmSkillDirty) {
    swarmRefresh(false);
  }
});

function openSwarmView(subTab, focusTarget, instId) {
  if (subTab || instId) replierExplorateurEtroit();
  closeDiscoverMenu();
  ctxClose(false);
  selectedId = null;
  detailCache = null;
  activeView = 'swarm';
  if (explorerTab !== 'swarm') selectedServers.clear();
  explorerTab = 'swarm';
  if (instId) {
    swarmSelectedInst = instId;
    swarmInspectedAgent = null;
    const srv = (typeof byId === 'function') ? byId(instId) : null;
    if (srv && typeof hostOf === 'function') {
      const m = hostOf(srv);
      const hosts = swarmHarnessHosts((swarmData && swarmData.instances) || []);
      swarmMachine = hosts.length > 1 ? m : 'all';
      swarmFilterAllInsts = swarmMachine === 'all';
    }
  } else if (!swarmSelectedInst && state && Array.isArray(state.servers)) {
    const firstInst = state.servers.find(s => s.swarm_kind === 'instance' || s.id === 'store-swarm-control');
    if (firstInst) swarmSelectedInst = firstInst.id;
  }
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
  const extraCompiled = (typeof swarmCompiledSidebarMap === 'function')
    ? Object.values(swarmCompiledSidebarMap()).reduce((n, arr) => n + arr.length, 0)
    : 0;
  const tot = (st.instances || 0) + (st.residents || 0) + extraCompiled;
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

/* Le moteur répond sans attendre les CLI des moteurs d'IA (`probing`) : on rappelle un peu
   plus tard pour afficher leur version, sans gêner une saisie. */
let swarmSondeTimer = null, swarmSondeRappels = 0;
function swarmRappelerSiSonde(j) {
  clearTimeout(swarmSondeTimer);
  const enCours = ['claude', 'hermes', 'antigravity', 'autoclaw', 'opencode', 'grokbot'].some(k => j[k] && j[k].probing);
  if (!enCours) { swarmSondeRappels = 0; return; }
  if (++swarmSondeRappels > 8) return;
  swarmSondeTimer = setTimeout(() => {
    if (document.hidden || activeView !== 'swarm' || swarmTypingInView() || swarmCreateOpen
      || swarmCfgDirty || swarmPromptDirty || swarmSkillDirty) return;
    swarmRefresh(false);
  }, 1500);
}
async function swarmRefresh(showToast) {
  if (swarmLoading) return;
  swarmLoading = true;
  if (activeView === 'swarm' && !swarmData) renderSwarmView();
  try {
    const j = await postAction({action: 'swarm_overview'}, {quiet: !showToast});
    if (j && j.ok) {
      swarmData = j;
      swarmRappelerSiSonde(j);
      if (j.auto_followed > 0 && typeof poll === 'function') {
        poll();
      }
      if (state && Array.isArray(state.servers) && Array.isArray(j.residents)) {
        let clsChanged = false;
        const allAgs = swarmAllAgents();
        for (const r of j.residents) {
          const srv = state.servers.find(s => s.id === r.id);
          const nextCls = r.swarm_class || (r.status && r.status.class) || null;
          if (srv && (srv.swarm_class || null) !== nextCls) {
            srv.swarm_class = nextCls;
            clsChanged = true;
          }
          const agLow = String(r.agent || (srv && srv.swarm_agent) || (r.label || '').replace(/^swarm-/i, '')).trim().toLowerCase();
          const matchedAg = agLow ? allAgs.find(a => (a.name || '').toLowerCase() === agLow) : null;
          const nextRunner = (r.status && r.status.runner) || (matchedAg && matchedAg.runner) || null;
          if (srv && nextRunner && (srv.swarm_runner || null) !== nextRunner) {
            srv.swarm_runner = nextRunner;
            clsChanged = true;
          }
        }
        if (clsChanged) {
          _sigServers = '';
        }
      }
      updateSwarmBadge();
      if (typeof renderServers === 'function') renderServers();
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
      if (swarmInspectedAgent) {
        const allAgCheck = swarmAllAgents();
        if (allAgCheck.length && !allAgCheck.some(a => (a.name || '').toLowerCase() === (swarmInspectedAgent.name || '').toLowerCase())) {
          swarmInspectedAgent = null;
        }
      }
      if (showToast) toast('Essaim Swarm actualis\u00e9', 'ok', 1800);
    }
  } finally {
    swarmLoading = false;
    swarmRerenderActive(!showToast);
  }
}

