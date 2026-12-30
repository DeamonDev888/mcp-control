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

function swarmCaptureNavState() {
  if (activeView === 'swarm') {
    if (swarmTab === 'agents' && swarmInspectedAgent) {
      return {
        kind: 'agent',
        instId: swarmInspectedAgent.instId || '',
        name: swarmInspectedAgent.name || '',
        runner: swarmInspectedAgent.runner || '',
        agentTab: swarmAgentTab || 'general',
      };
    }
    return { kind: 'swarm-tab', tab: swarmTab || 'hive' };
  }
  if (typeof selectedId !== 'undefined' && selectedId && typeof byId === 'function') {
    const s = byId(selectedId);
    if (s && s.swarm_kind === 'resident') {
      return {
        kind: 'resident',
        id: s.id,
        label: s.swarm_agent || s.label || s.id,
        detailTab: typeof detailTab !== 'undefined' ? detailTab : 'swarm-cfg',
        agentTab: swarmAgentTab || 'general',
      };
    }
  }
  return null;
}

function swarmNavStateKey(st) {
  if (!st) return '';
  if (st.kind === 'agent') return `agent:${st.instId}:${st.name}:${st.agentTab}`;
  if (st.kind === 'resident') return `res:${st.id}:${st.detailTab}:${st.agentTab}`;
  return `tab:${st.tab}`;
}

function swarmPushNav(snap) {
  const cur = snap || swarmCaptureNavState();
  if (!cur) return;
  const key = swarmNavStateKey(cur);
  const last = swarmNavHistory.length ? swarmNavHistory[swarmNavHistory.length - 1] : null;
  if (last && swarmNavStateKey(last) === key) return;
  swarmNavHistory.push(cur);
  if (swarmNavHistory.length > 30) swarmNavHistory.shift();
}

function swarmBackHintLabel() {
  const curKey = swarmNavStateKey(swarmCaptureNavState());
  let target = null;
  for (let i = swarmNavHistory.length - 1; i >= 0; i--) {
    if (swarmNavStateKey(swarmNavHistory[i]) !== curKey) {
      target = swarmNavHistory[i];
      break;
    }
  }
  if (!target) {
    return (activeView === 'swarm' && swarmInspectedAgent)
      ? 'Revenir \u00e0 la liste des agents'
      : 'Revenir \u00e0 la gestion des agents';
  }
  const tabNames = { hive: "Vue d'ensemble", agents: 'Agents', harnesses: 'Moteurs IA', console: 'Console', runs: 'T\u00e2ches' };
  const agTabNames = { general: 'Moteur & Budget', prompt: 'Prompt', skills: 'Skills', mcp: 'Serveurs MCP', files: 'Fichiers bruts' };
  if (target.kind === 'swarm-tab') {
    return 'Revenir \u00e0 ' + (tabNames[target.tab] || target.tab);
  }
  if (target.kind === 'agent') {
    const sub = agTabNames[target.agentTab] || '';
    return 'Revenir \u00e0 ' + (target.name || 'agent') + (sub ? ' (' + sub + ')' : '');
  }
  if (target.kind === 'resident') {
    const sub = agTabNames[target.agentTab] || '';
    return 'Revenir \u00e0 ' + (target.label || target.id) + (sub ? ' (' + sub + ')' : '');
  }
  return 'Revenir \u00e0 l\u2019\u00e9tape pr\u00e9c\u00e9dente';
}

function swarmSetTab(tab, opts) {
  const next = (!tab || tab === 'overview') ? 'hive' : tab;
  if (!(opts && opts.fromHistory) && (next !== swarmTab || swarmInspectedAgent)) {
    swarmPushNav();
  }
  swarmTab = next;
  renderSwarmView();
  if (swarmTab === 'console' && swarmConsoleTarget.startsWith('res:')) {
    swarmEnsureResidentHistory(swarmConsoleTarget.slice(4));
  }
}

function swarmQuickCreate(instId) {
  swarmPushNav();
  swarmInspectedAgent = null;
  if (instId) swarmNewInst = instId;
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

function swarmInstHostScope(instId) {
  if (!instId || !swarmData || !Array.isArray(swarmData.instances)) return '';
  const inst = swarmData.instances.find(i => i.id === instId);
  if (!inst) return '';
  if (inst.host) return String(inst.host).toLowerCase();
  if (inst.url) {
    try { return new URL(inst.url).hostname.toLowerCase(); } catch (_) {}
  }
  return '';
}

function swarmFindResidentFor(agentName, instId) {
  if (!swarmData || !agentName) return null;
  const low = String(agentName).toLowerCase();
  const matches = (swarmData.residents || []).filter(r =>
    (r.agent && r.agent.toLowerCase() === low) ||
    (r.label && r.label.toLowerCase() === 'swarm-' + low)
  );
  if (!matches.length) return null;
  if (instId && matches.length > 1) {
    const scope = swarmInstHostScope(instId);
    if (scope) {
      const scoped = matches.find(r => {
        if (!r.url) return false;
        try {
          const h = new URL(r.url).hostname.toLowerCase();
          return h === scope || ((scope === '127.0.0.1' || scope === 'localhost') && (h === '127.0.0.1' || h === 'localhost'));
        } catch (_) { return false; }
      });
      if (scoped) return scoped;
    }
  }
  return matches[0];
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

function swarmRestoreInputs(root, snap, within) {
  if (!root || !snap) return;
  const skipIds = new Set([
    'swNewRunner', 'swNewInst', 'swNewClass', 'swCfgEditor', 'swConsoleTarget', 'swCfgAgentSel',
    'swInstSel', 'swRunFilter', 'swStateFilter',
  ]);
  for (const id of Object.keys(snap)) {
    if (skipIds.has(id)) continue;
    const el = document.getElementById(id);
    if (!el) continue;
    // Rendu partiel : un champ qui n'a pas été recréé garde sa valeur, son focus et son curseur.
    if (within && !within(el)) continue;
    const s = snap[id];
    if (el.type === 'checkbox' && typeof s.checked === 'boolean') {
      el.checked = s.checked;
    } else if (el.tagName === 'SELECT' && typeof s.value === 'string') {
      if ([...el.options].some(o => o.value === s.value)) el.value = s.value;
    } else if (typeof s.value === 'string') {
      el.value = s.value;
    }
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
  if (upHealthy.length > 0 && agents.length === 0 && swarmTab !== 'agents') {
    parts.push(`<div class="sw-banner is-ok">
      <div class="sw-banner-l">${swarmIconSvg('ic-hornet', 'coordinator', 'resident', 'coordinator')} <div><b>${esc(upHealthy[0].label)}</b> est actif et pr&ecirc;t, mais aucun agent persistant n'est encore configur&eacute;.</div></div>
      <div class="sw-banner-acts">
        <button type="button" class="primary" data-act="swarm-quick-create">+ Cr&eacute;er mon premier agent</button>
      </div>
    </div>`);
  }
  return parts.join('');
}

function swarmIsInstalled(insts) {
  return Boolean(
    (Array.isArray(insts) && insts.length > 0) ||
    (state && Array.isArray(state.servers) && state.servers.some(s => s.id === 'store-swarm-control' || s.swarm_kind === 'instance'))
  );
}

function renderSwarmInstallPrompt() {
  const ver = (typeof storeVersions !== 'undefined' && storeVersions && storeVersions['swarm-control']) || '';
  return `<div class="sw-install-card" role="region" aria-label="Installer Swarm Control">
    <div class="sw-install-l">
      <div class="sw-install-ico">${swarmIconSvg('ic-hornet')}</div>
      <div class="sw-install-body">
        <div class="sw-install-title">
          <b>Swarm Control n'est pas install&eacute;</b>
          <span class="tag swarm">Natif &middot; LiteMCP</span>
          ${ver ? `<span class="d-meta-pill">v${esc(ver)}</span>` : ''}
        </div>
        <p class="sw-install-desc">Installez l'orchestrateur multi-agents natif pour cr&eacute;er et piloter vos agents persistants (${esc(swarmNativeRunnerList())}, runners g&eacute;n&eacute;riques) avec m&eacute;moire et protocole A2A. Le binaire officiel est t&eacute;l&eacute;charg&eacute; depuis GitHub Releases et v&eacute;rifi&eacute; par SHA-256.</p>
      </div>
    </div>
    <div class="sw-install-acts">
      <button type="button" class="primary" data-act="swarm-install"${swarmInstalling ? ' disabled' : ''}>${swarmInstalling ? '<span class="spin">' + ic('refresh') + '</span> Installation en cours&hellip;' : ic('download') + ' Installer Swarm Control'}</button>
      <button type="button" data-act="open-store-update" data-store-id="swarm-control">${ic('store')} Voir dans la Boutique</button>
      <button type="button" data-act="scan">${ic('search')} Scanner les ports</button>
    </div>
  </div>`;
}

async function swarmInstallOrchestrator(btn) {
  if (swarmInstalling) return;
  const sshHosts = (state && state.settings && Array.isArray(state.settings.ssh_hosts)) ? state.settings.ssh_hosts : [];
  let targetHost = 'local';
  if (sshHosts.length > 0 && typeof askConfirm === 'function' && typeof storeMachineOptions === 'function') {
    const res = await askConfirm({
      title: 'Installer \u00ab Swarm Control \u00bb',
      msg: 'Choisissez la machine sur laquelle installer Swarm Control :',
      inputs: [{id: 'host', label: 'Machine cible', type: 'select', value: 'local', options: storeMachineOptions()}],
      okLabel: 'Installer',
    });
    if (!res || typeof res !== 'object') return;
    if (res.host) targetHost = res.host;
  }
  swarmInstalling = true;
  const origHtml = btn ? btn.innerHTML : '';
  if (btn && !btn.closest('.sw-wrap')) {
    btn.disabled = true;
    btn.innerHTML = '<span class="spin">' + ic('refresh') + '</span> Installation\u2026';
  }
  renderSwarmView(false);
  try {
    const body = {action: 'install_store', id: 'swarm-control'};
    if (targetHost !== 'local') body.host = targetHost;
    const j = await postAction(body, {quiet: true});
    if (j && j.ok) {
      if (j.version && typeof storeVersions !== 'undefined') {
        if (!storeVersions) storeVersions = {};
        storeVersions['swarm-control'] = j.version;
      }
      const where = targetHost !== 'local' ? (' sur ' + targetHost) : '';
      toast('Swarm Control' + (j.version ? ' ' + fmtStoreVer(j.version) : '') + ' install\u00e9' + where + ' \u2014 d\u00e9marrage en cours\u2026', 'ok');
      _sigServers = '';
      _sigSwarm = '';
      await load();
      await swarmRefresh(false);
    } else {
      const err = (j && j.error) || 'installation impossible';
      toast(err, 'err', /antivirus/i.test(err) ? 12000 : 4500);
    }
  } finally {
    swarmInstalling = false;
    if (btn && document.body.contains(btn) && !btn.closest('.sw-wrap')) {
      btn.disabled = false;
      btn.innerHTML = origHtml;
    }
    renderSwarmView(false);
  }
}

function swarmInvalidateRender() {
  _sigSwarm = '';
}

function swarmEffectiveState(item) {
  if (!item) return 'DOWN';
  if (typeof byId === 'function' && item.id) {
    const live = byId(item.id);
    if (live && live.state) return live.state;
  }
  return item.state || 'DOWN';
}
function swarmExtraCompiledList() {
  if (typeof swarmCompiledSidebarMap !== 'function') return [];
  const byHost = swarmCompiledSidebarMap();
  const out = [];
  for (const h of Object.keys(byHost)) {
    // Filtre « Machine » global : n'inclure que la machine choisie.
    if (swarmMachine !== 'all' && h !== swarmMachine) continue;
    for (const a of byHost[h]) out.push(a);
  }
  return out;
}
function swarmResidentEndpoint(r) {
  const live = (typeof byId === 'function' && r && r.id) ? byId(r.id) : null;
  if (live && live.transport === 'http' && live.transport_info) {
    const h = live.transport_info.host;
    const p = live.transport_info.port;
    if (h && typeof isLoopbackHost === 'function' && !isLoopbackHost(h)) return `${h}:${p}`;
    if (p != null) return `:${p}`;
  }
  if (r && r.url) {
    try {
      const u = new URL(r.url);
      const p = u.port || (u.protocol === 'https:' ? '443' : '80');
      if (u.hostname && typeof isLoopbackHost === 'function' && !isLoopbackHost(u.hostname)) {
        return `${u.hostname}:${p}`;
      }
      return `:${p}`;
    } catch (_) {
      return String(r.url).replace(/^https?:\/\//i, '');
    }
  }
  return '';
}
function swarmViewSignature(insts, ress, anns, agents, jobs) {
  const feedKey = swarmConsoleTarget || '_default';
  const feedsLen = Object.keys(swarmFeedsByTarget).sort().map(k => k + ':' + swarmFeedsByTarget[k].length).join(',');
  return JSON.stringify({
    swarmTab,
    swarmNavLen: swarmNavHistory.length,
    swarmLive,
    swarmLoading: !swarmData && swarmLoading,
    swarmA2aFilter,
    swarmSelectedInst,
    swarmFilterAllInsts,
    swarmNewInst,
    swarmFilterRunner,
    swarmFilterState,
    swarmSearch,
    swarmCreateOpen,
    swarmCreating,
    swarmInstalling,
    swarmNewTemplate,
    swarmNewClass,
    swarmNewRunner,
    swarmHarnessTab,
    swarmHarnessHost,
    swarmMachine,
    remoteHarnessSig: Object.entries(swarmRemoteHarnesses).map(([h, v]) => [
      h,
      Boolean(v && v.loading),
      (v && v.error) || '',
      (v && v.hermes && v.hermes.version) || '',
      (v && v.claude && v.claude.version) || '',
    ]),
    swarmHarnessBusy,
    swarmHarnessUpdateOut,
    scLatest: swarmOrchLatestVersion(),
    scUpdating: [...swarmOrchUpdating].sort().join(','),
    instVers: insts.map(i => [i.id, i.version || '', i.state || '']),
    swarmGuideOpen,
    swarmAutoclawSearch,
    swarmAutoclawFilter,
    swarmAutoclawBusy,
    acDoc: Boolean(swarmAutoclawDoctor),
    acInsp: swarmAutoclawInspect ? swarmAutoclawInspect.name : '',
    acLive: swarmAutoclawLive ? (swarmAutoclawLive.profiles || []).length : 0,
    harnesses: ['antigravity', 'autoclaw', 'hermes', 'claude', 'opencode', 'grokbot'].map(k => {
      const m = swarmHarnessMetaFor(k);
      return [
        k,
        m.installed !== false,
        m.version || '',
        m.update_available || false,
        m.models_live || false,
        m.probing || false,
        Array.isArray(m.models) ? m.models.length : 0,
        Array.isArray(m.profiles) ? m.profiles.length : 0,
        Array.isArray(m.auth_providers) ? m.auth_providers.length : 0,
        m.auth_mode || '',
        m.channel || '',
        m.active_profile || '',
      ];
    }),
    swarmConsoleTarget,
    feedKey,
    feedsLen,
    a2aLen: swarmA2aEvents.length,
    swarmCfgAgent,
    swarmCfgRunner,
    swarmCfgFile,
    swarmCfgDirty,
    swarmInspectedAgent,
    swarmAgentTab,
    swarmMcpSearch,
    swarmMcpCustomOpen,
    swarmMcpCustomType,
    swarmSkillAddOpen,
    swarmPromptDirty,
    swarmSkillDirty,
    cfgName: swarmCfgData && swarmCfgData.name,
    cfgRo: swarmCfgData && swarmCfgData.read_only,
    cfgFilesKeys: swarmCfgData && swarmCfgData.files ? Object.keys(swarmCfgData.files).sort().join(',') : '',
    cfgFilesLen: swarmCfgData && swarmCfgData.files ? JSON.stringify(swarmCfgData.files).length : 0,
    swarmResidentLive,
    swarmResLogsOpen,
    swarmResMemOpen,
    swarmResBridgeOpen,
    swarmStreamOut,
    anns: anns.map(a => `${a.name}:${a.port}`),
    insts: insts.map(i => ({
      id: i.id,
      st: swarmEffectiveState(i),
      ver: i.version,
      err: i.error,
      tpl: (i.templates || []).length,
      ag: (i.agents || []).map(a => [a.name, a.runner, a.running, a.resident, a.class, a.model, a.hasSession]),
      runs: (i.runs || []).map(r => [r.runId || r.id, r.status || r.state]),
    })),
    ress: ress.map(r => ({id: r.id, st: swarmEffectiveState(r), cls: r.swarm_class, err: r.error, s: r.status})),
    extraCompiled: swarmExtraCompiledList().map(a => [a._hostKey || '', a.name || '', (a.resident && a.resident.url) || '']),
    jobs: jobs.slice(0, 15).map(j => ({id: j.id, st: j.status, ms: j.elapsed_ms})),
  });
}

/* Rendu par zones : seules les zones dont le HTML a changé sont remplacées.
   Un MutationObserver invalide une zone modifiée hors rendu (bouton passé en
   « chargement… », badge ajouté) pour qu'elle soit reconstruite au rendu suivant. */
let _swPartsCache = {};
let _swPartsObserver = null;
function swarmPartsObserve(wrap) {
  if (typeof MutationObserver !== 'function') return;
  if (!_swPartsObserver) {
    _swPartsObserver = new MutationObserver(records => {
      for (const rec of records) {
        const node = rec.target.nodeType === 1 ? rec.target : rec.target.parentElement;
        const part = node && node.closest ? node.closest('[data-sw-part]') : null;
        if (part) delete _swPartsCache[part.dataset.swPart];
      }
    });
  }
  _swPartsObserver.disconnect();
  _swPartsObserver.observe(wrap, {subtree: true, childList: true, attributes: true, characterData: true});
}
function swarmApplyParts(contentEl, parts) {
  const names = parts.map(p => p[0]).join(',');
  const wrap = contentEl.querySelector(':scope > .sw-wrap');
  if (_swPartsObserver) _swPartsObserver.takeRecords().forEach(rec => {
    const node = rec.target.nodeType === 1 ? rec.target : rec.target.parentElement;
    const part = node && node.closest ? node.closest('[data-sw-part]') : null;
    if (part) delete _swPartsCache[part.dataset.swPart];
  });
  if (!wrap || wrap.dataset.parts !== names) {
    if (_swPartsObserver) _swPartsObserver.disconnect();
    contentEl.innerHTML = `<div class="sw-wrap" data-parts="${esc(names)}">${parts.map(([n, h]) => `<div class="sw-part" data-sw-part="${esc(n)}">${h || ''}</div>`).join('')}</div>`;
    _swPartsCache = {};
    parts.forEach(([n, h]) => { _swPartsCache[n] = h || ''; });
    swarmPartsObserve(contentEl.querySelector(':scope > .sw-wrap'));
    return null;
  }
  if (_swPartsObserver) _swPartsObserver.disconnect();
  const changed = new Set();
  for (const [n, h] of parts) {
    const html = h || '';
    if (_swPartsCache[n] === html) continue;
    const el = wrap.querySelector(`:scope > [data-sw-part="${n}"]`);
    if (!el) continue;
    el.innerHTML = html;
    _swPartsCache[n] = html;
    changed.add(n);
  }
  swarmPartsObserve(wrap);
  return changed;
}

/* Machine d'une instance / d'un résident : 'local' ou l'IP SSH. */
function swarmInstMachine(inst) {
  const h = String((inst && inst.host) || '').trim();
  return (h && !isLoopbackHost(h)) ? h : 'local';
}
function swarmResMachine(r) {
  const live = (typeof byId === 'function' && r && r.id) ? byId(r.id) : null;
  if (live && typeof hostOf === 'function') return hostOf(live);
  return swarmInstMachine(r);
}

/* Barre « Machine » commune à tous les onglets (affichée dès qu'une machine SSH existe). */
function renderSwarmMachineBar(allInsts) {
  const hosts = swarmHarnessHosts(allInsts);
  if (hosts.length < 2) return '';
  const counts = {};
  allInsts.forEach(i => { const m = swarmInstMachine(i); counts[m] = (counts[m] || 0) + 1; });
  const btn = (id, icon, badge, label, tip) => {
    const sel = swarmMachine === id;
    return `<button type="button" class="sw-scope-btn ${sel ? 'is-sel' : ''}" role="radio" aria-checked="${sel ? 'true' : 'false'}" data-act="swarm-machine" data-machine="${esc(id)}" title="${esc(tip)}">${icon}${badge}<span>${esc(label)}</span>${counts[id] ? `<span class="sw-tab-badge" title="orchestrateur(s)">${esc(String(counts[id]))}</span>` : ''}</button>`;
  };
  return `<div class="sw-scope-bar sw-machine-bar" role="radiogroup" aria-label="Machine affich&eacute;e dans Swarm Control">
    <span class="sw-scope-lbl">Machine :</span>
    <div class="sw-toolbar">
      ${btn('all', ic('activity'), '', 'Toutes', 'Afficher les orchestrateurs et agents de toutes les machines')}
      ${hosts.map(h => btn(h.id, h.isRemote ? ic('globe') : ic('monitor'), h.isRemote ? '<span class="tag sw-a2a">SSH</span>' : '<span class="tag sw-idle">LOCAL</span>', h.label, h.isRemote ? 'Uniquement la machine SSH ' + h.sub + ' (orchestrateurs, agents, moteurs IA)' : 'Uniquement cette machine (orchestrateurs, agents, moteurs IA)')).join('')}
    </div>
  </div>`;
}

function swarmSetMachine(id) {
  const next = (id && String(id).trim()) || 'all';
  swarmMachine = next;
  const insts = (swarmData && swarmData.instances) || [];
  if (next === 'all') {
    swarmFilterAllInsts = true;
    renderSwarmView(false);
    return;
  }
  const onMachine = insts.filter(i => swarmInstMachine(i) === next);
  if (onMachine.length === 1) {
    swarmFilterAllInsts = false;
    swarmSelectedInst = onMachine[0].id;
  } else {
    swarmFilterAllInsts = true;
  }
  const up = onMachine.find(i => swarmEffectiveState(i) === 'UP') || onMachine[0];
  if (up) swarmNewInst = up.id;
  if (typeof renderServers === 'function') renderServers();
  // Les moteurs IA suivent la même machine (charge les infos SSH si besoin, puis rend).
  swarmSetHarnessHost(next);
}

function renderSwarmView(skipIfSame) {
  const contentEl = document.getElementById('content');
  if (!contentEl || activeView !== 'swarm') return;

  const allInsts = (swarmData && swarmData.instances) || [];
  const allRess = (swarmData && swarmData.residents) || [];
  const anns = ((swarmData && swarmData.announcements) || []).filter(a => !a.followed && a.swarm_kind === 'resident');
  const allAgents = swarmAllAgents();
  const jobs = (swarmData && swarmData.jobs) || [];
  // Filtre « Machine » : la machine choisie peut avoir disparu (hôte SSH retiré) → retour à « Toutes ».
  if (swarmMachine !== 'all' && !swarmHarnessHosts(allInsts).some(h => h.id === swarmMachine)) swarmMachine = 'all';
  const byMachine = swarmMachine !== 'all';
  const insts = byMachine ? allInsts.filter(i => swarmInstMachine(i) === swarmMachine) : allInsts;
  const instIds = new Set(insts.map(i => i.id));
  const ress = byMachine ? allRess.filter(r => swarmResMachine(r) === swarmMachine) : allRess;
  const agents = byMachine ? allAgents.filter(a => !a._instanceId || instIds.has(a._instanceId)) : allAgents;

  const nextSig = swarmViewSignature(insts, ress, anns, agents, jobs);
  if (skipIfSame && nextSig === _sigSwarm && contentEl.querySelector('.sw-wrap')) {
    return;
  }
  _sigSwarm = nextSig;

  const savedInputs = swarmCaptureInputs(contentEl);
  const moreWasOpen = Boolean(contentEl.querySelector('details.sw-more[open]'));
  if (contentEl.querySelector('.sw-par-runner')) swarmSyncParallelDraftFromDom();
  const prevScroll = {
    timeline: contentEl.querySelector('.sw-timeline')?.scrollTop ?? null,
    memHits: contentEl.querySelector('.sw-mem-hits')?.scrollTop ?? null,
    streamPre: contentEl.querySelector('.sw-stream-pre')?.scrollTop ?? null,
    cfgEd: document.getElementById('swCfgEditor')?.scrollTop ?? null,
    feed: document.getElementById('swConsoleFeed')?.scrollTop ?? null,
  };
  delete contentEl.dataset.srvId;

  const upInsts = insts.filter(i => swarmEffectiveState(i) === 'UP');
  const resUp = ress.filter(r => swarmEffectiveState(r) === 'UP').length;
  const extraCompiled = swarmExtraCompiledList();
  const totalRes = ress.length + extraCompiled.length;
  const runningJobs = jobs.filter(j => j.status === 'running').length;
  const activeRuns = insts.reduce((acc, i) => acc + ((i.runs || []).length), 0);
  const totalTurns = ress.reduce((acc, r) => acc + (((swarmResidentLive[r.id] || r.status || {}).turnsDone) || 0), 0);

  const storeInstalled = swarmIsInstalled(allInsts);
  const primaryInst = upInsts.find(i => !i.via_ssh) || upInsts[0] || insts.find(i => !i.via_ssh) || insts[0] || null;

  let primaryCta = '';
  if (!storeInstalled) {
    primaryCta = ''; // un seul bouton d'installation : celui du bandeau
  } else if (primaryInst && primaryInst.state !== 'UP') {
    primaryCta = `<button type="button" class="primary" data-act="row-act" data-op="start" data-id="${esc(primaryInst.id)}">${ic('play')} D&eacute;marrer Swarm</button>`;
  } else {
    primaryCta = `<button type="button" class="primary" data-act="swarm-quick-create">+ Nouvel agent</button>`;
  }

  const runnerCounts = {};
  agents.forEach(a => { const r = a.runner || 'claude'; runnerCounts[r] = (runnerCounts[r] || 0) + 1; });
  const runnerSub = Object.keys(runnerCounts).length
    ? Object.entries(runnerCounts).map(([k, n]) => `${n} ${k}`).join(' \u00b7 ')
    : 'claude \u00b7 hermes \u00b7 antigravity \u00b7 autoclaw \u00b7 opencode \u00b7 grokbot';

  const instKpiCls = upInsts.length > 0 ? 'accent-ok' : (insts.length > 0 ? 'accent-warn' : '');
  const instKpiVal = insts.length > 0 ? `${upInsts.length}/${insts.length} UP` : 'Absent';
  const instAddr = primaryInst && primaryInst.url
    ? primaryInst.url.replace(/^https?:\/\/(?:127\.0\.0\.1|localhost)/i, '').replace(/^https?:\/\//, '')
    : '';
  const instKpiSub = primaryInst
    ? `${primaryInst.label}${primaryInst.version ? ' \u00b7 v' + primaryInst.version : ''}${instAddr ? ' \u00b7 ' + instAddr : ''}`
    : 'ports 23080\u201323099';
  const instKpiTip = primaryInst && primaryInst.url
    ? `${primaryInst.label} \u00b7 ${primaryInst.url}`
    : instKpiSub;

  let bodyHtml = '';
  if (!swarmData && swarmLoading) {
    bodyHtml = `<div class="loading-card" role="status"><span class="spin">${ic('refresh')}</span><span>Interrogation de l'essaim Swarm-control&hellip;</span></div>`;
  } else if (swarmTab === 'hive') {
    bodyHtml = renderSwarmHiveTab(insts, ress, agents, jobs);
  } else if (swarmTab === 'agents') {
    bodyHtml = renderSwarmAgentsTab(insts, agents);
  } else if (swarmTab === 'harnesses') {
    bodyHtml = renderSwarmHarnessesTab(allInsts, agents);
  } else if (swarmTab === 'console') {
    bodyHtml = renderSwarmConsoleTab(insts, ress, agents, jobs);
  } else if (swarmTab === 'runs') {
    bodyHtml = renderSwarmRunsTab(insts, agents, jobs);
  }

  const swarmBooting = !swarmData && swarmLoading; // 1re interrogation en cours : ne rien affirmer
  const showGuide = swarmBooting ? false : swarmGuideOpen === null
    ? (storeInstalled && agents.length === 0)
    : Boolean(swarmGuideOpen);

  const swParts = [
    ['head', `    <div class="sw-head">
      <div class="sw-head-l">
        <div class="sw-head-ico">${swarmIconSvg('ic-hornet')}</div>
        <div class="sw-head-txt">
          <h1 class="sw-head-title">Essaim Swarm <span class="tag swarm">Natif &middot; LiteMCP</span>${primaryInst && primaryInst.version ? `<span class="d-meta-pill">v${esc(primaryInst.version)}</span>` : ''}</h1>
          <div class="sw-head-sub">Orchestration d&rsquo;agents IA persistants</div>
        </div>
      </div>
      <div class="sw-head-acts">
        ${(swarmNavHistory.length > 0 && !(swarmTab === 'agents' && swarmInspectedAgent)) ? `<button type="button" class="sw-back-btn" data-act="swarm-agent-back" title="${esc(swarmBackHintLabel())}">&larr; Pr&eacute;c&eacute;dent</button>` : ''}
        <button type="button" class="sw-live-btn ${swarmLive ? 'is-on' : ''}" data-act="swarm-live-toggle" aria-pressed="${swarmLive ? 'true' : 'false'}" title="Rafra&icirc;chissement automatique (5 s si une t&acirc;che tourne, sinon 20 s)"><span class="sw-live-dot" aria-hidden="true"></span><span>${swarmLive ? 'LIVE' : 'Live OFF'}</span></button>
        <button type="button" class="${showGuide ? 'sel' : ''}" data-act="swarm-guide-toggle" aria-pressed="${showGuide ? 'true' : 'false'}" title="Afficher ou masquer le guide de d&eacute;marrage en 3 &eacute;tapes">${ic('star')} Guide</button>
        <button type="button" data-act="swarm-refresh" title="Rafra&icirc;chir maintenant">${ic('refresh')} Actualiser</button>
        <details class="sw-more">
          <summary title="Autres actions" aria-label="Autres actions">&hellip;</summary>
          <div class="sw-more-menu" role="menu">
            <button type="button" role="menuitem" data-act="scan" title="Scanner les ports locaux (23080&ndash;23099)">${ic('search')} Scanner les ports</button>
            <button type="button" role="menuitem" data-act="swarm-sync-logos" title="Synchroniser les logos SVG officiels depuis GitHub">${ic('tag')} Synchroniser les logos</button>
            <button type="button" role="menuitem" data-act="store-check-versions" title="Interroger GitHub Releases pour les derni&egrave;res versions publi&eacute;es">${ic('refresh')} V&eacute;rifier les versions</button>
          </div>
        </details>
        <span class="sw-act-sep" aria-hidden="true"></span>
        ${primaryCta}
      </div>
    </div>`],
    ['machine', (storeInstalled && !swarmBooting) ? renderSwarmMachineBar(allInsts) : ''],
    ['install', (!storeInstalled && !swarmBooting) ? renderSwarmInstallPrompt() : ''],
    ['guide', showGuide ? renderSwarmQuickGuide(insts, ress, agents) : ''],
    ['banners', renderSwarmBanners(insts, agents, anns)],
    ['kpis', (!storeInstalled || swarmBooting || swarmTab !== 'hive') ? '' : `<div class="sw-kpis">
      <button type="button" class="sw-kpi is-link ${instKpiCls}" data-act="swarm-kpi-jump" data-target="hive" title="Voir les orchestrateurs Swarm-control (clic droit sur une carte pour configurer)">
        <div class="k-head"><span class="k-lbl">Orchestrateurs</span><span class="dot ${upInsts.length > 0 ? 'UP' : 'DOWN'}"></span></div>
        <span class="k-val">${esc(instKpiVal)}</span>
        <span class="k-sub" title="${esc(instKpiTip)}">${esc(instKpiSub)}</span>
      </button>
      <button type="button" class="sw-kpi is-link accent-cyan" data-act="swarm-kpi-jump" data-target="residents" title="Agents d&eacute;marr&eacute;s en continu avec session et m&eacute;moire &mdash; cliquer pour les voir">
        <div class="k-head"><span class="k-lbl" title="Agents r&eacute;sidents : d&eacute;marr&eacute;s en continu avec session et m&eacute;moire">Agents actifs</span><span class="dot ${resUp > 0 ? 'UP' : 'PAUSED'}"></span></div>
        <span class="k-val">${esc(String(resUp))}/${esc(String(totalRes))}</span>
        <span class="k-sub">${resUp > 0 ? 'en ligne' : (totalRes ? 'aucun en ligne' : 'aucun d&eacute;marr&eacute;')}</span>
      </button>
      <button type="button" class="sw-kpi is-link accent-orange" data-act="swarm-kpi-jump" data-target="agents" title="Voir tous vos agents configur&eacute;s ou en cr&eacute;er un nouveau">
        <div class="k-head"><span class="k-lbl">Agents</span><span class="dot ${agents.length > 0 ? 'UP' : 'PAUSED'}"></span></div>
        <span class="k-val">${esc(String(agents.length))}</span>
        <span class="k-sub">${esc(runnerSub)}</span>
      </button>
      <button type="button" class="sw-kpi is-link accent-purple" data-act="swarm-kpi-jump" data-target="runs" title="Suivre les t&acirc;ches en cours ou lancer plusieurs agents en parall&egrave;le">
        <div class="k-head"><span class="k-lbl">T&acirc;ches</span><span class="dot ${(runningJobs + activeRuns) > 0 ? 'UP' : 'PAUSED'}"></span></div>
        <span class="k-val">${esc(String(runningJobs + activeRuns))} <span class="k-unit">en cours</span></span>
        <span class="k-sub">${anns.length ? esc(String(anns.length)) + ' annonce(s) &agrave; suivre' : esc(String(totalTurns)) + ' &eacute;change(s)'}</span>
      </button>
    </div>`],
    ['tabs', `    <div class="sw-tabs" role="tablist" aria-label="Sections Swarm Control">
      <button type="button" class="sw-tab ${swarmTab==='hive'?'sel':''}" role="tab" aria-selected="${swarmTab==='hive'?'true':'false'}" data-act="swarm-tab" data-tab="hive" title="Orchestrateurs, agents actifs et activit&eacute; en direct">${ic('activity')}<span>Vue d'ensemble</span><span class="sw-tab-badge">${esc(String(totalRes))}</span></button>
      <button type="button" class="sw-tab ${swarmTab==='agents'?'sel':''}" role="tab" aria-selected="${swarmTab==='agents'?'true':'false'}" data-act="swarm-tab" data-tab="agents" title="Cr&eacute;er, configurer, d&eacute;marrer ou supprimer vos agents">${ic('monitor')}<span>Agents</span><span class="sw-tab-badge">${esc(String(agents.length))}</span></button>
      <button type="button" class="sw-tab ${swarmTab==='harnesses'?'sel':''}" role="tab" aria-selected="${swarmTab==='harnesses'?'true':'false'}" data-act="swarm-tab" data-tab="harnesses" title="Moteurs IA (local ou SSH) : versions, comptes et profils (${esc(swarmNativeRunnerList())})">${ic('lock')}<span>Moteurs IA</span>${swarmHarnessBadgeHtml()}</button>
      <button type="button" class="sw-tab ${swarmTab==='console'?'sel':''}" role="tab" aria-selected="${swarmTab==='console'?'true':'false'}" data-act="swarm-tab" data-tab="console" title="Discuter avec un agent et &eacute;diter ses fichiers ou outils MCP">${ic('terminal')}<span>Console</span></button>
      <button type="button" class="sw-tab ${swarmTab==='runs'?'sel':''}" role="tab" aria-selected="${swarmTab==='runs'?'true':'false'}" data-act="swarm-tab" data-tab="runs" title="Lancer une ou plusieurs t&acirc;ches en parall&egrave;le et suivre la sortie en direct">${ic('zap')}<span>T&acirc;ches</span>${(runningJobs + activeRuns) ? `<span class="sw-tab-badge">${esc(String(runningJobs + activeRuns))}</span>` : ''}</button>
    </div>`],
    // Aide permanente retirée (le rôle de chaque onglet est dans son info-bulle) : seul le
    // préalable bloquant reste affiché.
    ['help', (!upInsts.length && ['agents', 'console', 'runs'].includes(swarmTab)) ? `<div class="sw-tab-help" role="note"><b>&Agrave; faire d'abord :</b> ${storeInstalled ? 'd&eacute;marrez l&rsquo;orchestrateur Swarm (bouton en haut)' : 'installez Swarm Control (bouton ci-dessus)'} &mdash; cet onglet restera vide sinon.</div>` : ''],
    ['body', bodyHtml],
  ];
  const replaced = swarmApplyParts(contentEl, swParts);
  // Zone remplacée ? (null = tout a été reconstruit)
  const wasReplaced = name => replaced === null || replaced.has(name);
  const inReplaced = el => {
    if (replaced === null) return true;
    const part = el.closest('[data-sw-part]');
    return Boolean(part && replaced.has(part.dataset.swPart));
  };
  if (replaced !== null && replaced.size === 0) return;

  swarmRestoreInputs(contentEl, savedInputs, inReplaced);
  if (moreWasOpen && wasReplaced('head')) {
    const moreEl = contentEl.querySelector('details.sw-more');
    if (moreEl) moreEl.open = true;
  }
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
      <input id="swBrMsg_${esc(serverId)}" aria-label="Message HTTP POST /send" placeholder="Message HTTP POST /send&hellip;">
      <input id="swBrTok_${esc(serverId)}" aria-label="Token SWARM" type="password" placeholder="Token SWARM (opt.)">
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
      <input id="swMemQuery_${esc(serverId)}" aria-label="Mots-cl&eacute;s" placeholder="Mots-cl&eacute;s&hellip;" value="${esc(mem.query || '')}">
      <select id="swMemScope_${esc(serverId)}" aria-label="Port&eacute;e m&eacute;moire">
        <option value="self"${mem.scope === 'swarm' ? '' : ' selected'}>Agent (self)</option>
        <option value="swarm"${mem.scope === 'swarm' ? ' selected' : ''}>Essaim (swarm)</option>
      </select>
      <button type="button" class="primary" data-act="swarm-res-mem-search" data-id="${esc(serverId)}">Chercher</button>
    </div>
    ${hitsHtml}
    <div class="sw-toolbar">
      <input id="swMemText_${esc(serverId)}" aria-label="M&eacute;moriser un fait" placeholder="M&eacute;moriser un fait (aucun secret)&hellip;">
      <input id="swMemTags_${esc(serverId)}" aria-label="&Eacute;tiquettes" placeholder="tags (opt. a,b)">
      <button type="button" class="primary" data-act="swarm-res-mem-store" data-id="${esc(serverId)}">M&eacute;moriser</button>
    </div>
  </div>`;
}

function swarmOrchLatestVersion() {
  return (typeof storeVersions !== 'undefined' && storeVersions && storeVersions['swarm-control']) || '';
}

/* Version installée vs dernière release publiée, par machine (local / SSH). */
function swarmOrchUpdateInfo(inst) {
  const srv = (typeof byId === 'function' && inst && inst.id) ? byId(inst.id) : null;
  const cur = String((inst && inst.version) || (srv && srv.version) || '').trim();
  const latest = String(swarmOrchLatestVersion()).trim();
  const isRemote = Boolean(inst && inst.via_ssh);
  const host = isRemote ? String(inst.host || '').trim() : 'local';
  const hasUpdate = Boolean(cur && latest && isStoreVersionNewer(latest, cur));
  const ahead = Boolean(cur && latest && isStoreVersionNewer(cur, latest));
  // En local, l'action update_store ne connaît que l'entrée Boutique store-swarm-control.
  const canUpdate = isRemote ? Boolean(host) : (inst && inst.id === 'store-swarm-control');
  return {cur, latest, isRemote, host, hasUpdate, ahead, canUpdate};
}

function renderSwarmOrchVersion(inst) {
  const u = swarmOrchUpdateInfo(inst);
  const machine = u.isRemote
    ? `<span class="tag sw-a2a" title="Orchestrateur distant via SSH">SSH ${esc(u.host || 'distant')}</span>`
    : '<span class="tag sw-idle" title="Orchestrateur sur cette machine">LOCAL</span>';
  let status = '';
  if (!u.cur) {
    status = '<span class="sw-orch-ver-note">version inconnue</span>';
  } else if (u.hasUpdate) {
    status = `<span class="tag sw-busy" title="Derni&egrave;re release publi&eacute;e : ${esc(fmtStoreVer(u.latest))}">MAJ ${esc(fmtStoreVer(u.latest))}</span>`;
  } else if (u.ahead) {
    status = `<span class="tag swarm-res" title="Plus r&eacute;cente que la derni&egrave;re release publi&eacute;e (${esc(fmtStoreVer(u.latest))}) : compil&eacute;e depuis les sources">hors release</span>`;
  } else if (u.latest) {
    status = '<span class="tag swarm-res">&agrave; jour</span>';
  }
  return `<div class="sw-orch-ver">${machine}<span>v<b>${esc(u.cur ? u.cur.replace(/^v/i, '') : '?')}</b></span>${status}</div>`;
}

function renderSwarmOrchUpdateBtn(inst) {
  const u = swarmOrchUpdateInfo(inst);
  if (!u.hasUpdate) return '';
  const busy = swarmOrchUpdating.has(inst.id);
  const where = u.isRemote ? ` sur ${u.host}` : ' sur cette machine';
  if (!u.canUpdate) {
    return `<button type="button" data-act="open-store-update" data-store-id="swarm-control" data-host="${esc(u.host)}" title="Cet orchestrateur n'est pas g&eacute;r&eacute; par la Boutique : ouvrir la Boutique pour le mettre &agrave; jour">${ic('download')} MAJ via Boutique</button>`;
  }
  return `<button type="button" class="primary" data-act="swarm-orch-update" data-inst="${esc(inst.id)}" ${busy ? 'disabled' : ''} title="T&eacute;l&eacute;charger ${esc(fmtStoreVer(u.latest))} (SHA-256 v&eacute;rifi&eacute;) et red&eacute;marrer l'orchestrateur${esc(where)}">${busy ? '<span class="spin">' + ic('refresh') + '</span> Mise &agrave; jour&hellip;' : ic('download') + ' Mettre &agrave; jour ' + esc(fmtStoreVer(u.latest))}</button>`;
}

async function swarmOrchUpdate(btn) {
  const instId = btn && btn.dataset.inst;
  const insts = (swarmData && swarmData.instances) || [];
  const inst = insts.find(i => i.id === instId);
  if (!inst || swarmOrchUpdating.has(instId)) return;
  const u = swarmOrchUpdateInfo(inst);
  if (!u.canUpdate) return;
  swarmOrchUpdating.add(instId);
  renderSwarmView(false);
  try {
    await updateServerDirect('swarm-control', u.host, inst.id, null);
  } finally {
    swarmOrchUpdating.delete(instId);
    _sigSwarm = '';
    await swarmRefresh(false);
    renderSwarmView(false);
  }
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
    const effState = swarmEffectiveState(inst);
    const up = effState === 'UP';
    const agCount = (inst.agents || []).length;
    const runCount = (inst.runs || []).length;
    const stateCls = up ? 'sw-idle' : (effState === 'DISABLED' ? 'sw-disabled' : 'sw-off');
    const stateTxt = up ? 'EN LIGNE' : (effState === 'DISABLED' ? 'D\u00c9SACTIV\u00c9' : esc(effState));
    return `<div class="sw-node is-inst" data-inst="${esc(inst.id)}" title="Double-clic pour configurer &middot; Clic droit pour les actions rapides">
      <div class="sw-node-top">
        <div class="sw-node-l"><span class="dot ${esc(effState)}"></span>${swarmIconSvg('ic-hornet', inst.label, 'instance')}<span>${esc(inst.label)}</span></div>
        <div class="sw-toolbar">
          <span class="tag ${stateCls}">${stateTxt}</span>
          <button type="button" class="sw-menu-btn" data-act="swarm-inst-menu" data-inst="${esc(inst.id)}" aria-label="Actions pour ${esc(inst.label)}" title="Configurer ou ouvrir un onglet de cet orchestrateur">&hellip;</button>
        </div>
      </div>
      <div class="sw-node-meta">
        ${renderSwarmOrchVersion(inst)}
        ${inst.url ? `<span class="srow-pill">${esc(inst.url.replace(/^https?:\/\//, ''))}</span>` : ''}
        <span>agents : <b>${esc(String(agCount))}</b></span>
        ${runCount ? `<span class="tag sw-busy">${esc(String(runCount))} run${runCount > 1 ? 's' : ''}</span>` : ''}
      </div>
      <div class="sw-toolbar sw-node-acts">
        ${up
          ? `<button type="button" data-act="swarm-open-inst-tab" data-inst="${esc(inst.id)}" data-tab="agents" title="Voir les agents g&eacute;r&eacute;s par cet orchestrateur">${ic('monitor')} Agents (${esc(String(agCount))})</button>
             <button type="button" class="primary" data-act="swarm-quick-create" data-inst="${esc(inst.id)}" title="Cr&eacute;er un nouvel agent sur cet orchestrateur">+ Cr&eacute;er agent</button>`
          : `<button type="button" class="primary" data-act="row-act" data-op="start" data-id="${esc(inst.id)}">${ic('play')} D&eacute;marrer</button>`}
        <button type="button" data-act="select" data-id="${esc(inst.id)}" title="Ouvrir la fiche MCP et la configuration du serveur">${ic('gear')} Configurer</button>
        ${renderSwarmOrchUpdateBtn(inst)}
      </div>
    </div>`;
  }).join('');
  const scLatest = swarmOrchLatestVersion();
  const orchUpdates = insts.filter(i => swarmOrchUpdateInfo(i).hasUpdate).length;
  const orchHead = `<div class="sw-topo-sub sw-orch-head"><span>Orchestrateurs (${esc(String(insts.length))})</span><span class="sw-orch-rel">${scLatest ? `Derni&egrave;re release publi&eacute;e : <b>${esc(fmtStoreVer(scLatest))}</b>${orchUpdates ? ` &middot; <span class="tag sw-busy">${esc(String(orchUpdates))} MAJ</span>` : ''}` : 'Derni&egrave;re release : inconnue'}<button type="button" class="sw-orch-check" data-act="store-check-versions" title="Interroger GitHub Releases pour la derni&egrave;re version publi&eacute;e">${ic('refresh')} V&eacute;rifier</button></span></div>`;

  const resNodes = ress.map(r => {
    const st = swarmResidentLive[r.id] || r.status || {};
    const effState = swarmEffectiveState(r);
    const isUp = effState === 'UP';
    const busy = isUp && st.state === 'busy';
    const agName = r.agent || r.label;
    const agCls = st.class || r.swarm_class || '';
    const needsPair = r.locked && !r.paired;
    const stateLbl = busy
      ? 'OCCUP\u00c9'
      : (isUp
          ? 'ACTIF'
          : (effState === 'DISABLED'
              ? 'D\u00c9SACTIV\u00c9'
              : ((effState === 'STARTING' || effState === 'PROBING') ? 'D\u00c9MARRAGE' : 'HORS LIGNE')));
    const stateCls = busy
      ? 'sw-busy'
      : (isUp
          ? 'sw-idle'
          : (effState === 'DISABLED'
              ? 'sw-disabled'
              : ((effState === 'STARTING' || effState === 'PROBING') ? 'sw-busy' : 'sw-off')));
    const ep = swarmResidentEndpoint(r);
    return `<div class="sw-node is-res ${busy ? 'is-busy' : ''}" data-resid="${esc(r.id)}" title="Double-clic pour ouvrir la fiche &middot; Clic droit pour les actions rapides">
      <div class="sw-node-top">
        <div class="sw-node-l"><span class="dot ${esc(effState)}"></span>${swarmIconSvg('ic-hornet', agName, 'resident', agCls)}<span>${esc(agName)}</span></div>
        <div class="sw-toolbar">
          <span class="tag ${stateCls}">${esc(stateLbl)}</span>
          <button type="button" class="sw-menu-btn" data-act="swarm-res-menu" data-resid="${esc(r.id)}" aria-label="Actions pour ${esc(agName)}" title="Actions rapides de cet agent">&hellip;</button>
        </div>
      </div>
      <div class="sw-node-meta">
        ${agCls ? `<span class="tag swarm-res">${esc(agCls)}</span>` : '<span class="tag swarm-res">r&eacute;sident</span>'}
        ${ep ? `<span class="srow-pill" title="${esc(r.url || ep)}">${esc(ep)}</span>` : ''}
        ${st.runner ? swarmRunnerBadge(st.runner) : ''}
        ${swarmBuildBadges(agName, '', st, r.version, r.url)}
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
        ${isUp
          ? `<button type="button" class="primary" data-act="swarm-open-console" data-target="res:${esc(r.id)}">${ic('terminal')} Dialoguer</button>`
          : `<button type="button" class="primary" data-act="row-act" data-op="start" data-id="${esc(r.id)}">${ic('play')} D&eacute;marrer</button>`}
        ${isUp ? `<button type="button" class="${(swarmResLogsOpen[r.id] && swarmResLogsOpen[r.id].open) ? 'sel' : ''}" aria-pressed="${(swarmResLogsOpen[r.id] && swarmResLogsOpen[r.id].open) ? 'true' : 'false'}" data-act="swarm-res-logs" data-id="${esc(r.id)}">Logs</button>` : ''}
        ${(isUp && swarmResHasCap(r.id, 'has_memory', 'memory_search')) ? `<button type="button" class="${(swarmResMemOpen[r.id] && swarmResMemOpen[r.id].open) ? 'sel' : ''}" aria-pressed="${(swarmResMemOpen[r.id] && swarmResMemOpen[r.id].open) ? 'true' : 'false'}" data-act="swarm-res-mem-toggle" data-id="${esc(r.id)}">M&eacute;moire</button>` : ''}
        ${(isUp && swarmResHasCap(r.id, 'has_reload', 'reload')) ? `<button type="button" data-act="swarm-res-reload" data-id="${esc(r.id)}">Reload .env</button>` : ''}
        ${r.bridge_port ? `<button type="button" class="${(swarmResBridgeOpen[r.id] && swarmResBridgeOpen[r.id].open) ? 'sel' : ''}" aria-pressed="${(swarmResBridgeOpen[r.id] && swarmResBridgeOpen[r.id].open) ? 'true' : 'false'}" data-act="swarm-bridge-toggle" data-id="${esc(r.id)}" data-port="${esc(String(r.bridge_port))}">Bridge :${esc(String(r.bridge_port))}</button>` : ''}
        <button type="button" data-act="select" data-id="${esc(r.id)}">Fiche</button>
        ${isUp ? `<button type="button" class="danger sw-push-r" data-act="swarm-res-stop" data-id="${esc(r.id)}" data-clear="0">${ic('stop')} Stop</button>` : ''}
      </div>
    </div>`;
  }).join('');

  const extraCompiled = swarmExtraCompiledList();
  const compiledNodes = extraCompiled.map(a => {
    const ep = (typeof swarmCompiledEndpoint === 'function') ? swarmCompiledEndpoint(a) : { label: '', title: '' };
    const kindTag = (a.compiled === true || Boolean(a.executable))
      ? '<span class="tag swarm" title="Agent Swarm compil\u00e9 (ex\u00e9cutable autonome)">COMPIL\u00c9</span>'
      : '<span class="tag swarm-res">r&eacute;sident</span>';
    return `<div class="sw-node is-res" data-inst="${esc(a._instanceId)}" data-name="${esc(a.name)}" data-runner="${esc(a.runner || '')}" title="Double-clic pour ouvrir la fiche de cet agent">
      <div class="sw-node-top">
        <div class="sw-node-l"><span class="dot DISABLED"></span>${swarmIconSvg('ic-hornet', a.name, 'resident', a.class || '')}<span>${esc(a.name)}</span></div>
        <div class="sw-toolbar">
          <span class="tag sw-disabled">OFF</span>
        </div>
      </div>
      <div class="sw-node-meta">
        ${kindTag}
        ${ep.label ? `<span class="srow-pill" title="${esc(ep.title)}">${esc(ep.label)}</span>` : ''}
        ${a.runner ? swarmRunnerBadge(a.runner) : ''}
      </div>
      <div class="sw-toolbar sw-node-acts">
        <button type="button" data-act="swarm-inspect-agent" data-inst="${esc(a._instanceId)}" data-name="${esc(a.name)}" data-runner="${esc(a.runner || '')}">Fiche</button>
      </div>
    </div>`;
  }).join('');
  const totalResCount = ress.length + extraCompiled.length;
  const allResNodes = resNodes + compiledNodes;

  const inactiveAgents = agents.filter(a => !a.resident && !swarmFindResidentFor(a.name));
  const emptyResHint = !totalResCount
    ? (inactiveAgents.length
        ? `<div class="sw-empty"><div><b>${esc(String(inactiveAgents.length))}</b> agent(s) configur&eacute;(s), aucun d&eacute;marr&eacute; en mode r&eacute;sident.</div><div class="sw-empty-acts"><button type="button" class="primary" data-act="swarm-tab" data-tab="agents">D&eacute;marrer un agent r&eacute;sident</button></div></div>`
        : `<div class="sw-empty"><div>Aucun agent r&eacute;sident actif pour le moment.</div>${insts.some(i => swarmEffectiveState(i) === 'UP') ? `<div class="sw-empty-acts"><button type="button" class="primary" data-act="swarm-quick-create">+ Cr&eacute;er un agent r&eacute;sident</button></div>` : ''}</div>`)
    : '';

  const colEdges = edges.length
    ? edges.slice(0, 24).map(e => `<div class="sw-edge ${e.active ? 'is-active' : ''}">
        <b>${esc(e.from)}</b><span class="sw-arrow">&rarr;</span><b>${esc(e.to)}</b>
        <span class="d-meta-pill">${esc(e.label)}</span>
      </div>`).join('')
    : `<div class="sw-empty"><div>Aucun &eacute;change entre agents pour le moment. C'est normal au repos&nbsp;: les fl&egrave;ches <b>A &rarr; B</b> apparaissent ici d&egrave;s qu'un agent en sollicite un autre.</div></div>`;

  const resOpts = ress.filter(r => swarmEffectiveState(r) === 'UP').map(r =>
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
        <div class="sw-topo-head"><span>Topologie de l'essaim</span><span class="sw-ctx-hint">Double-clic : fiche / configurer &middot; Clic droit : menu</span></div>
        ${instNodes ? `${orchHead}${instNodes}` : ''}
        ${(allResNodes || emptyResHint) ? `<div class="sw-topo-sub" title="Agents d&eacute;marr&eacute;s en continu qui gardent leur session et leur m&eacute;moire">Agents actifs &middot; r&eacute;sidents (${esc(String(totalResCount))})</div>${allResNodes}${emptyResHint}` : ''}
      </div>
      <div class="sw-topo-col">
        <div class="sw-topo-head" title="Qui parle &agrave; qui en ce moment (appels A2A et cha&icirc;nes via)"><span>&Eacute;changes en direct entre agents</span><span>${esc(String(edges.length))}</span></div>
        ${colEdges}
      </div>
    </div>

    <div class="sw-form">
      <div class="sw-sec-head">
        <h2>Message rapide &agrave; un agent actif</h2>
        ${!resOpts ? '<span class="d-meta-pill">D&eacute;marrez un agent dans l\'onglet Agents pour lui parler ici</span>' : '<span class="sw-lbl-hint">Envoie une demande directe (<code>ask</code>) et affiche la r&eacute;ponse ci-dessous</span>'}
      </div>
      <div class="sw-a2a-bar sw-a2a-simple">
        <select id="swA2aTo" aria-label="Agent destinataire" ${resOpts ? '' : 'disabled'}>
          ${resOpts || '<option value="">Aucun agent actif</option>'}
        </select>
        <input id="swA2aPrompt" placeholder="Posez une question ou donnez une t&acirc;che &agrave; l'agent (Entr&eacute;e pour envoyer)&hellip;" aria-label="Message &agrave; l'agent" ${resOpts ? '' : 'disabled'}>
        <button type="button" class="primary" data-act="swarm-a2a-send" ${resOpts ? '' : 'disabled'}>${ic('zap')} Envoyer</button>
      </div>
      <details class="sw-a2a-adv">
        <summary>Options A2A avanc&eacute;es (exp&eacute;diteur &amp; cha&icirc;ne <code>via</code>)</summary>
        <div class="sw-toolbar">
          <input id="swA2aFrom" placeholder="Exp&eacute;diteur" value="mcp-control" aria-label="Exp&eacute;diteur A2A" ${resOpts ? '' : 'disabled'}>
          <input id="swA2aVia" placeholder="via (opt. ex: agentA,agentB)" aria-label="Cha&icirc;ne via A2A" ${resOpts ? '' : 'disabled'}>
        </div>
      </details>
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

function renderClassSelect(agentName, serverId, curCls, instId, runner) {
  const opts = [['auto', 'Auto']].concat(SWARM_CLASSES).map(([id, lbl]) => {
    const sel = (id === 'auto' && !curCls) || (id === curCls);
    return `<option value="${esc(id)}"${sel ? ' selected' : ''}>${esc(lbl.split(' ')[0])}</option>`;
  }).join('');
  return `<select class="sw-cls-sel" aria-label="Classe de ${esc(agentName || serverId)}" data-act="swarm-set-cls" data-agent="${esc(agentName || '')}" data-id="${esc(serverId || '')}" data-inst="${esc(instId || '')}" data-runner="${esc(runner || '')}" title="Changer la classe / le logo officiel de cet agent">${opts}</select>`;
}

const SWARM_AGY_EFFORTS = [
  ['low', 'low (rapide / \u00e9co cr\u00e9dits)'],
  ['medium', 'medium (\u00e9quilibr\u00e9)'],
  ['high', 'high (approfondi)'],
  ['xhigh', 'xhigh (tr\u00e8s approfondi)'],
  ['max', 'max (maximum)'],
];

const SWARM_AGY_MODES = [
  ['auto', 'auto (autonome)'],
  ['accept-edits', 'accept-edits (\u00e9ditions auto)'],
  ['plan', 'plan (lecture seule)'],
];

const SWARM_AGY_FALLBACK_MODELS = [
  {id: 'gemini-4-neon-medium', label: 'Gemini 4 Neon (Medium)', tier: 'balanced'},
  {id: 'gemini-4-neon-high', label: 'Gemini 4 Neon (High)', tier: 'high'},
  {id: 'gemini-4-neon-xhigh', label: 'Gemini 4 Neon (XHigh)', tier: 'high'},
  {id: 'gemini-4-neon-low', label: 'Gemini 4 Neon (Low)', tier: 'eco'},
  {id: 'gemini-4-carbon-low', label: 'Gemini 4 Carbon (Low)', tier: 'eco'},
  {id: 'gemini-4-carbon-medium', label: 'Gemini 4 Carbon (Medium)', tier: 'eco'},
  {id: 'gemini-4-carbon-high', label: 'Gemini 4 Carbon (High)', tier: 'eco'},
  {id: 'gemini-4-hydrogen-low', label: 'Gemini 4 Hydrogen (Low)', tier: 'eco'},
  {id: 'gemini-4-hydrogen-medium', label: 'Gemini 4 Hydrogen (Medium)', tier: 'balanced'},
  {id: 'gemini-4-hydrogen-high', label: 'Gemini 4 Hydrogen (High)', tier: 'high'},
  {id: 'gemini-4-hydrogen-xhigh', label: 'Gemini 4 Hydrogen (XHigh)', tier: 'high'},
  {id: 'gemini-pro-orchestrator-neon', label: 'Orchestrator (Neon)', tier: 'orchestrator'},
  {id: 'gemini-pro-orchestrator', label: 'Orchestrator (Carbon)', tier: 'orchestrator'},
  {id: 'gemini-pro-orchestrator-argon', label: 'Orchestrator (Argon)', tier: 'orchestrator'},
  {id: 'claude-sonnet-5-5-low', label: 'Claude Sonnet 5.5 (Low)', tier: 'eco'},
  {id: 'claude-sonnet-5-5-medium', label: 'Claude Sonnet 5.5 (Medium)', tier: 'balanced'},
  {id: 'claude-sonnet-5-5-high', label: 'Claude Sonnet 5.5 (High)', tier: 'high'},
  {id: 'claude-opus-5-5-low', label: 'Claude Opus 5.5 (Low)', tier: 'eco'},
  {id: 'claude-opus-5-5-medium', label: 'Claude Opus 5.5 (Medium)', tier: 'high'},
  {id: 'claude-opus-5-5-high', label: 'Claude Opus 5.5 (High)', tier: 'high'},
];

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
    ? (hermesProfiles.length ? `${hermesProfiles.length} profil(s)` : 'optionnel')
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
      <span class="d-meta-pill">${esc(String(agyModels.length))} mod&egrave;le(s)${agyMeta.models_live ? ' (live)' : (agyMeta.probing ? ' (sync\u2026)' : '')}</span>
      ${(agyMeta.global_skills && agyMeta.global_skills.length) ? `<span class="d-meta-pill" title="${esc(agyMeta.global_skills.join(', '))}">${esc(String(agyMeta.global_skills.length))} skill(s) globaux</span>` : ''}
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
      <span class="d-meta-pill">${esc(String(acProfiles.length))} profil(s)</span>
      <span class="d-meta-pill">${esc(String(acMeta.connected || 0))} connect&eacute;(s)</span>
      <span class="d-meta-pill">${esc(String(acMeta.running || 0))} fen&ecirc;tre(s)</span>
      <span class="d-meta-pill">${esc(String(acModels.length))} mod&egrave;le(s)</span>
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

function renderSwarmAgentsTab(insts, agents) {
  if (swarmInspectedAgent) {
    const matchAg = agents.find(a =>
      (a.name || '').toLowerCase() === (swarmInspectedAgent.name || '').toLowerCase()
      && (!swarmInspectedAgent.runner || a.runner === swarmInspectedAgent.runner)
    ) || agents.find(a => (a.name || '').toLowerCase() === (swarmInspectedAgent.name || '').toLowerCase());
    return renderSwarmAgentWorkspace({
      inAgentsTab: true,
      instId: (matchAg && matchAg._instanceId) || swarmInspectedAgent.instId,
      agentName: (matchAg && matchAg.name) || swarmInspectedAgent.name,
      runner: (matchAg && matchAg.runner) || swarmInspectedAgent.runner,
    });
  }

  const upInsts = insts.filter(i => i.state === 'UP');
  const instOpts = `<option value="__all__"${swarmFilterAllInsts ? ' selected' : ''}>Toutes instances (${esc(String(agents.length))})</option>`
    + insts.map(i =>
      `<option value="${esc(i.id)}"${!swarmFilterAllInsts && swarmSelectedInst === i.id ? ' selected' : ''}>${esc(swarmInstScopeLabel(i))} (${esc(i.state)} &middot; ${esc(String((i.agents || []).length))})</option>`
    ).join('');

  const instAgents = (!swarmFilterAllInsts && swarmSelectedInst && insts.length > 1)
    ? agents.filter(a => a._instanceId === swarmSelectedInst)
    : agents;

  const filtered = instAgents.filter(a => {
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

  const activeUpInst = upInsts.find(i => i.id === swarmNewInst)
    || upInsts.find(i => i.id === swarmSelectedInst)
    || upInsts[0]
    || null;
  if (activeUpInst && swarmNewInst !== activeUpInst.id) swarmNewInst = activeUpInst.id;
  const studioAgents = activeUpInst
    ? agents.filter(a => a._instanceId === activeUpInst.id)
    : instAgents;
  const studioOpen = swarmCreateOpen || (upInsts.length > 0 && agents.length === 0);
  const createHtml = studioOpen ? renderSwarmCreateStudio(activeUpInst, upInsts, studioAgents, agents.length) : '';

  let cardsHtml = '';
  const hasActiveFilter = swarmFilterRunner !== 'all' || swarmFilterState !== 'all' || Boolean(swarmSearch.trim());
  const runnerFilterOpts = [...new Set(SWARM_NATIVE_RUNNERS.concat(agents.map(a => a.runner).filter(Boolean)))];
  if (!upInsts.length) {
    cardsHtml = `<div class="sw-empty">Aucun orchestrateur Swarm actif : d&eacute;marrez ou installez Swarm Control pour voir et cr&eacute;er vos agents.</div>`;
  } else if (!agents.length) {
    cardsHtml = '';
  } else if (!filtered.length) {
    cardsHtml = `<div class="sw-empty"><div>Aucun agent ne correspond aux filtres courants.</div>${hasActiveFilter ? '<div class="sw-empty-acts"><button type="button" data-act="swarm-filter-reset">R&eacute;initialiser les filtres</button></div>' : ''}</div>`;
  } else {
    cardsHtml = '<div class="sw-grid">';
    for (const a of filtered) {
      const matchedRes = swarmFindResidentFor(a.name, a._instanceId);
      const isRes = Boolean(a.resident || (matchedRes && matchedRes.state === 'UP'));
      const resUrl = (a.resident && a.resident.url) || (matchedRes && matchedRes.url) || '';
      const unfollowedUrl = (a.resident && a.resident.url && !matchedRes) ? a.resident.url : '';
      const consoleTgt = matchedRes
        ? 'res:' + matchedRes.id
        : 'inst:' + a._instanceId + ':' + a.name;
      const aCls = a.class || (matchedRes && (matchedRes.swarm_class || (matchedRes.status && matchedRes.status.class))) || '';
      const mcpCount = Array.isArray(a.mcpServers) ? a.mcpServers.length : 0;
      const promptKb = a.promptBytes != null ? (a.promptBytes >= 1024 ? (a.promptBytes / 1024).toFixed(1) + ' Ko' : a.promptBytes + ' o') : '';
      const promptTok = a.promptBytes ? Math.ceil(a.promptBytes / 4) : 0;
      const statusBadge = isRes
        ? '<span class="sw-status-pill is-live"><span class="sw-status-dot" aria-hidden="true"></span>R&Eacute;SIDENT ON</span>'
        : (a.running
            ? '<span class="sw-status-pill is-busy"><span class="sw-status-dot" aria-hidden="true"></span>EN COURS</span>'
            : '<span class="sw-status-pill is-idle"><span class="sw-status-dot" aria-hidden="true"></span>Inactif</span>');
      const avatarDot = (isRes || a.running)
        ? `<span class="sw-avatar-dot${a.running ? ' is-busy' : ''}" aria-hidden="true"></span>`
        : '';
      const acProf = a.runner === 'autoclaw' ? swarmAutoclawProfileFor(a.name) : null;
      const acAcc = swarmAutoclawAccountLabel(acProf);
      const acRun = swarmAutoclawIsRunning(acProf);
      cardsHtml += `<div class="sw-card is-clickable ${isRes ? 'is-resident' : ''}" data-act="swarm-inspect-agent" data-inst="${esc(a._instanceId)}" data-name="${esc(a.name)}" data-runner="${esc(a.runner || '')}" title="Cliquer pour ouvrir la fiche compl&egrave;te (prompt, skills, harnais, tokens, compression, mod&egrave;le, MCP)">
        <div class="sw-card-head">
          <div class="sw-card-title">
            <div class="sw-agent-avatar">${swarmIconSvg('ic-hornet', a.name, 'resident', aCls)}${avatarDot}</div>
            <div class="sw-card-id">
              <span class="nm" title="${esc(a.name)}">${esc(a.name)}</span>
              ${renderClassSelect(a.name, matchedRes ? matchedRes.id : '', aCls, a._instanceId, a.runner || '')}
            </div>
          </div>
          ${statusBadge}
        </div>
        <div class="sw-card-meta">
          ${swarmRunnerBadge(a.runner)}
          ${a.model ? `<span class="sw-model-pill" title="${esc(a.model)}">${esc(a.model)}</span>` : ''}
          ${acAcc ? `<span class="d-meta-pill" title="Compte Zcode : ${esc(acAcc)}">${esc(acAcc)}</span>` : ''}
          ${acRun ? '<span class="tag sw-idle" title="Fen&ecirc;tre Zcode ouverte">fen&ecirc;tre ON</span>' : ''}
          ${promptKb ? `<span class="d-meta-pill" title="Taille du prompt (~${esc(swarmFmtTokens(promptTok))} tokens)">${esc(promptKb)}${promptTok ? ' · ~' + esc(swarmFmtTokens(promptTok)) + ' tok' : ''}</span>` : ''}
          ${mcpCount ? `<span class="d-meta-pill" title="${esc(a.mcpServers.join(', '))}">${esc(String(mcpCount))} MCP</span>` : ''}
          ${a.hasSession ? `<span class="tag sw-idle" title="${esc(a.sessionId || 'session active')}">session</span>` : ''}
          ${a.running && isRes ? '<span class="tag sw-busy">running</span>' : ''}
          ${swarmBuildBadges(a.name, a._instanceId, matchedRes ? (swarmResidentLive[matchedRes.id] || matchedRes.status || {}) : {}, matchedRes && matchedRes.version)}
          ${resUrl ? `<span class="srow-pill">${esc(resUrl.replace(/^https?:\/\//, ''))}</span>` : ''}
        </div>
        ${a.warning ? `<div class="sw-card-err">${esc(a.warning)}</div>` : ''}
        <div class="sw-card-acts">
          ${a.runner === 'autoclaw'
            ? (acRun
                ? `<button type="button" class="danger" data-act="swarm-ac-stop" data-profile="${esc(a.name)}">${ic('stop')} Fermer fen&ecirc;tre</button>`
                : `<button type="button" class="primary" data-act="swarm-ac-launch" data-profile="${esc(a.name)}">${ic('external')} Fen&ecirc;tre Zcode</button>`)
            : (isRes
                ? `<button type="button" class="danger" data-act="swarm-agent-stop" data-inst="${esc(a._instanceId)}" data-name="${esc(a.name)}" data-runner="${esc(a.runner || '')}">${ic('stop')} Stopper</button>`
                : `<button type="button" class="primary" data-act="swarm-agent-start" data-inst="${esc(a._instanceId)}" data-name="${esc(a.name)}" data-runner="${esc(a.runner || '')}">${ic('play')} D&eacute;marrer</button>`)}
          ${unfollowedUrl ? `<button type="button" class="primary" data-act="swarm-follow-url" data-url="${esc(unfollowedUrl)}" data-name="${esc(a.name)}" data-inst="${esc(a._instanceId)}">Suivre</button>` : ''}
          <button type="button" data-act="swarm-open-console" data-target="${esc(consoleTgt)}" data-agent="${esc(a.name)}" data-inst="${esc(a._instanceId)}">${ic('terminal')} Console</button>
          <button type="button" data-act="swarm-inspect-agent" data-inst="${esc(a._instanceId)}" data-name="${esc(a.name)}" data-runner="${esc(a.runner || '')}">${ic('gear')} G&eacute;rer</button>
          <button type="button" class="danger sw-btn-del" data-act="swarm-agent-delete" data-inst="${esc(a._instanceId)}" data-name="${esc(a.name)}" data-runner="${esc(a.runner || '')}" aria-label="Supprimer ${esc(a.name)}" title="Supprimer l'agent">${ic('trash')}</button>
        </div>
      </div>`;
    }
    cardsHtml += '</div>';
  }

  const countText = hasActiveFilter
    ? `${filtered.length} / ${instAgents.length}`
    : (instAgents.length !== agents.length
        ? `${filtered.length} / ${agents.length} agents`
        : `${filtered.length} agent${filtered.length > 1 ? 's' : ''}`);

  return `${createHtml}
    <div class="sw-filter-bar">
      <div class="sw-toolbar">
        <div class="sw-search-wrap">
          ${ic('search')}
          <input id="swAgentSearch" placeholder="Rechercher un agent (nom, runner, mod&egrave;le)&hellip;" value="${esc(swarmSearch)}" data-act="swarm-filter-change" aria-label="Rechercher un agent">
        </div>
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
      </div>
      <div class="sw-filter-meta">
        <span class="sw-count-pill">${esc(countText)}</span>
        ${hasActiveFilter ? `<button type="button" data-act="swarm-filter-reset">R&eacute;initialiser</button>` : ''}
        ${swarmCreateOpen ? `<button type="button" data-act="swarm-toggle-create">Fermer le studio</button>` : ''}
      </div>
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

function swarmSanitizeMcpKey(raw) {
  return String(raw || '')
    .trim()
    .toLowerCase()
    .replace(/[^a-z0-9_-]+/g, '-')
    .replace(/^-+|-+$/g, '') || 'agent';
}

function swarmResolveAgentMcpUrl(ag, matchedRes, currentInstId) {
  const sameInst = Boolean(currentInstId && ag && ag._instanceId === currentInstId);
  const directUrl = String((ag && ag.resident && ag.resident.url) || '').trim();
  const resUrl = String((matchedRes && matchedRes.url) || '').trim();
  if (sameInst) {
    return directUrl || resUrl;
  }
  const targetScope = ag && ag._instanceId ? swarmInstHostScope(ag._instanceId) : '';
  const isLoop = h => !h || h === '127.0.0.1' || h === 'localhost' || h === '::1';
  if (directUrl) {
    try {
      const u = new URL(directUrl);
      if (isLoop(u.hostname.toLowerCase()) && targetScope && !isLoop(targetScope)) {
        u.hostname = targetScope.includes(':') ? '[' + targetScope + ']' : targetScope;
        return u.toString();
      }
    } catch (_) {}
    return directUrl;
  }
  return resUrl;
}

function swarmAgentMcpCandidates() {
  const selfName = (swarmCfgAgent || '').trim().toLowerCase();
  const curInstId = swarmSelectedInst || '';
  const out = [];
  const seen = new Set();

  for (const a of swarmAllAgents()) {
    const nm = String(a.name || '').trim();
    if (!nm) continue;
    const low = nm.toLowerCase();
    if (low === selfName && (!curInstId || a._instanceId === curInstId)) continue;
    const matchedRes = swarmFindResidentFor(nm, a._instanceId);
    const url = swarmResolveAgentMcpUrl(a, matchedRes, curInstId);
    const sameInst = Boolean(curInstId && a._instanceId === curInstId);
    const isUp = Boolean((a.resident && a.resident.url) || (matchedRes && matchedRes.state === 'UP'));
    const dedup = (a._instanceId || '') + '::' + low;
    if (seen.has(dedup)) continue;
    seen.add(dedup);
    out.push({
      name: nm,
      key: swarmSanitizeMcpKey(nm),
      runner: a.runner || '',
      instId: a._instanceId || '',
      instLabel: a._instanceLabel || a._instanceId || '',
      sameInst,
      url,
      isUp,
      toolsCount: (matchedRes && matchedRes.tools_count != null) ? matchedRes.tools_count : null,
    });
  }

  for (const r of ((swarmData && swarmData.residents) || [])) {
    const nm = String(r.agent || (r.label || '').replace(/^swarm-/i, '') || '').trim();
    if (!nm) continue;
    const low = nm.toLowerCase();
    if (low === selfName) continue;
    if (out.some(x => x.name.toLowerCase() === low)) continue;
    out.push({
      name: nm,
      key: swarmSanitizeMcpKey(nm),
      runner: (r.status && r.status.runner) || '',
      instId: '',
      instLabel: '',
      sameInst: false,
      url: String(r.url || '').trim(),
      isUp: r.state === 'UP',
      toolsCount: r.tools_count != null ? r.tools_count : null,
    });
  }

  return out.sort((a, b) => {
    const rankA = (a.sameInst && a.url ? 0 : (a.url ? 1 : (a.sameInst ? 2 : 3)));
    const rankB = (b.sameInst && b.url ? 0 : (b.url ? 1 : (b.sameInst ? 2 : 3)));
    if (rankA !== rankB) return rankA - rankB;
    return a.name.localeCompare(b.name, 'fr', {sensitivity: 'base'});
  });
}

function swarmMcpCandidates() {
  const selfName = (swarmCfgAgent || '').toLowerCase();
  const raw = (state && Array.isArray(state.servers))
    ? state.servers.filter(s => s.swarm_kind !== 'instance' && (s.swarm_agent || '').toLowerCase() !== selfName)
    : ((swarmData && swarmData.mcp_targets) || []).filter(t => t.swarm_kind !== 'instance' && (t.label || '').toLowerCase() !== 'swarm-' + selfName);
  const eligible = raw.filter(s => {
    const hasHybrid = Boolean((typeof hybridUrl === 'function' && hybridUrl(s)) || s.hybrid_path);
    const hasUrl = Boolean(s.url || (s.transport === 'http' && s.transport_info && s.transport_info.port));
    return hasHybrid || hasUrl;
  });
  return eligible.slice().sort((a, b) => {
    const upA = a.state === 'UP' ? 0 : 1;
    const upB = b.state === 'UP' ? 0 : 1;
    if (upA !== upB) return upA - upB;
    return String(a.label || a.id || '').localeCompare(String(b.label || b.id || ''), 'fr', {sensitivity: 'base'});
  });
}

function swarmEstimateTokens(text) {
  const str = String(text || '');
  if (!str) return 0;
  try {
    return Math.ceil(new TextEncoder().encode(str).length / 4);
  } catch (_) {
    return Math.ceil(str.length / 4);
  }
}

function swarmFmtTokens(n) {
  const num = Number(n);
  if (!Number.isFinite(num) || num < 0) return '0';
  return Math.round(num).toLocaleString('fr-FR');
}

function swarmFmtBytes(b) {
  const n = Number(b || 0);
  if (!Number.isFinite(n) || n <= 0) return '0 o';
  if (n >= 1024) return (n / 1024).toFixed(1) + ' Ko';
  return n + ' o';
}

function swarmUnquoteYamlVal(raw) {
  let v = String(raw || '').trim();
  if (!v) return '';
  if ((v.startsWith('"') && v.endsWith('"')) || (v.startsWith("'") && v.endsWith("'"))) {
    return v.slice(1, -1);
  }
  const hashIdx = v.indexOf(' #');
  if (hashIdx >= 0) v = v.slice(0, hashIdx).trim();
  return v.replace(/^['"]|['"]$/g, '');
}

function swarmParseHermesYamlSection(yaml, sectionName) {
  const out = {};
  if (typeof yaml !== 'string' || !yaml) return out;
  let inSec = false;
  for (const line of yaml.split(/\r?\n/)) {
    const t = line.trim();
    if (!t || t.startsWith('#')) continue;
    if (!line.startsWith(' ') && !line.startsWith('\t')) {
      inSec = line.trimEnd() === sectionName + ':';
      continue;
    }
    if (!inSec) continue;
    const indent = line.length - line.trimStart().length;
    if (indent === 2) {
      const idx = t.indexOf(':');
      if (idx > 0) {
        const k = t.slice(0, idx).trim();
        const vRaw = t.slice(idx + 1).trim();
        if (vRaw) out[k] = swarmUnquoteYamlVal(vRaw);
      }
    }
  }
  return out;
}

function swarmFormatYamlScalar(val) {
  if (typeof val === 'boolean' || typeof val === 'number') return String(val);
  const s = String(val ?? '').trim();
  if (s === 'true' || s === 'false' || s === 'null' || /^-?\d+(?:\.\d+)?$/.test(s)) return s;
  return swarmYamlQuote(s);
}

function swarmUpdateHermesYamlSection(rawYaml, sectionName, patchObj) {
  const lines = String(rawYaml || '').split(/\r?\n/);
  const out = [];
  let inSec = false;
  let sawSec = false;
  const remaining = {};
  for (const [k, v] of Object.entries(patchObj || {})) {
    remaining[k] = v;
  }

  const flushRemaining = () => {
    for (const [k, v] of Object.entries(remaining)) {
      if (v !== null && v !== undefined && String(v).trim() !== '') {
        out.push(`  ${k}: ${swarmFormatYamlScalar(v)}`);
      }
      delete remaining[k];
    }
  };

  for (const line of lines) {
    const t = line.trim();
    const isTop = !line.startsWith(' ') && !line.startsWith('\t') && t !== '' && !t.startsWith('#');
    if (isTop) {
      if (inSec) {
        flushRemaining();
        inSec = false;
      }
      if (line.trimEnd() === sectionName + ':') {
        inSec = true;
        sawSec = true;
      }
      out.push(line);
      continue;
    }
    if (inSec) {
      const indent = line.length - line.trimStart().length;
      if (indent === 2 && t && !t.startsWith('#') && !t.startsWith('-')) {
        const idx = t.indexOf(':');
        if (idx > 0) {
          const k = t.slice(0, idx).trim();
          if (Object.prototype.hasOwnProperty.call(remaining, k)) {
            const v = remaining[k];
            delete remaining[k];
            if (v !== null && v !== undefined && String(v).trim() !== '') {
              out.push(`  ${k}: ${swarmFormatYamlScalar(v)}`);
            }
            continue;
          }
        }
      }
    }
    out.push(line);
  }
  if (inSec) {
    flushRemaining();
  }
  if (!sawSec) {
    const entries = Object.entries(remaining).filter(([, v]) => v !== null && v !== undefined && String(v).trim() !== '');
    if (entries.length) {
      const base = out.join('\n').trimEnd();
      const added = entries.map(([k, v]) => `  ${k}: ${swarmFormatYamlScalar(v)}`).join('\n');
      return (base ? base + '\n\n' : '') + `${sectionName}:\n${added}\n`;
    }
  }
  const joined = out.join('\n').trimEnd();
  return joined ? joined + '\n' : '';
}

function swarmParseHermesMcpServers(rawYaml) {
  const list = [];
  if (typeof rawYaml !== 'string' || !rawYaml) return list;
  let inMcp = false;
  let cur = null;
  let inArgsList = false;
  let inEnvMap = false;

  const pushCur = () => {
    if (!cur) return;
    list.push(cur);
    cur = null;
    inArgsList = false;
    inEnvMap = false;
  };

  for (const line of rawYaml.split(/\r?\n/)) {
    const t = line.trim();
    if (!t || t.startsWith('#')) continue;
    const isTop = !line.startsWith(' ') && !line.startsWith('\t');
    if (isTop) {
      if (inMcp) pushCur();
      inMcp = line.trimEnd() === 'mcp_servers:';
      continue;
    }
    if (!inMcp) continue;
    const indent = line.length - line.trimStart().length;
    if (indent === 2 && t.endsWith(':') && !t.startsWith('-')) {
      pushCur();
      cur = {key: t.slice(0, -1).trim(), transport: 'http', url: '', command: '', args: [], env: {}, enabled: true};
      continue;
    }
    if (!cur) continue;
    if (indent === 4) {
      inArgsList = false;
      inEnvMap = false;
      const idx = t.indexOf(':');
      if (idx < 0) continue;
      const k = t.slice(0, idx).trim();
      const vRaw = t.slice(idx + 1).trim();
      if (k === 'url') {
        cur.url = swarmUnquoteYamlVal(vRaw);
        cur.transport = 'http';
      } else if (k === 'command') {
        cur.command = swarmUnquoteYamlVal(vRaw);
        cur.transport = 'stdio';
      } else if (k === 'enabled') {
        cur.enabled = vRaw !== 'false';
      } else if (k === 'args') {
        if (!vRaw) {
          inArgsList = true;
        } else if (vRaw.startsWith('[') && vRaw.endsWith(']')) {
          try {
            const parsed = JSON.parse(vRaw.replace(/'/g, '"'));
            if (Array.isArray(parsed)) cur.args = parsed.map(String);
          } catch (_) {
            cur.args = vRaw.slice(1, -1).split(',').map(x => swarmUnquoteYamlVal(x)).filter(Boolean);
          }
        }
      } else if (k === 'env' && !vRaw) {
        inEnvMap = true;
      }
    } else if (indent >= 4 && inArgsList && t.startsWith('- ')) {
      cur.args.push(swarmUnquoteYamlVal(t.slice(2)));
    } else if (indent >= 6 && inEnvMap) {
      const idx = t.indexOf(':');
      if (idx > 0) {
        cur.env[t.slice(0, idx).trim()] = swarmUnquoteYamlVal(t.slice(idx + 1));
      }
    }
  }
  pushCur();
  return list;
}

function swarmHermesBlockFromSpec(key, spec) {
  if (!spec) return null;
  const lines = [];
  if (spec.command) {
    lines.push(`    command: ${swarmYamlQuote(spec.command)}`);
    const args = Array.isArray(spec.args) ? spec.args : [];
    if (args.length) {
      lines.push('    args:');
      for (const a of args) lines.push(`    - ${swarmYamlQuote(a)}`);
    }
  } else if (spec.url) {
    lines.push(`    url: ${swarmYamlQuote(spec.url)}`);
    lines.push('    enabled: true');
  } else {
    return null;
  }
  if (spec.env && typeof spec.env === 'object') {
    const envEntries = Object.entries(spec.env).filter(([k]) => String(k).trim());
    if (envEntries.length) {
      lines.push('    env:');
      for (const [ek, ev] of envEntries) {
        lines.push(`      ${ek}: ${swarmYamlQuote(ev)}`);
      }
    }
  }
  return {name: key, lines};
}

function swarmUpdateHermesMcpSingle(rawYaml, op, key, spec) {
  const managed = new Set([String(key || '').toLowerCase()]);
  const newBlocks = [];
  if (op === 'upsert') {
    const blk = swarmHermesBlockFromSpec(key, spec);
    if (blk) newBlocks.push(blk);
  }
  return swarmUpdateHermesMcpYaml(rawYaml, managed, newBlocks);
}

function swarmBuildMccMcpSpec(s) {
  if (!s) return null;
  const bCmd = (state && state.bridge_command) || 'mcp-control';
  const hUrl = (typeof hybridUrl === 'function' && hybridUrl(s)) || (s.hybrid_path ? window.location.origin + s.hybrid_path : '');
  const key = hUrl ? String(s.id || s.label) : (typeof srvName === 'function' ? srvName(s) : String(s.id || s.label || 'serveur'));
  if (hUrl) {
    return {
      key,
      modeTag: 'HYBRIDE',
      endpoint: hUrl,
      jsonSpec: {command: bCmd, args: ['bridge', '--url', hUrl]},
      hermesSpec: {command: bCmd, args: ['bridge', '--url', hUrl]},
    };
  }
  const url = (typeof srvUrl === 'function' && s.transport === 'http' && s.transport_info ? srvUrl(s) : '') || s.url || '';
  if (!url) return null;
  return {
    key,
    modeTag: 'HTTP',
    endpoint: url,
    jsonSpec: {type: 'http', url},
    hermesSpec: {url},
  };
}

function swarmGatewayMcpUrl() {
  return window.location.origin + '/mcp';
}

function swarmParseMcpEntries(filesMap, runner) {
  const rawList = [];
  if (runner === 'hermes') {
    for (const item of swarmParseHermesMcpServers(filesMap && filesMap['settings.json'])) {
      rawList.push(item);
    }
  }
  if (filesMap && filesMap['.mcp.json'] != null) {
    try {
      const raw = filesMap['.mcp.json'];
      const parsed = typeof raw === 'string' ? JSON.parse(raw) : raw;
      const map = (parsed && (parsed.mcpServers || parsed.servers)) || {};
      for (const [k, v] of Object.entries(map)) {
        if (!v || typeof v !== 'object') continue;
        if (rawList.some(x => x.key.toLowerCase() === k.toLowerCase())) continue;
        const url = v.url ? String(v.url) : '';
        const command = v.command ? String(v.command) : '';
        const args = Array.isArray(v.args) ? v.args.map(String) : [];
        rawList.push({
          key: k,
          transport: command ? 'stdio' : 'http',
          url,
          command,
          args,
          env: (v.env && typeof v.env === 'object') ? v.env : {},
          enabled: v.enabled !== false,
        });
      }
    } catch (_) {}
  }

  const cands = swarmMcpCandidates();
  const swarmAgents = swarmAgentMcpCandidates();
  const gwUrl = swarmGatewayMcpUrl();
  return rawList.map(item => {
    const kl = item.key.toLowerCase();
    const argsStr = (item.args || []).join(' ');
    const isBridge = item.command && item.args && item.args.includes('bridge') && argsStr.includes('/mcp/s/');
    const isGateway = (item.url && item.url === gwUrl) || kl === 'mcp-control';
    let swarmAgent = null;
    let mccServer = null;
    if (!isGateway) {
      swarmAgent = swarmAgents.find(a =>
        a.key.toLowerCase() === kl
        || a.name.toLowerCase() === kl
        || ('swarm-' + a.name.toLowerCase()) === kl
        || (item.url && a.url && item.url === a.url)
      ) || null;
      mccServer = cands.find(s => {
        const sn = typeof srvName === 'function' ? srvName(s) : '';
        if (s.id && s.id.toLowerCase() === kl) return true;
        if (sn && sn.toLowerCase() === kl) return true;
        if (s.label && s.label.toLowerCase() === kl) return true;
        if (s.hybrid_path && argsStr.includes(s.hybrid_path)) return true;
        const u = (typeof srvUrl === 'function' && s.transport === 'http' && s.transport_info ? srvUrl(s) : '') || s.url || '';
        return Boolean(item.url && u && item.url === u);
      }) || null;
    }
    const modeTag = isBridge ? 'HYBRIDE' : (item.command ? 'STDIO' : 'HTTP');
    const endpoint = item.url || (item.command ? [item.command].concat(item.args || []).join(' ') : '');
    const source = isGateway ? 'gateway' : (swarmAgent ? 'swarm' : (mccServer ? 'mcc' : 'custom'));
    return Object.assign({}, item, {modeTag, endpoint, source, mccServer, swarmAgent});
  });
}

function swarmParseSkillHeadings(skillMd) {
  const out = [];
  if (typeof skillMd !== 'string' || !skillMd.trim()) return out;
  const fm = skillMd.match(/^---\s*\r?\n([\s\S]*?)\r?\n---/);
  if (fm) {
    const nm = fm[1].match(/^name:\s*(.+)$/m);
    if (nm) out.push(swarmUnquoteYamlVal(nm[1]));
  }
  for (const line of skillMd.split(/\r?\n/)) {
    const m = line.match(/^#{1,3}\s+(.+)$/);
    if (m) {
      const title = m[1].trim();
      if (title && !out.includes(title)) out.push(title);
    }
  }
  return out;
}

function swarmExtractAgentModel(filesMap, runner, agentObj, resStatus) {
  const files = filesMap || {};
  const promptText = String(files['prompt.md'] || files['SOUL.md'] || '');
  const skillText = String(files['skill.md'] || files['SKILL.md'] || '');
  const promptBytes = promptText ? new TextEncoder().encode(promptText).length : (agentObj && agentObj.promptBytes) || 0;
  const skillBytes = skillText ? new TextEncoder().encode(skillText).length : 0;
  const promptTokens = swarmEstimateTokens(promptText) || (promptBytes ? Math.ceil(promptBytes / 4) : 0);
  const skillTokens = swarmEstimateTokens(skillText);
  const skills = swarmParseSkillHeadings(skillText);

  let parsed = null;
  if (runner !== 'hermes' && typeof files['settings.json'] === 'string') {
    try { parsed = JSON.parse(files['settings.json']); } catch (_) {}
  }

  let model = (agentObj && agentObj.model) || '';
  let provider = '';
  let baseUrl = '';
  let contextLength = '';
  let maxOutput = '';
  let thinkingBudget = '';
  let compress = {enabled: null, threshold: '', thresholdTokens: '', targetRatio: '', protectLastN: '', summaryModel: '', pctOverride: ''};
  let hermesSkills = {};
  let envKeys = [];
  let schedule = null;
  let agyEffort = '';
  let ocVariant = '';
  let ocAgent = '';
  let ocFallbackModels = '';
  let ocAttach = '';
  let ocAutoApprove = true;
  let agyMode = '';
  let agyAccount = '';
  let agyAgent = '';
  let agyProject = '';
  let agyPrintTimeout = '';
  let agyAddDirs = '';
  let agySandbox = false;
  let agySkipPermissions = true;
  let agyDisableSlash = false;
  let agyRemoteAgent = false;
  let agyRemoteControl = false;
  let acMode = '';

  if (runner === 'hermes') {
    const rawYaml = String(files['settings.json'] || '');
    const mSec = swarmParseHermesYamlSection(rawYaml, 'model');
    const cSec = swarmParseHermesYamlSection(rawYaml, 'compression');
    const auxSec = swarmParseHermesYamlSection(rawYaml, 'auxiliary');
    hermesSkills = swarmParseHermesYamlSection(rawYaml, 'skills');
    model = mSec.default || model;
    provider = mSec.provider || '';
    baseUrl = mSec.base_url || '';
    contextLength = mSec.context_length || '';
    maxOutput = mSec.max_tokens || '';
    compress = {
      enabled: cSec.enabled !== undefined ? cSec.enabled !== 'false' : true,
      threshold: cSec.threshold || '0.50',
      thresholdTokens: cSec.threshold_tokens || '',
      targetRatio: cSec.target_ratio || '0.20',
      protectLastN: cSec.protect_last_n || '20',
      summaryModel: cSec.summary_model || auxSec.compression || '',
      pctOverride: '',
    };
    const rawEnv = String(files['.env'] || '');
    for (const line of rawEnv.split(/\r?\n/)) {
      const t = line.trim();
      if (!t || t.startsWith('#')) continue;
      const idx = t.indexOf('=');
      if (idx > 0) envKeys.push({key: t.slice(0, idx).trim(), masked: true});
    }
  } else {
    const env = (parsed && typeof parsed.env === 'object' && parsed.env) ? parsed.env : {};
    model = (env.ANTHROPIC_MODEL || (parsed && parsed.model) || model || '');
    maxOutput = String(env.CLAUDE_CODE_MAX_OUTPUT_TOKENS || (parsed && (parsed.maxTokens || parsed.max_tokens)) || '');
    thinkingBudget = String(env.MAX_THINKING_TOKENS || '');
    contextLength = String((parsed && (parsed.contextLength || parsed.context_length)) || '');
    agyEffort = String((parsed && parsed.effort) || env.AGY_EFFORT || '');
    agyMode = String((parsed && parsed.mode) || env.AGY_MODE || '');
    agyAccount = String((parsed && parsed.account) || env.AGY_ACCOUNT || '');
    agyAgent = String((parsed && parsed.agyAgent) || env.AGY_AGENT || '');
    agyProject = String((parsed && parsed.project) || env.AGY_PROJECT || '');
    agyPrintTimeout = String((parsed && parsed.printTimeout) || env.AGY_PRINT_TIMEOUT || '');
    agyAddDirs = Array.isArray(parsed && parsed.addDirs)
      ? parsed.addDirs.join(', ')
      : String(env.AGY_ADD_DIRS || '');
    const agyBool = (topVal, envVal, defVal) => {
      if (typeof topVal === 'boolean') return topVal;
      const s = String(envVal ?? '').trim().toLowerCase();
      if (s === '1' || s === 'true' || s === 'yes' || s === 'on') return true;
      if (s === '0' || s === 'false' || s === 'no' || s === 'off') return false;
      return defVal;
    };
    agySandbox = agyBool(parsed && parsed.sandbox, env.AGY_SANDBOX, false);
    agySkipPermissions = agyBool(parsed && parsed.skipPermissions, env.AGY_SKIP_PERMISSIONS, true);
    agyDisableSlash = agyBool(parsed && parsed.disableSlashCommands, env.AGY_DISABLE_SLASH_COMMANDS, false);
    agyRemoteAgent = agyBool(parsed && parsed.remoteAgent, env.AGY_REMOTE_AGENT, false);
    agyRemoteControl = agyBool(parsed && parsed.remoteControl, env.AGY_REMOTE_CONTROL, false);
    ocVariant = String((parsed && parsed.variant) || env.OPENCODE_VARIANT || '');
    ocAgent = String((parsed && parsed.opencodeAgent) || env.OPENCODE_AGENT || '');
    ocFallbackModels = Array.isArray(parsed && parsed.fallbackModels)
      ? parsed.fallbackModels.join(', ')
      : String(env.OPENCODE_FALLBACK_MODELS || '');
    ocAttach = String((parsed && parsed.attach) || env.OPENCODE_ATTACH || '');
    ocAutoApprove = agyBool(parsed && parsed.autoApprove, env.OPENCODE_AUTO_APPROVE, true);
    acMode = String((parsed && parsed.mode) || '');
    schedule = parsed && typeof parsed.schedule === 'object' ? parsed.schedule : null;
    if (runner === 'claude') {
      const disabled = String(env.DISABLE_AUTO_COMPACT || '').toLowerCase();
      const rawPct = String(env.CLAUDE_AUTOCOMPACT_PCT_OVERRIDE || '').trim();
      const pctNum = rawPct && Number.isFinite(Number(rawPct)) ? Number(rawPct) : 50;
      const clampedFrac = Math.min(0.95, Math.max(0.05, pctNum / 100));
      compress = {
        enabled: !(disabled === '1' || disabled === 'true'),
        threshold: clampedFrac.toFixed(2),
        thresholdTokens: '',
        targetRatio: '',
        protectLastN: '',
        summaryModel: '',
        pctOverride: String(Math.round(clampedFrac * 100)),
      };
    } else {
      const cObj = (parsed && typeof parsed.compression === 'object' && parsed.compression) ? parsed.compression : {};
      compress = {
        enabled: cObj.enabled !== undefined ? Boolean(cObj.enabled) : true,
        threshold: cObj.threshold != null && String(cObj.threshold).trim() !== '' ? String(cObj.threshold) : '0.50',
        thresholdTokens: '',
        targetRatio: '',
        protectLastN: '',
        summaryModel: '',
        pctOverride: '',
      };
    }
    for (const [k, v] of Object.entries(env)) {
      envKeys.push({key: k, masked: v === '***'});
    }
  }

  const st = resStatus || {};
  const liveTokens = (st.tokens && typeof st.tokens === 'object')
    ? st.tokens
    : ((st.usage && typeof st.usage === 'object') ? st.usage : null);
  const mcpList = swarmParseMcpEntries(files, runner);

  return {
    runner: runner || 'claude',
    model,
    provider,
    baseUrl,
    agyEffort,
    agyMode,
    agyAccount,
    agyAgent,
    agyProject,
    agyPrintTimeout,
    agyAddDirs,
    agySandbox,
    agySkipPermissions,
    agyDisableSlash,
    agyRemoteAgent,
    agyRemoteControl,
    ocVariant,
    ocAgent,
    ocFallbackModels,
    ocAttach,
    ocAutoApprove,
    acMode,
    promptText,
    skillText,
    promptBytes,
    skillBytes,
    promptTokens,
    skillTokens,
    skills,
    hermesSkills,
    contextLength,
    maxOutput,
    thinkingBudget,
    liveTokens,
    compress,
    envKeys,
    schedule,
    mcpList,
  };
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
  if (runner === 'antigravity') return ['prompt.md', 'settings.json', 'skill.md'].includes(file);
  if (runner === 'opencode' || runner === 'grokbot') return ['prompt.md', 'settings.json', 'skill.md', '.mcp.json'].includes(file);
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
  const curEffort = (parsed && (parsed.effort || (parsed.env && parsed.env.AGY_EFFORT))) || '';
  const curMode = (parsed && (parsed.mode || (parsed.env && parsed.env.AGY_MODE))) || '';
  const curAccount = (parsed && (parsed.account || (parsed.env && parsed.env.AGY_ACCOUNT))) || '';
  const curAcMode = (parsed && parsed.mode) || 'yolo';
  const acProf = activeRunner === 'autoclaw' ? swarmAutoclawProfileFor(swarmCfgAgent) : null;
  const acRun = swarmAutoclawIsRunning(acProf);
  const quickModels = activeRunner === 'antigravity'
    ? swarmAntigravityModels().map(m => m.id)
    : (activeRunner === 'autoclaw'
        ? swarmAutoclawModels().map(m => m.id)
        : (activeRunner === 'opencode'
            ? swarmOpencodeModels().slice().sort((a, b) => Number(Boolean(b.free)) - Number(Boolean(a.free))).map(m => m.id)
            : (activeRunner === 'hermes'
                ? swarmHermesModels()
                : ['sonnet', 'opus', 'haiku'])));
  const quickModelDatalist = `<datalist id="swQuickModelPresets">${quickModels.map(m => `<option value="${esc(m)}"></option>`).join('')}</datalist>`;
  const agyQuickRow = activeRunner === 'antigravity'
    ? `<div class="sw-quick-agy">
        <select id="swQuickAgyEffort" aria-label="Effort Antigravity">
          <option value=""${!curEffort ? ' selected' : ''}>Effort : d&eacute;faut</option>
          ${['low', 'medium', 'high', 'xhigh', 'max'].map(lv => `<option value="${lv}"${curEffort === lv ? ' selected' : ''}>effort : ${lv}</option>`).join('')}
        </select>
        <select id="swQuickAgyMode" aria-label="Mode Antigravity">
          <option value=""${!curMode ? ' selected' : ''}>Mode : d&eacute;faut</option>
          ${SWARM_AGY_MODES.map(([id, lbl]) => `<option value="${esc(id)}"${curMode === id ? ' selected' : ''}>mode : ${esc(lbl)}</option>`).join('')}
        </select>
        <input id="swQuickAgyAccount" aria-label="Compte AGY_ACCOUNT" placeholder="Compte AGY_ACCOUNT (opt.)" value="${esc(curAccount)}">
        <button type="button" data-act="swarm-cfg-set-agy-profile">Appliquer profil agy</button>
      </div>`
    : '';
  const curOcVariant = (parsed && (parsed.variant || (parsed.env && parsed.env.OPENCODE_VARIANT))) || '';
  const curOcAgent = (parsed && (parsed.opencodeAgent || (parsed.env && parsed.env.OPENCODE_AGENT))) || '';
  const curOcFallback = Array.isArray(parsed && parsed.fallbackModels)
    ? parsed.fallbackModels.join(', ')
    : ((parsed && parsed.env && parsed.env.OPENCODE_FALLBACK_MODELS) || '');
  const ocQuickRow = activeRunner === 'opencode'
    ? `<div class="sw-quick-agy">
        <select id="swQuickOcVariant" aria-label="Variante OpenCode">
          <option value=""${!curOcVariant ? ' selected' : ''}>Variante : d&eacute;faut</option>
          ${['minimal', 'low', 'medium', 'high', 'max', 'xhigh'].map(lv => `<option value="${lv}"${curOcVariant === lv ? ' selected' : ''}>variant : ${lv}</option>`).join('')}
        </select>
        <input id="swQuickOcAgent" aria-label="Agent OpenCode" placeholder="Agent OpenCode (build/plan)" value="${esc(curOcAgent)}">
        <input id="swQuickOcFallback" aria-label="Fallback models" placeholder="Fallback models (virgules)" value="${esc(curOcFallback)}">
        <button type="button" data-act="swarm-cfg-set-opencode-profile">Appliquer profil OpenCode</button>
      </div>`
    : '';
  const acQuickRow = activeRunner === 'autoclaw'
    ? `<div class="sw-quick-ac">
        <select id="swQuickAcMode" aria-label="Mode de permission Zcode">
          ${SWARM_AUTOCLAW_MODES.map(([id, lbl]) => `<option value="${esc(id)}"${curAcMode === id ? ' selected' : ''}>mode : ${esc(lbl)}</option>`).join('')}
        </select>
        <button type="button" data-act="swarm-cfg-set-ac-mode">Appliquer mode</button>
        ${acRun
          ? `<button type="button" class="danger" data-act="swarm-ac-stop" data-profile="${esc(swarmCfgAgent)}">${ic('stop')} Fermer fen&ecirc;tre</button>`
          : `<button type="button" data-act="swarm-ac-launch" data-profile="${esc(swarmCfgAgent)}">${ic('external')} Ouvrir fen&ecirc;tre</button>`}
      </div>`
    : '';
  const schedRow = activeRunner !== 'hermes'
    ? `<div class="sw-quick-sched">
        <input id="swQuickSchedEvery" aria-label="Cycle" placeholder="Cycle (5m, 1h)" value="${esc((sched && sched.every) || '')}">
        <input id="swQuickSchedWin" aria-label="Fen&ecirc;tre 09:00-18:00" placeholder="Fen&ecirc;tre 09:00-18:00" value="${esc((sched && sched.window) || '')}">
        <input id="swQuickSchedPrompt" aria-label="Prompt planifi&eacute;" placeholder="Prompt planifi&eacute; (from: schedule)&hellip;" value="${esc((sched && sched.prompt) || '')}">
        <button type="button" data-act="swarm-cfg-set-sched">Planifier</button>
        ${sched ? '<button type="button" class="danger" data-act="swarm-cfg-clr-sched">Retirer</button>' : '<span></span>'}
      </div>`
    : '';
  return `<div class="sw-quick-cfg">
    ${quickModelDatalist}
    <div class="sw-logs-head"><span>Param&egrave;tres rapides (${esc(activeRunner)})</span></div>
    <div class="sw-quick-row">
      <input id="swQuickModel" aria-label="Mod&egrave;le IA" list="swQuickModelPresets" placeholder="Mod&egrave;le IA (ex. ${esc(quickModels.slice(0, 2).join(', '))})" value="${esc(curModel)}">
      <button type="button" data-act="swarm-cfg-set-model">Appliquer mod&egrave;le</button>
    </div>
    ${agyQuickRow}
    ${ocQuickRow}
    ${acQuickRow}
    <div class="sw-quick-env">
      <input id="swQuickEnvK" aria-label="Cl&eacute; ENV" placeholder="Cl&eacute; ENV (ex. DISCORD_BOT_TOKEN)">
      <input id="swQuickEnvV" aria-label="Valeur secr&egrave;te" type="password" placeholder="Valeur secr&egrave;te (jamais lue en clair)">
      <button type="button" data-act="swarm-cfg-set-env">Poser ENV</button>
    </div>
    ${schedRow}
  </div>`;
}

function renderSwarmMcpSection(filesMap, activeRunner, isReadOnly) {
  if (!swarmCfgAgent) return '';
  if (activeRunner === 'antigravity') {
    return `<div class="sw-mcp-mgr">
      <div class="sw-empty">Le harnais <b>Antigravity (agy)</b> g&egrave;re les serveurs MCP au niveau global du CLI plutôt que par agent dans <code>.mcp.json</code>.</div>
    </div>`;
  }
  if (activeRunner === 'autoclaw') {
    return `<div class="sw-mcp-mgr">
      <div class="sw-empty">Le harnais <b>Zcode</b> repose sur les fichiers <code>prompt.md</code> et <code>settings.json</code> de <code>.autoclaw/</code> ; les outils MCP s'ex&eacute;cutent via le profil Zcode et l'instance Swarm-control.</div>
    </div>`;
  }

  const configured = swarmParseMcpEntries(filesMap, activeRunner);
  const swarmAgents = swarmAgentMcpCandidates();
  const candidates = swarmMcpCandidates();
  const q = (swarmMcpSearch || '').trim().toLowerCase();
  const filteredCands = q
    ? candidates.filter(c => (String(c.label || '') + ' ' + String(c.id || '') + ' ' + String(c.server_name || '')).toLowerCase().includes(q))
    : candidates;

  const configuredKeys = new Set(configured.map(c => c.key.toLowerCase()));
  const gwUrl = swarmGatewayMcpUrl();
  const gwActive = configured.some(c => c.source === 'gateway' || c.key.toLowerCase() === 'mcp-control' || c.url === gwUrl);

  const configuredHtml = configured.length
    ? `<div class="sw-mcp-rows">${configured.map(item => {
        const srcBadge = item.source === 'gateway'
          ? '<span class="tag swarm">Passerelle MCC</span>'
          : (item.source === 'swarm'
              ? '<span class="tag sw-a2a">Swarm A2A</span>'
              : (item.mccServer
                  ? `<span class="tag swarm-res"><span class="dot ${esc(item.mccServer.state || 'DOWN')}"></span> MCP Control</span>`
                  : '<span class="d-meta-pill">Personnalis&eacute;</span>'));
        const ep = item.endpoint || '(non sp&eacute;cifi&eacute;)';
        return `<div class="sw-mcp-row">
          <div class="sw-mcp-row-l">
            <div class="sw-mcp-row-info">
              <b>${esc(item.key)}</b>
              <span class="d-meta-pill">${esc(item.modeTag)}</span>
              ${srcBadge}
              ${item.enabled === false ? '<span class="tag sw-off">d&eacute;sactiv&eacute;</span>' : ''}
            </div>
            <div class="sw-mcp-row-ep" title="${esc(ep)}">${esc(ep)}</div>
          </div>
          <div class="sw-toolbar">
            <button type="button" class="danger" data-act="swarm-mcp-remove" data-key="${esc(item.key)}" ${isReadOnly ? 'disabled' : ''} title="Retirer ${esc(item.key)} de cet agent">${ic('trash')} Supprimer</button>
          </div>
        </div>`;
      }).join('')}</div>`
    : '<div class="sw-empty">Aucun serveur MCP configur&eacute; sur cet agent. Ajoutez-en depuis MCP Control ou manuellement ci-dessous.</div>';

  const multiInst = ((swarmData && swarmData.instances) || []).length > 1;
  const swarmAgentRowsHtml = swarmAgents.map(ag => {
    const existing = configured.find(c =>
      c.key.toLowerCase() === ag.key.toLowerCase()
      || c.key.toLowerCase() === ag.name.toLowerCase()
      || c.key.toLowerCase() === ('swarm-' + ag.name.toLowerCase())
      || (ag.url && c.url && c.url === ag.url)
    );
    const isAdded = Boolean(existing);
    const removeKey = existing ? existing.key : ag.key;
    const toolsN = ag.toolsCount != null ? `${ag.toolsCount} outils` : '';
    const ep = ag.url || 'R\u00e9sident OFF \u2014 d\u00e9marrer en r\u00e9sident pour obtenir son URL MCP';
    return `<div class="sw-mcp-row ${isAdded ? 'is-added' : ''}">
      <div class="sw-mcp-row-l">
        <div class="sw-mcp-row-info">
          <span class="dot ${ag.isUp ? 'UP' : 'DOWN'}"></span>
          <b>${esc(ag.name)}</b>
          <span class="tag sw-a2a">A2A</span>
          ${ag.runner ? `<span class="d-meta-pill">${esc(ag.runner)}</span>` : ''}
          ${multiInst && ag.instLabel ? `<span class="d-meta-pill">${esc(ag.instLabel)}</span>` : ''}
          ${toolsN ? `<span class="d-meta-pill">${esc(toolsN)}</span>` : ''}
          ${isAdded ? '<span class="tag sw-idle">Actif</span>' : ''}
        </div>
        <div class="sw-mcp-row-ep" title="${esc(ep)}">${esc(ep)}</div>
      </div>
      <div class="sw-toolbar">
        ${isAdded
          ? `<button type="button" class="danger" data-act="swarm-mcp-remove" data-key="${esc(removeKey)}" ${isReadOnly ? 'disabled' : ''}>Retirer</button>`
          : (ag.url
              ? `<button type="button" class="primary" data-act="swarm-mcp-add-agent" data-key="${esc(ag.key)}" data-url="${esc(ag.url)}" data-name="${esc(ag.name)}" ${isReadOnly ? 'disabled' : ''}>+ Ajouter</button>`
              : (ag.instId && ag.runner !== 'autoclaw'
                  ? `<button type="button" data-act="swarm-agent-start" data-inst="${esc(ag.instId)}" data-name="${esc(ag.name)}" data-runner="${esc(ag.runner || '')}" title="D\u00e9marrer cet agent en r\u00e9sident pour l\u2019ajouter comme serveur MCP">${ic('play')} D\u00e9marrer</button>`
                  : '<button type="button" disabled>R&eacute;sident OFF</button>'))}
      </div>
    </div>`;
  }).join('');

  const mccRowsHtml = filteredCands.map(t => {
    const spec = swarmBuildMccMcpSpec(t);
    if (!spec) return '';
    const sn = typeof srvName === 'function' ? srvName(t) : '';
    const agLow = t.swarm_agent ? String(t.swarm_agent).toLowerCase() : '';
    const existing = configured.find(c =>
      c.key.toLowerCase() === spec.key.toLowerCase()
      || (t.id && c.key.toLowerCase() === String(t.id).toLowerCase())
      || (sn && c.key.toLowerCase() === sn.toLowerCase())
      || (agLow && c.key.toLowerCase() === agLow)
      || (t.hybrid_path && c.endpoint.includes(t.hybrid_path))
    );
    const isAdded = Boolean(existing) || configuredKeys.has(spec.key.toLowerCase());
    const removeKey = existing ? existing.key : spec.key;
    const toolsN = t.tools_count != null ? `${t.tools_count} outils` : '';
    const kindBadge = t.swarm_kind === 'resident'
      ? '<span class="tag sw-a2a">A2A</span>'
      : `<span class="d-meta-pill">${esc(spec.modeTag)}</span>`;
    return `<div class="sw-mcp-row ${isAdded ? 'is-added' : ''}">
      <div class="sw-mcp-row-l">
        <div class="sw-mcp-row-info">
          <span class="dot ${esc(t.state || 'DOWN')}"></span>
          <b>${esc(t.label || t.id)}</b>
          ${kindBadge}
          ${toolsN ? `<span class="d-meta-pill">${esc(toolsN)}</span>` : ''}
          ${isAdded ? '<span class="tag sw-idle">Actif</span>' : ''}
        </div>
        <div class="sw-mcp-row-ep" title="${esc(spec.endpoint)}">${esc(spec.endpoint)}</div>
      </div>
      <div class="sw-toolbar">
        ${isAdded
          ? `<button type="button" class="danger" data-act="swarm-mcp-remove" data-key="${esc(removeKey)}" ${isReadOnly ? 'disabled' : ''}>Retirer</button>`
          : `<button type="button" class="primary" data-act="swarm-mcp-add-mcc" data-sid="${esc(t.id)}" ${isReadOnly ? 'disabled' : ''}>+ Ajouter</button>`}
      </div>
    </div>`;
  }).join('');

  const customFormHtml = swarmMcpCustomOpen ? `<div class="sw-mcp-custom-form">
    <div class="sw-studio-grid">
      <div class="sw-field">
        <label for="swMcpCustomName"><span>Identifiant du serveur</span><span class="sw-lbl-hint">cl&eacute; JSON/YAML</span></label>
        <input id="swMcpCustomName" placeholder="ex. github, postgres, mon-mcp" autocomplete="off">
      </div>
      <div class="sw-field">
        <label for="swMcpCustomType"><span>Transport</span></label>
        <select id="swMcpCustomType" data-act="swarm-mcp-custom-type">
          <option value="http"${swarmMcpCustomType === 'http' ? ' selected' : ''}>HTTP / Streamable</option>
          <option value="stdio"${swarmMcpCustomType === 'stdio' ? ' selected' : ''}>STDIO (commande locale)</option>
        </select>
      </div>
    </div>
    ${swarmMcpCustomType === 'stdio'
      ? `<div class="sw-studio-grid">
          <div class="sw-field">
            <label for="swMcpCustomCmd"><span>Commande</span></label>
            <input id="swMcpCustomCmd" placeholder="ex. npx, uvx, node, python">
          </div>
          <div class="sw-field">
            <label for="swMcpCustomArgs"><span>Arguments</span><span class="sw-lbl-hint">s&eacute;par&eacute;s par espaces</span></label>
            <input id="swMcpCustomArgs" placeholder="ex. -y @modelcontextprotocol/server-memory">
          </div>
        </div>
        <div class="sw-field">
          <label for="swMcpCustomEnv"><span>Variables d'environnement</span><span class="sw-lbl-hint">optionnel, une par ligne KEY=VAL</span></label>
          <textarea id="swMcpCustomEnv" placeholder="API_KEY=$MY_KEY"></textarea>
        </div>`
      : `<div class="sw-field">
          <label for="swMcpCustomUrl"><span>URL MCP HTTP(S)</span></label>
          <input id="swMcpCustomUrl" placeholder="ex. http://127.0.0.1:3100/mcp">
        </div>`}
    <div class="sw-toolbar">
      <button type="button" class="primary" data-act="swarm-mcp-add-custom" ${isReadOnly ? 'disabled' : ''}>${ic('check')} Ajouter le serveur MCP</button>
      <button type="button" data-act="swarm-mcp-custom-toggle">Annuler</button>
    </div>
  </div>` : '';

  return `<div class="sw-mcp-mgr">
    <div class="sw-mcp-section">
      <div class="sw-sec-head">
        <h2>Serveurs MCP configur&eacute;s <span class="sw-tab-badge">${esc(String(configured.length))}</span></h2>
        <span class="d-meta-pill">${activeRunner === 'hermes' ? 'config.yaml (mcp_servers)' : '.mcp.json (mcpServers)'}</span>
      </div>
      ${configuredHtml}
    </div>

    ${swarmAgents.length ? `<div class="sw-mcp-section">
      <div class="sw-sec-head">
        <h2>Agents MCP Swarm Control (A2A) <span class="sw-tab-badge">${esc(String(swarmAgents.length))}</span></h2>
        <span class="d-meta-pill">URL directe de l&rsquo;agent r&eacute;sident</span>
      </div>
      <div class="sw-mcp-rows">
        ${swarmAgentRowsHtml}
      </div>
    </div>` : ''}

    <div class="sw-mcp-section">
      <div class="sw-sec-head">
        <h2>Ajouter depuis MCP Control <span class="sw-tab-badge">${esc(String(candidates.length))}</span></h2>
        <div class="sw-mcp-search-bar">
          <input id="swMcpSearch" placeholder="Filtrer un serveur MCP Control&hellip;" value="${esc(swarmMcpSearch)}" data-act="swarm-mcp-search" aria-label="Filtrer les serveurs MCP Control">
        </div>
      </div>
      <div class="sw-mcp-rows">
        <div class="sw-mcp-row ${gwActive ? 'is-added' : ''}">
          <div class="sw-mcp-row-l">
            <div class="sw-mcp-row-info">
              <span class="dot UP"></span>
              <b>Passerelle MCP Control</b>
              <span class="tag swarm">GATEWAY</span>
              <span class="d-meta-pill">HTTP</span>
              ${gwActive ? '<span class="tag sw-idle">Actif</span>' : ''}
            </div>
            <div class="sw-mcp-row-ep" title="${esc(gwUrl)}">${esc(gwUrl)} &mdash; expose tous les serveurs MCP Control</div>
          </div>
          <div class="sw-toolbar">
            ${gwActive
              ? `<button type="button" class="danger" data-act="swarm-mcp-remove" data-key="mcp-control" ${isReadOnly ? 'disabled' : ''}>Retirer</button>`
              : `<button type="button" class="primary" data-act="swarm-mcp-add-gw" ${isReadOnly ? 'disabled' : ''}>+ Ajouter Passerelle</button>`}
          </div>
        </div>
        ${mccRowsHtml || '<div class="sw-empty">Aucun serveur MCP Control ne correspond &agrave; ce filtre.</div>'}
      </div>
    </div>

    <div class="sw-mcp-section">
      <div class="sw-sec-head">
        <h2>Serveur MCP personnalis&eacute;</h2>
        <button type="button" data-act="swarm-mcp-custom-toggle" ${isReadOnly ? 'disabled' : ''}>${swarmMcpCustomOpen ? 'Fermer' : '+ Ajouter un MCP personnalisé'}</button>
      </div>
      ${customFormHtml}
    </div>
  </div>`;
}

function renderSwarmAgentWorkspace(opts) {
  const o = opts || {};
  const agents = swarmAllAgents();
  const ress = (swarmData && swarmData.residents) || [];
  const insts = (swarmData && swarmData.instances) || [];
  const resServer = o.resServer || swarmFindResidentFor(o.agentName || swarmCfgAgent) || null;
  const resEntry = resServer ? (ress.find(r => r.id === resServer.id) || resServer) : null;
  const agName = o.agentName || swarmCfgAgent || (resServer && (resServer.swarm_agent || resServer.label)) || '';
  const cfgAg = agName
    ? (agents.find(a => (a.name || '').toLowerCase() === agName.toLowerCase() && (!swarmCfgRunner || a.runner === swarmCfgRunner))
        || agents.find(a => (a.name || '').toLowerCase() === agName.toLowerCase()))
    : null;
  const activeRunner = (swarmCfgData && swarmCfgData.runner) || o.runner || swarmCfgRunner || (cfgAg && cfgAg.runner) || 'claude';
  const filesMap = (swarmCfgData && swarmCfgData.files) || {};
  const isGlobalRo = Boolean(swarmCfgData && swarmCfgData.read_only);
  const st = (resServer && swarmResidentLive[resServer.id]) || (resEntry && resEntry.status) || {};
  const model = swarmExtractAgentModel(filesMap, activeRunner, cfgAg, st);
  const instId = o.instId || (cfgAg && cfgAg._instanceId) || swarmSelectedInst || '';
  const instObj = insts.find(i => i.id === instId) || null;

  const isResUp = Boolean((cfgAg && cfgAg.resident) || (resServer && resServer.state === 'UP'));
  const isBusy = Boolean((cfgAg && cfgAg.running) || st.state === 'busy');
  const agCls = (cfgAg && cfgAg.class) || st.class || (resServer && resServer.swarm_class) || '';
  const resUrl = (cfgAg && cfgAg.resident && cfgAg.resident.url) || (resServer && resServer.url) || '';
  const sameNameRunners = agents.filter(a => (a.name || '').toLowerCase() === agName.toLowerCase());

  const statusPill = isResUp
    ? `<span class="sw-status-pill ${isBusy ? 'is-busy' : 'is-live'}"><span class="sw-status-dot" aria-hidden="true"></span>${isBusy ? 'EN COURS' : 'R\u00c9SIDENT ON'}</span>`
    : (isBusy
        ? '<span class="sw-status-pill is-busy"><span class="sw-status-dot" aria-hidden="true"></span>EN COURS</span>'
        : '<span class="sw-status-pill is-idle"><span class="sw-status-dot" aria-hidden="true"></span>INACTIF</span>');

  const resServerId = (resServer && resServer.id) || '';
  const resEntryVersion = (resEntry && resEntry.version) || (resServer && resServer.version) || '';
  const consoleTgt = resServerId ? ('res:' + resServerId) : (instId ? ('inst:' + instId + ':' + agName) : '');
  const offlineInst = insts.find(i => i.state !== 'UP');

  const compSummary = model.compress.enabled === false
    ? 'OFF'
    : `ON (${Math.round(Number(model.compress.threshold || 0.5) * 100)}%)`;
  const compSub = activeRunner === 'hermes'
    ? `cible ${Math.round(Number(model.compress.targetRatio || 0.2) * 100)}% · prot\u00e8ge ${model.compress.protectLastN || '20'} msg`
    : (activeRunner === 'claude'
        ? (model.compress.enabled ? `CLAUDE_AUTOCOMPACT=${Math.round(Number(model.compress.threshold || 0.5) * 100)}%` : 'DISABLE_AUTO_COMPACT=1')
        : 'compression du contexte');

  const totalStaticTok = model.promptTokens + model.skillTokens;
  const tokBudgetVal = model.contextLength
    ? `${swarmFmtTokens(model.contextLength)} ctx`
    : (model.maxOutput ? `${swarmFmtTokens(model.maxOutput)} out` : `~${swarmFmtTokens(totalStaticTok)} tok`);
  const liveTokVal = model.liveTokens && (model.liveTokens.total || model.liveTokens.input)
    ? `live ${swarmFmtTokens(model.liveTokens.total || model.liveTokens.input)}`
    : `~${swarmFmtTokens(model.promptTokens)} prompt · ~${swarmFmtTokens(model.skillTokens)} skill`;

  const acProf = activeRunner === 'autoclaw' ? swarmAutoclawProfileFor(agName) : null;
  const acAcc = swarmAutoclawAccountLabel(acProf);
  const acRun = swarmAutoclawIsRunning(acProf);
  const quickModels = activeRunner === 'antigravity'
    ? swarmAntigravityModels().map(m => m.id)
    : (activeRunner === 'autoclaw'
        ? swarmAutoclawModels().map(m => m.id)
        : (activeRunner === 'opencode'
            ? swarmOpencodeModels().slice().sort((a, b) => Number(Boolean(b.free)) - Number(Boolean(a.free))).map(m => m.id)
            : (activeRunner === 'hermes'
                ? swarmHermesModels()
                : ['sonnet', 'opus', 'haiku'])));

  const runnerDesc = activeRunner === 'hermes'
    ? 'Profil ~/.hermes (SOUL.md, config.yaml, .env)'
    : (activeRunner === 'antigravity'
        ? 'Harnais agy CLI (prompt.md, settings.json, skill.md)'
        : (activeRunner === 'autoclaw'
            ? 'Harnais Zcode Z.AI (prompt.md, settings.json, moteur headless zcode + fen\u00eatre profil)'
            : (activeRunner === 'opencode'
                ? 'Harnais OpenCode CLI (prompt.md, settings.json, .mcp.json, skill.md, fallback anti-429)'
                : 'Harnais Claude Code (prompt.md, settings.json, .mcp.json, skill.md)')));

  // --- Onglet Moteur & Budget (Harnais, Modèle, Tokens, Compression, ENV) ---
  const modelPresetsHtml = quickModels.slice(0, (activeRunner === 'antigravity' || activeRunner === 'opencode') ? 8 : 6).map(m =>
    `<button type="button" class="sw-preset-chip ${model.model === m ? 'is-sel' : ''}" data-act="swarm-preset-model" data-model="${esc(m)}">${esc(m)}</button>`
  ).join('');

  const hermesProviderHtml = activeRunner === 'hermes' ? `<div class="sw-studio-grid">
      <div class="sw-field">
        <label for="swHermesProvider"><span>Fournisseur (provider)</span></label>
        <input id="swHermesProvider" placeholder="ex. openrouter, zai, anthropic, openai" value="${esc(model.provider)}">
      </div>
      <div class="sw-field">
        <label for="swHermesBaseUrl"><span>Endpoint (base_url)</span><span class="sw-lbl-hint">optionnel</span></label>
        <input id="swHermesBaseUrl" placeholder="ex. https://api.z.ai/api/paas/v4" value="${esc(model.baseUrl)}">
      </div>
    </div>
    <div><button type="button" data-act="swarm-cfg-set-provider" ${isGlobalRo ? 'disabled' : ''}>Enregistrer fournisseur</button></div>` : '';

  const ocDetailRow = activeRunner === 'opencode'
    ? `<div class="sw-quick-agy-wrap">
        <div class="sw-quick-agy">
          <select id="swQuickOcVariant" aria-label="Variante OpenCode">
            <option value=""${!model.ocVariant ? ' selected' : ''}>Variante : d&eacute;faut</option>
            ${['minimal', 'low', 'medium', 'high', 'max', 'xhigh'].map(lv => `<option value="${lv}"${model.ocVariant === lv ? ' selected' : ''}>variant : ${lv}</option>`).join('')}
          </select>
          <input id="swQuickOcAgent" aria-label="Agent OpenCode" placeholder="Agent OpenCode (--agent, ex. build)" value="${esc(model.ocAgent)}">
          <input id="swQuickOcAttach" aria-label="Serveur --attach" placeholder="Serveur --attach (opt.)" value="${esc(model.ocAttach)}">
          <button type="button" data-act="swarm-cfg-set-opencode-profile" ${isGlobalRo ? 'disabled' : ''}>Appliquer profil OpenCode</button>
        </div>
        <div class="sw-quick-agy-adv">
          <input id="swQuickOcFallback" aria-label="Mod&egrave;les fallback anti-429" placeholder="Mod&egrave;les fallback anti-429 (ex. opencode/kimi-k2.5-free, opencode/x-preview-f-free)" value="${esc(model.ocFallbackModels)}">
        </div>
        <div class="sw-agy-flags">
          <label class="sw-check"><input type="checkbox" id="swQuickOcAutoApprove"${model.ocAutoApprove !== false ? ' checked' : ''}><span>Auto-approuver les outils en mode headless (<code>permission: allow</code>)</span></label>
        </div>
      </div>`
    : '';
  const agyQuickRow = activeRunner === 'antigravity'
    ? `<div class="sw-quick-agy-wrap">
        <div class="sw-quick-agy">
          <select id="swQuickAgyEffort" aria-label="Effort Antigravity">
            <option value=""${!model.agyEffort ? ' selected' : ''}>Effort : d&eacute;faut</option>
            ${['low', 'medium', 'high', 'xhigh', 'max'].map(lv => `<option value="${lv}"${model.agyEffort === lv ? ' selected' : ''}>effort : ${lv}</option>`).join('')}
          </select>
          <select id="swQuickAgyMode" aria-label="Mode Antigravity">
            <option value=""${!model.agyMode ? ' selected' : ''}>Mode : d&eacute;faut</option>
            ${SWARM_AGY_MODES.map(([id, lbl]) => `<option value="${esc(id)}"${model.agyMode === id ? ' selected' : ''}>mode : ${esc(lbl)}</option>`).join('')}
          </select>
          <input id="swQuickAgyAccount" aria-label="Compte AGY_ACCOUNT" placeholder="Compte AGY_ACCOUNT (opt.)" value="${esc(model.agyAccount)}">
          <button type="button" data-act="swarm-cfg-set-agy-profile" ${isGlobalRo ? 'disabled' : ''}>Appliquer profil agy</button>
        </div>
        <div class="sw-quick-agy-adv">
          <input id="swQuickAgyProject" aria-label="Projet" placeholder="Projet (--project)" value="${esc(model.agyProject)}">
          <input id="swQuickAgyAgent" aria-label="Agent natif" placeholder="Agent natif (--agent)" value="${esc(model.agyAgent)}">
          <input id="swQuickAgyPrintTimeout" aria-label="Timeout tour" placeholder="Timeout tour (--print-timeout)" value="${esc(model.agyPrintTimeout)}">
          <input id="swQuickAgyAddDirs" aria-label="Dossiers" placeholder="Dossiers (--add-dir, virgules)" value="${esc(model.agyAddDirs)}">
        </div>
        <div class="sw-agy-flags">
          <label class="sw-agy-chk" for="swQuickAgySkipPerms"><input type="checkbox" id="swQuickAgySkipPerms"${model.agySkipPermissions ? ' checked' : ''}><span>Auto-approuver (<code>--dangerously-skip-permissions</code>)</span></label>
          <label class="sw-agy-chk" for="swQuickAgySandbox"><input type="checkbox" id="swQuickAgySandbox"${model.agySandbox ? ' checked' : ''}><span>Sandbox (<code>--sandbox</code>)</span></label>
          <label class="sw-agy-chk" for="swQuickAgyDisableSlash"><input type="checkbox" id="swQuickAgyDisableSlash"${model.agyDisableSlash ? ' checked' : ''}><span>Sans slash/skills (<code>--disable-slash-commands</code>)</span></label>
          <label class="sw-agy-chk" for="swQuickAgyRemoteAgent"><input type="checkbox" id="swQuickAgyRemoteAgent"${model.agyRemoteAgent ? ' checked' : ''}><span>Agent distant (<code>--remote-agent</code>)</span></label>
          <label class="sw-agy-chk" for="swQuickAgyRemoteControl"><input type="checkbox" id="swQuickAgyRemoteControl"${model.agyRemoteControl ? ' checked' : ''}><span>Remote control (<code>--remote-control</code>)</span></label>
        </div>
      </div>`
    : '';
  const acCurMode = model.acMode || 'yolo';
  const acQuickRow = activeRunner === 'autoclaw'
    ? `<div class="sw-quick-ac">
        <select id="swQuickAcMode" aria-label="Mode de permission Zcode">
          ${SWARM_AUTOCLAW_MODES.map(([id, lbl]) => `<option value="${esc(id)}"${acCurMode === id ? ' selected' : ''}>mode : ${esc(lbl)}</option>`).join('')}
        </select>
        <button type="button" data-act="swarm-cfg-set-ac-mode" ${isGlobalRo ? 'disabled' : ''}>Appliquer mode</button>
        ${acRun
          ? `<button type="button" class="danger" data-act="swarm-ac-stop" data-profile="${esc(agName)}">${ic('stop')} Fermer fen&ecirc;tre</button>`
          : `<button type="button" data-act="swarm-ac-launch" data-profile="${esc(agName)}">${ic('external')} Ouvrir fen&ecirc;tre</button>`}
      </div>`
    : '';

  const tokensCardBody = activeRunner === 'hermes'
    ? `<div class="sw-studio-grid">
        <div class="sw-field">
          <label for="swTokCtx"><span>Fen&ecirc;tre de contexte (<code>context_length</code>)</span></label>
          <input id="swTokCtx" type="number" min="4096" step="1024" placeholder="ex. 131072" value="${esc(model.contextLength)}">
        </div>
        <div class="sw-field">
          <label for="swTokMax"><span>Tokens max par r&eacute;ponse (<code>max_tokens</code>)</span></label>
          <input id="swTokMax" type="number" min="256" step="256" placeholder="ex. 8192" value="${esc(model.maxOutput)}">
        </div>
      </div>
      <div class="sw-preset-row">
        ${[65536, 131072, 200000, 262144].map(n => `<button type="button" class="sw-preset-chip" data-act="swarm-preset-tok" data-target="swTokCtx" data-val="${n}">${Math.round(n / 1024)}K ctx</button>`).join('')}
        ${[4096, 8192, 16384].map(n => `<button type="button" class="sw-preset-chip" data-act="swarm-preset-tok" data-target="swTokMax" data-val="${n}">${Math.round(n / 1024)}K out</button>`).join('')}
      </div>`
    : (activeRunner === 'claude'
        ? `<div class="sw-studio-grid">
            <div class="sw-field">
              <label for="swTokMax"><span>Max output tokens (<code>CLAUDE_CODE_MAX_OUTPUT_TOKENS</code>)</span></label>
              <input id="swTokMax" type="number" min="256" step="256" placeholder="ex. 16384" value="${esc(model.maxOutput)}">
            </div>
            <div class="sw-field">
              <label for="swTokThink"><span>Budget r&eacute;flexion (<code>MAX_THINKING_TOKENS</code>)</span></label>
              <input id="swTokThink" type="number" min="0" step="1024" placeholder="ex. 10240" value="${esc(model.thinkingBudget)}">
            </div>
          </div>
          <div class="sw-preset-row">
            ${[4096, 8192, 16384, 32768].map(n => `<button type="button" class="sw-preset-chip" data-act="swarm-preset-tok" data-target="swTokMax" data-val="${n}">${Math.round(n / 1024)}K out</button>`).join('')}
            ${[0, 8192, 16384, 32768].map(n => `<button type="button" class="sw-preset-chip" data-act="swarm-preset-tok" data-target="swTokThink" data-val="${n}">${n === 0 ? '0 think' : Math.round(n / 1024) + 'K think'}</button>`).join('')}
          </div>`
        : `<div class="sw-studio-grid">
            <div class="sw-field">
              <label for="swTokCtx"><span>Fen&ecirc;tre de contexte (<code>contextLength</code>)</span></label>
              <input id="swTokCtx" type="number" min="4096" step="1024" placeholder="ex. 128000" value="${esc(model.contextLength)}">
            </div>
            <div class="sw-field">
              <label for="swTokMax"><span>Tokens max sortie (<code>maxTokens</code>)</span></label>
              <input id="swTokMax" type="number" min="256" step="256" placeholder="ex. 8192" value="${esc(model.maxOutput)}">
            </div>
          </div>`);

  const compPresetsHtml = `<div class="sw-preset-row">
    ${['0.15', '0.30', '0.50', '0.70', '0.85'].map(v => `<button type="button" class="sw-preset-chip ${Number(model.compress.threshold || 0.5).toFixed(2) === v ? 'is-sel' : ''}" data-act="swarm-preset-tok" data-target="swCompThresh" data-val="${v}">${v === '0.50' ? '0.50 (d&eacute;faut)' : v}</button>`).join('')}
  </div>`;

  const compressCardBody = activeRunner === 'hermes'
    ? `<label class="sw-check"><input type="checkbox" id="swCompEnabled"${model.compress.enabled !== false ? ' checked' : ''}> Activer la compression automatique du contexte (<code>compression.enabled</code>)</label>
      <div class="sw-studio-grid">
        <div class="sw-field">
          <label for="swCompThresh"><span>Seuil d&eacute;clencheur (fraction)</span><span class="sw-lbl-hint">0.05 &ndash; 0.95 (d&eacute;faut 0.50)</span></label>
          <input id="swCompThresh" type="number" step="0.05" min="0.05" max="0.95" value="${esc(model.compress.threshold || '0.50')}">
        </div>
        <div class="sw-field">
          <label for="swCompRatio"><span>Ratio cible (<code>target_ratio</code>)</span></label>
          <input id="swCompRatio" type="number" step="0.05" min="0.05" max="0.8" value="${esc(model.compress.targetRatio)}">
        </div>
        <div class="sw-field">
          <label for="swCompProtect"><span>Messages r&eacute;cents prot&eacute;g&eacute;s</span></label>
          <input id="swCompProtect" type="number" min="1" max="200" value="${esc(model.compress.protectLastN)}">
        </div>
        <div class="sw-field">
          <label for="swCompThreshTok"><span>Plafond absolu tokens</span><span class="sw-lbl-hint">optionnel</span></label>
          <input id="swCompThreshTok" type="number" min="1024" step="1024" placeholder="auto" value="${esc(model.compress.thresholdTokens)}">
        </div>
      </div>
      ${compPresetsHtml}
      <div class="sw-field">
        <label for="swCompModel"><span>Mod&egrave;le auxiliaire de r&eacute;sum&eacute;</span><span class="sw-lbl-hint">optionnel</span></label>
        <input id="swCompModel" placeholder="mod&egrave;le par d&eacute;faut" value="${esc(model.compress.summaryModel)}">
      </div>`
    : (activeRunner === 'claude'
        ? `<label class="sw-check"><input type="checkbox" id="swCompEnabled"${model.compress.enabled !== false ? ' checked' : ''}> Activer l'auto-compaction Claude (<code>DISABLE_AUTO_COMPACT</code>)</label>
          <div class="sw-field">
            <label for="swCompThresh"><span>Seuil d&eacute;clencheur (<code>CLAUDE_AUTOCOMPACT_PCT_OVERRIDE</code>)</span><span class="sw-lbl-hint">0.05 &ndash; 0.95 (d&eacute;faut 0.50 = 50 %)</span></label>
            <input id="swCompThresh" type="number" step="0.05" min="0.05" max="0.95" placeholder="0.50" value="${esc(model.compress.threshold || '0.50')}">
          </div>
          ${compPresetsHtml}`
        : `<label class="sw-check"><input type="checkbox" id="swCompEnabled"${model.compress.enabled !== false ? ' checked' : ''}> Activer la compression du contexte</label>
          <div class="sw-field">
            <label for="swCompThresh"><span>Seuil d&eacute;clencheur (fraction)</span><span class="sw-lbl-hint">0.05 &ndash; 0.95 (d&eacute;faut 0.50)</span></label>
            <input id="swCompThresh" type="number" step="0.05" min="0.05" max="0.95" placeholder="0.50" value="${esc(model.compress.threshold || '0.50')}">
          </div>
          ${compPresetsHtml}`);

  const schedRow = activeRunner !== 'hermes'
    ? `<div class="sw-quick-sched">
        <input id="swQuickSchedEvery" aria-label="Cycle" placeholder="Cycle (5m, 1h)" value="${esc((model.schedule && model.schedule.every) || '')}">
        <input id="swQuickSchedWin" aria-label="Fen&ecirc;tre 09:00-18:00" placeholder="Fen&ecirc;tre 09:00-18:00" value="${esc((model.schedule && model.schedule.window) || '')}">
        <input id="swQuickSchedPrompt" aria-label="Prompt planifi&eacute;" placeholder="Prompt planifi&eacute; (from: schedule)&hellip;" value="${esc((model.schedule && model.schedule.prompt) || '')}">
        <button type="button" data-act="swarm-cfg-set-sched" ${isGlobalRo ? 'disabled' : ''}>Planifier</button>
        ${model.schedule ? `<button type="button" class="danger" data-act="swarm-cfg-clr-sched" ${isGlobalRo ? 'disabled' : ''}>Retirer</button>` : '<span></span>'}
      </div>`
    : '';

  const envKeysHtml = model.envKeys.length
    ? `<div class="sw-env-keys">${model.envKeys.map(e => `<span class="d-meta-pill" title="Variable configur&eacute;e${e.masked ? ' (valeur masqu\u00e9e)' : ''}">${esc(e.key)}${e.masked ? ' · ***' : ''}</span>`).join('')}</div>`
    : '<div class="sw-lbl-hint">Aucune variable ENV d&eacute;clar&eacute;e sur ce profil.</div>';

  const generalPane = `<div class="sw-agent-grid">
    <div class="sw-panel">
      <div class="sw-panel-head"><span>Harnais &amp; Ex&eacute;cution</span>${swarmRunnerBadge(activeRunner)}</div>
      <div class="sw-panel-body">
        <div class="sw-lbl-hint">${esc(runnerDesc)}</div>
        ${sameNameRunners.length > 1 ? `<div class="sw-preset-row"><span>Profils disponibles :</span>${sameNameRunners.map(a => `<button type="button" class="sw-preset-chip ${a.runner === activeRunner ? 'is-sel' : ''}" data-act="swarm-inspect-agent" data-inst="${esc(a._instanceId)}" data-name="${esc(a.name)}" data-runner="${esc(a.runner || '')}">${esc(a.runner || '?')}</button>`).join('')}</div>` : ''}
        <div class="sw-toolbar">
          <button type="button" data-act="swarm-clone-harness" data-inst="${esc(instId)}" data-name="${esc(agName)}" data-runner="${esc(activeRunner)}" ${(!instId || isGlobalRo) ? 'disabled' : ''}>Dupliquer vers un autre harnais&hellip;</button>
          ${['hermes', 'antigravity', 'claude', 'autoclaw', 'opencode', 'grokbot'].includes(activeRunner) ? `<button type="button" data-act="swarm-open-harness" data-harness="${esc(activeRunner)}">${ic('lock')} Comptes &amp; MAJ (${esc(activeRunner)})</button>` : ''}
        </div>
      </div>
    </div>

    <div class="sw-panel">
      <div class="sw-panel-head"><span>Mod&egrave;le IA</span><span class="d-meta-pill">${esc(model.model || 'd\u00e9faut')}</span></div>
      <div class="sw-panel-body">
        <datalist id="swQuickModelPresets">${quickModels.map(m => `<option value="${esc(m)}"></option>`).join('')}</datalist>
        <div class="sw-quick-row">
          <input id="swQuickModel" aria-label="Mod&egrave;le IA" list="swQuickModelPresets" placeholder="Mod&egrave;le IA (ex. ${esc(quickModels.slice(0, 2).join(', '))})" value="${esc(model.model)}">
          <button type="button" class="primary" data-act="swarm-cfg-set-model" ${isGlobalRo ? 'disabled' : ''}>Appliquer mod&egrave;le</button>
        </div>
        <div class="sw-preset-row">${modelPresetsHtml}</div>
        ${hermesProviderHtml}
        ${agyQuickRow}
        ${ocDetailRow}
        ${acQuickRow}
      </div>
    </div>

    <div class="sw-panel">
      <div class="sw-panel-head"><span>Tokens &amp; Fen&ecirc;tre de contexte</span><span class="d-meta-pill">~${esc(swarmFmtTokens(totalStaticTok))} tok statiques</span></div>
      <div class="sw-panel-body">
        <div class="sw-preset-row">
          <span class="d-meta-pill">Prompt : ~${esc(swarmFmtTokens(model.promptTokens))} tok (${esc(swarmFmtBytes(model.promptBytes))})</span>
          <span class="d-meta-pill">Skills : ~${esc(swarmFmtTokens(model.skillTokens))} tok (${esc(swarmFmtBytes(model.skillBytes))})</span>
          ${model.liveTokens ? `<span class="tag sw-live">Live : ${esc(swarmFmtTokens(model.liveTokens.total || model.liveTokens.input || 0))} tok</span>` : ''}
        </div>
        ${tokensCardBody}
        <div class="sw-toolbar">
          <button type="button" class="primary" data-act="swarm-cfg-set-tokens" ${isGlobalRo ? 'disabled' : ''}>Appliquer tokens</button>
        </div>
      </div>
    </div>

    <div class="sw-panel">
      <div class="sw-panel-head"><span>Compression du contexte</span><span class="d-meta-pill">${esc(compSummary)}</span></div>
      <div class="sw-panel-body">
        ${compressCardBody}
        <div class="sw-toolbar">
          <button type="button" class="primary" data-act="swarm-cfg-set-compress" ${isGlobalRo ? 'disabled' : ''}>Appliquer compression</button>
          <button type="button" data-act="swarm-cfg-reset-compress" ${isGlobalRo ? 'disabled' : ''}>R&eacute;initialiser (0.50)</button>
          ${resServerId ? `<button type="button" class="danger" data-act="swarm-res-sess-reset" data-id="${esc(resServerId)}" ${isGlobalRo ? 'disabled' : ''}>Reset session</button>` : ''}
        </div>
      </div>
    </div>
  </div>

  <div class="sw-quick-cfg">
    <div class="sw-logs-head"><span>Cl&eacute;s ENV, Secrets &amp; Planification</span><span class="d-meta-pill">${esc(String(model.envKeys.length))} cl&eacute;(s)</span></div>
    ${envKeysHtml}
    <div class="sw-preset-row">
      ${['ANTHROPIC_AUTH_TOKEN', 'OPENAI_API_KEY', 'OPENROUTER_API_KEY', 'DISCORD_BOT_TOKEN'].map(k => `<button type="button" class="sw-preset-chip" data-act="swarm-preset-env" data-key="${esc(k)}">${esc(k)}</button>`).join('')}
    </div>
    <div class="sw-quick-env">
      <input id="swQuickEnvK" aria-label="Cl&eacute; ENV" placeholder="Cl&eacute; ENV (ex. DISCORD_BOT_TOKEN)">
      <input id="swQuickEnvV" aria-label="Valeur secr&egrave;te" type="password" placeholder="Valeur secr&egrave;te (jamais lue en clair)">
      <button type="button" data-act="swarm-cfg-set-env" ${isGlobalRo ? 'disabled' : ''}>Poser ENV</button>
    </div>
    ${schedRow}
  </div>`;

  // --- Onglet Prompt ---
  const promptFileName = activeRunner === 'hermes' ? 'SOUL.md (prompt.md)' : 'prompt.md';
  const promptLines = model.promptText ? model.promptText.split(/\r?\n/).length : 0;
  const promptPane = `<div class="sw-panel">
    <div class="sw-panel-head">
      <span>Prompt syst&egrave;me &mdash; <code>${esc(promptFileName)}</code></span>
      <div class="sw-editor-meta">
        <span class="d-meta-pill">${esc(String(promptLines))} lignes</span>
        <span class="d-meta-pill">${esc(swarmFmtBytes(model.promptBytes))}</span>
        <span class="d-meta-pill">~${esc(swarmFmtTokens(model.promptTokens))} tokens</span>
        ${swarmPromptDirty ? '<span class="tag sw-busy" id="swPromptDirtyBadge">non enregistr&eacute;</span>' : ''}
        ${isGlobalRo ? '' : '<span class="d-meta-pill">Ctrl+S</span>'}
      </div>
    </div>
    <div class="sw-panel-body">
      <div class="sw-field">
        <textarea id="swPromptEditor" aria-label="Consigne de l'agent (prompt.md)" class="sw-editor-lg" placeholder="D&eacute;finissez le persona, les r&egrave;gles, les outils autoris&eacute;s et le format de sortie de l'agent&hellip;" ${isGlobalRo ? 'disabled' : ''}>${esc(model.promptText)}</textarea>
      </div>
      <div class="sw-toolbar">
        <button type="button" class="primary" data-act="swarm-save-prompt" ${isGlobalRo ? 'disabled' : ''}>${ic('check')} Enregistrer le prompt</button>
        <button type="button" data-act="swarm-copy-prompt">${ic('copy')} Copier</button>
        <button type="button" data-act="swarm-revert-prompt" ${swarmPromptDirty ? '' : 'disabled'}>R&eacute;tablir</button>
      </div>
    </div>
  </div>`;

  // --- Onglet Skills ---
  const skillChipsHtml = model.skills.length
    ? `<div class="sw-skill-chips">${model.skills.map(sk => `<span class="sw-skill-chip">${esc(sk)}</span>`).join('')}</div>`
    : '<div class="sw-lbl-hint">Aucune section <code># Skill</code> d&eacute;tect&eacute;e dans <code>skill.md</code>.</div>';
  const hermesSkillEntries = Object.entries(model.hermesSkills || {});
  const hermesSkillInfo = activeRunner === 'hermes' && hermesSkillEntries.length
    ? `<div class="sw-preset-row"><span>Section YAML <code>skills:</code> :</span>${hermesSkillEntries.map(([k, v]) => `<span class="d-meta-pill">${esc(k)}: ${esc(v)}</span>`).join('')}</div>`
    : '';
  const skillAddBox = swarmSkillAddOpen ? `<div class="sw-skill-add-box">
    <div class="sw-field">
      <label for="swSkillNewName"><span>Nom du skill</span></label>
      <input id="swSkillNewName" placeholder="ex. Analyse technique BTC, Audit s&eacute;curit&eacute;">
    </div>
    <div class="sw-field">
      <label for="swSkillNewBody"><span>Proc&eacute;dure / instructions du skill</span></label>
      <textarea id="swSkillNewBody" placeholder="1. &Eacute;tapes &agrave; suivre&#10;2. Outils MCP &agrave; privil&eacute;gier&#10;3. Format de sortie attendu"></textarea>
    </div>
    <div class="sw-toolbar">
      <button type="button" class="primary" data-act="swarm-skill-add-submit" ${isGlobalRo ? 'disabled' : ''}>${ic('check')} Ajouter &agrave; skill.md</button>
      <button type="button" data-act="swarm-skill-add-toggle">Annuler</button>
    </div>
  </div>` : '';
  const skillPane = `<div class="sw-panel">
    <div class="sw-panel-head">
      <span>Skills &amp; Capacit&eacute;s &mdash; <code>skill.md</code></span>
      <div class="sw-editor-meta">
        <span class="d-meta-pill">${esc(String(model.skills.length))} skill(s)</span>
        <span class="d-meta-pill">~${esc(swarmFmtTokens(model.skillTokens))} tokens</span>
        ${swarmSkillDirty ? '<span class="tag sw-busy" id="swSkillDirtyBadge">non enregistr&eacute;</span>' : ''}
        <button type="button" data-act="swarm-skill-add-toggle" ${isGlobalRo ? 'disabled' : ''}>${swarmSkillAddOpen ? 'Fermer' : '+ Ajouter un skill'}</button>
      </div>
    </div>
    <div class="sw-panel-body">
      ${skillChipsHtml}
      ${hermesSkillInfo}
      ${skillAddBox}
      <div class="sw-field">
        <textarea id="swSkillEditor" aria-label="Contenu Markdown de skill.md" class="sw-editor-lg" placeholder="Contenu Markdown (et frontmatter YAML optionnel) de skill.md&hellip;" ${isGlobalRo ? 'disabled' : ''}>${esc(model.skillText)}</textarea>
      </div>
      <div class="sw-toolbar">
        <button type="button" class="primary" data-act="swarm-save-skill" ${isGlobalRo ? 'disabled' : ''}>${ic('check')} Enregistrer skill.md</button>
      </div>
    </div>
  </div>`;

  // --- Onglet MCP ---
  const mcpPane = renderSwarmMcpSection(filesMap, activeRunner, isGlobalRo);

  // --- Onglet Fichiers bruts ---
  const cfgFiles = swarmAvailableCfgFiles(filesMap, activeRunner);
  if (!cfgFiles.includes(swarmCfgFile)) swarmCfgFile = cfgFiles[0] || 'prompt.md';
  const isReadOnlyFile = !swarmIsCfgFileWritable(swarmCfgFile, activeRunner, isGlobalRo);
  const curContent = filesMap[swarmCfgFile] != null
    ? (typeof filesMap[swarmCfgFile] === 'string' ? filesMap[swarmCfgFile] : JSON.stringify(filesMap[swarmCfgFile], null, 2))
    : '';
  const filesPane = `<div class="sw-panel">
    <div class="sw-panel-head">
      <span>Fichiers bruts de configuration</span>
      ${isGlobalRo ? '<span class="d-meta-pill">lecture seule (via r&eacute;sident)</span>' : ''}
    </div>
    <div class="sw-panel-body">
      ${renderSwarmFilePicker(cfgFiles)}
      <div class="sw-field">
        <label for="swCfgEditor"><span>${esc(swarmCfgFile)}${activeRunner === 'hermes' && swarmCfgFile === 'prompt.md' ? ' (SOUL.md)' : (activeRunner === 'hermes' && swarmCfgFile === 'settings.json' ? ' (config.yaml)' : '')}</span><span class="sw-toolbar">${swarmCfgDirty ? '<span class="tag sw-busy" id="swCfgDirtyBadge">non enregistr&eacute;</span>' : ''}${isReadOnlyFile ? '' : '<span class="d-meta-pill">Ctrl+S</span>'}</span></label>
        <textarea id="swCfgEditor" class="sw-editor-lg" placeholder="Contenu de ${esc(swarmCfgFile)}&hellip;" ${isReadOnlyFile ? 'disabled' : ''}>${esc(curContent)}</textarea>
      </div>
      <div class="sw-toolbar">
        <button type="button" class="primary" data-act="swarm-cfg-save" ${(!swarmCfgAgent || isReadOnlyFile) ? 'disabled' : ''}>${ic('check')} Enregistrer ${esc(swarmCfgFile)}</button>
      </div>
    </div>
  </div>`;

  let activeBody = generalPane;
  if (swarmAgentTab === 'prompt') activeBody = promptPane;
  else if (swarmAgentTab === 'skills') activeBody = skillPane;
  else if (swarmAgentTab === 'mcp') activeBody = mcpPane;
  else if (swarmAgentTab === 'files') activeBody = filesPane;

  const loadingBanner = (!swarmCfgData && agName)
    ? `<div class="loading-card" role="status"><span class="spin">${ic('refresh')}</span><span>Chargement de la configuration de <b>${esc(agName)}</b>&hellip;</span></div>`
    : '';

  const roBanner = isGlobalRo
    ? `<div class="sw-banner is-warn">
        <div class="sw-banner-l">${ic('lock')} <div>Configuration charg&eacute;e en <b>lecture seule</b> depuis le serveur r&eacute;sident (aucune instance orchestrateur <code>swarm-control</code> UP d&eacute;tect&eacute;e pour appliquer les modifications).</div></div>
        ${offlineInst ? `<div class="sw-banner-acts"><button type="button" class="primary" data-act="row-act" data-op="start" data-id="${esc(offlineInst.id)}">${ic('play')} D&eacute;marrer ${esc(offlineInst.label)}</button></div>` : ''}
      </div>`
    : '';

  return `<div class="sw-agent-ws">
    ${o.inAgentsTab ? `<nav class="crumb sw-agent-crumb" aria-label="Fil d'Ariane"><button type="button" class="crumb-link" data-act="swarm-inspect-close" title="Retourner directement &agrave; la liste des agents">Agents</button><span class="crumb-sep" aria-hidden="true">/</span><b>${esc(agName || 'Agent')}</b><button type="button" class="sw-back-btn crumb-back" data-act="swarm-agent-back" title="${esc(swarmBackHintLabel())}">&larr; Pr&eacute;c&eacute;dent</button></nav>` : ''}
    <div class="sw-agent-hero">
      <div class="sw-agent-hero-top">
        <div class="sw-agent-hero-id">
          <div class="sw-agent-avatar">${swarmIconSvg('ic-hornet', agName, 'resident', agCls)}${(isResUp || isBusy) ? `<span class="sw-avatar-dot${isBusy ? ' is-busy' : ''}" aria-hidden="true"></span>` : ''}</div>
          <div class="sw-card-id">
            <div class="sw-toolbar">
              <h2 class="sw-studio-title">${esc(agName || 'Agent')}</h2>
              ${statusPill}
              ${swarmRunnerBadge(activeRunner)}
              ${swarmBuildBadges(agName, instId, st, resEntryVersion)}
            </div>
            <div class="sw-toolbar">
              ${renderClassSelect(agName, resServerId, agCls, instId, activeRunner)}
              ${instObj ? `<span class="d-meta-pill">${esc(swarmInstScopeLabel(instObj))}</span>` : ''}
              ${resUrl ? `<span class="srow-pill">${esc(resUrl.replace(/^https?:\/\//, ''))}</span>` : ''}
              ${st.session ? `<span class="d-meta-pill" title="Session ${esc(String(st.session))}">sess ${esc(String(st.session).slice(0, 10))}</span>` : ''}
              ${st.turnsDone != null ? `<span class="d-meta-pill">${esc(String(st.turnsDone))} tour(s)</span>` : ''}
            </div>
          </div>
        </div>
        <div class="sw-agent-hero-acts">
          ${instId && agName && activeRunner !== 'autoclaw' ? (isResUp
            ? `<button type="button" class="danger" data-act="swarm-agent-stop" data-inst="${esc(instId)}" data-name="${esc(agName)}" data-runner="${esc(activeRunner)}">${ic('stop')} Stopper</button>`
            : `<button type="button" class="primary" data-act="swarm-agent-start" data-inst="${esc(instId)}" data-name="${esc(agName)}" data-runner="${esc(activeRunner)}">${ic('play')} D&eacute;marrer</button>`) : ''}
          ${activeRunner === 'autoclaw' && agName ? (acRun
            ? `<button type="button" class="danger" data-act="swarm-ac-stop" data-profile="${esc(agName)}">${ic('stop')} Fermer fen&ecirc;tre</button>`
            : `<button type="button" class="primary" data-act="swarm-ac-launch" data-profile="${esc(agName)}">${ic('external')} Fen&ecirc;tre Zcode</button>`) : ''}
          ${consoleTgt ? `<button type="button" data-act="swarm-open-console" data-target="${esc(consoleTgt)}" data-agent="${esc(agName)}" data-inst="${esc(instId)}">${ic('terminal')} Dialoguer</button>` : ''}
          ${resServerId && isResUp && swarmResHasCap(resServerId, 'has_reload', 'reload') ? `<button type="button" data-act="swarm-res-reload" data-id="${esc(resServerId)}">Reload .env</button>` : ''}
          ${resServerId && isResUp ? `<button type="button" data-act="swarm-res-sess-reset" data-id="${esc(resServerId)}">Nouvelle session</button>` : ''}
          <button type="button" data-act="swarm-refresh">${ic('refresh')} Actualiser</button>
          ${instId && agName ? `<button type="button" class="danger sw-btn-del" data-act="swarm-agent-delete" data-inst="${esc(instId)}" data-name="${esc(agName)}" data-runner="${esc(activeRunner)}" aria-label="Supprimer ${esc(agName)}" title="Supprimer l'agent">${ic('trash')}</button>` : ''}
        </div>
      </div>

      <div class="sw-agent-kpis">
        <div class="sw-akpi">
          <span class="sw-akpi-lbl">Harnais</span>
          <span class="sw-akpi-val">${esc(activeRunner)}</span>
          <span class="sw-akpi-sub">${activeRunner === 'autoclaw' ? esc(acAcc || (acRun ? 'fen\u00eatre ouverte' : 'profil Zcode')) : esc(model.provider || (activeRunner === 'hermes' ? 'config.yaml' : 'settings.json'))}</span>
        </div>
        <div class="sw-akpi">
          <span class="sw-akpi-lbl">Mod&egrave;le IA</span>
          <span class="sw-akpi-val" title="${esc(model.model || 'd\u00e9faut')}">${esc(model.model || 'd\u00e9faut')}</span>
          <span class="sw-akpi-sub">${activeRunner === 'antigravity' && model.agyEffort ? 'effort : ' + esc(model.agyEffort) : (activeRunner === 'opencode' && model.ocVariant ? 'variant : ' + esc(model.ocVariant) : (activeRunner === 'autoclaw' ? 'mode : ' + esc(acCurMode) : (model.baseUrl ? esc(model.baseUrl) : 'mod\u00e8le actif')))}</span>
        </div>
        <div class="sw-akpi">
          <span class="sw-akpi-lbl">Tokens</span>
          <span class="sw-akpi-val">${esc(tokBudgetVal)}</span>
          <span class="sw-akpi-sub">${esc(liveTokVal)}</span>
        </div>
        <div class="sw-akpi">
          <span class="sw-akpi-lbl">Compression</span>
          <span class="sw-akpi-val">${esc(compSummary)}</span>
          <span class="sw-akpi-sub">${esc(compSub)}</span>
        </div>
        <div class="sw-akpi">
          <span class="sw-akpi-lbl">Prompt &amp; Skills</span>
          <span class="sw-akpi-val">${esc(swarmFmtBytes(model.promptBytes))}</span>
          <span class="sw-akpi-sub">${esc(String(model.skills.length))} skill(s) · ~${esc(swarmFmtTokens(totalStaticTok))} tok</span>
        </div>
        <div class="sw-akpi">
          <span class="sw-akpi-lbl">Serveurs MCP</span>
          <span class="sw-akpi-val">${esc(String(model.mcpList.length))}</span>
          <span class="sw-akpi-sub">${model.mcpList.length ? esc(model.mcpList.slice(0, 2).map(m => m.key).join(', ') + (model.mcpList.length > 2 ? '…' : '')) : 'aucun c\u00e2bl\u00e9'}</span>
        </div>
      </div>
    </div>

    ${roBanner}
    ${loadingBanner}

    <div class="sw-tabs sw-subtabs" role="tablist" aria-label="Sections de gestion de l'agent">
      <button type="button" class="sw-tab ${swarmAgentTab==='general'?'sel':''}" role="tab" aria-selected="${swarmAgentTab==='general'?'true':'false'}" data-act="swarm-agent-tab" data-tab="general">${ic('gear')}<span>Moteur &amp; Budget</span></button>
      <button type="button" class="sw-tab ${swarmAgentTab==='prompt'?'sel':''}" role="tab" aria-selected="${swarmAgentTab==='prompt'?'true':'false'}" data-act="swarm-agent-tab" data-tab="prompt">${ic('terminal')}<span>Prompt</span><span class="sw-tab-badge">~${esc(swarmFmtTokens(model.promptTokens))}</span></button>
      <button type="button" class="sw-tab ${swarmAgentTab==='skills'?'sel':''}" role="tab" aria-selected="${swarmAgentTab==='skills'?'true':'false'}" data-act="swarm-agent-tab" data-tab="skills">${ic('zap')}<span>Skills</span><span class="sw-tab-badge">${esc(String(model.skills.length))}</span></button>
      <button type="button" class="sw-tab ${swarmAgentTab==='mcp'?'sel':''}" role="tab" aria-selected="${swarmAgentTab==='mcp'?'true':'false'}" data-act="swarm-agent-tab" data-tab="mcp">${ic('tag')}<span>Serveurs MCP</span><span class="sw-tab-badge">${esc(String(model.mcpList.length))}</span></button>
      <button type="button" class="sw-tab ${swarmAgentTab==='files'?'sel':''}" role="tab" aria-selected="${swarmAgentTab==='files'?'true':'false'}" data-act="swarm-agent-tab" data-tab="files">${ic('copy')}<span>Fichiers bruts</span></button>
    </div>

    ${activeBody}
  </div>`;
}

/* Choix du fichier brut à éditer : rangée de pastilles (et non un 3e niveau d'onglets). */
function renderSwarmFilePicker(cfgFiles) {
  return `<div class="sw-file-picker" role="radiogroup" aria-label="Fichier &agrave; &eacute;diter">
    <span class="sw-file-picker-lbl">Fichier :</span>
    ${cfgFiles.map(f => {
      const sel = swarmCfgFile === f;
      return `<button type="button" class="sw-file-chip ${sel ? 'is-sel' : ''}" role="radio" aria-checked="${sel ? 'true' : 'false'}" data-act="swarm-cfg-file" data-file="${esc(f)}">${esc(f)}</button>`;
    }).join('')}
  </div>`;
}

function swarmFoldOpen(name, dflt) {
  try {
    const v = localStorage.getItem('mcc.fold.' + name);
    if (v !== null) return v === 'true';
  } catch (e) {}
  return Boolean(dflt);
}

function swarmAvailableCfgFiles(filesMap, runner) {
  const keys = Object.keys(filesMap || {});
  if (!keys.length) {
    if (runner === 'antigravity') return ['prompt.md', 'settings.json', 'skill.md'];
    if (runner === 'opencode' || runner === 'grokbot') return ['prompt.md', 'settings.json', 'skill.md', '.mcp.json'];
    if (runner === 'autoclaw') return ['prompt.md', 'settings.json'];
    if (runner === 'hermes') return ['prompt.md', 'settings.json', '.mcp.json', '.env'];
    return ['prompt.md', 'settings.json', '.mcp.json', 'skill.md'];
  }
  const order = ['prompt.md', 'settings.json', '.mcp.json', 'skill.md', '.env'];
  const sorted = order.filter(k => keys.includes(k));
  keys.forEach(k => { if (!sorted.includes(k)) sorted.push(k); });
  if ((runner === 'claude' || runner === 'antigravity' || runner === 'opencode') && !sorted.includes('skill.md')) sorted.push('skill.md');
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
        ${swarmBuildBadges(selectedRes.agent || selectedRes.label, '', st, selectedRes.version, selectedRes.url)}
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
        ${isArchMode ? `${swarmRunnerDatalist()}${swarmRunnerInput('id="swAskRunner" aria-label="Runner arch&eacute;type"', 'claude')}<select id="swAskArch" aria-label="Arch&eacute;type">${archOpts}</select>` : `<input id="swAskFrom" aria-label="Exp&eacute;diteur" placeholder="from (ex. mcp-control)" value="mcp-control" ${targetOpts.length ? '' : 'disabled'}>`}
        <input id="swAskModel" aria-label="Mod&egrave;le" placeholder="mod&egrave;le (opt.)" ${targetOpts.length ? '' : 'disabled'}>
        ${(isInstMode || isArchMode) ? `<input id="swAskPath" aria-label="Dossier de travail" placeholder="Dossier de travail (optionnel)" ${targetOpts.length ? '' : 'disabled'}><label class="sw-check"><input type="checkbox" id="swAskVerify"> Faire relire le r&eacute;sultat</label>` : ''}
        <button type="button" class="primary" data-act="swarm-send-ask" data-target="${esc(swarmConsoleTarget)}" ${targetOpts.length ? '' : 'disabled'}>${ic('play')} Envoyer</button>
        <button type="button" data-act="swarm-clear-feed" data-target="${esc(swarmConsoleTarget)}">Effacer vue</button>
      </div>
    </div>

    <div class="sw-console-box">
      <div class="sw-sec-head">
        <h2>Configuration${swarmCfgAgent ? ' : ' + esc(swarmCfgAgent) + ' ' + swarmRunnerBadge(activeRunner) : ''}${isGlobalRo ? ' <span class="d-meta-pill">lecture seule</span>' : ''}</h2>
        <div class="sw-toolbar">
          ${swarmCfgAgent && swarmSelectedInst ? `<button type="button" data-act="swarm-inspect-agent" data-inst="${esc(swarmSelectedInst)}" data-name="${esc(swarmCfgAgent)}" data-runner="${esc(activeRunner)}">Vue compl&egrave;te</button>` : ''}
          <select id="swCfgAgentSel" aria-label="Agent &agrave; configurer" data-act="swarm-cfg-pick">
            <option value="">Choisir un agent&hellip;</option>
            ${agents.map(a => `<option value="${esc(a._instanceId)}|${esc(a.name)}|${esc(a.runner || '')}"${swarmCfgAgent === a.name && (!swarmCfgRunner || swarmCfgRunner === a.runner) ? ' selected' : ''}>${esc(a.name)} (${esc(a.runner || '?')})</option>`).join('')}
          </select>
        </div>
      </div>
      ${renderSwarmFilePicker(cfgFiles)}
      <div class="sw-field">
        <label for="swCfgEditor"><span>${esc(swarmCfgFile)}${activeRunner === 'hermes' && swarmCfgFile === 'prompt.md' ? ' (SOUL.md)' : (activeRunner === 'hermes' && swarmCfgFile === 'settings.json' ? ' (config.yaml)' : '')}</span><span class="sw-toolbar">${swarmCfgDirty ? '<span class="tag sw-busy" id="swCfgDirtyBadge">non enregistr&eacute;</span>' : ''}${(!swarmCfgAgent || isReadOnlyFile) ? '' : '<span class="d-meta-pill">Ctrl+S</span>'}</span></label>
        <textarea id="swCfgEditor" placeholder="S&eacute;lectionnez un agent ci-dessus pour lire et modifier sa configuration&hellip;" ${(!swarmCfgAgent || isReadOnlyFile) ? 'disabled' : ''}>${esc(curContent)}</textarea>
      </div>
      <div class="sw-toolbar">
        <button type="button" class="primary" data-act="swarm-cfg-save" ${(!swarmCfgAgent || isReadOnlyFile) ? 'disabled' : ''}>${ic('check')} Enregistrer ${esc(swarmCfgFile)}</button>
      </div>
      ${swarmCfgAgent ? `<details class="fold sw-fold" data-fold="sw-console-adv"${swarmFoldOpen('sw-console-adv', false) ? ' open' : ''}>
        <summary>R&eacute;glages rapides &amp; serveurs MCP <span class="sw-lbl-hint">mod&egrave;le, budget, outils MCP de ${esc(swarmCfgAgent)}</span></summary>
        ${renderSwarmQuickCfg(filesMap, activeRunner, isGlobalRo, cfgAgObj && cfgAgObj.model)}
        ${renderSwarmMcpSection(filesMap, activeRunner, isGlobalRo)}
      </details>` : ''}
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
    <span class="sw-par-idx">#${idx + 1}</span>
    ${swarmRunnerInput(`class="sw-par-runner" data-idx="${idx}" aria-label="Runner t&acirc;che ${idx + 1}"`, row.runner)}
    <input class="sw-par-agent" aria-label="Agent t&acirc;che ${idx + 1}" data-idx="${idx}" list="swKnownAgentsList" placeholder="agent (opt.)" value="${esc(row.agentName || '')}">
    <input class="sw-par-model" aria-label="Mod&egrave;le t&acirc;che ${idx + 1}" data-idx="${idx}" placeholder="mod&egrave;le (opt.)" value="${esc(row.model || '')}">
    <input class="sw-par-prompt" aria-label="Prompt t&acirc;che ${idx + 1}" data-idx="${idx}" placeholder="Prompt pour la t&acirc;che #${idx + 1}&hellip;" value="${esc(row.prompt || '')}">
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
    : '<div class="sw-empty">Aucune ex&eacute;cution en cours.</div>';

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
        <h2 title="Outil MCP : run_agent {background: true}">T&acirc;che en arri&egrave;re-plan</h2>
        ${insts.length > 1 ? `<select id="swBgInst" aria-label="Instance run">${instOpts}</select>` : ''}
      </div>
      <div class="sw-bg-row">
        ${swarmRunnerInput('id="swBgRunner" aria-label="Runner arri&egrave;re-plan"', 'claude')}
        <input id="swBgAgent" aria-label="Agent arri&egrave;re-plan" list="swKnownAgentsList" placeholder="agent (opt.)">
        <select id="swBgArch" aria-label="Arch&eacute;type arri&egrave;re-plan">
          <option value="">sans arch&eacute;type</option>
          ${SWARM_CLASSES.map(([id, lbl]) => `<option value="${esc(id)}">${esc(lbl.split(' ')[0])}</option>`).join('')}
        </select>
        <input id="swBgPrompt" aria-label="Instruction arri&egrave;re-plan" placeholder="Instruction &agrave; ex&eacute;cuter en arri&egrave;re-plan (Entr&eacute;e pour lancer)&hellip;">
        <button type="button" class="primary" data-act="swarm-bg-run" ${upInsts.length ? '' : 'disabled'}>${ic('play')} Lancer</button>
      </div>
      <div class="sw-toolbar sw-bg-opts">
        <input id="swBgModel" placeholder="mod&egrave;le (opt.)" aria-label="Mod&egrave;le arri&egrave;re-plan">
        <input id="swBgPath" placeholder="Dossier de travail (optionnel)" aria-label="R&eacute;pertoire de travail">
        <label class="sw-check"><input type="checkbox" id="swBgVerify"> Faire relire le r&eacute;sultat</label>
      </div>
    </div>

    <div class="sw-form">
      <div class="sw-sec-head">
        <h2 title="Outil MCP : ${esc(parToolLbl)}">T&acirc;ches en parall&egrave;le <span class="sw-lbl-hint">jusqu'&agrave; 10</span></h2>
        ${insts.length > 1 ? `<select id="swParInst" aria-label="Instance cible">${instOpts}</select>` : ''}
      </div>
      ${parRows}
      <div class="sw-toolbar">
        <button type="button" data-act="swarm-par-add">+ Ajouter une t&acirc;che</button>
        <label class="sw-check"><input type="checkbox" id="swParWait" checked> Attendre tous les r&eacute;sultats</label>
        <button type="button" class="primary" data-act="swarm-par-run" ${upInsts.length ? '' : 'disabled'}>${ic('zap')} Lancer en parall&egrave;le</button>
      </div>
    </div>

    <div class="sw-sec-head"><h2 title="Outil MCP : ${esc(ctrlToolLbl)}">Ex&eacute;cutions en cours <span class="sw-tab-badge">${esc(String(allRuns.length))}</span></h2></div>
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

    <div class="sw-sec-head"><h2>Historique de la session <span class="sw-tab-badge">${esc(String(jobs.length))}</span></h2></div>
    ${jobsHtml}`;
}

/* ===== Vues intégrées dans la fiche Détail d'un agent résident Swarm ===== */

/* ===== Binaire compilé d'un agent : version, date de compilation, rebuild ===== */
const swarmRebuilding = {};

/* Extrait l'hôte d'une URL ou adresse (« http://192.168.40.9:23090/mcp » -> « 192.168.40.9 »). */
function swarmHostOf(raw) {
  const s = String(raw || '').trim();
  if (!s) return '';
  try {
    const u = new URL(s.includes('://') ? s : 'http://' + s);
    return (u.hostname || '').toLowerCase();
  } catch {
    return '';
  }
}

/* Entrée list_agents (et son instance) d'un agent, l'instance donnée ou le même hôte en priorité. */
function swarmAgentEntry(agentName, instId, resUrl) {
  const insts = (swarmData && swarmData.instances) || [];
  const low = String(agentName || '').toLowerCase();
  if (!low) return {inst: null, agent: null};
  const resHost = swarmHostOf(resUrl);
  const score = (i) => {
    if (instId && i.id === instId) return 0;
    if (resHost) {
      const ih = swarmHostOf(i.url || i.host);
      if (ih && ih === resHost) return 1;
    }
    return 2;
  };
  const ordered = [...insts].sort((a, b) => score(a) - score(b));
  for (const inst of ordered) {
    const agent = (inst.agents || []).find(a => String(a.name || '').toLowerCase() === low);
    if (agent) return {inst, agent};
  }
  return {inst: insts.find(i => i.id === instId) || null, agent: null};
}

/* « swarm-agent-x 0.6.3 » -> « 0.6.3 » (sinon la ligne telle quelle). */
function swarmVersionOf(line) {
  const s = String(line || '').trim();
  const m = s.match(/\d+\.\d+\.\d+[0-9A-Za-z.+-]*/);
  return m ? m[0] : s;
}

function swarmFmtBuildDate(secs) {
  const d = new Date(Number(secs) * 1000);
  if (isNaN(d.getTime())) return '';
  return d.toLocaleString('fr-FR', {day: '2-digit', month: '2-digit', year: 'numeric', hour: '2-digit', minute: '2-digit'});
}

/* Pastilles version + date de compilation, tag REBUILD REQUIS / REDÉMARRAGE REQUIS et bouton Rebuild.
   `st` : document status du résident (rebuildNeeded : null = jamais compilé). */
function swarmBuildBadges(agentName, instId, st, fallbackVersion, resUrl) {
  st = st || {};
  const {inst, agent} = swarmAgentEntry(agentName, instId, resUrl);
  const compiled = Boolean(agent && agent.executable) || typeof st.rebuildNeeded === 'boolean';
  if (!compiled) return '';
  const diskRawVer = (agent && agent.binary_version) || '';
  const rawVer = diskRawVer || fallbackVersion || '';
  const ver = rawVer ? swarmVersionOf(rawVer) : '';
  const runningVer = fallbackVersion ? swarmVersionOf(fallbackVersion) : '';
  const instVer = inst && inst.version ? swarmVersionOf(inst.version) : '';
  const builtAt = agent && agent.binary_built_at;
  const when = builtAt ? swarmFmtBuildDate(builtAt) : '';
  const diskStale = Boolean(ver && instVer && ver !== instVer);
  const diskUpToDate = Boolean(diskRawVer && instVer && swarmVersionOf(diskRawVer) === instVer);
  const restartNeeded = diskUpToDate && Boolean(runningVer && runningVer !== instVer);
  const needsRebuild = !restartNeeded && (st.rebuildNeeded === true || (agent && agent.rebuildNeeded === true) || diskStale);
  let html = '';
  if (ver) {
    const tip = `Version du binaire compilé : ${rawVer}${instVer ? ` — instance Swarm-control v${instVer}` : ''}`;
    html += `<span class="d-meta-pill sw-build-pill${diskStale ? ' is-stale' : ''}" title="${esc(tip)}">v${esc(ver)}</span>`;
  }
  if (when) {
    const tip = `Binaire compilé le ${when}${agent && agent.executable ? ` — ${agent.executable}` : ''}`;
    html += `<span class="d-meta-pill sw-build-pill" title="${esc(tip)}">compilé le ${esc(when)}</span>`;
  }
  if (restartNeeded) {
    const why = `Le binaire sur disque est déjà en v${instVer}, mais le résident tourne encore en v${runningVer} — redémarrez le résident`;
    html += `<span class="tag sw-busy" title="${esc(why)}">REDÉMARRAGE REQUIS</span>`;
    if (inst) {
      const key = inst.id + ':' + String(agentName || '').toLowerCase();
      if (swarmRebuilding[key]) delete swarmRebuilding[key];
    }
  } else if (needsRebuild) {
    const why = ver && instVer && ver !== instVer
      ? `Le binaire compilé de cet agent est en v${ver}, alors que l'instance Swarm-control est en v${instVer}`
      : `Le binaire compilé de cet agent n'est pas à la version de l'instance Swarm-control${instVer ? ` (v${instVer})` : ''}`;
    html += `<span class="tag sw-busy" title="${esc(why)}">REBUILD REQUIS</span>`;
    const key = (inst ? inst.id : '') + ':' + String(agentName || '').toLowerCase();
    const rec = swarmRebuilding[key];
    if (rec && builtAt && rec.prevBuiltAt && Number(builtAt) > Number(rec.prevBuiltAt)) {
      delete swarmRebuilding[key];
    }
    const pending = swarmRebuilding[key] && (Date.now() - swarmRebuilding[key].startedAt) < 10 * 60 * 1000;
    if (inst && inst.state === 'UP') {
      html += pending
        ? `<button type="button" class="sw-rebuild-btn" disabled title="Compilation en cours sur la machine de l'instance (journal : ${esc(swarmRebuilding[key].logPath || ('logs/build-' + agentName + '.log'))})">${ic('refresh')} Rebuild en cours&hellip;</button>`
        : `<button type="button" class="sw-rebuild-btn primary" data-act="swarm-rebuild" data-inst="${esc(inst.id)}" data-name="${esc(agentName)}" title="Recompiler le binaire de l'agent à la version de ${esc(inst.label || 'swarm-control')} (swarm-control build ${esc(agentName)})">${ic('refresh')} Rebuild</button>`;
    }
  } else if (inst) {
    const key = inst.id + ':' + String(agentName || '').toLowerCase();
    if (swarmRebuilding[key]) delete swarmRebuilding[key];
  }
  return html;
}

async function swarmRebuildAgent(instId, name) {
  if (!instId || !name) return;
  const ok = await askConfirm({
    title: 'Rebuild de ' + name,
    msg: 'Recompiler le binaire de l’agent « ' + name + ' » à la version de l’instance Swarm-control ?',
    detail: 'La compilation (swarm-control build ' + name + ' → cargo build --release) tourne en arrière-plan sur la machine de l’instance et peut prendre plusieurs minutes. Redémarrez ensuite le résident pour charger le nouveau binaire.',
    okLabel: 'Rebuild',
  });
  if (!ok) return;
  const {agent} = swarmAgentEntry(name, instId);
  const key = instId + ':' + String(name).toLowerCase();
  swarmRebuilding[key] = {
    startedAt: Date.now(),
    prevBuiltAt: (agent && agent.binary_built_at) || 0,
    logPath: 'logs/build-' + name + '.log',
  };
  swarmRerenderActive();
  const j = await postAction({action: 'swarm_rebuild_agent', instance_id: instId, name});
  if (j && j.ok) {
    const logPath = j.log_path || ('logs/build-' + name + '.log');
    if (swarmRebuilding[key]) swarmRebuilding[key].logPath = logPath;
    toast(`Rebuild de ${name} lancé${j.host ? ' sur ' + j.host : ''} — journal : ${logPath}`, 'ok', 6000);
  } else {
    delete swarmRebuilding[key];
    swarmRerenderActive();
  }
}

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
    if (s.swarm_agent && swarmCfgAgent.toLowerCase() !== s.swarm_agent.toLowerCase()) {
      swarmCfgData = null;
      swarmPromptDirty = false;
      swarmSkillDirty = false;
    }
    if (instId && s.swarm_agent) {
      if (s.state === 'UP') {
        const [, jSt] = await Promise.all([
          swarmLoadConfig(instId, s.swarm_agent, '', true),
          postAction({action: 'swarm_resident_status', server_id: s.id}, {quiet: true}),
        ]);
        if (jSt && jSt.ok && jSt.data) swarmResidentLive[s.id] = jSt.data;
      } else {
        await swarmLoadConfig(instId, s.swarm_agent, '', true);
      }
    } else if (s.state === 'UP') {
      // Repli autonome via l'outil MCP `config` du résident lui-même
      const [j, jSt] = await Promise.all([
        postAction({action: 'swarm_resident_config', server_id: s.id}, {quiet: true}),
        postAction({action: 'swarm_resident_status', server_id: s.id}, {quiet: true}),
      ]);
      if (j && j.ok && j.data) {
        swarmCfgAgent = j.data.name || s.swarm_agent || s.label;
        swarmCfgRunner = j.data.runner || '';
        swarmCfgData = j.data;
        swarmPromptDirty = false;
        swarmSkillDirty = false;
      }
      if (jSt && jSt.ok && jSt.data) swarmResidentLive[s.id] = jSt.data;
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
      ${swarmBuildBadges(s.swarm_agent || (resEntry && resEntry.agent) || s.label, '', st, resEntry && resEntry.version, s.url || (resEntry && resEntry.url))}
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
        <input id="swAskFrom" aria-label="Exp&eacute;diteur" placeholder="from (ex. mcp-control)" value="mcp-control">
        <input id="swAskModel" aria-label="Mod&egrave;le" placeholder="mod&egrave;le (optionnel)">
        <button type="button" class="primary" data-act="swarm-send-ask" data-target="${esc(target)}" ${s.state === 'UP' ? '' : 'disabled'}>Envoyer</button>
        <button type="button" data-act="swarm-clear-feed" data-target="${esc(target)}">Effacer vue</button>
      </div>
    </div>
  </div>`;
}

function renderSwarmDetailCfg(s) {
  const agName = s.swarm_agent || swarmCfgAgent || s.label;
  const instId = s.swarm_agent ? swarmFindInstanceForAgent(s.swarm_agent) : swarmSelectedInst;
  return `<div class="sw-detail-pane">
    ${renderSwarmAgentWorkspace({
      inAgentsTab: false,
      resServer: s,
      instId,
      agentName: agName,
      runner: swarmCfgRunner || undefined,
    })}
  </div>`;
}

/* ===== Handlers d'actions Swarm (appelés via la table ACT de app.js) ===== */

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
      toast(`${(j.antigravity.models || []).length} mod\u00e8le(s) Antigravity charg\u00e9s`, 'ok', 2200);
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

async function swarmAgentMcpAddSwarmAgent(key, url, name) {
  const cleanKey = swarmSanitizeMcpKey(key || name);
  const cleanUrl = String(url || '').trim();
  if (!cleanKey || !cleanUrl) {
    toast('URL MCP de l\u2019agent Swarm introuvable (d\u00e9marrez-le en r\u00e9sident)', 'err', 2800);
    return;
  }
  await swarmAgentMcpWriteEntry(
    'upsert',
    cleanKey,
    {type: 'http', url: cleanUrl},
    {url: cleanUrl},
    `Agent Swarm \u00ab ${name || cleanKey} \u00bb ajout\u00e9 (A2A)`
  );
}

async function swarmAgentMcpAddFromMcc(sid) {
  if (!sid) return;
  const s = (typeof byId === 'function' ? byId(sid) : null)
    || swarmMcpCandidates().find(t => t.id === sid);
  const spec = swarmBuildMccMcpSpec(s);
  if (!spec) {
    toast('Serveur MCP Control introuvable ou sans endpoint exploitable', 'err', 2600);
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
  const gwUrl = swarmGatewayMcpUrl();
  await swarmAgentMcpWriteEntry(
    'upsert',
    'mcp-control',
    {type: 'http', url: gwUrl},
    {url: gwUrl},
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
        <span class="d-meta-pill">${esc(String(profiles.length))} profil(s)</span>
        <span class="d-meta-pill">${esc(String(connectedCount))} connect&eacute;(s)</span>
        <span class="d-meta-pill">${esc(String(runningCount))} fen&ecirc;tre(s)</span>
        <span class="d-meta-pill">${esc(String(linkedCount))} agent(s) li&eacute;(s)</span>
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
    return `<span class="tag sw-busy" title="${esc(String(updates))} mise(s) \u00e0 jour disponible(s)">${esc(String(updates))} MAJ</span>`;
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
    ${isRemoteScope ? `<span class="d-meta-pill">${esc(String(allAgents.length))} agent(s) sur cet h&ocirc;te</span>` : `<span class="d-meta-pill">${esc(String(allAgents.length))} agent(s) locaux</span>`}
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
      sub: `${hermesProfiles.length} profil(s)${hermesMeta.active_profile ? ' \u00b7 \u25c6 ' + hermesMeta.active_profile : ''} \u00b7 ${allAgents.filter(a => a.runner === 'hermes').length} agent(s)`,
    },
    {
      id: 'antigravity',
      title: 'Antigravity',
      meta: agyMeta,
      sub: `${swarmAgyAuthLabel(agyMeta.auth_mode)} \u00b7 ${agyModels.length} mod\u00e8le(s)`,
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
      sub: `${acProfiles.length} profil(s) \u00b7 ${acMeta.connected || 0} connect\u00e9(s) \u00b7 ${acMeta.running || 0} fen\u00eatre(s)`,
    },
    {
      id: 'opencode',
      title: 'OpenCode',
      meta: ocMeta,
      sub: `${ocFreeModels.length} gratuit(s) / ${ocModels.length} mod\u00e8le(s) \u00b7 ${allAgents.filter(a => a.runner === 'opencode').length} agent(s)`,
    },
    {
      id: 'grokbot',
      title: 'Grokbot',
      meta: gbMeta,
      sub: `${gbMeta.has_api_key ? 'XAI_API_KEY OK' : 'XAI_API_KEY absent'} \u00b7 ${allAgents.filter(a => a.runner === 'grokbot').length} agent(s)`,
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
            <span class="d-meta-pill">${esc(String(hermesProfiles.length))} profil(s) locaux</span>
            <span class="d-meta-pill">${esc(String(linkedHermes.size))} agent(s) Swarm Hermes</span>
            ${authProvs.length ? `<span class="tag sw-idle">${esc(String(authProvs.length))} provider(s) auth${totalPool > 0 ? ' \u00b7 ' + esc(String(totalPool)) + ' cl\u00e9(s) pool' : ''}</span>` : ''}
          </div>
          ${authProvs.length ? `<div class="sw-preset-row"><span>Providers auth.json :</span>${authProvs.map(pr => {
            const pc = Number(pr.pool_count) || 0;
            const ac = Number(pr.active_count) || 0;
            const types = Array.isArray(pr.auth_types) && pr.auth_types.length ? pr.auth_types.join('/') : '';
            const suffix = pc > 0 ? ` (${ac}/${pc})` : (types ? ` (${types})` : '');
            return `<span class="d-meta-pill" title="${esc(pr.name + suffix)}">${esc(pr.name)}${esc(suffix)}</span>`;
          }).join('')}</div>` : ''}
          ${sharedEnv.length ? `<details class="fold sw-fold" data-fold="sw-hermes-env"${swarmFoldOpen('sw-hermes-env', false) ? ' open' : ''}><summary>Cl&eacute;s .env partag&eacute;es <span class="sw-lbl-hint">${esc(String(sharedEnv.length))} cl&eacute;(s), valeurs masqu&eacute;es</span></summary><div class="sw-preset-row">${sharedEnv.map(k => `<span class="d-meta-pill">${esc(k)} \u00b7 ***</span>`).join('')}</div></details>` : ''}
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
            <span class="d-meta-pill">${esc(String(agyModels.length))} mod&egrave;le(s)${agyMeta.models_live ? ' (live)' : ''}</span>
            <span class="d-meta-pill">${esc(String(skills.length))} skill(s) globaux</span>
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
          <span class="d-meta-pill">${esc(String(ocFreeModels.length))} mod\u00e8le(s) gratuit(s)</span>
          <span class="d-meta-pill">${esc(String(ocModels.length))} mod\u00e8le(s) total</span>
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
      toast(avail > 0 ? `${avail} mise(s) \u00e0 jour disponible(s)` : 'Tous les harnais v\u00e9rifi\u00e9s sont \u00e0 jour', 'ok', 2800);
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

function renderSwarmQuickGuide(insts, ress, agents) {
  const harnessOk = ['hermes', 'claude', 'antigravity', 'autoclaw', 'opencode', 'grokbot'].some(k => swarmHarnessMetaFor(k).installed !== false);
  const step1Done = harnessOk;
  const step2Done = agents.length > 0;
  const step3Done = ress.some(r => r.state === 'UP');
  return `<div class="sw-guide">
    <div class="sw-guide-head">
      <div class="sw-guide-title">${ic('star')} <b>D&eacute;marrer avec Swarm Control en 3 &eacute;tapes</b></div>
      <button type="button" data-act="swarm-guide-toggle" title="Masquer ce guide">Masquer</button>
    </div>
    <div class="sw-guide-grid">
      <div class="sw-guide-step ${step1Done ? 'is-done' : ''}">
        <div class="sw-guide-num">${step1Done ? ic('check') : '1'}</div>
        <div class="sw-guide-body">
          <b>1. V&eacute;rifier un moteur IA (Harnais)</b>
          <p>Hermes, Claude Code, Antigravity ou Zcode : v&eacute;rifiez la version et vos comptes connect&eacute;s.</p>
          <button type="button" data-act="swarm-tab" data-tab="harnesses">Ouvrir Harnais &amp; Comptes</button>
        </div>
      </div>
      <div class="sw-guide-step ${step2Done ? 'is-done' : ''}">
        <div class="sw-guide-num">${step2Done ? ic('check') : '2'}</div>
        <div class="sw-guide-body">
          <b>2. Cr&eacute;er votre premier agent</b>
          <p>Choisissez un mod&egrave;le pr&ecirc;t &agrave; l'emploi (Codeur, Explorateur, Discord&hellip;) et personnalisez son r&ocirc;le.</p>
          <button type="button" class="primary" data-act="swarm-quick-create">+ Cr&eacute;er un agent</button>
        </div>
      </div>
      <div class="sw-guide-step ${step3Done ? 'is-done' : ''}">
        <div class="sw-guide-num">${step3Done ? ic('check') : '3'}</div>
        <div class="sw-guide-body">
          <b>3. D&eacute;marrer, discuter ou lancer en parall&egrave;le</b>
          <p>D&eacute;marrez un agent en r&eacute;sident (actif en continu avec m&eacute;moire) ou lancez plusieurs t&acirc;ches &agrave; la fois.</p>
          <div class="sw-toolbar">
            <button type="button" data-act="swarm-tab" data-tab="console">Console</button>
            <button type="button" data-act="swarm-tab" data-tab="runs">Parall&egrave;le</button>
          </div>
        </div>
      </div>
    </div>
  </div>`;
}

function swarmToggleGuide() {
  const insts = (swarmData && swarmData.instances) || [];
  const agents = swarmAllAgents();
  const currentlyOpen = swarmGuideOpen === null
    ? (insts.length === 0 || agents.length === 0)
    : Boolean(swarmGuideOpen);
  swarmGuideOpen = !currentlyOpen;
  renderSwarmView(false);
}

function swarmKpiJump(target) {
  if (target === 'agents') {
    swarmFilterState = 'all';
    swarmSetTab('agents');
  } else if (target === 'residents') {
    const ress = (swarmData && swarmData.residents) || [];
    if (ress.length > 0) {
      swarmSetTab('hive');
    } else {
      swarmFilterState = 'all';
      swarmSetTab('agents');
    }
  } else if (target === 'runs') {
    swarmSetTab('runs');
  } else {
    swarmSetTab('hive');
  }
}

function swarmOpenInstTab(instId, tab) {
  if (instId) {
    swarmSelectedInst = instId;
    swarmFilterAllInsts = false;
    swarmNewInst = instId;
  }
  swarmInspectedAgent = null;
  swarmSetTab(tab || 'agents');
}

function swarmHiveCtx(ev) {
  if (ev) {
    ev.preventDefault();
    ev.stopPropagation();
  }
  const st = (state && state.swarm_stats) || {instances: 0, residents: 0, up: 0};
  const nCtrl = st.instances || 0;
  const nRes = st.residents || 0;
  const srvs = (state && Array.isArray(state.servers)) ? state.servers : [];
  const ctrls = srvs.filter(s => s.swarm_kind === 'instance');
  const openTab = (tab) => {
    if (activeView !== 'swarm') {
      openSwarmView(tab);
    } else {
      swarmSetTab(tab);
    }
  };
  const items = [];
  const add = (lbl, fn, dis) => items.push({lbl, fn, dis: !!dis});

  items.push({
    lbl: ic('activity') + ' Essaim Swarm \u00b7 ' + nCtrl + ' contr\u00f4leur' + (nCtrl > 1 ? 's' : '') + ' \u00b7 ' + nRes + ' r\u00e9sid.',
    fn: () => {},
    dis: true,
    hdr: true,
  });
  add('\u2014', null, false);
  add(ic('activity') + ' Vue d\u2019ensemble (Topologie & A2A)', () => openTab('hive'));
  add(ic('monitor') + ' Agents (configur\u00e9s & cr\u00e9ation)', () => openTab('agents'));
  add(ic('play') + ' + Cr\u00e9er un nouvel agent', () => {
    if (activeView !== 'swarm') openSwarmView('agents');
    swarmQuickCreate('');
  }, nCtrl === 0);
  add(ic('lock') + ' Harnais & Comptes (Local / SSH)', () => openTab('harnesses'));
  add(ic('terminal') + ' Console & Config', () => openTab('console'));
  add(ic('zap') + ' Runs & Parall\u00e8le', () => openTab('runs'));

  if (ctrls.length) {
    add('\u2014', null, false);
    items.push({
      lbl: ic('gear') + ' Contr\u00f4leurs Swarm-control (' + ctrls.length + ')',
      fn: () => {},
      dis: true,
      hdr: true,
    });
    for (const c of ctrls.slice(0, 8)) {
      const hostTag = (c.transport_info && c.transport_info.host && !isLoopbackHost(c.transport_info.host))
        ? ' \u00b7 ' + c.transport_info.host
        : ' \u00b7 local';
      const up = c.state === 'UP';
      add(
        ic('gear') + ' ' + esc(c.label) + ' (' + (up ? 'UP' : esc(c.state)) + esc(hostTag) + ')',
        () => select(c.id)
      );
    }
  }
  add('\u2014', null, false);
  add(ic('refresh') + ' Actualiser l\u2019essaim', () => swarmRefresh(false));
  add(ic('search') + ' Scanner les ports locaux (23080\u201323099)', () => act('scan'));
  add(ic('star') + ' Afficher / Masquer le Guide 3 \u00e9tapes', () => {
    if (activeView !== 'swarm') openSwarmView('hive');
    swarmToggleGuide();
  });
  showMenu(ev, items);
}

function swarmMcpConfigJson(srv, fallbackName, fallbackUrl) {
  if (srv && typeof mcpJson === 'function') {
    return mcpJson(srv);
  }
  const url = String(fallbackUrl || '').trim();
  if (!url) return '';
  const key = String(fallbackName || 'agent')
    .toLowerCase()
    .replace(/[^a-z0-9_-]+/g, '-')
    .replace(/^-+|-+$/g, '') || 'agent';
  return JSON.stringify({mcpServers: {[key]: {type: 'http', url}}}, null, 2);
}

function swarmInstCtx(ev, instId) {
  if (ev) {
    ev.preventDefault();
    ev.stopPropagation();
  }
  const insts = (swarmData && swarmData.instances) || [];
  const inst = insts.find(i => i.id === instId);
  if (!inst) return;
  const srv = (state && state.servers ? state.servers : []).find(x => x.id === instId) || null;
  const up = inst.state === 'UP';
  const agCount = (inst.agents || []).length;
  const runCount = (inst.runs || []).length;
  const items = [];
  const add = (lbl, fn, dis) => items.push({lbl, fn, dis: !!dis});

  items.push({
    lbl: ic('activity') + ' Orchestrateur ' + esc(inst.label) + (inst.version ? ' \u00b7 v' + esc(inst.version) : '') + (up ? ' (EN LIGNE)' : ' (' + esc(inst.state) + ')'),
    fn: () => {},
    dis: true,
    hdr: true,
  });
  add('\u2014', null, false);

  // Onglets fonctionnels relatifs à cet orchestrateur
  add(ic('monitor') + ' Voir les agents (' + agCount + ')', () => swarmOpenInstTab(inst.id, 'agents'));
  add(ic('play') + ' + Cr\u00e9er un nouvel agent ici', () => swarmQuickCreate(inst.id), !up);
  add(ic('zap') + ' Runs & T\u00e2ches parall\u00e8les' + (runCount ? ' (' + runCount + ' en cours)' : ''), () => swarmOpenInstTab(inst.id, 'runs'));
  add(ic('terminal') + ' Console & Config des agents', () => swarmOpenInstTab(inst.id, 'console'));
  add(ic('lock') + ' Harnais & Comptes (Hermes, Claude\u2026)', () => swarmSetTab('harnesses'));
  add('\u2014', null, false);

  // Configuration de l'orchestrateur lui-même
  add(ic('gear') + ' Ouvrir la fiche MCP compl\u00e8te', () => select(inst.id));
  if (srv && srv.origin !== 'seed' && (srv.transport === 'http' || srv.transport === 'stdio')) {
    add(ic('lock') + ' Configurer les acc\u00e8s / identifiants\u2026', () => configureServerCredentials(inst.id));
  }
  if (srv && srv.origin !== 'seed' && srv.transport === 'http' && srv.can_start) {
    add(ic('terminal') + ' Variables d\u2019environnement\u2026', () => configureEnvServer(inst.id, 'local'));
  }
  add('\u2014', null, false);

  // Contrôle & utilitaires
  if (srv && srv.can_start) {
    add(up ? ic('stop') + ' Arr\u00eater l\u2019orchestrateur' : ic('play') + ' D\u00e9marrer l\u2019orchestrateur',
        () => act(up ? 'kill' : 'start', inst.id));
  }
  add(ic('refresh') + ' Actualiser / Sonder maintenant', () => { act('refresh', inst.id); swarmRefresh(false); });
  const instMcpCfg = swarmMcpConfigJson(srv, inst.label || inst.id, inst.url);
  if (instMcpCfg) {
    add(ic('terminal') + ' Copier la config MCP (JSON)', () => copyText(instMcpCfg));
  }
  if (inst.url) {
    add(ic('link') + ' Copier l\u2019URL MCP', () => copyText(inst.url));
  }
  if (srv) {
    const p = srvPaths(srv);
    if (p.abs || p.workdir) {
      add(ic('external') + ' Ouvrir le dossier dans l\u2019explorateur', () => openInExplorer(p.abs || p.workdir));
    }
  }
  showMenu(ev, items);
}

function swarmResCtx(ev, serverId) {
  if (ev) {
    ev.preventDefault();
    ev.stopPropagation();
  }
  const ress = (swarmData && swarmData.residents) || [];
  const r = ress.find(x => x.id === serverId);
  if (!r) return;
  const st = swarmResidentLive[r.id] || r.status || {};
  const agName = r.agent || r.label;
  const up = r.state === 'UP';
  const matchedAg = swarmAllAgents().find(a => (a.name || '').toLowerCase() === String(agName || '').toLowerCase()) || null;
  const items = [];
  const add = (lbl, fn, dis) => items.push({lbl, fn, dis: !!dis});

  items.push({
    lbl: ic('monitor') + ' Agent r\u00e9sident ' + esc(agName) + (st.runner ? ' (' + esc(st.runner) + ')' : ''),
    fn: () => {},
    dis: true,
    hdr: true,
  });
  add('\u2014', null, false);
  add(ic('terminal') + ' Dialoguer dans la Console', () => swarmOpenConsole('res:' + r.id, agName, matchedAg ? matchedAg._instanceId : ''));
  if (matchedAg) {
    add(ic('gear') + ' G\u00e9rer l\u2019agent (Prompt, Mod\u00e8le, MCP, Skills)', () => swarmInspectAgent(matchedAg._instanceId, matchedAg.name, matchedAg.runner || ''));
  }
  if (up) {
    add(ic('activity') + ' Afficher / Masquer les logs du tour', () => swarmToggleResLogs(r.id));
    if (swarmResHasCap(r.id, 'has_memory', 'memory_search')) {
      add(ic('search') + ' Ouvrir la m\u00e9moire de l\u2019agent', () => swarmToggleResMemory(r.id));
    }
    if (swarmResHasCap(r.id, 'has_reload', 'reload')) {
      add(ic('refresh') + ' Recharger .env', () => swarmResReload(r.id));
    }
  }
  const srv = (state && state.servers ? state.servers : []).find(x => x.id === r.id) || null;
  const resMcpCfg = swarmMcpConfigJson(srv, agName, r.url);
  add('\u2014', null, false);
  add(ic('gear') + ' Ouvrir la fiche MCP', () => select(r.id));
  if (resMcpCfg) add(ic('terminal') + ' Copier la config MCP (JSON)', () => copyText(resMcpCfg));
  if (r.url) add(ic('link') + ' Copier l\u2019URL MCP', () => copyText(r.url));
  if (up) {
    add(ic('stop') + ' Stopper cet agent r\u00e9sident', () => swarmResStop(r.id, false));
  }
  showMenu(ev, items);
}

function swarmAgentCtx(ev, instId, agentName, runner) {
  if (ev) {
    ev.preventDefault();
    ev.stopPropagation();
  }
  const ag = swarmAllAgents().find(a =>
    a._instanceId === instId && (a.name || '').toLowerCase() === String(agentName || '').toLowerCase()
  );
  if (!ag) return;
  const matchedRes = swarmFindResidentFor(ag.name, ag._instanceId);
  const isRes = Boolean(ag.resident || (matchedRes && matchedRes.state === 'UP'));
  const consoleTgt = matchedRes ? 'res:' + matchedRes.id : 'inst:' + ag._instanceId + ':' + ag.name;
  const items = [];
  const add = (lbl, fn, dis) => items.push({lbl, fn, dis: !!dis});

  items.push({
    lbl: ic('monitor') + ' Agent ' + esc(ag.name) + (ag.runner ? ' (' + esc(ag.runner) + ')' : ''),
    fn: () => {},
    dis: true,
    hdr: true,
  });
  add('\u2014', null, false);
  add(ic('gear') + ' G\u00e9rer (Prompt, Mod\u00e8le, MCP, Skills)', () => swarmInspectAgent(ag._instanceId, ag.name, ag.runner || ''));
  add(ic('terminal') + ' Dialoguer dans la Console', () => swarmOpenConsole(consoleTgt, ag.name, ag._instanceId));
  if (ag.runner !== 'autoclaw') {
    if (isRes) {
      add(ic('stop') + ' Stopper le r\u00e9sident', () => swarmAgentStop(ag._instanceId, ag.name, ag.runner || ''));
    } else {
      add(ic('play') + ' D\u00e9marrer en r\u00e9sident', () => swarmAgentStart(ag._instanceId, ag.name, ag.runner || ''));
    }
  }
  if (SWARM_NATIVE_RUNNERS.includes(ag.runner)) {
    add(ic('lock') + ' Ouvrir le harnais ' + esc(ag.runner), () => swarmOpenHarness(ag.runner));
  }
  const resSrv = matchedRes
    ? ((state && state.servers ? state.servers : []).find(x => x.id === matchedRes.id) || null)
    : null;
  const resUrl = (ag.resident && ag.resident.url) || (matchedRes && matchedRes.url) || '';
  const agMcpCfg = swarmMcpConfigJson(resSrv, ag.name, resUrl);
  add('\u2014', null, false);
  if (agMcpCfg) {
    add(ic('terminal') + ' Copier la config MCP (JSON)', () => copyText(agMcpCfg));
  } else {
    add(ic('terminal') + ' Copier la config MCP (JSON) (r\u00e9sident OFF)', () => {}, true);
  }
  if (resUrl) {
    add(ic('link') + ' Copier l\u2019URL MCP', () => copyText(resUrl));
  }
  add('\u2014', null, false);
  add(ic('trash') + ' Supprimer l\u2019agent', () => swarmAgentDelete(ag._instanceId, ag.name, ag.runner || ''));
  showMenu(ev, items);
}

document.addEventListener('contextmenu', (ev) => {
  const t = ev.target && ev.target.closest ? ev.target : null;
  if (!t || activeView !== 'swarm') return;
  const instNode = t.closest('.sw-node.is-inst[data-inst]');
  if (instNode) {
    swarmInstCtx(ev, instNode.dataset.inst);
    return;
  }
  const resNode = t.closest('.sw-node.is-res[data-resid]');
  if (resNode) {
    swarmResCtx(ev, resNode.dataset.resid);
    return;
  }
  const agCard = t.closest('.sw-card[data-name][data-inst]');
  if (agCard) {
    swarmAgentCtx(ev, agCard.dataset.inst, agCard.dataset.name, agCard.dataset.runner || '');
  }
});

document.addEventListener('dblclick', (ev) => {
  const t = ev.target && ev.target.closest ? ev.target : null;
  if (!t || activeView !== 'swarm') return;
  if (t.closest('button, a, input, select, textarea, summary, [data-act], .sw-res-drawer, .sw-logs-box, pre, code')) return;
  const instNode = t.closest('.sw-node.is-inst[data-inst]');
  if (instNode && typeof select === 'function') {
    ev.preventDefault();
    if (window.getSelection) window.getSelection().removeAllRanges();
    select(instNode.dataset.inst);
    return;
  }
  const resNode = t.closest('.sw-node.is-res[data-resid]');
  if (resNode && typeof select === 'function') {
    ev.preventDefault();
    if (window.getSelection) window.getSelection().removeAllRanges();
    select(resNode.dataset.resid);
    return;
  }
  const compNode = t.closest('.sw-node.is-res[data-name][data-inst]');
  if (compNode) {
    ev.preventDefault();
    if (window.getSelection) window.getSelection().removeAllRanges();
    swarmInspectAgent(compNode.dataset.inst, compNode.dataset.name, compNode.dataset.runner || '');
  }
});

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
  } else if (t.id === 'swPromptEditor' && (ev.key === 's' || ev.key === 'S') && (ev.ctrlKey || ev.metaKey)) {
    ev.preventDefault();
    swarmSavePrompt();
  } else if (t.id === 'swSkillEditor' && (ev.key === 's' || ev.key === 'S') && (ev.ctrlKey || ev.metaKey)) {
    ev.preventDefault();
    swarmSaveSkill();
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
  if (!t) return;
  if (t.id === 'swCfgEditor' && !swarmCfgDirty) {
    swarmCfgDirty = true;
    const lbl = document.querySelector('label[for="swCfgEditor"] .sw-toolbar');
    if (lbl && !document.getElementById('swCfgDirtyBadge')) {
      const b = document.createElement('span');
      b.className = 'tag sw-busy';
      b.id = 'swCfgDirtyBadge';
      b.textContent = 'non enregistr\u00e9';
      lbl.prepend(b);
    }
  } else if (t.id === 'swPromptEditor' && !swarmPromptDirty) {
    swarmPromptDirty = true;
    const meta = document.querySelector('.sw-agent-ws .sw-editor-meta');
    if (meta && !document.getElementById('swPromptDirtyBadge')) {
      const b = document.createElement('span');
      b.className = 'tag sw-busy';
      b.id = 'swPromptDirtyBadge';
      b.textContent = 'non enregistr\u00e9';
      meta.appendChild(b);
    }
  } else if (t.id === 'swSkillEditor' && !swarmSkillDirty) {
    swarmSkillDirty = true;
    const meta = document.querySelector('.sw-agent-ws .sw-editor-meta');
    if (meta && !document.getElementById('swSkillDirtyBadge')) {
      const b = document.createElement('span');
      b.className = 'tag sw-busy';
      b.id = 'swSkillDirtyBadge';
      b.textContent = 'non enregistr\u00e9';
      meta.appendChild(b);
    }
  }
});

/* Menu « ⋯ » de l'en-tête : fermeture au clic extérieur et sur Échap (comportement de menu attendu). */
document.addEventListener('click', ev => {
  document.querySelectorAll('details.sw-more[open]').forEach(d => {
    if (!d.contains(ev.target)) d.open = false;
  });
});
document.addEventListener('keydown', ev => {
  if (ev.key !== 'Escape') return;
  const open = document.querySelector('details.sw-more[open]');
  if (!open) return;
  open.open = false;
  const sum = open.querySelector('summary');
  if (sum) sum.focus();
});
