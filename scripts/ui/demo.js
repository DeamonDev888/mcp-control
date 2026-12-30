// Environnement de démonstration isolé pour les captures du README.
// Lance de faux serveurs MCP, un vrai swarm-control (faux runner), le moteur MCP Control
// et Edge sans fenêtre ; reste en vie jusqu'à ce que le fichier `stop` apparaisse.
const http = require('http'), fs = require('fs'), os = require('os'), path = require('path');
const { spawn } = require('child_process');

const ROOT = path.join(os.tmpdir(), 'mcc-demo-ui');
const MCC = path.join(__dirname, '..', '..');
// Dossier `target/release` de swarm-control, compilé avec `--example fake_cli`.
const SW = process.env.SWARM_RELEASE;
const EDGE = process.env.EDGE_BIN || 'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe';
if (!SW) { console.error('SWARM_RELEASE manquant : voir scripts/ui/README.md'); process.exit(2); }
fs.rmSync(ROOT, { recursive: true, force: true });
const home = path.join(ROOT, 'home'), ws = path.join(ROOT, 'workspace'), reg = path.join(home, 'litemcp-registry');
for (const d of [home, ws, reg, path.join(home, 'hermes', 'profiles'), path.join(home, 'AppData', 'Roaming'), path.join(home, 'AppData', 'Local')]) fs.mkdirSync(d, { recursive: true });
const children = [];
const env = { ...process.env, USERPROFILE: home, HOME: home, TEMP: home, TMP: home,
  APPDATA: path.join(home, 'AppData', 'Roaming'), LOCALAPPDATA: path.join(home, 'AppData', 'Local') };
for (const k of Object.keys(env)) if (/^(ANTHROPIC|OPENAI|SWARM|MCC|OVERMIND|HERMES|CLAUDE)/i.test(k)) delete env[k];

const tool = (name, description, props) => ({ name, description,
  inputSchema: { type: 'object', properties: Object.fromEntries(Object.entries(props).map(([k, t]) => [k, { type: t }])), required: Object.keys(props).slice(0, 1) } });

const FAKES = [
  { label: 'notes', port: 18787, name: 'notes-litemcp', version: '1.4.2', tools: [
    tool('note_create', 'Crée une note', { titre: 'string', texte: 'string' }), tool('note_search', 'Cherche dans les notes', { requete: 'string', limite: 'integer' }),
    { name: 'note_publish', description: 'Publie une note vers un canal', inputSchema: { type: 'object', required: ['id', 'canal'], properties: {
      id: { type: 'string', description: 'Identifiant de la note' }, canal: { type: 'string', enum: ['equipe', 'public', 'prive'], description: 'Où publier' },
      notifier: { type: 'boolean', default: true, description: 'Prévenir les abonnés' }, priorite: { type: 'integer', default: 2 },
      etiquettes: { type: 'array', items: { type: 'string' } }, message: { type: 'string', description: 'Texte d’accompagnement' } } } },
    tool('note_read', 'Lit une note', { id: 'string' }), tool('note_update', 'Modifie une note', { id: 'string', texte: 'string' }),
    tool('note_delete', 'Supprime une note', { id: 'string' }), tool('note_tags', 'Liste les étiquettes', {}), tool('note_export', 'Exporte en Markdown', { dossier: 'string' })] },
  { label: 'meteo', port: 18001, name: 'fastmcp-python', version: '2.1.0', n: ['previsions', 'alertes', 'vent', 'marees', 'uv'] },
  { label: 'agenda', port: 13142, name: 'fastmcp-typescript', version: '1.2.0', n: ['lister', 'creer', 'deplacer', 'annuler', 'inviter', 'libre'] },
  { label: 'recherche', port: 18090, name: 'mcp-go', version: '0.9.3', n: ['web', 'images', 'actualites', 'resumer'] },
  { label: 'facturation', port: 18085, name: 'spring-ai', version: '3.0.1', n: ['devis', 'facture', 'relance', 'tva', 'export', 'clients'] },
  { label: 'traduction', port: 15200, name: 'csharp-sdk', version: '1.1.0', n: ['traduire', 'detecter', 'glossaire', 'relire'] },
];

function serveFake(f) {
  const tools = f.tools || f.n.map(n => tool(`${f.label}_${n}`, `${n} (${f.label})`, { requete: 'string' }));
  http.createServer((q, s) => {
    let body = '';
    q.on('data', d => body += d);
    q.on('end', () => {
      if (q.method === 'GET') { const h = f.label === 'notes' && q.url === '/health'; s.writeHead(h ? 200 : 405); return s.end(h ? 'ok' : ''); }
      let r; try { r = JSON.parse(body); } catch { s.writeHead(400); return s.end(); }
      if (r.id === undefined) { s.writeHead(202); return s.end(); }
      const info = { name: f.name, version: f.version };
      const result = r.method === 'initialize' ? { protocolVersion: f.label === 'notes' ? '2026-07-28' : '2025-06-18', capabilities: { tools: {} }, serverInfo: info }
        : r.method === 'tools/list' ? { tools }
        : r.method === 'tools/call' ? { content: [{ type: 'text', text: '{"ok":true}' }] } : {};
      s.writeHead(200, { 'Content-Type': 'application/json' });
      s.end(JSON.stringify({ jsonrpc: '2.0', id: r.id, result }));
    });
  }).listen(f.port, '127.0.0.1');
}

function mcp(port, method, params, name) {
  params._meta = { 'io.modelcontextprotocol/protocolVersion': '2026-07-28', 'io.modelcontextprotocol/clientCapabilities': {} };
  const headers = { 'Content-Type': 'application/json', Accept: 'application/json', 'MCP-Protocol-Version': '2026-07-28', 'Mcp-Method': method };
  if (name) headers['Mcp-Name'] = name;
  return fetch(`http://127.0.0.1:${port}/mcp`, { method: 'POST', headers, body: JSON.stringify({ jsonrpc: '2.0', id: 1, method, params }) }).then(r => r.json());
}
const call = (name, args) => mcp(18095, 'tools/call', { name, arguments: args }, name);
const sleep = ms => new Promise(r => setTimeout(r, ms));
function start(exe, args, extra, log) {
  const c = spawn(exe, args, { env: { ...env, ...extra }, cwd: ROOT, windowsHide: true });
  const out = fs.createWriteStream(path.join(ROOT, log));
  c.stdout.pipe(out); c.stderr.pipe(out); children.push(c); return c;
}

(async () => {
  FAKES.forEach(serveFake);
  http.createServer((q, s) => s.end('ok')).listen(32100, '127.0.0.1'); // PORT-ONLY

  const cli = `${SW}/examples/fake_cli.exe`;
  const swEnv = { CLAUDE_BIN: cli, HERMES_BIN: cli, AGY_BIN: cli, OPENCODE_BIN: cli, GROKBOT_BIN: cli, AUTOCLAW_BIN: cli, AUTOCLAW_ENGINE: cli,
    HERMES_HOME: path.join(home, 'hermes'), SWARM_AGENT_PORT: '0', SWARM_SKIP_AGENT_BUILD: '1', ANTHROPIC_AUTH_TOKEN: 'demo-token' };
  start(`${SW}/swarm-control.exe`, ['--port', '18095', '--workspace', ws], swEnv, 'swarm.log');
  await sleep(2000);
  const agents = [['coordinator', 'claude', 'coordinator'], ['coder', 'claude', 'coder'], ['verifier', 'claude', 'verifier'],
    ['explorer', 'hermes', 'explorer'], ['monitor', 'hermes', 'monitor'], ['google', 'antigravity', 'google']];
  for (const [n, runner, cls] of agents) {
    const r = await call('create_agent', { name: n, runner, class: cls, prompt: `Tu es l'agent ${n} de l'essaim de démonstration.` });
    if (r.error || r.result?.isError) console.log('create', n, JSON.stringify(r).slice(0, 300));
  }
  const residents = {};
  for (const n of ['coordinator', 'coder']) {
    const r = await call('agent_resident', { action: 'start', name: n });
    const doc = r.result?.structuredContent || {};
    residents[n] = Number(new URL(doc.url).port);
  }
  await call('run_agent', { runner: 'claude', agentName: 'coordinator', prompt: 'Répartis la revue du module de facturation.' });
  await call('run_agent', { runner: 'claude', agentName: 'coder', prompt: 'Ajoute un test sur la TVA intracommunautaire.' });
  await call('run_agent', { tasks: [
    { runner: 'claude', agentName: 'verifier', prompt: 'Relis le correctif de facturation.' },
    { runner: 'hermes', agentName: 'explorer', prompt: 'Cherche la documentation de l\'API météo.' }], background: true });

  const http_ = (id, port, extra = {}) => ({ id, label: id, transport: 'http', port, path: '/mcp', enabled: true, ...extra });
  const config = {
    servers: [
      ...FAKES.map(f => http_(f.label, f.port, f.label === 'notes' ? { tools_disabled: ['note_delete'] } : {})),
      http_('swarm-control', 18095), http_('swarm-coordinator', residents.coordinator), http_('swarm-coder', residents.coder),
      http_('api-interne', 32100), http_('fichiers', 32101), http_('archives', 32102, { enabled: false }),
    ],
    settings: { refresh_secs: 15, scan_from: 3000, scan_to: 3000, ui_port: 5191, ui_bind: '127.0.0.1', network_enabled: false,
      network_ports: [5090], api_access: null, allowed_origins: [], removed_seeds: [], server_order: [], autostart: false, ssh_hosts: [] },
  };
  const cfg = path.join(ROOT, 'config.json');
  fs.writeFileSync(cfg, JSON.stringify(config, null, 2));
  start(`${MCC}/target/release/mcp-control.exe`, [], { MCC_CONFIG: cfg, MCC_NO_LOCAL_DISCOVERY: '1', MCC_KEYRING_SERVICE: '',
    MCC_AUTOSTART_KEY: 'HKCU\\Software\\mcp-control-shots', MCC_LITEMP_REGISTRY: reg }, 'mcc.log');

  let url;
  for (let i = 0; i < 100 && !url; i++) {
    await sleep(200);
    url = (fs.readFileSync(path.join(ROOT, 'mcc.log'), 'utf8').match(/\[session\] (\S+)/) || [])[1];
  }
  if (!url) throw new Error('pas d\'URL de session');
  start(EDGE, ['--headless=new', '--remote-debugging-port=9333',
    `--user-data-dir=${path.join(ROOT, 'edge')}`, '--no-first-run', '--hide-scrollbars', '--window-size=1320,790', 'about:blank'], {}, 'edge.log');
  await sleep(2500);
  fs.writeFileSync(path.join(ROOT, 'ready.json'), JSON.stringify({ url, residents }));
  console.log('prêt', JSON.stringify(residents));
  setInterval(() => { if (fs.existsSync(path.join(ROOT, 'stop'))) shutdown(0); }, 500);
  setTimeout(() => shutdown(0), 30 * 60e3);
})().catch(e => { console.error(e); shutdown(1); });

function shutdown(code) {
  for (const c of children.reverse()) spawn('taskkill', ['/PID', String(c.pid), '/T', '/F']);
  setTimeout(() => process.exit(code), 1500);
}
