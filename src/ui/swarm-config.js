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

/* ===== Point de vue de l'agent =====
   Une adresse MCP est lue par la machine où tourne l'agent, pas par celle qui affiche
   cette page : `127.0.0.1` et la commande du pont n'y désignent pas la même chose. */
function swarmAgentMachine() {
  const inst = ((swarmData && swarmData.instances) || []).find(i => i.id === swarmSelectedInst);
  return swarmInstMachine(inst);
}
const swarmSameMachine = (a, b) => normHostKey(a) === normHostKey(b);
const swarmMachineName = m => m === 'local' ? 'ce poste' : m;
function swarmUrlHost(url) {
  try { return new URL(url).hostname.toLowerCase(); } catch (_) { return ''; }
}
/* Moteur MCP Control joignable en loopback depuis `machine` ; null s'il n'y tourne pas. */
function swarmEngineOn(machine) {
  if (machine === 'local') {
    return {cmd: (state && state.bridge_command) || 'mcp-control', origin: window.location.origin};
  }
  const h = ((state && state.settings && state.settings.ssh_hosts) || []).find(x => swarmSameMachine(x.ip, machine));
  const st = h && h.status;
  if (!st || !st.cli_running || !st.cli_path) return null;
  return {cmd: st.cli_path, origin: 'http://127.0.0.1:' + (st.cli_port || 5090)};
}
/* Origine de CE moteur vue du réseau ; '' s'il n'écoute qu'en loopback ou si son IP est inconnue. */
function swarmLanOrigin() {
  const bind = String((state && state.settings && state.settings.ui_bind) || '');
  const wild = bind === '0.0.0.0' || bind === '::';
  const host = wild ? window.location.hostname : bind;
  if (!host || isLoopbackHost(host)) return '';
  return window.location.protocol + '//' + hostForUrl(host.replace(/^\[|\]$/g, '')) + ':' + window.location.port;
}
function swarmHttpSpec(url) {
  return {modeTag: 'HTTP', endpoint: url, jsonSpec: {type: 'http', url}, hermesSpec: {url}};
}
function swarmBridgeSpec(cmd, url) {
  const mk = () => ({command: cmd, args: ['bridge', '--url', url]});
  return {modeTag: 'HYBRIDE', endpoint: url, jsonSpec: mk(), hermesSpec: mk()};
}
/* Machine d'un candidat MCP : 'local' ou l'hôte distant. */
function swarmTargetMachine(s) {
  if (s._peer) return s._peer;
  if (s.transport_info) return hostOf(s);
  const h = swarmUrlHost(s.url);
  return (!h || isLoopbackHost(h)) ? 'local' : h;
}
function swarmPeerServers(machine) {
  if (machine === 'local') return [];
  const peer = ((state && state.peers) || []).find(p => swarmSameMachine(p.ip, machine));
  return (peer && Array.isArray(peer.servers)) ? peer.servers : [];
}
const swarmPeerOwnPort = ps => (ps.transport === 'http' && ps.transport_info
  && (!ps.transport_info.host || isLoopbackHost(ps.transport_info.host) || ps.transport_info.host === '0.0.0.0'))
  ? ps.transport_info.port : 0;

/* Accès au résident d'un agent `machine` → `target` ; {reason} si aucun chemin n'existe. */
function swarmAgentLinkSpec(directUrl, res, target, machine) {
  const direct = String(directUrl || '').trim();
  if (direct && (swarmSameMachine(target, machine) || !isLoopbackHost(swarmUrlHost(direct)))) {
    return swarmHttpSpec(direct);
  }
  let port = '';
  try { port = String(new URL(direct).port); } catch (_) {}
  const live = (res && byId(res.id)) || (port && ((state && state.servers) || []).find(s =>
    s.transport === 'http' && s.transport_info && swarmSameMachine(hostOf(s), target) && String(s.transport_info.port) === port)) || res;
  if (live) return swarmBuildMccMcpSpec(live, machine);
  if (!direct) return null;
  return {reason: `N\u2019\u00e9coute que sur ${swarmMachineName(target)} \u2014 inaccessible depuis ${swarmMachineName(machine)}`};
}

function swarmAgentMcpCandidates() {
  const selfName = (swarmCfgAgent || '').trim().toLowerCase();
  const curInstId = swarmSelectedInst || '';
  const out = [];
  const seen = new Set();
  const machine = swarmAgentMachine();

  for (const a of swarmAllAgents()) {
    const nm = String(a.name || '').trim();
    if (!nm) continue;
    const low = nm.toLowerCase();
    if (low === selfName && (!curInstId || a._instanceId === curInstId)) continue;
    const target = swarmInstMachine(((swarmData && swarmData.instances) || []).find(i => i.id === a._instanceId));
    // Un homonyme suivi sur une autre machine n'est pas le résident de cet agent.
    const found = swarmFindResidentFor(nm, a._instanceId);
    const matchedRes = found && swarmSameMachine(swarmResMachine(found), target) ? found : null;
    const spec = swarmAgentLinkSpec(a.resident && a.resident.url, matchedRes, target, machine);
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
      machine: target,
      spec,
      url: (spec && spec.endpoint) || '',
      reason: (spec && spec.reason) || '',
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
    const target = swarmResMachine(r);
    const spec = swarmAgentLinkSpec('', r, target, machine);
    out.push({
      name: nm,
      key: swarmSanitizeMcpKey(nm),
      runner: (r.status && r.status.runner) || '',
      instId: '',
      instLabel: '',
      sameInst: false,
      machine: target,
      spec,
      url: (spec && spec.endpoint) || '',
      reason: (spec && spec.reason) || '',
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
  const machine = swarmAgentMachine();
  // Agent distant : les serveurs de SON moteur (stdio compris) ne sont pas tous suivis ici.
  for (const ps of swarmPeerServers(machine)) {
    if (!ps || !ps.id || ps.enabled === false || ps.swarm_kind === 'instance') continue;
    if (String(ps.server_name || '').toLowerCase() === 'mcp-control') continue;
    if ((ps.swarm_agent || '').toLowerCase() === selfName && selfName) continue;
    const port = swarmPeerOwnPort(ps);
    if (port && raw.some(s => swarmTargetMachine(s) !== 'local' && swarmSameMachine(swarmTargetMachine(s), machine)
      && s.transport_info && s.transport_info.port === port)) continue;
    eligible.push(Object.assign({}, ps, {id: 'peer::' + ps.id, _peerId: ps.id, _peer: machine}));
  }
  const reach = new Map(eligible.map(s => {
    const spec = swarmBuildMccMcpSpec(s, machine);
    return [s, (!spec || spec.reason ? 2 : 0) + (swarmSameMachine(swarmTargetMachine(s), machine) ? 0 : 1)];
  }));
  return eligible.slice().sort((a, b) => {
    if (machine !== 'local' && reach.get(a) !== reach.get(b)) return reach.get(a) - reach.get(b);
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
    // YAML admet une liste au même retrait que sa clé : `args:` puis `- x` sur 4 espaces.
    if (indent === 4 && !(inArgsList && t.startsWith('- '))) {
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

/* Entrée MCP à écrire pour qu'un agent de `machine` atteigne le serveur `s` ;
   {key, reason} si cette machine n'a aucun chemin vers lui. */
function swarmBuildMccMcpSpec(s, machine) {
  if (!s) return null;
  const from = machine || swarmAgentMachine();
  const at = swarmTargetMachine(s);
  const name = typeof srvName === 'function' ? srvName(s) : String(s.id || s.label || 'serveur');
  const url = (s.transport === 'http' && s.transport_info ? srvUrl(s) : '') || s.url || '';
  const blocked = reason => ({key: name, modeTag: 'INACCESSIBLE', endpoint: '', reason});

  if (from === 'local') {
    if (s.hybrid_path) {
      const eng = swarmEngineOn('local');
      return Object.assign({key: String(s.id || s.label)}, swarmBridgeSpec(eng.cmd, eng.origin + s.hybrid_path));
    }
    return url ? Object.assign({key: name}, swarmHttpSpec(url)) : null;
  }

  if (swarmSameMachine(at, from)) {
    // Même machine distante : loopback, ou pont de SON moteur (stdio, serveur protégé).
    const port = s.transport_info && s.transport_info.port;
    const ps = s._peer ? s : swarmPeerServers(from).find(x => port && swarmPeerOwnPort(x) === port);
    if (ps && (ps.hybrid_path || ps.transport === 'stdio')) {
      const eng = swarmEngineOn(from);
      if (!eng) return blocked(`Passe par le moteur MCP Control de ${from}, arr\u00eat\u00e9 ou inconnu \u2014 d\u00e9marrez-le dans Machines`);
      const id = ps._peerId || ps.id;
      return Object.assign({key: s._peer ? name : String(s.id)},
        swarmBridgeSpec(eng.cmd, eng.origin + (ps.hybrid_path || '/mcp/s/' + id)));
    }
    if (!port) return null;
    const ti = s.transport_info;
    const host = s._peer && !swarmPeerOwnPort(s) ? ti.host : '127.0.0.1';
    return Object.assign({key: name}, swarmHttpSpec(srvUrl({transport_info: Object.assign({}, ti, {host})})));
  }

  // Serveur d'une troisième machine vu directement sur le réseau.
  if (at !== 'local' && !s.via_ssh && !s.hybrid_path && url) return Object.assign({key: name}, swarmHttpSpec(url));
  // Sinon, le seul relais possible est CE moteur, s'il écoute sur le réseau.
  const lan = swarmLanOrigin();
  const eng = swarmEngineOn(from);
  if (s.hybrid_path && lan && eng) {
    return Object.assign({key: String(s.id || s.label)}, swarmBridgeSpec(eng.cmd, lan + s.hybrid_path));
  }
  return blocked(`Tourne sur ${swarmMachineName(at)} \u2014 inaccessible depuis ${from}`);
}

/* `/mcp` exige une requête signée : la passerelle passe toujours par le pont. */
function swarmGatewaySpec() {
  const machine = swarmAgentMachine();
  const eng = swarmEngineOn(machine);
  if (!eng) return {reason: `Moteur MCP Control de ${machine} arr\u00eat\u00e9 ou inconnu \u2014 d\u00e9marrez-le dans Machines`};
  return swarmBridgeSpec(eng.cmd, eng.origin + '/mcp');
}

/* URL réellement visée par une entrée configurée (directe ou derrière le pont). */
function swarmEntryTarget(item) {
  if (item.url) return item.url;
  const args = item.args || [];
  const i = args.indexOf('--url');
  return i >= 0 && args[i + 1] ? args[i + 1] : '';
}
/* Entrée d'un agent distant écrite du point de vue de cette machine-ci :
   {spec} pour la réécrire, {reason} si elle n'a pas d'équivalent, null si elle convient. */
function swarmEntryMismatch(item, specs) {
  const machine = swarmAgentMachine();
  if (machine === 'local') return null;
  const eng = swarmEngineOn(machine);
  const target = swarmEntryTarget(item);
  const localCmd = Boolean(item.command && item.args.includes('bridge') && state && item.command === state.bridge_command
    && !(eng && eng.cmd === item.command));
  const known = specs.some(x => x && x.endpoint && x.endpoint === target);
  const localUrl = !known && ((state && state.servers) || []).some(s => {
    if (s.hybrid_path && target === window.location.origin + s.hybrid_path) return true;
    return s.transport === 'http' && s.transport_info && hostOf(s) === 'local' && target === srvUrl(s);
  });
  const localGw = target === window.location.origin + '/mcp' && target !== (eng && eng.origin + '/mcp');
  if (!localCmd && !localUrl && !localGw) return null;
  const spec = item.source === 'gateway' ? swarmGatewaySpec()
    : (item.mccServer ? swarmBuildMccMcpSpec(item.mccServer, machine) : (item.swarmAgent && item.swarmAgent.spec));
  if (spec && !spec.reason) return {spec};
  return {reason: (spec && spec.reason) || `Adresse de ce poste, sans \u00e9quivalent sur ${machine}`};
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
  const gwUrl = swarmGatewaySpec().endpoint || '';
  const candSpecs = cands.map(s => swarmBuildMccMcpSpec(s));
  const allSpecs = candSpecs.concat(swarmAgents.map(a => a.spec));
  return rawList.map(item => {
    const kl = item.key.toLowerCase();
    const argsStr = (item.args || []).join(' ');
    const isBridge = item.command && item.args && item.args.includes('bridge') && argsStr.includes('/mcp/s/');
    const target = swarmEntryTarget(item);
    const isGateway = (target && target === gwUrl) || kl === 'mcp-control';
    let swarmAgent = null;
    let mccServer = null;
    if (!isGateway) {
      swarmAgent = swarmAgents.find(a =>
        a.key.toLowerCase() === kl
        || a.name.toLowerCase() === kl
        || ('swarm-' + a.name.toLowerCase()) === kl
        || (target && a.url && target === a.url)
      ) || null;
      // L'adresse désigne le serveur mieux que son nom : des homonymes existent d'une machine à l'autre.
      const byTarget = candSpecs.findIndex(x => x && x.endpoint && x.endpoint === target);
      mccServer = (byTarget >= 0 ? cands[byTarget] : null) || cands.find(s => {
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
    const out = Object.assign({}, item, {modeTag, endpoint, target, source, mccServer, swarmAgent});
    out.mismatch = swarmEntryMismatch(out, allSpecs);
    return out;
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

