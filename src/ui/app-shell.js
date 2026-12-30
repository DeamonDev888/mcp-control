/* ===== Barre latérale ajustable (largeur mémorisée via data-w, 0 style inline) & repliable (Ctrl+B) ===== */
const snapExplW = w => Math.round(Math.min(520, Math.max(180, w)) / 10) * 10;
function toggleExplorer() {
  const expl = document.getElementById('explorer');
  const btn = document.getElementById('tbExplToggle');
  if (!expl) return;
  const collapsed = expl.classList.toggle('collapsed');
  if (btn) btn.setAttribute('aria-expanded', collapsed ? 'false' : 'true');
  try { localStorage.setItem('mcc.explorer.collapsed', collapsed ? '1' : '0'); } catch (e) {}
}
// Téléphone : l'explorateur couvre tout l'écran, on le replie pour montrer ce qui vient
// d'être choisi. La préférence enregistrée n'est pas touchée.
function replierExplorateurEtroit() {
  if (window.innerWidth > 600) return;
  const expl = document.getElementById('explorer');
  const btn = document.getElementById('tbExplToggle');
  if (expl) expl.classList.add('collapsed');
  if (btn) btn.setAttribute('aria-expanded', 'false');
}
(function () {
  const grip = document.getElementById('grip'), expl = document.getElementById('explorer');
  if (!grip || !expl) return;
  const setW = w => {
    const snapped = snapExplW(w);
    expl.dataset.w = String(snapped);
    grip.setAttribute('aria-valuenow', String(snapped));
    return snapped;
  };
  try {
    const saved = +localStorage.getItem('mcc.explorer.w');
    if (saved) setW(saved);
    else grip.setAttribute('aria-valuenow', String(snapExplW(expl.dataset.w || expl.getBoundingClientRect().width || 320)));
    // Sans préférence enregistrée, un écran étroit (accès par navigateur) s'ouvre
    // explorateur replié : sinon il ne reste presque rien au tableau de bord.
    const pref = localStorage.getItem('mcc.explorer.collapsed');
    if (pref === '1' || (pref === null && window.innerWidth < 600)) {
      expl.classList.add('collapsed');
      const btn = document.getElementById('tbExplToggle');
      if (btn) btn.setAttribute('aria-expanded', 'false');
    }
  } catch (e) {}
  grip.addEventListener('mousedown', e => {
    e.preventDefault();
    grip.classList.add('drag');
    expl.classList.add('resizing');
    const x0 = e.clientX, w0 = expl.getBoundingClientRect().width;
    const mv = ev => { setW(w0 + ev.clientX - x0); };
    const up = () => {
      try { localStorage.setItem('mcc.explorer.w', String(setW(expl.getBoundingClientRect().width))); } catch (e) {}
      grip.classList.remove('drag');
      expl.classList.remove('resizing');
      document.removeEventListener('mousemove', mv);
      document.removeEventListener('mouseup', up);
      window.removeEventListener('blur', up);
    };
    document.addEventListener('mousemove', mv);
    document.addEventListener('mouseup', up);
    window.addEventListener('blur', up);
  });
  grip.addEventListener('keydown', e => {
    let next = null;
    const cur = snapExplW(+(expl.dataset.w || expl.getBoundingClientRect().width || 320));
    if (e.key === 'ArrowLeft') next = cur - 20;
    else if (e.key === 'ArrowRight') next = cur + 20;
    else if (e.key === 'Home') next = 180;
    else if (e.key === 'End') next = 520;
    if (next === null) return;
    e.preventDefault();
    try { localStorage.setItem('mcc.explorer.w', String(setW(next))); } catch (er) {}
  });
})();

/* ===== Contrôles de fenêtre (desktop Tauri uniquement) ===== */
function tauriInvoke() {
  try {
    const I = window.__TAURI_INTERNALS__;
    if (I && typeof I.invoke === 'function') {
      return cmd => I.invoke(cmd, {});
    }
    const W = window.__TAURI__ && window.__TAURI__.window;
    if (!W) return null;
    const tw = W.getCurrentWindow ? W.getCurrentWindow() : (W.getCurrent ? W.getCurrent() : null);
    if (!tw) return null;
    return cmd => {
      if (cmd === 'plugin:window|start_dragging') return tw.startDragging();
      if (cmd === 'plugin:window|minimize') return tw.minimize();
      if (cmd === 'plugin:window|toggle_maximize') return tw.toggleMaximize();
      if (cmd === 'plugin:window|close') return tw.close();
    };
  } catch (e) { return null; }
}
/* Boutons de fenêtre visibles seulement si l'API fenêtre existe (desktop) :
   hors Tauri ils resteraient des boutons morts. Le drag + double-clic sur
   #titlebar est géré nativement par le script drag.js de Tauri 2 via
   data-tauri-drag-region="deep" (un seul appel IPC, zéro course). */
(function () {
  const inv = tauriInvoke();
  if (!inv) return;
  const box = document.getElementById('winCtrls');
  if (box) box.classList.add('on');
  // Filet de sécurité : écouteur sur WINDOW (phase bulle, donc APRÈS celui de
  // drag.js posé sur document). Si drag.js a pris le clic, il a appelé
  // stopImmediatePropagation → on ne reçoit rien (pas de double appel). S'il
  // ne l'a pas pris (script non injecté sur l'URL loopback, régression
  // Tauri…), on lance nous-mêmes le déplacement.
  window.addEventListener('mousedown', ev => {
    if (ev.button !== 0 || ev.defaultPrevented) return;
    const t = ev.target;
    if (!t || !t.closest || !t.closest('#titlebar')) return;
    if (t.closest('button,a,input,select,textarea,label,[role="menu"],[role="menuitem"],[tabindex]:not([tabindex="-1"]),#winCtrls')) return;
    ev.preventDefault();
    const cmd = ev.detail === 2 ? 'plugin:window|toggle_maximize' : 'plugin:window|start_dragging';
    try { Promise.resolve(inv(cmd)).catch(err => console.warn('[mcc] ' + cmd + ' refusé :', err)); }
    catch (e) { console.warn('[mcc] ' + cmd + ' a levé :', e); }
  });
})();
function winAction(op) {
  const inv = tauriInvoke();
  if (!inv) return;
  const cmds = {
    min: 'plugin:window|minimize',
    max: 'plugin:window|toggle_maximize',
    close: 'plugin:window|close',
  };
  const cmd = cmds[op];
  if (!cmd) return;
  try { Promise.resolve(inv(cmd)).catch(() => {}); } catch (e) { /* API refusée : aucun effet */ }
}

/* Journal replié PAR DÉFAUT (interface épurée) : l'opérateur l'ouvre d'un clic
   sur sa barre et son choix est retenu (localStorage). */
function toggleLog() {
  const lp = document.getElementById('logpanel');
  if (!lp) return;
  const min = lp.classList.toggle('min');
  const btn = document.getElementById('logToggleBtn');
  if (btn) btn.setAttribute('aria-expanded', min ? 'false' : 'true');
  try { localStorage.setItem('mcc.logmin', String(min)); } catch (e) {}
}
(function () {
  const lp = document.getElementById('logpanel');
  if (!lp) return;
  let v = null, exp = null;
  try {
    v = localStorage.getItem('mcc.logmin');
    exp = localStorage.getItem('mcc.logexpanded');
  } catch (e) {}
  const min = v === null ? true : v === 'true';
  lp.classList.toggle('min', min);
  const togBtn = document.getElementById('logToggleBtn');
  if (togBtn) togBtn.setAttribute('aria-expanded', min ? 'false' : 'true');
  const expanded = exp === 'true';
  lp.classList.toggle('expanded', expanded);
  const expBtn = document.getElementById('logExpandBtn');
  if (expBtn) {
    expBtn.classList.toggle('sel', expanded);
    expBtn.setAttribute('aria-pressed', expanded ? 'true' : 'false');
  }
})();
