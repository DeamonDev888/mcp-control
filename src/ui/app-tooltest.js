// ── Essai d'un outil : formulaire tiré du schéma, JSON au choix, historique ──
const toolMode = new Map();    // clé -> 'json' (sinon formulaire)
const toolFormRaw = new Map(); // clé -> {paramètre: texte saisi}
const toolHistory = new Map(); // clé -> 5 derniers appels, en mémoire seulement
let pendingToolFocus = null;   // clé à mettre sous les yeux après le prochain rendu

function toolProps(schema) {
  const p = schema && typeof schema === 'object' && schema.properties;
  if (!p || typeof p !== 'object') return [];
  // Les champs requis d'abord, dans l'ordre où le serveur les déclare.
  const req = Array.isArray(schema.required) ? schema.required : [];
  const rank = ([n]) => (req.includes(n) ? req.indexOf(n) : req.length);
  return Object.entries(p).sort((a, b) => rank(a) - rank(b));
}
function toolFieldKind(name, def) {
  if (!def || typeof def !== 'object') return 'json';
  if (Array.isArray(def.enum) && def.enum.length) return 'enum';
  const ty = Array.isArray(def.type) ? def.type.find(x => x !== 'null') : def.type;
  if (ty === 'boolean' || ty === 'number' || ty === 'integer') return ty;
  if (ty === 'array') return def.items && def.items.type === 'string' && !def.items.enum ? 'lines' : 'json';
  if (ty === 'string') return /te?xte?$|content|contenu|body|message|prompt|markdown|code|sql/i.test(name) ? 'long' : 'string';
  return 'json';
}
// Saisie -> arguments. Un champ vide n'est pas envoyé : le serveur applique son défaut.
function toolFormArgs(schema, raw) {
  const req = new Set((schema && schema.required) || []);
  const args = {}, errors = {};
  for (const [name, def] of toolProps(schema)) {
    const v = raw[name] === undefined ? '' : raw[name];
    const kind = toolFieldKind(name, def);
    if (v === '') { if (req.has(name)) errors[name] = 'Champ requis.'; continue; }
    if (kind === 'string' || kind === 'long') args[name] = v;
    else if (kind === 'lines') args[name] = v.split('\n').filter(x => x !== '');
    else if (kind === 'number' || kind === 'integer') {
      const n = Number(v.trim().replace(',', '.'));
      if (!v.trim() || !Number.isFinite(n) || (kind === 'integer' && !Number.isInteger(n))) {
        errors[name] = kind === 'integer' ? 'Un nombre entier est attendu.' : 'Un nombre est attendu.';
      } else args[name] = n;
    } else {
      try { args[name] = JSON.parse(v); } catch (e) { errors[name] = 'JSON invalide : ' + e.message; }
    }
  }
  return {args, errors};
}
// Arguments -> saisie. null quand le formulaire perdrait quelque chose.
function toolFormFill(schema, args) {
  if (!args || typeof args !== 'object' || Array.isArray(args)) return null;
  const props = new Map(toolProps(schema));
  const raw = {};
  for (const [name, v] of Object.entries(args)) {
    if (!props.has(name)) return null;
    const kind = toolFieldKind(name, props.get(name));
    if (kind === 'string' || kind === 'long') {
      if (typeof v !== 'string' || (kind === 'string' && v.includes('\n'))) return null;
      raw[name] = v;
    } else if (kind === 'lines') {
      if (!Array.isArray(v) || v.some(x => typeof x !== 'string' || x === '' || x.includes('\n'))) return null;
      raw[name] = v.join('\n');
    } else if (kind === 'number' || kind === 'integer') {
      if (typeof v !== 'number') return null;
      raw[name] = String(v);
    } else if (kind === 'boolean' || kind === 'enum') {
      raw[name] = JSON.stringify(v);
    } else raw[name] = JSON.stringify(v, null, 2);
  }
  return raw;
}
function toolOf(name) {
  return detailCache && (detailCache.tools_list || []).find(x => x.name === name);
}
function toolJsonDraft(expKey, schema) {
  return toolArgsDraft.has(expKey) ? toolArgsDraft.get(expKey)
    : JSON.stringify(buildArgsTemplate(schema), null, 2);
}

function renderToolFieldHtml(s, t, expKey, name, def, i, req, errors) {
  const raw = (toolFormRaw.get(expKey) || {})[name] || '';
  const kind = toolFieldKind(name, def);
  const id = 'tf_' + i + '_' + t.name.replace(/\W/g, '_');
  const err = errors[name];
  const attrs = `id="${esc(id)}" class="tf-in" data-act="tool-field" data-id="${esc(s.id)}" data-tool="${esc(t.name)}" data-key="${esc(name)}"`
    + (err ? ` aria-invalid="true" aria-describedby="${esc(id)}_err"` : '');
  const dflt = def && Object.prototype.hasOwnProperty.call(def, 'default') ? JSON.stringify(def.default) : '';
  const hint = dflt ? 'défaut : ' + dflt : (req ? '' : 'facultatif');
  let ctl;
  if (kind === 'enum' || kind === 'boolean') {
    const values = kind === 'enum' ? def.enum : [true, false];
    ctl = `<select ${attrs}><option value="">${esc(hint || 'choisir…')}</option>`
      + values.map(v => {
        const val = JSON.stringify(v);
        const label = kind === 'boolean' ? (v ? 'oui' : 'non') : String(v);
        return `<option value="${esc(val)}"${val === raw ? ' selected' : ''}>${esc(label)}</option>`;
      }).join('') + '</select>';
  } else if (kind === 'long' || kind === 'lines' || kind === 'json') {
    const ph = kind === 'lines' ? 'une valeur par ligne' : kind === 'json' ? 'JSON' : hint;
    // Le saut de ligne après la balise est consommé par l'analyseur HTML : sans
    // lui, une saisie commençant par un saut de ligne le perdrait.
    ctl = `<textarea ${attrs} rows="3" spellcheck="${kind === 'long'}" placeholder="${esc(ph)}">\n${escPre(raw)}</textarea>`;
  } else {
    ctl = `<input ${attrs} type="text" autocomplete="off"${kind === 'string' ? '' : ' inputmode="decimal"'} placeholder="${esc(hint)}" value="${esc(raw)}">`;
  }
  return `<div class="tf-row${err ? ' bad' : ''}">
    <label class="tf-label" for="${esc(id)}"><code>${esc(name)}</code>${req ? '<span class="param-req">requis</span>' : ''}<span class="param-type">${esc(formatSchemaType(def))}</span></label>
    ${ctl}
    ${def && def.description ? `<div class="tf-help">${mdInline(def.description)}</div>` : ''}
    ${err ? `<div class="tf-err" id="${esc(id)}_err">${esc(err)}</div>` : ''}
  </div>`;
}
function renderToolHistoryHtml(s, t, expKey) {
  const h = toolHistory.get(expKey) || [];
  if (!h.length) return '';
  return `<div class="tool-hist" aria-label="Derniers appels">` + h.map((c, i) =>
    `<button type="button" class="hist-chip ${c.ok ? 'ok' : 'bad'}" data-act="tool-replay" data-id="${esc(s.id)}" data-tool="${esc(t.name)}" data-i="${i}" title="Reprendre ces arguments : ${esc(JSON.stringify(c.args))}">
      <span aria-hidden="true">${c.ok ? '✓' : '✗'}</span> ${esc(c.at)}${c.ms != null ? ' · ' + esc(String(c.ms)) + ' ms' : ''}</button>`).join('') + '</div>';
}
// Une réponse MCP est surtout du texte : l'afficher tel quel, pas échappé dans du JSON.
function renderToolResultBody(result) {
  const raw = hlJson(JSON.stringify(result, null, 2));
  const parts = result && Array.isArray(result.content) ? result.content : [];
  if (!parts.length || parts.some(p => !p || p.type !== 'text' || typeof p.text !== 'string')) return `<pre>${raw}</pre>`;
  const body = parts.map(p => {
    try {
      const v = JSON.parse(p.text);
      if (v && typeof v === 'object') return `<pre>${hlJson(JSON.stringify(v, null, 2))}</pre>`;
    } catch (e) {}
    return `<pre>${escPre(p.text)}</pre>`;
  }).join('');
  return `${body}<details class="tool-raw"><summary>Réponse MCP brute</summary><pre>${raw}</pre></details>`;
}
function renderToolResultHtml(s, t, st) {
  if (!st || st.fieldErrors) return '';
  if (st.loading) {
    return `<div class="tool-res" aria-busy="true"><div class="tool-res-head"><span class="spin">${ic('refresh')}</span><span>Ex&eacute;cution en cours&hellip;</span></div></div>`;
  }
  const bad = st.error !== undefined || !!(st.result && st.result.isError);
  const badge = st.error !== undefined ? '<span class="tool-res-err">Erreur</span>'
    : bad ? '<span class="tool-res-err">isError: true</span>' : '<span class="tool-res-ok">OK</span>';
  const ms = st.elapsed_ms != null ? `<span>${esc(String(st.elapsed_ms))} ms</span>` : '';
  return `<div class="tool-res" role="status"><div class="tool-res-head">${badge}${ms}<button type="button" class="copy-btn" data-act="copy-tool-res" data-id="${esc(s.id)}" data-tool="${esc(t.name)}">${ic('copy')}<span>Copier le r&eacute;sultat</span></button></div>${st.error !== undefined ? `<pre>${escPre(st.error)}</pre>` : renderToolResultBody(st.result)}</div>`;
}
function renderToolTesterHtml(s, t, expKey) {
  const schema = t.input_schema || null;
  const json = toolMode.get(expKey) === 'json';
  const st = toolTestState.get(expKey) || null;
  const errors = (st && st.fieldErrors) || {};
  const who = `data-id="${esc(s.id)}" data-tool="${esc(t.name)}"`;
  const req = new Set((schema && schema.required) || []);
  const props = toolProps(schema);
  const input = json
    ? `<textarea class="tool-args-ta" rows="6" spellcheck="false" aria-label="Arguments JSON pour ${esc(t.name)}" data-act="tool-args-input" ${who}>\n${esc(toolJsonDraft(expKey, schema))}</textarea>`
    : props.length
      ? `<div class="tf-grid">${props.map(([n, d], i) => renderToolFieldHtml(s, t, expKey, n, d, i, req.has(n), errors)).join('')}</div>`
      : '<div class="empty-note">Cet outil ne prend aucun argument.</div>';
  return `<div class="tool-sec-h"><span>Essayer l'outil</span>
      <span class="seg" role="group" aria-label="Mode de saisie">
        <button type="button" data-act="tool-mode" data-mode="form" ${who} aria-pressed="${!json}">Formulaire</button>
        <button type="button" data-act="tool-mode" data-mode="json" ${who} aria-pressed="${json}">JSON</button>
      </span></div>
    ${input}
    <div class="tool-actions-bar">
      <button type="button" class="primary" data-act="tool-run" ${who} title="Ctrl+Entr&eacute;e" ${st && st.loading ? 'disabled' : ''}>${st && st.loading ? `<span class="spin">${ic('refresh')}</span> Ex&eacute;cution&hellip;` : `${ic('play')} Ex&eacute;cuter`}</button>
      ${json ? `<button type="button" data-act="tool-args-format" ${who}>Formater</button>` : ''}
      <button type="button" data-act="tool-args-reset" ${who}>R&eacute;initialiser</button>
      ${renderToolHistoryHtml(s, t, expKey)}
    </div>
    ${renderToolResultHtml(s, t, st)}`;
}

function saveToolArgsDraft(el) {
  if (!el || !el.dataset.id || !el.dataset.tool) return;
  toolArgsDraft.set(el.dataset.id + '::' + el.dataset.tool, el.value);
}
function saveToolField(el) {
  const expKey = el.dataset.id + '::' + el.dataset.tool;
  const raw = toolFormRaw.get(expKey) || {};
  raw[el.dataset.key] = el.value;
  toolFormRaw.set(expKey, raw);
}
function setToolMode(id, name, mode) {
  const t = toolOf(name);
  if (!t) return;
  const expKey = id + '::' + name;
  if ((toolMode.get(expKey) === 'json') === (mode === 'json')) return;
  if (mode === 'json') {
    const raw = toolFormRaw.get(expKey);
    // Formulaire jamais touché : le modèle complet est un meilleur point de départ.
    if (raw && Object.values(raw).some(v => v !== '')) {
      const {args, errors} = toolFormArgs(t.input_schema, raw);
      for (const k of Object.keys(errors)) if (raw[k]) args[k] = raw[k];
      toolArgsDraft.set(expKey, JSON.stringify(args, null, 2));
    }
    toolMode.set(expKey, 'json');
  } else {
    const touched = toolArgsDraft.has(expKey);
    if (touched) {
      let raw = null;
      try { raw = toolFormFill(t.input_schema, JSON.parse(toolArgsDraft.get(expKey).trim() || '{}')); } catch (e) {}
      if (!raw) {
        toast('Ce JSON ne tient pas dans le formulaire : il reste affich\u00e9 tel quel.', 'err', 4000);
        return;
      }
      toolFormRaw.set(expKey, raw);
    }
    toolMode.delete(expKey);
  }
  toolTestState.delete(expKey);
  refreshToolsBox();
}
function formatToolArgsDraft(id, name) {
  const t = toolOf(name);
  if (!t) return;
  const expKey = id + '::' + name;
  try {
    const raw = toolJsonDraft(expKey, t.input_schema);
    toolArgsDraft.set(expKey, JSON.stringify(raw.trim() ? JSON.parse(raw) : {}, null, 2));
    refreshToolsBox();
    toast('JSON format\u00e9', 'ok', 1200);
  } catch (e) {
    toast('JSON invalide : ' + e.message, 'err', 3500);
  }
}
function resetToolArgsDraft(id, name) {
  const expKey = id + '::' + name;
  toolArgsDraft.delete(expKey);
  toolFormRaw.delete(expKey);
  toolTestState.delete(expKey);
  refreshToolsBox();
}
function replayToolCall(id, name, i) {
  const t = toolOf(name);
  const expKey = id + '::' + name;
  const call = (toolHistory.get(expKey) || [])[Number(i)];
  if (!t || !call) return;
  const raw = toolFormFill(t.input_schema, call.args);
  toolArgsDraft.set(expKey, JSON.stringify(call.args, null, 2));
  if (raw) toolFormRaw.set(expKey, raw); else toolMode.set(expKey, 'json');
  toolTestState.delete(expKey);
  refreshToolsBox();
}
async function runToolTest(id, name) {
  const t = toolOf(name);
  if (!id || !t) return;
  const expKey = id + '::' + name;
  if ((toolTestState.get(expKey) || {}).loading) return;
  let args;
  if (toolMode.get(expKey) === 'json') {
    try {
      const raw = toolJsonDraft(expKey, t.input_schema);
      args = raw.trim() ? JSON.parse(raw) : {};
      if (!args || typeof args !== 'object' || Array.isArray(args)) {
        throw new Error('Les arguments doivent \u00eatre un objet JSON { ... }.');
      }
    } catch (e) {
      toolTestState.set(expKey, {error: 'JSON invalide : ' + e.message});
      refreshToolsBox();
      return;
    }
  } else {
    const r = toolFormArgs(t.input_schema, toolFormRaw.get(expKey) || {});
    if (Object.keys(r.errors).length) {
      toolTestState.set(expKey, {fieldErrors: r.errors});
      refreshToolsBox();
      document.querySelector('#toolsRowsBox .tf-row.bad .tf-in')?.focus();
      return;
    }
    args = r.args;
  }
  toolTestState.set(expKey, {loading: true});
  refreshToolsBox();
  const j = await postAction({action: 'call_tool', id, tool: name, arguments: args}, {quiet: true});
  toolTestState.set(expKey, j.ok ? {result: j.result, elapsed_ms: j.elapsed_ms}
    : {error: j.error || 'erreur lors de l\u2019appel'});
  const h = toolHistory.get(expKey) || [];
  h.unshift({args, ok: !!j.ok && !(j.result && j.result.isError), ms: j.elapsed_ms,
    at: new Date().toLocaleTimeString('fr-FR')});
  toolHistory.set(expKey, h.slice(0, 5));
  refreshToolsBox();
}
// Outil choisi ailleurs (palette) : l'amener à l'écran, curseur dans le premier champ.
function focusPendingTool() {
  if (!pendingToolFocus || !detailCache || pendingToolFocus.id !== detailCache.id) return;
  const el = [...document.querySelectorAll('#toolsRowsBox .tool[data-tool]')]
    .find(x => x.dataset.tool === pendingToolFocus.tool);
  if (!el) return;
  pendingToolFocus = null;
  el.scrollIntoView({block: 'start'});
  (el.querySelector('.tf-in, .tool-args-ta, [data-act="tool-run"]') || el.querySelector('.tool-head-btn'))
    ?.focus({preventScroll: true});
}
document.addEventListener('keydown', ev => {
  if (ev.key !== 'Enter' || !(ev.ctrlKey || ev.metaKey)) return;
  const panel = ev.target.closest && ev.target.closest('.tool-panel');
  const run = panel && panel.querySelector('[data-act="tool-run"]');
  if (run) { ev.preventDefault(); runToolTest(run.dataset.id, run.dataset.tool); }
});
