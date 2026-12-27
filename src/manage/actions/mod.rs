//! Actions d'administration (`handle_action`) : aiguillage et handlers.

// Dispatcher d'actions API (POST /api/action) + surface ACTIONS partagée avec
// les contrats de tests. Les grosses branches vivent en fonctions `do_*`,
// rangées par thème dans les modules voisins.
use super::*;

mod access;
mod discovery;
mod endpoint;
mod obsidian;
#[cfg(test)]
mod obsidian_url_tests;
mod server_config;
mod servers;
mod settings;
mod ssh;
mod store;
mod support;

use access::*;
use discovery::*;
use endpoint::*;
use obsidian::*;
use server_config::*;
use servers::*;
use settings::*;
use ssh::*;
use store::*;
pub(crate) use support::*;

// Surface du dispatcher : lue par les contrats de tests (ui.rs, manage/tests.rs)
// uniquement, d'où l'allow ciblé hors tests.
#[cfg_attr(not(test), allow(dead_code))]
pub const ACTIONS: &[&str] = &[
    "toggle",
    "refresh",
    "kill_stdio",
    "start_stdio",
    "start",
    "kill",
    "scan",
    "scan_network",
    "discover",
    "discover_peers",
    "import_peer",
    "add",
    "remove",
    // Lot S4 : arrêt explicite d'un process qui n'a PAS été lancé par l'app
    // (le port est tenu par un tiers) — geste distinct, après refus motivé de
    // `kill`. Jamais exposé au gateway.
    "stop_server_force",
    // Lot S4 : annonces litemcp du dossier de l'utilisateur courant, en
    // LECTURE SEULE (« détecté, non suivi »). Jamais exposée au gateway.
    "litemcp_announcements",
    "toggle_tool",
    "set_all_tools",
    "refresh_all",
    "set_start_cmd",
    "set_host",
    "set_http_config",
    "set_env",
    "set_auto_restart",
    "set_favorite",
    "reorder",
    "import_mcp",
    "install_store",
    "uninstall_store",
    "update_store",
    "obsidian_status",
    "obsidian_install_plugin",
    "ssh_save",
    "ssh_forget",
    "ssh_discover",
    "ssh_bootstrap",
    "ssh_test",
    "ssh_cli_control",
    "ssh_config_hosts",
    "set_settings",
    "set_notify",
    "set_autostart",
    "reset_state",
    "reset_runtime",
    "check_update",
    "open_release_page",
    "download_update",
    "install_update",
    "open_path",
    "test_notify",
    // Lot M1 — actions LOCALES d'authentification (droit `admin`). Jamais
    // exposées au gateway : ni la liste des tools, ni un champ `action`
    // injecté ne peut les atteindre (test `injections_interdites`).
    "pair_list",
    "pair_approve",
    "pair_reject",
    "local_client_pair",
    "client_list",
    "client_set_scopes",
    "client_revoke",
    "client_rotate",
    // Lot M3 — écran « Accès » et décisions de confirmation (droit `admin`).
    "access_list",
    "confirm_approve",
    "confirm_deny",
    "grant_revoke",
    "call_tool",
    "server_unpair",
    "server_auth_env",
    // Swarm-control (instances admin + agents résidents persistants, local admin uniquement)
    "swarm_overview",
    "swarm_refresh_antigravity",
    "swarm_create_agent",
    "swarm_delete_agent",
    "swarm_get_configs",
    "swarm_update_config",
    "swarm_agent_start",
    "swarm_agent_stop",
    "swarm_resident_status",
    "swarm_resident_stop",
    "swarm_resident_ask",
    "swarm_run_agent",
    "swarm_run_parallel",
    "swarm_agent_control",
    "swarm_bridge_action",
    "swarm_job_status",
    "swarm_sync_logos",
    "swarm_autoclaw",
    "swarm_harness_action",
    "swarm_resident_history",
    "swarm_resident_logs",
    "swarm_resident_session",
    "swarm_resident_config",
    "swarm_set_agent_class",
    "swarm_list_templates",
    "swarm_resident_memory_search",
    "swarm_resident_memory_store",
    "swarm_resident_memory_forget",
    "swarm_resident_reload",
    "swarm_rebuild_agent",
];

pub fn handle_action(state: &Arc<AppState>, body: &str) -> Value {
    let req: Value = match serde_json::from_str(body) {
        Ok(v) => v,
        Err(e) => return json!({"ok": false, "error": format!("body invalide: {}", e)}),
    };
    let action = req
        .get("action")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();
    let id = req.get("id").and_then(|x| x.as_str()).map(String::from);

    if matches!(
        action.as_str(),
        "install_store"
            | "uninstall_store"
            | "update_store"
            | "set_http_config"
            | "set_env"
            | "obsidian_status"
            | "obsidian_install_plugin"
    ) {
        if let Some(remote_host) = remote_target_host(&req) {
            if action == "update_store" {
                if let Some(srv_id) = req
                    .get("server_id")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    let store_id = req.get("id").and_then(Value::as_str).unwrap_or("");
                    if !crate::manage::peers::ssh_server_matches_remote_store(
                        state,
                        &remote_host,
                        srv_id,
                        store_id,
                    ) {
                        return crate::manage::peers::ssh_update_server_binary(
                            state,
                            &remote_host,
                            srv_id,
                            store_id,
                        );
                    }
                }
            }
            return crate::manage::peers::ssh_remote_action(state, &remote_host, &req);
        }
    }

    match action.as_str() {
        "toggle" | "refresh" | "kill_stdio" | "start_stdio" | "start" | "kill" => {
            do_toggle(state, action.as_str(), id)
        }
        // Lot S4, point 1 : « arrêter quand même » — SEUL chemin qui tue un
        // process que l'application n'a PAS lancé. Geste explicite, consécutif
        // au refus motivé de `kill` ; jamais exposé au gateway.
        "stop_server_force" => do_stop_server_force(state, id),
        // Lot S4, point 2 : annonces litemcp — LECTURE SEULE. Le dossier
        // `%TEMP%\litemcp-registry` n'est jamais écrit, aucun champ d'annonce
        // n'est exécuté, aucun serveur n'est créé ni adopté.
        "litemcp_announcements" => {
            let mut v = litemcp_announcements(state);
            if let Some(o) = v.as_object_mut() {
                o.insert("ok".into(), json!(true));
            }
            v
        }
        "add" => do_add(state, &req),
        "remove" => do_remove(state, &req, id),
        "scan" => do_scan(state, &req),
        "scan_network" => do_scan_network(state, &req),
        "discover_peers" => {
            discover_peers(state);
            json!({"ok": true})
        }
        // découverte locale à la demande (bouton ⟳ de l'UI) : tous ports en écoute
        "discover" => {
            scan_listening(state);
            json!({"ok": true})
        }
        "ssh_save" => do_ssh_save(state, &req),
        "set_all_tools" => do_set_all_tools(state, &req, id),
        "refresh_all" => {
            // UI-C02 : rafraîchissement global (re-sonde tous les serveurs actifs
            // + découverte locale) en une seule requête HTTP côté moteur.
            poll_all(state);
            scan_listening(state);
            json!({"ok": true})
        }
        "set_start_cmd" => do_set_start_cmd(state, &req, id),
        "set_host" => do_set_host(state, &req, id),
        "ssh_forget" => do_ssh_forget(state, &req),
        "open_path" => do_open_path(&req),
        "reorder" => do_reorder(state, &req),
        "set_settings" => do_set_settings(state, &req),
        "set_notify" => do_set_notify(state, &req),
        "test_notify" => do_test_notify(state),
        "reset_runtime" => do_reset_runtime(state),
        "check_update" => do_check_update(state),
        "open_release_page" => do_open_release_page(),
        "install_update" => perform_auto_update(state),
        "download_update" => do_download_update(state, &req),
        "reset_state" => do_reset_state(state, &req),
        "set_autostart" => do_set_autostart(state, &req),
        // Autoboot PAR SERVEUR : « ce serveur est relancé automatiquement au
        // démarrage de MCP Control (et après un crash) ». Persisté dans
        // config.json, indépendant de l'autostart OS de l'application.
        "set_http_config" => do_set_http_config(state, &req, id),
        "set_env" => do_set_env(state, &req, id),
        "set_auto_restart" => do_set_auto_restart(state, &req, id),
        "set_favorite" => do_set_favorite(state, &req, id),
        "ssh_discover" => do_ssh_discover(state, &req),
        "ssh_bootstrap" => do_ssh_bootstrap(state, &req),
        "ssh_test" => do_ssh_test(state, &req),
        "ssh_cli_control" => do_ssh_cli_control(state, &req),
        "ssh_config_hosts" => {
            let hosts: Vec<Value> = probe::read_local_ssh_config_hosts()
                .iter()
                .map(probe::LocalSshConfigHost::to_json)
                .collect();
            json!({"ok": true, "hosts": hosts})
        }
        "import_peer" => {
            let ip = req.get("ip").and_then(|x| x.as_str()).unwrap_or("");
            if ip.is_empty() {
                return json!({"ok": false, "error": "ip manquante"});
            }
            import_peer(state, ip)
        }
        "server_unpair" => crate::auth::net::handle_server_unpair(state, body),
        "server_auth_env" => do_server_auth_env(state, &req),
        "call_tool" => do_call_tool(state, &req),
        "toggle_tool" => do_toggle_tool(state, &req),
        "install_store" => do_install_store(state, &req),
        "update_store" => do_update_store(state, &req),
        "uninstall_store" => do_uninstall_store(state, &req),
        "import_mcp" => {
            let raw = req.get("text").and_then(|x| x.as_str()).unwrap_or("");
            import_mcp_text(state, raw)
        }
        "obsidian_status" => {
            let (cfg_found, vaults) = crate::manage::obsidian::discover_local_vaults(true);
            crate::manage::obsidian::obsidian_status_json(cfg_found, &vaults)
        }
        "obsidian_install_plugin" => install_obsidian_plugin_action(state, &req, "Obsidian"),
        "pair_list" => crate::auth::pair::list(state, crate::types::now_ts()),
        // ---- actions LOCALES d'authentification (droit `admin`, jamais au gateway)
        "pair_approve" => do_pair_approve(state, &req),
        "pair_reject" => {
            let pair_id = req.get("pair_id").and_then(|x| x.as_str()).unwrap_or("");
            match crate::auth::pair::reject(state, pair_id, crate::types::now_ts()) {
                Ok(v) => {
                    add_log(state, "info", "[auth] appairage refusé localement");
                    v
                }
                Err(e) => json!({"ok": false, "error": e}),
            }
        }
        "local_client_pair" => crate::auth::net::handle_local_client_pair(state, &req),
        "client_list" => clients_json(state),
        "client_set_scopes" => do_client_set_scopes(state, &req),
        "client_revoke" => do_client_revoke(state, &req),
        "client_rotate" => do_client_rotate(state, &req),
        // ---- Écran « Accès » (lot M3, docs/auth.md §5) ---------------------
        // Tout ce qui suit est LOCAL : `action_reservee_admin` refuse un appel
        // venu du LAN avant le dispatcher, et `confirm` refuse en plus un
        // acteur qui n'est pas la session locale (défense en profondeur).
        "access_list" => do_access_list(state),
        "confirm_approve" => {
            let id = req.get("request_id").and_then(|x| x.as_str()).unwrap_or("");
            let mode = req.get("mode").and_then(|x| x.as_str()).unwrap_or("once");
            match crate::auth::confirm::approve(
                state,
                id,
                mode,
                crate::auth::confirm::Actor::LocalAdmin,
            ) {
                Ok(v) => v,
                Err(e) => json!({"ok": false, "error": e}),
            }
        }
        "confirm_deny" => {
            let id = req.get("request_id").and_then(|x| x.as_str()).unwrap_or("");
            match crate::auth::confirm::deny(state, id, crate::auth::confirm::Actor::LocalAdmin) {
                Ok(v) => v,
                Err(e) => json!({"ok": false, "error": e}),
            }
        }
        "grant_revoke" => {
            let id = req.get("request_id").and_then(|x| x.as_str()).unwrap_or("");
            match crate::auth::confirm::revoke(state, id, crate::auth::confirm::Actor::LocalAdmin) {
                Ok(v) => v,
                Err(e) => json!({"ok": false, "error": e}),
            }
        }
        other => {
            if let Some(res) = crate::swarm::handle_swarm_action(state, other, &req) {
                res
            } else {
                json!({"ok": false, "error": format!("action inconnue: {}", other)})
            }
        }
    }
}
