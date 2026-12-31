/* ===== Polling armé sur les réglages =====
   Rythme normal : settings.refresh_secs (min 5 s), ré-armé à chaque état
   reçu. Panne moteur (lot C #2) : après le PREMIER échec de load(), réessai
   RAPIDE à 2 s (POLL_RETRY_MS) au lieu du prochain cycle complet — bandeau
   toujours au 2ᵉ échec, mais ~refresh_secs+2 s au lieu de ~2×refresh_secs ;
   pendant la panne, chaque échec réarme un réessai de 2 s (fourchette mission
   2 à 5 s) ; dès que le moteur répond, render() → armPolling() revient au
   rythme normal. Un seul timer à la fois : scheduleNext remplace le
   setTimeout en attente (fenêtre masquée : load() sort tôt, la chaîne reprend
   au retour par visibilitychange). */
let pollTimer = null;
const POLL_RETRY_MS = 2000; // panne : réessai rapide (lot C #2)
const POLL_UPDATE_MS = 350; // suivi temps réel pendant une mise à jour
function scheduleNext(ms) {
  if (pollTimer) clearTimeout(pollTimer);
  pollTimer = setTimeout(load, ms);
}
function armPolling() {
  if (_updatingNow || _updateRestarting || (state && state.update_status && state.update_status.active)) {
    scheduleNext(POLL_UPDATE_MS);
    return;
  }
  const secs = Math.max(5, (state && state.settings && state.settings.refresh_secs) || 5);
  scheduleNext(secs * 1000);
}
/* ===== Table action → fonction (lot S2) ==================================
   AUCUN attribut on* nulle part : chaque contrôle porte data-act (clé de
   cette table) et, au besoin, data-id / data-op / data-on / data-tab /
   data-mode / data-cat / data-key / data-tool / data-pair / data-right /
   data-i. Les valeurs data-* sont des CHAÎNES relues dans dataset — jamais
   évaluées, jamais concaténées dans du code : une valeur venue du moteur ne
   peut pas devenir du JavaScript. Tout texte affiché passe par esc() au
   moment où le HTML est écrit. */
/* ===== Menu « Découverte » (barre de titre : ports, réseau, machines) ===== */
function closeDiscoverMenu() {
  const menu = document.getElementById('discoverMenu');
  const btn = document.getElementById('tbDiscover');
  if (menu) menu.hidden = true;
  if (btn) btn.setAttribute('aria-expanded', 'false');
}
function toggleDiscoverMenu() {
  const menu = document.getElementById('discoverMenu');
  const btn = document.getElementById('tbDiscover');
  if (!menu || !btn) return;
  const open = menu.hidden;
  menu.hidden = !open;
  btn.setAttribute('aria-expanded', open ? 'true' : 'false');
  if (open) {
    const first = menu.querySelector('.tb-menu-item');
    if (first) first.focus();
  }
}
document.addEventListener('click', ev => {
  const menu = document.getElementById('discoverMenu');
  if (!menu || menu.hidden) return;
  const wrap = document.getElementById('tbDiscoverWrap');
  if (wrap && !wrap.contains(ev.target)) closeDiscoverMenu();
});
document.addEventListener('focusout', ev => {
  const menu = document.getElementById('discoverMenu');
  if (!menu || menu.hidden) return;
  const wrap = document.getElementById('tbDiscoverWrap');
  if (wrap && ev.relatedTarget && !wrap.contains(ev.relatedTarget)) closeDiscoverMenu();
});
document.addEventListener('keydown', ev => {
  if (ev.key !== 'Escape') return;
  const menu = document.getElementById('discoverMenu');
  if (menu && !menu.hidden) {
    closeDiscoverMenu();
    const btn = document.getElementById('tbDiscover');
    if (btn) btn.focus();
  }
});

const ACT = {
  // -- barre de titre, bandeaux, journal
  'toggle-explorer': () => toggleExplorer(),
  'logout': () => logout(),
  'discover-toggle': () => toggleDiscoverMenu(),
  'scan': () => { closeDiscoverMenu(); doScan(); },
  'scan-net': () => { closeDiscoverMenu(); doScanNet(); },
  'machines': () => { closeDiscoverMenu(); openMachineDlg(); },
  'expl-tab': el => setExplorerTab(el.dataset.tab),
  'swarm-install': el => swarmInstallOrchestrator(el),
  'swarm-refresh': () => swarmRefresh(true),
  'swarm-orch-update': el => swarmOrchUpdate(el),
  'swarm-sync-logos': () => swarmSyncLogos(),
  'swarm-live-toggle': () => swarmToggleLive(),
  'swarm-a2a-filter': el => swarmSetA2aFilter(el.dataset.mode),
  'swarm-a2a-send': () => swarmSendA2a(),
  'swarm-tab': el => swarmSetTab(el.dataset.tab),
  'swarm-guide-toggle': () => swarmToggleGuide(),
  'swarm-kpi-jump': el => swarmKpiJump(el.dataset.target),
  'swarm-open-inst-tab': el => swarmOpenInstTab(el.dataset.inst, el.dataset.tab),
  'swarm-inst-menu': (el, ev) => swarmInstCtx(ev, el.dataset.inst),
  'swarm-res-menu': (el, ev) => swarmResCtx(ev, el.dataset.resid),
  'swarm-open-console': el => swarmOpenConsole(el.dataset.target, el.dataset.agent, el.dataset.inst),
  'swarm-inst-change': el => swarmInstChange(el),
  'swarm-filter-change': () => swarmFilterChange(),
  'swarm-filter-reset': () => swarmFilterReset(),
  'swarm-toggle-create': () => swarmToggleCreate(),
  'swarm-quick-create': el => swarmQuickCreate(el.dataset.inst || ''),
  'swarm-new-inst': el => swarmNewInstChange(el),
  'swarm-new-cls': el => swarmNewClassChange(el),
  'swarm-pick-tpl': el => swarmPickTemplate(el.dataset.tpl),
  'swarm-pick-runner': el => swarmPickRunner(el.dataset.runner),
  'swarm-create-submit': () => swarmCreateSubmit(),
  'swarm-agent-start': el => swarmAgentStart(el.dataset.inst, el.dataset.name, el.dataset.runner),
  'swarm-agent-stop': el => swarmAgentStop(el.dataset.inst, el.dataset.name, el.dataset.runner),
  'swarm-agent-delete': el => swarmAgentDelete(el.dataset.inst, el.dataset.name, el.dataset.runner),
  'swarm-res-status': el => swarmResStatus(el.dataset.id),
  'swarm-res-stop': el => swarmResStop(el.dataset.id, el.dataset.clear === '1'),
  'swarm-res-logs': el => swarmToggleResLogs(el.dataset.id),
  'swarm-res-reload': el => swarmResReload(el.dataset.id),
  'swarm-rebuild': el => swarmRebuildAgent(el.dataset.inst, el.dataset.name),
  'swarm-res-mem-toggle': el => swarmToggleResMemory(el.dataset.id),
  'swarm-res-mem-search': el => swarmSearchResMemory(el.dataset.id),
  'swarm-res-mem-store': el => swarmStoreResMemory(el.dataset.id),
  'swarm-res-mem-forget': el => swarmForgetResMemory(el.dataset.id, el.dataset.memid),
  'swarm-res-hist-more': el => swarmLoadMoreHistory(el.dataset.id),
  'swarm-res-sess-reset': el => swarmResSessionReset(el.dataset.id),
  'swarm-res-sess-set': el => swarmResSessionSet(el.dataset.id),
  'swarm-set-cls': el => swarmChangeAgentClass(el),
  'swarm-follow-url': el => swarmFollowResidentUrl(el.dataset.url, el.dataset.name, el.dataset.inst),
  'swarm-bridge-op': el => swarmBridgeOp(el.dataset.id, el.dataset.port, el.dataset.op),
  'swarm-bridge-toggle': el => swarmToggleResBridge(el.dataset.id, el.dataset.port),
  'swarm-bridge-send': el => swarmBridgeSend(el.dataset.id, el.dataset.port),
  'swarm-bridge-turn': el => swarmBridgeTurn(el.dataset.id, el.dataset.port, el.dataset.turn),
  'swarm-a2a-clear': () => swarmClearA2a(),
  'swarm-console-target': el => swarmConsoleTargetChange(el),
  'swarm-send-ask': el => swarmSendAsk(el.dataset.target),
  'swarm-clear-feed': el => swarmClearFeed(el.dataset.target),
  'swarm-copy-msg': el => swarmCopyMsg(el.dataset.idx, el.dataset.target),
  'swarm-cfg-pick': el => swarmCfgPick(el),
  'swarm-cfg-file': el => swarmCfgFileSwitch(el.dataset.file),
  'swarm-cfg-save': () => swarmCfgSave(),
  'swarm-cfg-set-model': () => swarmCfgSetModel(),
  'swarm-cfg-set-agy-profile': () => swarmCfgSetAgyProfile(),
  'swarm-cfg-set-opencode-profile': () => swarmCfgSetOpencodeProfile(),
  'swarm-agy-refresh': () => swarmAgyRefresh(),
  'swarm-agy-login': () => swarmAgyLogin(),
  'swarm-agy-save-creds': () => swarmAgySaveCreds(),
  'swarm-agy-clear-key': () => swarmAgyClearKey(),
  'swarm-agy-hint-close': () => swarmAgyLoginHintClose(),
  'swarm-agy-copy-cmd': el => copyText(el.dataset.cmd || ''),
  'swarm-cfg-set-ac-mode': () => swarmCfgSetAcMode(),
  'swarm-ac-refresh': () => swarmAcRefresh(),
  'swarm-ac-doctor': () => swarmAcDoctor(),
  'swarm-ac-doctor-close': () => swarmAcDoctorClose(),
  'swarm-ac-inspect': el => swarmAcInspect(el.dataset.profile),
  'swarm-ac-inspect-close': () => swarmAcInspectClose(),
  'swarm-ac-filter': el => swarmAcSetFilter(el.dataset.mode),
  'swarm-ac-search': () => swarmAcSearchChange(),
  'swarm-ac-launch': el => swarmAcAction('launch', el.dataset.profile),
  'swarm-ac-stop': el => swarmAcAction('stop', el.dataset.profile),
  'swarm-ac-adopt': el => swarmAcAction('adopt', el.dataset.profile),
  'swarm-ac-purge': el => swarmAcPurge(el.dataset.profile),
  'swarm-harness-tab': el => swarmSetHarnessTab(el.dataset.harness),
  'swarm-harness-host': el => swarmSetHarnessHost(el.dataset.host),
  'swarm-machine': el => swarmSetMachine(el.dataset.machine),
  'swarm-open-harness': el => swarmOpenHarness(el.dataset.harness),
  'swarm-harness-refresh': el => swarmHarnessRefresh(el.dataset.harness),
  'swarm-harness-check-update': el => swarmHarnessCheckUpdate(el.dataset.harness),
  'swarm-harness-update': el => swarmHarnessUpdate(el.dataset.harness),
  'swarm-harness-login': el => swarmHarnessLoginStart(el.dataset.harness),
  'swarm-harness-login-poll': el => swarmHarnessLoginPoll(el.dataset.harness),
  'swarm-harness-login-code': el => swarmHarnessLoginCode(el.dataset.harness),
  'swarm-harness-login-cancel': el => swarmHarnessLoginCancel(el.dataset.harness),
  'swarm-harness-logout': el => swarmHarnessLogout(el.dataset.harness),
  'swarm-harness-copy-url': el => copyText(el.dataset.url || ''),
  'swarm-harness-out-close': () => swarmHarnessUpdateOutClose(),
  'swarm-harness-create': el => swarmHarnessCreateFrom(el.dataset.runner, el.dataset.clone),
  'swarm-cfg-set-env': () => swarmCfgSetEnv(),
  'swarm-cfg-set-sched': () => swarmCfgSetSched(),
  'swarm-cfg-clr-sched': () => swarmCfgClearSched(),
  'swarm-par-add': () => swarmParAdd(),
  'swarm-par-del': el => swarmParDel(el.dataset.idx),
  'swarm-par-run': () => swarmParRun(),
  'swarm-bg-run': () => swarmBgRun(),
  'swarm-run-ctrl': el => swarmRunCtrl(el.dataset.inst, el.dataset.op, el.dataset.runid, el.dataset.agent),
  'swarm-stream-more': () => swarmStreamMore(),
  'swarm-stream-close': () => swarmStreamClose(),
  'swarm-inspect-agent': el => swarmInspectAgent(el.dataset.inst, el.dataset.name, el.dataset.runner),
  'swarm-inspect-close': () => swarmInspectClose(),
  'swarm-agent-back': () => swarmAgentBack(),
  'swarm-agent-tab': el => swarmSetAgentTab(el.dataset.tab),
  'swarm-preset-model': el => swarmPresetModel(el.dataset.model),
  'swarm-preset-tok': el => swarmPresetTok(el.dataset.target, el.dataset.val),
  'swarm-preset-env': el => swarmPresetEnv(el.dataset.key),
  'swarm-cfg-set-provider': () => swarmCfgSetProvider(),
  'swarm-cfg-set-tokens': () => swarmCfgSetTokens(),
  'swarm-cfg-set-compress': () => swarmCfgSetCompress(),
  'swarm-cfg-reset-compress': () => swarmCfgResetCompress(),
  'swarm-save-prompt': () => swarmSavePrompt(),
  'swarm-copy-prompt': () => swarmCopyPrompt(),
  'swarm-revert-prompt': () => swarmRevertPrompt(),
  'swarm-save-skill': () => swarmSaveSkill(),
  'swarm-skill-add-toggle': () => swarmSkillAddToggle(),
  'swarm-skill-add-submit': () => swarmSkillAddSubmit(),
  'swarm-mcp-search': () => swarmMcpSearchChange(),
  'swarm-mcp-custom-toggle': () => swarmMcpCustomToggle(),
  'swarm-mcp-custom-type': el => swarmMcpCustomTypeChange(el),
  'swarm-mcp-add-mcc': el => swarmAgentMcpAddFromMcc(el.dataset.sid),
  'swarm-mcp-add-agent': el => swarmAgentMcpAddSwarmAgent(el.dataset.key, el.dataset.inst),
  'swarm-mcp-adapt': el => swarmAgentMcpAdapt(el.dataset.key),
  'swarm-mcp-add-gw': () => swarmAgentMcpAddGateway(),
  'swarm-mcp-add-custom': () => swarmAgentMcpAddCustom(),
  'swarm-mcp-remove': el => swarmAgentMcpRemove(el.dataset.key),
  'swarm-change-harness': el => swarmAgentChangeHarness(el.dataset.inst, el.dataset.name, el.dataset.runner),
  'store': () => openStore(),
  'access-open': el => openAccessDlg(el.dataset.pending === '1'),
  'settings-open': () => openSettingsDlg(),
  'refresh-all': () => refreshAll(),
  'log-toggle': () => toggleLog(),
  'log-filter': el => setLogFilter(el.dataset.level),
  'log-copy': () => copyVisibleLog(),
  'log-clear': () => clearVisibleLog(),
  'log-expand': () => toggleLogExpand(),
  'net-detail': () => showNetDetail(),
  'autostart': () => toggleAutostart(),
  'update-download': () => downloadUpdate(),
  'upd-banner-close': () => dismissUpdateBanner(),
  // -- contrôles de fenêtre (desktop Tauri : sans effet dans un navigateur)
  'win-min': () => winAction('min'),
  'win-max': () => winAction('max'),
  'win-close': () => winAction('close'),
  // -- explorateur
  'sort': el => applySort(el.value),
  'srv-filter': () => renderServers(),
  'clear-filter': () => clearFilter(),
  'exp-state': el => setExpStateFilter(el.dataset.mode),
  'show-hidden': () => showHiddenServers(),
  'group-toggle': el => toggleGroup(el.dataset.key),
  'add-server': () => toggleAdd(),
  'select': (el, ev) => handleServerClick(el.dataset.id, ev),
  'bulk-srv-all': () => selectAllVisibleServers(),
  'bulk-srv-clear': () => clearSelectedServers(),
  'bulk-srv-op': el => bulkSrvAction(el.dataset.op),
  'bulk-srv-menu': (el, ev) => openBulkSrvMenu(el, ev),
  'row-act': el => act(el.dataset.op, el.dataset.id),
  'set-auto': el => setAuto(el.dataset.id, el.dataset.on === '1'),
  'set-fav': el => setFavorite(el.dataset.id, el.dataset.on === '1'),
  'hide-server': el => hideServer(el.dataset.id),
  'remove-srv': el => removeSrv(el.dataset.id),
  'remove-seed': el => removeSeedForever(el.dataset.id),
  'ssh-forget': el => sshForget(el.dataset.id),
  'import-peer': el => importPeer(el.dataset.id),
  'follow-ann': el => followAnnouncement(el.dataset.name, el.dataset.port),
  // -- accueil et détail serveur
  'go-home': () => goHome(),
  'tile': el => tileFilter(el.dataset.mode),
  'tile-tools': () => tileSortTools(),
  'detail-tab': el => { detailTab = el.dataset.tab; renderDetail(); if (typeof swarmOnDetailTab === 'function') swarmOnDetailTab(detailTab, detailCache); },
  'tool-search': el => setToolSearch(el),
  'tool-search-clear': () => clearToolSearch(),
  'tools-all-on': el => setAllTools(el.dataset.id, true),
  'tools-all-off': el => setAllTools(el.dataset.id, false),
  'tool-expand': (el, ev) => handleToolClick(el, ev),
  'bulk-tool-all': () => selectAllVisibleTools(),
  'bulk-tool-clear': () => clearSelectedTools(),
  'bulk-tool-op': el => bulkToolAction(el.dataset.op),
  'bulk-tool-menu': (el, ev) => openBulkToolMenu(el, ev),
  'tool-toggle': el => toggleTool(el.dataset.id, el.dataset.tool),
  'copy-tool-schema': el => copyToolSchema(el.dataset.tool),
  'copy-tool-rpc': el => copyToolRpc(el.dataset.tool),
  'copy-tool-res': el => copyToolResult(el.dataset.id, el.dataset.tool),
  'tool-args-input': el => saveToolArgsDraft(el),
  'tool-args-format': el => formatToolArgsDraft(el.dataset.id, el.dataset.tool),
  'tool-args-reset': el => resetToolArgsDraft(el.dataset.id, el.dataset.tool),
  'tool-run': el => runToolTest(el.dataset.id, el.dataset.tool),
  'tool-field': el => saveToolField(el),
  'tool-mode': el => setToolMode(el.dataset.id, el.dataset.tool, el.dataset.mode),
  'tool-replay': el => replayToolCall(el.dataset.id, el.dataset.tool, el.dataset.i),
  'server-pair': el => serverPair(el.dataset.id),
  'copy-self': el => copyText(el.textContent),
  'copy-text': el => copyDataText(el),
  'copy-conf': el => copyConf(el),
  'set-start-cmd': el => setStartCmd(el.dataset.id),
  'clear-start-cmd': el => clearStartCmd(el.dataset.id),
  'edit-start-cmd': () => editStartCmd(),
  'ctx-item': el => ctxItem(el),
  // -- boutique
  'store-cat': el => { storeCat = el.dataset.cat; renderStoreItems(); },
  'store-search': () => renderStoreItems(),
  'store-clear-search': () => clearStoreSearch(),
  'store-reset-filters': () => resetStoreFilters(),
  'store-sort': () => renderStoreItems(),
  'store-hide-inst': () => toggleHideInst(),
  'store-machine': () => setStoreTargetHost(),
  'store-check-versions': el => checkStoreVersions(el),
  'store-update-all': el => updateAllStoreServers(el),
  'swarm-harnesses-update-all': el => updateAllSwarmHarnesses(el),
  'open-store-update': (el, ev) => { if (ev) ev.stopPropagation(); openStoreToUpdate(el.dataset.storeId, el.dataset.host); },
  'update-server': (el, ev) => { if (ev) ev.stopPropagation(); updateServerDirect(el.dataset.storeId, el.dataset.host, el.dataset.id, el); },
  'update-store': el => updateStore(el.dataset.id, el),
  'toggle-env-eye': el => toggleEnvEye(el),
  'install-store': el => installStore(el.dataset.id, el),
  'install-store-elsewhere': el => installStore(el.dataset.id, el, {elsewhere: true}),
  'configure-store': el => configureStore(el.dataset.id, el),
  'store-open-conf': el => storeOpenConf(el.dataset.id),
  'configure-credentials': el => configureServerCredentials(el.dataset.id),
  'uninstall-store': el => uninstallStore(el.dataset.id, el),
  // -- machines distantes (SSH)
  'http-host-input': el => onHttpHostInput(el),
  'ssh-manage-host': (el, ev) => { if (ev) ev.stopPropagation(); openMachineDlg(el.dataset.id); },
  'ssh-test': (el, ev) => { if (ev) ev.stopPropagation(); sshTest(el.dataset.id, el.dataset.user); },
  'ssh-discover': (el, ev) => { if (ev) ev.stopPropagation(); sshDiscover(el.dataset.id, el.dataset.user); },
  'ssh-discover-all': () => sshDiscoverAll(),
  'ssh-bootstrap': (el, ev) => { if (ev) ev.stopPropagation(); sshBootstrap(el.dataset.id, el.dataset.user, false); },
  'ssh-update-cli': (el, ev) => { if (ev) ev.stopPropagation(); sshBootstrap(el.dataset.id, el.dataset.user, true); },
  'ssh-cli-op': (el, ev) => { if (ev) ev.stopPropagation(); sshCliControl(el.dataset.id, el.dataset.user, el.dataset.op); },
  'ssh-edit': (el, ev) => { if (ev) ev.stopPropagation(); sshEdit(el.dataset.id); },
  'ssh-edit-cancel': () => sshEditCancel(true),
  'ssh-import-config': () => sshImportConfig(),
  'ssh-pick-config': el => sshPickConfig(+el.dataset.i),
  'ssh-add-config': el => sshAddConfig(+el.dataset.i),
  'ssh-save': () => sshSave(),
  'peers-scan': () => { doPeers().then(() => load()).then(() => renderMachines()); },
  // -- réglages
  'set-pane': el => setPane(el.dataset.pane),
  'theme': el => applyThemeAndSave(el.dataset.theme),
  'text-bright': el => applyTextBrightAndSave(el.value),
  'text-color': el => applyTextColorAndSave(el.dataset.color),
  'text-style-reset': () => resetTextStyle(),
  'test-notify': () => testNotify(),
  'check-update': () => checkUpdateNow(),
  'copy-sha256': () => copySha256(),
  'release-page': () => openReleasePage(),
  'settings-close': () => closeSettings(),
  'save-settings': () => saveSettings(),
  'reset-state': () => resetState(document.getElementById('sResetWhat').value),
  'reset-runtime': () => resetRuntime(),
  // -- écran Accès
  'access-close': () => closeAccessDlg(),
  'access-tab': el => setAccessTab(el.dataset.atab),
  'access-refresh': () => refreshAccess(true),
  'confirm-approve': el => confirmApprove(el.dataset.id, el.dataset.mode),
  'confirm-deny': el => confirmDeny(el.dataset.id),
  'grant-revoke': el => grantRevoke(el.dataset.id),
  'client-filter': el => setClientFilter(el.dataset.mode),
  'client-right': el => clientToggleRight(el.dataset.id, el.dataset.right),
  'client-rotate': el => clientRotateModal(el.dataset.id),
  'client-revoke': el => clientRevokeConfirm(el.dataset.id),
  'pair-approve': el => pairApprove(el.dataset.id),
  'pair-reject': el => pairReject(el.dataset.id),
  'pair-right': el => pairRightChange(el),
  'local-pair-quick': () => localClientPairQuick(),
  'local-pair-ui': () => localClientPairFromUi(),
  'local-pair-right': el => localPairRightChange(el),
  'copy-gw-json': () => { copyText(gatewayBridgeJson()); toast('Config Passerelle JSON copi\u00e9e', 'ok'); },
  'copy-gw-claude': () => { copyText(gatewayBridgeClaude()); toast('Commande claude mcp add copi\u00e9e', 'ok'); },
  'copy-gw-hermes': () => { copyText(gatewayBridgeHermes()); toast('Config Passerelle Hermes copi\u00e9e', 'ok'); },
  'access-open-pair': () => { openAccessDlg(false); setAccessTab('appairage'); },
  'close-other-sessions': () => closeOtherSessions(),
  'decision-filter': el => setDecisionFilter(el),
  // -- formulaires et dialogs
  'add-submit': (_el, ev) => addServer(ev),
  'login-submit': (_el, ev) => loginSubmit(ev),
  'transport': () => transportChanged(),
  'import-mcp': () => importMcp(),
  'forget-code': () => forgetCode(),
  'confirm-dlg-ok': () => confirmDlgOk(),
  'confirm-dlg-cancel': () => confirmDlgCancel(),
  'close-dialog': el => { const d = el.closest('dialog'); if (d && d.open) { d.close(); restoreFocus(); } },
};

/* Entrée du menu contextuel : l'index vient de data-i, la fonction du tableau
   d'items du menu courant — aucune valeur reçue n'est exécutée. */
function ctxItem(el) {
  const it = ctxItems[+el.dataset.i];
  if (!it || it.dis) return;
  const opener = ctxOpener;
  ctxClose(false);
  it.fn();
  if (!document.querySelector('dialog[open]')
      && (!document.activeElement || document.activeElement === document.body)
      && isFocusableVisible(opener)) {
    opener.focus();
  }
}

/* Aiguillage unique : le contrôle le plus proche porteur de data-act gagne
   (un bouton dans une ligne n'arme pas l'action de la ligne), puis la table
   décide. Une clé inconnue ne fait rien — le test Rust interdit les clés
   orphelines dans les deux sens.
   Filtre de type : un <form data-act> n'agit qu'au SUBMIT (sinon un clic dans
   un champ déclencherait l'envoi) ; un <select>/<input data-act> n'agit qu'au
   change/input (sinon son clic vaudrait choix). */
const CHAMPS = ['INPUT', 'SELECT', 'TEXTAREA'];
const isNonTextChamp = el => el.tagName === 'SELECT'
  || (el.tagName === 'INPUT' && (el.type === 'checkbox' || el.type === 'radio'));
function runAction(ev) {
  const t = ev.target;
  const el = t && t.closest ? t.closest('[data-act]') : null;
  if (!el) return;
  const tag = el.tagName;
  if (ev.type === 'click' && (tag === 'FORM' || CHAMPS.includes(tag))) return;
  if ((ev.type === 'change' || ev.type === 'input') && !CHAMPS.includes(tag)) return;
  if (ev.type === 'input' && isNonTextChamp(el)) return;
  const fn = ACT[el.dataset.act];
  if (!fn) return;
  // Menu « ⋯ » (<details>) : se referme dès qu'une de ses actions est choisie.
  const more = ev.type === 'click' && el.closest ? el.closest('details.sw-more') : null;
  if (more) more.open = false;
  fn(el, ev);
}

loadFrameworks();
loadStoreLogos();
updateLogoutBtn();
applyTextStyle(document.documentElement.dataset.textColor || 'default', document.documentElement.dataset.textBright || '100');
load();
armPolling();
// retour de la fenêtre (tray → visible) : reprise immédiate du rafraîchissement
document.addEventListener('visibilitychange', () => { if (!document.hidden) load(); });

