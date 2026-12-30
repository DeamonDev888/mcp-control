/* ===== Zone de détail ===== */
/* Tuiles cliquables : « serveurs UP » filtre l'explorateur sur les UP,
   « serveurs suivis » remet l'affichage complet, « tools actifs » applique le
   tri par nombre d'outils, « machines distantes » ouvre le dialog SSH. */
function tileFilter(mode) {
  const next = (mode === 'up' && expStateFilter !== 'up' && overviewFilter !== 'up') ? 'up' : 'all';
  setExpStateFilter(next);
}
function tileSortTools() {
  const sel = document.getElementById('sortSel');
  if (sel) sel.value = 'tools';
  applySort('tools');
}
function clearFilter() {
  const inp = document.getElementById('srvFilter');
  if (inp) inp.value = '';
  renderServers();
}
function renderOverview() {
  const s = state.stats;
  const a = state.access || {};
  const pendCount = (a.pending || 0) + (a.pairs || 0);
  const tls = (state.settings && state.settings.tls) || {};
  const sshHosts = (state.settings && state.settings.ssh_hosts) || [];
  const sessActive = state.sessions_active || 1;
  const srvs = state.servers || [];
  const lockedSrvs = srvs.filter(x => x.locked && !x.paired && x.state !== 'UP');
  const downSrvs = srvs.filter(x => x.enabled && (x.state === 'DOWN' || x.state === 'PORT-ONLY') && !(x.locked && !x.paired));
  const pausedSrvs = srvs.filter(x => !x.enabled || x.state === 'DISABLED');
  const startingSrvs = srvs.filter(x => x.enabled && (x.state === 'STARTING' || x.state === 'PROBING'));
  const totalLogs = (state.log || []).length;
  const recentLogs = (state.log || []).slice(0, 5);
  const lc = localClientState();
  const sig = JSON.stringify([
    s, a, tls, sshHosts, sessActive, overviewFilter, expStateFilter, lc,
    downSrvs.map(x => [x.id, x.label, x.state, x.can_start, x.last_error]),
    lockedSrvs.map(x => [x.id, x.label, x.state]),
    pausedSrvs.length, startingSrvs.length,
    unfollowedAnnouncements,
    recentLogs, totalLogs,
    srvs.length
  ]);
  const contentEl = document.getElementById('content');
  if (!selectedId && sig === _sigOverview && contentEl && contentEl.querySelector('.dash-head')) return;
  _sigOverview = sig;
  const tlsLabel = tls.active ? 'TLS 1.3 actif' : (tls.compiled ? 'Loopback HTTP (TLS 1.3 pr\u00eat)' : 'Loopback seul');
  let upTileCls = 'tile-ok';
  let upNumCls = 'ok';
  let upMeta = '100 % op\u00e9rationnels';
  if (s.total === 0) {
    upTileCls = 'tile-neutral';
    upNumCls = '';
    upMeta = 'Aucun serveur suivi';
  } else if (s.up === s.total) {
    upTileCls = 'tile-ok';
    upNumCls = 'ok';
    upMeta = '100 % op\u00e9rationnels';
  } else {
    const parts = [];
    if (downSrvs.length) parts.push(esc(downSrvs.length) + ' en panne');
    if (lockedSrvs.length) parts.push(esc(lockedSrvs.length) + ' verrouill\u00e9' + (lockedSrvs.length > 1 ? 's' : ''));
    if (pausedSrvs.length) parts.push(esc(pausedSrvs.length) + ' en pause');
    if (startingSrvs.length) parts.push(esc(startingSrvs.length) + ' en d\u00e9marrage');
    if (downSrvs.length > 0) {
      upTileCls = 'tile-warn';
      upNumCls = 'warn';
    } else if (s.up === 0) {
      upTileCls = 'tile-neutral';
      upNumCls = '';
    } else {
      upTileCls = 'tile-acc';
      upNumCls = '';
    }
    upMeta = parts.length ? parts.join(' \u00b7 ') : esc(s.total - s.up) + ' hors ligne';
  }
  const downHtml = downSrvs.length
    ? downSrvs.slice(0, 6).map(x => `<div class="dash-item">
        <button type="button" class="dash-link" data-act="select" data-id="${esc(x.id)}" title="${esc(x.last_error || x.state || '')}"><span class="nm">${esc(x.label)}</span><span class="meta">${esc(x.state)}${x.last_error ? ' &mdash; ' + esc(x.last_error) : ''}</span></button>
        <button type="button" class="primary" data-act="row-act" data-op="${x.can_start ? 'start' : 'refresh'}" data-id="${esc(x.id)}">${ic(x.can_start ? 'play' : 'refresh')} ${x.can_start ? 'Relancer' : 'Sonder'}</button>
      </div>`).join('')
      + (downSrvs.length > 6 ? `<button type="button" class="dash-more" data-act="exp-state" data-mode="down">+${esc(downSrvs.length - 6)} autre${downSrvs.length - 6 > 1 ? 's' : ''} &mdash; voir dans l&rsquo;explorateur</button>` : '')
    : '<div class="empty-note">Tous les serveurs actifs r&eacute;pondent normalement.</div>';
  const lockedHtml = lockedSrvs.length
    ? lockedSrvs.slice(0, 6).map(x => {
        const isBearer = srvLockKind(x) === 'bearer';
        const meta = isBearer ? 'Jeton Bearer requis (401)' : 'Signature RFC 9421 requise (401)';
        const btn = isBearer
          ? `<button type="button" class="primary" data-act="configure-credentials" data-id="${esc(x.id)}">${ic('lock')} Configurer</button>`
          : `<button type="button" class="primary" data-act="server-pair" data-id="${esc(x.id)}">${ic('lock')} Appairer</button>`;
        return `<div class="dash-item">
          <button type="button" class="dash-link" data-act="select" data-id="${esc(x.id)}"><span class="nm">${esc(x.label)}</span><span class="meta">${meta}</span></button>
          ${btn}
        </div>`;
      }).join('')
      + (lockedSrvs.length > 6 ? `<button type="button" class="dash-more" data-act="exp-state" data-mode="locked">+${esc(lockedSrvs.length - 6)} autre${lockedSrvs.length - 6 > 1 ? 's' : ''} &mdash; voir dans l&rsquo;explorateur</button>` : '')
    : '';
  const annHtml = unfollowedAnnouncements.length
    ? unfollowedAnnouncements.slice(0, 6).map(x => `<div class="dash-item">
        <div><div class="nm">${esc(x.name)}</div><div class="meta">127.0.0.1:${esc(x.port || '?')}${x.version ? ' &middot; v' + esc(x.version) : ''}</div></div>
        ${x.port ? `<button type="button" class="primary" data-act="follow-ann" data-name="${esc(x.name)}" data-port="${esc(x.port)}">${ic('check')} Suivre</button>` : ''}
      </div>`).join('')
    : '';
  const logHtml = recentLogs.length
    ? recentLogs.map(l => {
        const ts = Number.isFinite(l.ts) ? l.ts : 0;
        const d = new Date(ts * 1000).toLocaleTimeString('fr-FR');
        return `<div class="logline ${esc(l.level)}"><span class="t">${esc(d)}</span> ${esc(l.msg)}</div>`;
      }).join('')
    : '<div class="empty-note">Aucun &eacute;v&eacute;nement r&eacute;cent.</div>';
  const firstStartGuide = !srvs.length ? `
    <div class="welcome" id="welcome">
      <div class="welcome-mark">${ic('zap')}</div>
      <h2 class="big">Bienvenue dans MCP Control</h2>
      <div class="hint">Aucun serveur MCP n'est encore configur&eacute;. Lancez un scan local, explorez la boutique ou ajoutez une machine distante :</div>
      <div class="qa">
        <button type="button" class="primary" data-act="scan">${ic('search')} Scanner les ports locaux</button>
        <button type="button" data-act="store">${ic('cart')} Ouvrir la Boutique</button>
        <button type="button" data-act="scan-net">${ic('globe')} Scanner le r&eacute;seau</button>
        <button type="button" data-act="machines">${ic('monitor')} Choisir une machine</button>
      </div>
      <div class="hint hint-gap">Le scan utilise la plage configur&eacute;e. Pour une machine du LAN : connexion SSH par cl&eacute;,
      l'app liste ses ports en &eacute;coute, y sonde les serveurs MCP et les importe ici.</div>
    </div>` : '';
  const allActive = !overviewFilter && expStateFilter === 'all';
  const upActive = overviewFilter === 'up' || expStateFilter === 'up';
  contentEl.innerHTML = `
    <div class="dash-head">
      <div>
        <h1>Tableau de bord MCP Control</h1>
        <div class="sub">Supervision des serveurs MCP, passerelle sign&eacute;e Ed25519 et centre de s&eacute;curit&eacute; local</div>
      </div>
      <div class="d-actions">
        <button type="button" data-act="tile" data-mode="all" aria-pressed="${allActive ? 'true' : 'false'}" class="${allActive ? 'primary' : ''}">Tous les serveurs (${esc(s.total)})</button>
        <button type="button" data-act="machines">${ic('monitor')} Machines SSH (${esc(sshHosts.length)})</button>
      </div>
    </div>
    <div class="tiles">
      <button type="button" class="tile ${upTileCls}${upActive ? ' sel' : ''}" data-act="tile" data-mode="up" aria-pressed="${upActive ? 'true' : 'false'}"
        title="Cliquer : ne montrer que les serveurs UP dans l'explorateur (re-cliquer pour tout afficher)">
        <div class="tile-top"><div class="n ${upNumCls}">${esc(s.up)} / ${esc(s.total)}</div><span class="tile-ic">${ic('activity')}</span></div>
        <div class="lbl">Serveurs UP / Total</div>
        <div class="meta">${upMeta}</div>
      </button>
      <button type="button" class="tile tile-acc" data-act="tile-tools"
        title="Cliquer : trier l'explorateur par nombre d'outils expos&eacute;s">
        <div class="tile-top"><div class="n">${esc(s.tools)}</div><span class="tile-ic">${ic('terminal')}</span></div>
        <div class="lbl">Outils expos&eacute;s</div>
        <div class="meta">Passerelle POST /mcp</div>
      </button>
      <button type="button" class="tile ${pendCount > 0 ? 'tile-warn' : 'tile-ok'}" data-act="access-open" data-pending="1"
        title="Cliquer : ouvrir le centre Acc&egrave;s &amp; S&eacute;curit&eacute;">
        <div class="tile-top"><div class="n ${pendCount > 0 ? 'warn' : 'ok'}">${esc(pendCount)}</div><span class="tile-ic">${ic('shield')}</span></div>
        <div class="lbl">Confirmations &amp; Appairages</div>
        <div class="meta">${pendCount > 0
          ? `${esc(a.pending || 0)} ex&eacute;cution${plS(a.pending)} &middot; ${esc(a.pairs || 0)} appairage${plS(a.pairs)}`
          : 'Aucune demande en attente'}</div>
      </button>
      <button type="button" class="tile tile-acc" data-act="access-open"
        title="Cliquer : inspecter l'identit&eacute; serveur, les sessions locales et TLS 1.3">
        <div class="tile-top"><div class="n">${esc(sessActive)}</div><span class="tile-ic">${ic('lock')}</span></div>
        <div class="lbl">Sessions locales &amp; TLS</div>
        <div class="meta">${esc(tlsLabel)}</div>
      </button>
    </div>
    ${firstStartGuide}
    <div class="dash-gw ${lc.paired ? 'paired' : 'unpaired'}">
      <div class="dash-gw-main">
        <div class="dash-gw-t">
          ${ic(lc.paired ? 'check' : 'shield')}
          <b>Passerelle MCP (<code>/mcp</code>)</b>
          ${lc.paired
            ? `<span class="acc-tag ok">Poste local appair&eacute; &middot; ${esc(lc.keyid || '')}</span>`
            : '<span class="acc-tag warn">Poste local non appair&eacute;</span>'}
        </div>
        <div class="dash-gw-sub">${lc.paired
          ? 'Un seul bloc dans Claude, Cursor ou Hermes suffit pour acc&eacute;der &agrave; <b>tous</b> vos serveurs (actuels et futurs) via le pont sign&eacute; Ed25519.'
          : 'Appairez ce poste en 1 clic pour connecter vos assistants IA (Claude, Cursor, Hermes&hellip;) &agrave; la passerelle et aux serveurs locaux sans terminal.'}</div>
      </div>
      <div class="dash-gw-acts">
        ${lc.paired
          ? `<button type="button" class="primary" data-act="copy-gw-json">${ic('copy')} Config JSON</button>
             <button type="button" data-act="copy-gw-claude">${ic('terminal')} Claude CLI</button>
             <button type="button" data-act="copy-gw-hermes">${ic('copy')} Hermes YAML</button>
             <button type="button" data-act="access-open-pair">${ic('shield')} Acc&egrave;s &amp; LAN</button>`
          : `<button type="button" class="primary" data-act="local-pair-quick">${ic('lock')} Appairer ce poste (1 clic)</button>
             <button type="button" data-act="access-open-pair">${ic('shield')} Options / LAN</button>`}
      </div>
    </div>
    <div class="dash-grid">
      <div class="dash-card">
        <h2 class="dash-card-h"><span>${ic('warn')} Serveurs en panne</span><span class="dash-cnt">${esc(downSrvs.length)}</span></h2>
        ${downHtml}
      </div>
      ${lockedHtml ? `<div class="dash-card">
        <h2 class="dash-card-h"><span>${ic('lock')} Serveurs verrouill&eacute;s</span><span class="dash-cnt">${esc(lockedSrvs.length)}</span></h2>
        ${lockedHtml}
      </div>` : ''}
      ${annHtml ? `<div class="dash-card">
        <h2 class="dash-card-h"><span>${ic('activity')} D&eacute;tect&eacute;s, non suivis</span><span class="dash-cnt">${esc(unfollowedAnnouncements.length)}</span></h2>
        ${annHtml}
      </div>` : ''}
      <div class="dash-card">
        <h2 class="dash-card-h"><span>${ic('terminal')} Derniers &eacute;v&eacute;nements</span><span class="dash-cnt">${esc(totalLogs)}</span></h2>
        ${logHtml}
      </div>
    </div>`;
}

/* ===== Onglet Conf agent : prêt à coller dans Hermes / Claude / etc. ===== */
const srvName = s => (s.label || s.id || 'serveur').toLowerCase().replace(/[^a-z0-9_-]+/g, '-').replace(/^-+|-+$/g, '') || 'serveur';
/* URL http d'un transport : un hôte IPv6 (il contient « : ») doit être entouré
   de crochets — http://[::1]:4104/mcp et non http://::1:4104/mcp (invalide,
   ambigu). Un seul helper pour tous les blocs d'URL (audit 04 #5). */
const hostForUrl = h => { const s = String(h || ''); return s.includes(':') ? '[' + s + ']' : s; };
const srvUrl = s => {
  const h = (s.transport_info && s.transport_info.host) || '127.0.0.1';
  const scheme = (s.transport_info && s.transport_info.tls) ? 'https://' : 'http://';
  return scheme + hostForUrl(h) + ':' + s.transport_info.port + (s.transport_info.path || '/mcp');
};
function hermesYaml(s) {
  const hUrl = hybridUrl(s);
  const n = srvName(s);
  const bCmd = (state && state.bridge_command) || 'mcp-control';
  if (hUrl) {
    const hArgs = ['bridge', '--url', hUrl].map(a => JSON.stringify(a)).join(', ');
    return 'mcp_servers:\n  ' + n + ':\n    command: ' + JSON.stringify(bCmd) + '\n    args: [' + hArgs + ']\n    enabled: true';
  }
  if (s.transport === 'http')
    return 'mcp_servers:\n  ' + n + ':\n    url: ' + srvUrl(s) + '\n    enabled: true';
  const args = (s.transport_info.args || []).map(a => JSON.stringify(a)).join(', ');
  return 'mcp_servers:\n  ' + n + ':\n    command: ' + (s.transport_info.program || 'npx') + '\n    args: [' + args + ']\n    enabled: true';
}
function mcpJson(s) {
  const hUrl = hybridUrl(s);
  const bCmd = (state && state.bridge_command) || 'mcp-control';
  if (hUrl) {
    return JSON.stringify({
      mcpServers: {
        [s.id]: {
          command: bCmd,
          args: ['bridge', '--url', hUrl],
        },
      },
    }, null, 2);
  }
  const n = srvName(s);
  const blk = s.transport === 'http'
    ? {type: 'http', url: srvUrl(s)}
    : {command: s.transport_info.program || 'npx', args: s.transport_info.args || []};
  return JSON.stringify({mcpServers: {[n]: blk}}, null, 2);
}
const quoteShellArg = a => {
  const str = String(a ?? '');
  return /[\s"'\\$`]/.test(str) ? '"' + str.replace(/(["\\$`])/g, '\\$1') + '"' : str;
};
function claudeCmd(s) {
  const hUrl = hybridUrl(s);
  const bCmd = (state && state.bridge_command) || 'mcp-control';
  if (hUrl)
    return 'claude mcp add ' + quoteShellArg(s.id) + ' -- ' + quoteShellArg(bCmd) + ' bridge --url ' + quoteShellArg(hUrl);
  const n = srvName(s);
  if (s.transport === 'http') return 'claude mcp add --transport http ' + n + ' ' + srvUrl(s);
  const prog = quoteShellArg(s.transport_info.program || 'npx');
  const args = (s.transport_info.args || []).map(quoteShellArg);
  return 'claude mcp add ' + n + ' -- ' + prog + (args.length ? ' ' + args.join(' ') : '');
}
function copyConf(btn) {
  const pre = btn.closest('.conf-block').querySelector('pre');
  copyText(pre.textContent); // repli execCommand intégré (audit 04 #11)
  btn.classList.add('copied');
  btn.innerHTML = ic('check') + '<span>Copi&eacute;</span>';
  setTimeout(() => {
    btn.classList.remove('copied');
    btn.innerHTML = ic('copy') + '<span>Copier</span>';
  }, 1500);
}
function hlYaml(src) {
  return String(src || '').split('\n').map(line => {
    const m = line.match(/^(\s*)([A-Za-z0-9_.-]+)(:)(\s*)(.*)$/);
    if (!m) return esc(line);
    const [, ind, key, col, sp, val] = m;
    let vHtml = esc(val);
    if (/^(true|false|null|\d+)$/.test(val)) vHtml = '<span class="tok-b">' + esc(val) + '</span>';
    else if (val) vHtml = '<span class="tok-s">' + esc(val) + '</span>';
    return esc(ind) + '<span class="tok-k">' + esc(key) + '</span><span class="tok-p">' + esc(col) + '</span>' + esc(sp) + vHtml;
  }).join('\n');
}
function hlJson(src) {
  const raw = String(src ?? '').replace(/\r\n?/g, '\n');
  const re = /("(?:\\.|[^"\\\r\n])*")(\s*:)?|\b(true|false|null)\b|(?<![A-Za-z0-9_])(-?\d+(?:\.\d+)?(?:[eE][+-]?\d+)?)(?![A-Za-z0-9_])/g;
  let out = '';
  let last = 0;
  let m;
  while ((m = re.exec(raw)) !== null) {
    if (m.index > last) out += escPre(raw.slice(last, m.index));
    if (m[1] !== undefined) {
      if (m[2] !== undefined) {
        out += '<span class="tok-k">' + escPre(m[1]) + '</span><span class="tok-p">' + escPre(m[2]) + '</span>';
      } else {
        out += '<span class="tok-s">' + escPre(m[1]) + '</span>';
      }
    } else if (m[3] !== undefined) {
      out += '<span class="tok-b">' + escPre(m[3]) + '</span>';
    } else if (m[4] !== undefined) {
      out += '<span class="tok-b">' + escPre(m[4]) + '</span>';
    }
    last = re.lastIndex;
  }
  if (last < raw.length) out += escPre(raw.slice(last));
  return out;
}
function hlCli(src) {
  return String(src || '').split(' ').map((p, idx) => {
    if (idx === 0) return '<span class="tok-c">' + esc(p) + '</span>';
    if (p.startsWith('-')) return '<span class="tok-b">' + esc(p) + '</span>';
    if (/^https?:\/\//.test(p)) return '<span class="tok-s">' + esc(p) + '</span>';
    return esc(p);
  }).join(' ');
}
function confAgent(s) {
  const blk = (t, lang, html) =>
    '<div class="conf-block"><div class="conf-head"><span class="conf-lang">' + esc(lang) + '</span><span>' + t +
    '</span><button type="button" class="copy-btn" data-act="copy-conf">' + ic('copy') + '<span>Copier</span></button></div><pre>' + html + '</pre></div>';
  const hUrl = hybridUrl(s);
  const lc = localClientState();
  const serverKeyBlk = (s.transport === 'http' && s.paired && s.auth_public_key)
    ? blk('Cl&eacute; de confiance &agrave; placer sur ce serveur LiteMCP (variable d&rsquo;env)', 'ENV',
        hlCli('LITEMCP_TRUSTED_KEYS=' + (s.auth_keyid || 'mcc-server') + '=' + s.auth_public_key))
    : '';
  if (hUrl) {
    const pairBar = lc.paired
      ? '<div class="conf-pair-bar ok"><div>' + ic('check') + '<span><b>Poste local appair&eacute;</b> (<code>' + esc(lc.keyid || '') + '</code>) &mdash; pr&ecirc;t pour <code>mcp-control bridge</code>. Si votre IA utilise d&eacute;j&agrave; la <b>Passerelle globale /mcp</b>, ce serveur y est d&eacute;j&agrave; disponible sans rien copier.</span></div><button type="button" data-act="copy-gw-json">' + ic('copy') + ' Copier Passerelle</button></div>'
      : '<div class="conf-pair-bar warn"><div>' + ic('warn') + '<span><b>Pr&eacute;requis : ce poste local n&rsquo;est pas encore appair&eacute;.</b> Les blocs ci-dessous passent par le pont sign&eacute; <code>mcp-control bridge</code> : appairez ce poste en 1 clic pour qu&rsquo;ils fonctionnent imm&eacute;diatement.</span></div><button type="button" class="primary" data-act="local-pair-quick">' + ic('lock') + ' Appairer ce poste (1 clic)</button></div>';
    const lockMsg = s.via_ssh
      ? '<b>Mode hybride SSH impos&eacute; :</b> ce serveur n\u2019est joignable que via SSH depuis MCP Control. Tous les blocs ci-dessous passent exclusivement par le pont sign&eacute; <code>mcp-control bridge</code>.'
      : '<b>Mode hybride impos&eacute; :</b> la configuration <code>stdio</code> directe est bloqu&eacute;e (elle contournerait l\'authentification Ed25519, les droits client, le filtrage des outils et le journal d\'audit). Tous les blocs ci-dessous passent exclusivement par le pont sign&eacute; <code>mcp-control bridge</code>.';
    return '<h2 class="sec">Connecter ce serveur &agrave; un agent</h2>' +
      pairBar +
      '<div class="conf-note conf-hybrid-lock">' + ic('lock') + '<span>' + lockMsg + '</span></div>' +
      blk('JSON mcpServers (Claude, Cursor, VS Code&hellip;) &mdash; Pont hybride Ed25519 (' + esc(hUrl) + ')', 'JSON', hlJson(mcpJson(s))) +
      blk('Hermes &mdash; config.yaml (Pont hybride Ed25519)', 'YAML', hlYaml(hermesYaml(s))) +
      blk('claude mcp add (Pont hybride Ed25519)', 'CLI', hlCli(claudeCmd(s))) +
      serverKeyBlk;
  }
  return '<h2 class="sec">Connecter ce serveur &agrave; un agent</h2>' +
    '<div class="conf-note">Copie le bloc de ton agent &mdash; Hermes : colle sous <b>mcp_servers:</b> dans <b>~/.hermes/config.yaml</b>. Cl&eacute;s API : bloc <b>env:</b> (Hermes) ou <b>"env"</b> (JSON) &mdash; voir la description du serveur.</div>' +
    serverKeyBlk +
    blk('Hermes &mdash; config.yaml', 'YAML', hlYaml(hermesYaml(s))) +
    blk('JSON mcpServers (Claude, Cursor, VS Code&hellip;)', 'JSON', hlJson(mcpJson(s))) +
    blk('claude mcp add', 'CLI', hlCli(claudeCmd(s)));
}
let toolSearchQuery = '';
const expandedTools = new Set();

function mdInline(t) {
  return esc(t)
    .replace(/\*\*([^*]+)\*\*/g, '<b>$1</b>')
    .replace(/(^|[^*])\*([^*\s][^*]*)\*/g, '$1<i>$2</i>')
    .replace(/`([^`]+)`/g, '<code>$1</code>');
}
const toolArgsDraft = new Map();
const toolTestState = new Map();

function buildArgsTemplate(schema) {
  if (!schema || typeof schema !== 'object' || !schema.properties || typeof schema.properties !== 'object') {
    return {};
  }
  const out = {};
  for (const [k, def] of Object.entries(schema.properties)) {
    if (!def || typeof def !== 'object') { out[k] = ''; continue; }
    if (Object.prototype.hasOwnProperty.call(def, 'default')) { out[k] = def.default; continue; }
    if (Array.isArray(def.enum) && def.enum.length) { out[k] = def.enum[0]; continue; }
    const ty = Array.isArray(def.type) ? def.type[0] : def.type;
    if (ty === 'number' || ty === 'integer') out[k] = 0;
    else if (ty === 'boolean') out[k] = false;
    else if (ty === 'array') out[k] = [];
    else if (ty === 'object') out[k] = {};
    else out[k] = '';
  }
  return out;
}
function formatSchemaType(def) {
  if (!def || typeof def !== 'object') return 'any';
  if (Array.isArray(def.type)) return def.type.join(' | ');
  if (def.type === 'array' && def.items && def.items.type) return 'array<' + def.items.type + '>';
  if (def.type) return String(def.type);
  if (Array.isArray(def.enum)) return 'enum';
  if (Array.isArray(def.anyOf)) return def.anyOf.map(formatSchemaType).join(' | ');
  return 'any';
}
function renderToolParamsHtml(schema) {
  const props = schema && typeof schema === 'object' && schema.properties && typeof schema.properties === 'object'
    ? Object.entries(schema.properties) : [];
  if (!props.length) {
    return '<div class="empty-note">Aucun param&egrave;tre d&eacute;clar&eacute; dans le sch&eacute;ma (objet vide <code>{}</code>).</div>';
  }
  const req = new Set(Array.isArray(schema.required) ? schema.required : []);
  const rows = props.map(([name, def]) => {
    const isReq = req.has(name);
    const ty = formatSchemaType(def);
    const dHtml = def && def.description ? mdInline(def.description) : '<span class="t3">&mdash;</span>';
    const chips = [];
    if (def && Array.isArray(def.enum) && def.enum.length) {
      chips.push('<span class="param-chip">enum: ' + esc(def.enum.map(String).join(' | ')) + '</span>');
    }
    if (def && Object.prototype.hasOwnProperty.call(def, 'default')) {
      chips.push('<span class="param-chip">d&eacute;faut: ' + esc(JSON.stringify(def.default)) + '</span>');
    }
    return `<tr>
      <td><code>${esc(name)}</code>${isReq ? '<span class="param-req">requis</span>' : ''}</td>
      <td class="param-type">${esc(ty)}</td>
      <td>${dHtml}${chips.length ? '<div class="param-meta">' + chips.join('') + '</div>' : ''}</td>
    </tr>`;
  }).join('');
  return `<table class="tool-params"><thead><tr><th>Param&egrave;tre</th><th>Type</th><th>Description</th></tr></thead><tbody>${rows}</tbody></table>`;
}
function captureFocusIn(box) {
  const a = document.activeElement;
  if (!box || !a || !box.contains(a)) return null;
  if (a.id) return {id: a.id};
  const toolEl = a.closest ? a.closest('.tool[data-tool]') : null;
  if (toolEl && a.dataset && a.dataset.act) {
    return {tool: toolEl.dataset.tool, act: a.dataset.act};
  }
  if (a.dataset && a.dataset.act) {
    return {act: a.dataset.act, op: a.dataset.op || '', id: a.dataset.id || ''};
  }
  return null;
}
function restoreFocusIn(box, spec) {
  if (!box || !spec) return;
  let target = null;
  if (spec.id && !spec.act) {
    target = document.getElementById(spec.id);
  } else if (spec.tool) {
    const toolEl = [...box.querySelectorAll('.tool[data-tool]')].find(el => el.dataset.tool === spec.tool);
    if (toolEl) {
      target = [...toolEl.querySelectorAll('[data-act]')].find(el => el.dataset.act === spec.act)
        || toolEl.querySelector('.tool-head-btn');
    }
  } else if (spec.act) {
    const els = [...box.querySelectorAll('[data-act]')].filter(el => el.dataset.act === spec.act);
    target = els.find(el => (!spec.op || el.dataset.op === spec.op) && (!spec.id || el.dataset.id === spec.id))
      || els[0] || null;
  }
  if (target && !target.disabled && document.activeElement !== target) {
    try { target.focus({preventScroll: true}); } catch (e) {}
  }
}
function renderToolPanelHtml(s, t, expKey, panelId) {
  const schema = t.input_schema || null;
  const schemaJson = schema ? JSON.stringify(schema, null, 2) : null;
  const canRun = s.state === 'UP' && (s.transport === 'http' || s.transport === 'stdio') && (!s.locked || s.paired) && !t.disabled;
  const draft = toolArgsDraft.has(expKey)
    ? toolArgsDraft.get(expKey)
    : JSON.stringify(buildArgsTemplate(schema), null, 2);
  const st = toolTestState.get(expKey) || null;
  let resHtml = '';
  if (st) {
    if (st.loading) {
      resHtml = `<div class="tool-res" aria-busy="true"><div class="tool-res-head"><span class="spin">${ic('refresh')}</span><span>Ex&eacute;cution en cours&hellip;</span></div></div>`;
    } else if (st.error) {
      resHtml = `<div class="tool-res"><div class="tool-res-head"><span class="tool-res-err">Erreur</span><button type="button" class="copy-btn" data-act="copy-tool-res" data-id="${esc(s.id)}" data-tool="${esc(t.name)}">${ic('copy')}<span>Copier le r&eacute;sultat</span></button></div><pre>${escPre(st.error)}</pre></div>`;
    } else if (st.result !== undefined) {
      const isErr = !!(st.result && st.result.isError);
      const badge = isErr ? '<span class="tool-res-err">isError: true</span>' : '<span class="tool-res-ok">OK</span>';
      const ms = st.elapsed_ms != null ? `<span>${esc(String(st.elapsed_ms))} ms</span>` : '';
      const raw = JSON.stringify(st.result, null, 2);
      resHtml = `<div class="tool-res"><div class="tool-res-head">${badge}${ms}<button type="button" class="copy-btn" data-act="copy-tool-res" data-id="${esc(s.id)}" data-tool="${esc(t.name)}">${ic('copy')}<span>Copier le r&eacute;sultat</span></button></div><pre>${hlJson(raw)}</pre></div>`;
    }
  }
  const whyDisabled = t.disabled ? 'Outil d&eacute;sactiv&eacute; &mdash; r&eacute;active-le pour le tester.'
    : (s.locked && !s.paired) ? 'Serveur verrouill&eacute; : appaire-le d\u2019abord pour tester ses outils.'
    : s.state !== 'UP' ? 'Serveur hors ligne (UP requis pour ex&eacute;cuter un outil).'
    : 'Transport non support&eacute; pour l\u2019ex&eacute;cution directe.';
  const testerHtml = canRun ? `
    <div class="tool-sec-h"><span>Tester l'outil en direct</span></div>
    <textarea class="tool-args-ta" rows="5" spellcheck="false" aria-label="Arguments JSON pour ${esc(t.name)}"
      data-act="tool-args-input" data-id="${esc(s.id)}" data-tool="${esc(t.name)}">${escPre(draft)}</textarea>
    <div class="tool-actions-bar">
      <button type="button" class="primary" data-act="tool-run" data-id="${esc(s.id)}" data-tool="${esc(t.name)}" ${st && st.loading ? 'disabled' : ''}>${st && st.loading ? `<span class="spin">${ic('refresh')}</span> Ex&eacute;cution&hellip;` : `${ic('play')} Ex&eacute;cuter`}</button>
      <button type="button" data-act="tool-args-format" data-id="${esc(s.id)}" data-tool="${esc(t.name)}">Formater</button>
      <button type="button" data-act="tool-args-reset" data-id="${esc(s.id)}" data-tool="${esc(t.name)}">R&eacute;initialiser</button>
    </div>
    ${resHtml}` : `<div class="empty-note">${whyDisabled}</div>`;
  return `<div id="${esc(panelId || '')}" class="tool-panel">
    <div class="tool-full-desc">${t.desc ? mdInline(t.desc) : '<span class="t3">Aucune description fournie par le serveur.</span>'}</div>
    <div class="tool-sec-h"><span>Param&egrave;tres</span></div>
    ${renderToolParamsHtml(schema)}
    <div class="conf-block">
      <div class="conf-head">
        <span class="conf-lang">JSON Schema</span>
        <span>inputSchema</span>
        <button type="button" class="copy-btn" data-act="copy-tool-rpc" data-tool="${esc(t.name)}">${ic('copy')}<span>Copier tools/call</span></button>
        <button type="button" class="copy-btn" data-act="copy-tool-schema" data-tool="${esc(t.name)}">${ic('copy')}<span>Copier sch&eacute;ma</span></button>
      </div>
      <pre>${schemaJson ? hlJson(schemaJson) : '<span class="tok-p">// Aucun inputSchema retourn&eacute; par ce serveur — clique sur « Sonder » pour rafra&icirc;chir</span>'}</pre>
    </div>
    ${testerHtml}
  </div>`;
}
function renderToolsRowsHtml(s) {
  const all = s.tools_list || [];
  const q = toolSearchQuery.trim().toLowerCase();
  const filtered = q ? all.filter(t => (t.name + ' ' + (t.desc || '')).toLowerCase().includes(q)) : all;
  if (!filtered.length) {
    return `<div class="empty-note">${all.length ? 'aucun outil ne correspond au filtre' : 'aucun tool list&eacute;'}</div>`;
  }
  return filtered.map((t, idx) => {
    const expKey = s.id + '::' + t.name;
    const isExp = expandedTools.has(expKey);
    const isToolSel = selectedTools.has(t.name);
    const toolChk = isToolSel ? `<span class="tool-chk" aria-hidden="true">${ic('check')}</span>` : '';
    const panelId = 'toolPanel_' + idx;
    const propsCount = t.input_schema && t.input_schema.properties && typeof t.input_schema.properties === 'object'
      ? Object.keys(t.input_schema.properties).length : 0;
    const pBadge = propsCount > 0 ? `<span class="tool-pbadge">${esc(propsCount)} param.</span>` : '';
    return `<div class="tool ${t.disabled?'off':''} ${isExp?'expanded':''} ${isToolSel?'multi-sel':''}" data-tool="${esc(t.name)}"${isToolSel ? ' aria-selected="true"' : ''}>
       <div class="tool-head">
         <button type="button" class="tool-head-btn" data-act="tool-expand" data-tool="${esc(t.name)}" aria-expanded="${isExp ? 'true' : 'false'}" aria-controls="${esc(panelId)}" title="Cliquer pour inspecter · Ctrl+clic ou Shift+clic pour multi-s\u00e9lectionner">
           ${toolChk}<span class="tool-chev" aria-hidden="true">&#9656;</span>
           <code>${esc(t.name)}</code>
           <span class="desc">${t.desc ? mdInline(t.desc) : '&mdash;'}</span>
           ${pBadge}
         </button>
         <button type="button" class="tgl ${t.disabled?'off':'on'}" role="switch" aria-checked="${t.disabled?'false':'true'}" aria-label="${t.disabled?'R&eacute;activer':'D&eacute;sactiver'} l'outil ${esc(t.name)}" title="${t.disabled?'R&eacute;activer ce tool':'D&eacute;sactiver ce tool'}"
                 data-act="tool-toggle" data-id="${esc(s.id)}" data-tool="${esc(t.name)}">
           ${t.disabled ? 'OFF' : 'ON'}
         </button>
       </div>
       ${isExp ? renderToolPanelHtml(s, t, expKey, panelId) : ''}
     </div>`;
  }).join('');
}
function updateToolSearchMeta() {
  const clr = document.getElementById('toolSearchClear');
  if (clr) setHidden(clr, !toolSearchQuery);
  const cnt = document.getElementById('toolSearchCount');
  if (cnt && detailCache) {
    const all = detailCache.tools_list || [];
    const q = toolSearchQuery.trim().toLowerCase();
    if (!q) { setHidden(cnt, true); }
    else {
      const n = all.filter(t => (t.name + ' ' + (t.desc || '')).toLowerCase().includes(q)).length;
      setText(cnt, n + ' / ' + all.length);
      setHidden(cnt, false);
    }
  }
}
function refreshToolsBox() {
  const box = document.getElementById('toolsRowsBox');
  if (!box || !detailCache) return;
  const spec = captureFocusIn(box);
  box.innerHTML = renderToolsRowsHtml(detailCache);
  restoreFocusIn(box, spec);
  updateToolSearchMeta();
  renderToolsBulkBar();
}
function setToolSearch(el) {
  toolSearchQuery = el ? el.value : '';
  refreshToolsBox();
}
function clearToolSearch() {
  toolSearchQuery = '';
  const inp = document.getElementById('toolSearch');
  if (inp) { inp.value = ''; inp.focus(); }
  refreshToolsBox();
}
function toggleToolExpand(el) {
  if (!detailCache || !el || !el.dataset.tool) return;
  const expKey = detailCache.id + '::' + el.dataset.tool;
  if (expandedTools.has(expKey)) expandedTools.delete(expKey);
  else expandedTools.add(expKey);
  refreshToolsBox();
}
function copyToolSchema(toolName) {
  if (!detailCache || !toolName) return;
  const t = (detailCache.tools_list || []).find(x => x.name === toolName);
  const txt = t && t.input_schema ? JSON.stringify(t.input_schema, null, 2) : '{}';
  copyText(txt);
  toast('Sch\u00e9ma JSON copi\u00e9', 'ok', 1800);
}
function copyToolRpc(toolName) {
  if (!detailCache || !toolName) return;
  const t = (detailCache.tools_list || []).find(x => x.name === toolName);
  const expKey = detailCache.id + '::' + toolName;
  let args = buildArgsTemplate(t && t.input_schema);
  if (toolArgsDraft.has(expKey)) {
    const raw = toolArgsDraft.get(expKey);
    try {
      args = raw.trim() ? JSON.parse(raw) : {};
    } catch (e) {
      toast('Brouillon JSON invalide : ' + e.message, 'err', 3500);
      return;
    }
  }
  const rpc = {jsonrpc: '2.0', id: 1, method: 'tools/call', params: {name: toolName, arguments: args}};
  copyText(JSON.stringify(rpc, null, 2));
  toast('Payload tools/call copi\u00e9', 'ok', 1800);
}
function copyToolResult(id, toolName) {
  if (!id || !toolName) return;
  const st = toolTestState.get(id + '::' + toolName);
  if (!st) return;
  const txt = st.error ? String(st.error) : (st.result !== undefined ? JSON.stringify(st.result, null, 2) : '');
  if (txt) copyText(txt);
}
function saveToolArgsDraft(el) {
  if (!el || !el.dataset.id || !el.dataset.tool) return;
  toolArgsDraft.set(el.dataset.id + '::' + el.dataset.tool, el.value);
}
function formatToolArgsDraft(id, toolName) {
  if (!detailCache || !id || !toolName) return;
  const expKey = id + '::' + toolName;
  const t = (detailCache.tools_list || []).find(x => x.name === toolName);
  const raw = toolArgsDraft.has(expKey)
    ? toolArgsDraft.get(expKey)
    : JSON.stringify(buildArgsTemplate(t && t.input_schema), null, 2);
  try {
    const parsed = raw.trim() ? JSON.parse(raw) : {};
    toolArgsDraft.set(expKey, JSON.stringify(parsed, null, 2));
    refreshToolsBox();
    toast('JSON format\u00e9', 'ok', 1200);
  } catch (e) {
    toast('JSON invalide : ' + e.message, 'err', 3500);
  }
}
function resetToolArgsDraft(id, toolName) {
  if (!detailCache || !id || !toolName) return;
  const expKey = id + '::' + toolName;
  const t = (detailCache.tools_list || []).find(x => x.name === toolName);
  toolArgsDraft.set(expKey, JSON.stringify(buildArgsTemplate(t && t.input_schema), null, 2));
  toolTestState.delete(expKey);
  refreshToolsBox();
}
async function runToolTest(id, toolName) {
  if (!id || !toolName) return;
  const expKey = id + '::' + toolName;
  const raw = toolArgsDraft.has(expKey)
    ? toolArgsDraft.get(expKey)
    : (() => {
        const t = detailCache && (detailCache.tools_list || []).find(x => x.name === toolName);
        return JSON.stringify(buildArgsTemplate(t && t.input_schema), null, 2);
      })();
  let parsed;
  try {
    parsed = raw.trim() ? JSON.parse(raw) : {};
    if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed)) {
      throw new Error('Les arguments doivent \u00eatre un objet JSON { ... }.');
    }
  } catch (e) {
    toolTestState.set(expKey, {error: 'JSON invalide : ' + e.message});
    refreshToolsBox();
    return;
  }
  toolTestState.set(expKey, {loading: true});
  refreshToolsBox();
  const j = await postAction({action: 'call_tool', id, tool: toolName, arguments: parsed}, {quiet: true});
  if (j.ok) {
    toolTestState.set(expKey, {result: j.result, elapsed_ms: j.elapsed_ms});
  } else {
    toolTestState.set(expKey, {error: j.error || 'erreur lors de l\u2019appel'});
  }
  refreshToolsBox();
}
async function setAllTools(id, enableAll) {
  if (!detailCache || detailCache.id !== id) return;
  const list = (detailCache.tools_list || []).filter(t => enableAll ? t.disabled : !t.disabled);
  if (!list.length) return;
  const btns = [...document.querySelectorAll('.tools-bar button[data-act="tools-all-on"], .tools-bar button[data-act="tools-all-off"]')];
  btns.forEach(b => { b.disabled = true; });
  try {
    // UI-C02 : 1 seule action atomique côté moteur au lieu de N requêtes parallèles.
    await postAction({action: 'set_all_tools', id, enable: !!enableAll}, {quiet: true});
    const r = await fetch('/api/detail?id=' + encodeURIComponent(id));
    if (r.ok) { detailCache = await r.json(); renderDetail(); }
    await load();
  } finally {
    btns.forEach(b => { b.disabled = false; });
  }
}

function renderDetail() {
  const s = detailCache;
  if (!s || s.id !== selectedId) return;
  const aEl = document.activeElement;
  if (aEl && (aEl.id === 'scProgram' || aEl.id === 'scArgs' || aEl.id === 'scWorkdir' || aEl.id === 'toolSearch'
    || aEl.id === 'swAskPrompt' || aEl.id === 'swAskFrom' || aEl.id === 'swAskModel' || aEl.id === 'swCfgEditor'
    || (typeof swarmTypingInView === 'function' && swarmTypingInView())
    || (aEl.classList && aEl.classList.contains('tool-args-ta')))) return;
  const upd = srvUpdateInfo(s);
  const sig = JSON.stringify([s, detailTab, toolSearchQuery, Object.keys(FRAMEWORKS).length, upd.hasUpdate, upd.latestVer, localClientState()]);
  const contentEl = document.getElementById('content');
  if (selectedId && sig === _sigDetail && contentEl && contentEl.querySelector('.d-head')) return;
  _sigDetail = sig;
  const sameSrv = contentEl && contentEl.dataset.srvId === s.id;
  // Saisie en cours seulement : une valeur préremplie intacte suit le serveur.
  const typed = {};
  const editOpen = Boolean(sameSrv && contentEl.querySelector('details.startcmd-edit[open]'));
  if (sameSrv) {
    ['scProgram', 'scArgs', 'scWorkdir'].forEach(idOld => {
      const el = document.getElementById(idOld);
      if (el && el.value !== el.defaultValue) typed[idOld] = el.value;
    });
  }
  const focusSpec = captureFocusIn(contentEl);
  const isHttps = !!(s.transport === 'http' && s.transport_info && s.transport_info.tls);
  const ti = s.transport === 'http'
    ? `${isHttps ? 'HTTPS' : 'HTTP'} ${s.transport_info.host ? s.transport_info.host + ':' : ''}${s.transport_info.port}${s.transport_info.path || '/mcp'}`
    : `stdio \u00b7 ${s.transport_info.program} ${(s.transport_info.args || []).join(' ')}`;
  const kvRow = (k, v) => {
    const cpy = v && v !== '—';
    return `<div class="k">${k}</div><div class="v${cpy ? ' cpy' : ''}"${cpy
      ? ` role="button" tabindex="0" aria-label="Copier ${esc(k)} : ${esc(v)}" title="Cliquer pour copier dans le presse-papiers" data-act="copy-self"` : ''}>${esc(v)}</div>`;
  };
  const kv = [
    ['id', s.id], ['transport', ti],
    ...(s.transport === 'http' && Array.isArray(s.transport_info.headers) && s.transport_info.headers.length
      ? [['en-t\u00eates', s.transport_info.headers.join(', ') + ' (masqu\u00e9s)']] : []),
    ['origine', s.origin],
    ['bind', s.bound_host ?? '—'], ['serveur MCP', s.server_name ?? '—'],
    ['version', s.version ?? '—'], ['protocole', s.protocol ?? '—'],
    ['framework', s.framework
      ? ((FRAMEWORKS[s.framework] || {label: s.framework, lang: '?'}).label
         + ' (' + (FRAMEWORKS[s.framework] || {lang: s.lang || '?'}).lang
         + ' · spec ' + (s.protocol || '?') + ')')
      : '—'],
    ...(s.in_container ? [['conteneur', s.container_name ? 'Docker (' + s.container_name + ')' : 'Docker']] : []),
    ['sonde', s.via_ssh ? 'via SSH (interne à la machine)' : 'directe'],
    ['latence', s.latency_ms != null ? s.latency_ms + ' ms' : '—'],
    ['dernier vu', s.last_seen ? new Date(s.last_seen * 1000).toLocaleString('fr-FR') : '—'],
    ['erreur', s.last_error ?? '—'],
  ].map(([k, v]) => kvRow(k, v)).join('');
  const isLocked = srvIsLocked(s);
  const lockKind = srvLockKind(s);
  const starting = !isLocked && s.enabled && s.managed && s.state !== 'UP';
  const dispState = srvDisplayState(s);
  const stateLbl = srvStateLabel(s);
  const stateTip = srvStateTitle(s);
  const etatProcess = s.state === 'UP' ? 'en marche'
    : isLocked
      ? (lockKind === 'bearer'
          ? 'actif \u2014 prot\u00e9g\u00e9 par jeton Bearer (401)'
          : 'actif \u2014 verrouill\u00e9 par signature Ed25519 (401)')
    : starting ? 'au d\u00e9marrage\u2026'
    : s.state === 'PORT-ONLY' ? 'port occup\u00e9 (aucune r\u00e9ponse MCP)'
    : s.state === 'DISABLED' ? 'd\u00e9sactiv\u00e9' : 'arr\u00eat\u00e9';
  const cmd = s.start_cmd
    ? joinArgs([s.start_cmd.program, ...(s.start_cmd.args || [])]) + (s.start_cmd.workdir ? '  \u00b7  ' + s.start_cmd.workdir : '')
    : null;
  const kvd = [
    ['contr&ocirc;le', s.managed ? 'process lanc\u00e9 et maintenu par MCP Control'
      : (cmd ? 'commande pr\u00eate \u2014 process externe non d\u00e9marr\u00e9 par ici' : 'aucune \u2014 process externe')],
    ['&eacute;tat du process', etatProcess],
    ['pid', s.pid ?? '—'],
    ['auto-restart', !cmd ? '\u2014' : s.auto_restart ? 'ON \u2014 relance automatique au boot/crash' : 'OFF'],
    ['commande', cmd ?? '—'],
  ].map(([k, v]) => kvRow(k, v)).join('');
  const needsPair = s.transport === 'http' && isLocked;
  const foldOpen = name => {
    try {
      const v = localStorage.getItem('mcc.fold.' + name);
      if (v !== null) return v === 'true';
    } catch (e) {}
    return name === 'demarrage' && !s.start_cmd && s.state !== 'UP' && !needsPair;
  };
  const fold = (name, title, inner) =>
    `<details class="fold" data-fold="${name}"${foldOpen(name) ? ' open' : ''}><summary>${title}</summary>${inner}</details>`;
  const nOn = (s.tools_list || []).filter(t => !t.disabled).length;
  const nTot = (s.tools_list || []).length;
  const toolsHtml = `<h2 class="sec">Outils &mdash; ${esc(nOn)} actif${nOn > 1 ? 's' : ''} sur ${esc(nTot)}${nTot - nOn ? ` (${esc(nTot - nOn)} d&eacute;sactiv&eacute;${nTot - nOn > 1 ? 's' : ''})` : ''}</h2>
    ${nTot > 0 ? `<div class="tools-bar">
      <div class="tools-search-wrap">
        <label for="toolSearch" class="sr-only">Rechercher un outil</label>
        <input id="toolSearch" placeholder="Filtrer les outils de ce serveur&hellip;" data-act="tool-search" value="${esc(toolSearchQuery)}">
        <button type="button" id="toolSearchClear" class="search-clear" ${toolSearchQuery ? '' : 'hidden'} data-act="tool-search-clear" aria-label="Effacer le filtre d'outils">&times;</button>
      </div>
      <span id="toolSearchCount" class="tool-search-count" ${toolSearchQuery ? '' : 'hidden'}></span>
      <button type="button" data-act="tools-all-on" data-id="${esc(s.id)}" ${nOn === nTot ? 'disabled' : ''}>${ic('check')} Tout activer</button>
      <button type="button" data-act="tools-all-off" data-id="${esc(s.id)}" ${nOn === 0 ? 'disabled' : ''}>${ic('x')} Tout couper</button>
    </div>` : ''}
    <div id="toolsBulkBar" class="bulk-bar tools-bulk-bar" hidden role="region" aria-label="Actions de groupe sur les outils s&eacute;lectionn&eacute;s"></div>
    <div id="toolsRowsBox">${renderToolsRowsHtml(s)}</div>`;
  const endpointLabel = s.transport === 'http'
    ? (isHttps ? srvUrl(s) : ((s.transport_info.host || '127.0.0.1') + ':' + s.transport_info.port + (s.transport_info.path || '/mcp')))
    : (hybridUrl(s) || ('stdio · ' + (s.transport_info.program || '')));
  const showErrBanner = !!(s.last_error && !(needsPair && /401|server_pair|signature|verrouill/i.test(s.last_error)));
  contentEl.dataset.srvId = s.id;
  contentEl.innerHTML = `
    <nav class="crumb" aria-label="Fil d'Ariane"><button type="button" class="crumb-link" data-act="go-home">Tableau de bord</button><span class="crumb-sep" aria-hidden="true">/</span><b>${esc(s.label)}</b>${isSwarmServer(s) ? `<button type="button" class="sw-back-btn crumb-back" data-act="swarm-agent-back" title="${esc(typeof swarmBackHintLabel === 'function' ? swarmBackHintLabel() : 'Revenir \u00e0 la vue pr\u00e9c\u00e9dente')}">&larr; Pr&eacute;c&eacute;dent</button>` : ''}</nav>
    <div class="d-head st-${esc(dispState)}">
      <div class="d-head-top">
        <span class="dot dot-lg ${esc(dispState)}"></span>${srvStoreLogo(s, true)}
        <h1>${esc(s.label)}</h1>
        <span class="pill ${esc(dispState)}"${stateTip ? ` title="${esc(stateTip)}"` : ''}>${esc(stateLbl)}</span>
        <button type="button" class="d-head-endpoint cpy" data-act="copy-text" data-text="${esc(endpointLabel)}" title="Cliquer pour copier : ${esc(endpointLabel)}">${ic('copy')}<span>${esc(endpointLabel)}</span></button>
      </div>
      <div class="d-meta-strip">
        ${langChip(s)}
        ${dockerBadge(s, true)}
        ${typeBadge(s)}
        ${swarmBadge(s)}
        ${frameworkBadge(s)}
        ${lockBadge(s, true)}
        ${s.transport === 'stdio' ? '<span class="tag hybrid" title="Pont hybride natif MCP Control : Streamable HTTP POST ' + esc(s.hybrid_path || '') + ' prot&eacute;g&eacute; par signature Ed25519 LiteMCP">HYBRIDE &middot; HTTP + AUTH</span>' : ''}
        ${s.transport === 'http' && !s.via_ssh && s.hybrid_path ? '<span class="tag hybrid" title="Pont hybride natif MCP Control : Streamable HTTP POST ' + esc(s.hybrid_path || '') + ' prot&eacute;g&eacute; par signature Ed25519 LiteMCP">HYBRIDE &middot; ' + (isHttps ? 'HTTPS' : 'HTTP') + ' + AUTH</span>' : ''}
        ${s.via_ssh ? '<span class="tag hybrid" title="Pont hybride natif MCP Control : Streamable HTTP POST ' + esc(s.hybrid_path || '') + ' prot&eacute;g&eacute; par signature Ed25519 LiteMCP via SSH">HYBRIDE &middot; SSH + AUTH</span>' : ''}
        ${s.protocol ? `<span class="d-meta-pill">MCP ${esc(s.protocol)}</span>` : ''}
        ${s.server_name ? `<span class="d-meta-pill">${esc(s.server_name)}${s.version ? ' v' + esc(s.version) : ''}</span>` : ''}
        ${s.latency_ms != null ? `<span class="d-meta-pill">${esc(String(s.latency_ms))} ms</span>` : ''}
        ${s.pid ? `<span class="d-meta-pill">PID ${esc(String(s.pid))}</span>` : ''}
      </div>
      <div class="d-actions">
        <div class="d-act-grp">
          ${upd.hasUpdate ? `<button type="button" class="primary" data-act="update-server" data-store-id="${esc(upd.storeId)}" data-host="${esc(upd.host)}" data-id="${esc(s.id)}" title="Mettre \u00e0 jour ${esc(s.label)} (${esc(fmtStoreVer(upd.currentVer))} \u2192 ${esc(fmtStoreVer(upd.latestVer))})${upd.host !== 'local' ? ' sur ' + esc(upd.host) : ''}">${ic('download')} Mettre &agrave; jour (${esc(fmtStoreVer(upd.latestVer))})</button>` : ''}
          ${s.can_start && s.state !== 'UP' ? `<button type="button" class="primary" data-act="row-act" data-op="start" data-id="${esc(s.id)}">${ic('play')} D&eacute;marrer</button>` : ''}
          ${(s.can_start || s.via_ssh) && s.state === 'UP' ? `<button type="button" class="danger" data-act="row-act" data-op="kill" data-id="${esc(s.id)}">${ic('stop')} Arr&ecirc;ter</button>` : ''}
          <button type="button" data-act="row-act" data-op="refresh" data-id="${esc(s.id)}">${ic('activity')} Sonder</button>
          ${s.origin !== 'seed' && (s.transport === 'http' || s.transport === 'stdio') ? `<button type="button" data-act="configure-credentials" data-id="${esc(s.id)}">${ic('gear')} Configurer</button>` : ''}
        </div>
        <span class="d-act-sep" aria-hidden="true"></span>
        <div class="d-act-grp">
          ${s.can_start ? `<button type="button" class="autobtn ${s.auto_restart?'on':''}" role="switch" aria-checked="${s.auto_restart?'true':'false'}" data-act="set-auto" data-id="${esc(s.id)}" data-on="${s.auto_restart?'0':'1'}"
            title="Autoboot : relance automatique de ce serveur au d&eacute;marrage de MCP Control et apr&egrave;s un crash">${ic('zap')} Autoboot ${s.auto_restart?'ON':'OFF'}</button>` : ''}
          <button type="button" class="favbtn ${s.favorite?'on':''}" role="switch" aria-checked="${s.favorite?'true':'false'}" data-act="set-fav" data-id="${esc(s.id)}" data-on="${s.favorite?'0':'1'}"
            title="Favori : &eacute;pingle ce serveur en haut de sa section dans l'explorateur (persist&eacute;)">${ic('star')} Favori</button>
        </div>
        <div class="d-act-grp d-act-right">
          <button type="button" class="btn-ghost" data-act="hide-server" data-id="${esc(s.id)}" title="Masquer ce serveur de l'affichage (session seulement : il revient &agrave; la r&eacute;ouverture de l'app)">${ic('eyeOff')} Masquer</button>
          <button type="button" data-act="row-act" data-op="toggle" data-id="${esc(s.id)}" title="${s.enabled
            ? 'Mettre en pause : le process est arr&ecirc;t&eacute; et le serveur n&#39;est plus sond&eacute; (il reste dans la liste, r&eacute;activable d&#39;un clic)'
            : 'Reprendre la supervision : le serveur sera sond&eacute; et d&eacute;marr&eacute; si une commande est connue'}">${s.enabled ? ic('pause') + ' Pause' : ic('play') + ' Reprendre'}</button>
          ${s.origin !== 'seed'
            ? `<button type="button" class="danger" data-act="remove-srv" data-id="${esc(s.id)}">${ic('trash')} Supprimer</button>`
            : `<button type="button" class="danger" data-act="remove-seed" data-id="${esc(s.id)}" title="Supprime ce seed de la config : il ne sera pas r&eacute;inject&eacute; au red&eacute;marrage">${ic('trash')} Supprimer</button>`}
        </div>
      </div>
    </div>
    ${needsPair
      ? (lockKind === 'bearer'
          ? `<div class="d-lock-banner"><div>${ic('lock')} <b>Serveur prot&eacute;g&eacute; par jeton Bearer (HTTP 401)</b> &mdash; configurez l&rsquo;en-t&ecirc;te <code>Authorization: Bearer &lt;jeton&gt;</code> pour autoriser la sonde et le proxy.</div><button type="button" class="primary" data-act="configure-credentials" data-id="${esc(s.id)}">${ic('lock')} Configurer le jeton</button></div>`
          : `<div class="d-lock-banner"><div>${ic('lock')} <b>Serveur verrouill&eacute; par signature Ed25519 (RFC 9421)</b> &mdash; associez l'identit&eacute; locale <code>mcc-server</code> pour autoriser la sonde et le proxy.</div><button type="button" class="primary" data-act="server-pair" data-id="${esc(s.id)}">${ic('lock')} Appairer ce serveur</button></div>`)
      : ''}
    ${s.origin === 'seed' ? '<div class="seed-note">Serveur seed : <b>Supprimer</b> l&rsquo;efface m&ecirc;me apr&egrave;s red&eacute;marrage (consign&eacute; dans config.json) ; <b>Pause</b> l&rsquo;&eacute;teint sans le supprimer.</div>' : ''}
    ${showErrBanner ? `<div class="d-err"><span class="d-err-msg">${ic('warn')}<span>${esc(s.last_error)}</span></span>${errAction(s)}</div>` : ''}
    ${fold('demarrage', 'D&eacute;marrage', `<div class="kv">${kvd}</div>${startCmdForm(s)}`)}
    ${fold('infos', 'Informations', `<div class="kv">${kv}</div>`)}
    <div class="tabs" role="tablist" aria-label="Vues du serveur">
      ${s.swarm_kind === 'resident' ? `<button type="button" class="tab ${detailTab === 'swarm-chat' ? 'sel' : ''}" role="tab" id="dtab-swarm-chat" aria-selected="${detailTab === 'swarm-chat' ? 'true' : 'false'}" aria-controls="dpanel-main" tabindex="${detailTab === 'swarm-chat' ? '0' : '-1'}" data-act="detail-tab" data-tab="swarm-chat">Conversation</button>` : ''}
      <button type="button" class="tab ${(detailTab === 'outils' || (s.swarm_kind !== 'resident' && (detailTab === 'swarm-chat' || detailTab === 'swarm-cfg'))) ? 'sel' : ''}" role="tab" id="dtab-outils" aria-selected="${(detailTab === 'outils' || (s.swarm_kind !== 'resident' && (detailTab === 'swarm-chat' || detailTab === 'swarm-cfg'))) ? 'true' : 'false'}" aria-controls="dpanel-main" tabindex="${(detailTab === 'outils' || (s.swarm_kind !== 'resident' && (detailTab === 'swarm-chat' || detailTab === 'swarm-cfg'))) ? '0' : '-1'}" data-act="detail-tab" data-tab="outils">Outils (${esc(nTot)})</button>
      ${s.swarm_kind === 'resident' ? `<button type="button" class="tab ${detailTab === 'swarm-cfg' ? 'sel' : ''}" role="tab" id="dtab-swarm-cfg" aria-selected="${detailTab === 'swarm-cfg' ? 'true' : 'false'}" aria-controls="dpanel-main" tabindex="${detailTab === 'swarm-cfg' ? '0' : '-1'}" data-act="detail-tab" data-tab="swarm-cfg">Config agent</button>` : ''}
      <button type="button" class="tab ${detailTab === 'conf' ? 'sel' : ''}" role="tab" id="dtab-conf" aria-selected="${detailTab === 'conf' ? 'true' : 'false'}" aria-controls="dpanel-main" tabindex="${detailTab === 'conf' ? '0' : '-1'}" data-act="detail-tab" data-tab="conf">Conf MCP</button>
    </div>
    <div id="dpanel-main" role="tabpanel" aria-labelledby="dtab-${esc((s.swarm_kind !== 'resident' && (detailTab === 'swarm-chat' || detailTab === 'swarm-cfg')) ? 'outils' : detailTab)}">
      ${detailTab === 'conf' ? confAgent(s)
        : (detailTab === 'swarm-chat' && s.swarm_kind === 'resident' && typeof renderSwarmDetailChat === 'function' ? renderSwarmDetailChat(s)
        : (detailTab === 'swarm-cfg' && s.swarm_kind === 'resident' && typeof renderSwarmDetailCfg === 'function' ? renderSwarmDetailCfg(s)
        : toolsHtml))}
    </div>`;
  if (sameSrv) {
    if (editOpen) contentEl.querySelector('details.startcmd-edit')?.setAttribute('open', '');
    for (const idOld in typed) {
      const el = document.getElementById(idOld);
      if (el) el.value = typed[idOld];
    }
  }
  updateToolSearchMeta();
  renderToolsBulkBar();
  restoreFocusIn(contentEl, focusSpec);
}

function goHome() {
  for (const id of ['storeDlg', 'settingsDlg', 'accessDlg', 'machineDlg', 'dlg']) {
    const d = document.getElementById(id);
    if (d && d.open) {
      if (id === 'accessDlg' && accessTimer) { clearInterval(accessTimer); accessTimer = null; }
      d.close();
    }
  }
  selectedId = null;
  selectedServers.clear();
  selectedTools.clear();
  activeView = 'dashboard';
  explorerTab = 'mcp';
  const bMcp = document.getElementById('explTabMcp');
  const bSw = document.getElementById('explTabSwarm');
  if (bMcp) { bMcp.classList.toggle('sel', true); bMcp.setAttribute('aria-selected', 'true'); }
  if (bSw) { bSw.classList.toggle('sel', false); bSw.setAttribute('aria-selected', 'false'); }
  if (typeof swarmStopPoll === 'function') swarmStopPoll();
  if (typeof updateSwarmTopbarActive === 'function') updateSwarmTopbarActive();
  detailCache = null;
  _lastSelectedSrvSig = '';
  _detailEtag = null;
  _detailEtagId = null;
  _sigDetail = '';
  _sigOverview = '';
  _sigServers = '';
  detailTab = 'outils';
  toolSearchQuery = '';
  overviewFilter = null;
  expStateFilter = 'all';
  const fInp = document.getElementById('srvFilter');
  if (fInp) fInp.value = '';
  document.querySelectorAll('#expStatePills .exp-pill').forEach(b => {
    const sel = b.dataset.mode === 'all';
    b.classList.toggle('sel', sel);
    b.setAttribute('aria-pressed', sel ? 'true' : 'false');
  });
  closeDiscoverMenu();
  ctxClose(false);
  const contentEl = document.getElementById('content');
  if (contentEl) {
    delete contentEl.dataset.srvId;
    contentEl.scrollTop = 0;
  }
  render();
}

function select(id, opts) {
  if (!id) { goHome(); return; }
  replierExplorateurEtroit();
  const s = byId(id);
  if (!(opts && opts.fromHistory) && s && isSwarmServer(s) && typeof swarmPushNav === 'function') {
    swarmPushNav();
  }
  if (s) {
    const wantTab = isSwarmServer(s) ? 'swarm' : 'mcp';
    if (explorerTab !== wantTab) {
      explorerTab = wantTab;
      selectedServers.clear();
      _sigServers = '';
      _sigAnn = '';
    }
  }
  activeView = 'dashboard';
  if (typeof swarmStopPoll === 'function') swarmStopPoll();
  if (typeof updateSwarmTopbarActive === 'function') updateSwarmTopbarActive();
  const switched = selectedId !== id;
  selectedId = id;
  detailCache = null;
  _lastSelectedSrvSig = '';
  _detailEtag = null;
  _detailEtagId = null;
  _sigDetail = '';
  _sigOverview = '';
  if (switched) {
    toolSearchQuery = '';
    selectedTools.clear();
    lastToolAnchor = null;
    detailTab = (s && s.swarm_kind === 'resident') ? 'swarm-cfg' : 'outils';
    if (opts && opts.detailTab) detailTab = opts.detailTab;
  }
  renderServers();
  renderAnnouncements();
  const contentEl = document.getElementById('content');
  if (contentEl && s) {
    delete contentEl.dataset.srvId;
    contentEl.innerHTML = `<nav class="crumb" aria-label="Fil d'Ariane"><button type="button" class="crumb-link" data-act="go-home">Tableau de bord</button><span class="crumb-sep" aria-hidden="true">/</span><b>${esc(s.label)}</b>${isSwarmServer(s) ? `<button type="button" class="sw-back-btn crumb-back" data-act="swarm-agent-back" title="${esc(typeof swarmBackHintLabel === 'function' ? swarmBackHintLabel() : 'Revenir \u00e0 la vue pr\u00e9c\u00e9dente')}">&larr; Pr&eacute;c&eacute;dent</button>` : ''}</nav>
      <div class="loading-card" role="status" aria-live="polite"><span class="spin">${ic('refresh')}</span><span>Chargement des d&eacute;tails de <b>${esc(s.label)}</b>&hellip;</span></div>`;
  }
  load();
}

/* Un port fermé est un serveur arrêté : proposer les identifiants enverrait sur une
   fausse piste. Le bouton « Démarrer » existe déjà quand la commande est connue. */
function errAction(s) {
  if (s.origin === 'seed' || (s.transport !== 'stdio' && s.transport !== 'http')) return '';
  if (s.transport === 'http' && s.state === 'DOWN' && !/\b40[13]\b|jeton|token|auth/i.test(s.last_error || '')) {
    return canEditStartCmd(s) && !s.can_start
      ? `<button type="button" class="primary d-err-btn" data-act="edit-start-cmd">${ic('play')} Indiquer comment le lancer</button>`
      : '';
  }
  return `<button type="button" class="primary d-err-btn" data-act="configure-credentials" data-id="${esc(s.id)}">${ic('gear')} Configurer la connexion</button>`;
}
function canEditStartCmd(s) {
  const host = s.transport_info && s.transport_info.host;
  return s.transport === 'http' && s.origin !== 'seed' && (!host || isLoopbackHost(host) || s.via_ssh);
}
function editStartCmd() {
  const d = document.querySelector('details.fold[data-fold="demarrage"]');
  if (!d) return;
  d.open = true;
  saveFold(d);
  const sub = d.querySelector('details.startcmd-edit');
  if (sub) sub.open = true;
  const i = document.getElementById('scProgram');
  if (i) { i.focus(); }
}
/* Formulaire « commande de lancement » : pour un serveur local découvert par
   scan (port connu, commande inconnue) — poser la commande fait apparaître les
   boutons ▶/■ et l'autoboot, comme un serveur ajouté à la main. */
function startCmdForm(s) {
  if (s.transport === 'stdio' || s.origin === 'seed') return '';
  const host = s.transport_info && s.transport_info.host;
  if (host && !isLoopbackHost(host) && !s.via_ssh) return '<div class="conf-note note-gap">Serveur distant : la commande de lancement appartient &agrave; sa machine (' + esc(host) + '), pas à MCP Control.</div>';
  const port = (s.transport_info || {}).port || 0;
  const cmd = s.start_cmd;
  const form = `<div class="machine-form">
      <input id="scProgram" aria-label="Programme de lancement" placeholder="programme (ex. node, python)" value="${esc(cmd ? cmd.program : '')}">
      <input id="scArgs" aria-label="Arguments de lancement" placeholder="arguments (ex. server.js --port ${esc(String(port))})" value="${esc(cmd ? joinArgs(cmd.args) : '')}">
      <input id="scWorkdir" aria-label="Dossier de travail" placeholder="dossier (optionnel)" value="${esc(cmd && cmd.workdir ? cmd.workdir : '')}">
      <button type="button" class="primary" data-act="set-start-cmd" data-id="${esc(s.id)}">Enregistrer</button>
      ${cmd ? `<button type="button" class="danger" data-act="clear-start-cmd" data-id="${esc(s.id)}">Retirer</button>` : ''}
    </div>`;
  if (cmd) {
    return `<details class="startcmd-form startcmd-edit note-gap"><summary>Modifier la commande</summary>
      <div class="conf-note">Entourez de guillemets un argument qui contient des espaces. Le changement s&rsquo;applique au prochain d&eacute;marrage.</div>
      ${form}</details>`;
  }
  const intro = s.via_ssh
    ? 'Aucune commande de lancement connue pour ce serveur distant (' + esc(host || '') + '). Indiquez comment le lancer sur sa machine, via SSH :'
    : 'MCP Control ne sait pas encore d&eacute;marrer ce serveur. Indiquez sa commande pour obtenir les boutons <b>D&eacute;marrer</b>, <b>Arr&ecirc;ter</b> et <b>Autoboot</b> :';
  return `<div class="startcmd-form note-gap"><div class="conf-note">${intro}</div>${form}</div>`;
}
/* La fiche ne se redessine pas pendant une saisie et reprend le texte en cours : une
   fois la commande enregistrée ou retirée, les champs ne sont plus une saisie. */
function releaseStartCmdForm() {
  ['scProgram', 'scArgs', 'scWorkdir'].forEach(i => {
    const el = document.getElementById(i);
    if (el) { el.blur(); el.removeAttribute('id'); }
  });
  document.querySelector('details.startcmd-edit')?.removeAttribute('open');
}
async function clearStartCmd(id) {
  const ok = await askConfirm({
    title: 'Retirer la commande de lancement',
    msg: 'MCP Control ne pourra plus d\u00e9marrer ni relancer ce serveur.',
    detail: 'Un serveur en cours d\u2019ex\u00e9cution n\u2019est pas arr\u00eat\u00e9.',
    okLabel: 'Retirer',
    danger: true,
  });
  if (!ok) return;
  const j = await postAction({action: 'set_start_cmd', id, program: null}, {quiet: true});
  if (!j.ok) { toast(j.error || 'erreur', 'err', 4000); return; }
  toast('Commande retir\u00e9e', 'ok');
  releaseStartCmdForm();
  detailCache = null; _detailEtag = null; _lastSelectedSrvSig = '';
  await load();
}
async function setStartCmd(id) {
  const program = (document.getElementById('scProgram').value || '').trim();
  const args = splitArgs(document.getElementById('scArgs').value);
  const workdir = (document.getElementById('scWorkdir').value || '').trim();
  if (!program) { toast('Programme requis (ex : node, python, chemin .exe)', 'err', 3500); return; }
  const j = await postAction({action: 'set_start_cmd', id, program, args, workdir: workdir || null}, {quiet: true});
  if (!j.ok) toast(j.error || 'erreur', 'err', 4000);
  else {
    toast('Commande enregistr\u00e9e', 'ok');
    releaseStartCmdForm();
    detailCache = null; _detailEtag = null; _lastSelectedSrvSig = '';
    await load();
  }
}
async function removeSrv(id) {
  const s = byId(id);
  const ok = await askConfirm({
    title: 'Supprimer ce serveur',
    msg: 'Supprimer \u00ab ' + (s ? (s.label || id) : id) + ' \u00bb de la liste ?',
    detail: 'Un serveur re-d\u00e9tect\u00e9 par un scan r\u00e9appara\u00eetra.',
    okLabel: 'Supprimer',
    danger: true,
  });
  if (!ok) return;
  selectedId = null; detailCache = null; _sigOverview = ''; _sigDetail = ''; _lastSelectedSrvSig = '';
  act('remove', id);
}
async function removeSeedForever(id) {
  const ok = await askConfirm({
    title: 'Retirer ce seed durablement',
    msg: 'Retirer ce seed DURABLEMENT ?',
    detail: 'Il ne sera pas r\u00e9inject\u00e9 au red\u00e9marrage de MCP Control.',
    okLabel: 'Retirer durablement',
    danger: true,
  });
  if (!ok) return;
  selectedId = null; detailCache = null; _sigOverview = ''; _sigDetail = ''; _lastSelectedSrvSig = '';
  postAction({action: 'remove', id, durable: true}).then(() => load());
}

